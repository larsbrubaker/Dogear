//! The three book views share the player and its one chapter clock.
use super::{
    kit::{
        draw_text, fill_round, play_button, skip_button, tappable, text_button, Align, Cover,
        Painted, SeekBar, Style,
    },
    Ui,
};
use crate::{state::BookMode, theme};
use agg_gui::{DrawCtx, FlexColumn, FlexRow, HAnchor, Rect, Size, VAnchor, Widget};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub fn modes(ui: &Ui) -> Box<dyn Widget> {
    let mut row = FlexRow::new().with_h_anchor(HAnchor::STRETCH).with_gap(3.);
    for (mode, name, weight) in [
        (BookMode::Read, "Read", 0.77),
        (BookMode::Along, "Read along", 1.1),
        (BookMode::Listen, "Read to me", 1.13),
    ] {
        let state = ui.state.clone();
        let on = state.book_mode() == mode;
        let font = ui.fonts.bold.clone();
        let child = Painted::new(44., move |ctx, size| {
            fill_round(
                ctx,
                Rect::new(0., 0., size.width, size.height),
                22.,
                if on { theme::card_hi() } else { theme::card() },
            );
            let style = Style::new(&font, 13., if on { theme::accent() } else { theme::text() });
            draw_text(ctx, style, name, size.width / 2., 22., Align::Center);
        });
        row = row.add_flex(
            Box::new(tappable(child, 22., name, move || {
                state.set_book_mode(mode)
            })),
            weight,
        );
    }
    Box::new(row)
}

struct Line {
    start: f64,
    words: String,
    paragraph: bool,
}

// Keep the source offset of every line so resizing never changes the saved place.
fn typeset(ctx: &mut dyn DrawCtx, style: Style, text: &[String], width: f64) -> Vec<Line> {
    ctx.set_font(style.font.clone());
    ctx.set_font_size(style.size);
    let mut lines = Vec::new();
    for (i, passage) in text.iter().enumerate() {
        let mut offset = 0;
        for paragraph in passage.split_inclusive('\n') {
            let mut used = 0.;
            let mut start = offset;
            for word in paragraph.split_inclusive(' ') {
                let w = ctx.measure_text(word).map_or(0., |m| m.width);
                if used + w > width && start < offset {
                    lines.push(Line {
                        start: i as f64 + start as f64 / passage.len() as f64,
                        words: passage[start..offset].trim().into(),
                        paragraph: false,
                    });
                    start = offset;
                    used = 0.;
                }
                used += w;
                offset += word.len();
            }
            if !passage[start..offset].trim().is_empty() {
                lines.push(Line {
                    start: i as f64 + start as f64 / passage.len() as f64,
                    words: passage[start..offset].trim().into(),
                    paragraph: true,
                });
            }
        }
    }
    lines
}

