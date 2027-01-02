//! `AppState`, the account: on a site with accounts, whose library this is, and keeping it the
//! same there and here ([`crate::sync`] has the rules and the messages). Anywhere else nobody
//! answers and everything stays in this browser.
//!
//! The browser keeps one copy for each account and one for a guest. Signing in moves the guest's
//! library into the account; signing out shows the guest's copy again, so the next person at
//! this browser doesn't see it. Without a connection the last account's copy is used, and its
//! changes go up when the site answers again.
//!
//! Only the answer to the last request counts, because two could arrive in the other order. What
//! is playing is never interrupted: a removal, or someone else signing in, waits until it stops.

use std::cell::{Cell, RefCell};

use super::{AppState, Inner};
use crate::model::Library;
use crate::platform::Platform;
use crate::sync::{Reply, Request, Taken};

/// How often the place is sent while playing.
const SEND_EVERY_MS: i64 = 60_000;
/// A request unanswered for this long is given up on.
const GIVE_UP_MS: i64 = 30_000;

/// Where the library is kept, for the screens to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeping {
    /// In this browser; no site with accounts answered.
    Browser,
    /// In this browser, and signing in would keep it in an account.
    Guest,
    Account,
}

#[derive(Default)]
pub(super) struct Account {
    /// Whose library this is; `None` for a guest.
    id: RefCell<Option<String>>,
    /// The site has answered, so there is one.
    answered: Cell<bool>,
    /// When the request on its way was sent, or 0.
    in_flight: Cell<i64>,
    sent_ms: Cell<i64>,
    /// The request whose answer is waited for, or empty.
    sent: RefCell<String>,
    /// Something changed while a request was on its way.
    again: Cell<bool>,
    /// An answer was put off, to be asked for again once nothing plays.
    recheck: Cell<bool>,
}

/// The library to start with: the last account's, or the guest's.
pub(super) fn load(platform: &dyn Platform) -> (Library, Account) {
    let read = |json: Option<String>| json.and_then(|json| Library::from_json(&json));
    let account = Account::default();
    let library = match platform.last_account() {
        Some(id) => {
            let library = read(platform.load_account(&id));
            account.id.replace(Some(id));
            library
        }
        None => read(platform.load()),
    };
    (library.unwrap_or_default(), account)
}

impl Inner {
    /// Write the library down in this browser, noting what the account doesn't have yet.
    pub(super) fn save(&self) {
        match &*self.account.id.borrow() {
            Some(id) => {
                let mut library = self.library.borrow_mut();
                library.note_changes(self.platform.now_ms());
                // With no room for it, the account still gets the changes.
                let _ = self.platform.save_account(id, &library.to_json());
            }
            None => self.platform.save(&self.library.borrow().to_json()),
        }
    }
}

impl AppState {
    pub fn keeping(&self) -> Keeping {
        match &*self.0.account.id.borrow() {
            Some(_) => Keeping::Account,
            None if self.0.account.answered.get() => Keeping::Guest,
            None => Keeping::Browser,
        }
    }

    pub fn can_upload_books(&self) -> bool {
        self.0.platform.can_upload_books()
    }
    pub fn upload_books(&self) {
        if let Some(account) = self.0.account.id.borrow().as_deref() {
            self.0.platform.upload_books(account);
        } else {
            self.sign_in();
        }
    }

    pub fn show_catalog_link(&self) -> bool {
        self.0.platform.show_catalog_link()
    }
    pub fn open_catalog(&self) {
        self.0.platform.open_catalog();
    }

    pub fn sign_in(&self) {
        self.0.platform.open_sign_in();
    }
    /// Whether to offer signing out here.
    pub fn can_sign_out(&self) -> bool {
        self.keeping() == Keeping::Account && self.0.platform.can_sign_out()
    }
    /// What plays is paused. This browser's copy stays for the next sign-in.
    pub fn sign_out(&self) {
        if self.is_playing() {
            self.toggle();
        }
        self.save();
        self.0.platform.sign_out();
    }

    /// The site can be reached (it loaded, the connection came back, the page was opened again):
    /// send what is waiting, and fetch what other devices did.
    pub fn site_ready(&self) {
        self.sync();
    }

    /// A native sign-in or sign-out replaced the connection. It discarded
    /// replies for the previous login, so do not wait on one here.
    pub fn connection_changed(&self) {
        self.0.account.in_flight.set(0);
        self.0.account.sent.borrow_mut().clear();
        self.site_ready();
    }

    pub fn connection_error(&self, message: &str) {
        self.tell(message);
    }

    /// Send any changes now.
    pub(super) fn send_changes(&self) {
        let account = &self.0.account;
        let recheck = account.recheck.get() && !self.is_playing();
        let waiting = account.id.borrow().is_some() && self.library().unconfirmed() > 0;
        if recheck || waiting {
            self.sync();
        }
    }

    /// Send the place now and then while it moves.
    pub(super) fn send_place(&self) {
        if self.now_ms() - self.0.account.sent_ms.get() >= SEND_EVERY_MS {
            self.send_changes();
        }
    }

    fn sync(&self) {
        let (account, now) = (&self.0.account, self.now_ms());
        let since = account.in_flight.get();
        if since > 0 && now - since < GIVE_UP_MS {
            account.again.set(true);
            return;
        }
        account.again.set(false);
        account.recheck.set(false);
        let message = {
            let id = account.id.borrow();
            let library = self.library();
            let request = Request {
                account: id.as_deref(),
                since: if id.is_some() { library.rev() } else { 0 },
                entries: match *id {
                    Some(_) => library.changes_to_send(),
                    None => Vec::new(),
                },
            };
            serde_json::to_string(&request).unwrap_or_default()
        };
        account.sent_ms.set(now);
        account.sent.replace(message.clone());
        if self.0.platform.send_sync(&message) {
            account.in_flight.set(now);
        }
    }

