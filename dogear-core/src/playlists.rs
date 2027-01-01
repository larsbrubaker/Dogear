//! Playlists: songs from any of the albums you have, in your order.
//!
//! A song is in a playlist once. One whose album isn't read yet stays in it unseen. Removing an
//! album takes its songs out, as it does from the queue.

use serde::{Deserialize, Serialize};

use crate::model::{Episode, EpisodeRef, Library};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    /// The same on every device.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub songs: Vec<EpisodeRef>,
}

/// Where playing has got to in a playlist. It stays while something from the queue plays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListPlace {
    pub list: String,
    /// The last song of it that played. One no longer in the list stands before its first.
    pub song: EpisodeRef,
}

impl Library {
    pub fn playlist(&self, id: &str) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }
    pub(crate) fn playlist_mut(&mut self, id: &str) -> Option<&mut Playlist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    /// The songs of a playlist that can be played, in order.
    pub fn songs(&self, list: &str) -> Vec<EpisodeRef> {
        let songs = self.playlist(list).map_or(&[][..], |p| &p.songs);
        let known = songs.iter().filter(|at| self.find(at).is_some());
        known.cloned().collect()
    }

    /// Where `song` is in the playlist. The same recording may also be on another album, such as
    /// the one of all the music, and counts as the same song.
    pub fn place_in(&self, list: &str, at: &EpisodeRef, song: &Episode) -> Option<usize> {
        let songs = &self.playlist(list)?.songs;
        songs.iter().position(|other| {
            other == at || self.find(other).is_some_and(|(_, e)| e.media == song.media)
        })
    }

    /// Take a song out. If it is the one playing, the one after it still comes next.
    pub(crate) fn take_out(&mut self, list: &str, index: usize) {
        let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == list) else {
            return;
        };
        if index >= playlist.songs.len() {
            return;
        }
        let gone = playlist.songs.remove(index);
        if let (Some(place), Some(before)) = (&mut self.playing_list, index.checked_sub(1)) {
            if place.list == list && place.song == gone {
                place.song = playlist.songs[before].clone();
            }
        }
    }

    /// What follows in the playlist being played; `None` if none is.
    pub(crate) fn next_in_list(&self) -> Option<Option<EpisodeRef>> {
        let place = self.playing_list.as_ref()?;
        let songs = &self.playlist(&place.list)?.songs;
        let reached = songs.iter().position(|at| *at == place.song);
        let rest = songs.iter().skip(reached.map_or(0, |i| i + 1));
        Some(rest.into_iter().find(|at| self.find(at).is_some()).cloned())
    }

    /// Hold `at` in the player, moving along the playlist if it is the next of it. One the
    /// person put in the queue is heard in between.
    pub(crate) fn hold(&mut self, at: &EpisodeRef) {
        let queued = self.queue.contains(at);
        self.queue.retain(|q| q != at);
        self.current = Some(at.clone());
        if queued {
            return;
        }
        let list = self.playing_list.as_ref().map(|place| place.list.clone());
        let in_it = list.and_then(|id| self.playlist(&id).map(|p| p.songs.contains(at)));
        match (&mut self.playing_list, in_it) {
            (Some(place), Some(true)) => place.song = at.clone(),
            _ => self.playing_list = None,
        }
    }
}
