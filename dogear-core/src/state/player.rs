//! Playback: starting, resuming where you were, what comes next, speed and the sleep timer.

use std::cell::Cell;

use agg_gui::animation::request_draw;

use super::{AppState, Screen};
use crate::model::{resume_at, EpisodeRef, Kind, Progress, NEARLY_DONE_SECS};
use crate::platform::Track;
use crate::shelf::with_voice;

/// How often the place is saved while playing.
const SAVE_EVERY_MS: i64 = 5_000;
/// How many chapters of a book read aloud are made ahead.
const READ_AHEAD: usize = 2;
/// Music with less than this left counts as heard; a song can be shorter than two minutes.
const SONG_DONE_SECS: f64 = 3.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sleep {
    #[default]
    Off,
    /// Pause at `at_ms`, set as so many `minutes`.
    At {
        minutes: i64,
        at_ms: i64,
    },
    EndOfEpisode,
}

#[derive(Default)]
pub(super) struct Playback {
    playing: Cell<bool>,
    /// Waiting for sound to arrive.
    waiting: Cell<bool>,
    /// The platform holds the current track (after a reload it doesn't).
    loaded: Cell<bool>,
    pub(super) pos: Cell<f64>,
    secs: Cell<f64>,
    saved_ms: Cell<i64>,
    sleep: Cell<Sleep>,
}

impl AppState {
    pub fn is_playing(&self) -> bool {
        self.0.playback.playing.get()
    }
    pub fn is_waiting(&self) -> bool {
        self.0.playback.waiting.get()
    }
    pub fn position(&self) -> f64 {
        self.0.playback.pos.get()
    }
    pub fn duration(&self) -> f64 {
        self.0.playback.secs.get()
    }
    /// How much of the book that plays is left, at the speed it is playing.
    pub fn book_left(&self) -> Option<f64> {
        let left = self
            .library()
            .book_left(&self.current()?, self.position())?;
        Some(left / self.speed())
    }
    pub fn sleep(&self) -> Sleep {
        self.0.playback.sleep.get()
    }
    pub fn current(&self) -> Option<EpisodeRef> {
        self.library().current.clone()
    }

    /// Show the saved episode and place without loading any sound.
    pub(super) fn show_saved_place(&self) {
        let library = self.library();
        let Some(at) = library.current.clone() else {
            self.0.reader.cursor.set(None);
            self.0.playback.pos.set(0.0);
            self.0.playback.secs.set(0.0);
            return;
        };
        let progress = library.progress(&at);
        self.0.reader.cursor.set(library.cursor(&at));
        self.0.playback.pos.set(progress.pos);
        let secs = match library.find(&at) {
            Some((show, episode)) => library.secs_of(show, episode),
            None => progress.secs,
        };
        self.0.playback.secs.set(secs);
    }

    /// Play `at` from where you left it. What follows is its own show's.
    pub fn play(&self, at: &EpisodeRef) {
        self.0.library.borrow_mut().playing_list = None;
        self.play_within(at);
    }

    /// Play `at`, leaving what follows as it is.
    pub(super) fn play_within(&self, at: &EpisodeRef) {
        if self.current().as_ref() == Some(at) {
            if !self.is_playing() {
                self.toggle();
            }
            return;
        }
        self.keep_place();
        self.start(at);
    }

    /// Start `at` afresh, though it is already the current one.
    pub(super) fn play_again(&self, at: &EpisodeRef) {
        self.start(at);
    }

    fn start(&self, at: &EpisodeRef) {
        self.load_track(at, false);
    }
    pub(super) fn start_at_bookmark(&self, at: &EpisodeRef) {
        self.load_track(at, true);
    }
    fn load_track(&self, at: &EpisodeRef, explicit: bool) {
        let now = self.now_ms();
        let mut library = self.0.library.borrow_mut();
        let progress = library.progress(at);
        let Some((show, episode)) = library.find(at) else {
            return;
        };
        let cursor = library.cursor(at);
        let start = match show.kind {
            _ if explicit || cursor.is_some() => progress.pos,
            Kind::Album if progress.done => 0.0,
            Kind::Album => progress.pos,
            _ => resume_at(progress, now),
        };
        let secs = library.secs_of(show, episode);
        let next = match show.read_aloud() {
            Some(_) => {
                let rest = show.episodes.iter().skip_while(|e| e.id != at.episode);
                rest.skip(1)
                    .take(READ_AHEAD)
                    .map(|e| with_voice(&e.media, library.narrator(show)))
                    .collect()
            }
            None => Vec::new(),
        };
        let track = Track {
            cursor,
            media: with_voice(&episode.media, library.narrator(show)),
            next,
            start,
            secs,
            speed: show.speed,
            title: episode.title.clone(),
            show: show.title.clone(),
            art: show.art.clone(),
        };
        if library.modes.get(&at.show) == Some(&super::BookMode::Read) {
            library
                .modes
                .insert(at.show.clone(), super::BookMode::Listen);
        }
        self.0.reader.cursor.set(cursor);
        if !explicit {
            library.hold(at);
        }
        drop(library);
        let playback = &self.0.playback;
        playback.pos.set(start);
        playback.secs.set(secs);
        playback.loaded.set(true);
        playback.playing.set(true);
        playback.waiting.set(true);
        self.0.notice.replace(None);
        self.readied();
        self.stop_sample();
        self.0.platform.play(&track);
        self.saved_change();
    }

