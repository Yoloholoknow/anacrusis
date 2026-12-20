//! Fetching lyrics for a track from the sources in priority order.
//!
//! Results are ranked word timing over line timing over untimed text.
//!
//! 1. Spicy Lyrics' developer API (only with a configured key). A word-level
//!    answer ends the search; a line-level one is kept while step 2 runs.
//! 2. The word-level sources, concurrently and for at most `WORD_WAIT`:
//!    Unison (looked up by Spotify id and the recording's ISRC), then the AMLL
//!    TTML DB, NetEase, Kugou and lrclib's enhanced LRC, in that priority.
//! 3. Otherwise the best line-level sheet, in order: Spicy, Spotify's own
//!    (over the librespot session), YouTube Music, lrclib, NetEase, Kugou.
//!    Unison and AMLL line sheets come before NetEase's.
//!    Spotify and YouTube Music are asked while step 2 runs. lrclib runs on a
//!    dedicated thread because its client is blocking, and is the only source
//!    that can answer plain, instrumental or not-found.
//!
//! A source answering "nothing usable" is `None`, which falls through.
//! Results come back on a channel tagged with the request's generation, so
//! the caller can drop an answer for a track that has since been skipped.

use super::cache::{read_cache, write_cache};
use super::spicy::{SpicyAnswer, SpicyClient, SpicyLyrics};
use super::{
    CachedLyrics, LyricsClient, cached_synced, kugou, lrclib_cache_key, netease, spicy_cache_key,
    spotify_lyrics, store_synced, ttml, ytmusic,
};
use crate::paths::cache_dir;
use librespot_core::session::Session;
use librespot_core::{SpotifyId, SpotifyUri};
use librespot_metadata::{Metadata, Track};
use std::future::Future;
use std::pin::Pin;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
use tokio::task::JoinSet;

/// Longest the word-level sources are waited for. A slower answer still lands
/// in its cache and is used on the next play.
const WORD_WAIT: Duration = Duration::from_secs(4);

/// Longest the ISRC lookup may hold up the sources that need it.
const ISRC_WAIT: Duration = Duration::from_secs(2);

/// What the sources need to identify a track.
#[derive(Clone)]
pub struct TrackMeta {
    pub track_id: String,
    pub artist: String,
    pub title: String,
    pub album: Option<String>,
    pub duration_ms: u32,
}

/// What the lrclib thread is asked: the request, plus untimed text from an
/// earlier source to show if lrclib finds nothing either.
type LrclibRequest = (u64, TrackMeta, Option<String>);

pub struct LyricsPipeline {
    lrclib_tx: Sender<LrclibRequest>,
    result_tx: Sender<(u64, CachedLyrics)>,
    spicy: std::sync::Mutex<Option<SpicyClient>>,
}

