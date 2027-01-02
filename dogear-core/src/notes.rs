//! Only web links survive conversion from publisher HTML to the reader's Markdown.
use quick_xml::{escape::unescape, events::Event, Reader, XmlVersion};
use url::Url;

pub fn web(value: &str) -> Option<Url> {
    let url = Url::parse(value.trim_matches(|c: char| c.is_whitespace() || padding(c))).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

#[derive(Default)]
pub struct Resources {
    pub html: String,
    pub page: String,
    pub transcript: Option<Transcript>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transcript {
    pub url: String,
    pub inline: bool,
}

impl Resources {
    pub fn offer(&mut self, target: &str, kind: &str) {
        let Some(url) = web(target) else { return };
        let inline = matches!(
            kind.split(';').next().unwrap_or("").trim(),
            "text/plain"
                | "application/json"
                | "text/vtt"
                | "application/x-subrip"
                | "application/srt"
        ) || matches!(
            url.path().rsplit('.').next(),
            Some("vtt" | "srt" | "json" | "txt")
        );
        if self
            .transcript
            .as_ref()
            .is_none_or(|old| inline && !old.inline)
        {
            self.transcript = Some(Transcript {
                url: url.into(),
                inline,
            });
        }
    }
}

fn href(tag: &str, base: Option<&Url>) -> Option<Url> {
    let html = format!("<{tag}>");
    let mut reader = Reader::from_str(&html);
    let Event::Start(element) = reader.read_event().ok()? else {
        return None;
    };
    let attr = element
        .html_attributes()
        .flatten()
        .find(|attr| attr.key.as_ref().eq_ignore_ascii_case("href"))?;
    let target = attr.normalized_value(XmlVersion::Implicit1_0).ok()?;
    web(&target).or_else(|| web(base?.join(&target).ok()?.as_str()))
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if "\\[]`*_<>!#~|".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn link(label: &str, url: &Url) -> String {
    let dest = url.as_str().replace('(', "%28").replace(')', "%29");
    format!("[{}]({})", escape(label), dest)
}

// Podcast directories sometimes leave hundreds of invisible word joiners around a URL.
pub(crate) fn padding(c: char) -> bool {
    matches!(c, '\u{2060}' | '\u{200b}' | '\u{feff}')
}

fn starts(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
}

fn bare(text: &str) -> String {
    let mut out = String::new();
    for token in text.split_inclusive(char::is_whitespace) {
        let start = token.char_indices().find_map(|(i, _)| {
            let boundary = i == 0 || token[..i].ends_with(|prev: char| !prev.is_alphanumeric());
            (boundary
                && ["https://", "http://", "www."]
                    .iter()
                    .any(|prefix| starts(&token[i..], prefix)))
            .then_some(i)
        });
        let Some(start) = start else {
            out.push_str(&escape(token));
            continue;
        };
        let trimmed = &token[start..];
        let mut address = trimmed
            .trim_end()
            .trim_end_matches(['.', ',', '!', '?', ':', ';', '”', '’', '"', '\'']);
        for (left, right) in [('(', ')'), ('[', ']')] {
            if address.ends_with(right) {
                let extra = address
                    .matches(right)
                    .count()
                    .saturating_sub(address.matches(left).count());
                let trailing = address.len() - address.trim_end_matches(right).len();
                address = &address[..address.len() - extra.min(trailing)];
            }
        }
        let target = if starts(address, "www.") {
            web(&format!("https://{address}"))
        } else {
            web(address)
        };
        if let Some(url) = target {
            out.push_str(&escape(&token[..start]));
            out.push_str(&link(address, &url));
            out.push_str(&escape(&trimmed[address.len()..]));
        } else {
            out.push_str(&escape(token));
        }
    }
    out
}

/// Keep anchor text across nested formatting. Never pass through images, event handlers or HTML.
pub fn render(resources: &Resources, fallback: &str) -> (String, Option<Transcript>) {
    let base = web(&resources.page);
    let mut transcript = resources.transcript.clone();
    let mut out = String::new();
    let mut anchor: Option<(Url, String)> = None;
    let mut hidden = false;
    if resources.html.is_empty() {
        return (bare(&fallback.replace(padding, "")), transcript);
    }
    let mut parts = resources.html.split('<');
    out.push_str(&bare(&decode(parts.next().unwrap_or_default())));
    for part in parts {
        let Some((tag, rest)) = part.split_once('>') else {
            out.push_str("\\<");
            out.push_str(&bare(part));
            continue;
        };
        let name = tag
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_end_matches('/')
            .to_ascii_lowercase();
        match name.as_str() {
            "script" | "style" => hidden = true,
            "/script" | "/style" => hidden = false,
            _ if hidden => continue,
            "li" => out.push_str("\n• "),
            "p" | "/p" | "br" | "div" | "/div" | "/li" | "h2" | "/h2" => out.push('\n'),
            "a" => anchor = href(tag, base.as_ref()).map(|url| (url, String::new())),
            "/a" => {
                if let Some((url, label)) = anchor.take() {
                    let label = label.trim();
                    if label.to_lowercase().contains("transcript") && transcript.is_none() {
                        let mut found = Resources::default();
                        found.offer(url.as_str(), "");
                        transcript = found.transcript;
                    }
                    out.push_str(&link(
                        if label.is_empty() {
                            url.as_str()
                        } else {
                            label
                        },
                        &url,
                    ));
                }
            }
            _ => {}
        }
        if hidden {
            continue;
        }
        let words = decode(rest);
        if let Some((_, label)) = &mut anchor {
            label.push_str(&words)
        } else {
            out.push_str(&bare(&words))
        }
    }
    if let Some((_, label)) = anchor {
        out.push_str(&escape(&label));
    }
    let text = out
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty() && line != "•")
        .collect::<Vec<_>>()
        .join("\n");
    (text, transcript)
}

fn decode(s: &str) -> String {
    unescape(s)
        .unwrap_or(std::borrow::Cow::Borrowed(s))
        .replace(padding, "")
}

pub fn readable(raw: &str) -> Option<String> {
    let raw = raw.trim_start_matches('\u{feff}').trim();
    if raw.is_empty() || raw.starts_with('<') {
        return None;
    }
    if raw.starts_with(['{', '[']) {
        // Plain transcripts can also begin with a caption such as [Music].
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
            return raw.starts_with('[').then(|| raw.to_owned());
        };
        let segments = value["segments"].as_array().or_else(|| value.as_array())?;
        let lines = segments
            .iter()
            .filter_map(|seg| {
                let text = seg["body"].as_str().or_else(|| seg["text"].as_str())?;
                Some(match seg["speaker"].as_str() {
                    Some(s) => format!("{s}: {text}"),
                    None => text.into(),
                })
            })
            .collect::<Vec<_>>()
            .join("\n");
        return (!lines.is_empty()).then_some(lines);
    }
    if !raw.contains(" --> ") {
        return Some(raw.to_owned());
    }
    let mut lines = Vec::new();
    for cue in raw.replace("\r\n", "\n").split("\n\n") {
        let Some((_, after)) = cue.split_once(" --> ") else {
            continue;
        };
        let Some((_, body)) = after.split_once('\n') else {
            continue;
        };
        let text = crate::feed::plain_notes(body);
        if !text.is_empty() && lines.last() != Some(&text) {
            lines.push(text)
        }
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn web_links_only_and_readable_labels() {
        let r=Resources{html:r#"<p>Read <a href="/notes?t=1&amp;x=2"><b>the notes</b></a> or https://example.org/test.</p><a href="javascript:alert(1)">Skip</a> <a href='https://a.org/t'>Full transcript</a>"#.into(),page:"https://a.org/episode".into(),..Default::default()};
        let (text, source) = render(&r, "");
        assert!(
            text.contains("[the notes](https://a.org/notes?t=1&x=2)"),
            "{text}"
        );
        assert!(text.contains("[https://example.org/test](https://example.org/test)."));
        assert!(!text.contains("javascript"));
        assert_eq!(source.unwrap().url, "https://a.org/t");
        for value in [
            "file:///tmp/x",
            "data:text/plain,hello",
            "https://user@site.test",
            "mailto:test@test.com",
        ] {
            assert!(web(value).is_none())
        }
    }
    #[test]
    fn captions_and_segments_become_readable_text() {
        assert_eq!(
            readable("WEBVTT\n\n00:00.000 --> 00:01.100\nHi\n\n00:01.100 --> 00:03.100\nthere")
                .unwrap(),
            "Hi\nthere"
        );
        assert_eq!(
            readable("1\r\n00:00:00,500 --> 00:00:01,100\r\nHello").unwrap(),
            "Hello"
        );
        assert_eq!(
            readable(r#"{"segments":[{"speaker":"Ann","body":"Hi"},{"body":"Goodbye"}]}"#).unwrap(),
            "Ann: Hi\nGoodbye"
        );
        assert!(readable("<html>oops</html>").is_none());
    }
}
