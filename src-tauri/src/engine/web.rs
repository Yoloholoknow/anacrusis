//! The Spotify Web API: the token (shared with the terminal app, which may
//! rotate it at any moment) and blocking requests. Call from blocking threads.

use crate::contract::{BackendError, ErrorCode};
use anacrusis_core::{api, http};
use chrono::Utc;
use rspotify::Token;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const API: &str = "https://api.spotify.com/v1";
/// Larger than `http::MAX_BODY_BYTES`: a page of 100 full tracks is big.
const MAX_BODY: u64 = 8 * 1024 * 1024;
/// The longest `Retry-After` worth waiting out inside a request.
const MAX_WAIT_SECS: u64 = 3;

/// How long to leave Spotify alone after a 429: as long as it asks, within an
/// hour so one odd header cannot silence the app for the day.
fn cooldown(retry_after: Option<u64>) -> Duration {
    Duration::from_secs(retry_after.unwrap_or(30).clamp(1, 3600))
}

type Refresh = Box<dyn Fn(&str) -> Result<Token, String> + Send + Sync>;

/// Good for at least another minute, so `api::*`'s own refresh stays idle.
fn usable(token: &Token) -> bool {
    token
        .expires_at
        .is_some_and(|at| at > Utc::now() + chrono::Duration::seconds(60))
}

pub struct Tokens {
    path: PathBuf,
    refresh: Refresh,
    held: Mutex<Option<Token>>,
    rejected: Mutex<Option<String>>,
}

impl Tokens {
    pub fn new(path: PathBuf, refresh: Refresh) -> Self {
        Self {
            path,
            refresh,
            held: Mutex::new(None),
            rejected: Mutex::new(None),
        }
    }

    /// Whether a login is on disk at all.
    pub fn stored(&self) -> bool {
        self.path.is_file()
    }

    /// Removes a token file a crash left unreadable, which would otherwise count
    /// as signed in for ever. A fresh one may still be being written.
    fn discard_if_corrupt(&self) {
        let settled = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .is_ok_and(|at| {
                at.elapsed()
                    .is_ok_and(|age| age > std::time::Duration::from_secs(10))
            });
        if settled && self.read().is_none() {
            log::warn!("the Spotify token file is corrupt, removing it");
            let _ = std::fs::remove_file(&self.path);
        }
    }

    pub fn shared() -> Self {
        Self::new(api::token_cache_path(), Box::new(api::refresh_blocking))
    }

    fn read(&self) -> Option<Token> {
        serde_json::from_str(&std::fs::read_to_string(&self.path).ok()?).ok()
    }

    fn write(&self, token: &Token) {
        if let Ok(json) = serde_json::to_string(token)
            && let Err(e) = anacrusis_core::paths::write_private(&self.path, json.as_bytes())
        {
            log::warn!("could not save the Spotify token: {e}");
        }
    }

    /// Drops the held token, after a new sign-in.
    pub fn forget(&self) {
        *lock(&self.held) = None;
    }

    /// Marks a token Spotify refused, so it is refreshed even though it has
    /// not expired.
    pub fn reject(&self, access_token: &str) {
        *lock(&self.rejected) = Some(access_token.to_string());
        *lock(&self.held) = None;
    }

    /// Runs `delete` once no refresh is in flight, so none can write the
    /// token back afterwards.
    pub fn revoke(&self, delete: impl FnOnce()) {
        let mut held = lock(&self.held);
        delete();
        *held = None;
    }

    /// Deletes the stored login.
    pub fn delete(&self) {
        self.revoke(|| {
            let _ = std::fs::remove_file(&self.path);
        });
    }

    /// Unexpired, and not one Spotify has refused.
    fn accepted(&self, token: &Token) -> bool {
        usable(token) && lock(&self.rejected).as_deref() != Some(token.access_token.as_str())
    }

    /// A usable token. The file wins over memory (the other app may have
    /// refreshed), and a refresh that fails re-reads it before giving up. A
    /// refresh token Spotify has revoked is deleted, which signs out.
    pub fn token(&self) -> Result<Token, BackendError> {
        let mut held = lock(&self.held);
        let Some(file) = self.read() else {
            self.discard_if_corrupt();
            *held = None;
            return Err(signed_out());
        };
        if let Some(token) = held.as_ref().filter(|t| self.accepted(t))
            && token.refresh_token == file.refresh_token
        {
            return Ok(token.clone());
        }
        if self.accepted(&file) {
            *held = Some(file.clone());
            return Ok(file);
        }
        let mut stored = file;
        for attempt in 0..2 {
            let Some(refresh_token) = stored.refresh_token.clone() else {
                break;
            };
            match (self.refresh)(&refresh_token) {
                Ok(fresh) => {
                    self.write(&fresh);
                    *held = Some(fresh.clone());
                    return Ok(fresh);
                }
                Err(e) => {
                    // The other app may have rotated the token under us.
                    let now = self.read().ok_or_else(signed_out)?;
                    if self.accepted(&now) {
                        *held = Some(now.clone());
                        return Ok(now);
                    }
                    if now.refresh_token != stored.refresh_token && attempt == 0 {
                        stored = now;
                        continue;
                    }
                    log::warn!("could not refresh the Spotify token: {e}");
                    if !e.contains("invalid_grant") {
                        return Err(BackendError::new(
                            ErrorCode::Offline,
                            "Could not reach Spotify to renew the login",
                        ));
                    }
                    break;
                }
            }
        }
        let _ = std::fs::remove_file(&self.path);
        *held = None;
        Err(signed_out())
    }
}

