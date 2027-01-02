//! Home, the library, one show, and Add.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use agg_gui::focus::request_focus;
use agg_gui::{
    AccessExt, Conditional, FlexColumn, FlexRow, HAnchor, Insets, Rect, Size, SizedBox, Stack,
    TextField, VAnchor, Widget,
};

use super::kit::{
    cut, draw_dog, draw_text, fill_round, icon_button, tappable, text_button, wrap, Align, Cover,
    Painted, Style,
};
use super::playlists;
use super::rows::{episode_row, heading, note, Buttons, Card};
use super::Ui;
use crate::dates::length;
use crate::directory::Found;
use crate::fonts::fa;
use crate::model::{EpisodeRef, Kind, Show};
use crate::shelf::{voice_of, VOICES};
use crate::state::{Art, Keeping, Screen, Search, SearchList};
use crate::theme;
use crate::APP_TITLE;

/// Episodes a show's page starts with, and how many more of a list a tap brings.
const PAGE: usize = 40;

const LOGO: &str = "brand/logo.webp";

/// How long the second tap that removes a show is waited for.
const SURE_MS: i64 = 10_000;

/// How many of each kind a search first shows.
const FOUND: usize = 8;
/// Names Add's box, to give it the keyboard back.
const WORDS_FOCUS: u64 = 1;

pub const BELOW: Insets = Insets {
    left: 0.0,
    right: 0.0,
    top: 0.0,
    bottom: 12.0,
};

/// Shows `count` of the list called `key`.
fn more(ui: &Ui, key: String, count: usize) -> Box<dyn Widget> {
    let (shown, state) = (Rc::clone(&ui.shown), ui.state.clone());
    Box::new(text_button(&ui.fonts, "Show more", false, move || {
        shown.borrow_mut().insert(key.clone(), count);
        state.dismiss_notice();
    }))
}

pub fn notice(ui: &Ui, column: FlexColumn) -> FlexColumn {
    match ui.state.notice() {
        Some(words) => column.add(note(&ui.fonts, &words)),
        None => column,
    }
}

/// The dog on a page with nothing else to show.
fn dog(ui: &Ui, side: f64) -> Box<dyn Widget> {
    let state = ui.state.clone();
    Box::new(Painted::new(side, move |ctx, _| {
        // The picture has room around it for its shadow; line the dog up with the text.
        draw_dog(ctx, &state, -side * 0.2, 0.0, side);
    }))
}

/// The top of one of the three main pages: whose app this is, and which page.
fn sign(ui: &Ui, text: &str) -> Painted {
    let (state, font, text) = (
        ui.state.clone(),
        Arc::clone(&ui.fonts.bold),
        text.to_string(),
    );
    Painted::new(56.0, move |ctx, size| {
        const SIDE: f64 = 54.0;
        if let Art::Ready(rgba, w, h) = state.art(LOGO) {
            let y = (size.height - SIDE) / 2.0;
            ctx.draw_image_rgba_arc(&rgba, w, h, 0.0, y, SIDE, SIDE);
        }
        let x = SIDE + 14.0;
        let name = Style::new(&font, 15.0, theme::accent());
        draw_text(ctx, name, APP_TITLE, x, size.height * 0.82, Align::Left);
        let title_size = if size.width < 206.0 { 23.0 } else { 27.0 };
        let style = Style::new(&font, title_size, theme::text());
        let text = cut(ctx, style, &text, size.width - x);
        draw_text(ctx, style, &text, x, size.height * 0.35, Align::Left);
    })
}