    /// The play and pause button.
    pub fn toggle(&self) {
        let playback = &self.0.playback;
        let Some(at) = self.current() else { return };
        if self.book_mode() == super::BookMode::Read {
            self.set_book_mode(super::BookMode::Along);
            return;
        }
        if playback.playing.get() {
            self.0.platform.pause();
        } else if playback.loaded.get() {
            let back = resume_at(self.library().progress(&at), self.now_ms());
            if self.0.reader.cursor.get().is_none()
                && back < playback.pos.get()
                && back > 0.0
                && !self.is_music(&at)
            {
                self.0.platform.seek(back);
            }
            // Also while its sound is still on its way, so that the next tap pauses.
            playback.playing.set(true);
            self.stop_sample();
            self.0.platform.resume();
        } else {
            self.start(&at);
        }
    }

    pub fn seek(&self, pos: f64) {
        let playback = &self.0.playback;
        let end = playback.secs.get();
        let pos = if end > 0.0 {
            pos.clamp(0.0, end)
        } else {
            pos.max(0.0)
        };
        self.0.reader.cursor.set(None);
        playback.pos.set(pos);
        if playback.loaded.get() {
            self.0.platform.seek(pos);
        }
        self.keep_place();
        self.save();
        self.send_changes();
        request_draw();
    }
    pub fn skip_back(&self) {
        // Read first: `seek` writes to the library, which must not be held open here.
        let secs = self.library().settings.back_secs;
        self.seek(self.position() - secs);
    }
    pub fn skip_forward(&self) {
        let secs = self.library().settings.forward_secs;
        self.seek(self.position() + secs);
    }

    /// The current show's speed.
    pub fn speed(&self) -> f64 {
        let library = self.library();
        let show = library
            .current
            .as_ref()
            .and_then(|at| library.show(&at.show));
        show.map_or(1.0, |s| s.speed)
    }
    /// Set the current show's speed, remembered for that show.
    pub fn set_speed(&self, speed: f64) {
        let Some(at) = self.current() else { return };
        // Whole twentieths, so repeated steps stay on 1.05, 1.1, ...
        let speed = ((speed * 20.0).round() / 20.0).clamp(0.5, 3.0);
        if let Some(show) = self.0.library.borrow_mut().show_mut(&at.show) {
            show.speed = speed;
        }
        self.0.platform.set_speed(speed);
        self.saved_change();
    }

    /// Step the timer: off, 15, 30, 45, 60 minutes, the end of this episode, off.
    pub fn next_sleep(&self) {
        let sleep = &self.0.playback.sleep;
        let minutes = match sleep.get() {
            Sleep::Off => 15,
            Sleep::At { minutes: 60, .. } => {
                sleep.set(Sleep::EndOfEpisode);
                return request_draw();
            }
            Sleep::At { minutes, .. } => minutes + 15,
            Sleep::EndOfEpisode => {
                sleep.set(Sleep::Off);
                return request_draw();
            }
        };
        let at_ms = self.now_ms() + minutes * 60_000;
        sleep.set(Sleep::At { minutes, at_ms });
        request_draw();
    }

    /// Write down where the current episode is.
    pub(super) fn keep_place(&self) {
        let Some(at) = self.current() else { return };
        let playback = &self.0.playback;
        let (pos, secs) = (playback.pos.get(), playback.secs.get());
        // An explicit page turn to the start is a bookmark too.
        if pos <= 0.0
            && self.0.reader.cursor.get().is_none()
            && self.library().progress(&at).at_ms == 0
        {
            return;
        }
        let near = if self.is_music(&at) {
            SONG_DONE_SECS
        } else {
            NEARLY_DONE_SECS
        };
        let done = self.0.reader.cursor.get().is_none()
            && self.book_mode() != super::BookMode::Read
            && secs > 0.0
            && pos >= secs - near.min(secs / 2.0);
        let at_ms = self.now_ms().max(self.library().progress(&at).at_ms);
        let progress = Progress {
            pos,
            secs,
            done,
            at_ms,
        };
        let mut library = self.0.library.borrow_mut();
        library.set_progress(&at, progress);
        if let Some(cursor) = self.0.reader.cursor.get() {
            library.cursors.insert(at.key(), (at_ms, cursor));
        } else {
            library.cursors.remove(&at.key());
        }
        playback.saved_ms.set(at_ms);
    }

