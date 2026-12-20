//! NetEase Cloud Music (music.163.com): word-timed (`yrc`) lyrics, and line
//! timed (`lrc`) ones as a late fallback. It carries a lot of
//! Chinese-language music the others lack, but its API is unofficial and
//! undocumented, so every failure here (network, shape change, no match) is
//! `None` and never more than a missing source.
//!
//! Two requests per track: a search by "artist title", then the lyrics of the
//! best match. A match must agree on duration and on the artist or the title,
//! so a different song is never shown.

use super::cache::{read_cache, write_cache};
use super::timed::{self, DURATION_TOLERANCE_SECS, TimedLine};
use super::*;
use serde::Deserialize;
use std::path::Path;

const BASE: &str = "https://music.163.com";
const USER_AGENT: &str = "Mozilla/5.0";
const CREDIT: &str = "NetEase Cloud Music";

#[derive(Debug, Deserialize)]
struct SearchResponse {
    code: Option<i64>,
    result: Option<SearchResult>,
}

#[derive(Debug, Deserialize)]
struct SearchResult {
    songs: Option<Vec<Song>>,
}

#[derive(Debug, Deserialize)]
struct Song {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    artists: Vec<Artist>,
    /// Milliseconds.
    #[serde(default)]
    duration: u64,
}

#[derive(Debug, Deserialize)]
struct Artist {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct LyricResponse {
    code: Option<i64>,
    #[serde(default)]
    nolyric: bool,
    lrc: Option<LrcBody>,
    yrc: Option<LrcBody>,
}

#[derive(Debug, Deserialize)]
struct LrcBody {
    lyric: Option<String>,
}

/// The search result that is the same recording: within the duration
/// tolerance and passing `timed::match_score`. The surest match wins, then the
/// closest duration; ties keep NetEase's own ranking.
fn best_match<'a>(
    songs: &'a [Song],
    artist: &str,
    title: &str,
    target_secs: f64,
) -> Option<&'a Song> {
    songs
        .iter()
        .filter_map(|s| {
            let off = (s.duration as f64 / 1000.0 - target_secs).abs();
            if off > DURATION_TOLERANCE_SECS {
                return None;
            }
            let artists = s.artists.iter().map(|a| a.name.as_str());
            let score = timed::match_score(artists, &s.name, artist, title, off)?;
            Some((score, off, s))
        })
        .min_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, _, s)| s)
}

/// The songs in a search response. A body that is not a recognised answer
/// (rate limit, captive portal) is an error, not an empty result.
fn parse_songs(bytes: &[u8]) -> Result<Vec<Song>, String> {
    let parsed: SearchResponse = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    match parsed.code {
        Some(200) => {}
        Some(code) => return Err(format!("code {code}")),
        None if parsed.result.is_some() => {}
        None => return Err("unrecognised response".to_string()),
    }
    Ok(parsed.result.and_then(|r| r.songs).unwrap_or_default())
}

/// Whether a lyrics response answered the question, with or without lyrics.
fn is_answer(bytes: &[u8]) -> bool {
    serde_json::from_slice::<LyricResponse>(bytes).is_ok_and(|r| r.code == Some(200))
}

/// Lines from a lyrics response: the word-timed `yrc` sheet when it is usable,
/// else the line-timed `lrc` one. `None` when there is neither (an error code,
/// an instrumental, an empty or credits-only body).
fn parse_response(bytes: &[u8]) -> Option<Vec<TimedLine>> {
    let response: LyricResponse = serde_json::from_slice(bytes).ok()?;
    if response.code.is_some_and(|code| code != 200) || response.nolyric {
        return None;
    }
    // JSON metadata lines (`{...}`) don't have the line shape, so are skipped.
    let words = response
        .yrc
        .and_then(|body| body.lyric)
        .and_then(|yrc| timed::clean(timed::parse_timed(&yrc, '(', ')', false), ""));
    words.or_else(|| {
        let lines = lrc::parse_lrc(&response.lrc?.lyric?)
            .into_iter()
            .map(|l| TimedLine {
                start: l.timestamp.as_secs_f64(),
                text: l.text,
                words: l.words,
            })
            .collect();
        timed::clean(lines, "")
    })
}

