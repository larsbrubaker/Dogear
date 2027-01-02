//! The seam to whatever runs the app. The core asks through [`Platform`]; answers come back as
//! calls on `AppState` (`fetched`, `art_loaded`, `files_picked`, `audio_*`), from the page's own
//! events, so they work while the page is hidden and nothing is being drawn.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// What the player is told to play.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// A web address, `file:<key>`, or `read:<voice>/<book>/<chapter>` to be read aloud.
    pub media: String,
    pub start: f64,
    pub cursor: Option<f64>,
    /// How long it is thought to be, 0 when unknown.
    pub secs: f64,
    pub speed: f64,
    /// For the lock screen and the car's own display.
    pub title: String,
    pub show: String,
    pub art: String,
    /// The media of the parts after this one, for a book read aloud: made ahead, because a phone
    /// may not make any while its screen is locked.
    pub next: Vec<String>,
}

/// The answer to a [`Platform::fetch`].
#[derive(Clone, Debug, PartialEq)]
pub enum Fetched {
    Text(String),
    /// The address is a sound file; it was not downloaded.
    Audio,
    Failed,
}

/// A file the person chose, already kept under `key`.
#[derive(Clone, Debug, PartialEq)]
pub struct PickedFile {
    pub key: String,
    pub name: String,
}

pub trait Platform {
    fn now_ms(&self) -> i64;
    fn load_theme(&self) -> Option<String> {
        None
    }
    fn apply_theme(&self, _key: &str, _dark: bool) {}
    fn load(&self) -> Option<String>;
    fn save(&self, library: &str);

    /// The screen that was open and the way back from it, when this page was loaded before in the
    /// same tab. Nothing in a new one.
    fn load_way(&self) -> Option<String>;
    fn save_way(&self, way: &str);

    // A copy for each account that has signed in here, beside the guest's (`load`, `save`).
    fn load_account(&self, account: &str) -> Option<String>;
    /// Returns whether it was saved: a browser's storage can be full.
    fn save_account(&self, account: &str, library: &str) -> bool;
    /// Who was signed in when the app last ran here.
    fn last_account(&self) -> Option<String>;
    fn set_last_account(&self, account: Option<&str>);
    /// Hand the site a request (JSON), answered by `AppState::site_replied`. Returns whether a
    /// site is known to be there to answer.
    fn send_sync(&self, request: &str) -> bool;
    fn open_sign_in(&self);
    fn open_url(&self, url: &str);
    /// Only the standalone website needs its own link back to the catalog.
    fn show_catalog_link(&self) -> bool {
        false
    }
    fn open_catalog(&self) {}
    /// Whether the app is where you sign out of it: not on a site, whose own pages have that.
    fn can_sign_out(&self) -> bool;
    /// Ends the sign-in and starts the page again.
    fn sign_out(&self);

    /// Read `url`, answering `AppState::fetched` with `ticket`.
    fn fetch(&self, ticket: u64, url: &str);
    /// Read a picture, answering `AppState::art_loaded` or `art_missing`.
    fn load_art(&self, url: &str);

    fn preview_text(&self, _book: &str, _id: &str) -> Vec<String> {
        Vec::new()
    }
    fn request_text(&self, _book: &str, _id: &str, _ticket: u32) {}
    /// Load a track and start it.
    fn play(&self, track: &Track);
    fn resume(&self);
    fn pause(&self);
    fn seek(&self, pos: f64);
    fn set_speed(&self, speed: f64);
    /// Let go of the loaded track.
    fn stop(&self);
    /// Play a short sound of its own, beside the track, answering `AppState::sample_ended`.
    fn play_sample(&self, url: &str);
    fn stop_sample(&self);

    /// Ask for sound files, answering `AppState::files_picked`.
    fn pick_files(&self);
    fn can_upload_books(&self) -> bool {
        false
    }
    fn upload_books(&self, _account: &str) {}
    fn delete_file(&self, key: &str);
    /// Delete the chapters of `book` that were read aloud and kept here.
    fn forget_reading(&self, book: &str);
}

