//! Drawing helpers and the few custom widgets the screens share. Everything that can be tapped
//! is agg-gui's `Clickable` around a [`Painted`], so taps, scrolling by touch, the keyboard and
//! screen readers all work the stock way.

use std::sync::Arc;

use agg_gui::text::Font;
use agg_gui::{
    AccessExt, Clickable, Color, DrawCtx, Event, EventResult, HAnchor, Insets, MouseButton, Rect,
    Size, VAnchor, Widget, WidgetBase,
};

use crate::fonts::{fa, Fonts};
use crate::model::Show;
use crate::state::{AppState, Art};
use crate::theme;

/// The `Widget` methods every custom widget here shares. The struct needs `bounds`, `children`
/// and `base`.
#[macro_export]
macro_rules! widget_common {
    ($name:literal) => {
        fn type_name(&self) -> &'static str {
            $name
        }
        fn as_any(&self) -> Option<&dyn std::any::Any> {
            Some(self)
        }
        fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
            Some(self)
        }
        fn bounds(&self) -> agg_gui::Rect {
            self.bounds
        }
        fn set_bounds(&mut self, bounds: agg_gui::Rect) {
            self.bounds = bounds;
        }
        fn children(&self) -> &[Box<dyn agg_gui::Widget>] {
            &self.children
        }
        fn children_mut(&mut self) -> &mut Vec<Box<dyn agg_gui::Widget>> {
            &mut self.children
        }
        fn margin(&self) -> agg_gui::Insets {
            self.base.margin
        }
        fn h_anchor(&self) -> agg_gui::HAnchor {
            self.base.h_anchor
        }
        fn v_anchor(&self) -> agg_gui::VAnchor {
            self.base.v_anchor
        }
        fn min_size(&self) -> agg_gui::Size {
            self.base.min_size
        }
        fn max_size(&self) -> agg_gui::Size {
            self.base.max_size
        }
        fn widget_base(&self) -> Option<&agg_gui::WidgetBase> {
            Some(&self.base)
        }
        fn widget_base_mut(&mut self) -> Option<&mut agg_gui::WidgetBase> {
            Some(&mut self.base)
        }
    };
}

/// Which edge of the text `x` names.
#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// How a line of text is set.
#[derive(Clone, Copy)]
pub struct Style<'a> {
    pub font: &'a Arc<Font>,
    pub size: f64,
    pub color: Color,
}

impl<'a> Style<'a> {
    pub fn new(font: &'a Arc<Font>, size: f64, color: Color) -> Self {
        Self { font, size, color }
    }
}

pub(super) fn width(ctx: &mut dyn DrawCtx, style: Style, text: &str) -> f64 {
    ctx.set_font(Arc::clone(style.font));
    ctx.set_font_size(style.size);
    ctx.measure_text(text).map_or(0.0, |m| m.width)
}

/// Draw `text` with its middle at `cy`.
pub fn draw_text(ctx: &mut dyn DrawCtx, style: Style, text: &str, x: f64, cy: f64, align: Align) {
    ctx.set_font(Arc::clone(style.font));
    ctx.set_font_size(style.size);
    ctx.set_fill_color(style.color);
    if let Some(m) = ctx.measure_text(text) {
        let x = match align {
            Align::Left => x,
            Align::Center => x - m.width / 2.0,
            Align::Right => x - m.width,
        };
        ctx.fill_text(text, x, cy - (m.ascent - m.descent) / 2.0);
    }
}

/// `text` cut to fit `room`, with an ellipsis when something is missing.
pub fn cut(ctx: &mut dyn DrawCtx, style: Style, text: &str, room: f64) -> String {
    if width(ctx, style, text) <= room {
        return text.into();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let fits = ends.partition_point(|&end| {
        width(ctx, style, &format!("{}\u{2026}", text[..end].trim_end())) <= room
    });
    let end = ends.get(fits.saturating_sub(1)).copied().unwrap_or(0);
    format!("{}\u{2026}", text[..end].trim_end())
}

/// `text` in at most `most` lines no wider than `room`; the last is cut if there is more.
pub fn wrap(
    ctx: &mut dyn DrawCtx,
    style: Style,
    text: &str,
    room: f64,
    most: usize,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        if lines.len() + 1 == most {
            lines.push(cut(ctx, style, rest, room));
            break;
        }
        let mut end = 0;
        for (i, word) in rest.split_inclusive(' ').scan(0, |at, w| {
            *at += w.len();
            Some((*at, w))
        }) {
            if end > 0 && width(ctx, style, rest[..end + word.len()].trim_end()) > room {
                break;
            }
            end = i;
        }
        let line = rest[..end].trim_end();
        lines.push(cut(ctx, style, line, room));
        rest = rest[end..].trim_start();
    }
    lines
}

