//! The library: the shows you follow, how far you are in each episode, and your queue.
//!
//! Everything here is plain data with rules and no I/O. [`Library`] is also the saved format
//! (JSON). Times are Unix milliseconds. [`crate::sync`] merges two devices' copies.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::playlists::{ListPlace, Playlist};

/// An episode with less than this left counts as finished.
pub const NEARLY_DONE_SECS: f64 = 20.0;
/// Episodes of a podcast kept in the saved library (more may be in memory).
pub const SAVED_EPISODES: usize = 40;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// How long a new episode stays on the home screen's list.
const NEW_FOR_MS: i64 = 14 * DAY_MS;
/// The most new episodes home lists.
const MAX_NEW: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Newest first; each episode stands alone.
    Podcast,
    /// Chapters in order; finishing one leads to the next.
    Book,
    /// Tracks of music in order, played again as often as you like.
    Album,
}

impl Kind {
    /// Whether finishing one part leads to the next.
    pub fn goes_on(self) -> bool {
        self != Self::Podcast
    }
}

/// Where a show's list of episodes comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Apple's directory, which lists recent episodes for web pages whose feed we can't read.
    Apple { id: u64 },
    /// The show's own feed; the show's id is its address.
    Feed,
    /// An audiobook on the Internet Archive.
    Archive { id: String },
    /// One entry of a list kept beside the page ([`crate::shelf`]): the site's own music, or a
    /// book this device reads aloud.
    Shelf { list: String, id: String },
    /// Nothing to refresh: your own files, or one linked file.
    Fixed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    /// None on older libraries or when these notes didn't fit the local cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Unique within its show, and the same on every device.
    pub id: String,
    pub title: String,
    /// A web address, or `file:<key>` for a file kept in this browser.
    pub media: String,
    /// Length in seconds, 0 when unknown.
    #[serde(default)]
    pub secs: f64,
    /// 0 when unknown.
    #[serde(default)]
    pub published_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Show {
    /// The feed's address, `archive:<id>`, `shelf:<list>#<id>`, `link:<address>` or `files:<time added>`.
    pub id: String,
    pub kind: Kind,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub art: String,
    pub source: Source,
    /// Playback speed, remembered for each show.
    #[serde(default = "normal_speed")]
    pub speed: f64,
    /// Who reads it, by [`crate::shelf::VOICES`]' ids, for a book read aloud; empty is the first.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub voice: String,
    /// Podcasts newest first, books in reading order.
    #[serde(default)]
    pub episodes: Vec<Episode>,
    #[serde(default)]
    pub refreshed_ms: i64,
}

pub(crate) fn normal_speed() -> f64 {
    1.0
}

/// Names one episode of one show.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EpisodeRef {
    pub show: String,
    pub episode: String,
}

impl EpisodeRef {
    pub fn new(show: &str, episode: &str) -> Self {
        Self {
            show: show.into(),
            episode: episode.into(),
        }
    }
    pub(crate) fn key(&self) -> String {
        format!("{}\n{}", self.show, self.episode)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub pos: f64,
    /// The length the player measured, which beats the feed's claim.
    pub secs: f64,
    pub done: bool,
    pub at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub back_secs: f64,
    pub forward_secs: f64,
    pub text_size: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            back_secs: 15.0,
            forward_secs: 30.0,
            text_size: 19,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub shows: Vec<Show>,
    /// By [`EpisodeRef::key`].
    pub(crate) progress: HashMap<String, Progress>,
    pub(crate) modes: HashMap<String, crate::state::BookMode>,
    /// Synced text anchors, valid only for the matching progress timestamp.
    pub(crate) cursors: HashMap<String, (i64, f64)>,
    pub queue: Vec<EpisodeRef>,
    pub playlists: Vec<Playlist>,
    /// The playlist being played, on this device.
    pub(crate) playing_list: Option<ListPlace>,
    /// What the player holds, playing or not.
    pub current: Option<EpisodeRef>,
    pub settings: Settings,
    /// What the person's account is known to hold; empty for a guest.
    pub(crate) ledger: crate::sync::Ledger,
}

impl Library {
    pub(crate) fn narrator<'a>(&'a self, show: &'a Show) -> &'a str {
        &show.voice
    }