pub fn signed_out() -> BackendError {
    BackendError::new(ErrorCode::NotSignedIn, "Sign in to Spotify first")
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// An HTTP status and Spotify's `{"error":{"message":…}}` body, for the user.
pub fn status_error(status: u16, body: &str) -> BackendError {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string));
    let (code, fallback) = match status {
        401 => (ErrorCode::NotSignedIn, "Spotify rejected the login"),
        403 => (ErrorCode::Forbidden, "Spotify does not allow that"),
        404 => (ErrorCode::NotFound, "Spotify could not find that"),
        429 => (
            ErrorCode::RateLimited,
            "Spotify is rate limiting; try again shortly",
        ),
        _ => (ErrorCode::Internal, "Spotify returned an error"),
    };
    let message = match detail {
        Some(d) if status != 429 => format!("{fallback}: {d}"),
        _ => format!("{fallback} (HTTP {status})"),
    };
    BackendError::new(code, message)
}

/// The `api::*` helpers report errors as text; sort them into codes.
pub fn text_error(text: impl ToString) -> BackendError {
    let text = text.to_string();
    let lower = text.to_lowercase();
    let code = if ["401", "403", "404", "429"].iter().any(|s| {
        lower.contains(&format!("status code {s}")) || lower.contains(&format!("http {s}"))
    }) {
        match () {
            _ if lower.contains("401") => ErrorCode::NotSignedIn,
            _ if lower.contains("403") => ErrorCode::Forbidden,
            _ if lower.contains("404") => ErrorCode::NotFound,
            _ => ErrorCode::RateLimited,
        }
    } else if ["error sending request", "transport", "dns", "timed out"]
        .iter()
        .any(|s| lower.contains(s))
    {
        ErrorCode::Offline
    } else {
        ErrorCode::Internal
    };
    BackendError::new(code, text)
}

pub struct Web {
    /// Shared, so connections are reused between requests.
    agent: ureq::Agent,
    pub base: String,
    pub tokens: Tokens,
    cooling_until: Mutex<Option<Instant>>,
}

impl Web {
    pub fn new(base: impl Into<String>, tokens: Tokens) -> Self {
        Self {
            agent: http::agent(),
            base: base.into(),
            tokens,
            cooling_until: Mutex::new(None),
        }
    }

    /// Whether Spotify asked for quiet. Background requests must wait; what the
    /// user asks for is still tried.
    pub fn cooling(&self) -> bool {
        super::lock(&self.cooling_until).is_some_and(|until| Instant::now() < until)
    }

