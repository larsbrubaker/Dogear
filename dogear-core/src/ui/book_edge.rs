//! A strip of page edges. The chapter cuts and the reader's ribbon use the same scale as
//! hit testing. Dragging borrows the reader's page for a preview without touching playback.
use super::kit::{cut, draw_text, fill_round, tappable, Align, Cover, Painted, Style};
use super::playing::draw_voice_download;
use super::Ui;
use crate::{state::BookMap, theme, AppState, Screen};
use agg_gui::{
    AccessExt, Color, DrawCtx, Event, EventResult, FlexColumn, FlexRow, HAnchor, MouseButton, Rect,
    Size, VAnchor, Widget, WidgetBase,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
pub struct Preview {
    pub section: usize,
    pub fraction: f64,
    pub cursor: Option<f64>,
    pub text: Vec<String>,
}
pub type Browse = Rc<RefCell<Option<Preview>>>;

pub fn header(ui: &Ui, cover: Cover, browse: Browse, thumbnail: bool) -> Box<dyn Widget> {
    let mut row = FlexRow::new().with_h_anchor(HAnchor::STRETCH).with_gap(12.);
    if thumbnail {
        let (state, fonts, c) = (ui.state.clone(), ui.fonts.clone(), cover.clone());
        let art = Painted::new(102., move |ctx, _| {
            c.draw(
                ctx,
                &state,
                &fonts,
                Rect::new(0., 12., 78., 78.),
                theme::bg(),
            );
        })
        .with_width(78.);
        let state = ui.state.clone();
        row = row.add(Box::new(tappable(
            art,
            8.,
            "Enlarge book cover",
            move || state.open(Screen::Cover),
        )));
    }
    let state = ui.state.clone();
    let at = state.current().unwrap();
    let title = state.library().find(&at).unwrap().1.title.clone();
    let map = state.book_map().map(Rc::new);
    let font = ui.fonts.clone();
    let preview = browse.clone();
    let chapters = map.clone();
    let words = Painted::new(51., move |ctx, size| {
        let held = preview.borrow();
        let (heading, subtitle) = if let (Some(p), Some(m)) = (held.as_ref(), &chapters) {
            let s = &m.sections[p.section];
            (
                &s.title,
                format!(
                    "Ch. {} of {}  ·  {:.0}% of book",
                    p.section + 1,
                    m.sections.len(),
                    p.fraction * 100.
                ),
            )
        } else {
            (
                &title,
                state
                    .readying()
                    .or_else(|| state.notice())
                    .unwrap_or_else(|| cover.title.clone()),
            )
        };
        let style = Style::new(&font.bold, 16., theme::text());
        let label = cut(ctx, style, heading, size.width);
        draw_text(ctx, style, &label, 0., 29., Align::Left);
        let style = Style::new(
            &font.ui,
            13.,
            if held.is_some() {
                theme::accent()
            } else {
                theme::text_dim()
            },
        );
        if held.is_none() && draw_voice_download(ctx, &state, style, 0., 9., size.width) {
            return;
        }
        let label = cut(ctx, style, &subtitle, size.width);
        draw_text(ctx, style, &label, 0., 9., Align::Left);
    });
    let state = ui.state.clone();
    let mut info = FlexColumn::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_gap(0.)
        .add(Box::new(tappable(
            words,
            0.,
            "Chapters and voice",
            move || state.open(Screen::Show(at.show.clone())),
        )));
    if let Some(map) = map {
        info = info.add(Box::new(
            Edge {
                base: WidgetBase::new().with_h_anchor(HAnchor::STRETCH),
                children: Vec::new(),
                bounds: Rect::default(),
                state: ui.state.clone(),
                map,
                browse,
                dragging: false,
            }
            .with_access_name("Seek through the whole book"),
        ));
    }
    Box::new(row.add_flex(Box::new(info), 1.))
}

pub fn cover_page(ui: &Ui, size: Size) -> Box<dyn Widget> {
    let state = ui.state.clone();
    let lib = state.library();
    let Some((show, _)) = lib.current.as_ref().and_then(|a| lib.find(a)) else {
        return super::lists::home(ui, size.width);
    };
    let cover = Cover::of(show);
    let fonts = ui.fonts.clone();
    let now = state.clone();
    let art = Painted::new((size.height - 108.).max(200.), move |ctx, size| {
        let side = size.width.min(size.height - 88.).min(600.);
        let x = (size.width - side) / 2.;
        let y = (size.height - side) / 2. + 32.;
        cover.draw(ctx, &now, &fonts, Rect::new(x, y, side, side), theme::bg());
        for (words, style, offset) in [
            (
                &cover.title,
                Style::new(&fonts.bold, 20., theme::text()),
                29.,
            ),
            (
                &cover.author,
                Style::new(&fonts.ui, 16., theme::text_dim()),
                56.,
            ),
        ] {
            let words = cut(ctx, style, words, size.width);
            draw_text(
                ctx,
                style,
                &words,
                size.width / 2.,
                y - offset,
                Align::Center,
            );
        }
    });
    let back = ui.state.clone();
    let column = FlexColumn::new()
        .add(super::lists::back(ui))
        .add(Box::new(tappable(art, 0., "Return to book", move || {
            back.back()
        })));
    Box::new(
        FlexColumn::new()
            .with_background(theme::bg())
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH)
            .add_flex(ui.page("cover", size.width, column), 1.),
    )
}

