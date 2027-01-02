//! Reading a podcast feed (RSS 2.0 with Apple's `itunes:` tags).

use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::dates::{parse_length, parse_rfc2822};
use crate::model::{Episode, Kind, Show, Source};

/// The most episodes read from one feed. Long-running shows list thousands.
const MAX_EPISODES: usize = 1000;

fn attribute(tag: &BytesStart, name: &str) -> Option<String> {
    let attribute = tag.try_get_attribute(name).ok()??;
    // Many feeds write an address's `&` as it is: then the value is what is written.
    let value = attribute.normalized_value(XmlVersion::Implicit1_0);
    Some(value.unwrap_or(attribute.value).trim().to_string())
}

#[derive(Default)]
struct Item {
    notes: String,
    resources: crate::notes::Resources,
    title: String,
    guid: String,
    media: String,
    secs: f64,
    published_ms: i64,
    /// `itunes:episode`, which puts a serial's chapters in order.
    number: Option<u32>,
}

/// Read the feed at `address`. `None` when it isn't a feed with anything to play.
pub fn parse(xml: &str, address: &str, now_ms: i64) -> Option<Show> {
    read(xml, address, now_ms, |_, _| {})
}

pub(crate) fn read(
    xml: &str,
    address: &str,
    now_ms: i64,
    mut collect: impl FnMut(&str, crate::notes::Resources),
) -> Option<Show> {
    let mut reader = Reader::from_str(xml);
    let config = reader.config_mut();
    // Real feeds are often not quite well formed; read what can be read.
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;

    let mut show = Show {
        id: address.into(),
        kind: Kind::Podcast,
        title: String::new(),
        author: String::new(),
        art: String::new(),
        source: Source::Feed,
        speed: 1.0,
        voice: String::new(),
        episodes: Vec::new(),
        refreshed_ms: now_ms,
    };
    let mut serial = false;
    let mut item: Option<Item> = None;
    let mut items: Vec<Item> = Vec::new();
    // The elements we are inside, by name; `text` gathers the innermost one's words.
    let mut path: Vec<String> = Vec::new();
    let mut text = String::new();
    loop {
        let event = match reader.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(event) => event,
        };
        match event {
            Event::Start(tag) => {
                let name = tag.name().as_ref().to_string();
                if name == "item" {
                    item = Some(Item::default());
                }
                open(&name, &tag, &mut show, item.as_mut());
                path.push(name);
                text.clear();
            }
            Event::Empty(tag) => {
                let name = tag.name().as_ref().to_string();
                open(&name, &tag, &mut show, item.as_mut());
            }
            Event::Text(words) => text.push_str(&words),
            Event::CData(words) => text.push_str(&words),
            Event::GeneralRef(code) => match (code.resolve_char_ref(), &*code) {
                (Ok(Some(letter)), _) => text.push(letter),
                (_, name) => match resolve_xml_entity(name) {
                    Some(letter) => text.push_str(letter),
                    // HTML's own, which feeds use though XML doesn't know them.
                    None if name == "nbsp" => text.push(' '),
                    None => text.push_str(&format!("&{name};")),
                },
            },
            Event::End(tag) => {
                // Close back to the matching element, past any the feed forgot to close.
                let name = tag.name().as_ref().to_string();
                let Some(depth) = path.iter().rposition(|open| *open == name) else {
                    continue;
                };
                path.truncate(depth);
                let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
                text.clear();
                if name == "item" {
                    items.extend(item.take().filter(|i| !i.media.is_empty()));
                    if items.len() == MAX_EPISODES {
                        break;
                    }
                } else if let Some(item) = &mut item {
                    match name.as_str() {
                        "title" => item.title = words,
                        "itunes:title" if item.title.is_empty() => item.title = words,
                        "guid" => item.guid = words,
                        "link" => item.resources.page = words,
                        "description" | "content:encoded" | "itunes:summary" => {
                            let notes = plain_notes(&words);
                            if item.resources.html.is_empty()
                                || words.contains("href=")
                                || (notes.len() > item.notes.len()
                                    && !item.resources.html.contains("href="))
                            {
                                item.resources.html = words.chars().take(32000).collect();
                            }
                            if notes.len() > item.notes.len() {
                                item.notes = notes;
                            }
                        }
                        "pubDate" => item.published_ms = parse_rfc2822(&words).unwrap_or(0),
                        "itunes:duration" => item.secs = parse_length(&words),
                        "itunes:episode" => item.number = words.parse().ok(),
                        _ => {}
                    }
                } else if path.last().is_some_and(|p| p == "channel") {
                    match name.as_str() {
                        "title" => show.title = words,
                        "itunes:author" => show.author = words,
                        "itunes:type" => serial = words.eq_ignore_ascii_case("serial"),
                        _ => {}
                    }
                } else if name == "url"
                    && path.last().is_some_and(|p| p == "image")
                    && show.art.is_empty()
                {
                    show.art = words;
                }
            }
            _ => {}
        }
    }
    if items.is_empty() {
        return None;
    }
    if show.title.is_empty() {
        show.title = "Untitled show".into();
    }
    // LibriVox lists a book's chapters in order, with no dates.
    let undated = items.len() > 1 && items.iter().all(|i| i.published_ms == 0);
    if address.contains("librivox.org/") || undated {
        show.kind = Kind::Book;
        if items.iter().all(|i| i.number.is_some()) {
            items.sort_by_key(|i| i.number);
        }
    } else {
        items.sort_by_key(|i| std::cmp::Reverse(i.published_ms));
        // A story told in order plays like a book, first part first.
        if serial {
            show.kind = Kind::Book;
            items.reverse();
        }
    }
    show.episodes = items
        .into_iter()
        .map(|mut item| {
            let resources = std::mem::take(&mut item.resources);
            let ep = episode(item);
            collect(&ep.id, resources);
            ep
        })
        .collect();
    if show.kind != Kind::Podcast {
        for episode in &mut show.episodes {
            episode.notes = None;
        }
    }
    Some(show)
}

