//! The player's rules, driven through `AppState` the way the page and the audio drive it.

use std::rc::Rc;

use dogear_core::model::{Episode, EpisodeRef, Kind, Library, Show, Source};
use dogear_core::platform::{Fetched, PickedFile, RecordingPlatform};
use dogear_core::state::{SearchList, Sleep};
use dogear_core::{AppState, Screen};

const NOW: i64 = 1_798_718_400_000;

fn show(id: &str, kind: Kind) -> Show {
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

fn setup() -> (AppState, Rc<RecordingPlatform>) {
    let mut library = Library::default();
    library.add_show(show("pod", Kind::Podcast));
    library.add_show(show("book", Kind::Book));
    let platform = Rc::new(RecordingPlatform::default());
    platform.now.set(NOW);
    platform.saved.replace(Some(library.to_json()));
    (AppState::new(platform.clone()), platform)
}

fn at(show: &str, i: usize) -> EpisodeRef {
    EpisodeRef::new(show, &format!("e{i}"))
}

fn listen(state: &AppState, platform: &RecordingPlatform, to: f64) {
    platform.now.set(platform.now.get() + 10_000);
    state.audio_playing();
    state.audio_time(to, 600.0);
}

#[test]
fn a_new_session_resumes_where_the_last_one_stopped() {
    let (state, platform) = setup();
    state.play(&at("pod", 1));
    listen(&state, &platform, 250.0);
    // The page is closed with no warning at all.
    let again = AppState::new(platform.clone());
    assert_eq!(again.current(), Some(at("pod", 1)));
    assert_eq!((again.position(), again.is_playing()), (250.0, false));
    platform.now.set(platform.now.get() + 2 * 3_600_000);
    again.toggle();
    assert_eq!(platform.last_track().unwrap().start, 240.0);
}

#[test]
fn skipping_and_dragging_move_the_sound_and_are_written_down() {
    let (state, platform) = setup();
    let written = || AppState::new(platform.clone()).position();
    state.play(&at("pod", 1));
    listen(&state, &platform, 100.0);
    state.skip_forward();
    assert_eq!((state.position(), written()), (130.0, 130.0));
    state.skip_back();
    assert_eq!((state.position(), written()), (115.0, 115.0));
    state.seek(400.0);
    assert_eq!((state.position(), written()), (400.0, 400.0));
    // Before anything is loaded, too: the page has just opened on the last thing played.
    let again = AppState::new(platform.clone());
    again.skip_back();
    assert_eq!((again.position(), written()), (385.0, 385.0));
    again.seek(5.0);
    again.skip_back();
    assert_eq!(again.position(), 0.0);
}

#[test]
fn switching_keeps_both_places() {
    let (state, platform) = setup();
    state.play(&at("pod", 1));
    listen(&state, &platform, 100.0);
    state.play(&at("book", 0));
    listen(&state, &platform, 50.0);
    state.play(&at("pod", 1));
    assert_eq!(platform.last_track().unwrap().start, 100.0);
    assert_eq!(state.library().progress(&at("book", 0)).pos, 50.0);
}

#[test]
fn a_book_goes_on_to_its_next_chapter_and_a_podcast_stops() {
    let (state, platform) = setup();
    state.play(&at("book", 0));
    listen(&state, &platform, 599.0);
    state.audio_ended();
    assert_eq!(state.current(), Some(at("book", 1)));
    assert!(state.library().progress(&at("book", 0)).done);

    state.play(&at("pod", 2));
    let played = platform.tracks.borrow().len();
    state.audio_ended();
    assert_eq!(state.current(), None);
    assert_eq!(platform.tracks.borrow().len(), played);
}

#[test]
fn the_queue_plays_in_order_and_empties() {
    let (state, _platform) = setup();
    state.toggle_queued(&at("pod", 2));
    state.toggle_queued(&at("pod", 3));
    state.play(&at("pod", 0));
    state.audio_ended();
    assert_eq!(state.current(), Some(at("pod", 2)));
    state.audio_ended();
    assert_eq!(state.current(), Some(at("pod", 3)));
    assert!(state.library().queue.is_empty());
}

#[test]
fn the_sleep_timer_pauses_and_end_of_episode_does_not_go_on() {
    let (state, platform) = setup();
    state.play(&at("book", 0));
    listen(&state, &platform, 10.0);
    state.next_sleep();
    platform.now.set(platform.now.get() + 14 * 60_000);
    state.audio_time(20.0, 600.0);
    assert!(!platform.take_calls().contains(&"pause".to_string()));
    platform.now.set(platform.now.get() + 60_000);
    state.audio_time(30.0, 600.0);
    assert!(platform.take_calls().contains(&"pause".to_string()));
    assert_eq!(state.sleep(), Sleep::Off);

    for minutes in [15, 30, 45, 60] {
        state.next_sleep();
        assert!(matches!(state.sleep(), Sleep::At { minutes: m, .. } if m == minutes));
    }
    state.next_sleep();
    assert_eq!(state.sleep(), Sleep::EndOfEpisode);
    let played = platform.tracks.borrow().len();
    state.audio_ended();
    assert_eq!(platform.tracks.borrow().len(), played);
    assert_eq!(state.current(), Some(at("book", 1)), "ready for next time");
    assert!(!state.is_playing());
}

#[test]
fn speed_belongs_to_the_show() {
    let (state, platform) = setup();
    state.play(&at("pod", 0));
    state.set_speed(state.speed() + 0.1);
    state.set_speed(state.speed() + 0.1);
    assert_eq!(state.speed(), 1.2);
    state.play(&at("book", 0));
    assert_eq!(platform.last_track().unwrap().speed, 1.0);
    state.play(&at("pod", 0));
    assert_eq!(platform.last_track().unwrap().speed, 1.2);
}

#[test]
fn a_failure_keeps_the_place_and_play_tries_again() {
    let (state, platform) = setup();
    state.play(&at("pod", 0));
    listen(&state, &platform, 300.0);
    state.audio_failed();
    assert!(state.notice().is_some());
    state.toggle();
    assert_eq!(platform.last_track().unwrap().start, 300.0);
}

#[test]
fn marking_the_playing_one_finished_stops_it_and_it_stays_finished() {
    let (state, platform) = setup();
    state.play(&at("pod", 0));
    listen(&state, &platform, 300.0);
    state.set_done(&at("pod", 0), true);
    // The sound's own last words arrive late.
    state.audio_paused();
    state.audio_time(300.0, 600.0);
    assert!(state.library().progress(&at("pod", 0)).done);
    assert!(state.library().in_progress().is_empty());
}

#[test]
fn search_follow_and_read_the_episodes() {
    let (state, platform) = setup();
    state.find("tides");
    let asked = platform.fetches.take();
    assert_eq!(asked.len(), 2);
    let podcasts = r#"{"results":[{"collectionId":7,"collectionName":"Tides","artistName":"Ann","feedUrl":"https://e.com/tides"}]}"#;
    state.fetched(asked[0].0, Fetched::Text(podcasts.into()));
    state.fetched(asked[1].0, Fetched::Failed);
    let search = state.search();
    let SearchList::Found(found) = search.podcasts else {
        panic!("no podcasts")
    };
    assert_eq!(search.books, SearchList::Failed);

    state.follow(found[0].show.clone());
    assert_eq!(state.screen(), Screen::Show("https://e.com/tides".into()));
    let (ticket, url) = platform.fetches.take().remove(0);
    assert!(url.contains("lookup?id=7"));
    // Apple has nothing, so the show's own feed is asked.
    state.fetched(ticket, Fetched::Text(r#"{"results":[]}"#.into()));
    let (ticket, url) = platform.fetches.take().remove(0);
    assert_eq!(url, "https://e.com/tides");
    let feed = r#"<rss><channel><title>T</title><item><title>One</title><enclosure url="https://e.com/1.mp3"/></item></channel></rss>"#;
    state.fetched(ticket, Fetched::Text(feed.into()));
    assert_eq!(
        state
            .library()
            .show("https://e.com/tides")
            .unwrap()
            .episodes
            .len(),
        1
    );

    // Finding it again must not empty it.
    state.follow(found[0].show.clone());
    assert_eq!(
        state
            .library()
            .show("https://e.com/tides")
            .unwrap()
            .episodes
            .len(),
        1
    );
}

#[test]
fn a_late_answer_does_not_replace_a_newer_search() {
    let (state, platform) = setup();
    state.find("one");
    let old = platform.fetches.take();
    state.find("two");
    state.fetched(old[0].0, Fetched::Text(r#"{"results":[]}"#.into()));
    assert_eq!(state.search().podcasts, SearchList::Looking);
}

#[test]
fn pasted_addresses_and_files_become_shows() {
    let (state, platform) = setup();
    state.find("https://e.com/talks/My%20Talk.mp3?key=secret");
    assert!(
        platform.fetches.borrow().is_empty(),
        "a sound file is not downloaded to look at it"
    );
    assert_eq!(state.library().shows.last().unwrap().title, "My Talk");

    let file = |key: &str, name: &str| PickedFile {
        key: key.into(),
        name: name.into(),
    };
    state.files_picked(vec![
        file("b", "Dune - Chapter 10.mp3"),
        file("a", "Dune - Chapter 2.mp3"),
    ]);
    let show = state.library().shows.last().unwrap().clone();
    assert_eq!(
        (show.title.as_str(), show.episodes[0].media.as_str()),
        ("Dune", "file:a")
    );
    platform.take_calls();
    state.unfollow(&show.id);
    assert_eq!(platform.take_calls(), ["delete a", "delete b"]);
}

#[test]
fn a_pasted_feed_opens_unless_you_have_moved_on() {
    const FEED: &str = r#"<rss><channel><title>Talks</title><item><title>One</title><guid>1</guid><enclosure url="https://e.com/1.mp3" type="audio/mpeg"/></item></channel></rss>"#;
    for moved_on in [false, true] {
        let (state, platform) = setup();
        state.open_tab(Screen::Add);
        state.find("https://e.com/feed");
        if moved_on {
            state.open_tab(Screen::Home);
        }
        let ticket = platform.fetches.take()[0].0;
        state.fetched(ticket, Fetched::Text(FEED.into()));
        assert_eq!(state.library().shows.last().unwrap().title, "Talks");
        let there = matches!(state.screen(), Screen::Show(_));
        assert_eq!(there, !moved_on);
    }
}