fn header(ui: &Ui, title: &str, width: f64) -> Box<dyn Widget> {
    let title = sign(ui, title);
    if !ui.state.show_catalog_link() {
        return Box::new(title.with_margin(BELOW));
    }
    let compact = width < 410.0;
    let font = Arc::clone(&ui.fonts.bold);
    let button = Painted::new(44.0, move |ctx, size| {
        let x = size.width / 2.0;
        let y = size.height / 2.0;
        fill_round(
            ctx,
            Rect::new(0.0, 0.0, size.width, size.height),
            14.0,
            theme::card(),
        );
        let style = Style::new(&font, if compact { 12.0 } else { 14.0 }, theme::accent());
        if compact {
            draw_text(ctx, style, "Great Friends", x, y + 8.0, Align::Center);
            draw_text(ctx, style, "Games ›", x, y - 8.0, Align::Center);
        } else {
            draw_text(ctx, style, "Great Friends Games ›", x, y, Align::Center);
        }
    })
    .with_width(if compact { 96.0 } else { 174.0 });
    let state = ui.state.clone();
    let link = tappable(button, 14.0, "Open Great Friends Games", move || {
        state.open_catalog()
    });
    Box::new(
        FlexRow::new()
            .with_h_anchor(HAnchor::STRETCH)
            .with_margin(BELOW)
            .add_flex(Box::new(title), 1.)
            .add(Box::new(link)),
    )
}

/// The logo and the name, small, for the top of every other page.
fn small_sign(ui: &Ui) -> Painted {
    let (state, font) = (ui.state.clone(), Arc::clone(&ui.fonts.bold));
    Painted::new(44.0, move |ctx, size| {
        const SIDE: f64 = 30.0;
        let middle = size.height / 2.0;
        if let Art::Ready(rgba, w, h) = state.art(LOGO) {
            ctx.draw_image_rgba_arc(&rgba, w, h, 4.0, middle - SIDE / 2.0, SIDE, SIDE);
        }
        let style = Style::new(&font, 17.0, theme::text());
        draw_text(ctx, style, APP_TITLE, SIDE + 14.0, middle, Align::Left);
    })
}

/// Where the library is kept, on a site with accounts; elsewhere, nothing.
pub fn keeping(ui: &Ui, column: FlexColumn) -> FlexColumn {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let column = match state.keeping() {
        Keeping::Browser => column,
        Keeping::Guest => {
            let s = state.clone();
            let label = if cfg!(feature = "native-mac") {
                "Connect to Great Friends Games"
            } else {
                "Sign in"
            };
            column
                .add(note(
                    fonts,
                    "Sign in to have your shows, your place in each and your queue on every device.",
                ))
                .add(Box::new(text_button(fonts, label, false, move || {
                    s.sign_in()
                })))
        }
        Keeping::Account if state.library().queue_too_long() => column.add(note(
            fonts,
            "Kept in your Great Friends Games account, all but your queue: it has grown too long. \
             Take some out and it will be kept again.",
        )),
        Keeping::Account => column.add(note(
            fonts,
            "Kept in your Great Friends Games account. Files you add from a device stay on it.",
        )),
    };
    if !state.can_sign_out() {
        return column;
    }
    let s = state.clone();
    column.add(Box::new(text_button(fonts, "Sign out", false, move || {
        s.sign_out()
    })))
}

/// What you are in the middle of, your queue, and what is new from shows you chose.
pub fn home(ui: &Ui, width: f64) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let mut column = notice(ui, FlexColumn::new().add(header(ui, "Continue", width)));

    let (started, queue, new) = {
        let library = state.library();
        let mut new = library.new_episodes(state.now_ms());
        new.retain(|at| !library.queue.contains(at));
        (library.in_progress(), library.queue.clone(), new)
    };
    if started.is_empty() {
        if state.library().shows.is_empty() {
            column = column.add(dog(ui, 210.0));
        }
        let words = if state.library().shows.is_empty() {
            "Add a podcast or an audiobook, and whatever you are in the middle of will wait for you here."
        } else {
            "Nothing started. Pick something below or from your library."
        };
        column = column.add(note(fonts, words));
        if state.library().shows.is_empty() {
            let s = state.clone();
            column = column.add(Box::new(text_button(
                fonts,
                "Find something to listen to",
                true,
                move || s.open_tab(Screen::Add),
            )));
            if state.keeping() == Keeping::Guest {
                column = keeping(ui, column.add(Box::new(Painted::new(14.0, |_, _| {}))));
            }
        }
    }
    let part =
        |mut column: FlexColumn, name: Option<&str>, list: &[EpisodeRef], buttons: Buttons| {
            let mut rows = list
                .iter()
                .filter_map(|at| episode_row(ui, at, true, buttons))
                .peekable();
            if let (Some(name), true) = (name, rows.peek().is_some()) {
                column = column.add(heading(fonts, name));
            }
            rows.fold(column, |column, row| column.add(row))
        };
    column = part(column, None, &started, Buttons::Finish);
    column = part(column, Some("Up next"), &queue, Buttons::Queue);
    column = part(column, Some("New from your shows"), &new, Buttons::Queue);
    ui.page("home", width, column)
}

