//! AVFoundation reports speech offsets in UTF-8 bytes. Keep those offsets and
//! passage anchors together so resizing and changing mode never change the word.
use crate::chapter;
use dogear_core::{platform::Track, AppState};
use std::{
    ffi::{c_char, CStr, CString},
    path::Path,
};

extern "C" {
    fn de_speak(text: *const c_char, locale: *const c_char, speed: f64, sample: i32);
    fn de_play(source: *const c_char, at: f64, speed: f64, local: i32);
    fn de_pause(paused: i32);
    fn de_seek(pos: f64);
    fn de_rate(rate: f64);
    fn de_stop();
    fn de_poll(pos: *mut f64, secs: *mut f64) -> i32;
    fn de_stop_sample();
    fn de_sample_done() -> i32;
    fn de_pick();
    fn de_paths() -> *const c_char;
    fn de_clear_paths();
}

// Only the event loop invokes the bridge. Cocoa copies strings before returning.
fn speak(text: &str, locale: &str, speed: f64, sample: bool) {
    let text = CString::new(text.replace('\0', " ")).unwrap();
    let locale = CString::new(locale).unwrap();
    unsafe { de_speak(text.as_ptr(), locale.as_ptr(), speed, sample as i32) }
}

pub fn sample(path: &str) {
    let locale = path.trim_start_matches("samples/").trim_end_matches(".m4a");
    speak("You don't know about me without you have read a book by the name of The Adventures of Tom Sawyer.",locale,1.,true)
}
pub fn stop_sample() {
    unsafe { de_stop_sample() }
}
pub fn sample_done() -> bool {
    unsafe { de_sample_done() != 0 }
}
pub fn pick() {
    unsafe { de_pick() }
}
pub fn files() -> Option<Vec<String>> {
    unsafe {
        let p = de_paths();
        if p.is_null() {
            return None;
        }
        let paths = serde_json::from_slice(CStr::from_ptr(p).to_bytes()).unwrap_or_default();
        de_clear_paths();
        Some(paths)
    }
}

