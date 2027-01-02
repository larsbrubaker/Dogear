//! Headless UI tests: the real widget tree painted into a software framebuffer at the sizes it
//! is used at, with taps sent through the `App` entry points the shell uses.
//!
//! `DOGEAR_SNAPSHOT_DIR=dir cargo test --test ui` also writes each screen there as a PNG.

use std::rc::Rc;

use agg_gui::{App, Framebuffer, GfxCtx, Key, Modifiers, MouseButton, Size};
use dogear_core::model::{Episode, EpisodeRef, Kind, Library, Progress, Show, Source};
use dogear_core::platform::{Fetched, RecordingPlatform};
use dogear_core::{build_app, install_theme_and_fonts, AppState, Screen};

const NOW: i64 = 1_798_718_400_000;
const PHONE: Size = Size::new(390.0, 844.0);
const SMALL: Size = Size::new(320.0, 568.0);
const DESKTOP: Size = Size::new(1280.0, 800.0);
fn show(id: &str, title: &str, author: &str, kind: Kind, episodes: &[&str]) -> Show {
    Show {
        id: id.into(),
        kind,
        title: title.into(),
        author: author.into(),
        art: String::new(),
        source: Source::Feed,
        speed: 1.0,
        voice: String::new(),
        episodes: episodes
            .iter()
            .enumerate()
            .map(|(i, title)| Episode {
                notes: None,
                id: format!("e{i}"),
                title: (*title).into(),
                media: format!("https://e.com/{id}/{i}.mp3"),
                secs: 2900.0 + 400.0 * i as f64,
                published_ms: if kind == Kind::Book {
                    0
                } else {
                    NOW - (i as i64 + 1) * 86_400_000
                },
            })
            .collect(),
        refreshed_ms: NOW,
    }
}

fn sample() -> Library {
    let mut lib = Library::default();
    lib.add_show(show(
        "sea",
        "The Harbor Hour",
        "Ann Lee",
        Kind::Podcast,
        &[
            "Why the tide tables are wrong, and who fixes them",
            "Fog",
            "A lighthouse with no light",
        ],
    ));
    lib.add_show(show(
        "holmes",
        "The Adventures of Sherlock Holmes",
        "Sir Arthur Conan Doyle",
        Kind::Book,
        &[
            "A Scandal in Bohemia",
            "The Red-Headed League",
            "A Case of Identity",
        ],
    ));
    lib.add_show(show(
        "eng",
        "Small Engines",
        "Workshop Radio",
        Kind::Podcast,
        &["Carburetors", "Two strokes or four"],
    ));
    let mut hear = |show: &str, i: usize, pos: f64, done: bool, ago: i64| {
        let progress = Progress {
            pos,
            secs: 2900.0,
            done,
            at_ms: NOW - ago,
        };
        lib.set_progress(&EpisodeRef::new(show, &format!("e{i}")), progress);
    };
    hear("sea", 0, 1100.0, false, 1000);
    hear("holmes", 0, 0.0, true, 90_000);
    hear("holmes", 1, 2000.0, false, 80_000);
    hear("eng", 1, 300.0, false, 900_000);
    lib.queue = vec![EpisodeRef::new("eng", "e0")];
    lib.current = Some(EpisodeRef::new("sea", "e0"));
    lib
}

struct Harness {
    state: AppState,
    platform: Rc<RecordingPlatform>,
    app: App,
    size: Size,
}

impl Harness {
    fn new(size: Size, library: Library) -> Self {
        let fonts = install_theme_and_fonts(1.0).expect("bundled fonts load");
        let platform = Rc::new(RecordingPlatform::default());
        platform.now.set(NOW);
        platform.saved.replace(Some(library.to_json()));
        let state = AppState::new(platform.clone());
        let app = build_app(&state, &fonts);
        let mut h = Self {
            state,
            platform,
            app,
            size,
        };
        h.frame();
        h
    }