fn show_card(
    ui: &Ui,
    show: &Show,
    detail: String,
    tail: char,
    on_click: impl FnMut() + 'static,
) -> Box<dyn Widget> {
    let mut card = Card::new(&show.title, detail);
    card.cover = Some(Cover::of(show));
    card.tail = Some(tail);
    Box::new(tappable(card.draw(ui), 16.0, &show.title, on_click).with_h_anchor(HAnchor::STRETCH))
}

/// Everything you follow, by name.
pub fn library(ui: &Ui, width: f64) -> Box<dyn Widget> {
    let mut column = FlexColumn::new().add(header(ui, "Library", width));
    let library = ui.state.library();
    if library.shows.is_empty() {
        column = column.add(dog(ui, 210.0)).add(note(
            &ui.fonts,
            "The shows and books you add are kept here.",
        ));
    }
    for (kind, name) in [
        (Kind::Podcast, "Podcasts"),
        (Kind::Book, "Books and audio"),
        (Kind::Album, "Music"),
    ] {
        let mut shows: Vec<&Show> = library.shows.iter().filter(|s| s.kind == kind).collect();
        if shows.is_empty() {
            continue;
        }
        shows.sort_by_key(|s| s.title.to_lowercase());
        column = column.add(heading(&ui.fonts, name));
        for show in shows {
            let (state, id) = (ui.state.clone(), show.id.clone());
            let open = move || state.open(Screen::Show(id.clone()));
            column = column.add(show_card(
                ui,
                show,
                show.author.clone(),
                fa::CHEVRON_RIGHT,
                open,
            ));
        }
    }
    drop(library);
    column = playlists::part(ui, column);
    use agg_gui::ThemePreference::{Dark, Light, System};
    let mut choices = FlexRow::new().with_h_anchor(HAnchor::STRETCH).with_gap(6.);
    for (name, pref) in [("System", System), ("Light", Light), ("Dark", Dark)] {
        let state = ui.state.clone();
        let selected = state.theme_preference() == pref;
        choices = choices.add_flex(
            Box::new(text_button(&ui.fonts, name, selected, move || {
                state.set_theme(pref)
            })),
            1.,
        );
    }
    column = column
        .add(heading(&ui.fonts, "Appearance"))
        .add(Box::new(choices));
    column = column.add(Box::new(Painted::new(22.0, |_, _| {})));
    ui.page("library", width, keeping(ui, column))
}

/// The top of a page reached from another: the way back, and whose app this is.
pub fn back(ui: &Ui) -> Box<dyn Widget> {
    top(ui, fa::CHEVRON_LEFT, "Back")
}