struct Edge {
    base: WidgetBase,
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    state: AppState,
    map: Rc<BookMap>,
    browse: Browse,
    dragging: bool,
}

const INSET: f64 = 6.;
impl Edge {
    fn preview(&self, x: f64) {
        let fraction = ((x - INSET) / (self.bounds.width - 2. * INSET).max(1.)).clamp(0., 1.);
        let (section, within) = self.map.locate(fraction);
        let mut browse = self.browse.borrow_mut();
        if browse.as_ref().is_none_or(|p| p.section != section) {
            let text = self
                .map
                .text_id
                .as_ref()
                .map(|book| {
                    self.state
                        .preview_text(book, &self.map.sections[section].at.episode)
                })
                .unwrap_or_default();
            *browse = Some(Preview {
                section,
                text,
                ..Preview::default()
            });
        }
        let p = browse.as_mut().unwrap();
        p.fraction = fraction;
        p.cursor = (!p.text.is_empty()).then(|| AppState::cursor_at(&p.text, within));
    }
}

impl Widget for Edge {
    crate::widget_common!("BookEdge");
    fn layout(&mut self, available: Size) -> Size {
        Size::new(available.width, 51.)
    }
    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let w = (self.bounds.width - 2. * INSET).max(1.);
        let current = self
            .map
            .progress(self.state.position(), self.state.duration());
        let browse = self.browse.borrow();
        let part = browse.as_ref().map_or(current, |p| p.fraction);
        let x = INSET + w * part;
        let dark = ctx.visuals().is_dark();
        let paper = if dark {
            Color::from_rgb8(114, 111, 103)
        } else {
            Color::from_rgb8(223, 214, 195)
        };
        let ink = Color::from_rgb8(65, 42, 15);
        // A binding beneath the page block, fine leaves, deeper cuts between chapters.
        fill_round(
            ctx,
            Rect::new(INSET - 2., 13., w + 4., 18.),
            3.,
            theme::accent(),
        );
        fill_round(ctx, Rect::new(INSET, 16., w, 16.), 1., paper);
        fill_round(ctx, Rect::new(INSET, 16., x - INSET, 16.), 1., theme::GOLD);
        // Batch all the page edges in two paths instead of issuing two
        // separate fills per leaf on every frame of a swipe.
        for (offset, color) in [
            (0., ink.with_alpha(0.22)),
            (1., Color::white().with_alpha(0.29)),
        ] {
            ctx.set_fill_color(color);
            ctx.begin_path();
            for i in 1..(w / 3.) as usize {
                let u = INSET + 3. * i as f64;
                let h = 10. + ((i * 7) % 6) as f64;
                ctx.rect(u + offset, 16. + offset, 0.8, h - offset);
            }
            ctx.fill();
        }
        let mut last = INSET;
        for section in self.map.sections.iter().skip(1) {
            let u = INSET + section.start * w;
            if u - last > 5. {
                fill_round(ctx, Rect::new(u - 0.8, 16., 1.6, 16.), 0., theme::bg());
                last = u;
            }
        }
        if browse.is_some() {
            fill_round(
                ctx,
                Rect::new(INSET + w * current - 1., 10., 2., 28.),
                1.,
                theme::text(),
            );
        }
        // The bookmark projects past the leaves, with a V cut at the free end.
        for (r, dy, color) in [
            (6., 0., theme::bg()),
            (
                4.5,
                2.,
                if dark {
                    Color::from_rgb8(255, 130, 99)
                } else {
                    Color::from_rgb8(169, 48, 29)
                },
            ),
        ] {
            ctx.set_fill_color(color);
            ctx.begin_path();
            ctx.move_to(x - r, 38. - dy);
            ctx.line_to(x + r, 38. - dy);
            ctx.line_to(x + r, 6. + dy);
            ctx.line_to(x, 11. + dy);
            ctx.line_to(x - r, 6. + dy);
            ctx.close_path();
            ctx.fill();
        }
    }
    fn on_event(&mut self, event: &Event) -> EventResult {
        match event {
            Event::MouseDown { button, pos, .. }
                if (*button == MouseButton::Left
                    || (*button == MouseButton::Middle
                        && agg_gui::touch_pan_travel().is_some())) =>
            {
                self.dragging = true;
                self.preview(pos.x);
            }
            Event::MouseMove { pos } if self.dragging => {
                if (-36. ..=self.bounds.height + 36.).contains(&pos.y) {
                    self.preview(pos.x);
                } else {
                    self.browse.take();
                }
            }
            Event::MouseUp {
                button: MouseButton::Left | MouseButton::Middle,
                pos,
                ..
            } if self.dragging => {
                self.dragging = false;
                if (-36. ..=self.bounds.height + 36.).contains(&pos.y) {
                    self.preview(pos.x);
                    if let Some(p) = self.browse.take() {
                        self.state.choose_in_book(&self.map, p.fraction, p.cursor);
                    }
                } else {
                    self.browse.take();
                }
            }
            Event::MouseCaptureLost => {
                self.dragging = false;
                self.browse.take();
            }
            _ => return EventResult::Ignored,
        }
        agg_gui::animation::request_draw();
        EventResult::Consumed
    }
}
