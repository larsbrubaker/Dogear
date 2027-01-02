//! A stand-in for the site's side of an account, and devices that sync with it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use dogear_core::model::{Episode, EpisodeRef, Kind, Show, Source};
use dogear_core::platform::RecordingPlatform;
use dogear_core::AppState;
use serde_json::{json, Value};

pub const NOW: i64 = 1_798_718_400_000;
pub const MINUTE: i64 = 60_000;

/// The entries of one account: key to (at, value, revision).
#[derive(Default)]
pub struct Account(pub BTreeMap<String, (i64, Value, i64)>);

#[derive(Default)]
pub struct Site {
    pub accounts: RefCell<BTreeMap<String, Account>>,
    /// Most entries in an answer.
    pub page: usize,
}

impl Site {
    pub fn new() -> Self {
        Self {
            page: 500,
            ..Self::default()
        }
    }
    pub fn answer(&self, who: &str, request: &str) -> String {
        let request: Value = serde_json::from_str(request).unwrap();
        let mut accounts = self.accounts.borrow_mut();
        let rows = &mut accounts.entry(who.into()).or_default().0;
        let applied = request["account"] == who;
        let mut max = rows.values().map(|r| r.2).max().unwrap_or(0);
        for entry in request["entries"].as_array().unwrap() {
            let (key, at) = (
                entry["key"].as_str().unwrap(),
                entry["at"].as_i64().unwrap(),
            );
            if applied && rows.get(key).is_none_or(|row| at > row.0) {
                max += 1;
                rows.insert(key.into(), (at, entry["value"].clone(), max));
            }
        }
        let since = request["since"].as_i64().filter(|s| *s <= max).unwrap_or(0);
        let mut new: Vec<_> = rows.iter().filter(|(_, row)| row.2 > since).collect();
        new.sort_by_key(|(_, row)| row.2);
        let more = new.len() > self.page;
        new.truncate(self.page);
        let rev = new.last().map_or(max, |(_, row)| row.2);
        let entries: Vec<_> = new
            .iter()
            .map(|(key, row)| json!({"key": key, "at": row.0, "value": row.1}))
            .collect();
        json!({"account": who, "applied": applied, "entries": entries, "rev": rev, "more": more})
            .to_string()
    }
    pub fn holds(&self, who: &str, text: &str) -> bool {
        let accounts = self.accounts.borrow();
        let mut rows = accounts.get(who).into_iter().flat_map(|a| &a.0);
        rows.any(|(key, row)| key.contains(text) || row.1.to_string().contains(text))
    }
}

pub struct Device {
    pub state: AppState,
    pub platform: Rc<RecordingPlatform>,
}

impl Device {
    pub fn new() -> Self {
        let platform = Rc::new(RecordingPlatform::default());
        platform.now.set(NOW);
        platform.site.set(true);
        Self::reopened(platform)
    }
    pub fn reopened(platform: Rc<RecordingPlatform>) -> Self {
        let state = AppState::new(platform.clone());
        Self { state, platform }
    }
    /// Answer everything it sends, until it has nothing more to say.
    pub fn settle(&self, site: &Site, who: &str) {
        for _ in 0..50 {
            let sent = self.platform.sent.take();
            let Some(request) = sent.last() else { return };
            assert_eq!(sent.len(), 1, "one request at a time");
            self.state
                .site_replied(request, 200, &site.answer(who, request));
        }
        panic!("it never stops asking");
    }
    pub fn open(&self, site: &Site, who: &str) {
        self.state.site_ready();
        self.settle(site, who);
    }
    /// The last request it made, if it made any.
    pub fn sent(&self) -> Option<String> {
        self.platform.sent.take().pop()
    }
    /// Its request is answered so, by the site or the lack of one.
    pub fn answered(&self, status: u16) {
        let request = self.sent().expect("a request");
        self.state.site_replied(&request, status, "{}");
    }
    /// Every request it makes fails.
    pub fn offline(&self) {
        while let Some(request) = self.sent() {
            self.state.site_replied(&request, 0, "");
        }
    }
    pub fn at(&self, minutes: i64) -> &Self {
        self.platform.now.set(NOW + minutes * MINUTE);
        self
    }
    pub fn listen(&self, at: &EpisodeRef, to: f64) {
        self.state.play(at);
        self.state.audio_playing();
        self.state.audio_time(to, 600.0);
        self.state.audio_paused();
    }
    pub fn place(&self, at: &EpisodeRef) -> f64 {
        self.state.library().progress(at).pos
    }
    pub fn shows(&self) -> Vec<String> {
        let library = self.state.library();
        library.shows.iter().map(|s| s.id.clone()).collect()
    }
}

pub fn show(id: &str, kind: Kind) -> Show {
    let episode = |i: i64| Episode {
        notes: None,
        id: format!("e{i}"),
        title: format!("{id} {i}"),
        media: format!("https://e.com/{id}/{i}.mp3"),
        secs: 600.0,
        published_ms: NOW - i * 86_400_000,
    };
    Show {
        id: id.into(),
        kind,
        title: id.into(),
        author: String::new(),
        art: String::new(),
        source: Source::Feed,
        speed: 1.0,
        voice: String::new(),
        episodes: (0..4).map(episode).collect(),
        refreshed_ms: NOW,
    }
}
