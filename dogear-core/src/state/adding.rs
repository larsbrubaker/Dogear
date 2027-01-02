//! Finding things to listen to, following them, and keeping their lists fresh.

use super::{AppState, Screen};
use crate::directory::{self, Found};
use crate::model::{Episode, Kind, Show, Source};
use crate::platform::{Fetched, PickedFile};
use crate::shelf;

/// A podcast's list is read again after this long.
const STALE_MS: i64 = 30 * 60 * 1000;
const AUDIO_ENDINGS: [&str; 9] = [
    "mp3", "m4a", "m4b", "aac", "ogg", "oga", "opus", "wav", "flac",
];

/// Why a page was asked for.
#[derive(Clone, Debug)]
pub(super) enum Want {
    Resources(String),
    Publisher(crate::model::EpisodeRef, String),
    Transcript(String),
    Podcasts(String),
    Books(String),
    /// A show's episodes from a directory.
    Listing(String),
    /// A followed show's own feed.
    Feed(String),
    /// An address the person pasted.
    Link(String),
    /// One of `crate::shelf`'s lists.
    Shelf(&'static str),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum SearchList {
    #[default]
    Empty,
    Looking,
    Found(Vec<Found>),
    Failed,
}

/// The Add screen's search: what was asked, and what came back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    pub words: String,
    pub podcasts: SearchList,
    pub books: SearchList,
}

/// `text` as a web address, if that is what was pasted.
fn address(text: &str) -> Option<String> {
    let text = text.trim();
    let rest = ["https://", "http://", "feed://", "podcast://", "pcast://"]
        .iter()
        .find_map(|scheme| text.strip_prefix(scheme))?;
    (rest.contains('.') && !rest.contains(char::is_whitespace)).then(|| format!("https://{rest}"))
}

fn file_name(address: &str) -> String {
    let path = address.split(['?', '#']).next().unwrap_or(address);
    let name = path.rsplit('/').next().unwrap_or(path);
    name.replace("%20", " ")
}

/// A file's name without its ending, for a title.
fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, end)) if AUDIO_ENDINGS.contains(&end.to_lowercase().as_str()) => stem,
        _ => name,
    }
}

fn is_audio_name(name: &str) -> bool {
    stem(name) != name
}

/// Order names the way people number them: 2 before 10.
fn natural(name: &str) -> Vec<(u64, String)> {
    let mut parts = Vec::new();
    let (mut number, mut words) = (String::new(), String::new());
    for c in name.to_lowercase().chars() {
        if c.is_ascii_digit() {
            if !words.is_empty() {
                parts.push((0, std::mem::take(&mut words)));
            }
            number.push(c);
        } else {
            if !number.is_empty() {
                parts.push((number.parse().unwrap_or(u64::MAX), String::new()));
                number.clear();
            }
            words.push(c);
        }
    }
    if !number.is_empty() {
        parts.push((number.parse().unwrap_or(u64::MAX), String::new()));
    }
    if !words.is_empty() {
        parts.push((0, words));
    }
    parts
}

/// What a set of files has in common at the start of their names: the book's title.
fn shared_title(names: &[&str]) -> String {
    let Some(first) = names.first() else {
        return String::new();
    };
    if names.len() == 1 {
        return (*first).to_string();
    }
    let shared = first
        .char_indices()
        .take_while(|(i, c)| {
            names
                .iter()
                .all(|n| n.get(*i..).is_some_and(|r| r.starts_with(*c)))
        })
        .map(|(_, c)| c)
        .collect::<String>();
    let mut title = shared.trim_end_matches(|c: char| !c.is_alphabetic());
    for word in ["chapter", "part", "disc", "track", "ch"] {
        let cut = title.len().saturating_sub(word.len());
        if title
            .get(cut..)
            .is_some_and(|end| end.eq_ignore_ascii_case(word))
        {
            title = title[..cut].trim_end_matches(|c: char| !c.is_alphanumeric());
            break;
        }
    }
    if title.chars().count() < 3 {
        "My files".into()
    } else {
        title.into()
    }
}

impl AppState {
    pub(super) fn ask(&self, want: Want, url: &str) {
        let ticket = self.0.next_ticket.replace(self.0.next_ticket.get() + 1);
        self.0.wants.borrow_mut().insert(ticket, want);
        self.0.platform.fetch(ticket, url);
    }

    pub fn search(&self) -> Search {
        self.0.search.borrow().clone()
    }