struct Speech {
    text: String,
    starts: Vec<usize>,
    locale: String,
    secs: f64,
    base: usize,
    offset: usize,
}
impl Speech {
    fn new(parts: Vec<String>, locale: &str, secs: f64) -> Option<Self> {
        let mut text = String::new();
        let mut starts = Vec::new();
        for part in parts {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            starts.push(text.len());
            text.push_str(&part);
        }
        if text.is_empty() || secs <= 0. {
            return None;
        }
        Some(Self {
            text,
            starts,
            locale: locale.into(),
            secs,
            base: 0,
            offset: 0,
        })
    }
    fn len(&self, i: usize) -> usize {
        self.starts
            .get(i + 1)
            .map(|n| n - 2)
            .unwrap_or(self.text.len())
            - self.starts[i]
    }
    fn move_to(&mut self, seconds: f64, cursor: Option<f64>) {
        let mut byte = match cursor.filter(|c| *c >= 0. && (*c as usize) < self.starts.len()) {
            Some(c) => {
                self.starts[c as usize] + (self.len(c as usize) as f64 * c.fract()).round() as usize
            }
            None => (self.text.len() as f64 * seconds / self.secs) as usize,
        }
        .min(self.text.len() - 1);
        while !self.text.is_char_boundary(byte) {
            byte -= 1
        }
        while byte > 0 && !self.text.as_bytes()[byte - 1].is_ascii_whitespace() {
            byte -= 1
        }
        self.offset = byte;
    }
    fn cursor(&self) -> f64 {
        let i = self.starts.partition_point(|&n| n <= self.offset) - 1;
        i as f64 + ((self.offset - self.starts[i]) as f64 / self.len(i).max(1) as f64).min(0.999999)
    }
    fn start(&mut self, speed: f64) {
        self.base = self.offset;
        speak(&self.text[self.base..], &self.locale, speed, false);
    }
}
#[derive(Default)]
pub struct Audio {
    speech: Option<Speech>,
    speed: f64,
    paused: bool,
    status: i32,
    failed: bool,
}
pub enum Event {
    Waiting,
    Playing,
    Paused,
    End,
    Failed,
    Time(f64, f64, Option<f64>),
}
impl Event {
    pub fn send(self, state: &AppState) {
        match self {
            Self::Waiting => state.audio_waiting(),
            Self::Playing => state.audio_playing(),
            Self::Paused => state.audio_paused(),
            Self::End => state.audio_ended(),
            Self::Failed => state.audio_failed(),
            Self::Time(pos, secs, cursor) => state.narrated_time(pos, secs, cursor),
        }
    }
}
impl Audio {
    pub fn stop(&mut self) {
        unsafe { de_stop() }
        *self = Self::default();
    }
    pub fn play(&mut self, track: &Track, root: &Path, files: &Path) {
        self.stop();
        self.speed = track.speed;
        self.failed = true;
        if let Some(value) = track.media.strip_prefix("read:") {
            let Some((locale, part)) = value.split_once('/') else {
                return;
            };
            let Some((book, id)) = part.split_once('/') else {
                return;
            };
            let Some(mut reading) = Speech::new(chapter(root, book, id), locale, track.secs) else {
                return;
            };
            reading.move_to(track.start, track.cursor);
            reading.start(self.speed);
            self.speech = Some(reading);
        } else {
            let (source, local) = if let Some(key) = track
                .media
                .strip_prefix("file:")
                .filter(|s| crate::valid(s))
            {
                (files.join(key).to_string_lossy().into_owned(), 1)
            } else if track.media.starts_with("/music/") {
                (format!("https://greatfriendsgames.com{}", track.media), 0)
            } else if track.media.starts_with("https://") || track.media.starts_with("http://") {
                (track.media.replacen("http://", "https://", 1), 0)
            } else {
                return;
            };
            let Ok(url) = CString::new(source) else {
                return;
            };
            unsafe { de_play(url.as_ptr(), track.start, self.speed, local) }
        }
        self.failed = false;
    }
    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
        if !paused {
            if let Some(s) = &mut self.speech {
                s.start(self.speed);
                return;
            }
        }
        unsafe { de_pause(paused as i32) }
    }
    pub fn seek(&mut self, pos: f64) {
        if let Some(s) = &mut self.speech {
            s.move_to(pos, None);
            if !self.paused {
                s.start(self.speed)
            }
        } else {
            unsafe { de_seek(pos) }
        }
    }
    pub fn rate(&mut self, speed: f64) {
        self.speed = speed;
        if let Some(s) = &mut self.speech {
            if !self.paused {
                s.start(speed)
            }
        } else {
            unsafe { de_rate(speed) }
        }
    }
    pub fn poll(&mut self) -> Option<Event> {
        let (mut pos, mut secs) = (0., 0.);
        let status = if self.failed {
            -1
        } else {
            unsafe { de_poll(&mut pos, &mut secs) }
        };
        let changed = self.status != status;
        self.status = status;
        match status {
            -1 | 3 => {
                self.stop();
                Some(if status == 3 {
                    Event::End
                } else {
                    Event::Failed
                })
            }
            1 if changed => Some(Event::Waiting),
            4 if changed => Some(Event::Paused),
            2 if changed => Some(Event::Playing),
            2 => {
                if let Some(s) = &mut self.speech {
                    s.offset = (s.base + pos as usize).min(s.text.len() - 1);
                    Some(Event::Time(
                        s.secs * s.offset as f64 / s.text.len() as f64,
                        s.secs,
                        Some(s.cursor()),
                    ))
                } else {
                    Some(Event::Time(pos, secs, None))
                }
            }
            _ => None,
        }
    }
}

#[test]
fn speech_resumes_on_utf8_words_in_the_requested_passage() {
    let mut s = Speech::new(vec!["First".into(), "“Café” for two".into()], "en-US", 100.).unwrap();
    s.move_to(0., Some(1.));
    assert_eq!(s.cursor(), 1.);
    s.move_to(52., None);
    assert!(s.text[s.offset..].starts_with("“Café"));
    s.offset = s.text.find("two").unwrap();
    let anchor = s.cursor();
    s.move_to(0., Some(anchor));
    assert_eq!(&s.text[s.offset..], "two");
}
