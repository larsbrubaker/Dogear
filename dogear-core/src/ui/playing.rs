//! The full player, and the bar and tabs under the other screens.

use std::sync::Arc;

use crate::AppState;
use agg_gui::{DrawCtx, FlexColumn, FlexRow, HAnchor, Insets, Rect, Size, VAnchor, Widget};

use super::kit::{
    cut, draw_bar, draw_dog, draw_text, fill_round, icon_button, play_button, skip_button,
    tappable, text_button, width, wrap, Align, Cover, Painted, SeekBar, Style,
};
use super::lists::top;
use super::rows::{episode_row, heading, note, Buttons};
use super::Ui;
use crate::fonts::fa;
use crate::model::Kind;
use crate::state::{Screen, Sleep};
use crate::theme;

fn margin(top: f64, bottom: f64) -> Insets {
    Insets {
        left: 0.0,
        right: 0.0,
        top,
        bottom,
    }
}

/// Temporarily replace the subtitle without moving the chapter or book scrubber.
pub(super) fn draw_voice_download(
    ctx: &mut dyn DrawCtx,
    state: &AppState,
    style: Style,
    x: f64,
    y: f64,
    room: f64,
) -> bool {
    let Some(percent) = state.voice_download_percent() else {
        return false;
    };
    let percent_width = width(ctx, style, "100%");
    let label = if room >= 229. {
        "Downloading voice"
    } else {
        "Voice"
    };
    let left = width(ctx, style, label) + 9.;
    if room < left + percent_width + 35. {
        return false;
    }
    draw_text(ctx, style, label, x, y, Align::Left);
    let bar = Rect::new(x + left, y - 3., room - left - percent_width - 8., 6.);
    draw_bar(ctx, bar, percent as f64 / 100.);
    draw_text(
        ctx,
        Style::new(style.font, style.size, theme::accent()),
        &format!("{percent}%"),
        x + room,
        y,
        Align::Right,
    );
    true
}

/// The tabs along the bottom.
pub fn tabs(ui: &Ui) -> Box<dyn Widget> {
    let mut row = FlexRow::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_gap(0.0)
        .with_background(theme::card());
    let on = ui.state.tab();
    for (to, icon, name) in [
        (Screen::Home, fa::BOOKMARK, "Continue"),
        (Screen::Library, fa::BOOKS, "Library"),
        (Screen::Add, fa::PLUS, "Add"),
    ] {
        let color = if on == to {
            theme::accent()
        } else {
            theme::text_dim()
        };
        let (font, bold, s) = (
            Arc::clone(&ui.fonts.ui),
            Arc::clone(&ui.fonts.bold),
            ui.state.clone(),
        );
        let tab = Painted::new(62.0, move |ctx, size| {
            let x = size.width / 2.0;
            draw_text(
                ctx,
                Style::new(&font, 20.0, color),
                &icon.to_string(),
                x,
                size.height * 0.64,
                Align::Center,
            );
            draw_text(
                ctx,
                Style::new(&bold, 11.5, color),
                name,
                x,
                size.height * 0.25,
                Align::Center,
            );
        });
        row = row.add_flex(
            Box::new(tappable(tab, 0.0, name, move || match &to {
                Screen::Home => s.open_continue(),
                to => s.open_tab(to.clone()),
            })),
            1.0,
        );
    }
    Box::new(row)
}

/// Reserve the full percentage width, so proportional digits never shift the separator.
pub(super) fn draw_chapter_progress(
    ctx: &mut dyn DrawCtx,
    style: Style,
    state: &AppState,
    chapter: &str,
    suffix: &str,
    line: Rect,
) {
    let pct = (100. * state.position() / state.duration().max(1.)).clamp(0., 100.);
    let offset = width(ctx, style, &format!("{chapter} · 100%")) + 8.;
    let label = cut(ctx, style, &format!("{chapter} · {pct:.0}%"), line.width);
    draw_text(ctx, style, &label, line.x, line.y, Align::Left);
    if line.width > offset + 16. {
        let text = cut(ctx, style, &format!("·  {suffix}"), line.width - offset);
        draw_text(ctx, style, &text, line.x + offset, line.y, Align::Left);
    }
}

