//! The two places Add searches, both readable from any web page without an account:
//! Apple's podcast directory, and LibriVox's audiobooks on the Internet Archive.

use serde_json::Value;

use crate::dates::{length, parse_iso, parse_length};
use crate::model::{Episode, Kind, Show, Source};

/// A show a search found, and the line that tells it from others of its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub show: Show,
    pub about: String,
}

/// Percent-encode `text` for a query string.
pub fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn podcast_search_url(words: &str) -> String {
    let words = encode(words);
    format!("https://itunes.apple.com/search?media=podcast&limit=20&term={words}")
}

/// A show's latest episodes, as Apple lists them.
pub fn podcast_episodes_url(id: u64) -> String {
    format!("https://itunes.apple.com/lookup?id={id}&media=podcast&entity=podcastEpisode&limit=200")
}

/// Every word must be in the title or the author's name, so "time machine wells" finds it.
pub fn book_search_url(words: &str) -> String {
    // The archive's search has its own syntax; plain words are all we send. Lower case, because
    // `OR` and `NOT` are orders to it.
    let plain: String = words
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut query = String::from("collection:librivoxaudio");
    for word in plain.split_whitespace() {
        query.push_str(&format!(" AND (title:{word} OR creator:{word})"));
    }
    let query = encode(&query);
    format!(
        "https://archive.org/advancedsearch.php?q={query}&fl%5B%5D=identifier&fl%5B%5D=title&fl%5B%5D=creator&fl%5B%5D=runtime&fl%5B%5D=date&fl%5B%5D=description&sort%5B%5D=downloads+desc&rows=20&output=json"
    )
}

pub fn book_chapters_url(id: &str) -> String {
    format!("https://archive.org/metadata/{}", encode(id))
}

