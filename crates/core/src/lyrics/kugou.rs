//! Kugou (kugou.com) word-timed lyrics. The API is unofficial and
//! undocumented, so every failure here (network, shape change, no match) is
//! `None` and never more than a missing source.
//!
//! Two requests per track: a search by "artist - title", then the KRC sheet of
//! the best match, which is XOR-obfuscated and zlib-compressed.

use super::cache::{read_cache, write_cache};
use super::timed::{self, DURATION_TOLERANCE_SECS, TimedLine};
use super::{CachedLyrics, kugou_cache_key};
use base64::Engine;
use serde_json::Value;
use std::io::Read;
use std::path::Path;

/// HTTPS only: a plain-HTTP fallback would let the network choose the lyrics.
const BASE: &str = "https://lyrics.kugou.com";
const CREDIT: &str = "Kugou";
const KEY: [u8; 16] = [
    64, 71, 97, 119, 94, 50, 116, 71, 81, 54, 49, 45, 206, 210, 110, 105,
];
/// Cap on the inflated sheet; a real one is some tens of kilobytes.
const MAX_KRC_BYTES: u64 = 1024 * 1024;

struct Candidate {
    id: String,
    accesskey: String,
    duration_ms: f64,
    song: String,
    singer: String,
}

/// The candidates in a search response. A body that is not a recognised
/// answer (error status, captive portal) is an error, not an empty result.
fn parse_search(bytes: &[u8]) -> Result<Vec<Candidate>, String> {
    let root: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let list = root
        .get("candidates")
        .and_then(Value::as_array)
        .filter(|_| root.get("status").is_none_or(|s| s.as_u64() == Some(200)))
        .ok_or("unrecognised search response")?;
    // Ids and durations have been seen as both numbers and strings.
    let text = |v: &Value| match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    Ok(list
        .iter()
        .filter_map(|c| {
            Some(Candidate {
                id: text(c.get("id")?)?,
                accesskey: text(c.get("accesskey")?)?,
                duration_ms: text(c.get("duration")?)?.parse().ok()?,
                song: c.get("song").and_then(text).unwrap_or_default(),
                singer: c.get("singer").and_then(text).unwrap_or_default(),
            })
        })
        .collect())
}

/// The same recording: within the duration tolerance and passing
/// `timed::match_score`. The surest match wins, then the closest duration;
/// ties keep Kugou's ranking.
fn best_candidate<'a>(
    candidates: &'a [Candidate],
    artist: &str,
    title: &str,
    target_secs: f64,
) -> Option<&'a Candidate> {
    candidates
        .iter()
        .filter_map(|c| {
            let off = (c.duration_ms / 1000.0 - target_secs).abs();
            if off > DURATION_TOLERANCE_SECS {
                return None;
            }
            let score = timed::match_score([c.singer.as_str()], &c.song, artist, title, off)?;
            Some((score, off, c))
        })
        .min_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, _, c)| c)
}

/// The KRC text: `krc1` magic, XOR with `KEY`, then zlib. `None` for anything
/// truncated, oversized or otherwise unreadable.
fn decode_krc(content: &[u8]) -> Option<String> {
    let body: Vec<u8> = content
        .strip_prefix(b"krc1")?
        .iter()
        .zip(KEY.iter().cycle())
        .map(|(b, k)| b ^ k)
        .collect();
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(body.as_slice())
        .take(MAX_KRC_BYTES + 1)
        .read_to_end(&mut out)
        .ok()?;
    if out.len() as u64 > MAX_KRC_BYTES {
        return None;
    }
    String::from_utf8(out).ok()
}

fn parse_krc(text: &str, title: &str) -> Vec<TimedLine> {
    timed::clean(timed::parse_timed(text, '<', '>', true), title).unwrap_or_default()
}

/// Lines from a `/download` response, `Ok(None)` when the sheet is unusable
/// and `Err` when the body carries no sheet at all.
fn parse_download(bytes: &[u8], title: &str) -> Result<Option<Vec<TimedLine>>, String> {
    let root: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let content = root
        .get("content")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .ok_or("no content in download response")?;
    let content = base64::engine::general_purpose::STANDARD
        .decode(content)
        .map_err(|e| e.to_string())?;
    Ok(decode_krc(&content)
        .map(|text| parse_krc(&text, title))
        .filter(|lines| !lines.is_empty()))
}

fn get(agent: &ureq::Agent, path: &str, query: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let mut request = agent
        .get(&format!("{BASE}{path}"))
        .set("User-Agent", "Mozilla/5.0");
    for (key, value) in query {
        request = request.query(key, value);
    }
    let response = request.call().map_err(|e| e.to_string())?;
    crate::http::read_limited(response, crate::http::MAX_BODY_BYTES)
}

/// `Ok(None)` means Kugou answered and has nothing; `Err` says nothing about
/// the track.
fn fetch(artist: &str, title: &str, duration_secs: f64) -> Result<Option<Vec<TimedLine>>, String> {
    let agent = crate::http::agent();
    let duration_ms = format!("{}", (duration_secs * 1000.0).round() as u64);
    let found = get(
        &agent,
        "/search",
        &[
            ("ver", "1"),
            ("man", "yes"),
            ("client", "pc"),
            ("keyword", &format!("{artist} - {title}")),
            ("duration", &duration_ms),
            ("hash", ""),
        ],
    )?;
    let candidates = parse_search(&found)?;
    let Some(best) = best_candidate(&candidates, artist, title, duration_secs) else {
        log::info!(
            "kugou_lyrics: no match for {artist:?} - {title:?} ({} candidates)",
            candidates.len()
        );
        return Ok(None);
    };
    let bytes = get(
        &agent,
        "/download",
        &[
            ("ver", "1"),
            ("client", "pc"),
            ("id", &best.id),
            ("accesskey", &best.accesskey),
            ("fmt", "krc"),
            ("charset", "utf8"),
        ],
    )?;
    parse_download(&bytes, title)
}

