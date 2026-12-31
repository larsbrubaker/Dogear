//! One library on several devices: each an `AppState` of its own, joined by a stand-in for the
//! site that keeps its rules (the newest of each key, and what changed since a revision).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use dogear_core::model::{Episode, EpisodeRef, Kind, Library, Show, Source};
use dogear_core::platform::{Fetched, PickedFile, RecordingPlatform};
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
            self.state
                .site_replied(request, 200, &site.answer(who, request));
        }
        panic!("it never stops asking");
    }
    fn open(&self, site: &Site, who: &str) {
        self.state.site_ready();
        self.settle(site, who);
    }
    /// The last request it made, if it made any.
    fn sent(&self) -> Option<String> {
        self.platform.sent.take().pop()
    }
    /// Its request is answered so, by the site or the lack of one.
    fn answered(&self, status: u16) {
        let request = self.sent().expect("a request");
        self.state.site_replied(&request, status, "{}");
    }
    /// Every request it makes fails.
    fn offline(&self) {
        while let Some(request) = self.sent() {
            self.state.site_replied(&request, 0, "");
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
        voice: String::new(),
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
    laptop.answered(401);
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
    shared.answered(401);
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
    let request = car.sent().unwrap();
    let bobs = site.answer("bob", &request);
    car.state.site_replied(&request, 200, &bobs);
    car.state.site_ready();
    car.answered(401);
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
    phone.answered(500);
    phone.offline();
    assert!(phone.sent().is_none());

    let alone = Device::new();
    alone.platform.site.set(false);
    alone.state.site_ready();
    alone.state.follow(show("pod", Kind::Podcast));
    assert_eq!(alone.state.keeping(), Keeping::Browser);
    assert_eq!(alone.shows(), ["pod"]);
    assert_eq!(alone.state.screen(), Screen::Show("pod".into()));
}

#[test]
fn a_change_undone_before_the_answer_stays_undone() {
    let site = Site::new();
    let phone = phone(&site);
    let answered_late = |change: &dyn Fn(), undo: &dyn Fn()| {
        change();
        let request = phone.sent().unwrap();
        let answer = site.answer("ann", &request);
        undo();
        phone.platform.sent.take();
        phone.state.site_replied(&request, 200, &answer);
        phone.settle(&site, "ann");
    };
    let queue = || phone.state.toggle_queued(&at("pod", 2));
    answered_late(&queue, &queue);
    assert!(phone.state.library().queue.is_empty());
    phone.at(1);
    answered_late(&|| phone.state.unfollow("pod"), &|| {
        phone.at(2).state.follow(show("pod", Kind::Podcast))
    });
    assert!(phone.shows().contains(&"pod".into()));
    // The same when the answer never came.
    phone.at(3).listen(&at("pod", 1), 100.0);
    phone.settle(&site, "ann");
    phone.at(4).state.seek(400.0);
    let request = phone.sent().unwrap();
    site.answer("ann", &request);
    phone.state.site_replied(&request, 0, "");
    phone.at(5).state.seek(100.0);
    phone.offline();
    phone.at(6).open(&site, "ann");
    assert_eq!(phone.place(&at("pod", 1)), 100.0);
    let car = Device::new();
    car.at(7).open(&site, "ann");
    assert_eq!(car.place(&at("pod", 1)), 100.0);
}

#[test]
fn a_guests_library_goes_to_whoever_signed_in_first_and_never_to_the_next() {
    let site = Site::new();
    let laptop = Device::new();
    laptop.state.follow(show("private", Kind::Podcast));
    laptop.state.site_ready();
    let request = laptop.sent().unwrap();
    let anns = site.answer("ann", &request);
    laptop.state.site_replied(&request, 200, &anns);
    // Ann's connection drops before it is moved in, and Bob signs in next.
    laptop.offline();
    let laptop = Device::reopened(laptop.platform);
    laptop.at(5).open(&site, "bob");
    assert!(!site.holds("bob", "private") && laptop.shows().is_empty());
    laptop.open(&site, "ann");
    assert_eq!(laptop.shows(), ["private"]);
    assert!(site.holds("ann", "private"));
}

#[test]
fn signing_in_while_something_plays_keeps_both_places() {
    let site = Site::new();
    let phone = phone(&site);
    phone.state.site_ready();
    phone.answered(401);
    phone.at(1).state.follow(show("mine", Kind::Podcast));
    phone.listen(&at("mine", 0), 500.0);
    phone.at(2).state.site_ready();
    let request = phone.sent().unwrap();
    let answer = site.answer("ann", &request);
    phone.state.site_replied(&request, 200, &answer);
    let request = phone.sent().unwrap();
    phone.state.play(&at("pod", 1));
    phone.state.audio_playing();
    phone.state.audio_time(30.0, 600.0);
    let answer = site.answer("ann", &request);
    phone.state.site_replied(&request, 200, &answer);
    phone.at(3).state.audio_time(60.0, 600.0);
    phone.state.audio_paused();
    assert_eq!(phone.place(&at("mine", 0)), 500.0);
    assert_eq!(phone.place(&at("pod", 1)), 60.0);
}

#[test]
fn a_show_removed_elsewhere_plays_on_until_it_stops() {
    let site = Site::new();
    let phone = phone(&site);
    let car = Device::new();
    car.open(&site, "ann");
    car.state.follow(show("pod", Kind::Podcast));
    car.at(1).state.play(&at("pod", 0));
    car.state.audio_playing();
    car.settle(&site, "ann");
    phone.at(2).state.unfollow("pod");
    phone.settle(&site, "ann");
    car.platform.take_calls();
    car.at(3).open(&site, "ann");
    car.at(5).state.audio_time(90.0, 600.0);
    car.settle(&site, "ann");
    assert!(car.state.is_playing() && car.platform.take_calls().is_empty());
    car.state.audio_paused();
    car.settle(&site, "ann");
    assert_eq!(car.shows(), ["book"]);
    phone.at(6).open(&site, "ann");
    assert_eq!(phone.shows(), ["book"]);
}

#[test]
fn answers_out_of_order_do_not_stop_it() {
    let site = Site::new();
    let phone = Device::new();
    phone.open(&site, "ann");
    for i in 0..150 {
        phone.state.follow(show(&format!("s{i}"), Kind::Podcast));
    }
    phone.settle(&site, "ann");
    // Opened again: it asks before it has heard from the site's script, and again at a change.
    let phone = Device::reopened(phone.platform);
    phone.platform.site.set(false);
    phone.at(1).state.site_ready();
    phone.state.toggle_queued(&at("s1", 1));
    let sent = phone.platform.sent.take();
    phone.platform.site.set(true);
    let answers: Vec<_> = sent.iter().map(|r| site.answer("ann", r)).collect();
    assert_eq!(sent.len(), 2);
    phone.state.site_replied(&sent[1], 200, &answers[1]);
    phone.state.site_replied(&sent[0], 200, &answers[0]);
    phone.settle(&site, "ann");
    assert_eq!(phone.state.library().unconfirmed(), 0);
    phone.at(2).listen(&at("s3", 1), 577.7);
    phone.settle(&site, "ann");
    assert!(site.holds("ann", "577.7"));
}

#[test]
fn a_restore_read_in_parts_brings_nothing_removed_back() {
    let mut site = Site::new();
    let phone = phone(&site);
    let backup = site.accounts.borrow()["ann"].0.clone();
    phone.at(1).listen(&at("book", 1), 50.0);
    phone.state.unfollow("pod");
    phone.settle(&site, "ann");
    site.accounts.borrow_mut().get_mut("ann").unwrap().0 = backup;
    site.page = 1;
    phone.at(3).open(&site, "ann");
    assert_eq!(phone.shows(), ["book"]);
    assert_eq!(phone.place(&at("book", 1)), 50.0);
}

#[test]
fn a_long_queue_is_kept_and_one_too_long_says_so() {
    let site = Site::new();
    let phone = phone(&site);
    let mut long = show(
        "https://feeds.example.com/a-show-with-a-name/rss",
        Kind::Podcast,
    );
    long.episodes = (0..500)
        .map(|i| Episode {
            id: format!("0b1e6c1e-6f0c-4a53-9a0b-{i:012}"),
            ..long.episodes[0].clone()
        })
        .collect();
    phone.state.follow(long.clone());
    for (i, episode) in long.episodes.iter().enumerate() {
        phone
            .state
            .toggle_queued(&EpisodeRef::new(&long.id, &episode.id));
        if i == 249 {
            phone.settle(&site, "ann");
            assert!(site.holds("ann", &episode.id) && !phone.state.library().queue_too_long());
        }
    }
    assert!(phone.state.library().queue_too_long());
}

/// Signed out, someone listens to `mine` at 500 seconds and signs in as Ann again. Returns the
/// request that is to bring the last of her account.
fn back_in(site: &Site) -> (Device, String) {
    let phone = phone(site);
    phone.state.site_ready();
    phone.answered(401);
    phone.at(1).state.follow(show("mine", Kind::Podcast));
    phone.listen(&at("mine", 0), 500.0);
    phone.at(2).state.site_ready();
    let request = phone.sent().unwrap();
    let answer = site.answer("ann", &request);
    phone.state.site_replied(&request, 200, &answer);
    let request = phone.sent().unwrap();
    (phone, request)
}

#[test]
fn what_is_paused_in_the_player_stays_what_is_shown_when_a_guests_library_moves_in() {
    let site = Site::new();
    let (phone, request) = back_in(&site);
    phone.listen(&at("pod", 1), 30.0);
    let answer = site.answer("ann", &request);
    // Its listening was sent meanwhile or not: the answer to the last request is what counts.
    phone.state.site_replied(&request, 200, &answer);
    phone.settle(&site, "ann");
    phone.at(3).state.toggle();
    phone.state.audio_playing();
    phone.state.audio_time(40.0, 600.0);
    phone.state.audio_paused();
    assert_eq!(phone.place(&at("mine", 0)), 500.0);
    assert_eq!(phone.place(&at("pod", 1)), 40.0);
}

#[test]
fn with_no_room_to_save_an_accounts_copy_a_guest_stays_a_guest() {
    let site = Site::new();
    let laptop = Device::new();
    laptop.state.follow(show("mine", Kind::Podcast));
    laptop.platform.full.set(true);
    laptop.open(&site, "ann");
    assert_eq!(laptop.state.keeping(), Keeping::Guest);
    let laptop = Device::reopened(laptop.platform);
    assert_eq!(laptop.shows(), ["mine"], "nothing is lost");
    laptop.platform.full.set(false);
    laptop.open(&site, "ann");
    assert!(site.holds("ann", "mine"));
    laptop.state.site_ready();
    laptop.answered(401);
    laptop.open(&site, "bob");
    assert!(!site.holds("bob", "mine"));
}

#[test]
fn a_paused_show_removed_as_a_guests_library_moves_in_lets_go_of_its_sound() {
    let site = Site::new();
    let (phone, request) = back_in(&site);
    let car = Device::new();
    car.open(&site, "ann");
    car.at(5).state.unfollow("pod");
    car.settle(&site, "ann");
    phone.state.play(&at("pod", 1));
    phone.state.audio_playing();
    phone.state.audio_paused();
    phone.platform.take_calls();
    // Asked for before the pause, answered after the removal.
    phone.state.site_replied(&request, 0, "");
    phone.at(6).open(&site, "ann");
    assert!(!phone.shows().contains(&"pod".into()));
    phone.state.toggle();
    let track = phone.platform.last_track().unwrap();
    assert_eq!(track.media, "https://e.com/mine/0.mp3");
}

#[test]
fn a_guests_long_podcast_is_cut_in_the_accounts_copy_too() {
    let site = Site::new();
    let laptop = Device::new();
    let mut long = show("long", Kind::Podcast);
    long.episodes = (0..3000)
        .map(|i| Episode {
            id: format!("e{i}"),
            ..long.episodes[0].clone()
        })
        .collect();
    laptop.state.follow(long);
    laptop.state.site_ready();
    let request = laptop.sent().unwrap();
    let answer = site.answer("ann", &request);
    laptop.state.site_replied(&request, 200, &answer);
    let size = laptop.platform.accounts.borrow()["ann"].len();
    assert!(size < 60_000, "{size} bytes");
}

#[test]
fn the_voice_chosen_for_a_book_follows_and_stays() {
    use dogear_core::shelf::{shows, BOOKS};
    let list = include_str!("../../web/public/books/books.json");
    let book = shows(list, BOOKS, NOW).unwrap().remove(0);
    let (id, chapter) = (book.id.clone(), EpisodeRef::new(&book.id, "001"));
    let site = Site::new();
    let (phone, laptop) = (Device::new(), Device::new());
    phone.state.follow(book);
    phone.open(&site, "ann");
    laptop.at(1).open(&site, "ann");
    for (request, _) in laptop.platform.fetches.take() {
        let list = Fetched::Text(list.into());
        laptop.state.fetched(request, list);
    }
    let voice = |device: &Device| device.state.library().show(&id).unwrap().voice.clone();
    // The laptop holds it, paused, in the first voice.
    laptop.at(2).listen(&chapter, 100.0);
    laptop.settle(&site, "ann");
    phone.at(3).open(&site, "ann");
    phone.state.set_voice(&id, "miles");
    phone.settle(&site, "ann");
    assert_eq!(voice(&phone), "miles");
    laptop.at(4).open(&site, "ann");
    assert_eq!(voice(&laptop), "miles");
    // It has to be loaded again, at the new voice's place.
    laptop.state.toggle();
    let track = laptop.platform.last_track().unwrap();
    assert!(track.media.contains("miles"));
    assert!((track.start - 93.0).abs() < 4.0, "{}", track.start);
    laptop.state.audio_playing();
    // While it plays, a change waits.
    phone.at(5).state.set_voice(&id, "maeve");
    phone.settle(&site, "ann");
    laptop.at(6).open(&site, "ann");
    assert_eq!(voice(&laptop), "miles");
    // Removed on one, its chapters go from the other.
    laptop.state.audio_paused();
    laptop.settle(&site, "ann");
    phone.at(8).state.unfollow(&id);
    phone.settle(&site, "ann");
    laptop.platform.take_calls();
    laptop.at(9).open(&site, "ann");
    let calls = laptop.platform.take_calls();
    assert!(calls.contains(&"forget monte-cristo".to_string()));
}