/// A button that goes back, drawn as `icon`, and the app's name.
pub fn top(ui: &Ui, icon: char, name: &str) -> Box<dyn Widget> {
    let s = ui.state.clone();
    let back = icon_button(
        &ui.fonts,
        44.0,
        Some(theme::card()),
        move || (icon, theme::text()),
        name,
        move || s.back(),
    );
    let mut row = FlexRow::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_margin(BELOW)
        .add(Box::new(back))
        .add_flex(Box::new(small_sign(ui)), 1.);
    if ui.state.screen() == Screen::Playing {
        if let Some(ch) = ui.state.previous_location() {
            let state = ui.state.clone();
            let label = format!("{}  Ch. {ch}", fa::UNDO);
            let font = ui.fonts.bold.clone();
            let button = Painted::new(44., move |ctx, size| {
                fill_round(ctx, Rect::new(0., 0., size.width, 44.), 22., theme::card());
                draw_text(
                    ctx,
                    Style::new(&font, 14., theme::accent()),
                    &label,
                    size.width / 2.,
                    22.,
                    Align::Center,
                );
            })
            .with_width(105.);
            row = row.add(Box::new(tappable(
                button,
                22.,
                "Return to previous position",
                move || state.return_to_location(),
            )));
        }
    }
    Box::new(row)
}

/// A button for what can't be undone: `words`, then, for a while, `warning`, and the second tap
/// does it. `key` names what would be lost.
pub fn twice(
    ui: &Ui,
    key: &str,
    words: &'static str,
    warning: &'static str,
    action: impl Fn() + 'static,
) -> Box<dyn Widget> {
    let asked = {
        let (sure, s, key) = (Rc::clone(&ui.sure), ui.state.clone(), key.to_string());
        move || {
            let sure = sure.borrow();
            sure.0 == key && s.now_ms() - sure.1 < SURE_MS
        }
    };
    let (ask, bold) = (asked.clone(), Arc::clone(&ui.fonts.bold));
    let button = Painted::new(48.0, move |ctx, size| {
        let all = Rect::new(0.0, 0.0, size.width, size.height);
        fill_round(ctx, all, 14.0, theme::card());
        let (words, color) = if ask() {
            (warning, theme::accent())
        } else {
            (words, theme::text_dim())
        };
        let (style, x, y) = (
            Style::new(&bold, 15.0, color),
            size.width / 2.0,
            size.height / 2.0,
        );
        draw_text(ctx, style, words, x, y, Align::Center);
    })
    .with_margin(Insets {
        left: 0.0,
        right: 0.0,
        top: 28.0,
        bottom: 0.0,
    });
    let (sure, s, key) = (Rc::clone(&ui.sure), ui.state.clone(), key.to_string());
    let name = format!("{words}; needs two taps");
    Box::new(tappable(button, 14.0, &name, move || {
        if asked() {
            sure.take();
            action();
        } else {
            sure.replace((key.clone(), s.now_ms()));
        }
    }))
}