    /// Search for `text`, or add it if it is an address.
    pub fn find(&self, text: &str) {
        let words = text.trim();
        if words.is_empty() {
            return;
        }
        self.0.notice.replace(None);
        if let Some(url) = address(words) {
            self.0.search.replace(Search::default());
            if is_audio_name(&file_name(&url)) {
                self.add_link(&url);
            } else {
                self.tell("Reading that address\u{2026}");
                self.ask(Want::Link(url.clone()), &url);
            }
            return;
        }
        self.0.search.replace(Search {
            words: words.into(),
            podcasts: SearchList::Looking,
            books: SearchList::Looking,
        });
        self.ask(
            Want::Podcasts(words.into()),
            &directory::podcast_search_url(words),
        );
        self.ask(
            Want::Books(words.into()),
            &directory::book_search_url(words),
        );
        self.changed();
    }

    /// Follow a show and open it.
    pub fn follow(&self, show: Show) {
        let id = show.id.clone();
        self.0.library.borrow_mut().add_show(show);
        self.saved_change();
        self.refresh(&id);
        self.open(Screen::Show(id));
    }

    pub fn unfollow(&self, id: &str) {
        self.clear_previous_location(id);
        if self.current().is_some_and(|at| at.show == id) {
            self.let_go();
        }
        let Some(show) = self.0.library.borrow_mut().remove_show(id) else {
            return;
        };
        for episode in &show.episodes {
            if let Some(key) = episode.media.strip_prefix("file:") {
                self.0.platform.delete_file(key);
            }
        }
        if let Some(book) = show.read_aloud() {
            self.0.platform.forget_reading(book);
        }
        self.saved_change();
        self.back();
    }

    /// Whether a show's list is on its way.
    pub fn is_refreshing(&self, id: &str) -> bool {
        let wants = self.0.wants.borrow();
        wants
            .values()
            .any(|w| matches!(w, Want::Listing(s) | Want::Feed(s) if s == id))
    }

    /// Read a show's list again.
    pub fn refresh(&self, id: &str) {
        if self.is_refreshing(id) {
            return;
        }
        let source = self.library().show(id).map(|s| s.source.clone());
        match source {
            Some(Source::Apple { id: number }) => {
                self.ask(
                    Want::Listing(id.into()),
                    &directory::podcast_episodes_url(number),
                );
            }
            Some(Source::Archive { id: book }) => {
                self.ask(
                    Want::Listing(id.into()),
                    &directory::book_chapters_url(&book),
                );
            }
            Some(Source::Shelf { list, id: shelved }) => {
                self.ask(Want::Listing(id.into()), &shelf::parts_url(&list, &shelved));
            }
            Some(Source::Feed) => self.ask(Want::Feed(id.into()), id),
            Some(Source::Fixed) | None => {}
        }
    }

    /// Read again every podcast whose list is old, and any show whose list never arrived.
    pub fn refresh_stale(&self) {
        let now = self.now_ms();
        let stale: Vec<String> = self
            .library()
            .shows
            .iter()
            .filter(|s| {
                s.episodes.is_empty()
                    || s.refreshed_ms == 0
                    || (s.kind == Kind::Podcast && now - s.refreshed_ms > STALE_MS)
            })
            .map(|s| s.id.clone())
            .collect();
        for id in stale {
            self.refresh(&id);
        }
    }

    /// The answer to a fetch.
    pub fn fetched(&self, ticket: u64, answer: Fetched) {
        let Some(want) = self.0.wants.borrow_mut().remove(&ticket) else {
            return;
        };
        let now = self.now_ms();
        let text = match &answer {
            Fetched::Text(text) => Some(text.as_str()),
            _ => None,
        };
        let list = |shows: Option<Vec<Found>>| shows.map_or(SearchList::Failed, SearchList::Found);
        match want {
            Want::Resources(id) => {
                self.read_resources(&id, text);
            }
            Want::Publisher(at, url) => self.publisher_arrived(at, url, text),
            Want::Transcript(url) => self.transcript_arrived(&url, text),
            Want::Podcasts(words) => {
                let mut search = self.0.search.borrow_mut();
                if search.words == words {
                    search.podcasts = list(text.and_then(directory::podcasts));
                }
            }
            Want::Books(words) => {
                let mut search = self.0.search.borrow_mut();
                if search.words == words {
                    search.books = list(text.and_then(directory::books));
                }
            }
            Want::Listing(id) => {
                let source = self.library().show(&id).map(|s| s.source.clone());
                let episodes = text
                    .and_then(|text| match &source {
                        Some(Source::Archive { id: book }) => directory::book_chapters(text, book),
                        Some(Source::Shelf { list, .. }) => shelf::shows(text, list, now)
                            .and_then(|shows| shows.into_iter().find(|s| s.id == id))
                            .map(|show| {
                                self.credit(&show);
                                show.episodes
                            }),
                        _ => directory::podcast_episodes(text),
                    })
                    .filter(|list| !list.is_empty());
                match (episodes, source) {
                    (Some(episodes), _) => self.take_episodes(&id, episodes, now),
                    // Apple doesn't list it: try the show's own feed.
                    (None, Some(Source::Apple { .. })) => self.ask(Want::Feed(id.clone()), &id),
                    _ => self.no_answer(&id),
                }
            }
            Want::Feed(id) => match self.read_resources(&id, text) {
                Some(show) => self.take_episodes(&id, show.episodes, now),
                None => self.no_answer(&id),
            },
            Want::Shelf(list) => self.shelf_arrived(list, &answer),
            Want::Link(url) => match answer {
                Fetched::Audio => self.add_link(&url),
                Fetched::Text(text) => match self.read_resources(&url, Some(&text)) {
                    Some(show) => self.follow_read(show),
                    None => self.tell("That page isn't a podcast feed or a sound file."),
                },
                Fetched::Failed => {
                    self.tell("Couldn't read that address. It may be wrong, or it may not let other web pages read it.");
                }
            },
        }
        self.changed();
    }

