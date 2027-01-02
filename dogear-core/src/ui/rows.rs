//! Rows and headings.

use std::sync::Arc;

use agg_gui::{FlexRow, HAnchor, Insets, Rect, Widget};

use super::kit::{
    cut, draw_bar, draw_text, fill_round, icon_button, tappable, wrap, Align, Cover, Painted, Style,
};
use super::Ui;
use crate::dates;
use crate::fonts::{fa, Fonts};
use crate::model::{EpisodeRef, Kind};
use crate::state::Screen;
use crate::theme;

const ROW: f64 = 84.0;
pub const GAP: Insets = Insets {
    left: 0.0,
    right: 0.0,
    top: 0.0,
    bottom: 8.0,
};

/// A heading over part of a page.
pub fn heading(fonts: &Fonts, text: &str) -> Box<dyn Widget> {
    let (font, text) = (Arc::clone(&fonts.bold), text.to_string());
    Box::new(
        Painted::new(24.0, move |ctx, size| {
            let style = Style::new(&font, 17.0, theme::text());
            draw_text(ctx, style, &text, 0.0, size.height / 2.0, Align::Left);
        })
        .with_margin(Insets {
            left: 0.0,
            right: 0.0,
            top: 22.0,
            bottom: 12.0,
        }),
    )
}

/// A few quiet words, wrapped.
pub fn note(fonts: &Fonts, text: &str) -> Box<dyn Widget> {
    Box::new(
        agg_gui::Label::new(text, Arc::clone(&fonts.ui))
            .with_font_size(15.0)
            .with_color(theme::text_dim())
            .with_wrap(true)
            .with_margin(Insets {
                left: 0.0,
                right: 0.0,
                top: 6.0,
                bottom: 14.0,
            }),
    )
}

/// A card with a cover, two lines, perhaps a bar, and `tail` drawn as an icon at its end.
pub struct Card {
    pub cover: Option<Cover>,
    pub title: String,
    pub detail: String,
    pub part: Option<f64>,
    pub tail: Option<char>,
    /// Drawn in the accent: this is the one that is playing.
    pub lit: bool,
    /// Drawn dim: finished.
    pub quiet: bool,
    pub height: f64,
}

impl Card {
    pub fn new(title: &str, detail: String) -> Self {
        Self {
            cover: None,
            title: title.into(),
            detail,
            part: None,
            tail: None,
            lit: false,
            quiet: false,
            height: ROW,
        }
    }

    pub fn draw(self, ui: &Ui) -> Painted {
        let (state, fonts) = (ui.state.clone(), ui.fonts.clone());
        let k = self.height / ROW;
        Painted::new(self.height, move |ctx, size| {
            let (w, h) = (size.width, size.height);
            fill_round(ctx, Rect::new(0.0, 0.0, w, h), 16.0, theme::card());
            let pad = 12.0 * k;
            let mut x = pad + 2.0;
            if let Some(cover) = &self.cover {
                let side = h - pad * 2.0;
                cover.draw(
                    ctx,
                    &state,
                    &fonts,
                    Rect::new(pad, pad, side, side),
                    theme::card(),
                );
                x = pad * 2.0 + side;
            }
            let end = w - if self.tail.is_some() {
                52.0 * k
            } else {
                pad + 2.0
            };
            let color = match (self.lit, self.quiet) {
                (true, _) => theme::accent(),
                (_, true) => theme::text_dim(),
                _ => theme::text(),
            };
            let name = Style::new(&fonts.bold, 15.5 * k, color);
            let small = Style::new(&fonts.ui, 13.0 * k, theme::text_dim());
            // One or two lines of title, the detail, and the bar, as one block in the middle.
            let lines = wrap(ctx, name, &self.title, end - x, 2);
            let (line, below) = (18.0 * k, 17.0 * k);
            let bar = if self.part.is_some() { 11.0 * k } else { 0.0 };
            let mut y = h / 2.0 + (lines.len() as f64 * line + below + bar) / 2.0 - line / 2.0;
            for text in &lines {
                draw_text(ctx, name, text, x, y, Align::Left);
                y -= line;
            }
            let text = cut(ctx, small, &self.detail, end - x);
            draw_text(ctx, small, &text, x, y, Align::Left);
            if let Some(part) = self.part {
                draw_bar(ctx, Rect::new(x, y - 17.0 * k, end - x, 4.0 * k), part);
            }
            if let Some(icon) = self.tail {
                let style = Style::new(&fonts.ui, 18.0 * k, theme::accent());
                draw_text(
                    ctx,
                    style,
                    &icon.to_string(),
                    w - 28.0 * k,
                    h / 2.0,
                    Align::Center,
                );
            }
        })
        .with_margin(GAP)
    }
}