fn search_blocking(agent: &ureq::Agent, query: &str) -> Result<Vec<Song>, String> {
    let response = agent
        .post(&format!("{BASE}/api/search/get"))
        .set("Referer", BASE)
        .set("User-Agent", USER_AGENT)
        .send_form(&[("s", query), ("type", "1"), ("limit", "10")])
        .map_err(|e| e.to_string())?;
    let bytes = crate::http::read_limited(response, crate::http::MAX_BODY_BYTES)?;
    parse_songs(&bytes)
}

/// A lyrics answer: the sheet if any, and whether it may be cached. A result
/// obtained while `v1` was failing may lack word timing the track does have,
/// so it is used but not kept.
struct Sheet {
    lines: Option<Vec<TimedLine>>,
    keep: bool,
}

/// The `v1` endpoint carries the word-timed sheet; the older one is the known
/// fallback should `v1` be refused or change shape.
fn lyrics_blocking(agent: &ureq::Agent, id: u64) -> Result<Sheet, String> {
    let get = |path: &str, params: &[(&str, &str)]| {
        let mut request = agent
            .get(&format!("{BASE}{path}"))
            .query("id", &id.to_string())
            .set("Referer", BASE)
            .set("User-Agent", USER_AGENT);
        for (key, value) in params {
            request = request.query(key, value);
        }
        let response = request.call().map_err(|e| e.to_string())?;
        crate::http::read_limited(response, crate::http::MAX_BODY_BYTES)
    };
    let v1 = get(
        "/api/song/lyric/v1",
        &[
            ("cp", "false"),
            ("lv", "0"),
            ("tv", "0"),
            ("rv", "0"),
            ("kv", "0"),
            ("yv", "0"),
            ("ytv", "0"),
            ("yrv", "0"),
        ],
    );
    let v1_answered = v1.as_ref().is_ok_and(|bytes| is_answer(bytes));
    if let Ok(bytes) = &v1
        && let Some(lines) = parse_response(bytes)
    {
        return Ok(Sheet {
            lines: Some(lines),
            keep: true,
        });
    }
    let old = get(
        "/api/song/lyric",
        &[("lv", "1"), ("kv", "-1"), ("tv", "-1")],
    )?;
    if !is_answer(&old) {
        return Err("unrecognised lyrics response".to_string());
    }
    Ok(Sheet {
        lines: parse_response(&old),
        keep: v1_answered,
    })
}

/// What the network said about a track.
#[derive(Debug, PartialEq)]
enum Fetched {
    /// The flag says whether the sheet may be cached.
    Synced(Vec<TimedLine>, bool),
    /// NetEase answered and has no usable sheet for the track.
    Miss,
    /// The request itself failed; says nothing about the track.
    Failed,
}

/// Synced lyrics for the track from the network. Every branch logs at `info!`,
/// like the other sources, so a missing sheet can be traced.
fn fetch(artist: &str, title: &str, duration_secs: f64) -> Fetched {
    let agent = crate::http::agent();
    let query = format!("{artist} {title}");
    let songs = match search_blocking(&agent, &query) {
        Ok(songs) => songs,
        Err(e) => {
            log::info!("netease_lyrics: search failed: {e}");
            return Fetched::Failed;
        }
    };
    let Some(song) = best_match(&songs, artist, title, duration_secs) else {
        log::info!(
            "netease_lyrics: no match for {query:?} within {DURATION_TOLERANCE_SECS}s ({} results)",
            songs.len()
        );
        return Fetched::Miss;
    };
    log::info!(
        "netease_lyrics: matched id={} {:?} ({:.1}s)",
        song.id,
        song.name,
        song.duration as f64 / 1000.0
    );
    match lyrics_blocking(&agent, song.id) {
        Ok(Sheet {
            lines: Some(lines),
            keep,
        }) => {
            log::info!("netease_lyrics[{}]: got {} lines", song.id, lines.len());
            Fetched::Synced(lines, keep)
        }
        Ok(Sheet { keep, .. }) => {
            log::info!("netease_lyrics[{}]: no usable synced sheet", song.id);
            if keep { Fetched::Miss } else { Fetched::Failed }
        }
        Err(e) => {
            log::info!("netease_lyrics[{}]: lyrics request failed: {e}", song.id);
            Fetched::Failed
        }
    }
}

