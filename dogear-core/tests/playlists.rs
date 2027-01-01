//! Playlists, driven through `AppState`.

use std::rc::Rc;

use dogear_core::model::{EpisodeRef, Kind, Library};
use dogear_core::platform::{Fetched, RecordingPlatform};
use dogear_core::{AppState, Screen};

#[allow(dead_code)]
mod site;
use site::*;

fn song(album: &str, i: usize) -> EpisodeRef {
    EpisodeRef::new(album, &format!("e{i}"))
}

fn with_albums() -> (AppState, Rc<RecordingPlatform>) {
    let platform = Rc::new(RecordingPlatform::default());
    platform.now.set(NOW);
    let state = AppState::new(platform.clone());
    state.follow(show("rock", Kind::Album));
    state.follow(show("keys", Kind::Album));
    (state, platform)
}

fn made(state: &AppState, songs: &[EpisodeRef]) -> String {
    let id = state.new_playlist();
    for at in songs {
        state.toggle_song(&id, at);
    }
    id
}

fn ended(state: &AppState) -> Option<EpisodeRef> {
    state.audio_playing();
    state.audio_ended();
    state.current()
}

#[test]
fn it_plays_in_your_order_across_albums_and_then_stops() {
    let (state, _) = with_albums();
    let songs = [song("keys", 2), song("rock", 0), song("keys", 1)];
    let id = made(&state, &songs);
    state.play_in(&id, &songs[0]);
    assert_eq!(state.playing_list().as_deref(), Some("Playlist 1"));
    assert_eq!(ended(&state), Some(songs[1].clone()));
    // Something put in the queue is heard in between.
    state.toggle_queued(&song("rock", 3));
    assert_eq!(ended(&state), Some(song("rock", 3)));
    assert_eq!(ended(&state), Some(songs[2].clone()));
    assert_eq!(ended(&state), None);
    assert!(!state.is_playing());
    assert_eq!(state.playing_list(), None);
    // The same song picked on its album goes on with the album.
    state.play(&song("rock", 0));
    assert_eq!(ended(&state), Some(song("rock", 1)));
}

#[test]
fn a_reload_goes_on_in_the_playlist() {
    let (state, platform) = with_albums();
    let songs = [song("keys", 2), song("rock", 0)];
    let id = made(&state, &songs);
    state.play_in(&id, &songs[0]);
    state.audio_playing();
    state.page_hidden();
    let again = AppState::new(platform);
    again.toggle();
    assert_eq!(ended(&again), Some(songs[1].clone()));
}

#[test]
fn changing_it_while_it_plays_keeps_what_comes_next() {
    let (state, _) = with_albums();
    let songs = [song("rock", 0), song("rock", 1), song("rock", 2)];
    let id = made(&state, &songs);
    state.play_in(&id, &songs[1]);
    state.toggle_song(&id, &songs[1]);
    assert!(state.is_playing());
    assert_eq!(ended(&state), Some(songs[2].clone()));
    // The first taken out while it plays: the new first is next.
    state.play_in(&id, &songs[0]);
    state.toggle_song(&id, &songs[0]);
    assert_eq!(ended(&state), Some(songs[2].clone()));
    // Moved up, it is followed by what it is now before.
    state.toggle_song(&id, &songs[0]);
    state.move_song(&id, &songs[0], false);
    state.move_song(&id, &songs[0], false);
    assert_eq!(
        state.library().songs(&id),
        [songs[0].clone(), songs[2].clone()]
    );
    assert_eq!(ended(&state), None, "it was the last");
}

