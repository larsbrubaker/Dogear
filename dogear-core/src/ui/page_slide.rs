//! The finger moves both sheets. On release the saved page changes once,
//! and the incoming sheet finishes the remaining distance from that point.
use super::reading_layout::Reading;
use crate::AppState;
use agg_gui::{animation::request_draw, Event, EventResult, MouseButton};
use std::{cell::Cell, rc::Rc};

pub(super) type Turns = Rc<Cell<(Option<f64>, Option<f64>)>>;

#[derive(Default)]
pub(super) struct Slide {
    x: Cell<f64>,
    start: Cell<Option<i64>>,
    chapter: Cell<Option<f64>>,
}

impl Slide {
    pub fn drag(&self, x: f64) {
        self.chapter.set(None);
        self.start.set(None);
        self.x.set(x);
        request_draw();
    }
    fn settle(&self, x: f64, now: i64) {
        self.x.set(x);
        self.start.set(Some(now));
        request_draw();
    }
    // The adjacent chapter needs a separate text load. Slide the current
    // page out first, then ask for that chapter exactly once.
    pub fn tick(&self, state: &AppState) {
        if let Some(target) = self.chapter.get() {
            if self.offset(state.now_ms()) == target {
                self.chapter.set(None);
                state.adjacent_chapter(target < 0.);
                self.drag(0.);
            }
            agg_gui::animation::request_layout();
        }
    }
    pub fn offset(&self, now: i64) -> f64 {
        let Some(start) = self.start.get() else {
            return self.x.get();
        };
        let t = ((now - start) as f64 / 220.).clamp(0., 1.);
        if t < 1. {
            request_draw();
        }
        let target = self.chapter.get().unwrap_or(0.);
        target + (self.x.get() - target) * (1. - t).powi(3)
    }
}

pub(super) struct Gesture {
    pub reading: Rc<Reading>,
    pub state: AppState,
    pub turns: Turns,
    pub pressed: Option<(f64, f64)>,
}

impl Gesture {
    pub fn handle(&mut self, event: &Event, width: f64) -> EventResult {
        let slide = &self.reading.slide;
        let now = self.state.now_ms();
        if slide.chapter.get().is_some() {
            return EventResult::Consumed;
        }
        match event {
            // AGG promotes touch to a middle-button pan after the tap threshold.
            Event::MouseDown { button, pos, .. }
                if *button == MouseButton::Left
                    || (*button == MouseButton::Middle
                        && agg_gui::touch_pan_travel().is_some()) =>
            {
                self.pressed = Some((pos.x, pos.y));
                slide.drag(0.);
            }
            Event::MouseMove { pos } => {
                let Some((x, y)) = self.pressed else {
                    return EventResult::Ignored;
                };
                let dx = pos.x - x;
                slide.drag(if dx.abs() > (pos.y - y).abs() * 1.5 {
                    dx.clamp(-width, width)
                } else {
                    0.
                });
            }
            Event::MouseUp {
                button: button @ (MouseButton::Left | MouseButton::Middle),
                pos,
                ..
            } => {
                let Some((x, y)) = self.pressed.take() else {
                    return EventResult::Ignored;
                };
                let dx = pos.x - x;
                let edge = width / 4.;
                let swipe = dx.abs() > 44. && dx.abs() > (pos.y - y).abs() * 1.5;
                let tap = self.state.book_mode() == crate::state::BookMode::Read
                    && *button == MouseButton::Left
                    && dx.hypot(pos.y - y) <= 10.;
                let direction = if swipe {
                    Some(dx < 0.)
                } else if tap && x < edge && pos.x < edge {
                    Some(false)
                } else if tap && x > 3. * edge && pos.x > 3. * edge {
                    Some(true)
                } else {
                    None
                };
                if let Some(forward) = direction {
                    let (prev, next) = self.turns.get();
                    let distance = if forward { width } else { -width };
                    let dx = if swipe { dx.clamp(-width, width) } else { 0. };
                    if let Some(cursor) = if forward { next } else { prev } {
                        self.state.turn_page(cursor);
                        slide.settle(distance + dx, now);
                    } else if self.state.passages().is_some_and(|text| !text.is_empty()) {
                        slide.chapter.set(Some(-distance));
                        slide.settle(dx, now);
                        agg_gui::animation::request_layout();
                    }
                } else {
                    slide.settle(slide.offset(now), now);
                    if tap && (edge..=3. * edge).contains(&x) && (edge..=3. * edge).contains(&pos.x)
                    {
                        self.reading.toggle(now);
                    }
                }
            }
            Event::MouseCaptureLost => {
                self.pressed = None;
                slide.settle(slide.offset(now), now);
            }
            _ => return EventResult::Ignored,
        }
        EventResult::Consumed
    }
}