    fn frame(&mut self) -> Vec<u8> {
        self.app.layout(self.size);
        let mut fb = Framebuffer::new(self.size.width as u32, self.size.height as u32);
        let mut ctx = GfxCtx::new(&mut fb);
        self.app.paint(&mut ctx);
        drop(ctx);
        fb.pixels_flipped()
    }

    /// Tap at a point measured from the top left.
    fn tap(&mut self, x: f64, y: f64) {
        self.app.on_mouse_move(x, y);
        self.app
            .on_mouse_down(x, y, MouseButton::Left, Modifiers::default());
        self.app
            .on_mouse_up(x, y, MouseButton::Left, Modifiers::default());
        self.frame();
    }

    fn check(&mut self, name: &str) {
        let pixels = self.frame();
        let colours: std::collections::HashSet<_> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .step_by(7)
            .map(|p| [p[0] >> 3, p[1] >> 3, p[2] >> 3])
            .collect();
        assert!(colours.len() > 10, "{name} looks blank at {:?}", self.size);
        if let Ok(dir) = std::env::var("DOGEAR_SNAPSHOT_DIR") {
            let (w, h) = (self.size.width as u32, self.size.height as u32);
            let png = agg_gui::encode_png_rgba_at_density(&pixels, w, h, 1).expect("encodes");
            std::fs::write(format!("{dir}/{name}-{w}x{h}.png"), png).expect("writes");
        }
    }
}

