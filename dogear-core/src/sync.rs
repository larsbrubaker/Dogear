//! Keeping the library in a person's account, on a site that has accounts (Great Friends Games):
//! the messages, and the rules for merging. Pure; `state/account.rs` applies it to the running
//! app, and the page carries the messages.
//!
//! The account is a list of [`Entry`]s, each with a key and the time it changed. The newest of
//! each key wins, and a removed one stays as an empty entry, so other devices learn of it:
//! - `show:<id>`: a show you follow and its speed. Its episodes are not kept: each device reads
//!   them itself.
//! - `place:<show>\n<episode>`: how far you are, and while you are in the middle of it the
//!   episode too, so it can be resumed before (or without) the show's list being read.
//! - `queue`: what is up next.
//! - `playlist:<id>`: its name and its songs.
//!
//! Your own files are in one browser only, so nothing about them is sent.
//!
//! A [`Ledger`] in each device's copy says what the account is known to hold. What to send is
//! the difference between that and the library ([`Library::note_changes`]), so no change can be
//! forgotten by the code that makes it. A change is confirmed by the account's answer holding
//! it, never by having been sent: a lost request, a lost answer or a repeat all come out right.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::model::{Episode, EpisodeRef, Kind, Library, Progress, Show, Source};
use crate::playlists::Playlist;
use crate::shelf::voice_of;

/// Most entries sent at once; the rest follow in the next request.
const MAX_SENT: usize = 100;
/// Most bytes of entries sent at once: a page being closed can only send 64 KB.
const MAX_SENT_BYTES: usize = 48 * 1024;
/// The site takes no longer key or value; a list of things to play, the queue or a playlist, is
/// one value and may be longer than the others.
const MAX_KEY: usize = 4096;
const MAX_VALUE: usize = 8 * 1024;
const MAX_LIST: usize = 40 * 1024;
const QUEUE: &str = "queue";
const PLAYLIST: &str = "playlist:";

fn most(key: &str) -> usize {
    if key == QUEUE || key.starts_with(PLAYLIST) {
        MAX_LIST
    } else {
        MAX_VALUE
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub key: String,
    /// When it changed, in Unix milliseconds.
    pub at: i64,
    /// Null when it was removed.
    pub value: Value,
}

#[derive(Debug, Serialize)]
pub struct Request<'a> {
    /// Whose changes these are. The site writes them only to that account.
    pub account: Option<&'a str>,
    /// The last change of the account's that this device has.
    pub since: i64,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
pub struct Reply {
    pub account: String,
    #[serde(default)]
    pub entries: Vec<Entry>,
    pub rev: i64,
    #[serde(default)]
    pub more: bool,
}

/// One key's state: a mark of its value (none when removed), and when it changed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Mark {
    at: i64,
    value: Option<u64>,
}

/// Raise this with every new `Kind`, `Source` or sort of key: an older build passed over the entries it couldn't
/// read, and the newer one then asks for all of them again.
const READS: u32 = 3;

/// What the account is known to hold, and what it has not confirmed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    rev: i64,
    /// The [`READS`] of the build that took these in.
    reads: u32,
    known: HashMap<String, Mark>,
    pending: BTreeMap<String, Mark>,
    /// Episodes that arrived before their show.
    carried: HashMap<String, Episode>,
    /// What this person had here before signing in, until all of the account's has arrived.
    #[serde(skip_serializing_if = "Option::is_none")]
    arriving: Option<Box<Library>>,
}

impl Ledger {
    /// Ask for everything again if the build that wrote this could read less.
    pub(crate) fn read_by_this_build(&mut self) {
        if self.reads != READS {
            self.rev = 0;
            self.reads = READS;
            // That build also saved the library without its playlists. They weren't removed.
            self.known.retain(|key, _| !key.starts_with(PLAYLIST));
            self.pending.retain(|key, _| !key.starts_with(PLAYLIST));
        }
    }
    pub(crate) fn arriving(&mut self) -> Option<&mut Library> {
        self.arriving.as_deref_mut()
    }
}

/// What an answer changed here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub anything: bool,
    /// A show was added, whose episodes are still to be read.
    pub shows: bool,
    pub places: bool,
    /// The account lacks things it once had, to be sent again.
    pub lost: bool,
}

#[derive(Serialize, Deserialize)]
struct ShowValue {
    kind: Kind,
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    art: String,
    source: Source,
    #[serde(default = "crate::model::normal_speed")]
    speed: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    voice: String,
    /// Only for a show that has nowhere to read them from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    episodes: Vec<Episode>,
}

