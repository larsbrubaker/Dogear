//! Shelves: lists of things to play kept as a file beside the page, not found by a search.
//!
//! - [`BOOKS`] comes with the app: free books this device reads aloud itself. They are many, so
//!   it has no chapters: `books/<book>/chapters.json` has one book's, and is read once it is followed.
//! - [`MUSIC`] is Great Friends Games': the music of its games, one album for each. It is asked
//!   for only once that site is known to be there.
//!
//! Each is `{ "shows": [{ "id", "kind", "title", "author", "art", "secs", "episodes": [...] }] }`,
//! with an [`Episode`]'s fields for each part. A chapter to be read aloud has
//! `read:<book>/<chapter>` as its media; the page has the book's text at `books/<book>/text.txt` and
//! makes the sound. `scripts/make_books.py` writes them all.

use serde::Deserialize;

use crate::model::{Episode, Kind, Show, Source};

pub const BOOKS: &str = "books/books.json";
pub const MUSIC: &str = "/music/games.json";

/// Someone who reads aloud.
#[derive(Debug, PartialEq)]
pub struct Voice {
    /// Also names the voice's file, `voice/<id>.safetensors`.
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// How long a chapter takes, beside the first voice.
    pub pace: f64,
}

/// The first reads until another is picked. The paces are of one chapter, read by each.
#[cfg(feature = "mac-speech")]
pub const VOICES: [Voice; 6] = [
    voice("en-US", "US", "American English", 1.0),
    voice("en-GB", "UK", "British English", 1.0),
    voice("en-AU", "Australia", "Australian English", 1.0),
    voice("en-IE", "Ireland", "Irish English", 1.0),
    voice("en-IN", "India", "Indian English", 1.0),
    voice("en-ZA", "South Africa", "South African English", 1.0),
];

#[cfg(not(feature = "mac-speech"))]
pub const VOICES: [Voice; 6] = [
    voice("spencer", "Spencer", "British, light and patient", 1.0),
    voice("hugh", "Hugh", "British, soft and close", 0.97),
    voice("miles", "Miles", "American, deeper", 0.93),
    voice("maeve", "Maeve", "British, lively", 0.97),
    voice("marlowe", "Marlowe", "American, warm and lively", 0.96),
    voice("delia", "Delia", "American, warm and unhurried", 0.98),
];

const fn voice(id: &'static str, name: &'static str, about: &'static str, pace: f64) -> Voice {
    Voice {
        id,
        name,
        about,
        pace,
    }
}

/// The voice of `id`, or the first when it is empty or unknown.
pub fn voice_of(id: &str) -> &'static Voice {
    VOICES.iter().find(|v| v.id == id).unwrap_or(&VOICES[0])
}

/// What the player is given for `media`: a chapter to be read aloud names its voice.
pub fn with_voice(media: &str, voice: &str) -> String {
    match media.strip_prefix("read:") {
        Some(chapter) => format!("read:{}/{chapter}", voice_of(voice).id),
        None => media.into(),
    }
}

/// A few seconds of a voice, each reading the same lines.
pub fn sample_url(voice: &str) -> String {
    format!("samples/{voice}.m4a")
}

/// Where the parts of the show `id` on `list` are.
pub fn parts_url(list: &str, id: &str) -> String {
    match list {
        BOOKS => format!("books/{id}/chapters.json"),
        _ => list.into(),
    }
}

impl Show {
    /// The book's id, if this device reads it aloud.
    pub fn read_aloud(&self) -> Option<&str> {
        match &self.source {
            Source::Shelf { list, id } if list == BOOKS => Some(id),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct List {
    shows: Vec<Listed>,
}

#[derive(Deserialize)]
struct Listed {
    id: String,
    kind: Kind,
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    art: String,
    /// How long all of it takes, where its parts aren't listed.
    #[serde(default)]
    secs: f64,
    #[serde(default)]
    episodes: Vec<Episode>,
}

/// The books of `text`, the file at [`BOOKS`], and how long each takes to read aloud.
pub fn books(text: &str) -> Option<Vec<(Show, f64)>> {
    let read: List = serde_json::from_str(text).ok()?;
    let secs: Vec<f64> = read.shows.iter().map(|s| s.secs).collect();
    Some(shows(text, BOOKS, 0)?.into_iter().zip(secs).collect())
}

/// The shows of `text`, the file at `list` or at one of its [`parts_url`]s.
pub fn shows(text: &str, list: &str, now_ms: i64) -> Option<Vec<Show>> {
    let read: List = serde_json::from_str(text).ok()?;
    let show = |s: Listed| Show {
        id: format!("shelf:{list}#{}", s.id),
        kind: s.kind,
        title: s.title,
        author: s.author,
        art: s.art,
        source: Source::Shelf {
            list: list.into(),
            id: s.id,
        },
        speed: 1.0,
        voice: String::new(),
        episodes: s.episodes,
        refreshed_ms: now_ms,
    };
    Some(read.shows.into_iter().map(show).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_books_that_come_with_the_app_are_listed() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/public/");
        let list = std::fs::read_to_string(format!("{folder}{BOOKS}")).unwrap();
        let books = books(&list).unwrap();
        assert!(books.len() > 100);
        for (book, secs) in &books {
            let id = book.read_aloud().unwrap();
            assert_eq!(book.kind, Kind::Book);
            assert_eq!(book.art, format!("books/{id}/cover.jpg"));
            assert!(!book.title.is_empty() && !book.author.is_empty() && *secs > 600.0);
        }
        // People's places are kept under this one's name.
        assert!(books
            .iter()
            .any(|(b, _)| b.id == "shelf:books/books.json#monte-cristo"));
    }

    #[test]
    fn a_chapter_names_its_voice_and_music_does_not() {
        assert_eq!(with_voice("read:b/001", ""), "read:spencer/b/001");
        assert_eq!(with_voice("read:b/001", "miles"), "read:miles/b/001");
        assert_eq!(with_voice("read:b/001", "gone"), "read:spencer/b/001");
        assert_eq!(with_voice("/a.mp3", "miles"), "/a.mp3");
    }
}
