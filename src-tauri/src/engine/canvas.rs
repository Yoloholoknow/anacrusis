//! Spotify Canvas: the short looping clip some tracks carry. librespot ships the
//! endpoint's schema incomplete, so the two messages are written out by hand.

use super::{Engine, lock};
use crate::contract::*;
use librespot_core::session::Session;
use std::collections::HashMap;
use std::time::Duration;

/// A slow answer is as good as none; the cover art stays up meanwhile.
const TIMEOUT: Duration = Duration::from_secs(8);
/// Answers kept, "no canvas" included.
const CACHE_LIMIT: usize = 200;

pub(crate) type CanvasCache = HashMap<String, Option<Canvas>>;

type Reply<T> = Result<T, BackendError>;

impl Engine {
    /// The looping clip for a track. `None` when it has none, or it cannot be
    /// asked for right now: a canvas is decoration, never an error to show.
    pub async fn get_canvas(&self, uri: String) -> Reply<Option<Canvas>> {
        if !uri.starts_with("spotify:track:") {
            return Ok(None);
        }
        if let Some(known) = lock(&self.canvases).get(&uri) {
            return Ok(known.clone());
        }
        let Some(session) = lock(&self.live).as_ref().map(|l| l.session.clone()) else {
            return Ok(None);
        };
        match tokio::time::timeout(TIMEOUT, fetch(&session, &uri)).await {
            Ok(Ok(canvas)) => {
                log::info!("canvas for {uri}: {}", canvas.is_some());
                let mut cache = lock(&self.canvases);
                if cache.len() >= CACHE_LIMIT {
                    cache.clear();
                }
                cache.insert(uri, canvas.clone());
                Ok(canvas)
            }
            Ok(Err(e)) => {
                log::warn!("canvas for {uri} failed: {e}");
                Ok(None)
            }
            Err(_) => {
                log::warn!("canvas for {uri} timed out");
                Ok(None)
            }
        }
    }
}

/// Asks Spotify for one track's canvas over an existing session.
pub async fn fetch(session: &Session, uri: &str) -> Result<Option<Canvas>, String> {
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::CONTENT_TYPE,
        http::HeaderValue::from_static("application/x-protobuf"),
    );
    let answer = session
        .spclient()
        .request(
            &http::Method::POST,
            "/canvaz-cache/v0/canvases",
            Some(headers),
            Some(&request_body(uri)),
        )
        .await
        .map_err(|e| e.to_string())?;
    parse_response(&answer, uri).ok_or_else(|| "unreadable canvas answer".to_string())
}

/// `EntityCanvazRequest { entities: [{ entity_uri }] }`.
fn request_body(uri: &str) -> Vec<u8> {
    fn field(number: u8, bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![number << 3 | 2];
        let mut len = bytes.len();
        while len >= 0x80 {
            out.push(len as u8 | 0x80);
            len >>= 7;
        }
        out.push(len as u8);
        out.extend_from_slice(bytes);
        out
    }
    field(1, &field(1, uri.as_bytes()))
}

enum Value<'a> {
    Int(u64),
    Bytes(&'a [u8]),
    Other,
}