/// One show: what it is, and its episodes.
pub fn show(ui: &Ui, id: &str, width: f64) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let mut column = FlexColumn::new().add(back(ui));
    let library = state.library();
    let Some(show) = library.show(id) else {
        return ui.page(
            "missing",
            width,
            column.add(note(fonts, "This show is no longer in your library.")),
        );
    };

    let (cover, s, f) = (Cover::of(show), state.clone(), fonts.clone());
    let long = library.book_words(id);
    column = column.add(Box::new(
        Painted::new(132.0, move |ctx, size| {
            let side = size.height;
            cover.draw(ctx, &s, &f, Rect::new(0.0, 0.0, side, side), theme::bg());
            let (x, room) = (side + 16.0, size.width - side - 16.0);
            let style = Style::new(&f.bold, 21.0, theme::text());
            let lines = wrap(ctx, style, &cover.title, room, 3);
            let mut y = size.height / 2.0 + (lines.len() as f64 * 26.0) / 2.0;
            for line in &lines {
                draw_text(ctx, style, line, x, y, Align::Left);
                y -= 26.0;
            }
            let style = Style::new(&f.ui, 14.0, theme::text_dim());
            let author = cut(ctx, style, &cover.author, room);
            draw_text(ctx, style, &author, x, y, Align::Left);
            if let Some(long) = &long {
                let long = cut(ctx, style, long, room);
                draw_text(ctx, style, &long, x, y - 22.0, Align::Left);
            }
        })
        .with_margin(BELOW),
    ));

    if show.read_aloud().is_some() {
        let here = library
            .current
            .clone()
            .filter(|at| at.show == id)
            .or_else(|| library.in_progress().into_iter().find(|at| at.show == id));
        if let Some(at) =
            here.or_else(|| show.episodes.first().map(|ep| EpisodeRef::new(id, &ep.id)))
        {
            let state = state.clone();
            column = column.add(Box::new(
                text_button(fonts, "Read", false, move || state.read_book(&at)).with_margin(BELOW),
            ));
        }
        column = voices(ui, show, column);
    }
    let count = show.episodes.len();
    let (name, one) = match show.kind {
        Kind::Podcast => ("Episodes", "episode"),
        Kind::Book => ("Parts", "part"),
        Kind::Album => ("Tracks", "track"),
    };
    let heading_text = if count == 1 {
        format!("1 {one}")
    } else {
        format!("{name} ({count})")
    };
    let own_files = show.episodes.iter().any(|e| e.media.starts_with("file:"));
    column = notice(ui, column);
    if count == 0 {
        let words = if state.is_refreshing(id) {
            "Reading the list\u{2026}"
        } else {
            "No episodes yet."
        };
        column = column.add(note(fonts, words));
    } else {
        column = column.add(heading(fonts, &heading_text));
    }

    // Start at the part you have reached, not at chapter one, but keep the way back.
    let shown = ui.shown.borrow().get(id).copied().unwrap_or(PAGE);
    let reached = library
        .in_progress()
        .iter()
        .find(|at| at.show == id && show.kind.goes_on())
        .and_then(|at| show.episodes.iter().position(|e| e.id == at.episode))
        .unwrap_or(0);
    let shown = shown.max(reached + PAGE / 2);
    let buttons = match show.kind {
        Kind::Album => Buttons::Song,
        _ => Buttons::Both,
    };
    for episode in show.episodes.iter().take(shown) {
        if let Some(row) = episode_row(ui, &EpisodeRef::new(id, &episode.id), false, buttons) {
            column = column.add(row);
        }
    }
    if count > shown {
        column = column.add(more(ui, id.to_string(), shown + PAGE));
    }

    let (s, key) = (state.clone(), id.to_string());
    let listed = library.playlists.iter().flat_map(|p| &p.songs);
    let listed = listed.into_iter().any(|at| at.show == id);
    let (words, warning) = if own_files {
        (
            "Remove, and delete these files",
            "Tap again: deletes the files here",
        )
    } else if listed {
        (
            "Remove from my library",
            "Tap again: playlists lose its songs",
        )
    } else {
        (
            "Remove from my library",
            "Tap again: this forgets your place",
        )
    };
    column = column.add(twice(ui, id, words, warning, move || s.unfollow(&key)));
    drop(library);
    ui.page(&format!("show {id}"), width, column)
}