    /// The site's answer to `request`: its HTTP status (0 when it couldn't be reached) and body.
    pub fn site_replied(&self, request: &str, status: u16, body: &str) {
        let account = &self.0.account;
        if request.is_empty() || *account.sent.borrow() != request {
            return;
        }
        account.sent.borrow_mut().clear();
        account.in_flight.set(0);
        let more = match status {
            200 => serde_json::from_str(body).is_ok_and(|reply| self.take_reply(&reply)),
            401 => {
                self.signed_out();
                false
            }
            // Refused or unreachable: everything waits for the next change or `site_ready`.
            _ => false,
        };
        if account.again.replace(false) || more {
            self.sync();
        }
    }

    /// Take an answer in; returns whether to ask again at once.
    fn take_reply(&self, reply: &Reply) -> bool {
        let account = &self.0.account;
        account.answered.set(true);
        let same = account.id.borrow().as_deref() == Some(&reply.account);
        if !same {
            if self.is_playing() {
                account.recheck.set(true);
                return false;
            }
            // Then ask for what this account's copy here lacks.
            return self.switch_to(Some(&reply.account));
        }
        let held = self
            .current()
            .filter(|_| self.is_loaded() || self.is_playing());
        if let Some(at) = held.as_ref().filter(|_| self.is_playing()) {
            let library = self.library();
            if Library::is_removed_by(reply, &at.show) || library.is_revoiced_by(reply, &at.show) {
                account.recheck.set(true);
                return false;
            }
        }
        let now = self.now_ms();
        let books = || -> Vec<String> {
            let library = self.library();
            let books = library.shows.iter().filter_map(|show| show.read_aloud());
            books.map(str::to_string).collect()
        };
        let voice = || {
            let library = self.library();
            let show = held.as_ref().and_then(|at| library.show(&at.show));
            show.map(|show| show.voice.clone())
        };
        let (had, sounding) = (books(), voice());
        let (taken, before, moved, left) = {
            let mut library = self.0.library.borrow_mut();
            library.note_changes(now);
            let before = library.unconfirmed();
            let taken = library.take(reply);
            // Only once all of the account's is here can the guest's be fitted into it.
            let moved = !reply.more && library.settle_in();
            // The player holds this one, playing or paused: what is shown must be what sounds.
            if let Some(at) = held.clone().filter(|at| library.show(&at.show).is_some()) {
                library.current = Some(at);
            }
            library.note_changes(now);
            (taken, before, moved, library.unconfirmed())
        };
        let still = books();
        for book in had.iter().filter(|book| !still.contains(book)) {
            self.0.platform.forget_reading(book);
        }
        // Another voice's sound has its places elsewhere.
        if held.is_some() && (self.current() != held || voice() != sounding) {
            self.unload();
        }
        if taken.anything || moved {
            self.follow_along(taken);
        }
        self.save();
        if taken.anything || moved {
            self.changed();
        }
        if taken.shows || moved {
            self.refresh_stale();
        }
        // Only progress asks again at once: a change the site won't take must not make a loop.
        reply.more || (left > 0 && (moved || taken.lost || left < before))
    }

    /// Another device was listening: hold what it did last, unless something plays here.
    fn follow_along(&self, taken: Taken) {
        if self.current().is_none() {
            self.unload();
        }
        if self.is_playing() {
            return;
        }
        let latest = {
            let library = self.library();
            library.in_progress().into_iter().next()
        };
        let held = self.current();
        if taken.places && latest != held {
            self.unload();
            let mut library = self.0.library.borrow_mut();
            library.current = latest;
            library.playing_list = None;
        } else if self.library().current.is_none() {
            self.0.library.borrow_mut().current = latest;
        }
        self.show_saved_place();
        // A different narrator may reach this passage at a different time.
        // Reopen paused speech at the incoming text anchor on the next play.
        if taken.places && self.0.reader.cursor.get().is_some() {
            self.unload();
            self.show_saved_place();
        } else {
            self.move_to_place();
        }
        if self.current().is_none() && self.screen() == super::Screen::Playing {
            self.back();
        }
    }

    /// Show the copy of `id`, or the guest's. A guest's library goes along into the account's
    /// copy; when this browser has no room to save that, nothing changes and this returns false.
    fn switch_to(&self, id: Option<&str>) -> bool {
        self.keep_place();
        self.save();
        let (account, platform) = (&self.0.account, &self.0.platform);
        let was_guest = account.id.borrow().is_none();
        let kept = match id {
            Some(id) => platform.load_account(id),
            None => platform.load(),
        };
        let kept = kept.and_then(|json| Library::from_json(&json));
        let mut next = kept.unwrap_or_default();
        if let (Some(id), true) = (id, was_guest && !self.library().is_empty()) {
            next.claim(self.library().clone());
            // Emptied first, which makes the room, and put back if there still is none.
            platform.save(&Library::default().to_json());
            if !platform.save_account(id, &next.to_json()) {
                self.save();
                return false;
            }
        }
        self.unload();
        self.0.previous.take();
        self.0.library.replace(next);
        account.id.replace(id.map(str::to_string));
        platform.set_last_account(id);
        self.save();
        self.show_saved_place();
        self.open_tab(super::Screen::Home);
        self.refresh_stale();
        true
    }

    /// Nobody is signed in. The account's copy stays in this browser, with any changes it hasn't
    /// confirmed, for when they sign in again.
    fn signed_out(&self) {
        let account = &self.0.account;
        if !account.answered.replace(true) {
            self.changed();
        }
        if account.id.borrow().is_none() {
            return;
        }
        if self.is_playing() {
            account.recheck.set(true);
            return;
        }
        self.switch_to(None);
    }
}
