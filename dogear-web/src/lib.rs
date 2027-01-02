//! # Browser shell for Dog Ear
//!
//! `agg-gui-web-shell` owns the canvas, the frame loop and input. `page.js` holds the audio
//! element, the files kept in this browser (IndexedDB), and fetching; [`WebPlatform`] calls it,
//! and it calls back through [`Calls`]. The library is one JSON blob in `localStorage`.
//!
//! On a site with accounts the page also carries the library to the signed-in person's account,
//! and each account has its own copy here, `<STORAGE_KEY>.account.<account>`.
//!
//! On native targets the crate is empty.

#![cfg(target_arch = "wasm32")]

use std::rc::Rc;

use agg_gui_web_shell::agg_gui::App;
use agg_gui_web_shell::{
    start, LocalStorageSettings, RedrawPolicy, SettingsStore, WebShellConfig, WebShellControl,
    WebShellError, WebShellHost,
};
use dogear_core::platform::{Fetched, PickedFile, Track};
use dogear_core::{build_app, install_theme_and_fonts, AppState, Platform, APP_TITLE};
use wasm_bindgen::prelude::*;

const CANVAS_ID: &str = "dogear-canvas";
/// The `localStorage` key of the saved library.
const STORAGE_KEY: &str = "dogear.v1";
/// The `localStorage` key naming the account last signed in here.
const ACCOUNT_KEY: &str = "dogear.account";

fn account_storage(account: &str) -> LocalStorageSettings {
    LocalStorageSettings::new(format!("{STORAGE_KEY}.account.{account}"))
}

#[wasm_bindgen(module = "/src/page.js")]
extern "C" {
    fn dg_start(calls: Calls);
    fn dg_theme(key: &str, dark: bool);
    fn dg_preview(book: &str, id: &str) -> Vec<String>;
    fn dg_text(book: &str, id: &str, ticket: u32);
    fn dg_play(
        media: &str,
        from: f64,
        secs: f64,
        speed: f64,
        title: &str,
        show: &str,
        art: &str,
        next: Vec<String>,
        cursor: Option<f64>,
    );
    fn dg_resume();
    fn dg_pause();
    fn dg_seek(to: f64);
    fn dg_speed(speed: f64);
    fn dg_stop();
    fn dg_sample(url: &str);
    fn dg_stop_sample();
    fn dg_fetch(ticket: f64, url: &str);
    fn dg_art(url: &str);
    fn dg_pick_files();
    fn dg_upload_books(account: &str);
    fn dg_delete_file(key: &str);

    fn dg_watch_site();
    fn dg_send_sync(request: &str) -> bool;
    fn dg_show_catalog_link() -> bool;
    fn dg_open_catalog();
    fn dg_open_url(url: &str);
    fn dg_sign_in();
    fn dg_can_sign_out() -> bool;
    fn dg_sign_out();
    fn dg_forget(key: &str);
    fn dg_way() -> Option<String>;
    fn dg_save_way(way: &str);
}

// Named here so that it is put beside page.js, which imports it.
#[wasm_bindgen(module = "/src/reading.js")]
extern "C" {
    fn dg_forget_reading(book: &str);
}

/// What the page tells the app.
#[wasm_bindgen]
pub struct Calls {
    state: AppState,
}

#[wasm_bindgen]
impl Calls {
    pub fn system_theme_changed(&self) {
        self.state.system_theme_changed();
    }
    pub fn chapter_text(&self, ticket: u32, passages: Vec<String>) {
        self.state.chapter_text(ticket, passages);
    }
    pub fn time(&self, pos: f64, secs: f64, cursor: Option<f64>) {
        self.state.narrated_time(pos, secs, cursor);
    }
    pub fn playing(&self) {
        self.state.audio_playing();
    }
    pub fn waiting(&self) {
        self.state.audio_waiting();
    }
    /// A chapter is being made: how much of the voice is here, or -1 once it reads.
    pub fn readying(&self, percent: i32) {
        self.state.audio_readying(u32::try_from(percent).ok());
    }
    pub fn paused(&self) {
        self.state.audio_paused();
    }
    pub fn ended(&self) {
        self.state.audio_ended();
    }
    pub fn sample_ended(&self) {
        self.state.sample_ended();
    }
    pub fn failed(&self) {
        self.state.audio_failed();
    }
    /// A button on the lock screen, headphones or steering wheel.
    pub fn media(&self, button: &str) {
        match button {
            "play" if !self.state.is_playing() => self.state.toggle(),
            "pause" if self.state.is_playing() => self.state.toggle(),
            "back" => self.state.skip_back(),
            "forward" => self.state.skip_forward(),
            _ => {}
        }
    }
    pub fn seek(&self, to: f64) {
        self.state.seek(to);
    }
    pub fn hidden(&self) {
        self.state.page_hidden();
    }
    pub fn shown(&self) {
        self.state.refresh_stale();
    }
    pub fn uploaded_books(&self) {
        self.state.site_ready();
        self.state.open_tab(dogear_core::Screen::Library);
    }
    pub fn site_ready(&self) {
        self.state.site_ready();
        self.state.look_for_music();
    }
    pub fn site_replied(&self, request: &str, status: u16, body: &str) {
        self.state.site_replied(request, status, body);
        self.state.look_for_music();
    }
    pub fn fetched(&self, ticket: f64, kind: &str, text: String) {
        let answer = match kind {
            "text" => Fetched::Text(text),
            "audio" => Fetched::Audio,
            _ => Fetched::Failed,
        };
        self.state.fetched(ticket as u64, answer);
    }
    pub fn art(&self, url: &str, rgba: Vec<u8>, width: u32, height: u32) {
        self.state.art_loaded(url, rgba, width, height);
    }
    /// Keys and names, in turn.
    pub fn files(&self, kept: Vec<String>) {
        let files = kept.as_chunks::<2>().0.iter().map(|pair| PickedFile {
            key: pair[0].clone(),
            name: pair[1].clone(),
        });
        self.state.files_picked(files.collect());
    }
}