/// Search, paste an address, or bring your own files.
pub fn add(ui: &Ui, width: f64) -> Box<dyn Widget> {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let s = state.clone();
    let has_words = Rc::new(Cell::new(!ui.words.borrow().is_empty()));
    let typed = Rc::clone(&has_words);
    let field = TextField::new(Arc::clone(&fonts.ui))
        .with_font_size(16.0)
        .with_padding(14.0)
        .with_placeholder("Podcast, book or address")
        .with_text_cell(Rc::clone(&ui.words))
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::CENTER)
        .with_min_size(Size::new(0.0, 48.0))
        // Room for the cross at its end.
        .with_text_insets(Insets::from_sides(14.0, 46.0, 14.0, 14.0))
        .with_focus_id(WORDS_FOCUS)
        .on_change(move |text| typed.set(!text.is_empty()))
        .on_enter(move |text| s.find(text))
        .with_access_name("Search or address");
    let (words, shown) = (Rc::clone(&ui.words), Rc::clone(&has_words));
    let clear = icon_button(
        fonts,
        44.0,
        None,
        || (fa::TIMES, theme::text_dim()),
        "Clear the search",
        move || {
            words.borrow_mut().clear();
            shown.set(false);
            // Keeps a phone's keyboard up for the next words.
            request_focus(WORDS_FOCUS);
        },
    );
    let clear = Conditional::new(has_words, Box::new(clear))
        .with_h_anchor(HAnchor::RIGHT)
        .with_v_anchor(VAnchor::CENTER);
    // A stack is as tall as it may be, so its height is given.
    let field = SizedBox::new()
        .with_height(48.0)
        .with_child(Box::new(
            Stack::new()
                .add(Box::new(field))
                .add_aligned(Box::new(clear)),
        ))
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::CENTER);
    let (s, words) = (state.clone(), Rc::clone(&ui.words));
    let go = icon_button(
        fonts,
        48.0,
        Some(theme::GOLD),
        || (fa::SEARCH, theme::ON_ACCENT),
        "Search",
        move || {
            let text = words.borrow().clone();
            s.find(&text);
        },
    );
    let row = FlexRow::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_margin(BELOW)
        .add_flex(Box::new(field), 1.0)
        .add(Box::new(go));
    let s = state.clone();
    let files = text_button(
        fonts,
        &format!("{}   Add audio files from this device", fa::FOLDER),
        false,
        move || s.pick_files(),
    );
    let mut column = FlexColumn::new()
        .add(header(ui, "Add", width))
        .add(Box::new(row))
        .add(Box::new(files));
    column = notice(ui, column);
    if state.keeping() == Keeping::Account && state.search() == Search::default() {
        // Said before the first one is added: a private feed's address is a password.
        column = column.add(note(
            fonts,
            "Shows you add are kept in your account, with the addresses of any feeds you paste.",
        ));
    }

    let search = state.search();
    if search != Search::default() {
        column = found(ui, &search, column);
    } else {
        let (books, music) = (state.books_to_read(), state.game_music());
        if !books.is_empty() {
            let about = format!(
                "{} classic books, in a voice you pick. Search by title or author, or look \
                 through them.",
                books.len()
            );
            column = column
                .add(heading(fonts, READ_TO_YOU))
                .add(note(fonts, &about));
            column = some(ui, "to read".into(), &books, 4, column);
        }
        if !music.is_empty() {
            column = column.add(heading(fonts, "Music from our games"));
        }
        for album in &music {
            column = column.add(album_card(ui, album));
        }
    }
    ui.page("add", width, column)
}

/// Heads the books that are text, which this device makes the sound of.
const READ_TO_YOU: &str = "Read to you by this device";

/// A game's music, to add and open.
fn album_card(ui: &Ui, show: &Show) -> Box<dyn Widget> {
    let secs: f64 = show.episodes.iter().map(|e| e.secs).sum();
    let about = format!("{} tracks \u{b7} {}", show.episodes.len(), length(secs));
    let show = show.clone();
    found_card(ui, &Found { show, about })
}

/// Something found, to add and open.
fn found_card(ui: &Ui, Found { show, about }: &Found) -> Box<dyn Widget> {
    let state = &ui.state;
    let followed = state.library().show(&show.id).is_some();
    let icon = if followed { fa::CHECK } else { fa::PLUS };
    let (s, picked) = (state.clone(), show.clone());
    let open = move || s.follow(picked.clone());
    show_card(ui, show, about.clone(), icon, open)
}

/// The first `few` of `shows`, or all once asked for. `key` names the list.
fn some(ui: &Ui, key: String, shows: &[Found], few: usize, mut column: FlexColumn) -> FlexColumn {
    let shown = ui.shown.borrow().get(&key).copied().unwrap_or(few);
    for found in shows.iter().take(shown) {
        column = column.add(found_card(ui, found));
    }
    if shows.len() > shown {
        column = column.add(more(ui, key, shown + PAGE));
    }
    column
}