/// How an episode stands: how much is left, or when it came out and how long it is.
fn standing(ui: &Ui, at: &EpisodeRef) -> (String, Option<f64>, bool) {
    let library = ui.state.library();
    let Some((show, episode)) = library.find(at) else {
        return (String::new(), None, false);
    };
    let p = library.progress(at);
    let secs = library.secs_of(show, episode);
    // A song is never done with.
    if p.done && show.kind == Kind::Album {
        return (dates::length(secs), None, false);
    }
    if p.done {
        return ("Finished".into(), None, true);
    }
    if p.pos > 0.0 {
        let left = format!("{} left", dates::length(secs - p.pos));
        let known = secs > 0.0;
        return if known {
            (left, Some(p.pos / secs), false)
        } else {
            ("Started".into(), None, false)
        };
    }
    let mut words = Vec::new();
    if episode.published_ms > 0 {
        words.push(dates::ago(episode.published_ms, ui.state.now_ms()));
    }
    if secs > 0.0 {
        words.push(dates::length(secs));
    }
    (words.join(" \u{b7} "), None, false)
}

/// An episode as a card that plays when tapped. `with_show` names and pictures its show.
pub fn episode_card(
    ui: &Ui,
    at: &EpisodeRef,
    with_show: bool,
    height: f64,
) -> Option<Box<dyn Widget>> {
    let (state, to) = (ui.state.clone(), at.clone());
    let tap = move || {
        if state.current().as_ref() == Some(&to) {
            state.toggle();
        } else {
            state.play(&to);
        }
    };
    playing_card(ui, at, with_show, height, tap)
}

/// A song of a playlist as a card; `tap` plays it there.
pub fn song_card(ui: &Ui, at: &EpisodeRef, tap: impl FnMut() + 'static) -> Option<Box<dyn Widget>> {
    playing_card(ui, at, true, ROW, tap)
}

fn playing_card(
    ui: &Ui,
    at: &EpisodeRef,
    with_show: bool,
    height: f64,
    tap: impl FnMut() + 'static,
) -> Option<Box<dyn Widget>> {
    let (detail, part, quiet) = standing(ui, at);
    let library = ui.state.library();
    let (show, episode) = library.find(at)?;
    let playing = library.current.as_ref() == Some(at) && ui.state.is_playing();
    let mut card = Card::new(&episode.title, detail);
    if with_show {
        // The time comes first: it matters more than the show's whole name.
        if !card.detail.is_empty() {
            card.detail.push_str(" \u{b7} ");
        }
        card.detail.push_str(&show.title);
        card.cover = Some(Cover::of(show));
    }
    card.part = part;
    card.quiet = quiet;
    card.lit = playing;
    card.tail = Some(if playing { fa::PAUSE } else { fa::PLAY });
    card.height = height;
    let name = format!(
        "{} {}",
        if playing { "Pause" } else { "Play" },
        episode.title
    );
    Some(Box::new(
        tappable(card.draw(ui), 16.0, &name, tap).with_h_anchor(HAnchor::STRETCH),
    ))
}

/// The buttons beside an episode.
#[derive(Clone, Copy, PartialEq)]
pub enum Buttons {
    /// Put it in Up next, or take it out.
    Queue,
    /// Mark it finished.
    Finish,
    Both,
    /// Put it in Up next, or in a playlist.
    Song,
}

