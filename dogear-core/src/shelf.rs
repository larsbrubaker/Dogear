//! Shelves: lists of things to play kept as a file beside the page, not found by a search.
//!
//! - [`BOOKS`] comes with the app: free books this device reads aloud itself.
//! - [`MUSIC`] is Great Friends Games': the music of its games, one album for each. It is asked
//!   for only once that site is known to be there.
//!
//! Both are `{ "shows": [{ "id", "kind", "title", "author", "art", "episodes": [...] }] }`, with
//! an [`Episode`]'s fields for each part. A chapter to be read aloud has `read:<book>/<chapter>`
//! as its media; the page has its text at `books/<book>/<chapter>.txt` and makes the sound.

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
    episodes: Vec<Episode>,
}

/// The shows of `text`, the file at `list`.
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
    fn the_books_that_come_with_the_app_can_be_read() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/public/");
        let list = std::fs::read_to_string(format!("{folder}{BOOKS}")).unwrap();
        let books = shows(&list, BOOKS, 1).unwrap();
        assert!(!books.is_empty());
        for book in books {
            assert_eq!(book.kind, Kind::Book);
            assert!(std::path::Path::new(&format!("{folder}{}", book.art)).exists());
            for chapter in &book.episodes {
                let place = chapter.media.strip_prefix("read:").unwrap();
                let text = std::fs::read_to_string(format!("{folder}books/{place}.txt")).unwrap();
                assert!(text.starts_with("Chapter "), "{place}");
                // The voice reads these wrong, so they are put into words when a book is made.
                let wrong = ["M. ", "Mme.", "Mlle.", "Messrs.", "XVIII"];
                assert!(
                    !wrong.iter().any(|w| text.contains(&format!(" {w}"))),
                    "{place}"
                );
                assert!(chapter.secs > 60.0);
            }
        }
    }

    #[test]
    fn a_chapter_names_its_voice_and_music_does_not() {
        assert_eq!(with_voice("read:b/001", ""), "read:spencer/b/001");
        assert_eq!(with_voice("read:b/001", "miles"), "read:miles/b/001");
        assert_eq!(with_voice("read:b/001", "gone"), "read:spencer/b/001");
        assert_eq!(with_voice("/a.mp3", "miles"), "/a.mp3");
    }
}
