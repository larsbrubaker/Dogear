//! Native macOS shell for the shared Dog Ear widget tree.
mod account;
mod audio;
mod phonon;
mod private;
use agg_gui::{animation::request_draw_after, App, ThemePreference, Visuals};
use agg_gui_shell::{run, Frame, ShellConfig, ShellError, ShellHost};
use dogear_core::{
    build_app, install_theme_and_fonts,
    platform::{Fetched, PickedFile, Track},
    AppState, Platform, APP_TITLE,
};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn valid(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn chapter(root: &Path, book: &str, id: &str) -> Vec<String> {
    let Some(i) = id.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) else {
        return vec![];
    };
    if !valid(book) {
        return vec![];
    }
    let Ok(all) = fs::read_to_string(root.join(book).join("text.txt")) else {
        return vec![];
    };
    passages(all.split('\x0c').nth(i).unwrap_or_default())
}

// Match reader.ts, including its UTF-16 length threshold.
fn passages(text: &str) -> Vec<String> {
    let mut parts: Vec<String> = vec![];
    for para in text
        .trim()
        .split("\n\n")
        .map(|s| s.trim_start_matches('\n'))
        .filter(|s| !s.is_empty())
    {
        if let Some(last) = parts
            .last_mut()
            .filter(|s| s.encode_utf16().take(400).count() < 400)
        {
            last.push_str("\n\n");
            last.push_str(para);
        } else {
            parts.push(para.into())
        }
    }
    parts
}

fn download(root: &Path, url: &str) -> Option<Vec<u8>> {
    if url.starts_with("books/private-") {
        return private::download(url);
    }
    if url == "dog.png" || url.strip_prefix("brand/").is_some_and(valid) {
        return fs::read(root.parent()?.join(url)).ok();
    }
    if let Some(path) = url
        .strip_prefix("books/")
        .filter(|p| p.split('/').all(valid))
    {
        return fs::read(root.join(path)).ok();
    }
    if url.starts_with("/music/") {
        return download(root, &format!("https://greatfriendsgames.com{url}"));
    }
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let response = std::process::Command::new("/usr/bin/curl")
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "30",
            "--max-filesize",
            "16777216",
            "--",
            &url.replacen("http://", "https://", 1),
        ])
        .output()
        .ok()?;
    response.status.success().then_some(response.stdout)
}

fn fetch(root: &Path, url: &str) -> Fetched {
    if url.starts_with("https://")
        && std::process::Command::new("/usr/bin/curl")
            .args([
                "-q",
                "-fsSIL",
                "--proto",
                "=https",
                "--max-time",
                "8",
                "-o",
                "/dev/null",
                "-w",
                "%{content_type}",
                "--",
                url,
            ])
            .output()
            .is_ok_and(|r| r.stdout.starts_with(b"audio/"))
    {
        return Fetched::Audio;
    }
    match download(root, url).and_then(|data| String::from_utf8(data).ok()) {
        Some(s) => Fetched::Text(s),
        None => Fetched::Failed,
    }
}

enum Reply {
    Fetch(u64, Fetched),
    Image(String, Option<image::RgbaImage>),
    Chapter(u32, Vec<String>),
    Book(String, Option<String>),
    Files(Vec<PickedFile>),
}
struct Mac {
    books: PathBuf,
    data: PathBuf,
    files: PathBuf,
    send: Sender<Reply>,
    audio: RefCell<audio::Audio>,
    reader: RefCell<private::Reader>,
}

impl Mac {
    fn write(&self, name: &str, value: &str) -> bool {
        let temporary = self.data.join(format!("{name}.tmp"));
        if let Err(e) =
            fs::write(&temporary, value).and_then(|_| fs::rename(temporary, self.data.join(name)))
        {
            eprintln!("Could not save {name}: {e}");
            return false;
        }
        true
    }
    fn import(&self, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        let (folder, send, now) = (self.files.clone(), self.send.clone(), self.now_ms());
        std::thread::spawn(move || {
            let mut files = vec![];
            for (i, path) in paths.iter().enumerate() {
                let path = Path::new(path);
                if !path.is_file() {
                    continue;
                }
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .filter(|s| valid(s))
                    .unwrap_or("audio");
                let key = format!("{now}-{i}.{ext}");
                if fs::copy(path, folder.join(&key)).is_ok() {
                    files.push(PickedFile {
                        key,
                        name: path.file_name().unwrap().to_string_lossy().into_owned(),
                    });
                }
            }
            let _ = send.send(Reply::Files(files));
        });
    }
}

