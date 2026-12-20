//! TTML lyrics from sources that identify the exact recording: Unison (by
//! Spotify id and ISRC) and the AMLL TTML DB (by Spotify id). Nothing is matched by title, so a sheet cannot belong to another cut
//! of the song. Every failure is `None`: never more than a missing source.
//!
//! Anacrusis shows one column of words, so translations and romanizations are
//! skipped, and background vocals join their line in parentheses.

use super::cache::{read_cache, write_cache};
use super::timed::{self, TimedLine};
use super::{CachedLyrics, lrc};
use roxmltree::{Document, Node};
use serde_json::Value;
use std::path::Path;

const UNISON: &str = "https://unison.betterlyrics.org/lyrics";
const AMLL: &str = "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/main/spotify-lyrics";
const USER_AGENT: &str = "Anacrusis/0.1";

const TTM_NS: &str = "http://www.w3.org/ns/ttml#metadata";
const MAX_LINES: usize = 10_000;
const MAX_DEPTH: u8 = 6;
/// A silence this long in a line-timed sheet is shown as an instrumental break.
const BREAK_SECS: f64 = 6.0;

type Pieces = Vec<(String, f64, f64)>;

/// A TTML clock value: `9.731`, `0:09.777`, `00:01:02.3` or `12.3s`.
fn seconds(value: &str) -> Option<f64> {
    let value = value.strip_suffix('s').unwrap_or(value);
    let mut total = 0.0;
    for (i, part) in value.split(':').enumerate() {
        let n: f64 = part.parse().ok()?;
        if i > 2 || !n.is_finite() || n < 0.0 {
            return None;
        }
        total = total * 60.0 + n;
    }
    (total <= 86_400.0).then_some(total)
}

fn clock(node: Node, name: &str) -> Option<f64> {
    node.attribute(name).and_then(seconds)
}

/// The timed words under `node` (main and background apart) and its full text.
fn collect(node: Node, depth: u8, main: &mut Pieces, back: &mut Pieces, text: &mut String) {
    for child in node.children() {
        if child.is_text() {
            let between = child.text().unwrap_or_default();
            text.push_str(between);
            if let Some(last) = main.last_mut() {
                last.0.push_str(between);
            }
            continue;
        }
        if !child.is_element() || depth >= MAX_DEPTH {
            continue;
        }
        match child.attribute((TTM_NS, "role")) {
            Some("x-translation" | "x-roman") => {}
            Some("x-bg") => {
                let (mut words, mut nested) = (Pieces::new(), Pieces::new());
                let mut spoken = String::new();
                collect(child, depth + 1, &mut words, &mut nested, &mut spoken);
                words.append(&mut nested);
                back.append(&mut words);
            }
            _ => match (clock(child, "begin"), clock(child, "end")) {
                (Some(begin), Some(end)) => {
                    let word: String = child
                        .descendants()
                        .filter(|n| n.is_text())
                        .filter_map(|n| n.text())
                        .collect();
                    text.push_str(&word);
                    main.push((word, begin, end));
                }
                _ => collect(child, depth + 1, main, back, text),
            },
        }
    }
}

/// Appends the background vocals after the line's own words, in parentheses,
/// which is how the lyrics view recognises them.
fn append_background(main: &mut Pieces, mut back: Pieces) {
    if back.is_empty() {
        return;
    }
    if let Some(first) = back.first_mut()
        && !first.0.trim_start().starts_with(['(', '（'])
    {
        first.0 = format!("({}", first.0.trim_start());
    }
    if let Some(last) = back.last_mut()
        && !last.0.trim_end().ends_with([')', '）'])
    {
        last.0 = format!("{})", last.0.trim_end());
    }
    let mut sung = 0.0;
    if let Some(last) = main.last_mut() {
        sung = last.2;
        if !last.0.ends_with(char::is_whitespace) {
            last.0.push(' ');
        }
    }
    // Never earlier than the words it follows, so they keep their own timing.
    main.extend(
        back.into_iter()
            .map(|(word, start, end)| (word, start.max(sung), end.max(sung))),
    );
}