/// Who reads the book. Each can be heard first.
fn voices(ui: &Ui, show: &Show, mut column: FlexColumn) -> FlexColumn {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let now = voice_of(state.library().narrator(show));
    // Two voice choices per row.
    let (men, women) = VOICES.split_at(VOICES.len() / 2);
    for pair in men.iter().zip(women) {
        let mut row = FlexRow::new()
            .with_h_anchor(HAnchor::STRETCH)
            .with_gap(6.0)
            .with_margin(Insets::from_sides(0.0, 0.0, 6.0, 2.0));
        for voice in [pair.0, pair.1] {
            let (s, tap) = (state.clone(), state.clone());
            let icon = move || {
                if s.sampled() == Some(voice.id) {
                    (fa::STOP, theme::accent())
                } else {
                    (fa::PLAY, theme::text())
                }
            };
            let name = format!("Hear {}", voice.name);
            let hear = icon_button(fonts, 44.0, Some(theme::card()), icon, &name, move || {
                tap.sample_voice(voice.id)
            });
            let (s, id) = (state.clone(), show.id.clone());
            let pick = text_button(fonts, voice.name, voice == now, move || {
                s.set_voice(&id, voice.id)
            });
            row = row.add(Box::new(hear)).add_flex(Box::new(pick), 1.0);
        }
        column = column.add(Box::new(row));
    }
    column.add(note(
        fonts,
        &format!(
            "{}. {}. {}",
            now.name,
            now.about,
            if state.keeping() == Keeping::Guest {
                "Sign in from Library to preview or download voices (65 MB)."
            } else {
                "Press play beside a name to hear it. The voice model downloads on first use (65 MB)."
            }
        ),
    ))
}

/// What a search found: podcasts or books, whichever was last looked at.
fn found(ui: &Ui, search: &Search, mut column: FlexColumn) -> FlexColumn {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let books = ui.books.get();
    let read = state.books_to_read_named(&search.words);
    let mut tabs = FlexRow::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_gap(8.0)
        .with_margin(Insets::from_sides(0.0, 0.0, 12.0, 12.0));
    for (name, list, is_books) in [
        ("Podcasts", &search.podcasts, false),
        ("Books", &search.books, true),
    ] {
        let label = match list {
            SearchList::Found(shows) => {
                let more = if is_books { read.len() } else { 0 };
                format!("{name} ({})", shows.len() + more)
            }
            _ => name.into(),
        };
        let (s, chosen) = (state.clone(), Rc::clone(&ui.books));
        let tab = text_button(fonts, &label, is_books == books, move || {
            chosen.set(is_books);
            s.dismiss_notice();
        });
        tabs = tabs.add_flex(Box::new(tab), 1.0);
    }
    column = column.add(Box::new(tabs));
    let list = if books {
        if !read.is_empty() {
            column = column.add(heading(fonts, READ_TO_YOU));
        }
        column = some(
            ui,
            format!("to read {}", search.words),
            &read,
            FOUND,
            column,
        );
        column = column.add(heading(fonts, "Recorded by people")).add(note(
            fonts,
            "Audiobooks read by LibriVox's volunteers, free to hear.",
        ));
        &search.books
    } else {
        &search.podcasts
    };
    match list {
        SearchList::Looking => column.add(note(fonts, "Looking\u{2026}")),
        SearchList::Failed => column.add(note(fonts, "Couldn't search here just now.")),
        SearchList::Found(shows) if shows.is_empty() => {
            let column = if books && !read.is_empty() {
                column
            } else {
                column.add(dog(ui, 170.0))
            };
            column.add(note(fonts, "Nothing by that name."))
        }
        SearchList::Found(shows) => {
            let key = format!("{books} {}", search.words);
            some(ui, key, shows, FOUND, column)
        }
        SearchList::Empty => column,
    }
}