impl Platform for Mac {
    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64
    }
    fn load(&self) -> Option<String> {
        fs::read_to_string(self.data.join("library.json")).ok()
    }
    fn save(&self, data: &str) {
        self.write("library.json", data);
    }
    fn load_way(&self) -> Option<String> {
        fs::read_to_string(self.data.join("way.json")).ok()
    }
    fn save_way(&self, way: &str) {
        self.write("way.json", way);
    }
    fn load_theme(&self) -> Option<String> {
        fs::read_to_string(self.data.join("theme")).ok()
    }
    fn apply_theme(&self, key: &str, _: bool) {
        self.write("theme", key);
    }

    fn load_account(&self, id: &str) -> Option<String> {
        if !valid(id) {
            return None;
        }
        fs::read_to_string(self.data.join(format!("account-{id}.json"))).ok()
    }
    fn save_account(&self, id: &str, data: &str) -> bool {
        valid(id) && self.write(&format!("account-{id}.json"), data)
    }
    fn last_account(&self) -> Option<String> {
        fs::read_to_string(self.data.join("last-account"))
            .ok()
            .filter(|s| valid(s))
    }
    fn set_last_account(&self, id: Option<&str>) {
        self.write("last-account", id.unwrap_or_default());
    }
    fn send_sync(&self, message: &str) -> bool {
        account::send(message)
    }
    fn open_url(&self, url: &str) {
        let target = url.to_owned();
        std::thread::spawn(move || {
            let _ = std::process::Command::new("/usr/bin/open")
                .arg(target)
                .status();
        });
    }
    fn open_sign_in(&self) {
        account::connect()
    }
    fn can_sign_out(&self) -> bool {
        true
    }
    fn sign_out(&self) {
        self.reader.borrow_mut().clear();
        account::disconnect()
    }
    fn forget_reading(&self, _: &str) {}

    fn fetch(&self, ticket: u64, url: &str) {
        let (send, url, root) = (self.send.clone(), url.to_owned(), self.books.clone());
        std::thread::spawn(move || {
            let _ = send.send(Reply::Fetch(ticket, fetch(&root, &url)));
        });
    }
    fn load_art(&self, url: &str) {
        let (send, url, root) = (self.send.clone(), url.to_owned(), self.books.clone());
        std::thread::spawn(move || {
            let img = download(&root, &url)
                .and_then(|data| image::load_from_memory(&data).ok())
                .map(|im| im.thumbnail(640, 640).into_rgba8());
            let _ = send.send(Reply::Image(url, img));
        });
    }
    fn preview_text(&self, book: &str, id: &str) -> Vec<String> {
        if book.starts_with("private-") {
            return self.reader.borrow().chapter(book, id);
        }
        chapter(&self.books, book, id)
    }
    fn request_text(&self, book: &str, id: &str, ticket: u32) {
        if book.starts_with("private-") {
            return self.load_private(book, Some((ticket, id.into())), None);
        }
        let _ = self
            .send
            .send(Reply::Chapter(ticket, self.preview_text(book, id)));
    }
    fn play(&self, track: &Track) {
        self.reader.borrow_mut().track = None;
        if let Some(book) = track
            .media
            .strip_prefix("read:")
            .and_then(|s| s.split('/').nth(1))
            .filter(|b| b.starts_with("private-"))
        {
            self.audio.borrow_mut().stop();
            return self.load_private(book, None, Some(track));
        }
        self.audio
            .borrow_mut()
            .play(track, &self.books, &self.files, None)
    }
    fn resume(&self) {
        let mut reader = self.reader.borrow_mut();
        reader.paused = false;
        if reader.track.is_some() {
            if reader.loading {
                return;
            }
            let book = reader.book.clone();
            drop(reader);
            return self.private_ready(&book, None);
        }
        self.audio.borrow_mut().pause(false)
    }
    fn pause(&self) {
        self.reader.borrow_mut().paused = true;
        self.audio.borrow_mut().pause(true)
    }
    fn stop(&self) {
        self.reader.borrow_mut().track = None;
        self.audio.borrow_mut().stop()
    }
    fn seek(&self, pos: f64) {
        if let Some(t) = self.reader.borrow_mut().track.as_mut() {
            t.start = pos;
            t.cursor = None;
            return;
        }
        self.audio.borrow_mut().seek(pos)
    }
    fn set_speed(&self, speed: f64) {
        if let Some(t) = self.reader.borrow_mut().track.as_mut() {
            t.speed = speed;
            return;
        }
        self.audio.borrow_mut().rate(speed)
    }
    fn play_sample(&self, url: &str) {
        audio::sample(url)
    }
    fn stop_sample(&self) {
        audio::stop_sample()
    }
    fn pick_files(&self) {
        audio::pick()
    }
    fn delete_file(&self, key: &str) {
        if valid(key) {
            let _ = fs::remove_file(self.files.join(key));
        }
    }
}