    pub(super) fn take_episodes(&self, id: &str, episodes: Vec<Episode>, now: i64) {
        self.0.library.borrow_mut().refreshed(id, episodes, now);
        self.save();
    }

    fn no_answer(&self, id: &str) {
        // Quiet for a routine refresh; said where someone is waiting for the list.
        if self.screen() == Screen::Show(id.into()) {
            self.tell("Couldn't read this show's list just now.");
        }
    }

    /// Follow a show whose episodes are already read, and go to it unless you have moved on.
    fn follow_read(&self, show: Show) {
        let id = show.id.clone();
        self.0.library.borrow_mut().add_show(show);
        self.saved_change();
        if self.screen() == Screen::Add {
            self.open(Screen::Show(id));
        }
    }

    /// Add one linked sound file.
    fn add_link(&self, url: &str) {
        let name = file_name(url);
        let title = if stem(&name).is_empty() {
            "Linked audio"
        } else {
            stem(&name)
        }
        .to_string();
        let host = url.split('/').nth(2).unwrap_or_default().to_string();
        self.follow_read(Show {
            id: format!("link:{url}"),
            kind: Kind::Book,
            title: title.clone(),
            author: host,
            art: String::new(),
            source: Source::Fixed,
            speed: 1.0,
            voice: String::new(),
            episodes: vec![Episode {
                notes: None,
                id: "file".into(),
                title,
                media: url.into(),
                secs: 0.0,
                published_ms: 0,
            }],
            refreshed_ms: self.now_ms(),
        });
    }

    pub fn pick_files(&self) {
        self.0.platform.pick_files();
    }

    /// Files the person chose become one book, in the order they are numbered.
    pub fn files_picked(&self, mut files: Vec<PickedFile>) {
        if files.is_empty() {
            self.tell("Those files couldn't be added. This browser may be out of space.");
            return;
        }
        files.sort_by_key(|f| natural(&f.name));
        let names: Vec<&str> = files.iter().map(|f| stem(&f.name)).collect();
        let title = shared_title(&names);
        let episodes = files
            .iter()
            .map(|f| Episode {
                notes: None,
                id: f.key.clone(),
                title: stem(&f.name).into(),
                media: format!("file:{}", f.key),
                secs: 0.0,
                published_ms: 0,
            })
            .collect();
        self.follow_read(Show {
            id: format!("files:{}", self.now_ms()),
            kind: Kind::Book,
            title,
            author: "On this device".into(),
            art: String::new(),
            source: Source::Fixed,
            speed: 1.0,
            voice: String::new(),
            episodes,
            refreshed_ms: self.now_ms(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_sort_the_way_people_number_them() {
        let mut names = ["Part 10.mp3", "Part 2.mp3", "part 1.mp3"];
        names.sort_by_key(|n| natural(n));
        assert_eq!(names, ["part 1.mp3", "Part 2.mp3", "Part 10.mp3"]);
    }

    #[test]
    fn a_book_is_named_for_what_its_files_share() {
        assert_eq!(
            shared_title(&["Dune - Chapter 01", "Dune - Chapter 02"]),
            "Dune"
        );
        assert_eq!(shared_title(&["Émile 1", "Émile 2"]), "Émile");
        assert_eq!(shared_title(&["01 Intro", "02 Fall"]), "My files");
        assert_eq!(shared_title(&["Lecture"]), "Lecture");
    }

    #[test]
    fn tells_addresses_from_words() {
        assert_eq!(
            address(" feed://e.com/rss "),
            Some("https://e.com/rss".into())
        );
        assert_eq!(
            address("http://e.com/a.mp3"),
            Some("https://e.com/a.mp3".into())
        );
        assert_eq!(address("the daily"), None);
        assert!(is_audio_name(&file_name(
            "https://e.com/My%20Talk.MP3?token=1"
        )));
        assert_eq!(
            file_name("https://e.com/My%20Talk.mp3?token=1"),
            "My Talk.mp3"
        );
    }
}