    pub fn show(&self, id: &str) -> Option<&Show> {
        self.shows.iter().find(|s| s.id == id)
    }
    pub fn show_mut(&mut self, id: &str) -> Option<&mut Show> {
        self.shows.iter_mut().find(|s| s.id == id)
    }
    pub fn find(&self, at: &EpisodeRef) -> Option<(&Show, &Episode)> {
        let show = self.show(&at.show)?;
        let episode = show.episodes.iter().find(|e| e.id == at.episode)?;
        Some((show, episode))
    }
    pub fn progress(&self, at: &EpisodeRef) -> Progress {
        self.progress.get(&at.key()).copied().unwrap_or_default()
    }
    pub(crate) fn cursor(&self, at: &EpisodeRef) -> Option<f64> {
        let place = self.progress(at);
        self.cursors
            .get(&at.key())
            .filter(|(stamp, _)| *stamp == place.at_ms && !place.done)
            .map(|(_, c)| *c)
    }
    pub fn set_progress(&mut self, at: &EpisodeRef, progress: Progress) {
        self.progress.insert(at.key(), progress);
    }

    /// Follow `show`, or take its fresh episodes if it is already followed.
    pub fn add_show(&mut self, show: Show) {
        if self.show(&show.id).is_some() {
            // A search result comes with no episodes yet; it must not empty the list we have.
            if show.episodes.is_empty() {
                return;
            }
            self.refreshed(&show.id, show.episodes, show.refreshed_ms);
        } else {
            self.shows.push(show);
        }
    }

    /// Take a show's fresh list. Episodes it no longer lists stay while you are in the middle of
    /// one or have it queued, so a feed that drops old episodes can't take your place away.
    pub fn refreshed(&mut self, id: &str, mut fresh: Vec<Episode>, now_ms: i64) {
        let Some(show) = self.show(id) else { return };
        let missing: Vec<Episode> = show
            .episodes
            .iter()
            .filter(|old| !fresh.iter().any(|e| e.id == old.id))
            .filter(|old| self.is_kept(id, old))
            .cloned()
            .collect();
        fresh.extend(missing);
        if let Some(show) = self.show_mut(id) {
            show.episodes = fresh;
            show.refreshed_ms = now_ms;
        }
    }

    fn is_kept(&self, show: &str, episode: &Episode) -> bool {
        let at = EpisodeRef::new(show, &episode.id);
        let p = self.progress(&at);
        (p.pos > 0.0 && !p.done) || self.queue.contains(&at) || self.current.as_ref() == Some(&at)
    }

    /// Stop following a show, with everything remembered about it.
    pub fn remove_show(&mut self, id: &str) -> Option<Show> {
        let index = self.shows.iter().position(|s| s.id == id)?;
        let show = self.shows.remove(index);
        // Its feed may no longer list everything you heard of it.
        let prefix = EpisodeRef::new(id, "").key();
        self.modes.remove(id);
        self.cursors.retain(|key, _| !key.starts_with(&prefix));
        self.progress.retain(|key, _| !key.starts_with(&prefix));
        self.queue.retain(|at| at.show != id);
        for list in &mut self.playlists {
            list.songs.retain(|at| at.show != id);
        }
        if self.current.as_ref().is_some_and(|at| at.show == id) {
            self.current = None;
        }
        Some(show)
    }

    /// What you are in the middle of, latest first: one entry for each started episode, and one
    /// for each book, at the chapter you have reached.
    pub fn in_progress(&self) -> Vec<EpisodeRef> {
        let mut found: Vec<(i64, EpisodeRef)> = Vec::new();
        for show in &self.shows {
            let started = show.episodes.iter().enumerate().filter_map(|(i, e)| {
                let at = EpisodeRef::new(&show.id, &e.id);
                let p = self.progress(&at);
                (p.at_ms > 0).then_some((i, at, p))
            });
            match show.kind {
                Kind::Podcast => found.extend(
                    started
                        .filter(|(_, _, p)| !p.done && p.pos > 0.0)
                        .map(|(_, at, p)| (p.at_ms, at)),
                ),
                Kind::Book | Kind::Album => {
                    let Some((i, at, p)) = started.max_by_key(|(i, _, p)| (p.at_ms, *i)) else {
                        continue;
                    };
                    if !p.done {
                        found.push((p.at_ms, at));
                    } else if let Some(next) = show.episodes.get(i + 1) {
                        found.push((p.at_ms, EpisodeRef::new(&show.id, &next.id)));
                    }
                }
            }
        }
        found.sort_by_key(|(at_ms, _)| std::cmp::Reverse(*at_ms));
        found.into_iter().map(|(_, at)| at).collect()
    }