fn open(name: &str, tag: &BytesStart, show: &mut Show, item: Option<&mut Item>) {
    match (name, item) {
        ("podcast:transcript", Some(item)) => {
            if let Some(url) = attribute(tag, "url") {
                item.resources
                    .offer(&url, &attribute(tag, "type").unwrap_or_default());
            }
        }
        ("enclosure", Some(item)) => {
            let audio = attribute(tag, "type")
                .is_none_or(|t| !t.starts_with("video") && !t.starts_with("image"));
            if let Some(url) = attribute(tag, "url").filter(|_| audio) {
                item.media = url;
            }
        }
        ("itunes:image", None) => {
            if let Some(url) = attribute(tag, "href") {
                show.art = url;
            }
        }
        _ => {}
    }
}

fn episode(item: Item) -> Episode {
    Episode {
        notes: Some(item.notes),
        id: if item.guid.is_empty() {
            item.media.clone()
        } else {
            item.guid
        },
        title: if item.title.is_empty() {
            "Untitled".into()
        } else {
            item.title
        },
        media: item.media,
        secs: item.secs,
        published_ms: item.published_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0"?><rss><channel>
      <title>Tides &amp; Harbors</title><itunes:author>Ann Lee</itunes:author>
      <image><url>https://e.com/small.jpg</url><title>ignored</title></image>
      <itunes:image href="https://e.com/art.jpg?a=1&amp;b=2"/>
      <item><title>Older</title><guid>g1</guid><pubDate>Mon, 28 Dec 2026 08:00:00 GMT</pubDate>
        <enclosure url="https://e.com/1.mp3?x=1&amp;y=2" type="audio/mpeg"/><itunes:duration>10:30</itunes:duration></item>
      <item><title><![CDATA[Newer & better]]></title><description>&nbsp;<b>odd</description>
        <pubDate>Wed, 30 Dec 2026 08:00:00 GMT</pubDate><enclosure url="https://e.com/2.mp3" type="audio/mpeg"/></item>
      <item><title>A text post</title></item>
    </channel></rss>"#;

    #[test]
    fn reads_a_podcast_newest_first() {
        let show = parse(FEED, "https://e.com/feed", 5).unwrap();
        assert_eq!(
            (show.title.as_str(), show.author.as_str()),
            ("Tides & Harbors", "Ann Lee")
        );
        assert_eq!(show.art, "https://e.com/art.jpg?a=1&b=2");
        assert_eq!(show.kind, Kind::Podcast);
        let titles: Vec<_> = show.episodes.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Newer & better", "Older"]);
        assert_eq!(show.episodes[0].id, "https://e.com/2.mp3");
        assert_eq!(show.episodes[1].media, "https://e.com/1.mp3?x=1&y=2");
        assert_eq!(show.episodes[1].secs, 630.0);
    }

    #[test]
    fn codes_and_bare_ampersands_are_read_as_meant() {
        let feed = FEED
            .replace(
                "Older",
                "Q&A: Tom &amp; Ann&#8217;s&nbsp;caf&#xe9; &copy; &lt;3 & more",
            )
            .replace("x=1&amp;y=2", "x=1&y=2");
        let show = parse(&feed, "https://e.com/feed", 5).unwrap();
        assert_eq!(
            show.episodes[1].title,
            "Q&A: Tom & Ann\u{2019}s caf\u{e9} &copy; <3 & more"
        );
        assert_eq!(show.episodes[1].media, "https://e.com/1.mp3?x=1&y=2");
        assert_eq!(show.episodes.len(), 2);
    }

    #[test]
    fn a_serial_and_an_undated_book_keep_reading_order() {
        let serial = FEED.replace(
            "<itunes:author>",
            "<itunes:type>serial</itunes:type><itunes:author>",
        );
        let show = parse(&serial, "https://e.com/feed", 5).unwrap();
        assert_eq!(show.kind, Kind::Book);
        assert_eq!(show.episodes[0].title, "Older");

        let undated = FEED.replace("pubDate", "ignored");
        let show = parse(&undated, "https://e.com/feed", 5).unwrap();
        assert_eq!(show.kind, Kind::Book);
        assert_eq!(show.episodes[0].title, "Older");
    }

    #[test]
    fn what_is_not_a_feed_is_refused() {
        for text in [
            "",
            "hello",
            "<html><body>Sign in</body></html>",
            "<rss><channel><title>Empty</title></channel></rss>",
        ] {
            assert!(parse(text, "https://e.com", 0).is_none(), "{text}");
        }
    }
}

/// Feed descriptions are often HTML fragments. Render only words, never embedded media.
pub(crate) fn plain_notes(raw: &str) -> String {
    let mut out = String::new();
    let mut parts = raw.split('<');
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let Some((tag, rest)) = part.split_once('>') else {
            out.push('<');
            out.push_str(part);
            continue;
        };
        let tag = tag
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_end_matches('/')
            .to_ascii_lowercase();
        match tag.as_str() {
            "li" => out.push_str("\n• "),
            "br" | "p" | "/p" | "div" | "/div" | "/li" | "h2" | "/h2" => out.push('\n'),
            _ => {}
        }
        out.push_str(rest);
    }
    let words = quick_xml::escape::unescape(&out).unwrap_or(std::borrow::Cow::Borrowed(&out));
    // Directories sometimes flatten list items into nonbreaking spaces.
    words
        .replace(crate::notes::padding, "")
        .replace(".\u{a0}", ".\n")
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(16000)
        .collect()
}

#[test]
fn podcast_notes_keep_paragraphs_and_readable_link_text() {
    let rss = r#"<rss><channel><item><title>Listening</title><pubDate>Tue, 03 Jun 2008 11:05:30 GMT</pubDate>
    <description><![CDATA[<p>A &amp; B&nbsp;</p><ul><li>See <a href="https://example.org">source</a></li></ul>]]></description>
    <enclosure url="https://example.org/a.mp3"/></item></channel></rss>"#;
    let show = parse(rss, "https://example.org/feed", 0).unwrap();
    assert_eq!(
        show.episodes[0].notes.as_deref(),
        Some("A & B\n• See source")
    );
    let items = crate::directory::podcast_episodes(r#"{"results":[{"wrapperType":"podcastEpisode","episodeUrl":"https://example.org/audio","description":"One\nTwo","shortDescription":"One"}]}"#).unwrap();
    assert_eq!(items[0].notes.as_deref(), Some("One\nTwo"));
}