pub fn page(ui: &Ui, size: Size, cover: Cover, mut column: FlexColumn) -> Box<dyn Widget> {
    let along = ui.state.book_mode() == BookMode::Along;
    let browse = super::book_edge::Browse::default();
    column = column.add(super::book_edge::header(ui, cover, browse.clone(), true));
    // Identical page breaks keep the same lines in view when the audio controls appear.
    let height = (size.height - 380.).max(110.);
    let font = ui.fonts.ui.clone();
    let state = ui.state.clone();
    let pt = state.text_size();
    let turns = Rc::new(Cell::new((None, None)));
    let next = turns.clone();
    let page_numbers = Rc::new(Cell::new((0, 0)));
    let numbers = page_numbers.clone();
    let lines = RefCell::new(Vec::new());
    let measured = Cell::new((0., None));
    let text = state.passages();
    let failed = text.as_ref().is_some_and(|v| v.is_empty());
    if failed {
        ui.reading.reset();
    }
    let reading = ui.reading.clone();
    reading.prepare(&state, size);
    let full = size.height;
    let silent = !along && !failed;
    let body = Painted::new(height, move |ctx, size| {
        let style = Style::new(&font, pt, theme::text());
        let preview = browse.borrow();
        let peek = preview.as_ref().filter(|p| !p.text.is_empty());
        let visible = peek.map(|p| &p.text).or(text.as_deref());
        let Some(text) = visible.filter(|v| !v.is_empty()) else {
            let message = if failed {
                "Text unavailable · Tap to retry"
            } else {
                "Loading text…"
            };
            draw_text(
                ctx,
                Style::new(&font, 15., theme::text_dim()),
                message,
                size.width / 2.,
                height / 2.,
                Align::Center,
            );
            return;
        };
        let side = if silent {
            super::reading_layout::inset(size.width)
        } else {
            0.
        };
        let width = size.width - 2. * side;
        let key = (width, peek.map(|p| p.section));
        if measured.replace(key) != key {
            lines.replace(typeset(ctx, style, text, width - 24.));
        }
        let lines = lines.borrow();
        let cursor = peek
            .and_then(|p| p.cursor)
            .unwrap_or_else(|| state.cursor(text));
        let current = lines
            .partition_point(|l| l.start <= cursor)
            .saturating_sub(1);
        let step = pt * 1.52;
        let rows = |h: f64| ((h - 10.) / step).floor().max(1.) as usize;
        let normal = rows(height);
        let expanded = rows(full - 24.);
        let count = if silent && reading.expanded.get() {
            expanded
        } else {
            normal
        };
        // Align page boundaries with the line that was at the top before the tap.
        let offset = if silent {
            reading.anchor.get() % count
        } else {
            0
        };
        let first = current.saturating_sub((current + count - offset) % count);
        let end = if current < offset {
            offset
        } else {
            first + count
        };
        if silent && peek.is_none() {
            reading.first.set(first);
        }
        // The footer only describes the page with controls visible.
        let leading = if silent {
            reading.anchor.get() % normal
        } else {
            0
        };
        let total = lines.len().saturating_sub(leading).div_ceil(normal) + usize::from(leading > 0);
        numbers.set((first.div_ceil(normal) + 1, total));
        next.set((
            (first > 0).then(|| lines[first.saturating_sub(count)].start),
            lines.get(end).map(|l| l.start),
        ));
        let fraction = if silent {
            ((size.height - height) / (full - height).max(1.)).clamp(0., 1.)
        } else {
            0.
        };
        let top = size.height - 5. - 12. * fraction;
        // At the start of a chapter the page before the anchor may be shorter.
        let visible_rows = |rows: usize| {
            if silent && current < reading.anchor.get() % rows {
                reading.anchor.get() % rows
            } else {
                rows
            }
        };
        let short = visible_rows(normal) as f64;
        let tall = visible_rows(expanded) as f64;
        let depth = step * (short + fraction * (tall - short));
        ctx.save();
        ctx.clip_rect(0., top - depth, size.width, depth);
        let dx = if silent && peek.is_none() {
            reading.slide.offset(state.now_ms())
        } else {
            0.
        };
        let neighbor = if dx < 0. {
            end
        } else {
            first.saturating_sub(count)
        };
        if (dx < 0. && end >= lines.len()) || (dx > 0. && first == 0) {
            let label = state
                .current()
                .and_then(|at| {
                    let library = state.library();
                    let show = library.show(&at.show)?;
                    let i = show.episodes.iter().position(|e| e.id == at.episode)?;
                    show.episodes
                        .get(if dx < 0. { i + 1 } else { i.checked_sub(1)? })
                        .map(|ep| ep.title.clone())
                })
                .unwrap_or_else(|| {
                    if dx < 0. {
                        "End of book".into()
                    } else {
                        "Beginning of book".into()
                    }
                });
            let label = super::kit::cut(ctx, style, &label, width);
            draw_text(
                ctx,
                style,
                &label,
                dx - dx.signum() * size.width + size.width / 2.,
                top - depth / 2.,
                Align::Center,
            );
        }
        for (start, x, limit) in [
            (first, dx, usize::MAX),
            (
                neighbor,
                dx - dx.signum() * size.width,
                if dx > 0. { first - neighbor } else { count },
            ),
        ] {
            if x.abs() >= size.width || limit == 0 {
                continue;
            }
            ctx.save();
            ctx.translate(x, 0.);
            for (n, line) in lines
                .iter()
                .skip(start)
                .take(limit)
                .take((depth / step).ceil() as usize)
                .enumerate()
            {
                let y = top - step * (n as f64 + 0.5);
                let active = (along || peek.is_some()) && start + n == current;
                if !active && start + n == current && cursor > 0. {
                    fill_round(
                        ctx,
                        Rect::new(side, y - step * 0.37, 3., step * 0.74),
                        1.5,
                        theme::accent(),
                    );
                }
                if active {
                    fill_round(
                        ctx,
                        Rect::new(3., y - step / 2., size.width - 6., step),
                        4.,
                        theme::accent().with_alpha(0.17),
                    );
                }
                let ink = if active {
                    theme::accent()
                } else {
                    theme::text()
                };
                let indent = if n > 0 && lines[start + n - 1].paragraph {
                    8.
                } else {
                    0.
                };
                draw_text(
                    ctx,
                    Style::new(&font, pt, ink),
                    &line.words,
                    side + 8. + indent,
                    y,
                    Align::Left,
                );
            }
            ctx.restore();
        }
        ctx.restore();
    });
    let gestures = turns.clone();
    let state_for_turn = ui.state.clone();
    let turn = Rc::new(move |forward: bool| {
        if state_for_turn.passages().is_none_or(|v| v.is_empty()) {
            return;
        }
        let (prev, next) = turns.get();
        if let Some(cursor) = if forward { next } else { prev } {
            state_for_turn.turn_page(cursor);
        } else {
            state_for_turn.adjacent_chapter(forward);
        }
    });
    let body: Box<dyn Widget> = if failed {
        let state = ui.state.clone();
        Box::new(tappable(body, 0., "Retry loading book", move || {
            state.retry_text()
        }))
    } else if along {
        Box::new(body)
    } else {
        Box::new(body.with_swipe(super::page_slide::Gesture {
            reading: ui.reading.clone(),
            state: ui.state.clone(),
            turns: gestures,
            pressed: None,
        }))
    };
    let state = &ui.state;
    let fonts = &ui.fonts;
    let page = if along {
        column = column.add(body).add(Box::new(SeekBar::new(state, fonts)));
        let row = FlexRow::new()
            .with_fit_width(true)
            .with_h_anchor(HAnchor::CENTER)
            .with_v_anchor(VAnchor::CENTER)
            .with_gap(25.)
            .add(Box::new(skip_button(state, fonts, 48., false)))
            .add(Box::new(play_button(state, fonts, 60.)))
            .add(Box::new(skip_button(state, fonts, 48., true)));
        ui.page("read-along", size.width, column.add(Box::new(row)))
    } else {
        let state = state.clone();
        let font = fonts.ui.clone();
        let footer = FlexColumn::new().add(Box::new(Painted::new(56., move |ctx, size| {
            let style = Style::new(&font, 13., theme::text_dim());
            if let Some((ch, book)) = state.book_line(state.position()) {
                let (page, total) = page_numbers.get();
                if total > 0 {
                    let room = size.width - super::kit::width(ctx, style, &book) - 10.;
                    super::playing::draw_chapter_progress(
                        ctx,
                        style,
                        &state,
                        &ch,
                        &format!("p. {page}/{total}"),
                        Rect::new(0., 28., room, 0.),
                    );
                } else {
                    draw_text(ctx, style, &ch, 0., 28., Align::Left);
                }
                draw_text(ctx, style, &book, size.width, 28., Align::Right);
            }
        })));
        let mut row = FlexRow::new().with_h_anchor(HAnchor::STRETCH).with_gap(5.);
        for (label, action, weight) in [
            ("‹ Prev", -1, 1.4),
            ("A−", -2, 0.85),
            ("A+", 2, 0.85),
            ("Next ›", 1, 1.4),
        ] {
            let state = ui.state.clone();
            let turn = turn.clone();
            row = row.add_flex(
                Box::new(text_button(fonts, label, false, move || {
                    if action == 2 || action == -2 {
                        state.resize_text(action);
                        return;
                    }
                    turn(action == 1);
                })),
                weight,
            );
        }
        super::reading_layout::build(ui, size, column, body, footer.add(Box::new(row)))
    };
    Box::new(
        FlexColumn::new()
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH)
            .with_background(theme::bg())
            .add_flex(page, 1.),
    )
}
