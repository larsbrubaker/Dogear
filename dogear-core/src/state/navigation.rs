//! Whole-book navigation is separate from the chapter clock. Looking through a book never
//! calls the player. Only the location chosen on release becomes the new place.
use super::AppState;
use crate::model::{EpisodeRef, Kind, Progress};

#[derive(Clone)]
pub(super) struct Place {
    at: EpisodeRef,
    pos: f64,
    cursor: Option<f64>,
}

pub(crate) struct Section {
    pub at: EpisodeRef,
    pub title: String,
    pub start: f64,
    pub end: f64,
    pub duration: f64,
}

pub(crate) struct BookMap {
    pub sections: Vec<Section>,
    pub current: usize,
    pub text_id: Option<String>,
}

impl BookMap {
    pub fn locate(&self, fraction: f64) -> (usize, f64) {
        let i = self
            .sections
            .partition_point(|s| s.end <= fraction)
            .min(self.sections.len() - 1);
        let section = &self.sections[i];
        let within = ((fraction - section.start) / (section.end - section.start)).clamp(0., 1.);
        (i, within)
    }
    pub fn progress(&self, pos: f64, duration: f64) -> f64 {
        let s = &self.sections[self.current];
        s.start + (s.end - s.start) * (pos / duration.max(1.)).clamp(0., 1.)
    }
}

impl AppState {
    pub(crate) fn book_map(&self) -> Option<BookMap> {
        let lib = self.library();
        let at = lib.current.as_ref()?;
        let show = lib.show(&at.show).filter(|s| s.kind == Kind::Book)?;
        let current = show.episodes.iter().position(|e| e.id == at.episode)?;
        let mut total = 0.;
        let mut sections = Vec::with_capacity(show.episodes.len());
        for ep in &show.episodes {
            let duration = lib.secs_of(show, ep);
            // Don't invent a seekable position for a file with unknown length.
            if !duration.is_finite() || duration <= 0. {
                return None;
            }
            let start = total;
            total += duration;
            sections.push(Section {
                at: EpisodeRef::new(&show.id, &ep.id),
                title: ep.title.clone(),
                start,
                end: total,
                duration,
            });
        }
        for section in &mut sections {
            section.start /= total;
            section.end /= total;
        }
        Some(BookMap {
            sections,
            current,
            text_id: show.read_aloud().map(str::to_owned),
        })
    }

    pub(crate) fn preview_text(&self, book: &str, id: &str) -> Vec<String> {
        self.0.platform.preview_text(book, id)
    }

    pub(super) fn clear_previous_location(&self, id: &str) {
        if self
            .0
            .previous
            .borrow()
            .as_ref()
            .is_some_and(|p| p.at.show == id)
        {
            self.0.previous.take();
        }
    }

    fn here(&self) -> Option<Place> {
        Some(Place {
            at: self.current()?,
            pos: self.position(),
            cursor: self.0.reader.cursor.get(),
        })
    }

    pub fn seek_book(&self, fraction: f64) {
        let Some(map) = self.book_map() else { return };
        self.choose_in_book(&map, fraction, None);
    }

    pub(crate) fn choose_in_book(&self, map: &BookMap, fraction: f64, cursor: Option<f64>) {
        if !fraction.is_finite() || self.current().as_ref() != Some(&map.sections[map.current].at) {
            return;
        }
        let (i, within) = map.locate(fraction);
        let section = &map.sections[i];
        let pos = (section.duration * within).min((section.duration - 0.1).max(0.));
        self.move_in_book(Place {
            at: section.at.clone(),
            pos,
            cursor,
        });
    }

    pub fn previous_location(&self) -> Option<usize> {
        let lib = self.library();
        let last = self.0.previous.borrow();
        let last = last.as_ref()?;
        if last.at.show != lib.current.as_ref()?.show {
            return None;
        }
        lib.show(&last.at.show)?
            .episodes
            .iter()
            .position(|e| e.id == last.at.episode)
            .map(|i| i + 1)
    }

    pub fn return_to_location(&self) {
        if self.previous_location().is_some() {
            let last = self.0.previous.take().unwrap();
            self.move_in_book(last);
        }
    }

    fn move_in_book(&self, target: Place) {
        let Some(original) = self.here() else { return };
        if target.at == original.at && (target.pos - original.pos).abs() < 0.01 {
            return;
        }
        let playing = self.is_playing();
        self.keep_place();

        let mut lib = self.0.library.borrow_mut();
        let Some((show, ep)) = lib.find(&target.at) else {
            return;
        };
        let secs = lib.secs_of(show, ep);
        // Both places can be saved in the same millisecond. Continue must
        // follow a backward jump even when the later chapter wins ties.
        let stamp = self
            .now_ms()
            .max(lib.progress(&original.at).at_ms.saturating_add(1));
        self.0.previous.replace(Some(original));
        lib.set_progress(
            &target.at,
            Progress {
                pos: target.pos,
                secs,
                at_ms: stamp,
                done: false,
            },
        );
        if let Some(cursor) = target.cursor {
            lib.cursors.insert(target.at.key(), (stamp, cursor));
        } else {
            lib.cursors.remove(&target.at.key());
        }
        lib.current = Some(target.at.clone());
        drop(lib);
        self.unload();
        self.show_saved_place();
        if playing {
            self.start_at_bookmark(&target.at);
        } else {
            self.saved_change();
        }
    }
}