#[test]
fn every_screen_paints_at_every_size() {
    for size in [PHONE, SMALL, DESKTOP] {
        let mut h = Harness::new(size, sample());
        h.check("home");
        h.state.open_tab(Screen::Library);
        h.check("library");
        h.state.open(Screen::Show("holmes".into()));
        h.check("show");
        h.state.open(Screen::Playing);
        h.check("playing");
        h.state.play(&EpisodeRef::new("holmes", "e1"));
        h.state.open(Screen::Playing);
        h.check("playing-book");
        h.state.open_tab(Screen::Add);
        h.state.find("sherlock");
        let asked = h.platform.fetches.take();
        h.state.fetched(asked[1].0, Fetched::Text(r#"{"response":{"docs":[{"identifier":"a","title":"The Adventures of Sherlock Holmes","creator":"Sir Arthur Conan Doyle"}]}}"#.into()));
        h.check("add");
        // The Books tab, right half of the row under the two boxes.
        h.tap(size.width / 2.0 + 60.0, 230.0);
        h.check("add-books");
        Harness::new(size, Library::default()).check("empty");
    }
}

/// The cross in the search box empties it and leaves it ready for the next words.
#[test]
fn the_search_box_can_be_cleared() {
    let mut h = Harness::new(PHONE, Library::default());
    h.state.open_tab(Screen::Add);
    h.frame();
    let empty = h.frame();
    let cross = (PHONE.width - 16.0 - 48.0 - 24.0, 100.0);
    h.tap(100.0, 100.0);
    let type_in = |h: &mut Harness, words: &str| {
        for c in words.chars() {
            h.app.on_key_down(Key::Char(c), Modifiers::default());
        }
        h.frame()
    };
    assert!(type_in(&mut h, "dune") != empty, "nothing was typed");
    h.tap(cross.0, cross.1);
    h.frame();
    type_in(&mut h, "emma");
    h.app.on_key_down(Key::Enter, Modifiers::default());
    assert_eq!(h.state.search().words, "emma");
}

#[test]
fn tapping_what_you_were_in_the_middle_of_resumes_it() {
    let mut h = Harness::new(PHONE, sample());
    // The second row of Continue, the book: its card leads to the book's page.
    let y = 20.0 + 68.0 + 92.0 + 42.0;
    h.tap(150.0, y);
    assert_eq!(h.state.screen(), Screen::Show("holmes".into()));
    assert!(h.platform.last_track().is_none());
    h.state.back();
    h.frame();
    h.tap(PHONE.width - 16.0 - 44.0 - 24.0, y);
    let track = h.platform.last_track().expect("something plays");
    assert_eq!(track.title, "The Red-Headed League");
    assert_eq!(track.start, 1997.0);
}

/// The screen may be rebuilt at any time, once sound starts for one.
#[test]
fn a_change_between_press_and_release_does_not_lose_the_tap() {
    let mut h = Harness::new(PHONE, sample());
    h.state.play(&EpisodeRef::new("eng", "e1"));
    h.frame();
    let (x, y) = (PHONE.width / 2.0, PHONE.height - 28.0);
    h.app.on_mouse_move(x, y);
    h.app
        .on_mouse_down(x, y, MouseButton::Left, Modifiers::default());
    h.state.audio_playing();
    h.frame();
    h.app
        .on_mouse_up(x, y, MouseButton::Left, Modifiers::default());
    assert_eq!(h.state.screen(), Screen::Library);
}

/// Removing takes two taps, and the screen is rebuilt every few seconds while something plays.
#[test]
fn a_show_is_removed_by_two_taps_with_a_rebuild_between() {
    let mut library = sample();
    library.shows.retain(|s| s.kind == Kind::Book);
    let id = library.shows[0].id.clone();
    library.shows[0].episodes.truncate(1);
    let mut h = Harness::new(Size::new(390.0, 1000.0), library);
    h.state.open(Screen::Show(id.clone()));
    h.frame();
    let all: Vec<f64> = (300..900).step_by(20).map(f64::from).collect();
    // Below the one chapter is the button, and nothing else.
    let y = *all
        .iter()
        .rev()
        .find(|y| {
            h.platform.now.set(h.platform.now.get() + 60_000);
            h.tap(195.0, **y);
            h.tap(195.0, **y);
            h.state.library().shows.is_empty()
        })
        .expect("a button that removes it");
    let show = sample().shows.into_iter().find(|s| s.id == id).unwrap();
    h.state.follow(Show {
        episodes: show.episodes[..1].to_vec(),
        ..show
    });
    h.frame();
    h.tap(195.0, y);
    h.state.look_for_books();
    h.state.dismiss_notice();
    h.frame();
    h.tap(195.0, y);
    assert!(h.state.library().shows.is_empty(), "the second tap counts");
}

/// What the page comes with is offered on Add, can be added there, and paints.
#[test]
fn shelves_paint_and_can_be_added_from() {
    let shelf = |kind: &str, media: &str, id: &str, title: &str, about: &str| {
        format!(
            r#"{{"shows":[{{"id":"{id}","kind":"{kind}","title":"{title}","author":"{about}","episodes":[
            {{"id":"1","title":"One","media":"{media}1","secs":1100}},{{"id":"2","title":"Two","media":"{media}2","secs":900}}]}}]}}"#
        )
    };
    for size in [PHONE, SMALL, DESKTOP] {
        let mut h = Harness::new(size, Library::default());
        h.state.look_for_books();
        h.state.look_for_music();
        h.state.look_for_music();
        let asked = h.platform.fetches.take();
        assert_eq!(asked.len(), 2);
        let book = shelf(
            "book",
            "read:mc/",
            "mc",
            "The Count of Monte Cristo",
            "Alexandre Dumas",
        );
        let music = shelf(
            "album",
            "/m/",
            "all",
            "All our games' music",
            "Great Friends Games",
        );
        let many: Vec<String> = ["Alice", "Bleak House", "Candide", "Dracula", "Emma"]
            .iter()
            .map(|t| format!(r#",{{"id":"{t}","kind":"book","title":"{t}","author":"A. Writer","secs":30000}}"#))
            .collect();
        let books = book.replacen("}]}", &format!("}}]}}{}", many.concat()), 1);
        h.state.fetched(asked[0].0, Fetched::Text(books));
        h.state.fetched(asked[1].0, Fetched::Text(music));
        h.state.open_tab(Screen::Add);
        h.check("shelves");
        h.state.follow(h.state.books_to_read().remove(0).show);
        h.check("read-aloud");
        h.state.follow(h.state.game_music().remove(0));
        h.check("album");
        h.state.open_tab(Screen::Library);
        h.check("library-music");
        let album = h.state.game_music().remove(0);
        let song = EpisodeRef::new(&album.id, "1");
        let id = h.state.new_playlist();
        h.state.open_playlist(&id);
        h.check("playlist-empty");
        h.state.open(Screen::Songs(id.clone()));
        h.state.toggle_song(&id, &song);
        h.check("playlist-pick");
        h.state.toggle_song(&id, &EpisodeRef::new(&album.id, "2"));
        h.state.back();
        h.state.play_in(&id, &song);
        h.check("playlist");
        // The button at the top right.
        h.tap(size.width.midpoint(size.width.min(720.0)) - 60.0, 42.0);
        h.check("playlist-edit");
        h.state.open(Screen::AddTo(song));
        h.check("playlist-add-to");
        h.state.open_tab(Screen::Library);
        h.check("library-playlists");
        h.state.open_tab(Screen::Add);
        h.frame();
        // Found by name, apart from what people recorded.
        h.state.find("monte cristo");
        h.frame();
        let asked = h.platform.fetches.take();
        let books = asked.iter().find(|(_, url)| url.contains("archive.org"));
        h.state.fetched(books.unwrap().0, Fetched::Text(r#"{"response":{"docs":[{"identifier":"a","title":"The Count of Monte Cristo","creator":"Alexandre Dumas","runtime":"54:16:11","description":"LibriVox recording. Read by David Clarke. Le Comte"}]}}"#.into()));
        h.frame();
        h.tap(size.width / 2.0 + 60.0, 230.0);
        h.check("books-both");
    }
}

/// Nothing on any screen may bring the app down, whatever is playing. A state change made while
/// the library is still being read does exactly that, and leaves the app dead until a reload.
#[test]
fn a_tap_anywhere_is_safe_while_something_plays() {
    let size = PHONE;
    let screens = [
        Screen::Home,
        Screen::Library,
        Screen::Show("holmes".into()),
        Screen::Playing,
        Screen::Add,
    ];
    let mut calls = Vec::new();
    for screen in screens {
        let mut h = Harness::new(size, sample());
        for y in (12..size.height as usize).step_by(24) {
            for x in (12..size.width as usize).step_by(24) {
                // Back to the start of things, whatever the last tap did.
                if h.state.library().shows.len() < 3 {
                    h = Harness::new(size, sample());
                }
                h.state.open_tab(screen.clone());
                h.state.play(&EpisodeRef::new("holmes", "e1"));
                h.state.audio_playing();
                h.state.audio_time(500.0, 2900.0);
                h.app.layout(size);
                h.app.on_mouse_move(x as f64, y as f64);
                for down in [true, false] {
                    let (x, y, left) = (x as f64, y as f64, MouseButton::Left);
                    if down {
                        h.app.on_mouse_down(x, y, left, Modifiers::default());
                    } else {
                        h.app.on_mouse_up(x, y, left, Modifiers::default());
                    }
                }
                h.app.layout(size);
                h.state.audio_time(501.0, 2900.0);
                h.state.audio_paused();
            }
        }
        calls.extend(h.platform.calls.take());
    }
    for name in ["seek", "pause", "speed"] {
        assert!(
            calls.iter().any(|call| call.contains(name)),
            "no tap reached a button that asks for {name}"
        );
    }
}

#[test]
fn book_modes_paint_and_turn_pages() {
    use dogear_core::state::BookMode;
    for size in [PHONE, SMALL, DESKTOP] {
        let mut lib = sample();
        let book = lib.show_mut("holmes").unwrap();
        book.source = Source::Shelf {
            list: dogear_core::shelf::BOOKS.into(),
            id: "holmes".into(),
        };
        let mut h = Harness::new(size, lib);
        h.state.read_book(&EpisodeRef::new("holmes", "e0"));
        h.frame();
        h.state.chapter_text(1,vec![
            "I had called upon my friend, Mr. Sherlock Holmes, one day in the autumn of last year and found him in deep conversation with a very stout, florid-faced, elderly gentleman with fiery red hair.".into(),
            "With an apology for my intrusion, I was about to withdraw when Holmes pulled me abruptly into the room and closed the door behind me.".into(),
            "“You could not possibly have come at a better time, my dear Watson,” he said.".into(),
            "“I was afraid that you were engaged.”".into(),
            "“So I am. Very much so.”".into(),
            "“Then I can wait in the next room.”".into(),
            "“Not at all. This gentleman, Mr. Wilson, has been my partner and helper in many of my most successful cases.”".repeat(12)
        ]);
        h.check("reader");
        if size == PHONE {
            h.tap(330., size.height - 70.);
            assert!(h.state.position() > 0.);
            h.app.on_mouse_move(65., 350.);
            h.app
                .on_mouse_down(65., 350., MouseButton::Left, Modifiers::default());
            h.app.on_mouse_move(270., 355.);
            h.app
                .on_mouse_up(270., 355., MouseButton::Left, Modifiers::default());
            h.frame();
            assert_eq!(h.state.position(), 0.);
        }
        h.tap(size.width / 2., 100.);
        assert_eq!(h.state.book_mode(), BookMode::Along);
        h.state.audio_readying(Some(47));
        h.check("voice-download");
        h.state.audio_playing();
        h.state.narrated_time(400., 2900., Some(1.25));
        h.check("along");
        if size == PHONE {
            gestures::check_highlight(&mut h);
        }
        h.state.set_book_mode(BookMode::Listen);
        h.check("listen");
    }
}

#[test]
fn book_edge_previews_then_jumps_and_returns() {
    let mut h = Harness::new(PHONE, sample());
    let at = EpisodeRef::new("holmes", "e1");
    h.state.play(&at);
    h.state.audio_playing();
    h.state.audio_time(500., 2900.);
    h.state.open(Screen::Playing);
    h.frame();
    h.tap(67., 746.);
    assert_eq!(h.state.speed(), 0.9);
    h.app.on_mouse_move(220., 465.);
    h.app
        .on_mouse_down(220., 465., MouseButton::Left, Modifiers::default());
    h.app.on_mouse_move(335., 466.);
    h.check("edge-preview");
    assert_eq!(h.state.current(), Some(at.clone()));
    assert_eq!(h.state.position(), 500.);
    h.app
        .on_mouse_up(335., 466., MouseButton::Left, Modifiers::default());
    h.check("edge-jumped");
    assert_eq!(h.state.current().unwrap().episode, "e2");
    assert_eq!(h.state.previous_location(), Some(2));
    h.tap(321., 40.);
    assert_eq!(h.state.current(), Some(at));
    assert_eq!(h.state.position(), 500.);
    assert!(h.state.is_playing());
}

#[test]
fn reader_cover_and_both_appearances() {
    use agg_gui::ThemePreference;
    let mut lib = sample();
    lib.show_mut("holmes").unwrap().source = Source::Shelf {
        list: dogear_core::shelf::BOOKS.into(),
        id: "holmes".into(),
    };
    let mut h = Harness::new(PHONE, lib);
    assert_eq!(h.state.theme_preference(), ThemePreference::System);
    h.state.read_book(&EpisodeRef::new("holmes", "e1"));
    h.frame();
    h.state.chapter_text(
        1,
        vec!["The light of the lantern fell upon the page. ".repeat(40)],
    );
    for (name, pref) in [
        ("light", ThemePreference::Light),
        ("dark", ThemePreference::Dark),
    ] {
        h.state.set_theme(pref);
        h.state.system_theme_changed();
        assert_eq!(
            agg_gui::theme::current_visuals().is_dark(),
            pref == ThemePreference::Dark
        );
        h.check(name);
    }
    h.state.turn_page(0.);
    h.frame();
    let pos = h.state.position();
    h.tap(195., 400.);
    h.platform.now.set(NOW + 400);
    h.frame();
    assert_eq!(h.state.position(), pos);
    h.tap(354., 400.);
    let next = h.state.position();
    assert!(next > pos);
    h.tap(37., 400.);
    assert_eq!(h.state.position(), pos);
    h.app
        .on_mouse_down(354., 400., MouseButton::Left, Modifiers::default());
    h.app
        .on_mouse_up(56., 400., MouseButton::Left, Modifiers::default());
    h.frame();
    assert_eq!(h.state.position(), next);
    h.tap(37., 400.);
    h.tap(195., 400.);
    h.platform.now.set(NOW + 800);
    h.frame();
    h.tap(50., 160.);
    assert_eq!(h.state.screen(), Screen::Cover);
    h.check("cover");
    h.tap(160., 360.);
    assert_eq!(h.state.screen(), Screen::Playing);
    assert_eq!(h.state.position(), pos);
}

#[test]
fn mini_player_book_label_stays_put_as_chapter_percent_changes() {
    // Keep the whole book below 1% while the third chapter plays through.
    let mut library = Library::default();
    let mut book = show(
        "long",
        "Long book",
        "Author",
        Kind::Book,
        &["One", "Two", "Three", "Four"],
    );
    for (episode, secs) in book.episodes.iter_mut().zip([10., 10., 100., 20000.]) {
        episode.secs = secs;
    }
    library.add_show(book);
    let mut h = Harness::new(SMALL, library);
    h.state.play(&EpisodeRef::new("long", "e2"));
    h.state.open_tab(Screen::Home);
    h.state.audio_playing();
    let mut suffix = None;
    for percent in [7, 9, 10, 11, 88, 99, 100] {
        h.state.audio_time(percent as f64, 100.);
        assert_eq!(h.state.book_line(h.state.position()).unwrap().1, "Book <1%");
        h.check(&format!("mini-{percent}"));
        let pixels = h.frame();
        let row: Vec<_> = pixels
            .as_chunks::<{ 320 * 4 }>()
            .0
            .iter()
            .skip(568 - 94)
            .take(18)
            .flat_map(|line| line[150 * 4..249 * 4].iter().copied())
            .collect();
        assert!(
            row.as_chunks::<4>().0.iter().any(|px| px[..] != row[..4]),
            "missing book label"
        );
        assert!(
            suffix.get_or_insert_with(|| row.clone()) == &row,
            "moved at {percent}%"
        );
    }
}

#[test]
fn standalone_site_links_to_the_catalog_from_each_main_tab() {
    for size in [SMALL, PHONE, DESKTOP] {
        let mut h = Harness::new(size, sample());
        let x = size.width / 2.0 + (size.width / 2.0).min(360.0) - 60.0;
        h.tap(x, 40.);
        assert!(!h.platform.calls.take().iter().any(|c| c == "open catalog"));
        h.platform.own_address.set(true);
        for screen in [Screen::Library, Screen::Add, Screen::Home] {
            h.state.open_tab(screen);
            h.check("catalog");
            h.tap(x, 40.);
            assert!(h.platform.calls.take().iter().any(|c| c == "open catalog"));
        }
    }
}

#[test]
fn podcast_cards_open_notes_without_starting_playback() {
    let mut lib = sample();
    lib.show_mut("sea").unwrap().episodes[0].notes =
        Some("An interview about forecasting the tides.\nSources and further reading".into());
    let mut h = Harness::new(PHONE, lib);
    h.state.open(Screen::Show("sea".into()));
    h.check("podcast-list");
    let at = EpisodeRef::new("sea", "e0");
    h.tap(100., 320.);
    assert_eq!(h.state.screen(), Screen::Details(at.clone()));
    h.check("details");
    assert!(h.platform.last_track().is_none());
    h.tap(42., 42.);
    assert_eq!(h.state.screen(), Screen::Show("sea".into()));
    h.tap(262., 320.);
    assert!(h.platform.last_track().is_some());
    h.state.open(Screen::Playing);
    h.check("podcast-player");
    h.tap(150., 788.);
    assert_eq!(h.state.screen(), Screen::Details(at.clone()));
    assert!(h.state.is_playing());
    h.tap(154., 112.);
    assert_eq!(h.state.screen(), Screen::Show("sea".into()));
    h.tap(100., 408.);
    assert_eq!(
        h.state.screen(),
        Screen::Details(EpisodeRef::new("sea", "e1"))
    );
    assert_eq!(h.state.current(), Some(at));
    assert!(h.state.is_playing());
}

#[test]
fn opening_a_saved_podcast_without_notes_fetches_only_metadata() {
    let mut library = sample();
    library.show_mut("sea").unwrap().source = Source::Apple { id: 42 };
    let mut h = Harness::new(SMALL, library);
    h.platform.fetches.take();
    h.tap(80., 125.);
    let at = EpisodeRef::new("sea", "e0");
    assert_eq!(h.state.screen(), Screen::Details(at.clone()));
    let requests = h.platform.fetches.take();
    assert_eq!(requests.len(), 1);
    let (ticket, url) = &requests[0];
    assert_eq!(url, &dogear_core::directory::podcast_episodes_url(42));
    h.state.fetched(*ticket,Fetched::Text(r#"{"results":[{"wrapperType":"podcastEpisode","episodeGuid":"e0","episodeUrl":"https://example.org/audio","trackName":"Tides","description":"Notes from the publisher"}]}"#.into()));
    h.check("old-podcast-details");
    assert!(h.platform.last_track().is_none());
    let saved = Library::from_json(&h.state.library().to_json()).unwrap();
    assert_eq!(
        saved.find(&at).unwrap().1.notes.as_deref(),
        Some("Notes from the publisher")
    );
}

#[test]
fn open_publisher_links_and_transcript_from_directory_episode() {
    let id = "https://feeds.example.org/show";
    let mut lib = sample();
    let mut pod = show(id, "Talks", "A", Kind::Podcast, &["A conversation"]);
    pod.episodes[0].notes = Some("A guest".into());
    // Apple can use a different GUID for the identical audio enclosure.
    pod.episodes[0].media = "https://example.org/audio.mp3".into();
    pod.source = Source::Apple { id: 55 };
    lib.add_show(pod);
    let mut h = Harness::new(PHONE, lib);
    let at = EpisodeRef::new(id, "e0");
    h.state.open(Screen::Details(at.clone()));
    let (ticket, url) = h.platform.fetches.take().pop().unwrap();
    assert_eq!(url, id);
    h.state.fetched(ticket,Fetched::Text(r#"<rss><channel><item><guid>publisher-guid</guid><title>Talk</title>
      <description><![CDATA[<p><a href="https://guest.example.org/">Guest website</a> and notes</p>]]></description>
      <podcast:transcript url="https://example.org/words.vtt" type="text/vtt"/>
      <enclosure url="https://example.org/audio.mp3"/></item></channel></rss>"#.into()));
    h.check("linked");
    assert!(h.platform.fetches.take().is_empty());
    h.tap(65., 424.);
    assert!(h
        .platform
        .take_calls()
        .iter()
        .any(|call| call == "open https://guest.example.org/"));
    h.tap(174., 330.);
    assert_eq!(h.state.screen(), Screen::Transcript(at.clone()));
    let (ticket, url) = h.platform.fetches.take().pop().unwrap();
    assert_eq!(url, "https://example.org/words.vtt");
    h.state.fetched(
        ticket,
        Fetched::Text("WEBVTT\n\n00:00.000 --> 00:02.000\nOpening remarks".into()),
    );
    h.check("transcript");
    h.tap(43., 40.);
    assert_eq!(h.state.screen(), Screen::Details(at));
    assert!(h.platform.fetches.take().is_empty());
    assert!(h.platform.last_track().is_none());
}

#[test]
fn publisher_transcript_requires_a_matching_page() {
    let id = "https://feeds.simplecast.com/Y8lFbOT4";
    let mut lib = sample();
    let mut pod = show(
        id,
        "Freakonomics Radio",
        "A",
        Kind::Podcast,
        &["“What’s Next?”"],
    );
    pod.episodes[0].notes = Some("A question".into());
    lib.add_show(pod);
    let mut h = Harness::new(PHONE, lib);
    let at = EpisodeRef::new(id, "e0");
    for title in ["Other", "What’s Next?"] {
        h.state.open(Screen::Details(at.clone()));
        let (ticket, url) = h
            .platform
            .fetches
            .take()
            .into_iter()
            .find(|(_, u)| u.contains("oembed"))
            .unwrap();
        assert!(url.contains("whats-next"));
        h.state.fetched(
            ticket,
            Fetched::Text(format!(r#"{{"title":"{title} - Freakonomics"}}"#)),
        );
        h.frame();
        h.tap(80., 328.);
        let opened = h
            .platform
            .take_calls()
            .iter()
            .any(|c| c == "open https://freakonomics.com/podcast/whats-next/#transcript");
        assert_eq!(opened, title != "Other");
        h.state.back();
    }
}

#[test]
fn directory_url_is_tappable_before_and_without_rss() {
    let id = "https://example.org/feed";
    let mut pod = show(id, "News", "A", Kind::Podcast, &["Ideas"]);
    pod.source = Source::Apple { id: 55 };
    let url = "https://open.spotify.com/episode/1ECq9QWjnzzGurICB7tuST";
    let pad = "\u{2060}".repeat(4);
    pod.episodes[0].notes = Some(format!("Spotify: {pad}{url}{pad}"));
    let mut lib = Library::default();
    lib.add_show(pod);
    let mut h = Harness::new(PHONE, lib);
    h.state.open(Screen::Details(EpisodeRef::new(id, "e0")));
    let (ticket, _) = h.platform.fetches.take().pop().unwrap();
    h.check("url-before");
    h.tap(149., 392.);
    assert!(h.platform.take_calls().contains(&format!("open {url}")));
    h.state.fetched(ticket, Fetched::Failed);
    h.check("url-after");
    h.tap(68., 418.);
    assert!(h.platform.take_calls().contains(&format!("open {url}")));
    assert!(h.platform.last_track().is_none());
}

#[test]
fn external_transcript_matches_the_episode_and_never_autoplays() {
    let id = "https://anchor.fm/s/f7cac464/podcast/rss";
    let mut pod = show(
        id,
        "The AI Daily Brief",
        "A",
        Kind::Podcast,
        &["15 AI Ideas That Will Define 2027"],
    );
    pod.episodes[0].published_ms = dogear_core::dates::parse_iso("2026-12-31T17:00:00Z").unwrap();
    pod.episodes[0].notes = Some("Episode summary".into());
    let mut lib = Library::default();
    lib.add_show(pod);
    let mut h = Harness::new(PHONE, lib);
    h.state.open(Screen::Details(EpisodeRef::new(id, "e0")));
    h.frame();
    h.tap(130., 328.);
    assert!(h.platform.take_calls().contains(&"open https://podcasts.whipscribe.com/the-ai-daily-brief-artificial-intelligence-news-and-analysis/15-ai-ideas-that-will-define-2027".into()));
    assert!(h.platform.last_track().is_none());
}

#[path = "ui/gestures.rs"]
mod gestures;

#[path = "ui/library.rs"]
mod library;
