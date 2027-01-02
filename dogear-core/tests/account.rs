//! One library on several devices: each an `AppState` of its own, joined by a stand-in for the
//! site that keeps its rules (the newest of each key, and what changed since a revision).

use dogear_core::model::{Episode, EpisodeRef, Kind, Library};
use dogear_core::platform::PickedFile;
use dogear_core::state::Keeping;
use dogear_core::Screen;
use serde_json::json;

mod site;
use site::*;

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
            notes: None,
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
            notes: None,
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
fn signing_out_is_offered_only_where_the_site_is_not_around_the_app() {
    let site = Site::new();
    let phone = phone(&site);
    assert!(!phone.state.can_sign_out(), "the site's menu has it");
    phone.platform.own_address.set(true);
    assert!(phone.state.can_sign_out());
    phone.listen(&at("book", 1), 250.0);
    phone.state.audio_playing();
    phone.state.sign_out();
    let calls = phone.platform.take_calls();
    assert!(calls.ends_with(&["pause".into(), "sign out".into()]));

    let guest = Device::new();
    guest.platform.own_address.set(true);
    assert!(!guest.state.can_sign_out(), "nobody is signed in");
}

#[test]
fn guest_page_reaches_another_device_and_a_plain_seek_replaces_it() {
    let site = Site::new();
    let mac = Device::new();
    let mut book = show("classic", Kind::Book);
    book.episodes[1].media = "read:classic/001".into();
    let at = at("classic", 1);
    mac.state.follow(book);
    mac.state.play(&at);
    mac.state.narrated_time(123., 600., Some(4.25));
    mac.state.audio_paused();
    mac.at(2).open(&site, "ann");
    let phone = Device::new();
    phone.at(3).open(&site, "ann");
    phone.state.toggle();
    assert_eq!(phone.platform.last_track().unwrap().cursor, Some(4.25));
    phone.state.seek(327.);
    phone.state.audio_paused();
    phone.settle(&site, "ann");
    mac.at(4).open(&site, "ann");
    assert_eq!(mac.state.position(), 327.);
    let third = Device::new();
    third.at(5).open(&site, "ann");
    third.state.toggle();
    assert_eq!(third.platform.last_track().unwrap().cursor, None);
}

#[test]
fn replacing_a_native_connection_cancels_an_outstanding_library_read() {
    let site = Site::new();
    let mac = phone(&site);
    mac.state.site_ready();
    let _old_request = mac.sent().unwrap();
    mac.state.connection_changed();
    mac.answered(401);
    assert_eq!(mac.state.keeping(), Keeping::Guest);
    assert!(mac.shows().is_empty());
    mac.state.connection_changed();
    mac.settle(&site, "ann");
    assert_eq!(mac.shows(), ["pod", "book"]);
}

#[test]
fn phone_page_turn_reaches_read_to_me_on_a_new_and_a_paused_mac() {
    use dogear_core::shelf::{shows, BOOKS};
    use dogear_core::state::BookMode::Listen;

    let site = Site::new();
    let phone = Device::new();
    phone.open(&site, "ann");
    let book = shows(
        r#"{"shows":[{"id":"b","kind":"book","title":"Book","episodes":[
        {"id":"001","title":"One","media":"read:b/001","secs":600}]}]}"#,
        BOOKS,
        1,
    )
    .unwrap()
    .remove(0);
    let chapter = EpisodeRef::new(&book.id, "001");
    phone.state.follow(book);
    phone.state.set_voice(&chapter.show, "delia");
    phone.state.read_book(&chapter);
    phone.state.passages();
    let passage = "One two three four";
    phone
        .state
        .chapter_text(1, vec!["Beginning".into(), passage.into()]);
    phone.settle(&site, "ann");
    let mac = Device::new();
    for (minute, word) in [(1, "two"), (30, "three")] {
        let anchor = 1. + passage.find(word).unwrap() as f64 / passage.len() as f64;
        phone.at(minute).state.turn_page(anchor);
        phone.settle(&site, "ann");
        mac.at(minute + 10).open(&site, "ann");
        assert_eq!(mac.state.current(), Some(chapter.clone()));
        mac.state.read_book(&chapter);
        assert_eq!(mac.state.cursor(&[]), anchor);
        mac.state.set_book_mode(Listen);
        let track = mac.platform.last_track().unwrap();
        assert_eq!(track.cursor, Some(anchor));
        assert_eq!(track.media, "read:delia/b/001");
        mac.state.audio_playing();
        mac.state.audio_paused();
        mac.settle(&site, "ann");
    }
}