/// A platform that writes down what it was asked, for tests.
#[derive(Default)]
pub struct RecordingPlatform {
    pub now: Cell<i64>,
    pub saved: RefCell<Option<String>>,
    pub way: RefCell<Option<String>>,
    pub fetches: RefCell<Vec<(u64, String)>>,
    pub calls: RefCell<Vec<String>>,
    pub tracks: RefCell<Vec<Track>>,
    pub accounts: RefCell<HashMap<String, String>>,
    pub last: RefCell<Option<String>>,
    /// Whether an account's copy can no longer be saved.
    pub full: Cell<bool>,
    /// Whether it is on a site with accounts.
    pub site: Cell<bool>,
    /// Whether signing out is the app's to offer.
    pub own_address: Cell<bool>,
    /// What was sent there.
    pub sent: RefCell<Vec<String>>,
}

impl RecordingPlatform {
    fn note(&self, call: impl Into<String>) {
        self.calls.borrow_mut().push(call.into());
    }
    pub fn take_calls(&self) -> Vec<String> {
        self.calls.take()
    }
    pub fn last_track(&self) -> Option<Track> {
        self.tracks.borrow().last().cloned()
    }
}

impl Platform for RecordingPlatform {
    fn now_ms(&self) -> i64 {
        self.now.get()
    }
    fn load(&self) -> Option<String> {
        self.saved.borrow().clone()
    }
    fn save(&self, library: &str) {
        self.saved.replace(Some(library.into()));
    }
    fn load_way(&self) -> Option<String> {
        self.way.borrow().clone()
    }
    fn save_way(&self, way: &str) {
        self.way.replace(Some(way.into()));
    }
    fn load_account(&self, account: &str) -> Option<String> {
        self.accounts.borrow().get(account).cloned()
    }
    fn save_account(&self, account: &str, library: &str) -> bool {
        if self.full.get() {
            return false;
        }
        self.accounts
            .borrow_mut()
            .insert(account.into(), library.into());
        true
    }
    fn last_account(&self) -> Option<String> {
        self.last.borrow().clone()
    }
    fn set_last_account(&self, account: Option<&str>) {
        self.last.replace(account.map(str::to_string));
    }
    fn send_sync(&self, request: &str) -> bool {
        self.sent.borrow_mut().push(request.into());
        self.site.get()
    }
    fn open_url(&self, url: &str) {
        self.note(format!("open {url}"));
    }
    fn open_sign_in(&self) {
        self.note("sign in");
    }
    fn show_catalog_link(&self) -> bool {
        self.own_address.get()
    }
    fn open_catalog(&self) {
        self.note("open catalog");
    }
    fn can_sign_out(&self) -> bool {
        self.own_address.get()
    }
    fn sign_out(&self) {
        self.note("sign out");
    }
    fn fetch(&self, ticket: u64, url: &str) {
        self.fetches.borrow_mut().push((ticket, url.into()));
    }
    fn load_art(&self, _url: &str) {}
    fn play(&self, track: &Track) {
        self.note(format!("play {} at {}", track.media, track.start));
        self.tracks.borrow_mut().push(track.clone());
    }
    fn resume(&self) {
        self.note("resume");
    }
    fn pause(&self) {
        self.note("pause");
    }
    fn seek(&self, pos: f64) {
        self.note(format!("seek {pos}"));
    }
    fn set_speed(&self, speed: f64) {
        self.note(format!("speed {speed}"));
    }
    fn stop(&self) {
        self.note("stop");
    }
    fn play_sample(&self, url: &str) {
        self.note(format!("sample {url}"));
    }
    fn stop_sample(&self) {
        self.note("stop sample");
    }
    fn pick_files(&self) {
        self.note("pick");
    }
    fn delete_file(&self, key: &str) {
        self.note(format!("delete {key}"));
    }
    fn forget_reading(&self, book: &str) {
        self.note(format!("forget {book}"));
    }
}
