//! Which screen is open and the way back from it, kept so that loading the page again opens it
//! where you were.

use serde::{Deserialize, Serialize};

use super::AppState;
use crate::model::{EpisodeRef, Kind, Library};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Screen {
    Home,
    Library,
    Add,
    /// One show's episodes, by show id.
    Show(String),
    Details(EpisodeRef),
    Transcript(EpisodeRef),
    /// One playlist, by its id.
    Playlist(String),
    /// Picking songs for a playlist.
    Songs(String),
    /// Picking a playlist for a song.
    AddTo(EpisodeRef),
    Playing,
    Cover,
}

impl Screen {
    /// Whether what it shows is still in `library`.
    fn is_in(&self, library: &Library) -> bool {
        match self {
            Self::Transcript(_) => false, // A downloaded transcript lives only in memory.
            Self::Home | Self::Library | Self::Add => true,
            Self::Show(id) => library.show(id).is_some(),
            Self::Playlist(id) | Self::Songs(id) => library.playlist(id).is_some(),
            Self::Details(at) | Self::AddTo(at) => library.find(at).is_some(),
            Self::Playing | Self::Cover => library.current.is_some(),
        }
    }
}

impl AppState {
    pub fn screen(&self) -> Screen {
        self.0.screen.borrow().clone()
    }

    /// Go to `screen`; Back returns here.
    pub fn open(&self, screen: Screen) {
        let from = self.0.screen.replace(screen.clone());
        if from != screen {
            self.0.behind.borrow_mut().push(from);
        }
        self.0.notice.replace(None);
        self.arrived();
    }

    /// Go to one of the tabs, forgetting the way here.
    pub fn open_tab(&self, screen: Screen) {
        self.0.behind.borrow_mut().clear();
        self.0.screen.replace(screen);
        self.0.notice.replace(None);
        self.arrived();
    }

    /// The Continue tab. In the middle of a book, an album or a playlist it opens that, where its
    /// parts and its voice are; from there, and for a podcast, everything you have started.
    pub fn open_continue(&self) {
        let inside = self.listening_in();
        let there = inside.as_ref() == Some(&self.screen());
        self.open_tab(Screen::Home);
        if let (Some(screen), false) = (inside, there) {
            self.open(screen);
        }
    }

    fn listening_in(&self) -> Option<Screen> {
        let library = self.library();
        let at = library.current.as_ref()?;
        if let Some(place) = &library.playing_list {
            return Some(Screen::Playlist(place.list.clone()));
        }
        let (show, _) = library.find(at)?;
        let parts = show.kind != Kind::Podcast && show.episodes.len() > 1;
        parts.then(|| Screen::Show(show.id.clone()))
    }

    pub fn back(&self) {
        let to = self.0.behind.borrow_mut().pop().unwrap_or(Screen::Home);
        self.0.screen.replace(to);
        self.arrived();
    }

    /// The tab this screen was reached from.
    pub fn tab(&self) -> Screen {
        let first = self.0.behind.borrow().first().cloned();
        match first.unwrap_or_else(|| self.screen()) {
            tab @ (Screen::Home | Screen::Add) => tab,
            _ => Screen::Library,
        }
    }

    fn arrived(&self) {
        self.stop_sample();
        if let Screen::Details(at) = self.screen() {
            if self
                .library()
                .find(&at)
                .is_some_and(|(_, e)| e.notes.is_none())
            {
                self.refresh(&at.show);
            }
            self.load_resources(&at);
        }
        let mut way = self.0.behind.borrow().clone();
        way.push(self.screen());
        if let Ok(way) = serde_json::to_string(&way) {
            self.0.platform.save_way(&way);
        }
        self.changed();
    }

    /// Open where this page was before it was loaded again, as far as that is still there.
    pub(super) fn return_to_way(&self) {
        let Some(way) = self.0.platform.load_way() else {
            return;
        };
        let mut way: Vec<Screen> = serde_json::from_str(&way).unwrap_or_default();
        way.retain(|screen| screen.is_in(&self.library()));
        if let Some(screen) = way.pop() {
            self.0.screen.replace(screen);
            self.0.behind.replace(way);
            if let Screen::Details(at) = self.screen() {
                self.load_resources(&at);
            }
        }
    }
}
