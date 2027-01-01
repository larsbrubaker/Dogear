//! How long a whole book is, and how much of it is left from the chapter you have reached.

use crate::dates;
use crate::model::{Episode, EpisodeRef, Kind, Library, Show};
use crate::shelf::voice_of;

impl Show {
    /// How long `episode` takes, before the player has measured it: for a book read aloud, in the
    /// voice chosen. 0 when unknown.
    pub fn listed_secs(&self, episode: &Episode) -> f64 {
        match self.read_aloud() {
            Some(_) => episode.secs * voice_of(&self.voice).pace,
            None => episode.secs,
        }
    }
}

impl Library {
    /// How long an episode is: as measured, or else as listed. 0 when unknown.
    pub fn secs_of(&self, show: &Show, episode: &Episode) -> f64 {
        let measured = self.progress(&EpisodeRef::new(&show.id, &episode.id)).secs;
        if measured > 0.0 {
            measured
        } else {
            show.listed_secs(episode)
        }
    }

    /// How long all of a book is, if it has chapters and the length of each is known.
    pub fn book_secs(&self, id: &str) -> Option<f64> {
        let show = self.show(id).filter(|s| s.kind == Kind::Book)?;
        (show.episodes.len() > 1).then(|| self.sum(show, &show.episodes))?
    }

    /// How much of its book is left from `pos` in the chapter `at`.
    pub fn book_left(&self, at: &EpisodeRef, pos: f64) -> Option<f64> {
        self.book_secs(&at.show)?;
        let show = self.show(&at.show)?;
        let here = show.episodes.iter().position(|e| e.id == at.episode)?;
        Some((self.sum(show, &show.episodes[here..])? - pos).max(0.0))
    }

    /// For the book's page: `54 h · 38 h left`, the first at normal speed and the second at the
    /// speed it is played at.
    pub fn book_words(&self, id: &str) -> Option<String> {
        let all = self.book_secs(id)?;
        let words = about(all);
        let reached = self.in_progress().into_iter().find(|at| at.show == id);
        let Some(left) = reached.and_then(|at| self.book_left(&at, self.progress(&at).pos)) else {
            return Some(words);
        };
        let speed = self.show(id)?.speed;
        let at_speed = if speed == 1.0 {
            String::new()
        } else {
            format!(" at {speed}\u{d7}")
        };
        Some(format!(
            "{words} \u{b7} {} left{at_speed}",
            about(left / speed)
        ))
    }

    fn sum(&self, show: &Show, episodes: &[Episode]) -> Option<f64> {
        let each = episodes.iter().map(|e| self.secs_of(show, e));
        each.map(|secs| (secs > 0.0).then_some(secs)).sum()
    }
}

/// A book's length, for reading at a glance: `54 h`, `2½ h` below ten, and minutes below two.
pub fn about(secs: f64) -> String {
    let halves = (secs / 1800.0).round() as u64;
    match secs {
        secs if secs >= 36_000.0 => format!("{} h", (secs / 3600.0).round()),
        secs if secs < 7200.0 => dates::length(secs),
        _ if halves % 2 == 1 => format!("{}\u{bd} h", halves / 2),
        _ => format!("{} h", halves / 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Progress;
    use crate::shelf::{shows, BOOKS};

    /// A book of four one-hour chapters, read aloud.
    fn library(secs: f64) -> (Library, String) {
        let parts: Vec<String> = (1..=4)
            .map(|i| format!(r#"{{"id":"{i}","title":"{i}","media":"read:b/{i}","secs":{secs}}}"#))
            .collect();
        let parts = parts.join(",");
        let text =
            format!(r#"{{"shows":[{{"id":"b","kind":"book","title":"B","episodes":[{parts}]}}]}}"#);
        let book = shows(&text, BOOKS, 0).unwrap().remove(0);
        let (mut library, id) = (Library::default(), book.id.clone());
        library.add_show(book);
        (library, id)
    }
    fn hear(library: &mut Library, at: &EpisodeRef, pos: f64, done: bool) {
        let secs = 3600.0;
        let at_ms = library.progress.len() as i64 + 1;
        library.set_progress(
            at,
            Progress {
                pos,
                secs,
                done,
                at_ms,
            },
        );
    }

    #[test]
    fn a_book_says_its_length_and_what_is_left_from_where_you_are() {
        let (mut library, id) = library(3600.0);
        assert_eq!(library.book_words(&id).unwrap(), "4 h");
        // Opened at the second chapter: the first was skipped, not left.
        hear(&mut library, &EpisodeRef::new(&id, "2"), 1800.0, false);
        assert_eq!(
            library.book_words(&id).unwrap(),
            "4 h \u{b7} 2\u{bd} h left"
        );
        hear(&mut library, &EpisodeRef::new(&id, "3"), 3600.0, true);
        assert_eq!(library.book_words(&id).unwrap(), "4 h \u{b7} 1 h left");
        library.show_mut(&id).unwrap().speed = 1.5;
        assert_eq!(
            library.book_words(&id).unwrap(),
            "4 h \u{b7} 40 min left at 1.5\u{d7}"
        );
        hear(&mut library, &EpisodeRef::new(&id, "4"), 3600.0, true);
        assert_eq!(library.book_words(&id).unwrap(), "4 h", "all heard");
    }

    #[test]
    fn a_quicker_voice_makes_a_shorter_book() {
        let (mut library, id) = library(36_000.0);
        library.show_mut(&id).unwrap().voice = "miles".into();
        assert_eq!(library.book_words(&id).unwrap(), "37 h");
    }

    #[test]
    fn nothing_is_said_unless_every_length_is_known() {
        let (mut library, id) = library(3600.0);
        library.show_mut(&id).unwrap().episodes[2].secs = 0.0;
        assert_eq!(library.book_words(&id), None);
        assert_eq!(library.book_left(&EpisodeRef::new(&id, "1"), 0.0), None);
    }
}
