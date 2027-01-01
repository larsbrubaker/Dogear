//! Making playlists ([`crate::playlists`]), changing them and playing them.

use super::{AppState, Screen};
use crate::model::{Episode, EpisodeRef, Kind, Show};
use crate::playlists::{ListPlace, Playlist};

/// As many songs as one holds, so that it fits in an account.
const MOST_SONGS: usize = 300;

impl AppState {
    /// Make an empty playlist; returns its id.
    pub fn new_playlist(&self) -> String {
        let (id, list) = {
            let library = self.library();
            let mut made = self.now_ms();
            while library.playlist(&format!("{made:x}")).is_some() {
                made += 1;
            }
            let id = format!("{made:x}");
            let named = |n: &usize| {
                let name = format!("Playlist {n}");
                library.playlists.iter().all(|p| p.name != name)
            };
            let n = (1..).find(named).unwrap_or(1);
            let list = Playlist {
                id: id.clone(),
                name: format!("Playlist {n}"),
                songs: Vec::new(),
            };
            (id, list)
        };
        self.0.library.borrow_mut().playlists.push(list);
        self.saved_change();
        id
    }

    /// Call it something else. It is called once for each letter typed, so nothing is rebuilt,
    /// which would take the box being typed in away, and nothing is sent until later.
    pub fn rename_playlist(&self, id: &str, name: &str) {
        let name = name.trim();
        let name = if name.is_empty() { "Playlist" } else { name };
        if let Some(list) = self.0.library.borrow_mut().playlist_mut(id) {
            list.name = name.chars().take(80).collect();
        }
        self.save();
    }

    /// Changing it is over: send its name, and show it.
    pub fn playlist_changed(&self) {
        self.saved_change();
    }

    pub fn delete_playlist(&self, id: &str) {
        {
            let mut library = self.0.library.borrow_mut();
            library.playlists.retain(|p| p.id != id);
            if library.playing_list.as_ref().is_some_and(|p| p.list == id) {
                library.playing_list = None;
            }
        }
        self.saved_change();
        self.back();
    }

    /// The albums songs can be picked from: those on offer here and any others you have. The one
    /// of all the games' music is left out when each game's own is there.
    pub fn albums(&self) -> Vec<Show> {
        let mut albums = self.game_music();
        let library = self.library();
        for show in library.shows.iter().filter(|s| s.kind == Kind::Album) {
            if albums.iter().all(|a| a.id != show.id) {
                albums.push(show.clone());
            }
        }
        // One made only of others' songs, longest first.
        let mut left = albums.clone();
        albums.sort_by_key(|a| std::cmp::Reverse(a.episodes.len()));
        for album in &albums {
            let elsewhere = |song: &Episode| {
                let mut others = left.iter().filter(|o| o.id != album.id);
                others.any(|o| o.episodes.iter().any(|e| e.media == song.media))
            };
            if album.episodes.iter().all(elsewhere) {
                left.retain(|o| o.id != album.id);
            }
        }
        left
    }

    /// Put a song at the end of a playlist, or take it out. Its album is followed if it wasn't.
    pub fn toggle_song(&self, list: &str, at: &EpisodeRef) {
        if self.library().show(&at.show).is_none() {
            let Some(album) = self.game_music().into_iter().find(|s| s.id == at.show) else {
                return;
            };
            self.0.library.borrow_mut().add_show(album);
        }
        let place = {
            let library = self.library();
            let Some((_, song)) = library.find(at) else {
                return;
            };
            library.place_in(list, at, song)
        };
        let full = {
            let mut library = self.0.library.borrow_mut();
            match (place, library.playlist_mut(list)) {
                (Some(index), _) => {
                    library.take_out(list, index);
                    false
                }
                (None, Some(list)) if list.songs.len() < MOST_SONGS => {
                    list.songs.push(at.clone());
                    false
                }
                _ => true,
            }
        };
        if full {
            self.tell("This playlist is full.");
        }
        self.saved_change();
    }

    /// Move a song one place up or down among those shown.
    pub fn move_song(&self, list: &str, at: &EpisodeRef, down: bool) {
        let shown = self.library().songs(list);
        let Some(index) = shown.iter().position(|song| song == at) else {
            return;
        };
        let to = if down {
            shown.get(index + 1)
        } else {
            index.checked_sub(1).and_then(|i| shown.get(i))
        };
        let Some(to) = to else { return };
        if let Some(list) = self.0.library.borrow_mut().playlist_mut(list) {
            let place = |song: &EpisodeRef| list.songs.iter().position(|s| s == song);
            if let (Some(a), Some(b)) = (place(at), place(to)) {
                list.songs.swap(a, b);
            }
        }
        self.saved_change();
    }

    /// Play `at`, and what follows it in the playlist. One that is playing already goes on.
    pub fn play_in(&self, list: &str, at: &EpisodeRef) {
        self.0.library.borrow_mut().playing_list = Some(ListPlace {
            list: list.into(),
            song: at.clone(),
        });
        self.play_within(at);
    }

    /// Whether `at` is playing, or held, as part of this playlist.
    pub fn is_on_in(&self, list: &str, at: &EpisodeRef) -> bool {
        let library = self.library();
        let place = library.playing_list.as_ref();
        place.is_some_and(|p| p.list == list && p.song == *at)
            && library.current.as_ref() == Some(at)
    }

    /// The name of the playlist being played.
    pub fn playing_list(&self) -> Option<String> {
        let library = self.library();
        let place = library.playing_list.as_ref()?;
        library.playlist(&place.list).map(|p| p.name.clone())
    }

    /// The page of a playlist.
    pub fn open_playlist(&self, id: &str) {
        self.open(Screen::Playlist(id.into()));
    }
}