pub fn fill_round(ctx: &mut dyn DrawCtx, r: Rect, radius: f64, color: Color) {
    if r.width <= 0.0 || r.height <= 0.0 {
        return;
    }
    ctx.set_fill_color(color);
    ctx.begin_path();
    let radius = radius.min(r.width / 2.0).min(r.height / 2.0);
    ctx.rounded_rect(r.x, r.y, r.width, r.height, radius);
    ctx.fill();
}

/// A bar filled to `part` (0 to 1).
pub fn draw_bar(ctx: &mut dyn DrawCtx, r: Rect, part: f64) {
    fill_round(ctx, r, r.height / 2.0, theme::line());
    let part = part.clamp(0.0, 1.0);
    if part > 0.0 {
        let filled = Rect::new(r.x, r.y, (r.width * part).max(r.height), r.height);
        fill_round(ctx, filled, r.height / 2.0, theme::accent());
    }
}

/// The dog, folded from one sheet of paper: its ears are the dog-ears. A picture beside the page,
/// so nothing is drawn until it has loaded, or without it.
pub fn draw_dog(ctx: &mut dyn DrawCtx, state: &AppState, x: f64, y: f64, side: f64) {
    if let Art::Ready(rgba, w, h) = state.art("dog.png") {
        ctx.draw_image_rgba_arc(&rgba, w, h, x, y, side, side);
    }
}

/// Cover a picture's square corners with what is behind it.
fn round_corners(ctx: &mut dyn DrawCtx, r: Rect, radius: f64, behind: Color) {
    // How far a cubic's handles reach to follow a quarter circle.
    let k = radius * 0.447_715;
    ctx.set_fill_color(behind);
    // A hair outside the picture, so its edge pixels don't show.
    let o = 0.75;
    for (x, y, dx, dy) in [
        (r.x, r.y, 1.0, 1.0),
        (r.x + r.width, r.y, -1.0, 1.0),
        (r.x, r.y + r.height, 1.0, -1.0),
        (r.x + r.width, r.y + r.height, -1.0, -1.0),
    ] {
        ctx.begin_path();
        ctx.move_to(x - dx * o, y - dy * o);
        ctx.line_to(x + dx * radius, y - dy * o);
        ctx.line_to(x + dx * radius, y);
        ctx.cubic_to(x + dx * k, y, x, y + dy * k, x, y + dy * radius);
        ctx.line_to(x - dx * o, y + dy * radius);
        ctx.close_path();
        ctx.fill();
    }
}

/// What a cover needs to draw itself.
#[derive(Clone)]
pub struct Cover {
    pub title: String,
    pub author: String,
    pub art: String,
}

impl Cover {
    pub fn of(show: &Show) -> Self {
        Self {
            title: show.title.clone(),
            author: show.author.clone(),
            art: show.art.clone(),
        }
    }

