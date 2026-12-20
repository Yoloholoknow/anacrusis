//! Shared pieces of the word-timed sources (NetEase yrc, Kugou krc, enhanced
//! LRC): assembling word segments, strict recording matching and credit
//! stripping. All input is remote, so everything here is bounded and total.

use super::{CachedLyrics, WordSeg};
use unicode_normalization::UnicodeNormalization;

const MAX_LINES: usize = 10_000;
const MAX_WORDS_PER_LINE: usize = 512;
/// A day, in milliseconds; a larger time is a broken sheet.
const MAX_TIME_MS: u64 = 24 * 60 * 60 * 1000;
/// Fewer timed lines than this is a stub or a credits-only sheet.
const MIN_LINES: usize = 2;
/// Credit lines ("作词 : ...") sit in the first seconds, ahead of the lyrics.
const CREDIT_WINDOW_SECS: f64 = 10.0;
const MAX_CREDIT_KEY_CHARS: usize = 10;
/// The same recording is listed within a second or two everywhere; a wider
/// window starts admitting remixes and live versions.
pub(super) const DURATION_TOLERANCE_SECS: f64 = 2.0;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct TimedLine {
    pub start: f64,
    pub text: String,
    /// Empty when the line is timed as a whole only.
    pub words: Vec<WordSeg>,
}

/// Builds a line from raw `(text, start, end)` pieces. Whitespace runs become
/// one space carried at the end of the preceding word, empty pieces vanish and
/// times are forced into order (no overlap, `end >= start`), so the returned
/// words always concatenate to exactly the returned text.
pub(super) fn assemble(pieces: Vec<(String, f64, f64)>) -> (String, Vec<WordSeg>) {
    let mut words: Vec<WordSeg> = Vec::new();
    for (raw, start, end) in pieces.into_iter().take(MAX_WORDS_PER_LINE) {
        let body = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        // An empty piece (adjacent tags) says nothing about spacing.
        if !raw.is_empty()
            && (body.is_empty() || raw.starts_with(char::is_whitespace))
            && let Some(prev) = words.last_mut()
            && !prev.text.ends_with(' ')
        {
            prev.text.push(' ');
        }
        if body.is_empty() {
            continue;
        }
        let mut text = body;
        if raw.ends_with(char::is_whitespace) {
            text.push(' ');
        }
        let mut start = start;
        if let Some(prev) = words.last_mut() {
            start = start.max(prev.start);
            prev.end = prev.end.min(start);
        }
        words.push(WordSeg {
            text,
            start,
            end: end.max(start),
        });
    }
    if let Some(last) = words.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    let text = words.iter().map(|w| w.text.as_str()).collect();
    (text, words)
}

/// `n,n[,n]` followed by `close`: the numbers and the bytes consumed.
fn parse_numbers(s: &str, close: char) -> Option<(u64, u64, usize)> {
    let end = s.bytes().take(64).position(|b| b == close as u8)?;
    let mut parts = s[..end].split(',').map(|p| p.parse::<u64>().ok());
    let (first, second) = (parts.next()??, parts.next()??);
    if parts.any(|p| p.is_none()) || first > MAX_TIME_MS || second > MAX_TIME_MS {
        return None;
    }
    Some((first, second, end + 1))
}

/// The next word tag in `s`: its byte range and its two numbers.
fn find_tag(s: &str, open: char, close: char) -> Option<(usize, usize, u64, u64)> {
    s.match_indices(open).find_map(|(at, _)| {
        let (a, b, len) = parse_numbers(&s[at + 1..], close)?;
        Some((at, at + 1 + len, a, b))
    })
}

/// Parses the `[lineStart,lineDur]<tag>text<tag>text` shape shared by NetEase
/// yrc (`(start,dur,0)`, absolute) and Kugou krc (`<offset,dur,0>`, relative
/// to the line). Lines of any other shape (metadata, JSON) are skipped.
pub(super) fn parse_timed(input: &str, open: char, close: char, relative: bool) -> Vec<TimedLine> {
    let mut lines = Vec::new();
    for raw in input.lines() {
        if lines.len() >= MAX_LINES {
            break;
        }
        let Some(rest) = raw.trim_start_matches(['\u{feff}', ' ']).strip_prefix('[') else {
            continue;
        };
        let Some((line_start, _, used)) = parse_numbers(rest, ']') else {
            continue;
        };
        let mut rest = &rest[used..];
        let mut pieces = Vec::new();
        let mut current = find_tag(rest, open, close);
        while let Some((_, after, time, dur)) = current {
            if pieces.len() >= MAX_WORDS_PER_LINE {
                break;
            }
            rest = &rest[after..];
            current = find_tag(rest, open, close);
            let text = &rest[..current.map_or(rest.len(), |(at, ..)| at)];
            let start = if relative { line_start + time } else { time };
            pieces.push((
                text.to_string(),
                start as f64 / 1000.0,
                (start + dur) as f64 / 1000.0,
            ));
        }
        let (text, words) = assemble(pieces);
        if !words.is_empty() {
            lines.push(TimedLine {
                start: line_start as f64 / 1000.0,
                text,
                words,
            });
        }
    }
    lines.sort_by(|a, b| a.start.total_cmp(&b.start));
    lines
}