impl LyricsPipeline {
    /// Starts the lrclib thread. Returns the receiver for every source's
    /// results.
    pub fn new(spicy: Option<SpicyClient>) -> (Self, Receiver<(u64, CachedLyrics)>) {
        let (lrclib_tx, lrclib_rx) = mpsc::channel::<LrclibRequest>();
        let (result_tx, result_rx) = mpsc::channel();

        let thread_tx = result_tx.clone();
        std::thread::spawn(move || {
            let client = LyricsClient::new(cache_dir());
            for (generation, meta, plain) in lrclib_rx {
                let result = lrclib_fetch(&client, &meta);
                if !wants_netease(&result) {
                    if thread_tx.send((generation, result)).is_err() {
                        return;
                    }
                    continue;
                }
                // The last resorts can hang (a failed or unfinished word-stage
                // request is asked again), so they must not hold up the next
                // track's lrclib fetch.
                let tx = thread_tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send((generation, last_resort(&meta, result, plain)));
                });
            }
        });

        (
            Self {
                lrclib_tx,
                result_tx,
                spicy: std::sync::Mutex::new(spicy),
            },
            result_rx,
        )
    }

    /// Swaps the Spicy Lyrics key in or out, from the next request on.
    pub fn set_spicy(&self, spicy: Option<SpicyClient>) {
        *self.spicy.lock().unwrap_or_else(|e| e.into_inner()) = spicy;
    }

    /// Starts the source chain for `meta`. The answer arrives on the
    /// receiver returned by `new`, tagged `generation`.
    pub fn request(&self, session: &Session, generation: u64, meta: TrackMeta) {
        let Some(track_id) = parse_track_id(&meta.track_id) else {
            let _ = self.lrclib_tx.send((generation, meta, None));
            return;
        };
        let session = session.clone();
        let spicy = self.spicy.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let result_tx = self.result_tx.clone();
        let lrclib_tx = self.lrclib_tx.clone();
        tokio::spawn(async move {
            let mut plain = None;
            let mut spicy_line = None;
            if let (Some(client), Ok(base62)) = (&spicy, track_id.to_base62()) {
                match spicy_lookup(client, &meta.track_id, &base62).await {
                    Lookup::Found(found) if rank(&found) == RANK_WORD => {
                        let _ = result_tx.send((generation, found));
                        return;
                    }
                    Lookup::Found(found) => spicy_line = Some(found),
                    Lookup::Plain(text) => plain = Some(text),
                    Lookup::Nothing => {}
                }
            }
            let (artist, title) = (meta.artist.clone(), meta.title.clone());
            let duration_secs = meta.duration_ms as f64 / 1000.0;
            let exact_session = session.clone();
            let line = async move {
                if spicy_line.is_some() {
                    return spicy_line;
                }
                if let Some(found) = spotify_lyrics(&session, track_id).await {
                    return Some(found);
                }
                ytmusic::ytmusic_lyrics(&artist, &title, duration_secs).await
            };
            // A word-level hit answers at once, without waiting for `line`.
            let word = first_word_level(word_sources(&exact_session, track_id, &meta), WORD_WAIT);
            tokio::pin!(line, word);
            let mut line_done = None;
            let word = loop {
                tokio::select! {
                    found = &mut word => break found,
                    found = &mut line, if line_done.is_none() => line_done = Some(found),
                }
            };
            let found = match word {
                Some(found) => Some(found),
                None => match line_done {
                    Some(found) => found,
                    None => line.await,
                },
            };
            if let Some(found) = found {
                let _ = result_tx.send((generation, found));
                return;
            }
            let _ = lrclib_tx.send((generation, meta, plain));
        });
    }
}

/// NetEase's or Kugou's synced sheet if there is one (a cache read when the
/// word stage got an answer), else what lrclib said or the untimed `plain`.
fn last_resort(meta: &TrackMeta, result: CachedLyrics, plain: Option<String>) -> CachedLyrics {
    let result = exact_cached(meta)
        .or_else(|| netease_lookup(meta))
        .or_else(|| kugou_lookup(meta))
        .unwrap_or(result);
    let (result, swapped) = with_plain_fallback(result, plain);
    let key = lrclib_cache_key(&meta.track_id);
    // Replace lrclib's cached miss, so a replay shows the text too instead of
    // reading "not found" back. With no cached miss the request failed, and
    // lrclib should be asked again.
    if swapped && read_cache(&cache_dir(), &key, unix_now()) == Some(CachedLyrics::NotFound) {
        let _ = write_cache(&cache_dir(), &key, &result, unix_now());
    }
    result
}

/// One source's eventual answer.
type Source = Pin<Box<dyn Future<Output = Option<CachedLyrics>> + Send>>;

const RANK_WORD: u8 = 3;

/// Word timing beats line timing beats untimed text beats nothing.
fn rank(result: &CachedLyrics) -> u8 {
    match result {
        CachedLyrics::Synced { words, .. } if words.iter().any(|w| !w.is_empty()) => RANK_WORD,
        CachedLyrics::Synced { .. } => 2,
        CachedLyrics::Plain { .. } | CachedLyrics::Instrumental => 1,
        CachedLyrics::NotFound => 0,
    }
}

