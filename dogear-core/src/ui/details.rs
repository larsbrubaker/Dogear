//! Podcast notes are a normal scrollable page, with the current player still available.
use super::{
    kit::{tappable, text_button, Cover},
    lists::{back, BELOW},
    rows::{heading, note, Card},
    Ui,
};
use crate::{dates, fonts::fa, model::EpisodeRef, state::Screen, theme};
use agg_gui::{FlexColumn, FlexRow, HAnchor, Label, Widget};

pub fn page(ui: &Ui, at: &EpisodeRef, width: f64) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let library = state.library();
    let mut column = FlexColumn::new().add(back(ui));
    let Some((show, episode)) = library.find(at) else {
        return ui.page(
            "missing",
            width,
            column.add(note(fonts, "This episode is no longer available.")),
        );
    };
    let mut card = Card::new(&show.title, "All episodes".into());
    card.cover = Some(Cover::of(show));
    card.tail = Some(fa::CHEVRON_RIGHT);
    let (s, id) = (state.clone(), show.id.clone());
    column = column
        .add(Box::new(tappable(
            card.draw(ui),
            16.,
            &format!("All episodes of {}", show.title),
            move || s.open(Screen::Show(id.clone())),
        )))
        .add(Box::new(
            Label::new(&episode.title, fonts.bold.clone())
                .with_wrap(true)
                .with_font_size(23.)
                .with_color(theme::text()),
        ));
    let mut info = Vec::new();
    if episode.published_ms > 0 {
        info.push(dates::ago(episode.published_ms, state.now_ms()));
    }
    if episode.secs > 0. {
        info.push(dates::length(episode.secs));
    }
    if !info.is_empty() {
        column = column.add(note(fonts, &info.join(" · ")));
    }
    let current = library.current.as_ref() == Some(at);
    let play = if current && state.is_playing() {
        "Pause"
    } else if library.progress(at).pos > 0. {
        "Resume"
    } else {
        "Play"
    };
    let (s, target) = (state.clone(), at.clone());
    let start = text_button(fonts, play, true, move || {
        if s.current().as_ref() == Some(&target) {
            s.toggle()
        } else {
            s.play(&target)
        }
    });
    let (s, target) = (state.clone(), at.clone());
    let queue = if library.queue.contains(at) {
        "Unqueue"
    } else {
        "Add to queue"
    };
    let queue = text_button(fonts, queue, false, move || s.toggle_queued(&target));
    column = column.add(Box::new(
        FlexRow::new()
            .with_h_anchor(HAnchor::STRETCH)
            .with_gap(8.)
            .add_flex(Box::new(start), 1.)
            .add_flex(Box::new(queue), 1.),
    ));
    let (text, transcript, page) =
        state.episode_notes(at, episode.notes.as_deref().unwrap_or_default());
    if let Some(source) = transcript {
        let (s, target) = (state.clone(), at.clone());
        let label = if source.inline {
            "Read transcript"
        } else if source.url.starts_with("https://podcasts.whipscribe.com/") {
            "Read transcript on Whipscribe ›"
        } else {
            "Read transcript on website ›"
        };
        column = column.add(Box::new(
            text_button(fonts, label, false, move || {
                s.read_transcript(&target, &source)
            })
            .with_margin(agg_gui::Insets {
                top: 10.,
                ..Default::default()
            }),
        ));
    }
    column = column.add(heading(fonts, "Episode notes"));
    match (!text.is_empty() || episode.notes.is_some()).then_some(text.as_str()) {
        Some(text) if !text.is_empty() => {
            for paragraph in text.lines() {
                let label = paragraph.trim_start_matches("• ");
                if label.ends_with(':') && label.chars().count() <= 24 {
                    column = column.add(heading(fonts, label.trim_end_matches(':')));
                    continue;
                }
                let s = state.clone();
                column = column.add(Box::new(
                    agg_gui::MarkdownView::new(paragraph, fonts.ui.clone())
                        .with_font_size(17.)
                        .with_break_long_words(true)
                        .with_padding(0.)
                        .with_h_anchor(HAnchor::STRETCH)
                        .with_margin(BELOW)
                        .on_link_click(move |url| s.open_link(url)),
                ));
            }
        }
        _ if state.is_refreshing(&at.show) => column = column.add(note(fonts, "Loading notes…")),
        Some(_) => column = column.add(note(fonts, "No notes were published for this episode.")),
        None => {
            let (s, id) = (state.clone(), at.show.clone());
            column = column
                .add(note(fonts, "Notes aren’t available right now."))
                .add(Box::new(text_button(
                    fonts,
                    "Try again",
                    false,
                    move || {
                        s.refresh(&id);
                        s.dismiss_notice();
                    },
                )));
        }
    }
    if let Some(url) = page {
        let s = state.clone();
        column = column.add(Box::new(text_button(
            fonts,
            "Publisher’s episode page ›",
            false,
            move || s.open_link(&url),
        )));
    }
    ui.page(&format!("details:{at:?}"), width, column)
}

pub fn transcript(ui: &Ui, at: &EpisodeRef, width: f64) -> Box<dyn Widget> {
    let fonts = &ui.fonts;
    let (url, text, loading) = ui.state.transcript();
    let mut column = FlexColumn::new()
        .add(back(ui))
        .add(heading(fonts, "Transcript"));
    if let Some((_, episode)) = ui.state.library().find(at) {
        column = column.add(note(fonts, &episode.title));
    }
    if let Some(text) = text {
        for paragraph in text.lines().filter(|s| !s.trim().is_empty()) {
            column = column.add(Box::new(
                Label::new(paragraph, fonts.ui.clone())
                    .with_has_backbuffer(false)
                    .with_break_long_words(true)
                    .with_font_size(17.)
                    .with_color(theme::text())
                    .with_wrap(true)
                    .with_margin(BELOW),
            ));
        }
    } else if loading {
        column = column.add(note(fonts, "Loading transcript…"));
    } else {
        let state = ui.state.clone();
        column = column
            .add(note(fonts, "Dog Ear couldn’t display this transcript."))
            .add(Box::new(text_button(
                fonts,
                "Open original transcript ›",
                false,
                move || state.open_link(&url),
            )));
    }
    ui.page(&format!("transcript:{at:?}"), width, column)
}