#[test]
fn a_song_on_two_albums_is_one_song_and_an_album_removed_takes_its_songs() {
    let (state, platform) = with_albums();
    let list = r#"{"shows":[
        {"id":"all","kind":"album","title":"All","episodes":[
            {"id":"1","title":"One","media":"/m/1"},{"id":"2","title":"Two","media":"/m/2"}]},
        {"id":"a","kind":"album","title":"A","episodes":[{"id":"1","title":"One","media":"/m/1"}]},
        {"id":"b","kind":"album","title":"B","episodes":[{"id":"2","title":"Two","media":"/m/2"}]}]}"#;
    state.look_for_music();
    let (ticket, _) = platform.fetches.take().pop().unwrap();
    state.fetched(ticket, Fetched::Text(list.into()));
    let titles: Vec<_> = state.albums().into_iter().map(|a| a.title).collect();
    assert_eq!(titles, ["A", "B", "rock", "keys"]);
    let of = |album: &str| EpisodeRef::new(&format!("shelf:/music/games.json#{album}"), "1");
    // Picking from an album that isn't followed follows it.
    let id = made(&state, &[of("a"), song("rock", 1)]);
    assert!(state.library().show(&of("a").show).is_some());
    assert_eq!(state.library().songs(&id).len(), 2);
    state.toggle_song(&id, &of("all"));
    assert_eq!(state.library().songs(&id), [song("rock", 1)]);
    state.unfollow("rock");
    assert!(state.library().playlist(&id).unwrap().songs.is_empty());
}

#[test]
fn its_name_can_be_changed_and_it_can_be_deleted_while_it_plays() {
    let (state, _) = with_albums();
    let id = made(&state, &[song("rock", 0), song("keys", 0)]);
    assert_ne!(id, state.new_playlist());
    let version = state.version();
    state.rename_playlist(&id, " Road trip ");
    assert_eq!(state.version(), version, "the box being typed in stays");
    assert_eq!(state.library().playlist(&id).unwrap().name, "Road trip");
    state.open_playlist(&id);
    state.play_in(&id, &song("rock", 0));
    state.delete_playlist(&id);
    assert_ne!(state.screen(), Screen::Playlist(id));
    assert!(state.is_playing());
    assert_eq!(ended(&state), Some(song("rock", 1)), "its album goes on");
}

#[test]
fn it_is_the_same_on_every_device() {
    let site = Site::new();
    let (phone, laptop) = (Device::new(), Device::new());
    for album in ["rock", "keys"] {
        phone.state.follow(show(album, Kind::Album));
    }
    // Made before signing in, it goes along.
    let id = made(&phone.state, &[song("rock", 0), song("keys", 3)]);
    phone.open(&site, "ann");
    laptop.at(1).open(&site, "ann");
    let songs = |device: &Device| {
        let library = device.state.library();
        library
            .playlist(&id)
            .map(|p| (p.name.clone(), p.songs.len()))
    };
    assert_eq!(songs(&laptop), Some(("Playlist 1".into(), 2)));
    laptop.at(2).state.rename_playlist(&id, "Road trip");
    laptop.state.playlist_changed();
    laptop.settle(&site, "ann");
    phone.at(3).open(&site, "ann");
    assert_eq!(songs(&phone), Some(("Road trip".into(), 2)));
    phone.at(4).state.delete_playlist(&id);
    phone.settle(&site, "ann");
    laptop.at(5).open(&site, "ann");
    assert_eq!(songs(&laptop), None);
}

/// A build from before playlists saves the library without them, which is no deletion.
#[test]
fn an_older_build_in_between_deletes_nothing() {
    let site = Site::new();
    let phone = Device::new();
    phone.state.follow(show("rock", Kind::Album));
    let id = made(&phone.state, &[song("rock", 0)]);
    phone.open(&site, "ann");
    let saved = phone.platform.accounts.borrow()["ann"].clone();
    let mut old: serde_json::Value = serde_json::from_str(&saved).unwrap();
    old.as_object_mut().unwrap().remove("playlists");
    old["ledger"]["reads"] = 2.into();
    let platform = Rc::clone(&phone.platform);
    platform
        .accounts
        .borrow_mut()
        .insert("ann".into(), old.to_string());
    let phone = Device::reopened(platform);
    phone.at(5).state.page_hidden();
    phone.open(&site, "ann");
    assert!(phone.state.library().playlist(&id).is_some());
    assert!(Library::from_json("{}").unwrap().playlists.is_empty());
}