/// Runs the sources concurrently and returns the word-level answer of the
/// earliest one in the list that has one. Returns as soon as no earlier source
/// can still win, or after `wait` with the best that arrived.
async fn first_word_level(sources: Vec<Source>, wait: Duration) -> Option<CachedLyrics> {
    let mut pending = vec![true; sources.len()];
    let mut set = JoinSet::new();
    for (i, source) in sources.into_iter().enumerate() {
        set.spawn(async move { (i, source.await) });
    }
    let deadline = tokio::time::Instant::now() + wait;
    let mut best: Option<(usize, CachedLyrics)> = None;
    while let Ok(Some(joined)) = tokio::time::timeout_at(deadline, set.join_next()).await {
        // A panicked source stays pending and only costs the rest of the wait.
        let Ok((i, result)) = joined else { continue };
        pending[i] = false;
        if let Some(result) = result.filter(|r| rank(r) == RANK_WORD)
            && best.as_ref().is_none_or(|(b, _)| i < *b)
        {
            best = Some((i, result));
        }
        if let Some((b, _)) = &best
            && !pending[..*b].contains(&true)
        {
            break;
        }
    }
    best.map(|(_, result)| result)
}

/// A blocking lookup as a source. It runs to completion (and fills its cache)
/// even if nobody is waiting any more.
fn blocking_source(meta: &TrackMeta, lookup: fn(&TrackMeta) -> Option<CachedLyrics>) -> Source {
    let meta = meta.clone();
    // Spawned now, not on first poll, so dropping the source cannot cancel it.
    let task = tokio::task::spawn_blocking(move || lookup(&meta));
    Box::pin(async move { task.await.unwrap_or_default() })
}

/// The word-level sources, highest priority first.
fn word_sources(session: &Session, id: SpotifyId, meta: &TrackMeta) -> Vec<Source> {
    vec![
        exact_source(session.clone(), id, meta.clone()),
        blocking_source(meta, amll_lookup),
        blocking_source(meta, netease_lookup),
        blocking_source(meta, kugou_lookup),
        blocking_source(meta, |meta| {
            Some(lrclib_fetch(&LyricsClient::new(cache_dir()), meta))
        }),
    ]
}

