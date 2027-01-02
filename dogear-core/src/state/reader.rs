//! One text location across silent reading, narration and the synchronized page.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{AppState, Screen};
use crate::model::{EpisodeRef, Kind, Progress};

#[derive(Debug, Default, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BookMode {
    Read,
    Along,
    #[default]
    Listen,
}

#[derive(Default)]
pub(super) struct Reader {
    requested: RefCell<Option<EpisodeRef>>,
    ticket: Cell<u32>,
    text: RefCell<Option<Rc<Vec<String>>>>,
    pub(super) cursor: Cell<Option<f64>>,
}

impl AppState {
    pub fn book_mode(&self) -> BookMode {
        let lib = self.library();
        lib.current
            .as_ref()
            .and_then(|at| lib.modes.get(&at.show))
            .copied()
            .unwrap_or_default()
    }

    pub fn set_book_mode(&self, mode: BookMode) {
        let Some(at) = self.current() else { return };
        if self
            .library()
            .show(&at.show)
            .and_then(|s| s.read_aloud())
            .is_none()
        {
            return;
        }
        let was = self.book_mode();
        if was == mode {
            return;
        }
        self.keep_place();
        self.0.library.borrow_mut().modes.insert(at.show, mode);
        if mode == BookMode::Read {
            if self.is_playing() {
                self.0.platform.pause();
                self.audio_paused();
            }
        } else if was == BookMode::Read && !self.is_playing() {
            self.toggle();
        }
        self.saved_change();
    }

    /// Open a book without ever asking the device for a voice.
    pub fn read_book(&self, at: &EpisodeRef) {
        if !self
            .library()
            .find(at)
            .is_some_and(|(show, _)| show.read_aloud().is_some())
        {
            return;
        }
        if self.current().as_ref() != Some(at) {
            self.keep_place();
            self.unload();
            let mut lib = self.0.library.borrow_mut();
            lib.current = Some(at.clone());
            lib.playing_list = None;
            drop(lib);
            self.show_saved_place();
        }
        self.set_book_mode(BookMode::Read);
        self.open(Screen::Playing);
        self.save();
    }

    /// None while loading, an empty vector on failure. A slow old chapter cannot replace a new one.
    pub fn passages(&self) -> Option<Rc<Vec<String>>> {
        let at = self.current()?;
        let reader = &self.0.reader;
        if reader.requested.borrow().as_ref() != Some(&at) {
            let lib = self.library();
            let book = lib.show(&at.show)?.read_aloud()?;
            let ticket = reader.ticket.get().wrapping_add(1);
            reader.ticket.set(ticket);
            reader.text.replace(None);
            reader.requested.replace(Some(at.clone()));
            self.0.platform.request_text(book, &at.episode, ticket);
        }
        reader.text.borrow().clone()
    }

    pub fn chapter_text(&self, ticket: u32, passages: Vec<String>) {
        let reader = &self.0.reader;
        if reader.ticket.get() != ticket {
            return;
        }
        if *reader.requested.borrow() != self.current() {
            reader.requested.replace(None);
            return;
        }
        // Coming back from the next chapter should resume on the last passage,
        // not seek past the end and immediately advance again.
        if !passages.is_empty()
            && self.book_mode() == BookMode::Read
            && self.duration() > 0.
            && self.position() >= self.duration()
        {
            self.0.reader.cursor.set(Some((passages.len() - 1) as f64));
            self.keep_place();
            self.save();
        }
        reader.text.replace(Some(Rc::new(passages)));
        self.changed();
    }

    pub fn retry_text(&self) {
        self.0.reader.requested.replace(None);
        self.changed();
    }

    pub fn text_size(&self) -> f64 {
        self.library().settings.text_size.clamp(15, 29) as f64
    }

    pub fn resize_text(&self, delta: i32) {
        let size = (self.text_size() as i32 + delta).clamp(15, 29);
        self.0.library.borrow_mut().settings.text_size = size;
        self.save();
        self.changed();
    }