    /// Whether the player holds the current episode's sound, playing or paused.
    pub(super) fn is_loaded(&self) -> bool {
        self.0.playback.loaded.get()
    }

    /// Stop the sound and let go of it.
    pub(super) fn unload(&self) {
        let playback = &self.0.playback;
        if playback.loaded.replace(false) {
            self.0.platform.stop();
        }
        playback.playing.set(false);
        playback.waiting.set(false);
    }

    /// Move a paused sound to the place shown, which another device may have moved.
    pub(super) fn move_to_place(&self) {
        if self.0.playback.loaded.get() {
            self.0.platform.seek(self.position());
        }
    }

    /// Empty the player, keeping the place.
    pub(super) fn let_go(&self) {
        self.keep_place();
        self.unload();
        {
            let mut library = self.0.library.borrow_mut();
            library.current = None;
            library.playing_list = None;
        }
        if self.screen() == Screen::Playing {
            self.back();
        }
    }

    // What the audio reports.

    pub fn audio_time(&self, pos: f64, secs: f64) {
        self.narrated_time(pos, secs, None);
    }
    pub fn narrated_time(&self, pos: f64, secs: f64, cursor: Option<f64>) {
        let playback = &self.0.playback;
        if !playback.loaded.get() || !pos.is_finite() {
            return;
        }
        self.0
            .reader
            .cursor
            .set(cursor.filter(|c| c.is_finite() && *c >= 0.));
        playback.pos.set(pos);
        if secs.is_finite() && secs > 0.0 {
            playback.secs.set(secs);
        }
        let now = self.now_ms();
        if matches!(playback.sleep.get(), Sleep::At { at_ms, .. } if now >= at_ms)
            && playback.playing.get()
        {
            playback.sleep.set(Sleep::Off);
            self.0.platform.pause();
        }
        if now - playback.saved_ms.get() >= SAVE_EVERY_MS {
            self.keep_place();
            self.save();
            self.send_place();
        }
        request_draw();
    }

    pub fn audio_playing(&self) {
        self.0.playback.playing.set(true);
        self.0.playback.waiting.set(false);
        self.readied();
        self.changed();
    }

    pub fn audio_waiting(&self) {
        self.0.playback.waiting.set(true);
        request_draw();
    }

    pub fn audio_paused(&self) {
        if !self.0.playback.loaded.get() {
            return;
        }
        self.0.playback.playing.set(false);
        self.0.playback.waiting.set(false);
        self.keep_place();
        self.saved_change();
    }

    /// The episode reached its end: finish it and go on to what comes next, if anything.
    pub fn audio_ended(&self) {
        let Some(at) = self.current() else { return };
        let playback = &self.0.playback;
        let next = self.library().after(&at);
        let progress = Progress {
            pos: 0.0,
            secs: playback.secs.get(),
            done: true,
            at_ms: self.now_ms(),
        };
        self.0.library.borrow_mut().set_progress(&at, progress);
        playback.playing.set(false);
        playback.waiting.set(false);
        playback.loaded.set(false);
        playback.pos.set(0.0);
        let sleeping = playback.sleep.get() == Sleep::EndOfEpisode;
        if sleeping {
            playback.sleep.set(Sleep::Off);
        }
        match next {
            Some(next) if !sleeping => self.start(&next),
            // Ready for next time, but not playing.
            Some(next) => {
                self.0.library.borrow_mut().hold(&next);
                self.show_saved_place();
                self.saved_change();
            }
            None => {
                {
                    let mut library = self.0.library.borrow_mut();
                    library.current = None;
                    library.playing_list = None;
                }
                if self.screen() == Screen::Playing {
                    self.back();
                }
                self.saved_change();
            }
        }
    }

    pub fn audio_failed(&self) {
        let playback = &self.0.playback;
        for flag in [&playback.playing, &playback.waiting, &playback.loaded] {
            flag.set(false);
        }
        self.keep_place();
        self.save();
        let needs_voice = self.current().is_some_and(|at| {
            self.library()
                .show(&at.show)
                .is_some_and(|s| s.read_aloud().is_some())
        });
        if needs_voice && self.keeping() == super::Keeping::Guest {
            self.tell("Sign in from Library to download voices. Your place is kept.");
        } else {
            self.tell("That didn't play. Your place is kept. Press play to try again.");
        }
    }

    /// The page is going away or to the background.
    pub fn page_hidden(&self) {
        if self.0.playback.loaded.get() {
            self.keep_place();
        }
        self.save();
        self.send_changes();
    }
}