struct Host {
    state: AppState,
    mac: Rc<Mac>,
    receive: Receiver<Reply>,
    theme_check: Instant,
    sync_check: Instant,
}
impl ShellHost for Host {
    fn on_frame(&mut self, _: &mut App, _: &Frame) {
        let state = &self.state;
        account::poll(state);
        if self.sync_check.elapsed() >= Duration::from_secs(60) {
            self.sync_check = Instant::now();
            if state.can_sign_out() {
                state.site_ready();
            }
        }
        if self.theme_check.elapsed() >= Duration::from_secs(2) {
            self.theme_check = Instant::now();
            if state.theme_preference() == ThemePreference::System
                && Visuals::for_preference(ThemePreference::System).is_dark()
                    != agg_gui::theme::current_visuals().is_dark()
            {
                state.system_theme_changed();
            }
        }
        for msg in self.receive.try_iter() {
            match msg {
                Reply::Fetch(id, value) => state.fetched(id, value),
                Reply::Image(url, Some(img)) => {
                    let (w, h) = img.dimensions();
                    state.art_loaded(&url, img.into_raw(), w, h)
                }
                Reply::Image(url, None) => state.art_missing(&url),
                Reply::Chapter(id, parts) => state.chapter_text(id, parts),
                Reply::Book(book, text) => self.mac.private_ready(&book, text),
                Reply::Files(files) => state.files_picked(files),
            }
        }
        if let Some(paths) = audio::files() {
            self.mac.import(paths)
        }
        if audio::sample_done() {
            audio::stop_sample();
            state.sample_ended()
        }
        let event = self.mac.audio.borrow_mut().poll();
        if let Some(event) = event {
            event.send(state)
        }
        request_draw_after(Duration::from_millis(if state.is_playing() {
            100
        } else {
            300
        }));
    }
    fn on_exit(&mut self, _: &mut App) {
        self.state.page_hidden();
        self.mac.stop();
        audio::stop_sample()
    }
}

fn main() -> Result<(), ShellError> {
    agg_gui_whistle::install(agg_gui_whistle::Config::default());
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--import-books")
    {
        if !private::import() {
            std::process::exit(1);
        }
        return Ok(());
    }
    let mut config = ShellConfig::new(APP_TITLE)
        .with_logical_size(530., 820.)
        .with_min_logical_size(340., 540.);
    if let Some(path) = std::env::var_os("DOGEAR_SCREENSHOT") {
        config = config.with_screenshot(path, 8)
    }
    run(config, |init| {
        let fonts = install_theme_and_fonts(init.device_scale()).map_err(ShellError::app)?;
        let data = std::env::var_os("DOGEAR_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| dirs::data_local_dir().unwrap().join("Dog Ear"));
        let files = data.join("audio");
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&files)
            .map_err(ShellError::app)?;
        let mut books = std::env::current_exe()
            .map_err(ShellError::app)?
            .parent()
            .unwrap()
            .join("../Resources/books");
        if !books.is_dir() {
            books = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/public/books")
        }
        let (send, receive) = mpsc::channel();
        let mac = Rc::new(Mac {
            books,
            data,
            files,
            send,
            audio: RefCell::default(),
            reader: RefCell::default(),
        });
        let state = AppState::new(mac.clone());
        account::init();
        state.site_ready();
        state.refresh_stale();
        state.look_for_books();
        Ok((
            build_app(&state, &fonts),
            Host {
                state,
                mac,
                receive,
                theme_check: Instant::now(),
                sync_check: Instant::now(),
            },
        ))
    })
}

#[test]
fn passages_match_the_reader() {
    let long = "a".repeat(401);
    assert_eq!(
        passages(&format!(" Title\n\n{long}\n\n\nLast ")),
        [format!("Title\n\n{long}"), "Last".into()]
    );
    assert!(!valid(".."));
    assert!(!valid("a/b"));
}

#[test]
fn mac_and_web_share_the_narrator_on_the_account() {
    use dogear_core::{
        model::EpisodeRef,
        platform::RecordingPlatform,
        shelf::{shows, BOOKS},
    };
    let platform = Rc::new(RecordingPlatform::default());
    platform.now.set(1_000_000);
    let state = AppState::new(platform.clone());
    let mut book=shows(r#"{"shows":[{"id":"b","kind":"book","title":"Test","episodes":[{"id":"001","title":"One","media":"read:b/001","secs":600}]}]}"#,BOOKS,1).unwrap().remove(0);
    book.voice = "hugh".into();
    let at = EpisodeRef::new(&book.id, "001");
    state.follow(book);
    state.play(&at);
    assert_eq!(platform.last_track().unwrap().media, "read:hugh/b/001");
    state.set_voice(&at.show, "maeve");
    state.play(&at);
    assert_eq!(platform.last_track().unwrap().media, "read:maeve/b/001");
    assert_eq!(state.library().show(&at.show).unwrap().voice, "maeve");
}