    /// Recent episodes of your podcasts that you have not started, newest first.
    pub fn new_episodes(&self, now_ms: i64) -> Vec<EpisodeRef> {
        let mut found: Vec<(i64, EpisodeRef)> = Vec::new();
        for show in self.shows.iter().filter(|s| s.kind == Kind::Podcast) {
            for e in &show.episodes {
                let at = EpisodeRef::new(&show.id, &e.id);
                if e.published_ms > now_ms - NEW_FOR_MS && self.progress(&at).at_ms == 0 {
                    found.push((e.published_ms, at));
                }
            }
        }
        found.sort_by_key(|(published, _)| std::cmp::Reverse(*published));
        found.truncate(MAX_NEW);
        found.into_iter().map(|(_, at)| at).collect()
    }

    /// What plays when `at` ends: your queue first, then the playlist being played, or a book's
    /// next chapter. A podcast stops, and so does a playlist at its end, because nothing plays that you didn't ask for.
    pub fn after(&self, at: &EpisodeRef) -> Option<EpisodeRef> {
        let queued = self
            .queue
            .iter()
            .find(|q| *q != at && self.find(q).is_some());
        if let Some(next) = queued {
            return Some(next.clone());
        }
        if let Some(next) = self.next_in_list() {
            return next;
        }
        let show = self.show(&at.show).filter(|s| s.kind.goes_on())?;
        let index = show.episodes.iter().position(|e| e.id == at.episode)?;
        let next = show.episodes.get(index + 1)?;
        Some(EpisodeRef::new(&show.id, &next.id))
    }

    /// The library as saved: long podcasts cut to their newest episodes and the ones in use, so
    /// it fits a browser's few megabytes of storage.
    pub fn to_json(&self) -> String {
        let mut saved = self.clone();
        saved.trim();
        serde_json::to_string(&saved).unwrap_or_default()
    }

    fn trim(&mut self) {
        let mut shows = std::mem::take(&mut self.shows);
        for show in shows.iter_mut().filter(|s| s.kind == Kind::Podcast) {
            let mut index = 0;
            // Keep recent notes handy without filling browser storage with entire feeds.
            let mut remaining = 8192usize;
            show.episodes.retain_mut(|e| {
                if let Some(notes) = &e.notes {
                    if notes.len() > remaining {
                        e.notes = None;
                    } else {
                        remaining -= notes.len();
                    }
                }
                index += 1;
                index <= SAVED_EPISODES || self.is_kept(&show.id, e)
            });
        }
        self.shows = shows;
        if let Some(arriving) = self.ledger.arriving() {
            arriving.trim();
        }
    }

