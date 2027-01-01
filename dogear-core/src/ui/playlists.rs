//! Playlists: their part of the library, one of them, and putting songs in.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use agg_gui::{AccessExt, FlexColumn, FlexRow, HAnchor, Size, TextField, Widget};

use super::kit::{icon_button, tappable, text_button, Cover};
use super::lists::{back, notice, twice, BELOW};
use super::rows::{heading, note, song_card, Card, GAP};
use super::Ui;
use crate::dates::length;
use crate::fonts::fa;
use crate::model::{EpisodeRef, Kind};
use crate::state::Screen;
use crate::theme;

/// What is in a playlist, in a few words.
fn about(ui: &Ui, id: &str) -> String {
    let library = ui.state.library();
    let songs = library.songs(id);
    let secs: f64 = songs
        .iter()
        .filter_map(|at| library.find(at))
        .map(|(_, e)| e.secs)
        .sum();
    match songs.len() {
        0 => "No songs yet".into(),
        1 => format!("1 song \u{b7} {}", length(secs)),
        n => format!("{n} songs \u{b7} {}", length(secs)),
    }
}

/// A playlist as a card, with the cover of its first song.
fn card(ui: &Ui, id: &str, tail: char, on_click: impl FnMut() + 'static) -> Box<dyn Widget> {
    let library = ui.state.library();
    let name = library.playlist(id).map_or("", |p| &p.name);
    let mut card = Card::new(name, about(ui, id));
    let first = library.songs(id).into_iter().next();
    card.cover = first.and_then(|at| library.find(&at).map(|(show, _)| Cover::of(show)));
    card.tail = Some(tail);
    Box::new(tappable(card.draw(ui), 16.0, name, on_click).with_h_anchor(HAnchor::STRETCH))
}

fn ids(ui: &Ui) -> Vec<String> {
    let library = ui.state.library();
    let mut lists: Vec<_> = library.playlists.iter().collect();
    lists.sort_by_key(|p| (p.name.to_lowercase(), p.id.clone()));
    lists.into_iter().map(|p| p.id.clone()).collect()
}

/// Starts a playlist with its name ready to change, and `first` in it.
fn new_button(ui: &Ui, first: Option<EpisodeRef>) -> Box<dyn Widget> {
    let (state, editing) = (ui.state.clone(), Rc::clone(&ui.editing));
    let words = format!("{}   New playlist", fa::PLUS);
    Box::new(text_button(&ui.fonts, &words, false, move || {
        let id = state.new_playlist();
        if let Some(first) = &first {
            // Back from the new one is the song's album, not this page.
            state.toggle_song(&id, first);
            state.back();
        }
        editing.replace(id.clone());
        state.open_playlist(&id);
    }))
}

/// The library's playlists, once there is music to put in one.
pub fn part(ui: &Ui, mut column: FlexColumn) -> FlexColumn {
    let has_music = {
        let library = ui.state.library();
        let music = library.shows.iter().any(|s| s.kind == Kind::Album);
        music || !library.playlists.is_empty()
    };
    if !has_music && ui.state.game_music().is_empty() {
        return column;
    }
    column = column.add(heading(&ui.fonts, "Playlists"));
    for id in ids(ui) {
        let (state, to) = (ui.state.clone(), id.clone());
        let open = move || state.open_playlist(&to);
        column = column.add(card(ui, &id, fa::CHEVRON_RIGHT, open));
    }
    column.add(new_button(ui, None))
}

