//! The shelves ([`crate::shelf`]) on offer, and who reads a book aloud.

use std::cell::{Cell, RefCell};

use agg_gui::animation::request_draw;

use super::adding::Want;
use super::AppState;
use crate::directory::{hours, Found};
use crate::model::{EpisodeRef, Kind, Show};
use crate::platform::Fetched;
use crate::shelf::{self, voice_of};

/// What the page does before a chapter is heard.
#[derive(Clone, Copy)]
enum Readying {
    /// Downloading the voice, this many percent so far.
    Voice(u32),
    Reading,
}

#[derive(Default)]
pub(super) struct Shelves {
    books: RefCell<Vec<Found>>,
    music: RefCell<Vec<Show>>,
    /// What is being waited for before there is sound.
    readying: Cell<Option<Readying>>,
    /// The voice whose sample is playing.
    sample: Cell<Option<&'static str>>,
}

impl AppState {
    /// Read the list of books that came with the app.
    pub fn look_for_books(&self) {
        self.ask(Want::Shelf(shelf::BOOKS), shelf::BOOKS);
    }

    /// The site is there: read what music it has, once.
    pub fn look_for_music(&self) {
        let asked = {
            let wants = self.0.wants.borrow();
            wants
                .values()
                .any(|w| matches!(w, Want::Shelf(shelf::MUSIC)))
        };
        if self.0.shelves.music.borrow().is_empty() && !asked {
            self.ask(Want::Shelf(shelf::MUSIC), shelf::MUSIC);
        }
    }

    /// Free books this device can read aloud.
    pub fn books_to_read(&self) -> Vec<Found> {
        self.0.shelves.books.borrow().clone()
    }
    /// Those with all of `words` in the title or the author's name.
    pub fn books_to_read_named(&self, words: &str) -> Vec<Found> {
        let mut books = self.books_to_read();
        let words = words.to_lowercase();
        books.retain(|Found { show: book, .. }| {
            let name = format!("{} {}", book.title, book.author).to_lowercase();
            words.split_whitespace().all(|word| name.contains(word))
        });
        books
    }
    /// The music of the site's games, an album for each.
    pub fn game_music(&self) -> Vec<Show> {
        self.0.shelves.music.borrow().clone()
    }

    pub(super) fn shelf_arrived(&self, list: &'static str, answer: &Fetched) {
        let Fetched::Text(text) = answer else { return };
        if list == shelf::BOOKS {
            if let Some(books) = shelf::books(text) {
                let found = |(show, secs): (Show, f64)| Found {
                    about: format!("{} aloud \u{b7} {}", hours(secs), show.author),
                    show,
                };
                let books = books.into_iter().map(found).collect();
                self.0.shelves.books.replace(books);
            }
            return;
        }
        let now = self.now_ms();
        let Some(shows) = shelf::shows(text, list, now) else {
            return;
        };
        // A followed one takes what is new on its shelf, and who it is by.
        for show in &shows {
            if self.library().show(&show.id).is_some() {
                self.credit(show);
                self.take_episodes(&show.id, show.episodes.clone(), now);
            }
        }
        self.0.shelves.music.replace(shows);
    }

    /// Ours is by whom its shelf says now.
    pub(super) fn credit(&self, listed: &Show) {
        if let Some(ours) = self.0.library.borrow_mut().show_mut(&listed.id) {
            ours.author.clone_from(&listed.author);
        }
    }

    /// Have `voice` read the book from here on. Places move with the length of its chapters.
    pub fn set_voice(&self, show: &str, voice: &str) {
        let was = {
            let library = self.library();
            library.show(show).map(|s| library.narrator(s).to_owned())
        };
        let Some(was) = was.filter(|was| voice_of(was) != voice_of(voice)) else {
            return;
        };
        let playing = self
            .current()
            .filter(|at| at.show == show && self.is_playing());
        let held = self.current().is_some_and(|at| at.show == show);
        if held {
            self.keep_place();
            self.unload();
        }
        let longer = voice_of(voice).pace / voice_of(&was).pace;
        {
            let mut library = self.0.library.borrow_mut();
            let mut ids = Vec::new();
            if let Some(show) = library.show_mut(show) {
                show.voice = voice.into();
                ids.extend(show.episodes.iter().map(|e| e.id.clone()));
            }
            for id in ids {
                let at = EpisodeRef::new(show, &id);
                let mut place = library.progress(&at);
                if place.pos > 0.0 && !place.done {
                    place.pos *= longer;
                    place.secs *= longer;
                    library.set_progress(&at, place);
                }
            }
        }
        if held {
            self.show_saved_place();
        }
        match playing {
            Some(at) => self.play_again(&at),
            None => self.saved_change(),
        }
    }

    /// Hear a voice without having to get it: a recording of it. Again stops it.
    pub fn sample_voice(&self, voice: &str) {
        let voice = voice_of(voice).id;
        let was = self.sampled();
        self.stop_sample();
        if was != Some(voice) {
            if self.is_playing() {
                self.0.platform.pause();
            }
            self.0.shelves.sample.set(Some(voice));
            self.0.platform.play_sample(&shelf::sample_url(voice));
        }
        request_draw();
    }
    /// The voice being tried.
    pub fn sampled(&self) -> Option<&'static str> {
        self.0.shelves.sample.get()
    }
    pub(super) fn stop_sample(&self) {
        if self.0.shelves.sample.take().is_some() {
            self.0.platform.stop_sample();
        }
    }
    /// It played to its end, or couldn't.
    pub fn sample_ended(&self) {
        self.0.shelves.sample.set(None);
        request_draw();
    }

    /// The page is getting sound ready: the voice is this many percent downloaded, or, with
    /// `None`, it has begun to read. Only what is painted changes, so nothing is rebuilt.
    pub fn audio_readying(&self, percent: Option<u32>) {
        let readying = percent.map_or(Readying::Reading, |n| Readying::Voice(n.min(100)));
        self.0.shelves.readying.set(Some(readying));
        request_draw();
    }
    pub(super) fn readied(&self) {
        self.0.shelves.readying.set(None);
    }
    pub fn voice_download_percent(&self) -> Option<u32> {
        match self.0.shelves.readying.get() {
            Some(Readying::Voice(n)) if self.is_waiting() => Some(n),
            _ => None,
        }
    }

    /// What to say in place of the show's name while there is no sound yet.
    pub fn readying(&self) -> Option<String> {
        let readying = self
            .0
            .shelves
            .readying
            .get()
            .filter(|_| self.is_waiting())?;
        Some(match readying {
            Readying::Voice(percent) => {
                format!("Getting the voice: {percent}%, just this once")
            }
            Readying::Reading => "Starting to read\u{2026}".into(),
        })
    }

    /// Whether `at` is music, which is played again and again and has no thread to pick up.
    pub(super) fn is_music(&self, at: &EpisodeRef) -> bool {
        let library = self.library();
        library
            .show(&at.show)
            .is_some_and(|s| s.kind == Kind::Album)
    }
}
