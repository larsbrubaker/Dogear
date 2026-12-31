//! One library on several devices: each an `AppState` of its own, joined by a stand-in for the
//! site that keeps its rules (the newest of each key, and what changed since a revision).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use dogear_core::model::{Episode, EpisodeRef, Kind, Library, Show, Source};
use dogear_core::platform::{PickedFile, RecordingPlatform};
use dogear_core::state::Keeping;
use dogear_core::{AppState, Screen};
use serde_json::{json, Value};

const NOW: i64 = 1_798_718_400_000;
const MINUTE: i64 = 60_000;

/// The entries of one account: key to (at, value, revision).
#[derive(Default)]
struct Account(BTreeMap<String, (i64, Value, i64)>);

#[derive(Default)]
struct Site {
    accounts: RefCell<BTreeMap<String, Account>>,
    /// Most entries in an answer.
    page: usize,
}

impl Site {
    fn new() -> Self {
        Self {
            page: 500,
            ..Self::default()
        }
    }
    fn answer(&self, who: &str, request: &str) -> String {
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
    fn holds(&self, who: &str, text: &str) -> bool {
        let accounts = self.accounts.borrow();
        let mut rows = accounts.get(who).into_iter().flat_map(|a| &a.0);
        rows.any(|(key, row)| key.contains(text) || row.1.to_string().contains(text))
    }
}

struct Device {
    state: AppState,
    platform: Rc<RecordingPlatform>,
}

impl Device {
    fn new() -> Self {
        let platform = Rc::new(RecordingPlatform::default());
        platform.now.set(NOW);
        platform.site.set(true);
        Self::reopened(platform)
    }
    fn reopened(platform: Rc<RecordingPlatform>) -> Self {
        let state = AppState::new(platform.clone());
        Self { state, platform }
    }
    /// Answer everything it sends, until it has nothing more to say.
    fn settle(&self, site: &Site, who: &str) {
        for _ in 0..50 {
            let sent = self.platform.sent.take();
            let Some(request) = sent.last() else { return };
            assert_eq!(sent.len(), 1, "one request at a time");
            self.state.site_replied(200, &site.answer(who, request));
        }
        panic!("it never stops asking");
    }
    fn open(&self, site: &Site, who: &str) {
        self.state.site_ready();
        self.settle(site, who);
    }
    /// Every request it makes fails.
    fn offline(&self) {
        while !self.platform.sent.take().is_empty() {
            self.state.site_replied(0, "");
        }
    }
    fn at(&self, minutes: i64) -> &Self {
        self.platform.now.set(NOW + minutes * MINUTE);
        self
    }
    fn listen(&self, at: &EpisodeRef, to: f64) {
        self.state.play(at);
        self.state.audio_playing();
        self.state.audio_time(to, 600.0);
        self.state.audio_paused();
    }
    fn place(&self, at: &EpisodeRef) -> f64 {
        self.state.library().progress(at).pos
    }
    fn shows(&self) -> Vec<String> {
        let library = self.state.library();
        library.shows.iter().map(|s| s.id.clone()).collect()
    }
}

fn show(id: &str, kind: Kind) -> Show {
    let episode = |i: i64| Episode {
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
        episodes: (0..4).map(episode).collect(),
        refreshed_ms: NOW,
    }
}

fn at(show: &str, i: usize) -> EpisodeRef {
    EpisodeRef::new(show, &format!("e{i}"))
}

/// A phone signed in as Ann with a podcast and a book, all of it in her account.
fn phone(site: &Site) -> Device {
    let phone = Device::new();
    phone.open(site, "ann");
    phone.state.follow(show("pod", Kind::Podcast));
    phone.state.follow(show("book", Kind::Book));
    phone.settle(site, "ann");
    phone
}

#[test]
fn the_car_picks_up_where_the_phone_stopped() {
    let site = Site::new();
    let phone = phone(&site);
    phone.at(1).listen(&at("book", 1), 250.0);
    phone.state.toggle_queued(&at("pod", 2));
    phone.settle(&site, "ann");

    let car = Device::new();
    car.at(2).open(&site, "ann");
    assert_eq!(car.state.keeping(), Keeping::Account);
    assert_eq!(car.shows(), ["pod", "book"]);
    // Before any list has been read, the chapter is there to be resumed.
    assert_eq!(car.state.current(), Some(at("book", 1)));
    assert_eq!(car.state.position(), 250.0);
    assert_eq!(car.state.library().queue, [at("pod", 2)]);
    car.at(3).state.toggle();
    let track = car.platform.last_track().unwrap();
    assert_eq!(track.media, "https://e.com/book/1.mp3");
    car.state.audio_playing();
    car.state.audio_time(400.0, 600.0);
    car.state.audio_paused();
    car.settle(&site, "ann");

    // And the phone, left open on the same chapter, moves on to where the car got.
    phone.at(4).open(&site, "ann");
    assert_eq!(phone.state.position(), 400.0);
    assert!(phone
        .platform
        .take_calls()
        .contains(&"seek 400".to_string()));
}

#[test]
fn every_show_is_read_after_it_arrives_even_a_book_with_one_known_chapter() {
    let site = Site::new();
    let phone = phone(&site);
    phone.listen(&at("book", 1), 250.0);
    phone.settle(&site, "ann");
    let car = Device::new();
    car.open(&site, "ann");
    let read: Vec<String> = car
        .platform
        .fetches
        .take()
        .into_iter()
        .map(|f| f.1)
        .collect();
    assert!(read.contains(&"pod".into()) && read.contains(&"book".into()));
}

#[test]
fn signing_in_moves_what_a_guest_heard_and_loses_nothing_of_the_accounts() {
    let site = Site {
        page: 2,
        ..Site::new()
    };
    let phone = phone(&site);
    phone.at(5).listen(&at("pod", 1), 300.0);
    phone.state.set_speed(1.5);
    phone.state.toggle_queued(&at("pod", 3));
    phone.settle(&site, "ann");

    let laptop = Device::new();
    laptop.state.site_ready();
    laptop.platform.sent.take();
    laptop.state.site_replied(401, "{}");
    assert_eq!(laptop.state.keeping(), Keeping::Guest);
    laptop.at(1).state.follow(show("pod", Kind::Podcast));
    laptop.state.follow(show("new", Kind::Podcast));
    laptop.listen(&at("pod", 1), 20.0);
    laptop.listen(&at("new", 0), 90.0);
    laptop.state.toggle_queued(&at("new", 2));

    laptop.at(9).open(&site, "ann");
    assert_eq!(laptop.place(&at("pod", 1)), 300.0, "the later of the two");
    assert_eq!(laptop.place(&at("new", 0)), 90.0);
    assert_eq!(laptop.state.library().show("pod").unwrap().speed, 1.5);
    assert_eq!(
        laptop.state.library().queue,
        [at("pod", 3), at("new", 2)],
        "the account's queue first"
    );
    phone.at(10).open(&site, "ann");
    assert_eq!(phone.place(&at("new", 0)), 90.0);
    let guest = laptop.platform.saved.borrow().clone().unwrap();
    assert!(Library::from_json(&guest).unwrap().is_empty(), "moved");
}

#[test]
fn one_persons_listening_never_reaches_anothers_account() {
    let site = Site::new();
    let shared = phone(&site);
    // Heard with no connection, so Ann's account doesn't have it yet when Bob signs in.
    shared.at(1).listen(&at("pod", 1), 111.0);
    shared.offline();
    shared.open(&site, "bob");
    assert!(shared.shows().is_empty());
    assert_eq!(shared.state.current(), None);
    assert!(!site.holds("bob", "pod"));
    // Signed out: a guest sees neither.
    shared.state.site_ready();
    shared.platform.sent.take();
    shared.state.site_replied(401, "{}");
    assert!(shared.shows().is_empty());
    shared.open(&site, "ann");
    assert_eq!(shared.place(&at("pod", 1)), 111.0);
    assert!(site.holds("ann", "111"));
}

#[test]
fn removing_a_show_removes_it_everywhere_and_it_can_come_back() {
    let site = Site::new();
    let phone = phone(&site);
    phone.at(1).listen(&at("pod", 1), 100.0);
    phone.settle(&site, "ann");
    let car = Device::new();
    car.at(2).open(&site, "ann");
    car.state.unfollow("pod");
    car.settle(&site, "ann");
    phone.at(3).open(&site, "ann");
    assert_eq!(phone.shows(), ["book"]);
    assert_eq!(phone.state.current(), None);
    phone.at(4).state.follow(show("pod", Kind::Podcast));
    phone.settle(&site, "ann");
    car.at(5).open(&site, "ann");
    assert!(car.shows().contains(&"pod".to_string()));
    assert_eq!(car.place(&at("pod", 1)), 0.0, "started afresh");
}

#[test]
fn offline_changes_wait_through_a_reload_and_the_later_one_wins() {
    let site = Site::new();
    let phone = phone(&site);
    let car = Device::new();
    car.open(&site, "ann");
    phone.at(1).listen(&at("pod", 1), 100.0);
    phone.offline();
    let phone = Device::reopened(phone.platform);
    assert_eq!(phone.place(&at("pod", 1)), 100.0);
    // Meanwhile the car went further, later.
    car.at(2).state.follow(show("pod", Kind::Podcast));
    car.listen(&at("pod", 1), 200.0);
    car.settle(&site, "ann");
    phone.at(3).open(&site, "ann");
    assert_eq!(phone.place(&at("pod", 1)), 200.0);
    car.at(4).open(&site, "ann");
    assert_eq!(car.place(&at("pod", 1)), 200.0);
}

#[test]
fn what_is_playing_is_never_interrupted() {
    let site = Site::new();
    let phone = phone(&site);
    let car = Device::new();
    car.open(&site, "ann");
    car.state.follow(show("book", Kind::Book));
    car.settle(&site, "ann");
    car.at(1).state.play(&at("book", 0));
    car.state.audio_playing();
    car.settle(&site, "ann");
    car.platform.take_calls();
    // Another device, another person, and nobody at all: the sound goes on.
    phone.at(2).listen(&at("pod", 1), 300.0);
    phone.settle(&site, "ann");
    car.open(&site, "ann");
    car.state.site_ready();
    let request = car.platform.sent.take().pop().unwrap();
    car.state.site_replied(200, &site.answer("bob", &request));
    car.state.site_ready();
    car.platform.sent.take();
    car.state.site_replied(401, "{}");
    assert_eq!(car.state.current(), Some(at("book", 0)));
    assert!(car.state.is_playing());
    assert!(car.platform.take_calls().is_empty());
    // Once it stops, whoever is signed in now is looked at.
    car.state.audio_paused();
    car.settle(&site, "bob");
    assert!(car.shows().is_empty());
}

#[test]
fn the_place_goes_up_each_minute_while_playing_and_quiet_devices_say_nothing() {
    let site = Site::new();
    let phone = phone(&site);
    phone.at(1).state.play(&at("pod", 1));
    phone.state.audio_playing();
    phone.settle(&site, "ann");
    let mut sends = 0;
    for second in (0..180).step_by(5) {
        phone.platform.now.set(NOW + MINUTE + second * 1000);
        phone.state.audio_time(second as f64, 600.0);
        sends += phone.platform.sent.borrow().len();
        phone.settle(&site, "ann");
    }
    assert!((2..=4).contains(&sends), "sent {sends} times in 3 minutes");
    phone.state.audio_paused();
    phone.settle(&site, "ann");
    phone.state.audio_paused();
    assert!(phone.platform.sent.borrow().is_empty(), "nothing changed");
}

#[test]
fn your_own_files_stay_here() {
    let site = Site::new();
    let phone = phone(&site);
    phone.state.files_picked(vec![PickedFile {
        key: "k".into(),
        name: "Diary.mp3".into(),
    }]);
    let mine = phone.state.library().shows.last().unwrap().clone();
    let diary = EpisodeRef::new(&mine.id, &mine.episodes[0].id);
    phone.at(1).listen(&diary, 50.0);
    phone.state.toggle_queued(&diary);
    phone.settle(&site, "ann");
    assert!(!site.holds("ann", "files:") && !site.holds("ann", "Diary"));
    let car = Device::new();
    car.at(2).open(&site, "ann");
    car.state.toggle_queued(&at("pod", 1));
    car.settle(&site, "ann");
    phone.at(3).open(&site, "ann");
    assert_eq!(phone.state.library().queue, [at("pod", 1), diary.clone()]);
    assert_eq!(phone.place(&diary), 50.0);
}

#[test]
fn a_linked_file_reaches_the_other_devices_ready_to_play() {
    let site = Site::new();
    let phone = phone(&site);
    phone.state.find("https://e.com/talk.mp3?key=secret");
    phone.settle(&site, "ann");
    let car = Device::new();
    car.open(&site, "ann");
    let link = EpisodeRef::new("link:https://e.com/talk.mp3?key=secret", "file");
    assert!(car.state.library().find(&link).is_some());
}

#[test]
fn a_large_library_goes_up_in_parts_and_comes_down_whole() {
    let site = Site {
        page: 7,
        ..Site::new()
    };
    let phone = Device::new();
    for i in 0..250 {
        phone.state.follow(show(&format!("s{i}"), Kind::Podcast));
    }
    phone.open(&site, "ann");
    phone.settle(&site, "ann");
    let car = Device::new();
    for _ in 0..5 {
        car.open(&site, "ann");
    }
    assert_eq!(car.shows().len(), 250);
}

#[test]
fn a_restored_database_is_filled_again_without_undoing_newer_changes() {
    let site = Site::new();
    let phone = phone(&site);
    phone.at(1).listen(&at("pod", 1), 100.0);
    phone.settle(&site, "ann");
    // Back to before the phone's listening; then the car listens to the same episode.
    let restored = {
        let mut accounts = site.accounts.borrow_mut();
        let rows = &mut accounts.get_mut("ann").unwrap().0;
        rows.clear();
        rows.insert(
            "place:pod\ne1".into(),
            (
                NOW + 2 * MINUTE,
                json!({"pos": 500.0, "secs": 600.0, "done": false, "heard": NOW + 2 * MINUTE}),
                1,
            ),
        );
        rows.len()
    };
    assert_eq!(restored, 1);
    phone.at(3).open(&site, "ann");
    assert_eq!(phone.place(&at("pod", 1)), 500.0);
    assert!(site.holds("ann", "show:pod") && site.holds("ann", "show:book"));
}

#[test]
fn a_refusal_is_not_hammered_and_off_the_site_nothing_changes() {
    let site = Site::new();
    let phone = phone(&site);
    phone.at(1).listen(&at("pod", 1), 100.0);
    phone.platform.sent.take();
    phone.state.site_replied(500, "");
    assert!(phone.platform.sent.take().len() <= 1);
    phone.state.site_replied(500, "");
    assert!(phone.platform.sent.take().is_empty());

    let alone = Device::new();
    alone.platform.site.set(false);
    alone.state.site_ready();
    alone.state.follow(show("pod", Kind::Podcast));
    assert_eq!(alone.state.keeping(), Keeping::Browser);
    assert_eq!(alone.shows(), ["pod"]);
    assert_eq!(alone.state.screen(), Screen::Show("pod".into()));
}