    pub fn from_json(json: &str) -> Option<Self> {
        let mut library: Self = serde_json::from_str(json).ok()?;
        library.ledger.read_by_this_build();
        Some(library)
    }
}

/// Where to resume someone talking: a little earlier the longer you were away, to pick up the thread.
pub fn resume_at(progress: Progress, now_ms: i64) -> f64 {
    if progress.done {
        return 0.0;
    }
    let away_secs = (now_ms - progress.at_ms) / 1000;
    let back = match away_secs {
        i64::MIN..60 => 0.0,
        60..3600 => 3.0,
        _ => 10.0,
    };
    (progress.pos - back).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn show(id: &str, kind: Kind, episodes: usize) -> Show {
        Show {
            id: id.into(),
            kind,
            title: id.into(),
            author: String::new(),
            art: String::new(),
            source: Source::Feed,
            speed: 1.0,
            voice: String::new(),
            episodes: (0..episodes)
                .map(|i| Episode {
                    notes: None,
                    id: format!("e{i}"),
                    title: format!("Episode {i}"),
                    media: format!("https://example.com/{i}.mp3"),
                    secs: 600.0,
                    published_ms: NOW - i as i64 * DAY_MS,
                })
                .collect(),
            refreshed_ms: 0,
        }
    }
    fn at(show: &str, i: usize) -> EpisodeRef {
        EpisodeRef::new(show, &format!("e{i}"))
    }
    fn heard(pos: f64, done: bool, at_ms: i64) -> Progress {
        Progress {
            pos,
            secs: 600.0,
            done,
            at_ms,
        }
    }
    fn library() -> Library {
        let mut lib = Library::default();
        lib.add_show(show("pod", Kind::Podcast, 100));
        lib.add_show(show("book", Kind::Book, 3));
        lib
    }

    #[test]
    fn a_book_shows_once_at_the_chapter_you_reached() {
        let mut lib = library();
        lib.set_progress(&at("book", 0), heard(600.0, true, 10));
        lib.set_progress(&at("book", 1), heard(50.0, false, 20));
        lib.set_progress(&at("pod", 4), heard(30.0, false, 15));
        lib.set_progress(&at("pod", 5), heard(600.0, true, 30));
        assert_eq!(lib.in_progress(), [at("book", 1), at("pod", 4)]);
    }

    #[test]
    fn a_finished_chapter_offers_the_next_and_a_finished_book_leaves() {
        let mut lib = library();
        lib.set_progress(&at("book", 0), heard(600.0, true, 10));
        assert_eq!(lib.in_progress(), [at("book", 1)]);
        lib.set_progress(&at("book", 2), heard(600.0, true, 20));
        assert!(lib.in_progress().is_empty());
    }

    #[test]
    fn new_episodes_are_recent_and_unstarted() {
        let mut lib = library();
        lib.set_progress(&at("pod", 0), heard(5.0, false, 1));
        let new = lib.new_episodes(NOW);
        assert_eq!(new.first(), Some(&at("pod", 1)));
        assert_eq!(new.len(), MAX_NEW);
        assert!(new.iter().all(|e| e.show == "pod"));
    }

    #[test]
    fn the_queue_comes_first_then_the_next_chapter_and_a_podcast_stops() {
        let mut lib = library();
        assert_eq!(lib.after(&at("pod", 3)), None);
        assert_eq!(lib.after(&at("book", 0)), Some(at("book", 1)));
        assert_eq!(lib.after(&at("book", 2)), None);
        lib.queue = vec![at("gone", 0), at("pod", 7)];
        assert_eq!(lib.after(&at("book", 0)), Some(at("pod", 7)));
    }

    #[test]
    fn a_feed_that_drops_an_episode_keeps_your_place() {
        let mut lib = library();
        lib.set_progress(&at("pod", 90), heard(100.0, false, 5));
        let fresh = lib.show("pod").unwrap().episodes[..10].to_vec();
        lib.refreshed("pod", fresh, NOW);
        assert_eq!(lib.show("pod").unwrap().episodes.len(), 11);
        assert_eq!(lib.in_progress(), [at("pod", 90)]);
    }

    #[test]
    fn saving_trims_long_podcasts_but_never_what_is_in_use() {
        let mut lib = library();
        lib.set_progress(&at("pod", 90), heard(100.0, false, 5));
        lib.queue = vec![at("pod", 80)];
        let back = Library::from_json(&lib.to_json()).unwrap();
        assert_eq!(back.show("pod").unwrap().episodes.len(), SAVED_EPISODES + 2);
        assert_eq!(back.show("book").unwrap().episodes.len(), 3);
        assert_eq!(back.progress(&at("pod", 90)).pos, 100.0);
    }

    #[test]
    fn removing_a_show_forgets_it_everywhere() {
        let mut lib = library();
        lib.set_progress(&at("pod", 1), heard(100.0, false, 5));
        lib.queue = vec![at("pod", 2), at("book", 0)];
        lib.current = Some(at("pod", 1));
        lib.remove_show("pod");
        assert_eq!(lib.queue, [at("book", 0)]);
        assert_eq!(lib.current, None);
        assert_eq!(lib.progress(&at("pod", 1)), Progress::default());
    }

    #[test]
    fn resuming_steps_back_more_after_a_longer_break() {
        let p = heard(100.0, false, NOW);
        assert_eq!(resume_at(p, NOW + 5_000), 100.0);
        assert_eq!(resume_at(p, NOW + 120_000), 97.0);
        assert_eq!(resume_at(p, NOW + DAY_MS), 90.0);
        assert_eq!(resume_at(heard(4.0, false, NOW), NOW + DAY_MS), 0.0);
        assert_eq!(resume_at(heard(600.0, true, NOW), NOW), 0.0);
    }
}