/// What the player holds, above the tabs; tap it for the full player.
pub fn bar(ui: &Ui) -> Option<Box<dyn Widget>> {
    let at = ui.state.current()?;
    let library = ui.state.library();
    let (show, episode) = library.find(&at)?;
    let (cover, title) = (Cover::of(show), episode.title.clone());
    let (state, fonts) = (ui.state.clone(), ui.fonts.clone());
    let name = format!("Now playing: {title}");
    let words = Painted::new(68.0, move |ctx, size| {
        cover.draw(
            ctx,
            &state,
            &fonts,
            Rect::new(12.0, 11.0, 46.0, 46.0),
            theme::card(),
        );
        let (x, room) = (70.0, size.width - 76.0);
        let style = Style::new(&fonts.bold, 14.5, theme::text());
        let text = cut(ctx, style, &title, room);
        draw_text(ctx, style, &text, x, 43.0, Align::Left);
        let style = Style::new(&fonts.ui, 12.5, theme::text_dim());
        if draw_voice_download(ctx, &state, style, x, 23., room) {
            return;
        }
        let second = if let Some(status) = state.readying() {
            status
        } else if let Some((ch, book)) = state.book_line(state.position()) {
            draw_chapter_progress(ctx, style, &state, &ch, &book, Rect::new(x, 23., room, 0.));
            return;
        } else {
            cover.title.clone()
        };
        let text = cut(ctx, style, &second, room);
        draw_text(ctx, style, &text, x, 23.0, Align::Left);
    });
    let s = ui.state.clone();
    let words = tappable(words, 0.0, &name, move || s.open(Screen::Playing));
    let s = ui.state.clone();
    let line = Painted::new(3.0, move |ctx, size| {
        let secs = s.duration();
        let part = if secs > 0.0 { s.position() / secs } else { 0.0 };
        draw_bar(ctx, Rect::new(0.0, 0.0, size.width, size.height), part);
    });
    let button = play_button(&ui.state, &ui.fonts, 46.0).with_margin(Insets {
        left: 6.0,
        right: 12.0,
        top: 0.0,
        bottom: 0.0,
    });
    let row = FlexRow::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_gap(0.0)
        .with_background(theme::card())
        .add_flex(Box::new(words), 1.0)
        .add(Box::new(button));
    Some(Box::new(
        FlexColumn::new()
            .with_gap(0.0)
            .with_h_anchor(HAnchor::STRETCH)
            .add(Box::new(line))
            .add(Box::new(row)),
    ))
}

/// A pill whose words are read at each paint.
fn pill(
    ui: &Ui,
    width: f64,
    words: impl Fn() -> (String, bool) + 'static,
    name: &str,
    on_click: impl FnMut() + 'static,
) -> Box<dyn Widget> {
    let font = Arc::clone(&ui.fonts.bold);
    let child = Painted::new(44.0, move |ctx, size| {
        let (words, on) = words();
        fill_round(
            ctx,
            Rect::new(0.0, 0.0, size.width, size.height),
            22.0,
            theme::card(),
        );
        let style = Style::new(
            &font,
            14.0,
            if on { theme::accent() } else { theme::text() },
        );
        draw_text(
            ctx,
            style,
            &words,
            size.width / 2.0,
            size.height / 2.0,
            Align::Center,
        );
    })
    .with_width(width);
    Box::new(tappable(child, 22.0, name, on_click))
}

/// Slower, the speed, faster.
pub fn speed_controls(ui: &Ui) -> FlexRow {
    let step = |by: f64, icon: char, name: &str| {
        let s = ui.state.clone();
        Box::new(icon_button(
            &ui.fonts,
            44.0,
            Some(theme::card()),
            move || (icon, theme::text()),
            name,
            move || s.set_speed(s.speed() + by),
        ))
    };
    let (now, tap) = (ui.state.clone(), ui.state.clone());
    let words = move || (format!("{}\u{d7}", now.speed()), now.speed() != 1.0);
    FlexRow::new()
        .with_fit_width(true)
        .with_h_anchor(HAnchor::CENTER)
        .with_v_anchor(VAnchor::CENTER)
        .add(step(-0.1, fa::MINUS, "Slower"))
        .add(pill(ui, 68.0, words, "Normal speed", move || {
            tap.set_speed(1.0)
        }))
        .add(step(0.1, fa::PLUS, "Faster"))
}