struct WebPlatform {
    storage: LocalStorageSettings,
}

impl Platform for WebPlatform {
    fn load_theme(&self) -> Option<String> {
        LocalStorageSettings::new("dogear.theme").load()
    }
    fn apply_theme(&self, key: &str, dark: bool) {
        dg_theme(key, dark);
    }
    fn now_ms(&self) -> i64 {
        js_sys::Date::now() as i64
    }
    fn load(&self) -> Option<String> {
        self.storage.load()
    }
    fn save(&self, library: &str) {
        // Full or blocked storage (a private window) means this visit isn't kept.
        let _ = self.storage.save(library);
    }
    fn load_way(&self) -> Option<String> {
        dg_way()
    }
    fn save_way(&self, way: &str) {
        dg_save_way(way);
    }
    fn load_account(&self, account: &str) -> Option<String> {
        account_storage(account).load()
    }
    fn save_account(&self, account: &str, library: &str) -> bool {
        account_storage(account).save(library).is_ok()
    }
    fn last_account(&self) -> Option<String> {
        LocalStorageSettings::new(ACCOUNT_KEY).load()
    }
    fn set_last_account(&self, account: Option<&str>) {
        match account {
            Some(account) => {
                let _ = LocalStorageSettings::new(ACCOUNT_KEY).save(account);
            }
            None => dg_forget(ACCOUNT_KEY),
        }
    }
    fn send_sync(&self, request: &str) -> bool {
        dg_send_sync(request)
    }
    fn show_catalog_link(&self) -> bool {
        dg_show_catalog_link()
    }
    fn open_url(&self, url: &str) {
        dg_open_url(url);
    }
    fn open_catalog(&self) {
        dg_open_catalog();
    }
    fn open_sign_in(&self) {
        dg_sign_in();
    }
    fn can_sign_out(&self) -> bool {
        dg_can_sign_out()
    }
    fn sign_out(&self) {
        dg_sign_out();
    }
    fn fetch(&self, ticket: u64, url: &str) {
        dg_fetch(ticket as f64, url);
    }
    fn load_art(&self, url: &str) {
        dg_art(url);
    }
    fn preview_text(&self, book: &str, id: &str) -> Vec<String> {
        dg_preview(book, id)
    }
    fn request_text(&self, book: &str, id: &str, ticket: u32) {
        dg_text(book, id, ticket);
    }
    fn play(&self, track: &Track) {
        dg_play(
            &track.media,
            track.start,
            track.secs,
            track.speed,
            &track.title,
            &track.show,
            &track.art,
            track.next.clone(),
            track.cursor,
        );
    }
    fn resume(&self) {
        dg_resume();
    }
    fn pause(&self) {
        dg_pause();
    }
    fn seek(&self, pos: f64) {
        dg_seek(pos);
    }
    fn set_speed(&self, speed: f64) {
        dg_speed(speed);
    }
    fn stop(&self) {
        dg_stop();
    }
    fn play_sample(&self, url: &str) {
        dg_sample(url);
    }
    fn stop_sample(&self) {
        dg_stop_sample();
    }
    fn can_upload_books(&self) -> bool {
        true
    }
    fn upload_books(&self, account: &str) {
        dg_upload_books(account);
    }
    fn pick_files(&self) {
        dg_pick_files();
    }
    fn delete_file(&self, key: &str) {
        dg_delete_file(key);
    }
    fn forget_reading(&self, book: &str) {
        dg_forget_reading(book);
    }
}

struct Host;

impl WebShellHost for Host {
    fn on_idle(&mut self, _app: &mut App, _control: &mut WebShellControl<'_>) {}
}

#[wasm_bindgen(start)]
pub fn main() -> Result<(), JsValue> {
    let config = WebShellConfig::new(CANVAS_ID)
        .with_app_name(APP_TITLE)
        .with_device_label("dogear-web")
        .with_redraw_policy(RedrawPolicy::Reactive);
    agg_gui_whistle::install(agg_gui_whistle::Config {
        model_urls: vec![
            agg_gui_whistle::WHISTLE_PAGES_MODEL_URL.into(),
            agg_gui_whistle::HUGGING_FACE_MODEL_URL.into(),
        ],
        ..Default::default()
    });
    start(config, |init| {
        let fonts = install_theme_and_fonts(init.device_scale()).map_err(WebShellError::app)?;
        let state = AppState::new(Rc::new(WebPlatform {
            storage: LocalStorageSettings::new(STORAGE_KEY),
        }));
        dg_start(Calls {
            state: state.clone(),
        });
        state.refresh_stale();
        state.look_for_books();
        dg_watch_site();
        state.site_ready();
        Ok((build_app(&state, &fonts), Host))
    })
    .map_err(|err| JsValue::from_str(&err.to_string()))
}
