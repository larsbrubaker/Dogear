//! Where the tabs lead, and opening where the page was, driven through `AppState`.

use std::rc::Rc;

use dogear_core::model::{EpisodeRef, Kind, Show};
use dogear_core::platform::RecordingPlatform;
use dogear_core::shelf::{shows, BOOKS};
use dogear_core::state::Screen;
use dogear_core::AppState;

const NOW: i64 = 1_798_718_400_000;

fn show(id: &str, kind: Kind) -> Show {
    let list = format!(
        r#"{{"shows":[{{"id":"{id}","kind":"book","title":"It","episodes":[
            {{"id":"1","title":"One","media":"/{id}/1","secs":900}},
            {{"id":"2","title":"Two","media":"/{id}/2","secs":900}}]}}]}}"#
    );
    let mut show = shows(&list, BOOKS, NOW).unwrap().remove(0);
    show.kind = kind;
    show
}

fn start() -> (AppState, Rc<RecordingPlatform>) {
    let platform = Rc::new(RecordingPlatform::default());
    platform.now.set(NOW);
    (AppState::new(platform.clone()), platform)
}

fn first(show: &Show) -> EpisodeRef {
    EpisodeRef::new(&show.id, "1")
}

#[test]
fn loading_the_page_again_opens_the_book_it_was_on() {
    let (state, platform) = start();
    let book = show("book", Kind::Book);
    state.follow(book.clone());
    state.open_tab(Screen::Library);
    state.open(Screen::Show(book.id.clone()));

    let again = AppState::new(platform.clone());
    assert_eq!(again.screen(), Screen::Show(book.id.clone()));
    assert_eq!(again.tab(), Screen::Library);
    again.back();
    assert_eq!(again.screen(), Screen::Library);
    assert_eq!(AppState::new(platform.clone()).screen(), Screen::Library);

    // A new tab has nothing to return to.
    platform.way.replace(None);
    assert_eq!(AppState::new(platform).screen(), Screen::Home);
}

#[test]
fn what_is_gone_is_not_returned_to() {
    let (state, platform) = start();
    state.open_tab(Screen::Library);
    state.open(Screen::Show("gone".into()));
    assert_eq!(AppState::new(platform.clone()).screen(), Screen::Library);
    platform.way.replace(Some("not a way".into()));
    assert_eq!(AppState::new(platform).screen(), Screen::Home);
}

#[test]
fn continue_opens_the_book_being_heard_and_then_the_list() {
    let (state, _) = start();
    let book = show("book", Kind::Book);
    state.follow(book.clone());
    state.open_continue();
    assert_eq!(state.screen(), Screen::Home, "nothing is being heard");

    state.play(&first(&book));
    state.open_tab(Screen::Library);
    state.open_continue();
    assert_eq!(state.screen(), Screen::Show(book.id.clone()));
    assert_eq!(state.tab(), Screen::Home);
    state.open_continue();
    assert_eq!(state.screen(), Screen::Home);
}

#[test]
fn continue_stays_on_the_list_for_a_podcast_and_opens_a_playlist() {
    let (state, _) = start();
    let (podcast, album) = (show("cast", Kind::Podcast), show("album", Kind::Album));
    state.follow(podcast.clone());
    state.follow(album.clone());
    state.play(&first(&podcast));
    state.open_continue();
    assert_eq!(state.screen(), Screen::Home);

    state.new_playlist();
    let id = state.library().playlists[0].id.clone();
    state.toggle_song(&id, &first(&album));
    state.play_in(&id, &first(&album));
    state.open_tab(Screen::Library);
    state.open_continue();
    assert_eq!(state.screen(), Screen::Playlist(id));
}