/// Keep opening podcast notes or a book separate from starting playback.
fn linked_card(ui: &Ui, at: &EpisodeRef, with_show: bool) -> Option<FlexRow> {
    let (detail, part, quiet) = standing(ui, at);
    let library = ui.state.library();
    let (show, episode) = library.find(at)?;
    let on = library.current.as_ref() == Some(at);
    let playing = on && ui.state.is_playing();
    let mut card = Card::new(&episode.title, detail);
    if with_show {
        if !card.detail.is_empty() {
            card.detail.push_str(" \u{b7} ");
        }
        card.detail.push_str(&show.title);
        card.cover = Some(Cover::of(show));
    }
    (card.part, card.quiet, card.lit) = (part, quiet, playing);
    let state = ui.state.clone();
    let (destination, name) = if show.kind == Kind::Podcast {
        (
            Screen::Details(at.clone()),
            format!("Episode details for {}", episode.title),
        )
    } else {
        (
            Screen::Show(show.id.clone()),
            format!("Open {}", show.title),
        )
    };
    let open = tappable(card.draw(ui), 16.0, &name, move || {
        state.open(destination.clone())
    });
    let (state, to) = (ui.state.clone(), at.clone());
    let (icon, name) = if playing {
        (fa::PAUSE, "Pause")
    } else {
        (fa::PLAY, "Play")
    };
    let play = icon_button(
        &ui.fonts,
        48.0,
        Some(theme::GOLD),
        move || (icon, theme::ON_ACCENT),
        &format!("{name} {}", episode.title),
        move || {
            if state.current().as_ref() == Some(&to) {
                state.toggle();
            } else {
                state.play(&to);
            }
        },
    );
    Some(
        FlexRow::new()
            .with_h_anchor(HAnchor::STRETCH)
            .with_gap(0.0)
            .add_flex(Box::new(open.with_h_anchor(HAnchor::STRETCH)), 1.0)
            .add(Box::new(play.with_margin(Insets { left: 8.0, ..GAP }))),
    )
}

/// An episode's card with its buttons. `with_show` adds the show title and artwork.
pub fn episode_row(
    ui: &Ui,
    at: &EpisodeRef,
    with_show: bool,
    buttons: Buttons,
) -> Option<Box<dyn Widget>> {
    let library = ui.state.library();
    let (show, episode) = library.find(at)?;
    let mut row = if with_show || show.kind == Kind::Podcast {
        linked_card(ui, at, with_show)?
    } else {
        FlexRow::new()
            .with_h_anchor(HAnchor::STRETCH)
            .with_gap(0.0)
            .add_flex(episode_card(ui, at, false, ROW)?, 1.0)
    };
    let title = &episode.title;
    let color = |on: bool| {
        if on {
            theme::accent()
        } else {
            theme::text_dim()
        }
    };
    if buttons != Buttons::Finish {
        let queued = library.queue.contains(at);
        let (state, to) = (ui.state.clone(), at.clone());
        let name = if queued {
            format!("Take {title} out of Up next")
        } else {
            format!("Add {title} to Up next")
        };
        let icon = if queued { fa::MINUS } else { fa::PLUS };
        let queue = icon_button(
            &ui.fonts,
            44.0,
            None,
            move || (icon, color(queued)),
            &name,
            move || state.toggle_queued(&to),
        );
        row = row.add(Box::new(queue.with_margin(GAP)));
    }
    if buttons == Buttons::Song {
        let (state, to) = (ui.state.clone(), at.clone());
        let lists = icon_button(
            &ui.fonts,
            44.0,
            None,
            || (fa::LIST, theme::text_dim()),
            &format!("Add {title} to a playlist"),
            move || state.open(Screen::AddTo(to.clone())),
        );
        row = row.add(Box::new(lists.with_margin(GAP)));
    }
    if matches!(buttons, Buttons::Finish | Buttons::Both) {
        let done = library.progress(at).done;
        let (state, to) = (ui.state.clone(), at.clone());
        let name = if done {
            format!("Mark {title} not finished")
        } else {
            format!("Mark {title} finished")
        };
        let finish = icon_button(
            &ui.fonts,
            44.0,
            None,
            move || (fa::CHECK, color(done)),
            &name,
            move || state.set_done(&to, !done),
        );
        row = row.add(Box::new(finish.with_margin(GAP)));
    }
    Some(Box::new(row))
}
