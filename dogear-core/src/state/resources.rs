//! Publisher metadata stays on the device. A directory refresh never changes the current audio.
use super::{AppState, Screen, Want};
use crate::{
    feed,
    model::{EpisodeRef, Show, Source},
    notes::{self, Resources, Transcript},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Default)]
pub(super) struct Cache {
    // Keep only the last feed, so browsing a large library doesn't retain all its HTML.
    feed: RefCell<(String, HashMap<String, Resources>)>,
    publisher: RefCell<HashMap<EpisodeRef, String>>,
    reading: RefCell<Option<(String, Option<Rc<str>>)>>,
}

impl AppState {
    pub(super) fn load_resources(&self, at: &EpisodeRef) {
        let library = self.library();
        let Some((show, episode)) = library.find(at) else {
            return;
        };
        if !matches!(show.source, Source::Feed | Source::Apple { .. })
            || notes::web(&show.id).is_none()
        {
            return;
        }
        let cached = self.0.resources.feed.borrow();
        if (cached.0 != show.id || !cached.1.contains_key(&at.episode))
            && !self
                .0
                .wants
                .borrow()
                .values()
                .any(|w| matches!(w,Want::Resources(id)|Want::Feed(id) if id==&show.id))
        {
            self.ask(Want::Resources(show.id.clone()), &show.id);
        }
        // Freakonomics points every item at its homepage. Ask its oEmbed service to
        // confirm the episode permalink instead of sending readers to a guessed URL.
        if show.id.trim_end_matches('/') == "https://feeds.simplecast.com/Y8lFbOT4"
            && !self.0.resources.publisher.borrow().contains_key(at)
            && !self
                .0
                .wants
                .borrow()
                .values()
                .any(|w| matches!(w,Want::Publisher(a,_) if a==at))
        {
            let slug = slug(&episode.title);
            if !slug.is_empty() {
                let url = format!("https://freakonomics.com/podcast/{slug}/");
                let lookup = format!(
                    "https://freakonomics.com/wp-json/oembed/1.0/embed?url={}",
                    crate::directory::encode(&url)
                );
                self.ask(Want::Publisher(at.clone(), url), &lookup);
            }
        }
    }

    pub(super) fn publisher_arrived(&self, at: EpisodeRef, url: String, text: Option<&str>) {
        let Some(data) = text.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        else {
            return;
        };
        let Some(title) = data["title"].as_str() else {
            return;
        };
        if self
            .library()
            .find(&at)
            .is_some_and(|(_, e)| slug(title.trim_end_matches(" - Freakonomics")) == slug(&e.title))
        {
            self.0
                .resources
                .publisher
                .borrow_mut()
                .insert(at, format!("{url}#transcript"));
        }
    }

    pub(super) fn read_resources(&self, id: &str, text: Option<&str>) -> Option<Show> {
        let mut entries = HashMap::new();
        let show = feed::read(text?, id, self.now_ms(), |key, data| {
            entries.insert(key.to_owned(), data);
        })?;
        if !matches!(self.screen(),Screen::Details(ref at) if at.show!=id) {
            self.0.resources.feed.replace((id.to_owned(), entries));
        }
        Some(show)
    }

    pub(crate) fn episode_notes(
        &self,
        at: &EpisodeRef,
        fallback: &str,
    ) -> (String, Option<Transcript>, Option<String>) {
        let cache = self.0.resources.feed.borrow();
        let empty = Resources::default();
        let data = if cache.0 == at.show {
            cache.1.get(&at.episode)
        } else {
            None
        }
        .unwrap_or(&empty);
        let (text, source) = notes::render(data, fallback);
        let transcript = source.or_else(|| {
            self.0
                .resources
                .publisher
                .borrow()
                .get(at)
                .map(|url| Transcript {
                    url: url.clone(),
                    inline: false,
                })
        });
        let page = notes::web(&data.page)
            .filter(|u| u.path() != "/" && transcript.as_ref().is_none_or(|t| t.url != u.as_str()))
            .map(Into::into);
        (text, transcript, page)
    }

    pub(crate) fn open_link(&self, address: &str) {
        if let Some(url) = notes::web(address) {
            self.0.platform.open_url(url.as_str());
        }
    }

    pub(crate) fn read_transcript(&self, at: &EpisodeRef, source: &Transcript) {
        if !source.inline {
            self.open_link(&source.url);
            return;
        }
        if notes::web(&source.url).is_none() {
            return;
        }
        if !self
            .0
            .resources
            .reading
            .borrow()
            .as_ref()
            .is_some_and(|(url, body)| url == &source.url && body.is_some())
        {
            self.0
                .resources
                .reading
                .replace(Some((source.url.clone(), None)));
            self.ask(Want::Transcript(source.url.clone()), &source.url);
        }
        // Only one transcript is cached. Back must never show its text under a previous title.
        self.0
            .behind
            .borrow_mut()
            .retain(|s| !matches!(s, Screen::Transcript(_)));
        self.open(Screen::Transcript(at.clone()));
    }

    pub(super) fn transcript_arrived(&self, url: &str, text: Option<&str>) {
        if let Some((current, body)) = &mut *self.0.resources.reading.borrow_mut() {
            if current == url {
                *body = text.and_then(notes::readable).map(Into::into);
            }
        }
    }

    pub(crate) fn transcript(&self) -> (String, Option<Rc<str>>, bool) {
        let (url, body) = self
            .0
            .resources
            .reading
            .borrow()
            .clone()
            .unwrap_or_default();
        let loading = self
            .0
            .wants
            .borrow()
            .values()
            .any(|w| matches!(w,Want::Transcript(u) if u==&url));
        (url, body, loading)
    }
}

fn slug(title: &str) -> String {
    title
        .to_ascii_lowercase()
        .replace(['’', '\''], "")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
