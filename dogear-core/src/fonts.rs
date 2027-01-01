//! Inter (SIL OFL 1.1, `assets/fonts/`) in Regular and Bold, with agg-gui's fallbacks behind
//! both: Noto for other scripts, and Font Awesome 4.7, so an icon is its code point as text.

use std::sync::Arc;

use agg_gui::fonts::with_standard_fallbacks;
use agg_gui::text::Font;
use agg_gui::{font_settings, set_device_scale};

static REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");

/// Font Awesome 4.7 code points the app uses.
pub mod fa {
    pub const PLAY: char = '\u{f04b}';
    pub const PAUSE: char = '\u{f04c}';
    pub const UNDO: char = '\u{f0e2}';
    pub const REPEAT: char = '\u{f01e}';
    pub const CHECK: char = '\u{f00c}';
    pub const PLUS: char = '\u{f067}';
    pub const MINUS: char = '\u{f068}';
    pub const BOOKMARK: char = '\u{f02e}';
    pub const BOOKS: char = '\u{f02d}';
    pub const SEARCH: char = '\u{f002}';
    pub const CAR: char = '\u{f1b9}';
    pub const MOON: char = '\u{f186}';
    pub const CHEVRON_LEFT: char = '\u{f053}';
    pub const CHEVRON_RIGHT: char = '\u{f054}';
    pub const CHEVRON_DOWN: char = '\u{f078}';
    pub const CHEVRON_UP: char = '\u{f077}';
    pub const LIST: char = '\u{f03a}';
    pub const STOP: char = '\u{f04d}';
    pub const FOLDER: char = '\u{f07c}';
    pub const TIMES: char = '\u{f00d}';
    pub const ELLIPSIS: char = '\u{f141}';

    pub const ALL: [char; 21] = [
        PLAY,
        PAUSE,
        UNDO,
        REPEAT,
        CHECK,
        PLUS,
        MINUS,
        BOOKMARK,
        BOOKS,
        SEARCH,
        CAR,
        MOON,
        CHEVRON_LEFT,
        CHEVRON_RIGHT,
        CHEVRON_DOWN,
        CHEVRON_UP,
        LIST,
        STOP,
        FOLDER,
        TIMES,
        ELLIPSIS,
    ];
}

#[derive(Clone)]
pub struct Fonts {
    pub ui: Arc<Font>,
    pub bold: Arc<Font>,
}

/// Install the look and fonts for a display at `device_scale`.
pub fn install_theme_and_fonts(device_scale: f64) -> Result<Fonts, &'static str> {
    set_device_scale(device_scale);
    crate::theme::install_visuals();
    let ui = Arc::new(with_standard_fallbacks(Font::from_slice(REGULAR)?));
    let bold = Arc::new(with_standard_fallbacks(Font::from_slice(BOLD)?));
    font_settings::set_system_font(Some(Arc::clone(&ui)));
    Ok(Fonts { ui, bold })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fonts_have_every_icon_and_sign_the_app_draws() {
        let fonts = install_theme_and_fonts(1.0).expect("bundled fonts load");
        for ch in "Aé0123456789:·…×".chars().chain(fa::ALL) {
            assert!(
                fonts.ui.has_glyph(ch) && fonts.bold.has_glyph(ch),
                "missing {ch:?}"
            );
        }
    }
}
