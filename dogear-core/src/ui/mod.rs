//! The screens. The whole tree is built from the state for the size it has, and again when
//! either changes; scroll positions live outside it, so a rebuild doesn't lose your place.
//!
//! - [`rows`]: the rows and headings lists are made of.
//! - [`lists`]: home, the library, one show, and Add.
//! - [`playlists`]: a playlist, and putting songs in one.
//! - [`playing`]: the full player, and the bar and tabs under every other screen.

mod book_edge;
mod details;
pub mod kit;
pub mod lists;
mod page_slide;
pub mod playing;
pub mod playlists;
mod reader;
mod reading_layout;
pub mod rows;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use agg_gui::{FlexColumn, HAnchor, Insets, ScrollView, Size, VAnchor, Widget};

use crate::fonts::Fonts;
use crate::state::{AppState, Screen};
use crate::theme;

/// Widest a list grows on a large screen.
const CONTENT_WIDTH: f64 = 720.0;

/// What every screen builds with.
#[derive(Clone)]
pub struct Ui {
    pub state: AppState,
    reading: Rc<reading_layout::Reading>,
    pub fonts: Fonts,
    library_view: Rc<lists::LibraryView>,
    scrolls: Rc<RefCell<HashMap<String, Rc<Cell<f64>>>>>,
    /// The words in Add's box.
    pub words: Rc<RefCell<String>>,
    /// Whether Add shows the books it found, not the podcasts.
    pub books: Rc<Cell<bool>>,
    /// How much of a long list is shown, by its name, once more is asked for.
    pub shown: Rc<RefCell<HashMap<String, usize>>>,
    /// The show whose removal was tapped once, and when. Here because the screen is rebuilt
    /// every few seconds while something plays.
    pub sure: Rc<RefCell<(String, i64)>>,
    /// The playlist being changed, or empty.
    pub editing: Rc<RefCell<String>>,
}

impl Ui {
    /// `content` as a scrolling page that remembers where it was under `name`.
    pub fn page(&self, name: &str, width: f64, content: FlexColumn) -> Box<dyn Widget> {
        let offset = self
            .scrolls
            .borrow_mut()
            .entry(name.into())
            .or_default()
            .clone();
        let side = ((width - CONTENT_WIDTH) / 2.0).max(16.0);
        let content = content
            .with_h_anchor(HAnchor::STRETCH)
            .with_gap(0.0)
            .with_inner_padding(Insets::from_sides(side, side, 20.0, 28.0));
        Box::new(
            ScrollView::new(Box::new(content))
                .with_fade_color(theme::bg())
                .horizontal(false)
                .with_offset_cell(offset),
        )
    }
}

fn build_screen(ui: &Ui, size: Size) -> Box<dyn Widget> {
    let screen = ui.state.screen();
    if screen != Screen::Playing || ui.state.book_mode() == crate::state::BookMode::Listen {
        ui.reading.reset();
    }
    if screen == Screen::Cover {
        return book_edge::cover_page(ui, size);
    }
    if screen == Screen::Playing {
        return playing::build(ui, size);
    }
    let page = match &screen {
        Screen::Transcript(at) => details::transcript(ui, at, size.width),
        Screen::Details(at) => details::page(ui, at, size.width),
        Screen::Library => lists::library(ui, size.width),
        Screen::Add => lists::add(ui, size.width),
        Screen::Show(id) => lists::show(ui, id, size.width),
        Screen::Playlist(id) => playlists::playlist(ui, id, size.width),
        Screen::Songs(id) => playlists::songs(ui, id, size.width),
        Screen::AddTo(at) => playlists::add_to(ui, at, size.width),
        Screen::Home | Screen::Playing | Screen::Cover => lists::home(ui, size.width),
    };
    let mut column = FlexColumn::new()
        .with_gap(0.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::STRETCH)
        .with_background(theme::bg())
        .add_flex(page, 1.0);
    if let Some(bar) = playing::bar(ui) {
        column = column.add(bar);
    }
    Box::new(column.add(playing::tabs(ui)))
}

/// The root widget.
pub fn build_root(state: &AppState, fonts: &Fonts) -> Box<dyn Widget> {
    let ui = Ui {
        state: state.clone(),
        fonts: fonts.clone(),
        reading: Rc::default(),
        library_view: Rc::default(),
        scrolls: Rc::default(),
        words: Rc::default(),
        books: Rc::default(),
        shown: Rc::default(),
        sure: Rc::default(),
        editing: Rc::default(),
    };
    let (s, clock) = (state.clone(), state.clone());
    Box::new(kit::Fitted::new(
        move |size| {
            // Lists don't depend on the height, and must not be rebuilt when a phone's keyboard
            // changes it: that would take the focus from the box being typed in.
            let tall = matches!(s.screen(), Screen::Playing | Screen::Cover);
            let height = if tall { size.height as u64 } else { 0 };
            (s.version(), size.width as u64, height)
        },
        move |size| build_screen(&ui, size),
        move || clock.now_ms(),
    ))
}