    /// Draw the show's picture, or a metal slab with its title and a corner turned down.
    pub fn draw(
        &self,
        ctx: &mut dyn DrawCtx,
        state: &AppState,
        fonts: &Fonts,
        r: Rect,
        behind: Color,
    ) {
        let radius = (r.width * 0.09).clamp(6.0, 18.0);
        if let Art::Ready(rgba, w, h) = state.art(&self.art) {
            // Fill the square, keeping the picture's shape.
            let scale = (r.width / w as f64).max(r.height / h as f64);
            let (dw, dh) = (w as f64 * scale, h as f64 * scale);
            ctx.save();
            ctx.clip_rect(r.x, r.y, r.width, r.height);
            let (x, y) = (r.x + (r.width - dw) / 2.0, r.y + (r.height - dh) / 2.0);
            ctx.draw_image_rgba_arc(&rgba, w, h, x, y, dw, dh);
            ctx.restore();
            round_corners(ctx, r, radius, behind);
            return;
        }
        let hash = self
            .title
            .bytes()
            .fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
        let color = hash % theme::COVERS.len();
        let (fold, top) = (r.width * 0.37, r.y + r.height);
        if let Art::Ready(rgba, w, h) = state.art(&format!("brand/cover{color}.webp")) {
            ctx.draw_image_rgba_arc(&rgba, w, h, r.x, r.y, r.width, r.height);
        } else {
            fill_round(ctx, r, radius, theme::COVERS[color]);
        }
        if r.width < 110.0 {
            let title = ["The ", "A ", "An "]
                .iter()
                .find_map(|the| self.title.strip_prefix(the));
            let first = title
                .unwrap_or(&self.title)
                .chars()
                .find(|c| c.is_alphanumeric())
                .unwrap_or('\u{b7}');
            let style = Style::new(&fonts.bold, r.width * 0.42, Color::white());
            draw_text(
                ctx,
                style,
                &first.to_uppercase().to_string(),
                r.x + r.width * 0.42,
                r.y + r.height * 0.45,
                Align::Center,
            );
        } else {
            let pad = r.width * 0.09;
            let style = Style::new(&fonts.bold, r.width * 0.1, Color::white());
            let lines = wrap(ctx, style, &self.title, r.width - pad * 2.0, 4);
            let mut y = top - fold - pad;
            for line in lines {
                draw_text(ctx, style, &line, r.x + pad, y, Align::Left);
                y -= style.size * 1.22;
            }
            let style = Style::new(&fonts.ui, r.width * 0.055, Color::white().with_alpha(0.8));
            let author = cut(ctx, style, &self.author, r.width - pad * 2.0);
            draw_text(
                ctx,
                style,
                &author,
                r.x + pad,
                r.y + pad + style.size / 2.0,
                Align::Left,
            );
        }
    }
}

type Paint = Box<dyn Fn(&mut dyn DrawCtx, Size)>;

/// A widget that only draws: a fixed height, and all the width it is given or a fixed one.
pub struct Painted {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    width: Option<f64>,
    height: f64,
    draw: Paint,
    swipe: Option<Box<dyn Fn(bool)>>,
    center: Option<Box<dyn Fn()>>,
    pressed: Option<(f64, f64)>,
}

impl Painted {
    pub fn new(height: f64, draw: impl Fn(&mut dyn DrawCtx, Size) + 'static) -> Self {
        Self {
            bounds: Rect::default(),
            children: Vec::new(),
            base: WidgetBase::new().with_h_anchor(HAnchor::STRETCH),
            width: None,
            height,
            draw: Box::new(draw),
            swipe: None,
            center: None,
            pressed: None,
        }
    }
    pub fn with_swipe(
        mut self,
        center: impl Fn() + 'static,
        turn: impl Fn(bool) + 'static,
    ) -> Self {
        self.center = Some(Box::new(center));
        self.swipe = Some(Box::new(turn));
        self
    }
    pub fn with_width(mut self, width: f64) -> Self {
        self.width = Some(width);
        self.base.h_anchor = HAnchor::CENTER;
        self
    }
    pub fn with_margin(mut self, margin: Insets) -> Self {
        self.base.margin = margin;
        self
    }
}

impl Widget for Painted {
    widget_common!("Painted");
    fn layout(&mut self, available: Size) -> Size {
        Size::new(self.width.unwrap_or(available.width), self.height)
    }
    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        (self.draw)(ctx, Size::new(self.bounds.width, self.bounds.height));
    }
    fn on_event(&mut self, event: &Event) -> EventResult {
        let Some(turn) = &self.swipe else {
            return EventResult::Ignored;
        };
        match event {
            // AGG offers a finger drag as a middle-button pan. Claim it here
            // because the fallback left drag ends in capture loss on lift.
            Event::MouseDown { button, pos, .. }
                if *button == MouseButton::Left
                    || (*button == MouseButton::Middle
                        && agg_gui::touch_pan_travel().is_some()) =>
            {
                self.pressed = Some((pos.x, pos.y))
            }
            Event::MouseUp {
                button: button @ (MouseButton::Left | MouseButton::Middle),
                pos,
                ..
            } => {
                if let Some((x, y)) = self.pressed.take() {
                    let dx = pos.x - x;
                    if dx.abs() > 44. && dx.abs() > (pos.y - y).abs() * 1.5 {
                        turn(dx < 0.);
                    } else if *button == MouseButton::Left && dx.hypot(pos.y - y) <= 10. {
                        // Require both ends of a tap in
                        // the same zone so a short drag never counts as a turn.
                        let edge = self.bounds.width / 4.;
                        if x < edge && pos.x < edge {
                            turn(false)
                        } else if x > 3. * edge && pos.x > 3. * edge {
                            turn(true)
                        } else if (edge..=3. * edge).contains(&x)
                            && (edge..=3. * edge).contains(&pos.x)
                        {
                            if let Some(center) = &self.center {
                                center();
                            }
                        }
                    }
                }
            }
            Event::MouseCaptureLost => self.pressed = None,
            _ => return EventResult::Ignored,
        }
        EventResult::Consumed
    }
}

