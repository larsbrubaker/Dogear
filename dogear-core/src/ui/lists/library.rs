use super::*;
use std::cell::RefCell;

#[derive(Default)]
pub(in crate::ui) struct LibraryView {
    words: Rc<RefCell<String>>,
    filter: Cell<usize>,
    folded: Cell<u8>,
    matches_folded: Cell<u8>,
    revision: Cell<u64>,
}

impl LibraryView {
    fn folds(&self) -> &Cell<u8> {
        if self.words.borrow().trim().is_empty() && self.filter.get() == 0 {
            &self.folded
        } else {
            &self.matches_folded
        }
    }
    fn refresh(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
        agg_gui::animation::request_layout();
    }
}

fn reset_results(ui: &Ui) {
    if let Some(offset) = ui.scrolls.borrow().get("library") {
        offset.set(0.);
    }
    ui.library_view.matches_folded.set(0);
    ui.library_view.refresh();
}

// Keep the editor mounted when the results change, including during dictation.
pub fn library(ui: &Ui, width: f64) -> Box<dyn Widget> {
    let changed = ui.clone();
    let field = search_field(
        ui,
        &ui.library_view.words,
        42,
        "Search library",
        move || reset_results(&changed),
        |_| {},
    );
    let side = ((width - crate::ui::CONTENT_WIDTH) / 2.).max(16.);
    let top = FlexColumn::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_inner_padding(Insets::from_sides(side, side, 16., 0.))
        .add(header(ui, "Library", width))
        .add(Box::new(field));
    let view = ui.library_view.clone();
    let clock = ui.state.clone();
    let ui = ui.clone();
    let results = crate::ui::kit::Fitted::new(
        move |_| (view.revision.get(), 0, 0),
        move |size| results(&ui, size.width),
        move || clock.now_ms(),
    );
    Box::new(
        FlexColumn::new()
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH)
            .add(Box::new(top))
            .add_flex(Box::new(results), 1.),
    )
}

fn section(
    ui: &Ui,
    column: FlexColumn,
    index: usize,
    title: &str,
    count: usize,
) -> (FlexColumn, bool) {
    let view = ui.library_view.clone();
    let bit = 1 << index;
    let closed = view.folds().get() & bit != 0;
    let label = format!(
        "{} {title} ({count})",
        if closed { "Expand" } else { "Collapse" }
    );
    let title = format!("{title}   {count}");
    let font = ui.fonts.bold.clone();
    let row = Painted::new(50., move |ctx, size| {
        draw_text(
            ctx,
            Style::new(&font, 17., theme::text()),
            &title,
            0.,
            25.,
            Align::Left,
        );
        let arrow = if closed {
            fa::CHEVRON_RIGHT
        } else {
            fa::CHEVRON_DOWN
        };
        draw_text(
            ctx,
            Style::new(&font, 15., theme::accent()),
            &arrow.to_string(),
            size.width - 12.,
            25.,
            Align::Center,
        );
    });
    let button = tappable(row, 10., &label, move || {
        view.folds().set(view.folds().get() ^ bit);
        view.refresh();
    });
    (column.add(Box::new(button)), !closed)
}

fn results(ui: &Ui, width: f64) -> Box<dyn Widget> {
    let view = &ui.library_view;
    let query = view.words.borrow().trim().to_lowercase();
    let filter = view.filter.get();
    let mut filters = FlexRow::new().with_h_anchor(HAnchor::STRETCH).with_gap(5.);
    for (i, (name, weight)) in [
        ("All", 0.75),
        ("Shows", 1.2),
        ("Books", 1.15),
        ("Music", 1.1),
        ("Lists", 0.95),
    ]
    .into_iter()
    .enumerate()
    {
        let ui = ui.clone();
        let fonts = ui.fonts.clone();
        filters = filters.add_flex(
            Box::new(text_button(&fonts, name, i == filter, move || {
                ui.library_view.filter.set(i);

                reset_results(&ui);
            })),
            weight,
        );
    }
    let mut column = FlexColumn::new().add(Box::new(filters));
    let library = ui.state.library();
    let mut found = false;
    for (index, kind, name) in [
        (1, Kind::Podcast, "Podcasts"),
        (2, Kind::Book, "Books and audio"),
        (3, Kind::Album, "Music"),
    ] {
        if filter != 0 && filter != index {
            continue;
        }
        let mut shows: Vec<_> = library
            .shows
            .iter()
            .filter(|s| {
                s.kind == kind
                    && (query.is_empty()
                        || s.title.to_lowercase().contains(&query)
                        || s.author.to_lowercase().contains(&query))
            })
            .collect();
        if shows.is_empty() {
            continue;
        }
        found = true;
        let open;
        (column, open) = section(ui, column, index, name, shows.len());
        if !open {
            continue;
        }
        shows.sort_by_cached_key(|s| s.title.to_lowercase());
        for show in shows {
            let (state, id) = (ui.state.clone(), show.id.clone());
            column = column.add(show_card(
                ui,
                show,
                show.author.clone(),
                fa::CHEVRON_RIGHT,
                move || state.open(Screen::Show(id.clone())),
            ));
        }
    }
    if filter == 0 || filter == 4 {
        let lists = library
            .playlists
            .iter()
            .filter(|p| p.name.to_lowercase().contains(&query))
            .count();
        if lists > 0
            || (query.is_empty()
                && (filter == 4
                    || library.shows.iter().any(|s| s.kind == Kind::Album)
                    || !ui.state.game_music().is_empty()))
        {
            found = true;
            let open;
            (column, open) = section(ui, column, 4, "Playlists", lists);
            if open {
                column = playlists::part(ui, column, &query);
            }
        }
    }
    if !found {
        if filter == 0 && query.is_empty() {
            column = column.add(dog(ui, 160.)).add(note(
                &ui.fonts,
                "The shows and books you add are kept here.",
            ));
        } else {
            column = column.add(note(&ui.fonts, "No matches. Try another search or filter."));
        }
    }
    drop(library);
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