    // A fractional passage is independent of the font, window size and voice.
    pub fn cursor(&self, text: &[String]) -> f64 {
        if let Some(c) = self.0.reader.cursor.get() {
            return c;
        }
        Self::cursor_at(text, self.position() / self.duration().max(1.))
    }
    pub(crate) fn cursor_at(text: &[String], fraction: f64) -> f64 {
        let mut left = text.iter().map(String::len).sum::<usize>() as f64 * fraction.clamp(0., 1.);
        for (i, p) in text.iter().enumerate() {
            if left < p.len() as f64 {
                return i as f64 + left / p.len() as f64;
            }
            left -= p.len() as f64;
        }
        (text.len() as f64 - 0.000001).max(0.)
    }

    pub fn turn_page(&self, cursor: f64) {
        if self.book_mode() == BookMode::Listen {
            return;
        }
        let Some(text) = self.passages() else { return };
        if !(0.0..text.len() as f64).contains(&cursor) {
            return;
        }
        let index = cursor as usize;
        let before = text[..index].iter().map(String::len).sum::<usize>() as f64
            + cursor.fract() * text[index].len() as f64;
        let fraction = before / text.iter().map(String::len).sum::<usize>().max(1) as f64;
        let resume = self.is_playing();
        self.unload();
        self.0.reader.cursor.set(Some(cursor));
        self.0.playback.pos.set(self.duration() * fraction);
        self.keep_place();
        if let Some(at) = self.current().filter(|_| resume) {
            self.start_at_bookmark(&at);
        } else {
            self.saved_change();
        }
    }

    pub fn adjacent_chapter(&self, forward: bool) {
        if self.book_mode() == BookMode::Listen {
            return;
        }
        let Some(at) = self.current() else { return };
        let lib = self.library();
        let Some(show) = lib.show(&at.show) else {
            return;
        };
        let Some(i) = show.episodes.iter().position(|e| e.id == at.episode) else {
            return;
        };
        let target = if forward { i + 1 } else { i.wrapping_sub(1) };
        let next = show
            .episodes
            .get(target)
            .map(|ep| EpisodeRef::new(&at.show, &ep.id));
        let previous_text = if !forward && self.book_mode() == BookMode::Along {
            next.as_ref().and_then(|ep| {
                show.read_aloud()
                    .map(|book| self.preview_text(book, &ep.episode))
            })
        } else {
            None
        };
        drop(lib);
        let resume = self.is_playing();
        if forward {
            self.0.library.borrow_mut().set_progress(
                &at,
                Progress {
                    pos: 0.,
                    secs: self.duration(),
                    done: true,
                    at_ms: self.now_ms(),
                },
            );
        } else {
            self.keep_place();
        }
        if let Some(next) = next {
            self.unload();
            self.0.library.borrow_mut().current = Some(next.clone());
            self.show_saved_place();
            let (position, cursor) = if forward {
                (0., Some(0.))
            } else if let Some(text) = previous_text {
                // Start the last passage, never seek a playing track to its end.
                let total = text.iter().map(String::len).sum::<usize>();
                if let Some(last) = text.last().filter(|_| total > 0) {
                    (
                        self.duration() * (total - last.len()) as f64 / total as f64,
                        Some((text.len() - 1) as f64),
                    )
                } else {
                    ((self.duration() - 15.).max(0.), None)
                }
            } else {
                (self.duration(), None)
            };
            self.0.playback.pos.set(position);
            self.0.reader.cursor.set(cursor);
            self.keep_place();
            if resume {
                self.start_at_bookmark(&next);
                return;
            }
        } else if forward {
            self.unload();
            self.0.library.borrow_mut().current = None;
            self.back();
        }
        self.saved_change();
    }

    pub fn book_line(&self, pos: f64) -> Option<(String, String)> {
        let lib = self.library();
        let at = lib.current.as_ref()?;
        let show = lib.show(&at.show).filter(|s| s.kind == Kind::Book)?;
        let n = show.episodes.iter().position(|e| e.id == at.episode)? + 1;
        let total = show.episodes.len();
        let percent = |fraction: f64| {
            let pct = (fraction * 100.).clamp(0., 100.);
            if pct > 0. && pct < 1. {
                "Book <1%".into()
            } else {
                format!("Book {pct:.0}%")
            }
        };
        let label = match (lib.book_secs(&at.show), lib.book_left(at, pos)) {
            (Some(all), Some(left)) => percent(1. - left / all),
            _ if total == 1 && self.duration() > 0. => percent(pos / self.duration()),
            _ => format!("Book {n} of {total}"),
        };
        Some((format!("Ch. {n}"), label))
    }
}
