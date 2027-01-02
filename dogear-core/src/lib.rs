//! # dogear-core
//!
//! The target-agnostic heart of Dog Ear, a podcast and audiobook player that opens on what you
//! are listening to. A shell (`dogear-web`) supplies a [`Platform`] (audio, fetching, storage),
//! makes an [`AppState`] over it and calls [`build_app`]; the headless tests do the same with
//! [`platform::RecordingPlatform`].
//!
//! Modules, bottom up:
//! - [`model`]: shows, episodes, progress; the saved library and what follows from it.
//! - [`playlists`]: songs in your own order.
//! - [`sync`]: keeping the library in an account, the same on every device.
//! - [`dates`], [`feed`], [`directory`]: reading podcast feeds and the two search directories.
//! - [`platform`]: the seam to the browser.
//! - [`state`]: `AppState`, everything a tap or an audio event does.
//! - [`theme`], [`fonts`], [`ui`]: how it looks.

mod book_time;
pub mod dates;
pub mod directory;
pub mod feed;
pub mod fonts;
pub mod model;
mod notes;
pub mod platform;
pub mod playlists;
pub mod shelf;
pub mod state;
pub mod sync;
pub mod theme;
pub mod ui;

pub use fonts::{install_theme_and_fonts, Fonts};
pub use platform::Platform;
pub use state::{AppState, Screen};

/// The product name.
pub const APP_TITLE: &str = "Dog Ear";

/// Build the whole app over `state`. Call [`install_theme_and_fonts`] first.
pub fn build_app(state: &AppState, fonts: &Fonts) -> agg_gui::App {
    agg_gui::App::new(ui::build_root(state, fonts))
}