/// The full player: what is on, where you are in it, and what comes after.
pub fn build(ui: &Ui, size: Size) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let mut column = FlexColumn::new().add(top(ui, fa::CHEVRON_DOWN, "Close the player"));
    let library = state.library();
    let Some((at, (show, episode))) = library
        .current
        .as_ref()
        .and_then(|at| Some((at, library.find(at)?)))
    else {
        return ui.page(
            "playing",
            size.width,
            column.add(note(fonts, "Nothing is playing.")),
        );
    };

    let narrated = show.read_aloud().is_some();
    if narrated {
        column = column.add(super::reader::modes(ui));
        if state.book_mode() != crate::state::BookMode::Listen {
            return super::reader::page(ui, size, Cover::of(show), column);
        }
    }
    let edge = show.kind == Kind::Book && state.book_map().is_some();
    // Reserve the extra header height for the page edges and the mode buttons.
    let controls = 560. + if narrated { 44. } else { 0. } + if edge { 16. } else { 0. };
    let side = (size.width - 96.0)
        .min(size.height - controls)
        .clamp(104.0, 380.0);
    let (cover, s, f) = (Cover::of(show), state.clone(), fonts.clone());
    let art = Painted::new(side, move |ctx, size| {
        cover.draw(
            ctx,
            &s,
            &f,
            Rect::new(0.0, 0.0, size.width, size.height),
            theme::bg(),
        );
        if s.readying().is_some() {
            // Something to look at while there is nothing to hear.
            let side = size.width * 0.62;
            draw_dog(ctx, &s, size.width - side * 0.86, -side * 0.12, side);
        }
    });
    let (s, to) = (state.clone(), at.show.clone());
    column = column.add(Box::new(tappable(
        art.with_width(side).with_margin(margin(8.0, 18.0)),
        0.0,
        &format!("Open {}", show.title),
        move || s.open(Screen::Show(to.clone())),
    )));

    if edge {
        column = column.add(super::book_edge::header(
            ui,
            Cover::of(show),
            Default::default(),
            false,
        ));
    } else {
        let (title, name, f, now) = (
            episode.title.clone(),
            match state.playing_list() {
                Some(list) => format!("{list} \u{b7} {}", show.title),
                None => show.title.clone(),
            },
            fonts.clone(),
            state.clone(),
        );
        let title = Painted::new(76.0, move |ctx, size| {
            let style = Style::new(&f.bold, 20.0, theme::text());
            let lines = wrap(ctx, style, &title, size.width, 2);
            let mut y = 62.0;
            for line in &lines {
                draw_text(ctx, style, line, size.width / 2.0, y, Align::Center);
                y -= 25.0;
            }
            let style = Style::new(&f.ui, 14.0, theme::text_dim());
            let room = size.width.min(340.);
            if draw_voice_download(ctx, &now, style, (size.width - room) / 2., y, room) {
                return;
            }
            let name = now.readying().unwrap_or_else(|| name.clone());
            let name = cut(ctx, style, &name, size.width);
            draw_text(ctx, style, &name, size.width / 2.0, y, Align::Center);
        })
        .with_margin(margin(0.0, 10.0));
        if show.kind == Kind::Podcast {
            let (s, target) = (state.clone(), at.clone());
            column = column.add(Box::new(tappable(
                title,
                0.,
                "Episode details",
                move || s.open(Screen::Details(target.clone())),
            )));
        } else {
            column = column.add(Box::new(title));
        }
    }
    if let Some(words) = state.notice() {
        column = column.add(note(fonts, &words));
    }
    column = column.add(Box::new(SeekBar::new(state, fonts).with_pages()));

    let buttons = FlexRow::new()
        .with_fit_width(true)
        .with_gap(26.0)
        .with_h_anchor(HAnchor::CENTER)
        .with_margin(margin(10.0, 18.0))
        .add(Box::new(skip_button(state, fonts, 64.0, false)))
        .add(Box::new(play_button(state, fonts, 84.0)))
        .add(Box::new(skip_button(state, fonts, 64.0, true)));
    column = column.add(Box::new(buttons));

    let (now, tap) = (state.clone(), state.clone());
    let sleep = move || match now.sleep() {
        Sleep::Off => (format!("{}  Sleep", fa::MOON), false),
        Sleep::At { at_ms, .. } => {
            let left = (at_ms - now.now_ms()).max(0) as f64 / 1000.0;
            (
                format!("{}  {}", fa::MOON, crate::dates::length(left)),
                true,
            )
        }
        Sleep::EndOfEpisode => (format!("{}  At end", fa::MOON), true),
    };
    let extras = FlexRow::new()
        .with_fit_width(true)
        .with_gap(18.0)
        .with_h_anchor(HAnchor::CENTER)
        .add(Box::new(speed_controls(ui)))
        .add(pill(ui, 112.0, sleep, "Sleep timer", move || {
            tap.next_sleep()
        }));
    column = column.add(Box::new(extras));
    if show.kind == Kind::Podcast {
        let (s, target) = (state.clone(), at.clone());
        let details = text_button(fonts, "Episode details", false, move || {
            s.open(Screen::Details(target.clone()))
        });
        column = column.add(Box::new(details.with_margin(margin(14., 0.))));
    }
    let words = match show.kind {
        Kind::Book if show.read_aloud().is_some() => "Chapters and voice",
        Kind::Book => "All chapters",
        Kind::Podcast => "All episodes",
        Kind::Album => "All tracks",
    };
    let (s, to) = (state.clone(), at.show.clone());
    let words = format!("{}   {words}", fa::LIST);
    let all = text_button(fonts, &words, false, move || {
        s.open(Screen::Show(to.clone()))
    });
    column = column.add(Box::new(all.with_margin(margin(18.0, 0.0))));

    // The queue, or else what will follow by itself.
    let mut next = library.queue.clone();
    if next.is_empty() {
        next.extend(library.after(at));
    }
    let mut rows = next
        .iter()
        .filter_map(|at| episode_row(ui, at, true, Buttons::Queue))
        .peekable();
    if rows.peek().is_some() {
        column = column.add(heading(fonts, "Up next"));
    }
    column = rows.fold(column, |column, row| column.add(row));
    drop(library);
    let page = ui.page("playing", size.width, column);
    Box::new(
        FlexColumn::new()
            .with_background(theme::bg())
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH)
            .add_flex(page, 1.0),
    )
}