/// Make `child` one tap target that a screen reader calls `name`.
pub fn tappable(
    child: Painted,
    radius: f64,
    name: &str,
    on_click: impl FnMut() + 'static,
) -> Clickable {
    let margin = child.base.margin;
    let anchor = child.base.h_anchor;
    let mut child = child;
    child.base.margin = Insets::default();
    Clickable::new(Box::new(child))
        .with_corner_radius(radius)
        .with_h_anchor(anchor)
        .with_v_anchor(VAnchor::CENTER)
        .with_margin(margin)
        // The focus ring is for the keyboard; a tap rebuilds the list and would leave one behind.
        .with_focus_on_click(false)
        .on_click(on_click)
        .with_access_name(name)
}

/// A round button with an icon read at each paint.
pub fn icon_button(
    fonts: &Fonts,
    diameter: f64,
    fill: Option<Color>,
    icon: impl Fn() -> (char, Color) + 'static,
    name: &str,
    on_click: impl FnMut() + 'static,
) -> Clickable {
    let font = Arc::clone(&fonts.ui);
    let child = Painted::new(diameter, move |ctx, size| {
        let r = size.width / 2.0;
        if let Some(fill) = fill {
            fill_round(ctx, Rect::new(0.0, 0.0, size.width, size.height), r, fill);
        }
        let (icon, color) = icon();
        // The play triangle looks centred a little right of its middle.
        let nudge = if icon == fa::PLAY {
            diameter * 0.03
        } else {
            0.0
        };
        let style = Style::new(&font, diameter * 0.4, color);
        draw_text(
            ctx,
            style,
            &icon.to_string(),
            r + nudge,
            size.height / 2.0,
            Align::Center,
        );
    })
    .with_width(diameter);
    tappable(child, diameter / 2.0, name, on_click)
}

/// The amber play and pause button.
pub fn play_button(state: &AppState, fonts: &Fonts, diameter: f64) -> Clickable {
    let (now, tap) = (state.clone(), state.clone());
    let icon = move || {
        let color = if now.is_waiting() {
            theme::ON_ACCENT.with_alpha(0.45)
        } else {
            theme::ON_ACCENT
        };
        (
            if now.is_playing() {
                fa::PAUSE
            } else {
                fa::PLAY
            },
            color,
        )
    };
    let name = if state.is_playing() { "Pause" } else { "Play" };
    icon_button(fonts, diameter, Some(theme::GOLD), icon, name, move || {
        tap.toggle()
    })
}

/// A round arrow with the number of seconds it skips.
pub fn skip_button(state: &AppState, fonts: &Fonts, diameter: f64, forward: bool) -> Clickable {
    let settings = &state.library().settings;
    let secs = if forward {
        settings.forward_secs
    } else {
        settings.back_secs
    };
    let (ui, bold) = (Arc::clone(&fonts.ui), Arc::clone(&fonts.bold));
    let child = Painted::new(diameter, move |ctx, size| {
        fill_round(
            ctx,
            Rect::new(0.0, 0.0, size.width, size.height),
            diameter / 2.0,
            theme::card(),
        );
        let icon = if forward { fa::REPEAT } else { fa::UNDO };
        let x = size.width / 2.0;
        draw_text(
            ctx,
            Style::new(&ui, diameter * 0.3, theme::text()),
            &icon.to_string(),
            x,
            size.height * 0.63,
            Align::Center,
        );
        draw_text(
            ctx,
            Style::new(&bold, diameter * 0.2, theme::text()),
            &format!("{secs}"),
            x,
            size.height * 0.3,
            Align::Center,
        );
    })
    .with_width(diameter);
    let name = format!(
        "{} {secs} seconds",
        if forward { "Forward" } else { "Back" }
    );
    let tap = state.clone();
    tappable(child, diameter / 2.0, &name, move || {
        if forward {
            tap.skip_forward();
        } else {
            tap.skip_back();
        }
    })
}