/// Whether `text` is a credit line such as "作词 : 邹沛沛" or "Produced by：x".
fn is_credit(text: &str) -> bool {
    text.split_once([':', '：']).is_some_and(|(key, _)| {
        let key = key.trim();
        !key.is_empty()
            && (key.chars().count() <= MAX_CREDIT_KEY_CHARS
                || key.to_ascii_lowercase().ends_with(" by"))
    })
}

/// Drops the credit lines, blank lines and the "Artist - Title" header ahead
/// of the lyrics, then rejects what is left if it is a stub. Only the opening
/// run inside `CREDIT_WINDOW_SECS` is touched, so a lyric with a colon stays.
/// An empty `title` disables the header rule.
pub(super) fn clean(lines: Vec<TimedLine>, title: &str) -> Option<Vec<TimedLine>> {
    let title = core_title(title);
    let header =
        |text: &str| !title.is_empty() && text.contains(" - ") && normalize(text).contains(&title);
    let skip = lines
        .iter()
        .take_while(|l| {
            l.start <= CREDIT_WINDOW_SECS
                && (l.text.is_empty() || is_credit(&l.text) || (l.start < 1.0 && header(&l.text)))
        })
        .count();
    let lines: Vec<TimedLine> = lines.into_iter().skip(skip).collect();
    let real = lines.iter().filter(|l| !l.text.is_empty()).count();
    (real >= MIN_LINES).then_some(lines)
}

/// A synced result; `words` stays empty unless some line has word timing.
pub(super) fn to_synced(lines: Vec<TimedLine>, credit: Option<&str>) -> CachedLyrics {
    let has_words = lines.iter().any(|l| !l.words.is_empty());
    let mut words = Vec::new();
    let lines = lines
        .into_iter()
        .map(|l| {
            if has_words {
                words.push(l.words);
            }
            (l.start, l.text)
        })
        .collect();
    CachedLyrics::Synced {
        lines,
        words,
        credit: credit.map(str::to_string),
    }
}

/// Lowercased letters and digits only, with full/half width folded and any
/// "feat." tail removed, so none of those decide a match. CJK counts as letters.
pub(super) fn normalize(s: &str) -> String {
    let folded = s.nfkc().collect::<String>().to_lowercase();
    let cut = [
        "(feat",
        "[feat",
        "(ft.",
        "[ft.",
        "(with ",
        " feat.",
        " feat ",
        " ft.",
        " featuring ",
    ]
    .iter()
    .filter_map(|marker| folded.find(marker))
    .filter(|&at| at > 0)
    .min()
    .unwrap_or(folded.len());
    folded[..cut]
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Either name containing the other, so "DreamBeach" matches
/// "DreamBeach梦想海滩". A name too short to be distinctive (under three
/// characters of ASCII, two otherwise) must be equal instead. An empty name
/// matches nothing.
pub(super) fn names_overlap(a: &str, b: &str) -> bool {
    let (a, b) = (normalize(a), normalize(b));
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let min_chars = if short.is_ascii() { 3 } else { 2 };
    !short.is_empty()
        && (short == long || (short.chars().count() >= min_chars && long.contains(&short)))
}

/// The title without its version suffix ("- Remastered 2011", "(Live)"),
/// normalized. The duration check is what tells versions apart.
fn core_title(title: &str) -> String {
    let folded = title.nfkc().collect::<String>();
    let cut = [" - ", " (", " ["]
        .iter()
        .filter_map(|marker| folded.find(marker))
        .filter(|&at| at > 0)
        .min()
        .unwrap_or(folded.len());
    normalize(&folded[..cut])
}

/// Artist-only matches closer than this may differ in every title character.
const SAME_CUT_SECS: f64 = 0.1;

/// Whether two titles can be one title in simplified and traditional Chinese:
/// same length, differing only in non-ASCII characters, and either sharing
/// half of them or belonging to recordings of the very same length.
fn script_variant(a: &str, b: &str, off_secs: f64) -> bool {
    let (len, other) = (a.chars().count(), b.chars().count());
    if len == 0 || len != other {
        return false;
    }
    let mut same = 0;
    for (x, y) in a.chars().zip(b.chars()) {
        if x == y {
            same += 1;
        } else if x.is_ascii() || y.is_ascii() {
            return false;
        }
    }
    same * 2 >= len || off_secs <= SAME_CUT_SECS
}

/// How surely a search result is the wanted recording (higher is surer), or
/// `None` if it must not be used. The duration must already agree within
/// `off_secs`. A wrong song is worse than no lyrics, so one matching name is
/// only enough when the other one plausibly differs in spelling: an artist
/// written in another script, or a simplified/traditional title.
pub(super) fn match_score<'a>(
    found_artists: impl IntoIterator<Item = &'a str>,
    found_title: &str,
    artist: &str,
    title: &str,
    off_secs: f64,
) -> Option<u8> {
    let mut artist_matches = false;
    let mut other_script = false;
    for name in found_artists {
        artist_matches |= names_overlap(name, artist);
        let name = normalize(name);
        other_script |= !name.is_empty() && name.is_ascii() != normalize(artist).is_ascii();
    }
    let (found, wanted) = (core_title(found_title), core_title(title));
    let title_matches = !found.is_empty() && found == wanted;
    match (artist_matches, title_matches) {
        (true, true) => Some(2),
        (false, true) if other_script => Some(1),
        (true, false) if script_variant(&found, &wanted, off_secs) => Some(0),
        _ => None,
    }
}