/// A synced result for the track: the disk cache first, so a replay never
/// touches the network, then NetEase, storing what it returns. A definite
/// miss is cached for the negative TTL (so a plain-only track doesn't search
/// on every play); a failed request is not, and is retried on the next play.
pub fn lookup(
    cache_dir: &Path,
    track_uri: &str,
    artist: &str,
    title: &str,
    duration_secs: f64,
    now_unix: u64,
) -> Option<CachedLyrics> {
    let key = netease_cache_key(track_uri);
    if let Some(hit) = cached_synced(cache_dir, &key, now_unix) {
        return Some(hit);
    }
    // `cached_synced` ignores a fresh `NotFound`, which here means "asked
    // recently, nothing there".
    if matches!(
        read_cache(cache_dir, &key, now_unix),
        Some(CachedLyrics::NotFound)
    ) {
        return None;
    }
    let (lines, keep) = match fetch(artist, title, duration_secs) {
        Fetched::Synced(lines, keep) => (lines, keep),
        Fetched::Miss => {
            if let Err(e) = write_cache(cache_dir, &key, &CachedLyrics::NotFound, now_unix) {
                log::warn!("netease_lyrics: couldn't cache the miss: {e}");
            }
            return None;
        }
        Fetched::Failed => return None,
    };
    let result = timed::to_synced(lines, Some(CREDIT));
    if keep && let Err(e) = write_cache(cache_dir, &key, &result, now_unix) {
        log::warn!("netease_lyrics: couldn't cache the result: {e}");
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::timed::names_overlap;

    #[test]
    fn a_fresh_cached_miss_skips_the_network() {
        let dir =
            std::env::temp_dir().join(format!("anacrusis-test-netease-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let uri = "spotify:track:negcache";
        // A search for this gibberish would be a network call; the cached
        // miss must answer first.
        write_cache(
            &dir,
            &netease_cache_key(uri),
            &CachedLyrics::NotFound,
            1_000,
        )
        .unwrap();
        assert_eq!(lookup(&dir, uri, "a", "b", 100.0, 1_000 + 60), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn song(id: u64, name: &str, artists: &[&str], secs: f64) -> Song {
        Song {
            id,
            name: name.to_string(),
            artists: artists
                .iter()
                .map(|a| Artist {
                    name: a.to_string(),
                })
                .collect(),
            duration: (secs * 1000.0) as u64,
        }
    }

    #[test]
    fn matches_the_same_recording_despite_simplified_vs_traditional_title() {
        // The real case: Spotify has 自愛·在 / DreamBeach, NetEase 自爱·在 /
        // DreamBeach梦想海滩, and the durations agree to the millisecond.
        let songs = vec![
            song(1, "自爱·在", &["DreamBeach梦想海滩", "张三"], 189.699),
            song(2, "꿈결같아서", &["MINNIE"], 249.217),
        ];
        assert_eq!(
            best_match(&songs, "DreamBeach", "自愛·在", 189.699).map(|s| s.id),
            Some(1)
        );
    }

    #[test]
    fn a_wrong_duration_is_never_accepted_even_with_the_right_names() {
        let songs = vec![song(1, "Song", &["Artist"], 300.0)];
        assert!(best_match(&songs, "Artist", "Song", 200.0).is_none());
    }

    #[test]
    fn matching_duration_alone_is_not_enough() {
        let songs = vec![song(1, "Other Tune", &["Someone Else"], 200.0)];
        assert!(best_match(&songs, "Artist", "Song", 200.0).is_none());
    }

    #[test]
    fn the_title_can_stand_in_for_a_differently_spelled_artist() {
        let songs = vec![song(1, "Song Title", &["艺人"], 200.5)];
        assert_eq!(
            best_match(&songs, "Artist", "song title!", 200.0).map(|s| s.id),
            Some(1)
        );
    }

    #[test]
    fn the_closest_duration_wins_and_ties_keep_ranking() {
        let songs = vec![
            song(1, "Song", &["Artist"], 201.5),
            song(2, "Song", &["Artist"], 200.2),
            song(3, "Song", &["Artist"], 200.2),
        ];
        assert_eq!(
            best_match(&songs, "Artist", "Song", 200.0).map(|s| s.id),
            Some(2)
        );
    }

    fn clean(lines: Vec<(f64, String)>) -> Vec<TimedLine> {
        let lines = lines
            .into_iter()
            .map(|(start, text)| TimedLine {
                start,
                text,
                words: Vec::new(),
            })
            .collect();
        timed::clean(lines, "").unwrap()
    }

    fn texts(lines: Vec<TimedLine>) -> Vec<String> {
        lines.into_iter().map(|l| l.text).collect()
    }

    #[test]
    fn an_empty_name_never_matches() {
        assert!(!names_overlap("", "Artist"));
        assert!(!names_overlap("Artist", "  !! "));
    }

    #[test]
    fn another_song_by_the_artist_never_matches() {
        let songs = vec![
            song(1, "Song B", &["Artist"], 200.0),
            song(2, "Song A", &["Artist"], 200.6),
        ];
        assert_eq!(
            best_match(&songs, "Artist", "Song A", 200.0).map(|s| s.id),
            Some(2)
        );
        assert!(best_match(&songs[..1], "Artist", "Song A", 200.0).is_none());
    }

    #[test]
    fn a_same_titled_song_by_another_artist_is_rejected() {
        let songs = vec![song(1, "Hello", &["Someone Else"], 200.0)];
        assert!(best_match(&songs, "Artist", "Hello", 200.0).is_none());
    }

    #[test]
    fn a_one_character_title_is_not_matched_inside_a_longer_one() {
        let songs = vec![song(1, "爱情", &["Other"], 200.0)];
        assert!(best_match(&songs, "Artist", "爱", 200.0).is_none());
    }

    #[test]
    fn leading_credit_lines_are_dropped_but_lyrics_with_colons_survive() {
        let lines = vec![
            (0.0, "作词 : 张三".to_string()),
            (1.0, "作曲 : 李四".to_string()),
            (3.0, "制作人 : Sirius 孙明旭".to_string()),
            (15.66, "天气很好".to_string()),
            (20.0, "他说: 别走".to_string()),
        ];
        assert_eq!(texts(clean(lines)), ["天气很好", "他说: 别走"]);
    }

    #[test]
    fn a_colon_after_the_credit_window_is_lyrics() {
        let lines = vec![
            (30.0, "Note: this is a lyric".to_string()),
            (31.0, "more".to_string()),
        ];
        assert_eq!(texts(clean(lines)), ["Note: this is a lyric", "more"]);
    }

    #[test]
    fn parses_a_real_shaped_response() {
        let body = r#"{"sgc":false,"code":200,"lrc":{"version":3,"lyric":"[00:00.00] 作词 : 张三\n[00:01.00] 作曲 : 李四\n[00:15.66]天气很好\n[00:16.80]我们一起散步\n"},"tlyric":{"lyric":null}}"#;
        assert_eq!(
            texts(parse_response(body.as_bytes()).unwrap()),
            ["天气很好", "我们一起散步"]
        );
    }

    #[test]
    fn instrumentals_errors_and_stubs_are_not_lyrics() {
        let nolyric = r#"{"code":200,"nolyric":true}"#;
        assert_eq!(parse_response(nolyric.as_bytes()), None);
        let error = r#"{"code":404}"#;
        assert_eq!(parse_response(error.as_bytes()), None);
        let credits_only =
            r#"{"code":200,"lrc":{"lyric":"[00:00.00] 作词 : a\n[00:01.00] 作曲 : b\n"}}"#;
        assert_eq!(parse_response(credits_only.as_bytes()), None);
        let one_line = r#"{"code":200,"lrc":{"lyric":"[00:20.00]only line\n"}}"#;
        assert_eq!(parse_response(one_line.as_bytes()), None);
        assert_eq!(parse_response(b"not json"), None);
    }

    #[test]
    fn a_search_with_no_result_block_is_empty_not_an_error() {
        assert!(parse_songs(br#"{"code":200}"#).unwrap().is_empty());
    }

    #[test]
    fn error_bodies_are_failures_not_misses() {
        for body in [r#"{"code":-460}"#, "{}", "<html>"] {
            assert!(parse_songs(body.as_bytes()).is_err(), "{body}");
            assert!(!is_answer(body.as_bytes()), "{body}");
        }
    }

    /// Hits the real NetEase API, so it is skipped by default. Run with
    /// `cargo test netease_live -- --ignored` to check the unofficial API still
    /// has the shape this module expects.
    #[test]
    #[ignore = "needs network access to music.163.com"]
    fn netease_live_finds_the_lyrics_spotify_lacks() {
        // 自愛·在 by DreamBeach: no lyrics on Spotify, Spicy, YouTube Music or lrclib.
        let Fetched::Synced(lines, _) = fetch("DreamBeach", "自愛·在", 189.699) else {
            panic!("a synced sheet");
        };
        assert!(lines.len() > 20, "{} lines", lines.len());
        assert_eq!(lines[0].text, "天气很好", "credits were stripped");
    }
}

#[cfg(test)]
mod yrc_tests {
    use super::*;

    fn body(yrc: &str, lrc: &str) -> Vec<u8> {
        serde_json::json!({"code": 200, "yrc": {"lyric": yrc}, "lrc": {"lyric": lrc}})
            .to_string()
            .into_bytes()
    }

    fn assert_concat(lines: &[TimedLine]) {
        for line in lines {
            if !line.words.is_empty() {
                let joined: String = line.words.iter().map(|w| w.text.as_str()).collect();
                assert_eq!(joined, line.text);
            }
        }
    }

    #[test]
    fn yrc_words_are_absolute_and_preferred_over_lrc() {
        let yrc = "{\"t\":0,\"c\":[{\"tx\":\"作词\"}]}\n\
                   [12580,900](12580,250,0)难(12830,300,0)以 (13130,350,0)忘记\n\
                   [14000,500](14000,200,0)hello (14200,300,0)(oh) \n";
        let lines = parse_response(&body(yrc, "[00:12.58]x\n[00:14.00]y")).unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].start, 12.58);
        assert_eq!(lines[0].text, "难以 忘记");
        assert_eq!(lines[0].words[1].start, 12.83);
        assert_eq!(lines[0].words[1].end, 13.13);
        assert_eq!(lines[1].text, "hello (oh)");
        assert_concat(&lines);
    }

    #[test]
    fn unusable_yrc_falls_back_to_lrc() {
        for yrc in [
            "",
            "garbage",
            "[12,",
            "{\"t\":0}",
            "[100,5](100,5,0)only one line",
        ] {
            let lines = parse_response(&body(yrc, "[00:20.00]a\n[00:21.00]b")).unwrap();
            assert_eq!(lines.len(), 2, "{yrc:?}");
            assert!(lines.iter().all(|l| l.words.is_empty()));
        }
    }

    #[test]
    fn overlapping_zero_length_and_truncated_words_stay_ordered() {
        let yrc = "[1000,900](1000,800,0)a (1200,0,0)b (1100,100,0)c(1500,\n\
                   [3000,500](3000,500,0)d\n\
                   [99999999999999999999,1](1,1,0)huge\n";
        let lines = parse_response(&body(yrc, "")).unwrap();
        assert_eq!(lines.len(), 2);
        let w = &lines[0].words;
        assert!(
            w.windows(2)
                .all(|p| p[0].end <= p[1].start && p[0].start <= p[1].start),
            "{w:?}"
        );
        assert!(w.iter().all(|w| w.end >= w.start));
        assert_concat(&lines);
    }

    #[test]
    fn credit_lines_are_stripped_from_yrc() {
        let yrc = "[0,500](0,500,0)作词 : 某人\n[1000,500](1000,500,0)编曲：某人\n\
                   [12000,500](12000,500,0)第一句\n[13000,500](13000,500,0)第二句\n";
        let lines = parse_response(&body(yrc, "")).unwrap();
        assert_eq!(lines[0].text, "第一句");
    }

    #[test]
    fn errors_and_garbage_are_not_lyrics() {
        assert!(parse_response(b"not json").is_none());
        assert!(parse_response(br#"{"code":404}"#).is_none());
        assert!(parse_response(br#"{"code":200,"nolyric":true}"#).is_none());
        assert!(parse_response(br#"{"code":200,"yrc":5}"#).is_none());
    }

    #[test]
    fn matching_normalises_width_and_featured_artists() {
        let songs = vec![song_named(
            1,
            "Ｓｏｎｇ (feat. Guest)",
            "ＡＲＴＩＳＴ",
            200.0,
        )];
        assert!(best_match(&songs, "Artist", "Song", 200.0).is_some());
        let songs = vec![song_named(2, "Other", "A", 200.0)];
        assert!(best_match(&songs, "Banana", "Song", 200.0).is_none());
    }

    fn song_named(id: u64, name: &str, artist: &str, secs: f64) -> Song {
        Song {
            id,
            name: name.into(),
            artists: vec![Artist {
                name: artist.into(),
            }],
            duration: (secs * 1000.0) as u64,
        }
    }
}
