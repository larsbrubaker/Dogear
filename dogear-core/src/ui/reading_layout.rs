//! Slide the controls beyond the viewport while keeping the text width fixed.
use super::Ui;
use crate::{model::EpisodeRef, state::AppState};
use agg_gui::{
    animation::request_layout, DrawCtx, Event, EventResult, FlexColumn, HAnchor, Rect, ScrollView,
    Size, Widget, WidgetBase,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
pub(super) struct Reading {
    pub pages: super::reader::Pages,
    pub slide: super::page_slide::Slide,
    pub expanded: Cell<bool>,
    start: Cell<i64>,
    from: Cell<f64>,
    pub first: Cell<usize>,
    pub anchor: Cell<usize>,
    layout_key: RefCell<Option<(EpisodeRef, Size, f64, crate::state::BookMode)>>,
}

impl Reading {
    pub fn prepare(&self, state: &AppState, size: Size) {
        let key = state
            .current()
            .map(|at| (at, size, state.text_size(), state.book_mode()));
        if *self.layout_key.borrow() != key {
            if state.book_mode() != crate::state::BookMode::Read {
                self.reset();
            }
            self.slide.drag(0.);
            self.anchor.set(0);
            self.first.set(0);
            self.layout_key.replace(key);
        }
    }

    pub fn reset(&self) {
        self.slide.drag(0.);
        self.pages.clear();
        self.expanded.set(false);
        self.from.set(0.);
        self.anchor.set(0);
        self.first.set(0);
    }

    fn progress(&self, now: i64) -> f64 {
        let elapsed = (now - self.start.get()).max(0) as f64 / 350.;
        (self.from.get()
            + if self.expanded.get() {
                elapsed
            } else {
                -elapsed
            })
        .clamp(0., 1.)
    }

    pub fn toggle(&self, now: i64) {
        self.from.set(self.progress(now));
        self.start.set(now);
        self.expanded.set(!self.expanded.get());
        self.anchor.set(self.first.get());
        request_layout();
    }
}

struct Page {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    state: AppState,
    reading: Rc<Reading>,
    viewport: Size,
}

pub(super) fn inset(width: f64) -> f64 {
    ((width - super::CONTENT_WIDTH) / 2.).max(16.)
}

pub(super) fn build(
    ui: &Ui,
    viewport: Size,
    header: FlexColumn,
    body: Box<dyn Widget>,
    footer: FlexColumn,
) -> Box<dyn Widget> {
    let controls = |c: FlexColumn| -> Box<dyn Widget> {
        Box::new(c.with_gap(0.).with_h_anchor(HAnchor::STRETCH))
    };
    let page = Box::new(Page {
        bounds: Rect::default(),
        children: vec![controls(header), body, controls(footer)],
        base: WidgetBase::new().with_h_anchor(HAnchor::STRETCH),
        state: ui.state.clone(),
        reading: ui.reading.clone(),
        viewport,
    });
    if viewport.height < 490. {
        Box::new(ScrollView::new(page).horizontal(false))
    } else {
        page
    }
}

fn ease(t: f64) -> f64 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

impl Widget for Page {
    crate::widget_common!("ReadingPage");
    fn layout(&mut self, available: Size) -> Size {
        self.reading.slide.tick(&self.state);
        let t = self.reading.progress(self.state.now_ms());
        if t != f64::from(self.reading.expanded.get()) {
            request_layout();
        }
        // Move the first line up first, then uncover the last lines as the footer leaves.
        let top = 1. - ease(t / 0.72);
        let bottom = 1. - ease((t - 0.35) / 0.65);
        let w = available.width;
        let h = self.viewport.height + (490. - self.viewport.height).max(0.) * top;
        let side = inset(w);
        let inner = w - 2. * side;
        let mut place = |i: usize, rect: Rect| {
            self.children[i].layout(Size::new(rect.width, rect.height));
            self.children[i].set_bounds(rect);
        };
        let upper = h - 222. * top;
        let lower = 158. * bottom;
        place(0, Rect::new(side, upper, inner, 202.));
        place(1, Rect::new(0., lower, w, upper - lower));
        let footer = if self.state.book_mode() == crate::state::BookMode::Along {
            116.
        } else {
            104.
        };
        place(2, Rect::new(side, lower - footer, inner, footer));
        Size::new(w, h)
    }
    fn paint(&mut self, _ctx: &mut dyn DrawCtx) {}
    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}
