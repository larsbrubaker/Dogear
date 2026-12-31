//! The car view: what is playing, three large buttons, and the last few things you were in the
//! middle of. No typing, no small targets, nothing that moves.

use agg_gui::{FlexColumn, FlexRow, HAnchor, Insets, Rect, Size, VAnchor, Widget};

use super::kit::{
    cut, draw_text, play_button, skip_button, text_button, wrap, Align, Cover, Painted, SeekBar,
    Style,
};
use super::lists::keeping;
use super::rows::{episode_card, heading, note};
use super::Ui;
use crate::theme;

const PAD: f64 = 28.0;
/// The least height of a thing to switch to.
const ROW: f64 = 104.0;

fn margin(top: f64, bottom: f64) -> Insets {
    Insets {
        left: 0.0,
        right: 0.0,
        top,
        bottom,
    }
}

/// What is on and its controls, for a panel of this size.
fn player(ui: &Ui, size: Size) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let mut column = FlexColumn::new()
        .with_gap(0.0)
        .with_h_anchor(HAnchor::STRETCH);
    let library = state.library();
    let Some((show, episode)) = library.current.as_ref().and_then(|at| library.find(at)) else {
        return Box::new(column.add(note(fonts, "Pick something to play.")));
    };
    let big = (size.width / 3.8)
        .min(size.height * 0.27)
        .clamp(96.0, 220.0);
    let small = big * 0.82;
    // Cover beside the words, in what the bar and buttons leave.
    let head = (size.height - big - 56.0 * 1.6 - 60.0).clamp(110.0, 420.0);
    let (cover, title, s, f) = (
        Cover::of(show),
        episode.title.clone(),
        state.clone(),
        fonts.clone(),
    );
    column = column.add(Box::new(Painted::new(head, move |ctx, size| {
        let side = size.height.min(size.width * 0.46);
        let low = (size.height - side) / 2.0;
        cover.draw(ctx, &s, &f, Rect::new(0.0, low, side, side), theme::BG);
        let (x, room) = (side + 24.0, size.width - side - 24.0);
        let style = Style::new(&f.bold, 28.0, theme::TEXT);
        let lines = wrap(ctx, style, &title, room, 3);
        let mut y = size.height / 2.0 + lines.len() as f64 * 17.0;
        for line in &lines {
            draw_text(ctx, style, line, x, y, Align::Left);
            y -= 35.0;
        }
        let style = Style::new(&f.ui, 20.0, theme::TEXT_DIM);
        let second = s.readying().unwrap_or_else(|| cover.title.clone());
        let name = cut(ctx, style, &second, room);
        draw_text(ctx, style, &name, x, y, Align::Left);
    })));
    if let Some(words) = state.notice() {
        column = column.add(note(fonts, &words));
    }
    column = column.add(Box::new(
        FlexRow::new()
            .with_h_anchor(HAnchor::STRETCH)
            .with_margin(margin(20.0, 0.0))
            .add_flex(Box::new(SeekBar::new(state, fonts, 1.6)), 1.0),
    ));
    let buttons = FlexRow::new()
        .with_fit_width(true)
        .with_gap(big * 0.22)
        .with_h_anchor(HAnchor::CENTER)
        .with_margin(margin(16.0, 0.0))
        .add(Box::new(skip_button(state, fonts, small, false)))
        .add(Box::new(play_button(state, fonts, big)))
        .add(Box::new(skip_button(state, fonts, small, true)));
    Box::new(column.add(Box::new(buttons)))
}

/// The things to switch to, and the way out.
fn choices(ui: &Ui, height: f64) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let mut column = FlexColumn::new()
        .with_gap(0.0)
        .with_h_anchor(HAnchor::STRETCH);
    // The heading and the way out take the rest.
    let space = height - 58.0 - 56.0;
    let room = (space / (ROW + 8.0)).floor().max(1.0) as usize;
    let list = {
        let library = state.library();
        let mut list = library.in_progress();
        for at in library
            .queue
            .iter()
            .cloned()
            .chain(library.new_episodes(state.now_ms()))
        {
            if !list.contains(&at) {
                list.push(at);
            }
        }
        list.retain(|at| library.current.as_ref() != Some(at));
        list
    };
    if !list.is_empty() {
        column = column.add(heading(fonts, "Switch to"));
    } else if library_is_empty(ui) {
        column = column.add(note(
            fonts,
            "Add shows on your phone or computer, or leave the car view to add them here.",
        ));
        column = keeping(ui, column);
    }
    let row = (space / list.len().clamp(1, room) as f64 - 8.0).clamp(ROW, 140.0);
    for at in list.iter().take(room) {
        if let Some(row) = episode_card(ui, at, true, row) {
            column = column.add(row);
        }
    }
    let s = state.clone();
    let leave = text_button(fonts, "Leave car view", false, move || {
        s.set_car_view(false)
    });
    Box::new(column.add(Box::new(leave.with_margin(margin(8.0, 0.0)))))
}

fn library_is_empty(ui: &Ui) -> bool {
    ui.state.library().shows.is_empty()
}

pub fn build(ui: &Ui, size: Size) -> Box<dyn Widget> {
    let inner = Size::new(size.width - PAD * 2.0, size.height - PAD * 2.0);
    let wide = size.width > size.height * 1.05;
    let page = |child: Box<dyn Widget>| {
        FlexColumn::new()
            .with_gap(0.0)
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH)
            .with_background(theme::BG)
            .with_inner_padding(Insets {
                left: PAD,
                right: PAD,
                top: PAD,
                bottom: PAD,
            })
            .add(child)
    };
    if wide {
        let left = Size::new(inner.width * 0.58, inner.height);
        let list = Painted::new(1.0, |_, _| {}).with_width(PAD);
        let row = FlexRow::new()
            .with_gap(0.0)
            .with_h_anchor(HAnchor::STRETCH)
            .add_flex(
                Box::new(
                    FlexColumn::new()
                        .with_gap(0.0)
                        .with_v_anchor(VAnchor::TOP)
                        .add(player(ui, left)),
                ),
                0.58,
            )
            .add(Box::new(list))
            .add_flex(
                Box::new(
                    FlexColumn::new()
                        .with_gap(0.0)
                        .with_v_anchor(VAnchor::TOP)
                        .add(choices(ui, inner.height)),
                ),
                0.42,
            );
        Box::new(page(Box::new(row)))
    } else {
        let top = Size::new(inner.width, inner.height * 0.55);
        Box::new(page(player(ui, top)).add(choices(ui, inner.height * 0.42)))
    }
}
