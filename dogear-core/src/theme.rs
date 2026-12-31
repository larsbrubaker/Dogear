//! The app's colours: near-black, quiet cards, and one amber accent, the colour of a page
//! corner by lamplight. Dim enough for a car at night, with text bright enough for daylight.

use agg_gui::theme::{set_visuals, Visuals};
use agg_gui::Color;

pub const BG: Color = Color::from_rgb8(0x10, 0x11, 0x13);
pub const CARD: Color = Color::from_rgb8(0x1b, 0x1d, 0x21);
pub const CARD_HI: Color = Color::from_rgb8(0x2a, 0x2d, 0x33);
pub const LINE: Color = Color::from_rgb8(0x33, 0x37, 0x3f);
pub const TEXT: Color = Color::from_rgb8(0xf5, 0xf5, 0xf6);
pub const TEXT_DIM: Color = Color::from_rgb8(0xa6, 0xaa, 0xb3);
pub const ACCENT: Color = Color::from_rgb8(0xf5, 0xb8, 0x3d);
pub const ACCENT_DEEP: Color = Color::from_rgb8(0xd6, 0x9a, 0x22);
/// Text and icons on the accent.
pub const ON_ACCENT: Color = Color::from_rgb8(0x1c, 0x15, 0x04);

/// Cloth-binding colours for shows without a picture.
pub const COVERS: [Color; 8] = [
    Color::from_rgb8(0x2f, 0x5d, 0x62),
    Color::from_rgb8(0x7a, 0x3b, 0x3f),
    Color::from_rgb8(0x3c, 0x4a, 0x7d),
    Color::from_rgb8(0x5b, 0x6b, 0x35),
    Color::from_rgb8(0x7a, 0x52, 0x2c),
    Color::from_rgb8(0x5a, 0x3d, 0x6e),
    Color::from_rgb8(0x2d, 0x5f, 0x45),
    Color::from_rgb8(0x4b, 0x55, 0x63),
];

/// agg-gui's dark look in the app's colours, so its own widgets blend in.
pub fn install_visuals() {
    let mut v = Visuals::dark();
    v.bg_color = BG;
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.text_color = TEXT;
    v.text_dim = TEXT_DIM;
    v.accent = ACCENT;
    v.accent_hovered = Color::from_rgb8(0xff, 0xc9, 0x5c);
    v.accent_pressed = ACCENT_DEEP;
    v.accent_focus = ACCENT.with_alpha(0.6);
    v.widget_bg = CARD;
    v.widget_bg_hovered = CARD_HI;
    v.widget_stroke = LINE;
    set_visuals(v);
}