/// The synced lines of a sheet; `None` if it is unreadable or untimed.
pub(super) fn parse(ttml: &str, title: &str) -> Option<Vec<TimedLine>> {
    let document = Document::parse(ttml).ok()?;
    let mut lines: Vec<(TimedLine, Option<f64>)> = Vec::new();
    for p in document
        .descendants()
        .filter(|n| n.tag_name().name() == "p")
        .take(MAX_LINES)
    {
        let (mut main, mut back, mut text) = (Pieces::new(), Pieces::new(), String::new());
        collect(p, 0, &mut main, &mut back, &mut text);
        append_background(&mut main, back);
        let (text, words) = if main.is_empty() {
            (
                text.split_whitespace().collect::<Vec<_>>().join(" "),
                Vec::new(),
            )
        } else {
            timed::assemble(main)
        };
        let Some(start) = clock(p, "begin").or_else(|| words.first().map(|w| w.start)) else {
            continue;
        };
        if !text.is_empty() {
            lines.push((TimedLine { start, text, words }, clock(p, "end")));
        }
    }
    lines.sort_by(|a, b| a.0.start.total_cmp(&b.0.start));

    let mut out = Vec::with_capacity(lines.len());
    let mut lines = lines.into_iter().peekable();
    while let Some((line, end)) = lines.next() {
        // Word-timed lines say when singing stops; line-timed ones need a
        // marker for it.
        let silence = end.filter(|end| {
            line.words.is_empty()
                && lines
                    .peek()
                    .is_some_and(|(next, _)| next.start - end >= BREAK_SECS)
        });
        out.push(line);
        if let Some(start) = silence {
            out.push(TimedLine {
                start,
                text: String::new(),
                words: Vec::new(),
            });
        }
    }
    timed::clean(out, title)
}