    /// One request. An empty answer (204) is `Null`. A 401 is retried once
    /// with a new token, a short 429 once after waiting.
    pub fn request(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Value, BackendError> {
        let mut retried = false;
        loop {
            let token = self.tokens.token()?;
            let mut request = self
                .agent
                .request(method, &format!("{}{path}", self.base))
                .set("Authorization", &format!("Bearer {}", token.access_token));
            for (key, value) in query {
                request = request.query(key, value);
            }
            let sent = match body {
                Some(body) => request.send_json(body),
                // Spotify wants a Content-Length on bodyless writes.
                None if method != "GET" => request.send_bytes(&[]),
                None => request.call(),
            };
            match sent {
                Ok(response) => {
                    let json = response.content_type() == "application/json";
                    let bytes = http::read_limited(response, MAX_BODY)
                        .map_err(|e| BackendError::new(ErrorCode::Offline, e))?;
                    if bytes.is_empty() {
                        return Ok(Value::Null);
                    }
                    return match serde_json::from_slice(&bytes) {
                        Ok(v) => Ok(v),
                        // Some player endpoints answer a write with plain text.
                        Err(_) if !json => Ok(Value::Null),
                        Err(e) => Err(BackendError::new(ErrorCode::Internal, e.to_string())),
                    };
                }
                Err(ureq::Error::Status(status, response)) => {
                    let wait = response
                        .header("Retry-After")
                        .and_then(|h| h.parse::<u64>().ok());
                    if !retried && status == 401 {
                        retried = true;
                        self.tokens.reject(&token.access_token);
                        continue;
                    }
                    if !retried && status == 429 && wait.is_some_and(|w| w <= MAX_WAIT_SECS) {
                        retried = true;
                        std::thread::sleep(Duration::from_secs(wait.unwrap_or(1)));
                        continue;
                    }
                    let body = response.into_string().unwrap_or_default();
                    if status == 429 {
                        let quiet = cooldown(wait);
                        *super::lock(&self.cooling_until) = Some(Instant::now() + quiet);
                        log::warn!(
                            "{method} {path}: HTTP 429, Retry-After {wait:?}, quiet for {}s",
                            quiet.as_secs()
                        );
                    } else {
                        log::warn!("{method} {path}: HTTP {status}");
                    }
                    return Err(status_error(status, &body));
                }
                Err(e) => {
                    log::warn!("{method} {path}: {}", e.kind());
                    return Err(BackendError::new(
                        ErrorCode::Offline,
                        "Could not reach Spotify",
                    ));
                }
            }
        }
    }

    pub fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, BackendError> {
        self.request("GET", path, query, None)
    }

    /// `limit` items from `offset` of a paged list, asked for at most `step` at
    /// a time (Spotify caps each endpoint), with the list's total.
    pub fn page(
        &self,
        path: &str,
        query: &[(&str, &str)],
        offset: u32,
        limit: u32,
        step: u32,
    ) -> Result<(Vec<Value>, u32), BackendError> {
        let mut items = Vec::new();
        let mut total;
        let mut at = offset;
        loop {
            let want = (limit.saturating_sub(items.len() as u32)).clamp(1, step);
            let (at_text, want_text) = (at.to_string(), want.to_string());
            let mut q = query.to_vec();
            q.push(("offset", &at_text));
            q.push(("limit", &want_text));
            let page = self.get(path, &q)?;
            let got = super::map::list(&page["items"]).to_vec();
            total = page["total"].as_u64().unwrap_or(0) as u32;
            let n = got.len() as u32;
            items.extend(got);
            at += n;
            if n < want || items.len() as u32 >= limit || at >= total {
                break;
            }
        }
        items.truncate(limit as usize);
        Ok((items, total))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub(crate) fn token(access: &str, refresh: &str, secs: i64) -> Token {
        Token {
            access_token: access.into(),
            expires_at: Some(Utc::now() + chrono::Duration::seconds(secs)),
            refresh_token: Some(refresh.into()),
            ..Token::default()
        }
    }

    pub(crate) fn token_file(name: &str, token: &Token) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "anacrusis-test-token-{name}-{}.json",
            std::process::id()
        ));
        std::fs::write(&path, serde_json::to_string(token).unwrap()).unwrap();
        path
    }

    /// A one-connection-per-request HTTP server answering from `answer`.
    pub(crate) fn serve(
        answer: impl Fn(&str) -> (u16, String) + Send + 'static,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let line = first.trim_end_matches(" HTTP/1.1\r\n").to_string();
                log.lock()
                    .unwrap()
                    .push(format!("{line} {}", String::from_utf8_lossy(&body)));
                let (status, reply) = answer(&line);
                let _ = write!(
                    &stream,
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        (base, seen)
    }

    #[test]
    fn a_newer_token_in_the_file_is_used_without_refreshing() {
        let path = token_file("newer", &token("old", "r1", 3600));
        let tokens = Tokens::new(path.clone(), Box::new(|_| panic!("no refresh needed")));
        assert_eq!(tokens.token().unwrap().access_token, "old");
        token_file("newer", &token("rotated", "r2", 3600));
        assert_eq!(tokens.token().unwrap().access_token, "rotated");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_expired_token_is_refreshed_and_saved() {
        let path = token_file("expired", &token("old", "r1", -5));
        let tokens = Tokens::new(path.clone(), Box::new(|_| Ok(token("new", "r2", 3600))));
        assert_eq!(tokens.token().unwrap().access_token, "new");
        assert!(std::fs::read_to_string(&path).unwrap().contains("r2"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_refresh_that_lost_the_race_uses_what_the_other_app_wrote() {
        let path = token_file("race", &token("old", "r1", -5));
        let other = path.clone();
        let tokens = Tokens::new(
            path.clone(),
            Box::new(move |_| {
                let theirs = serde_json::to_string(&token("theirs", "r2", 3600)).unwrap();
                std::fs::write(&other, theirs).unwrap();
                Err("invalid_grant".into())
            }),
        );
        assert_eq!(tokens.token().unwrap().access_token, "theirs");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_revoked_login_signs_out_but_being_offline_does_not() {
        let path = token_file("refused", &token("old", "r1", -5));
        let tokens = Tokens::new(path.clone(), Box::new(|_| Err("connection refused".into())));
        assert_eq!(tokens.token().unwrap_err().code, ErrorCode::Offline);
        assert!(path.exists());
        let tokens = Tokens::new(path.clone(), Box::new(|_| Err("invalid_grant".into())));
        assert_eq!(tokens.token().unwrap_err().code, ErrorCode::NotSignedIn);
        assert!(!path.exists());
    }

    #[test]
    fn an_old_half_written_token_file_is_removed_but_a_fresh_one_is_not() {
        let path = token_file("corrupt", &token("a", "r", 3600));
        std::fs::write(&path, "{\"access_").unwrap();
        let tokens = Tokens::new(path.clone(), Box::new(|_| panic!()));
        assert!(tokens.token().is_err());
        assert!(path.exists(), "it may still be being written");
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        file.set_modified(old).unwrap();
        assert!(tokens.token().is_err());
        assert!(!path.exists());
    }

    #[test]
    fn statuses_become_codes_the_ui_understands() {
        let e = status_error(403, r#"{"error":{"message":"Premium required"}}"#);
        assert_eq!(e.code, ErrorCode::Forbidden);
        assert!(e.message.contains("Premium required"));
        assert_eq!(status_error(429, "").code, ErrorCode::RateLimited);
        assert_eq!(status_error(500, "<html>").code, ErrorCode::Internal);
        assert_eq!(
            text_error("http error: status code 404 Not Found").code,
            ErrorCode::NotFound
        );
        assert_eq!(text_error("error sending request").code, ErrorCode::Offline);
    }

    #[test]
    fn paging_past_the_endpoint_cap_asks_again_and_a_401_is_retried_once() {
        let calls = Arc::new(AtomicUsize::new(0));
        let n = calls.clone();
        let (base, seen) = serve(move |line| {
            if n.fetch_add(1, Ordering::SeqCst) == 0 {
                return (401, String::new());
            }
            let items = if line.contains("offset=0") {
                "[1,2]"
            } else {
                "[3]"
            };
            (200, format!(r#"{{"items":{items},"total":3}}"#))
        });
        let path = token_file("page", &token("a", "r", 3600));
        let web = Web::new(
            base,
            Tokens::new(path.clone(), Box::new(|_| Ok(token("a2", "r2", 3600)))),
        );
        let (items, total) = web.page("/x", &[], 0, 10, 2).unwrap();
        assert_eq!((items.len(), total), (3, 3));
        assert_eq!(seen.lock().unwrap().len(), 3);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn a_429_asks_for_as_long_as_spotify_says_within_reason() {
        assert_eq!(cooldown(Some(120)).as_secs(), 120);
        assert_eq!(cooldown(None).as_secs(), 30);
        assert_eq!(cooldown(Some(0)).as_secs(), 1);
        assert_eq!(cooldown(Some(86_400)).as_secs(), 3600);
    }

    #[test]
    fn a_token_refused_before_it_expires_is_refreshed() {
        let calls = Arc::new(AtomicUsize::new(0));
        let n = calls.clone();
        let (base, _) = serve(move |_| match n.fetch_add(1, Ordering::SeqCst) {
            0 => (401, String::new()),
            _ => (200, "{}".into()),
        });
        let path = token_file("rejected", &token("old", "r1", 3600));
        let refreshed = Arc::new(AtomicUsize::new(0));
        let count = refreshed.clone();
        let tokens = Tokens::new(
            path.clone(),
            Box::new(move |_| {
                count.fetch_add(1, Ordering::SeqCst);
                Ok(token("new", "r2", 3600))
            }),
        );
        let web = Web::new(base, tokens);
        web.get("/me", &[]).unwrap();
        assert_eq!(refreshed.load(Ordering::SeqCst), 1);
        assert_eq!(web.tokens.token().unwrap().access_token, "new");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn deleting_the_login_waits_out_a_refresh_so_it_cannot_write_it_back() {
        let path = token_file("revoke", &token("old", "r1", -5));
        let tokens = Arc::new(Tokens::new(
            path.clone(),
            Box::new(|_| {
                std::thread::sleep(std::time::Duration::from_millis(200));
                Ok(token("new", "r2", 3600))
            }),
        ));
        let refreshing = tokens.clone();
        let worker = std::thread::spawn(move || refreshing.token());
        std::thread::sleep(std::time::Duration::from_millis(50));
        tokens.revoke(|| std::fs::remove_file(&path).unwrap());
        worker.join().unwrap().unwrap();
        assert!(!path.exists());
    }
}
