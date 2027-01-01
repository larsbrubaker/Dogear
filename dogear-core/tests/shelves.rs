//! Books read aloud and the games' music, driven through `AppState`.

use std::rc::Rc;

use dogear_core::model::{EpisodeRef, Kind, Show};
use dogear_core::platform::{Fetched, RecordingPlatform};
use dogear_core::shelf::{shows, BOOKS, MUSIC};
use dogear_core::AppState;

const NOW: i64 = 1_798_718_400_000;

fn shelf(kind: &str, media: &str) -> String {
    let parts: Vec<String> = (1..=4)
        .map(|i| format!(r#"{{"id":"{i}","title":"Part {i}","media":"{media}{i}","secs":1000}}"#))
        .collect();
    format!(
        r#"{{"shows":[{{"id":"it","kind":"{kind}","title":"It","episodes":[{}]}}]}}"#,
        parts.join(",")
    )
}

fn with(show: Show) -> (AppState, Rc<RecordingPlatform>) {
    let platform = Rc::new(RecordingPlatform::default());
    platform.now.set(NOW);
    let state = AppState::new(platform.clone());
    state.follow(show);
    (state, platform)
}

fn book() -> Show {
    shows(&shelf("book", "read:it/"), BOOKS, NOW)
        .unwrap()
        .remove(0)
}
fn album() -> Show {
    shows(&shelf("album", "/m/"), MUSIC, NOW).unwrap().remove(0)
}

fn heard(state: &AppState, platform: &RecordingPlatform, to: f64, secs: f64) {
    platform.now.set(platform.now.get() + 10_000);
    state.audio_playing();
    state.audio_time(to, secs);
}

#[test]
fn a_chapter_is_read_by_the_voice_chosen_and_the_next_two_are_made_ahead() {
    let (state, platform) = with(book());
    let show = book().id;
    state.play(&EpisodeRef::new(&show, "1"));
    let track = platform.last_track().unwrap();
    assert_eq!(track.media, "read:spencer/it/1");
    assert_eq!(track.next, ["read:spencer/it/2", "read:spencer/it/3"]);
    heard(&state, &platform, 500.0, 1000.0);

    // Miles is quicker, so the same words come sooner.
    state.set_voice(&show, "miles");
    let track = platform.last_track().unwrap();
    assert_eq!(track.media, "read:miles/it/1");
    assert!((track.start - 465.0).abs() < 1.0, "{}", track.start);
    assert_eq!(state.library().show(&show).unwrap().voice, "miles");

    // Choosing while nothing plays starts nothing.
    state.audio_playing();
    state.toggle();
    state.audio_paused();
    let before = platform.tracks.borrow().len();
    state.set_voice(&show, "hugh");
    assert_eq!(platform.tracks.borrow().len(), before);
    state.toggle();
    assert_eq!(platform.last_track().unwrap().media, "read:hugh/it/1");
}

#[test]
fn a_book_no_longer_followed_leaves_no_chapters_behind() {
    let (state, platform) = with(book());
    state.unfollow(&book().id);
    assert_eq!(platform.take_calls(), ["forget it"]);
}

#[test]
fn what_getting_the_voice_says_goes_once_it_reads() {
    let (state, platform) = with(book());
    let version = state.version();
    state.audio_readying(Some(1));
    // Nothing was asked for, so nothing is said.
    assert_eq!(state.readying(), None);
    assert_eq!(state.version(), version);
    state.play(&EpisodeRef::new(&book().id, "1"));
    assert_eq!(state.readying(), None);
    state.audio_readying(Some(40));
    assert!(state.readying().unwrap().contains("40%"));
    assert_eq!(state.voice_download_percent(), Some(40));
    state.audio_readying(Some(100));
    assert_eq!(state.voice_download_percent(), Some(100));
    state.audio_readying(None);
    assert_eq!(state.voice_download_percent(), None);
    heard(&state, &platform, 1.0, 1000.0);
    assert_eq!(state.readying(), None);
}

#[test]
fn an_album_goes_on_and_a_song_heard_starts_over() {
    let (state, platform) = with(album());
    let song = |i: &str| EpisodeRef::new(&album().id, i);
    state.play(&song("1"));
    assert_eq!(platform.last_track().unwrap().media, "/m/1");
    assert!(platform.last_track().unwrap().next.is_empty());
    // Ninety seconds from its end it isn't over, as an episode would be.
    heard(&state, &platform, 910.0, 1000.0);
    state.play(&song("3"));
    state.play(&song("1"));
    assert_eq!(platform.last_track().unwrap().start, 910.0);
    heard(&state, &platform, 999.0, 1000.0);
    state.audio_ended();
    assert_eq!(state.current(), Some(song("2")));
    state.play(&song("1"));
    assert_eq!(platform.last_track().unwrap().start, 0.0);
}

#[test]
fn an_album_you_have_takes_a_corrected_name_from_its_shelf() {
    let (state, platform) = with(album());
    state.look_for_music();
    let asked = platform.fetches.take();
    let asked: Vec<_> = asked.iter().filter(|(_, url)| url == MUSIC).collect();
    assert_eq!(asked.len(), 2, "the album's own list, and the whole shelf");
    for ((request, _), name) in asked.into_iter().zip(["Chad", "Max"]) {
        let list = shelf("album", "/m/").replace(
            r#""title":"It""#,
            &format!(r#""title":"It","author":"{name}""#),
        );
        state.fetched(*request, Fetched::Text(list));
        let library = state.library();
        let ours = library.show(&album().id).unwrap();
        assert_eq!((ours.author.as_str(), ours.episodes.len()), (name, 4));
    }
}

#[test]
fn a_shelf_is_searched_by_title_and_author() {
    let (state, platform) = with(album());
    state.look_for_books();
    let asked = platform.fetches.take();
    let (request, _) = asked.iter().find(|(_, url)| url == BOOKS).unwrap();
    state.fetched(*request, Fetched::Text(shelf("book", "read:it/")));
    let found = state.books_to_read_named("IT").remove(0);
    assert_eq!(found.show.kind, Kind::Book);
    // The list has no chapters; the book's own is read once it is followed.
    state.follow(Show {
        episodes: Vec::new(),
        ..found.show
    });
    let (request, url) = platform.fetches.take().pop().unwrap();
    assert_eq!(url, "books/it/chapters.json");
    state.fetched(request, Fetched::Text(shelf("book", "read:it/")));
    assert_eq!(state.library().show(&book().id).unwrap().episodes.len(), 4);

    assert!(state.books_to_read_named("it dune").is_empty());
}

/// Hearing a voice is a recording of it, so nothing is downloaded or read.
#[test]
fn a_voice_can_be_heard_before_it_is_chosen() {
    let (state, platform) = with(book());
    state.sample_voice("miles");
    assert_eq!(state.sampled(), Some("miles"));
    state.sample_voice("delia");
    state.sample_voice("delia");
    assert_eq!(state.sampled(), None);
    assert_eq!(
        platform.take_calls(),
        [
            "sample samples/miles.m4a",
            "stop sample",
            "sample samples/delia.m4a",
            "stop sample"
        ]
    );
    // The book is quiet for it, and quiets it.
    state.play(&EpisodeRef::new(&book().id, "1"));
    heard(&state, &platform, 90.0, 1000.0);
    platform.take_calls();
    state.sample_voice("hugh");
    state.audio_paused();
    assert_eq!(platform.take_calls(), ["pause", "sample samples/hugh.m4a"]);
    state.toggle();
    assert_eq!(state.sampled(), None);
    state.audio_playing();
    state.sample_voice("hugh");
    state.sample_ended();
    assert_eq!(state.sampled(), None);
    for voice in &dogear_core::shelf::VOICES {
        let file = dogear_core::shelf::sample_url(voice.id);
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/public/");
        assert!(std::path::Path::new(folder).join(file).exists());
    }
}