/// One playlist: its songs, and, while it is being changed, its name and their order.
pub fn playlist(ui: &Ui, id: &str, width: f64) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let Some(name) = state.library().playlist(id).map(|p| p.name.clone()) else {
        let column = FlexColumn::new()
            .add(back(ui))
            .add(note(fonts, "This playlist is gone."));
        return ui.page("missing", width, column);
    };
    let songs = state.library().songs(id);
    let editing = *ui.editing.borrow() == id;

    let (s, flag, key) = (state.clone(), Rc::clone(&ui.editing), id.to_string());
    let words = if editing { "Done" } else { "Edit" };
    let edit = text_button(fonts, words, editing, move || {
        flag.replace(if editing { String::new() } else { key.clone() });
        s.playlist_changed();
    });
    let top = FlexRow::new()
        .with_h_anchor(HAnchor::STRETCH)
        .add_flex(back(ui), 1.0)
        .add_flex(Box::new(edit.with_margin(BELOW)), 0.5);
    let mut column = FlexColumn::new().add(Box::new(top));

    if editing {
        let (s, key) = (state.clone(), id.to_string());
        let field = TextField::new(Arc::clone(&fonts.ui))
            .with_font_size(18.0)
            .with_padding(14.0)
            .with_placeholder("Name")
            .with_text_cell(Rc::new(RefCell::new(name)))
            .with_h_anchor(HAnchor::STRETCH)
            .with_min_size(Size::new(0.0, 52.0))
            .with_margin(BELOW)
            .on_change(move |text| s.rename_playlist(&key, text))
            .with_access_name("The playlist's name");
        column = column.add(Box::new(field));
    } else {
        column = column.add(heading(fonts, &name));
    }
    column = notice(ui, column).add(note(fonts, &about(ui, id)));

    let (s, key) = (state.clone(), id.to_string());
    let add = text_button(
        fonts,
        &format!("{}   Add songs", fa::PLUS),
        songs.is_empty(),
        move || s.open(Screen::Songs(key.clone())),
    );
    let mut buttons = FlexRow::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_gap(8.0)
        .with_margin(BELOW);
    if let Some(first) = songs.first().cloned() {
        let (s, key) = (state.clone(), id.to_string());
        let words = format!("{}   Play", fa::PLAY);
        let play = text_button(fonts, &words, true, move || s.play_in(&key, &first));
        buttons = buttons.add_flex(Box::new(play), 1.0);
    }
    column = column.add(Box::new(buttons.add_flex(Box::new(add), 1.0)));

    for (i, at) in songs.iter().enumerate() {
        if !editing {
            let (s, key, song) = (state.clone(), id.to_string(), at.clone());
            let tap = move || {
                if s.is_on_in(&key, &song) {
                    s.toggle();
                } else {
                    s.play_in(&key, &song);
                }
            };
            if let Some(card) = song_card(ui, at, tap) {
                column = column.add(card);
            }
            continue;
        }
        let (title, show) = {
            let library = state.library();
            let found = library.find(at);
            found.map_or_else(Default::default, |(show, e)| {
                (e.title.clone(), show.title.clone())
            })
        };
        // Its name and nothing more: on a small phone the buttons need the room.
        let card = Box::new(Card::new(&title, show).draw(ui));
        let mut row = FlexRow::new()
            .with_h_anchor(HAnchor::STRETCH)
            .with_gap(0.0)
            .add_flex(card, 1.0);
        for (icon, name, can) in [
            (fa::CHEVRON_UP, "up", i > 0),
            (fa::CHEVRON_DOWN, "down", i + 1 < songs.len()),
            (fa::TIMES, "out", true),
        ] {
            let (s, key, song) = (state.clone(), id.to_string(), at.clone());
            let color = if can { theme::text() } else { theme::card_hi() };
            let button = icon_button(
                fonts,
                44.0,
                None,
                move || (icon, color),
                &format!("Move {title} {name}"),
                move || match name {
                    "out" => s.toggle_song(&key, &song),
                    _ => s.move_song(&key, &song, name == "down"),
                },
            );
            row = row.add(Box::new(button.with_margin(GAP)));
        }
        column = column.add(Box::new(row));
    }

    if editing {
        let (s, key) = (state.clone(), id.to_string());
        column = column.add(twice(
            ui,
            &format!("playlist {id}"),
            "Delete this playlist",
            "Tap again to delete it",
            move || s.delete_playlist(&key),
        ));
    }
    ui.page(&format!("playlist {id}"), width, column)
}

/// All the songs there are, to put in a playlist or take out.
pub fn songs(ui: &Ui, id: &str, width: f64) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let name = {
        let library = state.library();
        library.playlist(id).map(|p| p.name.clone())
    }
    .unwrap_or_default();
    let s = state.clone();
    let done = text_button(fonts, "Done", true, move || s.back());
    let top = FlexRow::new()
        .with_h_anchor(HAnchor::STRETCH)
        .add_flex(back(ui), 1.0)
        .add_flex(Box::new(done.with_margin(BELOW)), 0.5);
    let mut column = FlexColumn::new()
        .add(Box::new(top))
        .add(heading(fonts, &format!("Add to {name}")))
        .add(note(fonts, &about(ui, id)));
    column = notice(ui, column);
    let albums = state.albums();
    if albums.is_empty() {
        column = column.add(note(fonts, "No music here yet."));
    }
    for album in &albums {
        column = column.add(heading(fonts, &album.title));
        for song in &album.episodes {
            let at = EpisodeRef::new(&album.id, &song.id);
            let inside = state.library().place_in(id, &at, song).is_some();
            let mut card = Card::new(&song.title, length(song.secs));
            card.height = 72.0;
            card.lit = inside;
            card.tail = Some(if inside { fa::CHECK } else { fa::PLUS });
            let (s, key) = (state.clone(), id.to_string());
            let name = if inside {
                format!("Take {} out", song.title)
            } else {
                format!("Add {}", song.title)
            };
            let tap = move || s.toggle_song(&key, &at);
            column = column.add(Box::new(
                tappable(card.draw(ui), 16.0, &name, tap).with_h_anchor(HAnchor::STRETCH),
            ));
        }
    }
    ui.page(&format!("songs {id}"), width, column)
}

/// The playlists a song can go in.
pub fn add_to(ui: &Ui, at: &EpisodeRef, width: f64) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let song = {
        let library = state.library();
        library.find(at).map(|(_, song)| song.clone())
    };
    let mut column = FlexColumn::new().add(back(ui));
    let Some(song) = song else {
        return ui.page("missing", width, column);
    };
    column = column.add(heading(fonts, &format!("Add {} to", song.title)));
    column = notice(ui, column);
    for id in ids(ui) {
        let inside = state.library().place_in(&id, at, &song).is_some();
        let tail = if inside { fa::CHECK } else { fa::PLUS };
        let (s, key, at) = (state.clone(), id.clone(), at.clone());
        let tap = move || s.toggle_song(&key, &at);
        column = column.add(card(ui, &id, tail, tap));
    }
    column = column.add(new_button(ui, Some(at.clone())));
    ui.page("add to", width, column)
}