/// `Ok(None)` when the source answered that it has no such song.
fn get(url: &str, query: &[(&str, &str)]) -> Result<Option<String>, String> {
    let mut request = crate::http::agent().get(url).set("User-Agent", USER_AGENT);
    for (key, value) in query {
        request = request.query(key, value);
    }
    match request.call() {
        Ok(response) => crate::http::read_limited(response, crate::http::MAX_BODY_BYTES)
            .map(|body| Some(String::from_utf8_lossy(&body).into_owned())),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// The disk cache first, then `fetch`, storing what it says. A definite miss
/// is cached for the negative TTL; a failed request is retried next time.
fn cached(
    cache_dir: &Path,
    key: &str,
    now_unix: u64,
    fetch: impl FnOnce() -> Result<Option<CachedLyrics>, String>,
) -> Option<CachedLyrics> {
    match read_cache(cache_dir, key, now_unix) {
        Some(CachedLyrics::NotFound) => return None,
        Some(hit) => return Some(hit),
        None => {}
    }
    let result = match fetch() {
        Ok(found) => found.unwrap_or(CachedLyrics::NotFound),
        Err(e) => {
            log::info!("lyrics {key}: request failed: {e}");
            return None;
        }
    };
    if let Err(e) = write_cache(cache_dir, key, &result, now_unix) {
        log::warn!("lyrics {key}: couldn't cache the result: {e}");
    }
    (result != CachedLyrics::NotFound).then_some(result)
}

/// A Unison answer, credited to the person who synced it.
fn parse_unison(body: &str, title: &str) -> Option<CachedLyrics> {
    let root: Value = serde_json::from_str(body).ok()?;
    let data = root.get("data")?;
    let text = data.get("lyrics")?.as_str()?;
    let lines = match data.get("format").and_then(Value::as_str) {
        Some("lrc") => timed::clean(
            lrc::parse_lrc(text)
                .into_iter()
                .map(|l| TimedLine {
                    start: l.timestamp.as_secs_f64(),
                    text: l.text,
                    words: l.words,
                })
                .collect(),
            title,
        ),
        // Older answers name no format; a plain sheet does not parse as TTML.
        Some("ttml") | None => parse(text, title),
        Some(_) => None,
    }?;
    let syncer = data
        .pointer("/submitter/displayName")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| name.chars().take(40).collect::<String>());
    let credit = match syncer {
        Some(name) => format!("Synced by {name} on Unison"),
        None => "Unison".to_string(),
    };
    Some(timed::to_synced(lines, Some(&credit)))
}

pub(super) fn unison(
    cache_dir: &Path,
    track_uri: &str,
    track_id: &str,
    isrc: Option<&str>,
    title: &str,
    now_unix: u64,
) -> Option<CachedLyrics> {
    cached(cache_dir, &format!("unison:{track_uri}"), now_unix, || {
        let mut query = vec![("spotify", track_id)];
        if let Some(isrc) = isrc {
            query.push(("isrc", isrc));
        }
        Ok(get(UNISON, &query)?.and_then(|body| parse_unison(&body, title)))
    })
}

pub(super) fn amll(
    cache_dir: &Path,
    track_uri: &str,
    track_id: &str,
    title: &str,
    now_unix: u64,
) -> Option<CachedLyrics> {
    cached(cache_dir, &format!("amll:{track_uri}"), now_unix, || {
        Ok(get(&format!("{AMLL}/{track_id}.ttml"), &[])?
            .and_then(|ttml| parse(&ttml, title))
            .map(|lines| timed::to_synced(lines, Some("AMLL TTML DB"))))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: &str = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata"><body><div>
<p begin="0:09.700" end="0:12.000"><span begin="0:09.700" end="0:09.900">The</span> <span begin="0:09.900" end="0:10.300">sun</span><span begin="0:10.300" end="0:10.600">set</span><span ttm:role="x-bg"><span begin="10.4" end="11.0">oh</span> <span begin="11.0" end="11.5">yeah</span></span><span ttm:role="x-translation">ignored</span></p>
<p begin="12.1" end="14.0"><span begin="12.1" end="12.3">So</span> <span begin="12.3" end="14.0">long</span></p>
</div></body></tt>"#;

    #[test]
    fn words_keep_their_spacing_syllables_stay_joined_and_background_follows() {
        let lines = parse(WORDS, "").unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "The sunset (oh yeah)");
        let words = &lines[0].words;
        assert_eq!(words[1].text, "sun");
        assert_eq!(words[2].text, "set ");
        // The background starts no earlier than the last main word ends.
        assert_eq!(words[3].start, 10.6);
        assert_eq!(words[2].end, 10.6);
        assert_eq!(lines[0].start, 9.7);
    }

    #[test]
    fn a_line_timed_sheet_gets_a_marker_for_a_long_silence() {
        let ttml = r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div>
<p begin="1" end="4">First line</p><p begin="20" end="22">Second line</p></div></body></tt>"#;
        let lines = parse(ttml, "").unwrap();
        let shape: Vec<(f64, &str)> = lines.iter().map(|l| (l.start, l.text.as_str())).collect();
        assert_eq!(
            shape,
            [(1.0, "First line"), (4.0, ""), (20.0, "Second line")]
        );
    }

    #[test]
    fn untimed_and_broken_sheets_are_nothing() {
        let untimed = r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div><p>a</p><p>b</p></div></body></tt>"#;
        assert!(parse(untimed, "").is_none());
        assert!(parse("<html>", "").is_none());
        assert!(parse(r#"<!DOCTYPE tt [<!ENTITY a "a">]><tt/>"#, "").is_none());
    }

    #[test]
    fn unison_answers_are_credited_to_their_syncer() {
        let body = serde_json::json!({"success": true, "data": {
            "lyrics": WORDS, "submitter": {"displayName": "Ada"}}})
        .to_string();
        let Some(CachedLyrics::Synced { credit, words, .. }) = parse_unison(&body, "") else {
            panic!("expected a synced sheet");
        };
        assert_eq!(credit.as_deref(), Some("Synced by Ada on Unison"));
        assert!(!words.is_empty());
        assert!(parse_unison(r#"{"success":false}"#, "").is_none());
    }
}