impl ShowValue {
    fn of(show: &Show) -> Self {
        Self {
            kind: show.kind,
            title: show.title.clone(),
            author: show.author.clone(),
            art: show.art.clone(),
            source: show.source.clone(),
            speed: show.speed,
            voice: show.voice.clone(),
            episodes: match show.source {
                Source::Fixed => show.episodes.clone(),
                _ => Vec::new(),
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
struct PlaylistValue {
    name: String,
    songs: Vec<EpisodeRef>,
}

#[derive(Serialize, Deserialize)]
struct PlaceValue {
    pos: f64,
    secs: f64,
    done: bool,
    heard: i64,
    // Stable passage number and fraction within it. Older players send only time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cursor: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    episode: Option<Episode>,
}

/// Your own files, which stay in one browser.
fn is_local(show: &str) -> bool {
    show.starts_with("files:")
}

/// A short stand-in for a value, the same in every version of the app (FNV-1a).
fn mark(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Tenths of a second: a length of time may come back from JSON a hair different.
fn tenths(secs: f64) -> i64 {
    (secs * 10.0).round() as i64
}

fn show_mark(show: &Show) -> u64 {
    // What the person can change. The rest is as it was when the show was followed.
    let kept = format!("{} {}", show.id, tenths(show.speed * 10.0));
    if show.voice.is_empty() {
        mark(&kept)
    } else {
        mark(&format!("{kept} {}", show.voice))
    }
}
fn place_mark(place: &Progress, cursor: Option<f64>) -> u64 {
    // Not when it was heard: pausing without having moved is not a change.
    let (pos, secs) = (tenths(place.pos), tenths(place.secs));
    match cursor {
        Some(c) => mark(&format!("{pos} {secs} {} {c:.6}", place.done)),
        None => mark(&format!("{pos} {secs} {}", place.done)),
    }
}
fn playlist_mark(list: &Playlist) -> u64 {
    mark(&format!("{}\n{}", list.name, queue_mark(&list.songs)))
}
fn queue_mark(queue: &[EpisodeRef]) -> u64 {
    mark(
        &queue
            .iter()
            .map(EpisodeRef::key)
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}

impl Library {
    /// Whether there is anything in it to keep.
    pub fn is_empty(&self) -> bool {
        self.shows.is_empty()
            && self.progress.is_empty()
            && self.queue.is_empty()
            && self.playlists.is_empty()
    }

    fn shared_queue(&self) -> Vec<EpisodeRef> {
        let shared = self.queue.iter().filter(|at| !is_local(&at.show));
        shared.cloned().collect()
    }

    /// Everything an account would hold, by key.
    fn marks(&self) -> HashMap<String, u64> {
        let mut marks = HashMap::new();
        for show in self.shows.iter().filter(|s| !is_local(&s.id)) {
            marks.insert(format!("show:{}", show.id), show_mark(show));
        }
        for (key, place) in self.progress.iter().filter(|(key, _)| !is_local(key)) {
            // One marked as not started is the same as none.
            if place.at_ms > 0 {
                marks.insert(
                    format!("place:{key}"),
                    place_mark(place, self.place_cursor(key, place)),
                );
            }
        }
        for list in &self.playlists {
            marks.insert(format!("{PLAYLIST}{}", list.id), playlist_mark(list));
        }
        let queue = self.shared_queue();
        let ledger = &self.ledger;
        if !queue.is_empty()
            || ledger.known.contains_key(QUEUE)
            || ledger.pending.contains_key(QUEUE)
        {
            marks.insert(QUEUE.into(), queue_mark(&queue));
        }
        marks.retain(|key, _| key.len() <= MAX_KEY);
        marks
    }

    fn mark_of(&self, key: &str) -> Option<u64> {
        if let Some(id) = key.strip_prefix("show:") {
            return self.show(id).map(show_mark);
        }
        if let Some(id) = key.strip_prefix(PLAYLIST) {
            return self.playlist(id).map(playlist_mark);
        }
        let key = key.strip_prefix("place:")?;
        let place = self.progress.get(key)?;
        (place.at_ms > 0).then(|| place_mark(place, self.place_cursor(key, place)))
    }

    fn place_cursor(&self, key: &str, place: &Progress) -> Option<f64> {
        self.cursors
            .get(key)
            .filter(|(stamp, _)| *stamp == place.at_ms && !place.done)
            .map(|(_, c)| *c)
    }

    /// Note what has changed since the account last answered, as having changed at `now_ms`
    /// unless it was noted before.
    ///
    /// Once noted, a key is waiting until an answer confirms it, even if it is changed back: the
    /// first change may have reached the account already, and would otherwise come back from it.
    pub fn note_changes(&mut self, now_ms: i64) {
        let marks = self.marks();
        let Ledger { known, pending, .. } = &mut self.ledger;
        let gone = known.keys().chain(pending.keys());
        let gone = gone.filter(|key| !marks.contains_key(*key));
        let gone: BTreeSet<String> = gone.cloned().collect();
        let gone = gone.into_iter().map(|key| (key, None));
        let held = marks.into_iter().map(|(key, value)| (key, Some(value)));
        for (key, value) in held.chain(gone) {
            let last = pending.get(&key).or(known.get(&key));
            if last.is_some_and(|last| last.value == value) {
                continue;
            }
            // Later than what it replaces, whatever this device's clock says.
            let at = now_ms.max(last.map_or(0, |last| last.at) + 1);
            pending.insert(key, Mark { at, value });
        }
    }

    /// How many changes the account has not confirmed.
    pub fn unconfirmed(&self) -> usize {
        self.ledger.pending.len()
    }
    pub fn rev(&self) -> i64 {
        self.ledger.rev
    }

    fn value(&self, key: &str) -> Option<Value> {
        if key == QUEUE {
            return Some(json!(self.shared_queue()));
        }
        if let Some(id) = key.strip_prefix("show:") {
            return self.show(id).map(|show| json!(ShowValue::of(show)));
        }
        if let Some(id) = key.strip_prefix(PLAYLIST) {
            let list = self.playlist(id)?;
            return Some(json!({ "name": list.name, "songs": list.songs }));
        }
        let place = key.strip_prefix("place:")?;
        let progress = *self.progress.get(place)?;
        let (show, episode) = place.split_once('\n')?;
        let mut value = PlaceValue {
            pos: progress.pos,
            secs: progress.secs,
            done: progress.done,
            heard: progress.at_ms,
            cursor: self.place_cursor(place, &progress),
            episode: None,
        };
        if !progress.done {
            let found = self.find(&EpisodeRef::new(show, episode));
            value.episode = found.map(|(_, episode)| {
                let mut metadata = episode.clone();
                metadata.notes = None;
                metadata
            });
            if json!(value).to_string().len() > MAX_VALUE {
                value.episode = None;
            }
        }
        Some(json!(value))
    }

    /// Whether the queue has grown too long for the account, which then keeps an earlier one.
    pub fn queue_too_long(&self) -> bool {
        // None this short can be.
        self.queue.len() > 8 && json!(self.shared_queue()).to_string().len() > MAX_LIST
    }

    /// The next changes to send: shows first, because the places in them need them.
    pub fn changes_to_send(&self) -> Vec<Entry> {
        let mut keys: Vec<(&String, &Mark)> = self.ledger.pending.iter().collect();
        keys.sort_by_key(|(key, _)| !key.starts_with("show:"));
        let (mut sent, mut bytes) = (Vec::new(), 0);
        for (key, mark) in keys {
            let value = match mark.value {
                Some(_) => self.value(key).unwrap_or(Value::Null),
                None => Value::Null,
            };
            let size = value.to_string().len();
            if size > most(key) {
                continue;
            }
            bytes += size + key.len() + 64;
            if sent.len() == MAX_SENT || (bytes > MAX_SENT_BYTES && !sent.is_empty()) {
                break;
            }
            sent.push(Entry {
                key: key.clone(),
                at: mark.at,
                value,
            });
        }
        sent
    }

    /// Take in what the account holds. Call [`Library::note_changes`] first: a change made here
    /// after the account's own stays, and is sent next.
    pub fn take(&mut self, reply: &Reply) -> Taken {
        let mut taken = Taken::default();
        if reply.rev < self.ledger.rev {
            // The account went back in time (its database was restored), and this answer holds it
            // from the start. What it lacks is sent again as old as it is, so that nothing newer
            // gives way to it.
            taken.lost = true;
            for (key, mark) in std::mem::take(&mut self.ledger.known) {
                self.ledger.pending.entry(key).or_insert(mark);
            }
        }
        self.ledger.rev = reply.rev;
        // Shows first, then the places in them.
        let (shows, rest): (Vec<_>, Vec<_>) = reply
            .entries
            .iter()
            .partition(|entry| entry.key.starts_with("show:"));
        for entry in shows.into_iter().chain(rest) {
            self.take_entry(entry, &mut taken);
        }
        let carried = std::mem::take(&mut self.ledger.carried);
        for (key, episode) in carried {
            let show = key.split_once('\n').map_or("", |(show, _)| show);
            match self.show_mut(show) {
                Some(show) => {
                    if !show.episodes.iter().any(|e| e.id == episode.id) {
                        show.episodes.push(episode);
                    }
                }
                None => {
                    self.ledger.carried.insert(key, episode);
                }
            }
        }
        taken
    }

    fn take_entry(&mut self, entry: &Entry, taken: &mut Taken) {
        let key = &entry.key;
        // An entry this version can't read is left alone, here and in the account.
        let Some(theirs) = Incoming::read(entry) else {
            return;
        };
        let value = theirs.mark();
        let known = Mark {
            at: entry.at,
            value,
        };
        self.ledger.known.insert(key.clone(), known);
        if let Some(ours) = self.ledger.pending.get(key) {
            if ours.at > entry.at && ours.value != value {
                return;
            }
            self.ledger.pending.remove(key);
        }
        match theirs {
            // As it is here already.
            Incoming::Show(..) | Incoming::Place(..) | Incoming::Playlist(..)
                if self.mark_of(key) == value => {}
            Incoming::Show(id, Some(show)) => {
                match self.show_mut(&id) {
                    Some(ours) => {
                        ours.speed = show.speed;
                        let longer = voice_of(&show.voice).pace / voice_of(&ours.voice).pace;
                        ours.voice = show.voice;
                        self.stretch_waiting_places(&id, longer);
                    }
                    None => {
                        taken.shows = true;
                        self.shows.push(show);
                    }
                }
                taken.anything = true;
            }
            Incoming::Show(id, None) => {
                taken.anything |= self.remove_show(&id).is_some();
            }
            Incoming::Place(place, Some((progress, episode, cursor))) => {
                self.cursors.remove(&place);
                if let Some(c) = cursor {
                    self.cursors.insert(place.clone(), (progress.at_ms, c));
                }
                self.progress.insert(place.clone(), progress);
                if let Some(episode) = episode {
                    self.ledger.carried.insert(place, episode);
                }
                (taken.anything, taken.places) = (true, true);
            }
            Incoming::Place(place, None) => {
                self.progress.remove(&place);
                self.cursors.remove(&place);
                (taken.anything, taken.places) = (true, true);
            }
            Incoming::Playlist(id, list) => {
                match (self.playlist_mut(&id), list) {
                    (Some(ours), Some(list)) => *ours = list,
                    (None, Some(list)) => self.playlists.push(list),
                    (_, None) => self.playlists.retain(|p| p.id != id),
                }
                taken.anything = true;
            }
            Incoming::Queue(queue) => {
                let mine = self.queue.iter().filter(|at| is_local(&at.show)).cloned();
                let queue: Vec<_> = queue.into_iter().chain(mine).collect();
                taken.anything |= queue != self.queue;
                self.queue = queue;
            }
        }
    }

    /// Another voice takes `longer` times as long over `show`. The account's own places were moved
    /// when it was chosen; the ones it doesn't have yet are moved here.
    fn stretch_waiting_places(&mut self, show: &str, longer: f64) {
        for (key, mark) in &mut self.ledger.pending {
            let place = key.strip_prefix("place:");
            let ours = place.filter(|p| p.split_once('\n').is_some_and(|(of, _)| of == show));
            let Some(key) = ours else { continue };
            if let Some(place) = self.progress.get_mut(key) {
                place.pos *= longer;
                place.secs *= longer;
                // Newer than itself unmoved, which the account may be sending back right now.
                *mark = Mark {
                    at: mark.at + 1,
                    value: Some(place_mark(
                        place,
                        self.cursors
                            .get(key)
                            .filter(|(stamp, _)| *stamp == place.at_ms && !place.done)
                            .map(|(_, c)| *c),
                    )),
                };
            }
        }
    }

    /// Whether an answer removes this show.
    pub fn is_removed_by(reply: &Reply, show: &str) -> bool {
        let mut entries = reply.entries.iter();
        entries.any(|e| e.value.is_null() && e.key.strip_prefix("show:") == Some(show))
    }

    /// Whether an answer has `show` read by another voice.
    pub fn is_revoiced_by(&self, reply: &Reply, show: &str) -> bool {
        let Some(ours) = self.show(show) else {
            return false;
        };
        let theirs = reply.entries.iter().filter_map(Incoming::read);
        theirs.into_iter().any(|entry| match entry {
            Incoming::Show(id, Some(theirs)) => id == show && theirs.voice != ours.voice,
            _ => false,
        })
    }

    /// Keep a guest's library with this account's, to be moved in by [`Library::settle_in`]. It
    /// is this person's from now on, whoever signs in here next.
    pub fn claim(&mut self, guest: Library) {
        if guest.is_empty() {
            return;
        }
        match &mut self.ledger.arriving {
            Some(waiting) => waiting.absorb(guest),
            None => self.ledger.arriving = Some(Box::new(guest)),
        }
    }

    /// Move in what [`Library::claim`] kept, once all of the account's has arrived. Returns
    /// whether there was any.
    pub fn settle_in(&mut self) -> bool {
        let guest = self.ledger.arriving.take();
        guest.map(|guest| self.absorb(*guest)).is_some()
    }

    /// The account's own shows stay as they are, and the later of two places is kept.
    fn absorb(&mut self, guest: Library) {
        self.modes.extend(guest.modes);
        for show in guest.shows {
            if self.show(&show.id).is_none() {
                self.shows.push(show);
            }
        }
        for (key, place) in guest.progress {
            if self
                .progress
                .get(&key)
                .is_none_or(|p| p.at_ms < place.at_ms)
            {
                self.cursors.remove(&key);
                if let Some(cursor) = guest.cursors.get(&key) {
                    self.cursors.insert(key.clone(), *cursor);
                }
                self.progress.insert(key, place);
            }
        }
        for at in guest.queue {
            if !self.queue.contains(&at) {
                self.queue.push(at);
            }
        }
        for list in guest.playlists {
            if self.playlist(&list.id).is_none() {
                self.playlists.push(list);
            }
        }
        if guest.current.is_some() {
            self.current = guest.current;
            self.playing_list = guest.playing_list;
        }
    }
}

/// An entry of the account's, read.
enum Incoming {
    Show(String, Option<Show>),
    Place(String, Option<(Progress, Option<Episode>, Option<f64>)>),
    Queue(Vec<EpisodeRef>),
    Playlist(String, Option<Playlist>),
}

impl Incoming {
    fn read(entry: &Entry) -> Option<Self> {
        let value = &entry.value;
        if entry.key == QUEUE {
            let queue = match value {
                Value::Null => Vec::new(),
                _ => Vec::deserialize(value).ok()?,
            };
            return Some(Self::Queue(queue));
        }
        if let Some(id) = entry.key.strip_prefix("show:") {
            if value.is_null() {
                return Some(Self::Show(id.into(), None));
            }
            let show = ShowValue::deserialize(value).ok()?;
            let show = Show {
                id: id.into(),
                kind: show.kind,
                title: show.title,
                author: show.author,
                art: show.art,
                source: show.source,
                speed: show.speed,
                voice: show.voice,
                episodes: show.episodes,
                refreshed_ms: 0,
            };
            return Some(Self::Show(id.into(), Some(show)));
        }
        if let Some(id) = entry.key.strip_prefix(PLAYLIST) {
            if value.is_null() {
                return Some(Self::Playlist(id.into(), None));
            }
            let PlaylistValue { name, songs } = Deserialize::deserialize(value).ok()?;
            let id = id.to_string();
            let list = Playlist { id, name, songs };
            return Some(Self::Playlist(list.id.clone(), Some(list)));
        }
        let place = entry.key.strip_prefix("place:")?;
        if value.is_null() {
            return Some(Self::Place(place.into(), None));
        }
        let value = PlaceValue::deserialize(value).ok()?;
        let progress = Progress {
            pos: value.pos,
            secs: value.secs,
            done: value.done,
            at_ms: value.heard.max(1),
        };
        Some(Self::Place(
            place.into(),
            Some((
                progress,
                value.episode,
                value
                    .cursor
                    .filter(|c| !progress.done && (0.0..1_000_000.).contains(c)),
            )),
        ))
    }

    fn mark(&self) -> Option<u64> {
        match self {
            Self::Show(_, show) => show.as_ref().map(show_mark),
            Self::Place(_, place) => place
                .as_ref()
                .map(|(progress, _, c)| place_mark(progress, *c)),
            Self::Queue(queue) => Some(queue_mark(queue)),
            Self::Playlist(_, list) => list.as_ref().map(playlist_mark),
        }
    }
}
