use dogear_core::model::EpisodeRef;
use dogear_core::platform::RecordingPlatform;
use dogear_core::shelf::{shows, BOOKS};
use dogear_core::state::BookMode::{Along, Listen, Read};
use dogear_core::{AppState, Screen};
use std::rc::Rc;

fn setup() -> (AppState, Rc<RecordingPlatform>, EpisodeRef) {
    let platform = Rc::new(RecordingPlatform::default());
    platform.now.set(1_000_000);
    let state = AppState::new(platform.clone());
    let book = shows(
        r#"{"shows":[{"id":"b","kind":"book","title":"Test","episodes":[
        {"id":"001","title":"One","media":"read:b/001","secs":600},
        {"id":"002","title":"Two","media":"read:b/002","secs":1800}]}]}"#,
        BOOKS,
        1,
    )
    .unwrap()
    .remove(0);
    let at = EpisodeRef::new(&book.id, "001");
    state.follow(book);
    (state, platform, at)
}

#[test]
fn all_modes_share_the_same_audio_and_page_after_reloading() {
    let (state, platform, at) = setup();
    state.play(&at);
    state.audio_playing();
    state.narrated_time(300., 600., Some(1.25));
    assert_eq!(state.book_line(300.).unwrap().1, "Book 12%");
    state.set_book_mode(Along);
    assert!(state.is_playing());
    assert_eq!(platform.tracks.borrow().len(), 1);
    state.set_book_mode(Read);
    assert!(!state.is_playing());
    platform.now.set(10_000_000);
    platform.take_calls();
    state.set_book_mode(Listen);
    assert_eq!(platform.take_calls(), ["resume"]);
    assert_eq!(state.position(), 300.);
    state.set_book_mode(Read);
    assert!(state.passages().is_none());
    state.chapter_text(1, vec!["aaaa".into(), "bbbb".into(), "cccc".into()]);
    state.turn_page(2.75);
    state.resize_text(2);
    state.open(Screen::Playing);
    state.narrated_time(1., 600., Some(0.1));
    let reopened = AppState::new(platform.clone());
    assert_eq!(reopened.book_mode(), Read);
    assert_eq!(reopened.text_size(), 21.);
    assert_eq!(reopened.position(), 550.);
    assert_eq!(reopened.cursor(&[]), 2.75);
    assert!(!reopened.library().progress(&at).done);
    reopened.set_book_mode(Along);
    let track = platform.last_track().unwrap();
    assert_eq!(track.cursor, Some(2.75));
    assert_eq!(track.start, 550.);
    reopened.set_book_mode(Listen);
    assert_eq!(platform.tracks.borrow().len(), 2);
}

#[test]
fn reading_needs_no_voice_and_old_text_cannot_replace_a_new_chapter() {
    let (state, platform, at) = setup();
    state.read_book(&at);
    state.passages();
    state.adjacent_chapter(true);
    assert!(state.library().progress(&at).done);
    assert_eq!(state.current().unwrap().episode, "002");
    state.passages();
    state.chapter_text(1, vec!["old".into()]);
    assert!(state.passages().is_none());
    state.chapter_text(2, vec!["new".into()]);
    assert_eq!(state.passages().unwrap()[0], "new");
    assert!(platform.tracks.borrow().is_empty());
    state.turn_page(0.5);
    assert_eq!(state.position(), 900.);
    state.set_book_mode(Listen);
    assert_eq!(platform.last_track().unwrap().cursor, Some(0.5));
    state.seek(30.);
    state.set_book_mode(Read);
    assert!(state.cursor(&["new".into()]) < 0.1);
}

#[test]
fn voice_changes_and_returning_to_the_previous_chapter_keep_a_text_anchor() {
    let (state, platform, at) = setup();
    state.read_book(&at);
    state.passages();
    state.chapter_text(1, vec!["first".into(), "last".into()]);
    state.turn_page(1.2);
    state.set_voice(&at.show, "miles");
    state.set_book_mode(Along);
    assert_eq!(platform.last_track().unwrap().cursor, Some(1.2));
    state.set_book_mode(Read);
    state.adjacent_chapter(true);
    state.passages();
    state.adjacent_chapter(false);
    state.passages();
    state.chapter_text(3, vec!["first".into(), "last".into()]);
    state.set_book_mode(Listen);
    assert_eq!(platform.last_track().unwrap().cursor, Some(1.));
}

#[test]
fn book_navigation_weights_chapters_and_can_restore_a_silent_page() {
    let (state, platform, at) = setup();
    state.read_book(&at);
    state.passages();
    state.chapter_text(1, vec!["one".into(), "two".into()]);
    state.turn_page(1.25);
    state.seek_book(0.25);
    assert_eq!(state.current().unwrap().episode, "002");
    assert_eq!(state.position(), 0.);
    assert_eq!(state.book_mode(), Read);
    state.return_to_location();
    assert_eq!(state.cursor(&[]), 1.25);
    assert_eq!(state.position(), 375.);
    assert_eq!(state.library().in_progress()[0], at);
    state.seek_book(0.75);
    assert_eq!(state.position(), 1200.);
    assert_eq!(state.book_line(state.position()).unwrap().1, "Book 75%");
    assert!(platform.tracks.borrow().is_empty());
    let reopened = AppState::new(platform);
    assert_eq!(reopened.current().unwrap().episode, "002");
    assert_eq!(reopened.position(), 1200.);
}

#[test]
fn book_navigation_respects_pause_and_does_not_consume_the_queue() {
    let (state, platform, at) = setup();
    state.play(&at);
    state.audio_time(275., 600.);
    state.audio_paused();
    let target = EpisodeRef::new(&at.show, "002");
    state.toggle_queued(&target);
    state.seek_book(0.50);
    assert_eq!(state.position(), 600.);
    assert!(!state.is_playing());
    assert_eq!(platform.tracks.borrow().len(), 1);
    assert!(state.is_queued(&target));
    state.return_to_location();
    state.toggle();
    state.seek_book(0.75);
    assert!(state.is_playing());
    assert_eq!(platform.last_track().unwrap().start, 1200.);
    assert!(state.is_queued(&target));
}

#[test]
fn read_along_turns_resume_only_when_playing() {
    let (state, platform, at) = setup();
    state.read_book(&at);
    state.passages();
    state.chapter_text(1, vec!["first".into(), "later".into()]);
    state.set_book_mode(Along);
    state.audio_playing();
    state.turn_page(1.25);
    let track = platform.last_track().unwrap();
    assert_eq!(track.cursor, Some(1.25));
    assert_eq!(track.start, 375.);
    assert!(state.is_playing());
    state.audio_paused();
    let plays = platform.tracks.borrow().len();
    state.turn_page(0.);
    assert!(!state.is_playing());
    assert_eq!(platform.tracks.borrow().len(), plays);
    state.toggle();
    assert_eq!(platform.last_track().unwrap().cursor, Some(0.));
    state.adjacent_chapter(true);
    assert_eq!(state.current().unwrap().episode, "002");
    assert!(state.is_playing());
    assert_eq!(state.book_mode(), Along);
    assert_eq!(platform.last_track().unwrap().start, 0.);
    assert_eq!(platform.last_track().unwrap().cursor, Some(0.));
    state.adjacent_chapter(false);
    assert_eq!(state.current(), Some(at));
    assert!(state.position() < state.duration());
    assert!(state.is_playing());
}