/// The recording's ISRC, from Spotify's track metadata.
async fn isrc_of(session: &Session, id: SpotifyId) -> Option<String> {
    let uri = SpotifyUri::Track { id };
    let track = tokio::time::timeout(ISRC_WAIT, Track::get(session, &uri))
        .await
        .ok()?
        .inspect_err(|e| log::info!("lyrics: no track metadata: {e}"))
        .ok()?;
    track
        .external_ids
        .iter()
        .find(|e| e.external_type.eq_ignore_ascii_case("isrc"))
        .map(|e| e.id.to_ascii_uppercase())
        // It goes into a URL path.
        .filter(|isrc| isrc.len() == 12 && isrc.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Unison, asked once the ISRC is known.
fn exact_source(session: Session, id: SpotifyId, meta: TrackMeta) -> Source {
    let task = tokio::spawn(async move {
        let isrc = isrc_of(&session, id).await;
        let Ok(base62) = id.to_base62() else {
            return None;
        };
        tokio::task::spawn_blocking(move || {
            ttml::unison(
                &cache_dir(),
                &meta.track_id,
                &base62,
                isrc.as_deref(),
                &meta.title,
                unix_now(),
            )
        })
        .await
        .unwrap_or_default()
    });
    Box::pin(async move { task.await.unwrap_or_default() })
}

fn amll_lookup(meta: &TrackMeta) -> Option<CachedLyrics> {
    let base62 = parse_track_id(&meta.track_id)?.to_base62().ok()?;
    ttml::amll(
        &cache_dir(),
        &meta.track_id,
        &base62,
        &meta.title,
        unix_now(),
    )
}

/// What the exact-recording sources stored for this track during the word
/// stage.
fn exact_cached(meta: &TrackMeta) -> Option<CachedLyrics> {
    ["unison", "amll"].iter().find_map(|source| {
        cached_synced(
            &cache_dir(),
            &format!("{source}:{}", meta.track_id),
            unix_now(),
        )
    })
}

fn netease_lookup(meta: &TrackMeta) -> Option<CachedLyrics> {
    netease::lookup(
        &cache_dir(),
        &meta.track_id,
        &meta.artist,
        &meta.title,
        meta.duration_ms as f64 / 1000.0,
        unix_now(),
    )
}

fn kugou_lookup(meta: &TrackMeta) -> Option<CachedLyrics> {
    kugou::lookup(
        &cache_dir(),
        &meta.track_id,
        &meta.artist,
        &meta.title,
        meta.duration_ms as f64 / 1000.0,
        unix_now(),
    )
}

fn lrclib_fetch(client: &LyricsClient, meta: &TrackMeta) -> CachedLyrics {
    client.fetch(
        &lrclib_cache_key(&meta.track_id),
        &meta.artist,
        &meta.title,
        meta.album.as_deref().filter(|a| !a.is_empty()),
        meta.duration_ms,
    )
}

fn parse_track_id(uri: &str) -> Option<SpotifyId> {
    SpotifyUri::from_uri(uri)
        .ok()
        .and_then(|uri| SpotifyId::try_from(&uri).ok())
}

/// Spicy Lyrics for one track: a cached synced result first (so a replay
/// never spends rate-limit quota), then the API, storing whatever it returns.
/// A stale lrclib `Plain`/`NotFound` entry is deliberately not a hit (see
/// `cached_synced`), and a synced result overwrites it.
async fn spicy_lookup(client: &SpicyClient, track_uri: &str, base62_id: &str) -> Lookup {
    let dir = cache_dir();
    let now_unix = unix_now();
    // Its own cache key: entries from before word timing existed sit under
    // the plain uri and are never read here, so they refresh on next play.
    let key = spicy_cache_key(track_uri);
    if let Some(hit) = cached_synced(&dir, &key, now_unix) {
        return Lookup::Found(hit);
    }
    let SpicyLyrics {
        lines,
        words,
        credit,
    } = match client.answer(base62_id).await {
        SpicyAnswer::Synced(lyrics) => lyrics,
        SpicyAnswer::Plain(text) => return Lookup::Plain(text),
        SpicyAnswer::Nothing => return Lookup::Nothing,
    };
    if let Err(e) = store_synced(
        &dir,
        &key,
        lines.clone(),
        words.clone(),
        Some(credit.clone()),
        now_unix,
    ) {
        log::warn!("spicy_lyrics[{base62_id}]: couldn't cache the result: {e}");
    }
    Lookup::Found(CachedLyrics::Synced {
        lines,
        words,
        credit: Some(credit),
    })
}

/// What `spicy_lookup` found.
enum Lookup {
    Found(CachedLyrics),
    /// Untimed text only: shown if no later source has a synced sheet.
    Plain(String),
    Nothing,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Whether NetEase is worth asking: nothing was found, or only untimed text
/// was. Synced lyrics and instrumentals are final.
fn wants_netease(result: &CachedLyrics) -> bool {
    matches!(result, CachedLyrics::NotFound | CachedLyrics::Plain { .. })
}

/// Swaps in untimed text when the source chain ended in "not found". Anything
/// lrclib did find (synced, plain, instrumental) wins over it. The flag says
/// whether the swap happened.
fn with_plain_fallback(result: CachedLyrics, plain: Option<String>) -> (CachedLyrics, bool) {
    match (result, plain) {
        (CachedLyrics::NotFound, Some(text)) => (CachedLyrics::Plain { text }, true),
        (result, _) => (result, false),
    }
}

#[cfg(test)]
mod fallback_tests {
    use super::*;

    #[test]
    fn untimed_text_fills_in_when_nothing_was_found() {
        let (result, swapped) = with_plain_fallback(CachedLyrics::NotFound, Some("la la".into()));
        assert!(swapped);
        assert_eq!(
            result,
            CachedLyrics::Plain {
                text: "la la".into()
            }
        );
    }

    #[test]
    fn anything_lrclib_found_beats_the_untimed_text() {
        for found in [
            CachedLyrics::Instrumental,
            CachedLyrics::Plain {
                text: "from lrclib".into(),
            },
            CachedLyrics::Synced {
                lines: vec![(1.0, "x".into())],
                words: Vec::new(),
                credit: None,
            },
        ] {
            let (result, swapped) = with_plain_fallback(found.clone(), Some("spicy".into()));
            assert!(!swapped);
            assert_eq!(result, found);
        }
    }

    #[test]
    fn netease_runs_for_misses_and_untimed_text_only() {
        assert!(wants_netease(&CachedLyrics::NotFound));
        assert!(wants_netease(&CachedLyrics::Plain { text: "x".into() }));
        assert!(!wants_netease(&CachedLyrics::Instrumental));
        assert!(!wants_netease(&CachedLyrics::Synced {
            lines: vec![(1.0, "x".into())],
            words: Vec::new(),
            credit: None,
        }));
    }

    #[test]
    fn no_untimed_text_leaves_not_found_alone() {
        let (result, swapped) = with_plain_fallback(CachedLyrics::NotFound, None);
        assert!(!swapped);
        assert_eq!(result, CachedLyrics::NotFound);
    }
}

#[cfg(test)]
mod source_rank_tests {
    use super::*;
    use crate::lyrics::WordSeg;
    use std::time::Duration;

    fn word(credit: &str) -> CachedLyrics {
        CachedLyrics::Synced {
            lines: vec![(1.0, "a".into())],
            words: vec![vec![WordSeg {
                text: "a".into(),
                start: 1.0,
                end: 2.0,
            }]],
            credit: Some(credit.into()),
        }
    }

    fn line() -> CachedLyrics {
        CachedLyrics::Synced {
            lines: vec![(1.0, "a".into())],
            words: vec![Vec::new()],
            credit: None,
        }
    }

    fn after(ms: u64, result: Option<CachedLyrics>) -> Source {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            result
        })
    }

    #[test]
    fn word_beats_line_beats_plain() {
        let plain = CachedLyrics::Plain { text: "a".into() };
        assert!(rank(&word("x")) > rank(&line()));
        assert!(rank(&line()) > rank(&plain));
        assert!(rank(&plain) > rank(&CachedLyrics::NotFound));
    }

    #[tokio::test]
    async fn priority_beats_arrival_order() {
        let got = first_word_level(
            vec![
                after(40, Some(word("netease"))),
                after(0, Some(word("kugou"))),
            ],
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(got, Some(word("netease")));
    }

    #[tokio::test]
    async fn line_level_answers_are_not_word_sources() {
        let got = first_word_level(
            vec![
                after(0, Some(line())),
                after(10, None),
                after(20, Some(word("lrclib"))),
            ],
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(got, Some(word("lrclib")));
        let none = first_word_level(vec![after(0, Some(line()))], Duration::from_secs(2)).await;
        assert_eq!(none, None);
    }

    #[tokio::test]
    async fn the_wait_is_bounded_and_keeps_what_arrived() {
        let started = std::time::Instant::now();
        let got = first_word_level(
            vec![
                after(60_000, Some(word("netease"))),
                after(0, Some(word("kugou"))),
            ],
            Duration::from_millis(100),
        )
        .await;
        assert_eq!(got, Some(word("kugou")));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn a_hit_from_the_top_source_does_not_wait_for_the_rest() {
        let started = std::time::Instant::now();
        let got = first_word_level(
            vec![after(0, Some(word("netease"))), after(60_000, None)],
            Duration::from_secs(30),
        )
        .await;
        assert_eq!(got, Some(word("netease")));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}

#[cfg(test)]
mod live_probe_tests {
    use super::*;

    fn show(source: &str, result: Option<CachedLyrics>) {
        match result {
            Some(CachedLyrics::Synced { lines, words, .. }) => {
                let level = if words.iter().any(|w| !w.is_empty()) {
                    "word"
                } else {
                    "line"
                };
                println!("{source}: {level}-level, {} lines", lines.len());
                for (at, text) in lines.iter().take(3) {
                    println!("    {at:>7.2}  {text}");
                }
            }
            Some(CachedLyrics::Plain { text }) => {
                println!("{source}: plain, {} lines", text.lines().count());
            }
            Some(CachedLyrics::Instrumental) => println!("{source}: instrumental"),
            Some(CachedLyrics::NotFound) | None => println!("{source}: nothing"),
        }
    }

    /// Asks each source for one real track and prints what it returns. See
    /// docs/DEVELOPMENT.md for the command. Spotify's own lyrics need a
    /// signed-in session and are not probed.
    #[tokio::test]
    #[ignore = "needs network access and ANACRUSIS_PROBE_* variables"]
    async fn live_probe() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
        let artist = var("ANACRUSIS_PROBE_ARTIST");
        let title = var("ANACRUSIS_PROBE_TITLE");
        let duration_ms: u32 = var("ANACRUSIS_PROBE_DURATION_MS")
            .parse()
            .expect("ANACRUSIS_PROBE_DURATION_MS in milliseconds");
        let secs = duration_ms as f64 / 1000.0;
        // A fresh cache, so every source is really asked.
        let dir = std::env::temp_dir().join(format!("anacrusis-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        println!("spicy: needs ANACRUSIS_PROBE_SPOTIFY_ID and a configured key");
        if let (Some(key), Ok(id)) = (
            crate::config::load().spicy_lyrics_key(),
            std::env::var("ANACRUSIS_PROBE_SPOTIFY_ID"),
        ) {
            match SpicyClient::new(key).answer(&id).await {
                SpicyAnswer::Synced(SpicyLyrics {
                    lines,
                    words,
                    credit,
                }) => show(
                    "spicy",
                    Some(CachedLyrics::Synced {
                        lines,
                        words,
                        credit: Some(credit),
                    }),
                ),
                SpicyAnswer::Plain(text) => show("spicy", Some(CachedLyrics::Plain { text })),
                SpicyAnswer::Nothing => show("spicy", None),
            }
        }
        show(
            "ytmusic",
            ytmusic::ytmusic_lyrics(&artist, &title, secs).await,
        );
        tokio::task::spawn_blocking(move || {
            let lrclib =
                LyricsClient::new(dir.clone()).fetch("probe", &artist, &title, None, duration_ms);
            show("lrclib", Some(lrclib));
            let now = unix_now();
            show(
                "netease",
                netease::lookup(&dir, "probe", &artist, &title, secs, now),
            );
            show(
                "kugou",
                kugou::lookup(&dir, "probe", &artist, &title, secs, now),
            );
            let _ = std::fs::remove_dir_all(&dir);
        })
        .await
        .unwrap();
    }
}

#[cfg(test)]
mod exact_probe_tests {
    use super::*;

    /// Asks Spotify for real ISRCs and the exact-recording sources for their
    /// sheets, with the stored login:
    /// `ANACRUSIS_PROBE_IDS=<id>,<id> cargo test -p anacrusis-core exact_probe -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs a stored login, the network and ANACRUSIS_PROBE_IDS"]
    async fn exact_probe() {
        let cache = crate::auth::session_cache().expect("cache");
        let credentials = cache.credentials().expect("sign in first");
        let session = Session::new(Default::default(), Some(cache));
        session.connect(credentials, false).await.expect("connect");
        let ids = std::env::var("ANACRUSIS_PROBE_IDS").expect("set ANACRUSIS_PROBE_IDS");
        let dir =
            std::env::temp_dir().join(format!("anacrusis-exact-probe-{}", std::process::id()));
        for base62 in ids.split(',') {
            let uri = format!("spotify:track:{base62}");
            let id = parse_track_id(&uri).expect("track id");
            let isrc = isrc_of(&session, id).await;
            let now = unix_now();
            let answers = [
                (
                    "unison",
                    ttml::unison(&dir, &uri, base62, isrc.as_deref(), "", now),
                ),
                ("amll", ttml::amll(&dir, &uri, base62, "", now)),
            ];
            println!("{base62}: isrc {isrc:?}");
            for (name, answer) in answers {
                match answer {
                    Some(CachedLyrics::Synced {
                        lines,
                        words,
                        credit,
                    }) => println!(
                        "  {name}: {} lines, word timed {}, first at {:.2}s {:?}, {credit:?}",
                        lines.len(),
                        !words.is_empty(),
                        lines[0].0,
                        lines[0].1
                    ),
                    other => println!("  {name}: {other:?}"),
                }
            }
        }
        let _ = std::fs::remove_dir_all(dir);
        session.shutdown();
    }
}