/// A button with words on it.
pub fn text_button(
    fonts: &Fonts,
    text: &str,
    accent: bool,
    on_click: impl FnMut() + 'static,
) -> Clickable {
    let (font, words) = (Arc::clone(&fonts.bold), text.to_string());
    let child = Painted::new(48.0, move |ctx, size| {
        let (fill, color) = if accent {
            (theme::GOLD, theme::ON_ACCENT)
        } else {
            (theme::card_hi(), theme::text())
        };
        fill_round(
            ctx,
            Rect::new(0.0, 0.0, size.width, size.height),
            14.0,
            fill,
        );
        draw_text(
            ctx,
            Style::new(&font, 15.0, color),
            &words,
            size.width / 2.0,
            size.height / 2.0,
            Align::Center,
        );
    });
    // Without the icon, for a screen reader.
    let name: String = text.chars().filter(|c| c.is_ascii()).collect();
    tappable(child, 14.0, name.trim(), on_click)
}

/// The line you drag to move through an episode, with the times under it.
/// The strip of pages' height beside its width.
const PAGES: f64 = 270.0 / 1440.0;

pub struct SeekBar {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    state: AppState,
    fonts: Fonts,
    /// Whether the pages stand on it, turning amber up to where you are.
    pages: bool,
    /// Where the finger is, while dragging.
    held: Option<f64>,
}

impl SeekBar {
    pub fn new(state: &AppState, fonts: &Fonts) -> Self {
        Self {
            bounds: Rect::default(),
            children: Vec::new(),
            base: WidgetBase::new().with_h_anchor(HAnchor::STRETCH),
            state: state.clone(),
            fonts: fonts.clone(),
            pages: false,
            held: None,
        }
    }
    pub fn with_pages(mut self) -> Self {
        self.pages = true;
        self
    }
    /// How tall the pages are, `width` wide.
    fn pages_height(&self, width: f64) -> f64 {
        if self.pages {
            (width * PAGES).clamp(48.0, 100.0)
        } else {
            0.0
        }
    }
    /// The pages, filled to `part`; nothing until both pictures are here.
    fn draw_pages(&self, ctx: &mut dyn DrawCtx, y: f64, part: f64) {
        let width = self.bounds.width;
        let height = self.pages_height(width);
        let ahead = self.state.art("brand/pages.webp");
        let heard = self.state.art("brand/pages-heard.webp");
        let (Art::Ready(ahead, w, h), Art::Ready(heard, ..)) = (ahead, heard) else {
            return;
        };
        let at = width * part.clamp(0.0, 1.0);
        for (picture, x, wide) in [(&heard, 0.0, at), (&ahead, at, width - at)] {
            if wide > 0.0 {
                ctx.save();
                ctx.clip_rect(x, y, wide, height);
                ctx.draw_image_rgba_arc(picture, w, h, 0.0, y, width, height);
                ctx.restore();
            }
        }
    }
    fn part_at(&self, x: f64) -> f64 {
        (x / self.bounds.width.max(1.0)).clamp(0.0, 1.0)
    }
}