fn varint(input: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = input.split_first()?;
        *input = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

/// The fields of one protobuf message, or `None` if it is cut short.
fn fields(mut input: &[u8]) -> Option<Vec<(u64, Value<'_>)>> {
    let mut out = Vec::new();
    while !input.is_empty() {
        let key = varint(&mut input)?;
        let value = match key & 7 {
            0 => Value::Int(varint(&mut input)?),
            2 => {
                let len = usize::try_from(varint(&mut input)?).ok()?;
                let (bytes, rest) = input.split_at_checked(len)?;
                input = rest;
                Value::Bytes(bytes)
            }
            wire @ (1 | 5) => {
                input = input.get(if wire == 1 { 8 } else { 4 }..)?;
                Value::Other
            }
            _ => return None,
        };
        out.push((key >> 3, value));
    }
    Some(out)
}

/// Only Spotify's own media hosts, which is also all the page's policy allows.
fn trusted(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.ends_with(".scdn.co") || host.ends_with(".spotifycdn.com")
}

/// `EntityCanvazResponse { canvases: [{ url = 2, type = 4, entity_uri = 5 }] }`.
fn parse_response(bytes: &[u8], uri: &str) -> Option<Option<Canvas>> {
    for (number, value) in fields(bytes)? {
        let (1, Value::Bytes(entry)) = (number, value) else {
            continue;
        };
        let (mut url, mut kind, mut entity) = ("", 0, "");
        for (number, value) in fields(entry)? {
            match (number, value) {
                (2, Value::Bytes(b)) => url = std::str::from_utf8(b).ok()?,
                (4, Value::Int(n)) => kind = n,
                (5, Value::Bytes(b)) => entity = std::str::from_utf8(b).ok()?,
                _ => {}
            }
        }
        if (entity.is_empty() || entity == uri) && trusted(url) {
            // Type 0 is a still image and 4 a GIF; the rest are video.
            return Some(Some(Canvas {
                url: url.to_string(),
                video: matches!(kind, 1..=3),
            }));
        }
    }
    Some(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const URI: &str = "spotify:track:abc";

    fn message(fields: &[(u8, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (number, bytes) in fields {
            out.push(number << 3 | 2);
            out.push(bytes.len() as u8);
            out.extend_from_slice(bytes);
        }
        out
    }

    fn answer(url: &str, kind: u8, entity: &str) -> Vec<u8> {
        let mut entry = message(&[(1, b"id"), (2, url.as_bytes()), (5, entity.as_bytes())]);
        entry.extend([4 << 3, kind]);
        let mut out = message(&[(1, &entry)]);
        // ttl_in_seconds, which is skipped.
        out.extend([2 << 3, 0x90, 0x1c]);
        out
    }

    #[test]
    fn request_names_the_track() {
        assert_eq!(
            request_body(URI),
            message(&[(1, &message(&[(1, URI.as_bytes())]))])
        );
    }

    #[test]
    fn reads_a_video_and_a_still() {
        let video = answer("https://canvaz.scdn.co/a.mp4", 2, URI);
        assert_eq!(
            parse_response(&video, URI),
            Some(Some(Canvas {
                url: "https://canvaz.scdn.co/a.mp4".into(),
                video: true
            }))
        );
        let still = answer("https://canvaz.scdn.co/a.jpg", 0, URI);
        assert!(!parse_response(&still, URI).unwrap().unwrap().video);
    }

    #[test]
    fn no_canvas_is_not_a_failure() {
        assert_eq!(parse_response(&[], URI), Some(None));
        let other = answer("https://canvaz.scdn.co/a.mp4", 2, "spotify:track:other");
        assert_eq!(parse_response(&other, URI), Some(None));
        for url in [
            "http://canvaz.scdn.co/a.mp4",
            "https://example.com/a.mp4",
            "https://example.com/.scdn.co",
        ] {
            assert_eq!(
                parse_response(&answer(url, 2, URI), URI),
                Some(None),
                "{url}"
            );
        }
    }

    #[test]
    fn a_cut_short_answer_is_an_error() {
        let video = answer("https://canvaz.scdn.co/a.mp4", 2, URI);
        assert_eq!(parse_response(&video[..10], URI), None);
    }

    /// Asks Spotify for real, with the stored playback login and no Connect
    /// device: `ANACRUSIS_CANVAS_IDS=<id>,<id> cargo test -p anacrusis canvas_probe -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs a stored login, the network and ANACRUSIS_CANVAS_IDS"]
    async fn canvas_probe() {
        let cache = anacrusis_core::auth::session_cache().expect("cache");
        let credentials = cache.credentials().expect("sign in first");
        let session = Session::new(Default::default(), Some(cache));
        session.connect(credentials, false).await.expect("connect");
        let ids = std::env::var("ANACRUSIS_CANVAS_IDS").expect("set ANACRUSIS_CANVAS_IDS");
        for id in ids.split(',') {
            println!(
                "{id}: {:?}",
                fetch(&session, &format!("spotify:track:{id}")).await
            );
        }
        session.shutdown();
    }
}
