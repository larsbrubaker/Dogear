//! One private book in memory. Network requests run off the UI thread.
//! Both the page and the narrator wait for the same text.
use super::{Mac, Reply, Track};
use std::ffi::{c_char, c_void, CString};

extern "C" {
    fn de_book(
        file: *const c_char,
        context: *mut c_void,
        copy: extern "C" fn(*mut c_void, *const u8, usize),
    );
    fn de_import_book(file: *const c_char, account: *const c_char) -> i32;
}

pub fn import() -> bool {
    let Some(dir) = dirs::data_local_dir() else {
        return false;
    };
    let Ok(id) = std::fs::read_to_string(dir.join("Dog Ear/last-account")) else {
        return false;
    };
    if id.len() != 43 || !super::valid(&id) {
        return false;
    }
    let account = CString::new(id).unwrap();
    let mut count = 0;
    super::account::init();
    for path in std::env::args_os().skip(2) {
        let Ok(file) = CString::new(path.as_encoded_bytes()) else {
            return false;
        };
        let status = unsafe { de_import_book(file.as_ptr(), account.as_ptr()) };
        if status != 200 {
            eprintln!("Import or verification failed ({status})");
            return false;
        }
        count += 1;
        println!("Verified book {count} with its cover, chapters and text");
    }
    count > 0
}

pub fn download(path: &str) -> Option<Vec<u8>> {
    let (book, file) = path.strip_prefix("books/private-")?.split_once('/')?;
    if book.len() != 64
        || !book.bytes().all(|c| c.is_ascii_hexdigit())
        || !matches!(file, "text.txt" | "chapters.json" | "cover.jpg")
    {
        return None;
    }
    extern "C" fn copy(out: *mut c_void, p: *const u8, len: usize) {
        // de_book waits for this callback before returning to its caller.
        unsafe { (*out.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(p, len)) };
    }
    let mut data = Vec::new();
    let path = CString::new(path).ok()?;
    unsafe { de_book(path.as_ptr(), std::ptr::from_mut(&mut data).cast(), copy) };
    (!data.is_empty()).then_some(data)
}

#[derive(Default)]
pub struct Reader {
    pub book: String,
    text: Option<String>,
    request: Option<(u32, String)>,
    pub track: Option<Track>,
    pub paused: bool,
    pub loading: bool,
}

impl Reader {
    pub fn chapter(&self, book: &str, id: &str) -> Vec<String> {
        if self.book != book {
            return vec![];
        }
        let Some(n) = id.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) else {
            return vec![];
        };
        self.text
            .as_deref()
            .and_then(|t| t.split('\x0c').nth(n))
            .map(super::passages)
            .unwrap_or_default()
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

impl Mac {
    pub fn load_private(&self, book: &str, request: Option<(u32, String)>, track: Option<&Track>) {
        let mut reader = self.reader.borrow_mut();
        if reader.book != book {
            reader.clear();
            reader.book = book.to_owned();
        }
        if let Some(t) = track {
            reader.track = Some(t.clone());
            reader.paused = false;
        }
        if request.is_some() {
            reader.request = request;
        }
        if reader.text.is_some() {
            drop(reader);
            self.private_ready(book, None);
        } else if !reader.loading {
            reader.loading = true;
            let (send, key) = (self.send.clone(), book.to_owned());
            std::thread::spawn(move || {
                let text = download(&format!("books/{key}/text.txt"))
                    .and_then(|v| String::from_utf8(v).ok());
                let _ = send.send(Reply::Book(key, text));
            });
        }
    }

    pub fn private_ready(&self, book: &str, text: Option<String>) {
        let mut reader = self.reader.borrow_mut();
        if reader.book != book {
            return;
        }
        reader.loading = false;
        if text.is_some() {
            reader.text = text;
        }
        if let Some((ticket, id)) = reader.request.take() {
            let _ = self
                .send
                .send(Reply::Chapter(ticket, reader.chapter(book, &id)));
        }
        if !reader.paused {
            if let Some(track) = reader.track.take() {
                let parts =
                    reader.chapter(book, track.media.rsplit('/').next().unwrap_or_default());
                self.audio
                    .borrow_mut()
                    .play(&track, &self.books, &self.files, Some(parts));
            }
        }
    }
}

#[test]
fn private_chapters_use_the_same_passages_and_stay_with_their_book() {
    let mut reader = Reader {
        book: "private-a".into(),
        text: Some("First\x0cSecond\n\nParagraph".into()),
        ..Default::default()
    };
    assert_eq!(
        reader.chapter("private-a", "002"),
        super::passages("Second\n\nParagraph")
    );
    assert!(reader.chapter("private-b", "002").is_empty());
    assert!(reader.chapter("private-a", "003").is_empty());
    reader.clear();
    assert!(reader.chapter("private-a", "001").is_empty());
}