/// A synced result for the track: the disk cache first, then Kugou, storing
/// what it returns. A definite miss is cached for the negative TTL; a failed
/// request is not, and is retried on the next play.
pub fn lookup(
    cache_dir: &Path,
    track_uri: &str,
    artist: &str,
    title: &str,
    duration_secs: f64,
    now_unix: u64,
) -> Option<CachedLyrics> {
    let key = kugou_cache_key(track_uri);
    match read_cache(cache_dir, &key, now_unix) {
        Some(CachedLyrics::NotFound) => return None,
        Some(hit) => return Some(hit),
        None => {}
    }
    let result = match fetch(artist, title, duration_secs) {
        Ok(Some(lines)) => timed::to_synced(lines, Some(CREDIT)),
        Ok(None) => CachedLyrics::NotFound,
        Err(e) => {
            log::info!("kugou_lyrics: request failed: {e}");
            return None;
        }
    };
    if let Err(e) = write_cache(cache_dir, &key, &result, now_unix) {
        log::warn!("kugou_lyrics: couldn't cache the result: {e}");
    }
    Some(result).filter(|r| !matches!(r, CachedLyrics::NotFound))
}

#[cfg(test)]
mod krc_tests {
    use super::*;
    use std::io::Write;

    fn encode(text: &[u8]) -> Vec<u8> {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(text).unwrap();
        let mut out = b"krc1".to_vec();
        out.extend(
            z.finish()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(i, b)| b ^ KEY[i % KEY.len()]),
        );
        out
    }

    const KRC: &str = "\u{feff}[ar:x]\r\n[language:eyJ9]\r\n[0,900]<0,900,0>Artist - Title\r\n\
        [1000,900]<0,300,0>\u{4f60}<300,300,0>\u{597d} <600,0,0>\u{5417}\r\n\
        [12000,800]<0,400,0>sing <400,400,0>along\r\n";

    #[test]
    fn decodes_and_offsets_are_relative_to_the_line() {
        let text = decode_krc(&encode(KRC.as_bytes())).unwrap();
        let lines = parse_krc(&text, "Title");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "\u{4f60}\u{597d} \u{5417}");
        assert_eq!(lines[0].words[1].start, 1.3);
        assert_eq!(lines[0].words[2].start, lines[0].words[2].end);
        assert_eq!(lines[1].words[1].start, 12.4);
        assert_eq!(lines[1].words[1].end, 12.8);
        for l in &lines {
            let joined: String = l.words.iter().map(|w| w.text.as_str()).collect();
            assert_eq!(joined, l.text);
        }
    }

    #[test]
    fn truncated_wrong_magic_and_garbage_are_rejected() {
        let good = encode(KRC.as_bytes());
        assert!(decode_krc(&good[..good.len() / 2]).is_none());
        assert!(decode_krc(b"krc1garbage").is_none());
        assert!(decode_krc(b"nope").is_none());
        assert!(decode_krc(b"").is_none());
        assert!(parse_krc("[1,<<<>\n<0,1,0>\n[a,b]x", "t").is_empty());
    }

    #[test]
    fn an_inflate_bomb_is_bounded() {
        let bomb = encode(&vec![b'a'; MAX_KRC_BYTES as usize + 1]);
        assert!(decode_krc(&bomb).is_none());
    }

    #[test]
    fn a_version_suffix_does_not_keep_the_header_and_credits() {
        let krc = "[0,500]<0,500,0>Artist - Song\n[600,300]<0,300,0>\u{4f5c}\u{8bcd}\u{ff1a}x\n\
                   [12000,500]<0,500,0>one\n[13000,500]<0,500,0>two\n";
        let lines = parse_krc(krc, "Song - Remastered 2011");
        assert_eq!(lines[0].text, "one");
    }

    #[test]
    fn adjacent_tags_do_not_split_a_word() {
        let lines = parse_krc(
            "[1000,900]<0,300,0>Hel<300,0,0><300,300,0>lo\n[3000,500]<0,500,0>x\n",
            "t",
        );
        assert_eq!(lines[0].text, "Hello");
    }

    #[test]
    fn search_and_download_bodies_parse_defensively() {
        let body = br#"{"candidates":[{"id":"7","accesskey":"K","duration":200000,"song":"Song","singer":"Artist"},
            {"id":8,"accesskey":"L","duration":300000,"song":"Song","singer":"Artist"},{"junk":1}]}"#;
        let found = parse_search(body).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(
            best_candidate(&found, "Artist", "Song", 200.5).unwrap().id,
            "7"
        );
        assert!(best_candidate(&found, "Artist", "Song", 250.0).is_none());
        assert!(best_candidate(&found, "Nobody", "Else", 200.0).is_none());
        assert!(parse_search(b"<html>").is_err());
        assert!(parse_search(br#"{"status":500,"candidates":[]}"#).is_err());
        assert!(parse_search(br#"{"errcode":1}"#).is_err());

        use base64::Engine;
        let content = base64::engine::general_purpose::STANDARD.encode(encode(KRC.as_bytes()));
        let body = serde_json::json!({ "content": content }).to_string();
        assert_eq!(
            parse_download(body.as_bytes(), "Title")
                .unwrap()
                .unwrap()
                .len(),
            2
        );
        assert!(parse_download(br#"{"content":"!!"}"#, "Title").is_err());
        assert!(parse_download(br#"{}"#, "Title").is_err());
        assert_eq!(
            parse_download(br#"{"content":"bm9wZQ=="}"#, "Title"),
            Ok(None)
        );
    }
}