fn text(value: &Value, key: &str) -> String {
    match &value[key] {
        Value::String(s) => s.trim().to_string(),
        // The archive gives a list when a book has several authors.
        Value::Array(list) => list
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn found(
    id: String,
    kind: Kind,
    source: Source,
    title: String,
    author: String,
    art: String,
) -> Show {
    Show {
        id,
        kind,
        title,
        author,
        art,
        source,
        speed: 1.0,
        voice: String::new(),
        episodes: Vec::new(),
        refreshed_ms: 0,
    }
}

/// The shows in an answer to [`podcast_search_url`], their episodes not yet read.
pub fn podcasts(json: &str) -> Option<Vec<Found>> {
    let answer: Value = serde_json::from_str(json).ok()?;
    let shows = answer["results"].as_array()?.iter().filter_map(|r| {
        let feed = text(r, "feedUrl");
        let source = Source::Apple {
            id: r["collectionId"].as_u64()?,
        };
        let art = text(r, "artworkUrl600").replace("600x600bb", "400x400bb");
        (!feed.is_empty()).then(|| {
            let show = found(
                feed,
                Kind::Podcast,
                source,
                text(r, "collectionName"),
                text(r, "artistName"),
                art,
            );
            let about = show.author.clone();
            Found { show, about }
        })
    });
    Some(shows.collect())
}

/// The episodes in an answer to [`podcast_episodes_url`], newest first.
pub fn podcast_episodes(json: &str) -> Option<Vec<Episode>> {
    let answer: Value = serde_json::from_str(json).ok()?;
    let mut episodes: Vec<Episode> = answer["results"]
        .as_array()?
        .iter()
        .filter(|r| r["wrapperType"] == "podcastEpisode")
        .filter_map(|r| {
            let media = text(r, "episodeUrl");
            let guid = text(r, "episodeGuid");
            (!media.is_empty()).then(|| Episode {
                notes: Some(crate::feed::plain_notes(
                    r["description"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| r["shortDescription"].as_str())
                        .unwrap_or_default(),
                )),
                id: if guid.is_empty() { media.clone() } else { guid },
                title: text(r, "trackName"),
                media,
                secs: r["trackTimeMillis"].as_f64().unwrap_or(0.0) / 1000.0,
                published_ms: parse_iso(&text(r, "releaseDate")).unwrap_or(0),
            })
        })
        .collect();
    episodes.sort_by_key(|e| std::cmp::Reverse(e.published_ms));
    Some(episodes)
}

/// Who reads a book, from the start of LibriVox's description: "Read by Ann Lee.", "Read in
/// English by LibriVox volunteers". Not every description says.
fn reader(description: &str) -> Option<String> {
    const STARTS: [&str; 9] = ["The", "This", "These", "A", "An", "In", "It", "Las", "El"];
    let at = description
        .find("Read by ")
        .or_else(|| description.find("Read in "))?;
    let (_, rest) = description[at..].split_once("by ")?;
    let first: String = rest.chars().take(60).collect();
    // A list of names is a cast.
    let sentence = first
        .split_once(". ")
        .map_or(first.as_str(), |(name, _)| name);
    if sentence.to_lowercase().contains("volunteers") || sentence.contains(';') {
        return Some("several readers".into());
    }
    // The name ends at a full stop, unless that is an initial's; often nothing marks its end, and
    // then it is taken to be two words.
    let mut name: Vec<&str> = Vec::new();
    for word in first.split_whitespace() {
        let initial = word.len() == 2 && word.ends_with('.');
        let bare = word.trim_end_matches(['.', ',']);
        if bare.is_empty() || (!name.is_empty() && STARTS.contains(&bare)) {
            break;
        }
        name.push(if initial { word } else { bare });
        let names = name.iter().filter(|n| !n.ends_with('.')).count();
        if (word != bare && !initial) || names == 2 {
            break;
        }
    }
    (!name.is_empty()).then(|| format!("read by {}", name.join(" ")))
}

/// How long a book is: `54 h`, or with minutes for a short one.
pub fn hours(secs: f64) -> String {
    if secs >= 36_000.0 {
        format!("{:.0} h", secs / 3600.0)
    } else {
        length(secs)
    }
}

/// `54 h · read by David Clarke · Alexandre Dumas`: LibriVox has many books several times over.
/// The author is last because it is what they share, and the first to be cut short.
fn about_book(r: &Value, author: &str) -> String {
    let mut words = Vec::new();
    let secs = parse_length(&text(r, "runtime"));
    if secs > 0.0 {
        words.push(hours(secs));
    }
    let year: String = text(r, "date").chars().take(4).collect();
    if let Some(reader) = reader(&text(r, "description")) {
        words.push(reader);
    } else if !year.is_empty() {
        words.push(format!("recorded {year}"));
    }
    if !author.is_empty() {
        words.push(author.into());
    }
    words.join(" \u{b7} ")
}

/// The books in an answer to [`book_search_url`], their chapters not yet read.
pub fn books(json: &str) -> Option<Vec<Found>> {
    let answer: Value = serde_json::from_str(json).ok()?;
    let books = answer["response"]["docs"]
        .as_array()?
        .iter()
        .filter_map(|r| {
            let id = text(r, "identifier");
            (!id.is_empty()).then(|| {
                let source = Source::Archive { id: id.clone() };
                // Only this address of the archive's lets a page draw the picture.
                let art = format!("https://archive.org/cors/{}/__ia_thumb.jpg", encode(&id));
                let show = found(
                    format!("archive:{id}"),
                    Kind::Book,
                    source,
                    text(r, "title"),
                    text(r, "creator"),
                    art,
                );
                let about = about_book(r, &show.author);
                Found { show, about }
            })
        });
    Some(books.collect())
}

/// The chapters in an answer to [`book_chapters_url`], in reading order.
pub fn book_chapters(json: &str, id: &str) -> Option<Vec<Episode>> {
    let answer: Value = serde_json::from_str(json).ok()?;
    let files = answer["files"].as_array()?;
    // Each chapter is there in several qualities. 64 kbit/s is plenty for one voice.
    let of =
        |format: &str| -> Vec<&Value> { files.iter().filter(|f| f["format"] == format).collect() };
    let mut chapters = ["64Kbps MP3", "128Kbps MP3", "VBR MP3"]
        .into_iter()
        .map(of)
        .find(|list| !list.is_empty())?;
    let number = |f: &Value| {
        text(f, "track")
            .split('/')
            .next()
            .and_then(|n| n.trim().parse::<u32>().ok())
    };
    chapters.sort_by_key(|f| (number(f).unwrap_or(u32::MAX), text(f, "name")));
    let chapters = chapters.into_iter().map(|f| {
        let name = text(f, "name");
        let title = text(f, "title");
        let path = name.split('/').map(encode).collect::<Vec<_>>().join("/");
        Episode {
            notes: None,
            media: format!("https://archive.org/download/{}/{path}", encode(id)),
            title: if title.is_empty() {
                name.clone()
            } else {
                title
            },
            secs: parse_length(&text(f, "length")),
            published_ms: 0,
            id: name,
        }
    });
    Some(chapters.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_apples_search_and_episodes() {
        let search = r#"{"results":[
          {"collectionId":7,"collectionName":"Tides","artistName":"Ann","feedUrl":"https://e.com/f","artworkUrl600":"https://i/600x600bb.jpg"},
          {"collectionId":8,"collectionName":"No feed"}]}"#;
        let shows = podcasts(search).unwrap();
        assert_eq!(shows.len(), 1);
        let show = &shows[0].show;
        assert_eq!(show.id, "https://e.com/f");
        assert_eq!(show.source, Source::Apple { id: 7 });
        assert_eq!(show.art, "https://i/400x400bb.jpg");

        let lookup = r#"{"results":[{"wrapperType":"track"},
          {"wrapperType":"podcastEpisode","episodeUrl":"https://e.com/1.mp3","episodeGuid":"g1","trackName":"One","trackTimeMillis":60000,"releaseDate":"2026-12-01T00:00:00Z"},
          {"wrapperType":"podcastEpisode","episodeUrl":"https://e.com/2.mp3","trackName":"Two","releaseDate":"2026-12-08T00:00:00Z"}]}"#;
        let episodes = podcast_episodes(lookup).unwrap();
        assert_eq!(episodes[0].id, "https://e.com/2.mp3");
        assert_eq!((episodes[1].id.as_str(), episodes[1].secs), ("g1", 60.0));
        assert!(podcasts("not json").is_none());
    }

    #[test]
    fn reads_a_librivox_book_in_order() {
        let docs = r#"{"response":{"docs":[{"identifier":"dune_sea","title":"Sea","creator":["A","B"]}]}}"#;
        let found = books(docs).unwrap();
        assert_eq!(
            (found[0].show.id.as_str(), found[0].show.author.as_str()),
            ("archive:dune_sea", "A, B")
        );

        let meta = r#"{"files":[
          {"name":"c 02.mp3","format":"64Kbps MP3","title":"Two","track":"2/10","length":"90"},
          {"name":"c 01.mp3","format":"64Kbps MP3","title":"One","track":"1","length":"01:30"},
          {"name":"c 01_big.mp3","format":"128Kbps MP3","title":"One","track":"1"},
          {"name":"cover.jpg","format":"JPEG"}]}"#;
        let chapters = book_chapters(meta, "dune_sea").unwrap();
        let titles: Vec<_> = chapters.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["One", "Two"]);
        assert_eq!(
            chapters[0].media,
            "https://archive.org/download/dune_sea/c%2001.mp3"
        );
        assert_eq!((chapters[0].secs, chapters[1].secs), (90.0, 90.0));
    }

    #[test]
    fn says_what_tells_one_recording_from_another() {
        let docs = r#"{"response":{"docs":[
          {"identifier":"a","title":"Monte","creator":"Dumas","runtime":"54:16:11","date":"2013-08-09T00:00:00Z","description":"LibriVox recording of Monte, by Dumas. Read by David Clarke. Le Comte is"},
          {"identifier":"b","title":"Monte","creator":"Dumas","runtime":"49:43:15","date":"2007-11-30T00:00:00Z","description":"Librivox recording of Monte. It is a novel"},
          {"identifier":"c","title":"Monte"}]}}"#;
        let found = books(docs).unwrap();
        let about: Vec<_> = found.iter().map(|f| f.about.as_str()).collect();
        assert_eq!(
            about,
            [
                "54 h \u{b7} read by David Clarke \u{b7} Dumas",
                "50 h \u{b7} recorded 2007 \u{b7} Dumas",
                ""
            ]
        );
        assert_eq!(
            found[0].show.art,
            "https://archive.org/cors/a/__ia_thumb.jpg"
        );
    }

    #[test]
    fn finds_the_reader_in_a_description() {
        for (text, name) in [
            (
                "X, by Y. Read by Mark F. Smith. Dr. Watson",
                "read by Mark F. Smith",
            ),
            (
                "Read in English by David Clarke The Adventures of",
                "read by David Clarke",
            ),
            (
                "Read by Stewart Wills Few things, even in",
                "read by Stewart Wills",
            ),
            (
                "Read in English by StudioMike The Adventures",
                "read by StudioMike",
            ),
            (
                "Read by Ruth Golding . A collection",
                "read by Ruth Golding",
            ),
            ("Read by\u{a0}Zo\u{eb}", "read by Zo\u{eb}"),
            (
                "Read in English by LibriVox Volunteers. It's 1815",
                "several readers",
            ),
            (
                "Read in English by Cori Samuel; Beth Thomas; Piotr",
                "several readers",
            ),
        ] {
            let text = text.replace('\u{a0}', " ");
            assert_eq!(reader(&text).as_deref(), Some(name), "{text}");
        }
        assert_eq!(reader("LibriVox recording of The Time Machine."), None);
    }

    #[test]
    fn search_words_cannot_change_the_question() {
        assert!(podcast_search_url("a&b=c d").ends_with("term=a%26b%3Dc%20d"));
        let url = book_search_url("X) OR collection:(y");
        for word in ["x", "or", "collection", "y"] {
            let part = encode(&format!(" AND (title:{word} OR creator:{word})"));
            assert!(url.contains(&part), "{word}: {url}");
        }
    }
}