impl Widget for SeekBar {
    widget_common!("SeekBar");
    fn layout(&mut self, available: Size) -> Size {
        let pages = self.pages_height(available.width);
        Size::new(available.width, 56.0 + pages)
    }
    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let w = self.bounds.width;
        let secs = self.state.duration();
        let pos = self.held.map_or(self.state.position(), |part| part * secs);
        let part = if secs > 0.0 { pos / secs } else { 0.0 };
        // Up from the bottom: the times, the bar, and the pages standing on it.
        let y = 38.0;
        if self.pages {
            self.draw_pages(ctx, y + 3.0, part);
        }
        draw_bar(ctx, Rect::new(0.0, y - 3.0, w, 6.0), part);
        let r = if self.held.is_some() { 11.0 } else { 8.0 };
        ctx.set_fill_color(theme::text());
        ctx.begin_path();
        ctx.circle((w * part).clamp(r, (w - r).max(r)), y, r);
        ctx.fill();
        let style = Style::new(&self.fonts.ui, 13.0, theme::text_dim());
        if let Some((chapter, book)) = self.state.book_line(pos) {
            let left = (secs - pos).max(0.) / self.state.speed();
            let line = if secs > 0. {
                format!(
                    "{chapter} · {} · {} left",
                    crate::dates::position(pos),
                    crate::dates::length(left)
                )
            } else {
                format!("{chapter} · {}", crate::dates::position(pos))
            };
            let room = w - width(ctx, style, &book) - 10.;
            let line = cut(ctx, style, &line, room);
            draw_text(ctx, style, &line, 0., 9., Align::Left);
            draw_text(ctx, style, &book, w, 9., Align::Right);
            return;
        }
        draw_text(
            ctx,
            style,
            &crate::dates::position(pos),
            0.0,
            9.0,
            Align::Left,
        );
        if secs > 0.0 {
            // What is left at the speed it is playing: when you'll be done.
            let left = (secs - pos).max(0.0) / self.state.speed();
            let words = format!("{} left", crate::dates::length(left));
            draw_text(ctx, style, &words, w, 9.0, Align::Right);
        }
    }
    fn on_event(&mut self, event: &Event) -> EventResult {
        let secs = self.state.duration();
        match event {
            Event::MouseDown {
                button: MouseButton::Left,
                pos,
                ..
            } if secs > 0.0 => {
                self.held = Some(self.part_at(pos.x));
            }
            Event::MouseMove { pos } if self.held.is_some() => {
                self.held = Some(self.part_at(pos.x));
            }
            Event::MouseUp {
                button: MouseButton::Left,
                pos,
                ..
            } if self.held.is_some() => {
                self.held = None;
                self.state.seek(self.part_at(pos.x) * secs);
            }
            Event::MouseCaptureLost => {
                self.held = None;
                return EventResult::Ignored;
            }
            _ => return EventResult::Ignored,
        }
        agg_gui::animation::request_draw();
        EventResult::Consumed
    }
}

type Build = Box<dyn FnMut(Size) -> Box<dyn Widget>>;

/// A press lasting longer than this no longer holds up a rebuild, in case its end was never told.
const LONGEST_TAP_MS: i64 = 1_000;

/// Builds its child for the size it has, again when the size or the version changes. Not between
/// a press and its release, though: the button pressed would be gone, and the tap with it.
pub struct Fitted {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    version: Box<dyn Fn(Size) -> (u64, u64, u64)>,
    built: Option<(u64, u64, u64)>,
    build: Build,
    now_ms: Box<dyn Fn() -> i64>,
    pressed_ms: Option<i64>,
}

impl Fitted {
    /// `version` turns the size and the state into what the child depends on.
    pub fn new(
        version: impl Fn(Size) -> (u64, u64, u64) + 'static,
        build: impl FnMut(Size) -> Box<dyn Widget> + 'static,
        now_ms: impl Fn() -> i64 + 'static,
    ) -> Self {
        Self {
            bounds: Rect::default(),
            children: Vec::new(),
            base: WidgetBase::new()
                .with_h_anchor(HAnchor::STRETCH)
                .with_v_anchor(VAnchor::STRETCH),
            version: Box::new(version),
            built: None,
            build: Box::new(build),
            now_ms: Box::new(now_ms),
            pressed_ms: None,
        }
    }
}

impl Widget for Fitted {
    widget_common!("Fitted");
    fn layout(&mut self, available: Size) -> Size {
        let version = (self.version)(available);
        let pressed = self
            .pressed_ms
            .is_some_and(|at| (self.now_ms)() - at < LONGEST_TAP_MS);
        if self.built != Some(version) && pressed && !self.children.is_empty() {
            // Look again once the press is over.
            agg_gui::animation::request_draw();
        } else if self.built != Some(version) {
            self.children = vec![(self.build)(available)];
            self.built = Some(version);
        }
        if let Some(child) = self.children.first_mut() {
            child.layout(available);
            child.set_bounds(Rect::new(0.0, 0.0, available.width, available.height));
        }
        available
    }
    fn paint(&mut self, _ctx: &mut dyn DrawCtx) {}
    fn preview_event(&mut self, event: &Event) -> EventResult {
        match event {
            Event::MouseDown { .. } => self.pressed_ms = Some((self.now_ms)()),
            Event::MouseUp { .. } | Event::MouseCaptureLost => self.pressed_ms = None,
            _ => {}
        }
        EventResult::Ignored
    }
    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}
