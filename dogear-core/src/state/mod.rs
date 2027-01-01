//! `AppState`: the library, the screen and the player, and what every tap and event does.
//!
//! Widgets hold a clone. Lists are rebuilt when [`AppState::version`] moves; the playing
//! position is read live while painting, so a tick of the clock only repaints.
//! [`player`] is playback, [`account`] keeps the library in an account, [`adding`] is searching,
//! following and refreshing, [`playlists`] songs in your own order, and [`shelves`] what comes
//! with the page and is read aloud.

mod account;
mod adding;
mod player;
mod playlists;
mod shelves;

use std::cell::{Cell, Ref, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use agg_gui::animation::request_draw;

use crate::model::{EpisodeRef, Library, Progress};
use crate::platform::Platform;

pub use account::Keeping;
use adding::Want;
pub use adding::{Search, SearchList};
pub use player::Sleep;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Library,
    Add,
    /// One show's episodes, by show id.
    Show(String),
    /// One playlist, by its id.
    Playlist(String),
    /// Picking songs for a playlist.
    Songs(String),
    /// Picking a playlist for a song.
    AddTo(EpisodeRef),
    Playing,
}

/// A show's picture.
#[derive(Clone)]
pub enum Art {
    Loading,
    /// Straight RGBA, top row first.
    Ready(Arc<Vec<u8>>, u32, u32),
    Missing,
}

struct Inner {
    platform: Rc<dyn Platform>,
    library: RefCell<Library>,
    screen: RefCell<Screen>,
    /// Where Back goes.
    behind: RefCell<Vec<Screen>>,
    version: Cell<u64>,
    notice: RefCell<Option<String>>,
    art: RefCell<HashMap<String, Art>>,
    playback: player::Playback,
    account: account::Account,
    search: RefCell<Search>,
    shelves: shelves::Shelves,
    wants: RefCell<HashMap<u64, Want>>,
    next_ticket: Cell<u64>,
}

#[derive(Clone)]
pub struct AppState(Rc<Inner>);

impl AppState {
    pub fn new(platform: Rc<dyn Platform>) -> Self {
        let (library, account) = account::load(&*platform);
        let state = Self(Rc::new(Inner {
            platform,
            library: RefCell::new(library),
            screen: RefCell::new(Screen::Home),
            behind: RefCell::default(),
            version: Cell::new(0),
            notice: RefCell::default(),
            art: RefCell::default(),
            playback: player::Playback::default(),
            account,
            search: RefCell::default(),
            shelves: shelves::Shelves::default(),
            wants: RefCell::default(),
            next_ticket: Cell::new(1),
        }));
        state.show_saved_place();
        state
    }

    /// Moves whenever a list or screen must be rebuilt.
    pub fn version(&self) -> u64 {
        self.0.version.get()
    }
    fn changed(&self) {
        self.0.version.set(self.0.version.get() + 1);
        request_draw();
    }
    fn save(&self) {
        self.0.save();
    }
    fn saved_change(&self) {
        self.save();
        self.send_changes();
        self.changed();
    }

    pub fn library(&self) -> Ref<'_, Library> {
        self.0.library.borrow()
    }
    pub fn now_ms(&self) -> i64 {
        self.0.platform.now_ms()
    }

    pub fn screen(&self) -> Screen {
        self.0.screen.borrow().clone()
    }
    /// Go to `screen`; Back returns here.
    pub fn open(&self, screen: Screen) {
        self.stop_sample();
        let from = self.0.screen.replace(screen.clone());
        if from != screen {
            self.0.behind.borrow_mut().push(from);
        }
        self.0.notice.replace(None);
        self.changed();
    }
    /// Go to one of the tabs, forgetting the way here.
    pub fn open_tab(&self, screen: Screen) {
        self.stop_sample();
        self.0.behind.borrow_mut().clear();
        self.0.screen.replace(screen);
        self.0.notice.replace(None);
        self.changed();
    }
    pub fn back(&self) {
        self.stop_sample();
        let to = self.0.behind.borrow_mut().pop().unwrap_or(Screen::Home);
        self.0.screen.replace(to);
        self.changed();
    }

    pub fn car_view(&self) -> bool {
        self.library().settings.car_view
    }
    pub fn set_car_view(&self, on: bool) {
        self.0.library.borrow_mut().settings.car_view = on;
        self.open_tab(Screen::Home);
        self.save();
    }

    /// One line for the person to read, until they move on.
    pub fn notice(&self) -> Option<String> {
        self.0.notice.borrow().clone()
    }
    pub fn dismiss_notice(&self) {
        self.0.notice.replace(None);
        self.changed();
    }
    fn tell(&self, words: &str) {
        self.0.notice.replace(Some(words.into()));
        self.changed();
    }

    pub fn is_queued(&self, at: &EpisodeRef) -> bool {
        self.library().queue.contains(at)
    }
    /// Put an episode at the end of the queue, or take it out.
    pub fn toggle_queued(&self, at: &EpisodeRef) {
        let mut library = self.0.library.borrow_mut();
        let before = library.queue.len();
        library.queue.retain(|q| q != at);
        if library.queue.len() == before {
            library.queue.push(at.clone());
        }
        drop(library);
        self.saved_change();
    }

    /// Mark an episode finished, or not started. The one that is playing stops first.
    pub fn set_done(&self, at: &EpisodeRef, done: bool) {
        if self.library().current.as_ref() == Some(at) {
            self.let_go();
        }
        let mut library = self.0.library.borrow_mut();
        let secs = library.progress(at).secs;
        let progress = if done {
            library.queue.retain(|q| q != at);
            Progress {
                pos: 0.0,
                secs,
                done,
                at_ms: self.now_ms(),
            }
        } else {
            Progress::default()
        };
        library.set_progress(at, progress);
        drop(library);
        self.saved_change();
    }

    /// The picture at `url`, asking for it the first time.
    pub fn art(&self, url: &str) -> Art {
        if url.is_empty() {
            return Art::Missing;
        }
        if let Some(art) = self.0.art.borrow().get(url) {
            return art.clone();
        }
        self.0.art.borrow_mut().insert(url.into(), Art::Loading);
        self.0.platform.load_art(url);
        Art::Loading
    }
    pub fn art_loaded(&self, url: &str, rgba: Vec<u8>, width: u32, height: u32) {
        let whole = width > 0 && height > 0 && rgba.len() == (width * height * 4) as usize;
        let art = if whole {
            Art::Ready(Arc::new(rgba), width, height)
        } else {
            Art::Missing
        };
        self.0.art.borrow_mut().insert(url.into(), art);
        request_draw();
    }
    pub fn art_missing(&self, url: &str) {
        self.art_loaded(url, Vec::new(), 0, 0);
    }
}
