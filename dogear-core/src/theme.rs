//! Dog Ear uses AGG's light and dark visuals, with amber controls in both.
use agg_gui::theme::{current_visuals, set_visuals, ThemePreference, Visuals};
use agg_gui::Color;

pub const GOLD: Color = Color::from_rgb8(0xf5, 0xb8, 0x3d);
pub const ON_ACCENT: Color = Color::from_rgb8(0x1c, 0x15, 0x04);

pub fn bg() -> Color {
    current_visuals().bg_color
}
pub fn card() -> Color {
    current_visuals().widget_bg
}
pub fn card_hi() -> Color {
    current_visuals().widget_bg_hovered
}
pub fn line() -> Color {
    current_visuals().widget_stroke
}
pub fn text() -> Color {
    current_visuals().text_color
}
pub fn text_dim() -> Color {
    current_visuals().text_dim
}
pub fn accent() -> Color {
    current_visuals().accent
}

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

pub fn install_visuals(preference: ThemePreference) -> bool {
    let mut v = Visuals::for_preference(preference);
    let dark = v.is_dark();
    let rgb = Color::from_rgb8;
    let choose = |night, day| if dark { night } else { day };
    v.bg_color = choose(rgb(16, 17, 19), rgb(250, 249, 245));
    v.panel_fill = v.bg_color;
    v.window_fill = choose(rgb(27, 29, 33), rgb(240, 238, 232));
    v.text_color = choose(rgb(245, 245, 246), rgb(34, 32, 29));
    v.text_dim = choose(rgb(166, 170, 179), rgb(91, 88, 82));
    // Amber ink needs more contrast on paper than the fill behind a black play icon.
    v.accent = choose(GOLD, rgb(137, 78, 4));
    v.accent_hovered = choose(rgb(255, 201, 92), rgb(111, 61, 2));
    v.accent_pressed = choose(rgb(214, 154, 34), rgb(92, 52, 3));
    v.accent_focus = v.accent.with_alpha(0.6);
    v.widget_bg = v.window_fill;
    v.widget_bg_hovered = choose(rgb(42, 45, 51), rgb(228, 224, 215));
    v.widget_stroke = choose(rgb(51, 55, 63), rgb(209, 205, 196));
    set_visuals(v);
    dark
}
