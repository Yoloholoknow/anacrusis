//! The engine: the only writer of playback and library state. It owns the
//! Connect session, the Web API, lyrics, Now Playing and the settings file,
//! and tells the UI about changes through `Emit`.
//!
//! The model's lock is never held across an await or a request.

pub mod backup;
mod canvas;
mod control;
mod internal;
mod keys;
mod library;
mod links;
pub mod logging;
pub mod lyrics;
pub mod map;
pub mod model;
mod push;
pub mod session;
pub mod signin;
pub mod store;
pub mod web;

#[cfg(test)]
mod tests;

use crate::contract::*;
use anacrusis_core::config::{self, Config};
use anacrusis_core::lyrics::CachedLyrics;
use anacrusis_core::lyrics::pipeline::{LyricsPipeline, TrackMeta};
use anacrusis_core::lyrics::spicy::SpicyClient;
use anacrusis_core::media::MediaSession;
use anacrusis_core::{api, auth, paths, pins};
use model::{Effect, Model};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// This app's Connect device name.
pub const DEVICE_NAME: &str = "Anacrusis";
/// Wait after a track change before fetching lyrics, so skipping through
/// several tracks fetches only the last.
const LYRICS_DEBOUNCE: Duration = Duration::from_millis(250);
/// How long Spotify takes to say what this device is now playing from.
const CONTEXT_DELAY: Duration = Duration::from_secs(2);
/// How often another device is asked what it is doing while it plays, and when
/// nothing does. Every request counts against Spotify's quota, so once Connect
/// has shown it pushes changes (see `push`), the timer is only a safety net.
const POLL_PLAYING: Duration = Duration::from_secs(10);
const POLL_IDLE: Duration = Duration::from_secs(60);
/// How often, in seconds, the queue is refetched while something plays. A track
/// change refetches it anyway; this catches edits made elsewhere.
const QUEUE_EVERY: u64 = 60;

/// The pause before asking again. `left` is what remains of the song another
/// device is playing, if one is: its end is worth asking about at once.
fn poll_wait(left: Option<Duration>, pushed: bool) -> Duration {
    let longest = if pushed { POLL_IDLE } else { POLL_PLAYING };
    match left {
        Some(left) => (left + Duration::from_secs(1)).clamp(Duration::from_secs(2), longest),
        None => POLL_IDLE,
    }
}

pub type Emit = Arc<dyn Fn(&str, serde_json::Value) + Send + Sync>;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The connected librespot session.
#[derive(Clone)]
pub(crate) struct Live {
    pub spirc: Arc<librespot_connect::Spirc>,
    pub session: librespot_core::session::Session,
}

/// Where the engine reads and writes; tests point these elsewhere.
pub struct Options {
    pub web: web::Web,
    pub settings_path: PathBuf,
    pub config: Config,
    pub config_path: String,
    pub signed_in: bool,
    pub lyrics: (LyricsPipeline, Receiver<(u64, CachedLyrics)>),
}

impl Options {
    /// The real files: the terminal app's config.toml and stored logins.
    pub fn real() -> Self {
        let config = config::load();
        if let Err(e) = paths::ensure_private_dir(&paths::cache_dir()) {
            log::warn!("could not restrict the cache directory: {e}");
        }
        let spicy = config.spicy_lyrics_key().map(SpicyClient::new);
        log::info!("spicy lyrics key configured: {}", spicy.is_some());
        Self {
            web: web::Web::new(web::API, web::Tokens::shared()),
            settings_path: store::path(),
            config_path: paths::config_file()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            signed_in: auth::is_signed_in(),
            lyrics: LyricsPipeline::new(spicy),
            config,
        }
    }
}

pub(crate) enum Control {
    /// Sign-in state changed.
    Wake,
    /// Drop the session and answer once nothing can touch the logins.
    Stop(tokio::sync::oneshot::Sender<()>),
}

pub struct Engine {
    emit: Emit,
    pub(crate) model: Mutex<Model>,
    pub(crate) stored: Mutex<store::Stored>,
    settings_path: PathBuf,
    config_romanize: bool,
    /// config.toml, which the Settings screen writes.
    config_file: PathBuf,
    keys: Mutex<keys::Keys>,
    pub(crate) web: Arc<web::Web>,
    pub(crate) live: Mutex<Option<Live>>,
    media: Mutex<Option<MediaSession>>,
    /// The track Now Playing currently shows.
    media_track: Mutex<String>,
    lyrics: LyricsPipeline,
    lyrics_rx: Mutex<Option<Receiver<(u64, CachedLyrics)>>>,
    pub(crate) control: UnboundedSender<Control>,
    control_rx: Mutex<Option<UnboundedReceiver<Control>>>,
    pub(crate) signing_in: AtomicBool,
    /// The account: (id, display name).
    pub(crate) user: Mutex<Option<(String, String)>>,
    /// Coalesces queue refreshes: only the latest request fetches.
    queue_request: AtomicU64,
    canvases: Mutex<canvas::CanvasCache>,
    /// Names and covers of Spotify's mixes, fetched once a run.
    mixes: Mutex<std::collections::HashMap<String, Playlist>>,
    pub(crate) backup: Arc<backup::Backup>,
    handing_off: AtomicBool,
    /// The user was told the lossless player is not being used, until it is.
    lossless_told: AtomicBool,
    /// When another device was last asked what it is doing.
    polled_at: Mutex<Option<Instant>>,
    /// This session has pushed a change, so the timer can stay slow.
    pushed: AtomicBool,
    /// A request for a pushed change is on its way.
    push_pending: AtomicBool,
    /// The latest pushed change.
    hint: Mutex<Option<push::Hint>>,
}

impl Engine {
    pub fn new(options: Options, emit: Emit) -> Arc<Self> {
        let stored = store::load(&options.settings_path);
        let has_client_id = match options.config.spotify_client_id() {
            Some(id) => {
                api::set_client_id(id);
                true
            }
            None => false,
        };
        let auth = AuthStatus {
            state: if options.signed_in && has_client_id {
                AuthState::SignedIn
            } else {
                AuthState::SignedOut
            },
            has_client_id,
            user_name: None,
            config_path: options.config_path,
            message: None,
        };
        let (control, control_rx) = unbounded_channel();
        let config_file = PathBuf::from(&auth.config_path);
        let keys = Mutex::new(keys::Keys::of(&options.config));
        anacrusis_core::player::set_levelling(stored.levelling);
        let soloist_dir = options.settings_path.with_file_name("soloist");
        let (lyrics, lyrics_rx) = options.lyrics;
        Arc::new(Self {
            emit,
            model: Mutex::new(Model::new(auth, stored.volume)),
            stored: Mutex::new(stored),
            settings_path: options.settings_path,
            config_romanize: options.config.romanize_lyrics,
            config_file,
            keys,
            web: Arc::new(options.web),
            live: Mutex::new(None),
            media: Mutex::new(None),
            media_track: Mutex::default(),
            lyrics,
            lyrics_rx: Mutex::new(Some(lyrics_rx)),
            control,
            control_rx: Mutex::new(Some(control_rx)),
            signing_in: AtomicBool::new(false),
            user: Mutex::new(None),
            queue_request: AtomicU64::new(0),
            canvases: Mutex::default(),
            mixes: Mutex::default(),
            backup: Arc::new(backup::Backup::new(soloist_dir)),
            handing_off: AtomicBool::new(false),
            lossless_told: AtomicBool::new(false),
            polled_at: Mutex::default(),
            pushed: AtomicBool::new(false),
            push_pending: AtomicBool::new(false),
            hint: Mutex::default(),
        })
    }

    /// Now Playing and media keys. Call on the main thread, which delivers
    /// their callbacks.
    pub fn attach_media(&self, media: Option<MediaSession>) {
        *lock(&self.media) = media;
    }

    /// Runs the engine for the life of the app.
    pub async fn run(self: Arc<Self>) {
        self.spawn_lyrics_reader();
        tokio::spawn(self.clone().tick());
        self.start_lossless();
        let Some(control) = lock(&self.control_rx).take() else {
            return;
        };
        self.supervise(control).await;
    }

    /// Stops the session when the app quits.
    /// Resolves once the device has been removed from Spotify Connect.
    pub async fn shutdown(&self) {
        self.backup.stop();
        let (done, stopped) = tokio::sync::oneshot::channel();
        if self.control.send(Control::Stop(done)).is_ok() {
            let _ = tokio::time::timeout(Duration::from_secs(3), stopped).await;
        }
    }

    /// The Web API login is gone (revoked, or removed by the terminal app):
    /// back to the sign-in screen.
    pub(crate) fn check_login(&self) {
        if lock(&self.model).auth.state != AuthState::SignedIn || self.web.tokens.stored() {
            return;
        }
        self.forget_account();
        self.set_auth(
            AuthState::SignedOut,
            Some("Your Spotify login is no longer valid. Sign in again.".into()),
        );
        let _ = self.control.send(Control::Wake);
    }

    pub(crate) fn emit<T: Serialize>(&self, event: &str, payload: &T) {
        match serde_json::to_value(payload) {
            Ok(value) => (self.emit)(event, value),
            Err(e) => log::error!("could not serialize {event}: {e}"),
        }
    }

    pub(crate) fn emit_error(&self, error: &BackendError) {
        self.emit(event::ERROR, error);
    }

    pub(crate) fn emit_auth(&self) {
        let auth = lock(&self.model).auth.clone();
        self.emit(event::AUTH, &auth);
    }

    pub(crate) fn set_auth(&self, state: AuthState, message: Option<String>) {
        {
            let mut model = lock(&self.model);
            model.auth.state = state;
            model.auth.message = message;
            if state != AuthState::SignedIn {
                model.auth.user_name = None;
            }
        }
        self.emit_auth();
    }

    pub(crate) fn set_connection(&self, state: ConnectionState, message: Option<String>) {
        let status = ConnectionStatus { state, message };
        {
            let mut model = lock(&self.model);
            if model.connection == status {
                return;
            }
            model.connection = status.clone();
        }
        self.emit(event::CONNECTION, &status);
    }

    pub(crate) fn emit_playback(&self) {
        let (playback, position) = {
            let model = lock(&self.model);
            let position = model.position_at(unix_ms());
            let mut playback = model.playback.clone();
            playback.position = position.clone();
            (playback, position)
        };
        self.emit(event::PLAYBACK, &playback);
        self.sync_media(&playback, &position);
    }

    /// Now Playing shows this app's own playback, and nothing while another
    /// device plays.
    fn sync_media(&self, playback: &PlaybackState, position: &PositionUpdate) {
        if lock(&self.model).remote {
            return self.clear_media();
        }
        let Some(track) = &playback.track else {
            return self.clear_media();
        };
        let mut media = lock(&self.media);
        let Some(media) = media.as_mut() else { return };
        let mut shown = lock(&self.media_track);
        if *shown != track.uri {
            *shown = track.uri.clone();
            let artists: Vec<&str> = track.artists.iter().map(|a| a.name.as_str()).collect();
            let artists = artists.join(", ");
            media.set_track(
                &track.title,
                (!artists.is_empty()).then_some(artists.as_str()),
                (!track.album.name.is_empty()).then_some(track.album.name.as_str()),
                Duration::from_millis(track.duration_ms),
                track.cover_url.as_deref(),
            );
        }
        media.set_playback(
            position.playing,
            Duration::from_millis(position.position_ms),
        );
    }

    pub(crate) fn clear_media(&self) {
        let mut media = lock(&self.media);
        let mut shown = lock(&self.media_track);
        if let Some(media) = media.as_mut()
            && !shown.is_empty()
        {
            media.clear();
        }
        shown.clear();
    }

    pub(crate) fn emit_position(&self) {
        let position = lock(&self.model).position_at(unix_ms());
        self.emit(event::POSITION, &position);
    }

    pub(crate) fn emit_lyrics(&self) {
        let lyrics = lock(&self.model).lyrics.clone();
        self.emit(event::LYRICS, &lyrics);
    }

    pub(crate) fn emit_queue(&self) {
        let queue = lock(&self.model).queue.clone();
        self.emit(event::QUEUE, &queue);
    }

    pub(crate) fn emit_settings(&self) {
        self.emit(event::SETTINGS, &self.settings());
    }

    pub(crate) fn library_changed(&self, kind: LibraryKind, uri: Option<String>) {
        self.emit(event::LIBRARY_CHANGED, &LibraryChange { kind, uri });
    }

    pub fn settings(&self) -> Settings {
        let stored = lock(&self.stored).clone();
        let keys = lock(&self.keys).clone();
        let sorted = |kind| {
            let mut pinned: Vec<String> = pins::load(kind).into_iter().collect();
            pinned.sort();
            pinned
        };
        Settings {
            volume: stored.volume,
            last_view: stored.last_view,
            romanize: stored.romanize.unwrap_or(self.config_romanize),
            lyrics_offsets: stored.lyrics_offsets,
            pinned_playlists: sorted("playlists"),
            pinned_tracks: sorted("tracks"),
            levelling: stored.levelling,
            lossless: stored.lossless,
            client_id: keys.client_id,
            has_spicy_key: keys.spicy,
        }
    }

    /// Changes the stored settings and writes them out.
    pub(crate) fn store(&self, change: impl FnOnce(&mut store::Stored)) {
        let mut stored = lock(&self.stored);
        let before = stored.clone();
        change(&mut stored);
        if *stored != before
            && let Err(e) = store::save(&self.settings_path, &stored)
        {
            log::warn!("could not save the settings: {e}");
        }
    }

    pub(crate) fn offset_for(&self, uri: &str) -> i64 {
        lock(&self.stored)
            .lyrics_offsets
            .get(uri)
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn apply(self: &Arc<Self>, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Playback => self.emit_playback(),
                Effect::Position => self.emit_position(),
                Effect::Lyrics => self.emit_lyrics(),
                Effect::Volume(volume) => {
                    self.store(|s| s.volume = volume);
                    self.emit_settings();
                }
                Effect::TrackStarted(generation) => self.track_started(generation),
                Effect::ApplyVolume(volume) => {
                    let live = lock(&self.live).clone();
                    if let Some(live) = live
                        && let Err(e) = live.spirc.set_volume(model::volume_to_mixer(volume))
                    {
                        log::warn!("could not set the volume: {e}");
                    }
                }
                Effect::Unavailable(uri) => self.fall_back(uri),
            }
        }
    }

    fn track_started(self: &Arc<Self>, generation: u64) {
        let track = lock(&self.model).playback.track.clone();
        let Some(track) = track else { return };
        self.emit_queue();
        self.fetch_lyrics_later(generation);
        self.enrich_track(track.uri.clone());
        self.follow_context(track.uri);
        self.refresh_queue();
    }

    /// Keeps a mix that was played, so Home can offer it again.
    pub(crate) fn remember_mix(&self, context: &str) {
        let Some(uri) = internal::mix_of(context) else {
            return;
        };
        if lock(&self.stored).mixes.first().is_some_and(|m| m == uri) {
            return;
        }
        let mut new = false;
        self.store(|stored| {
            new = !stored.mixes.iter().any(|m| m == uri);
            stored.mixes.retain(|m| m != uri);
            stored.mixes.insert(0, uri.to_string());
            stored.mixes.truncate(library::MAX_MIXES);
        });
        if new {
            self.library_changed(LibraryKind::Playlists, None);
        }
    }

    /// No player event says what a song is playing from, so ask: playback
    /// started from another Spotify app carries its playlist only there.
    fn follow_context(self: &Arc<Self>, track: String) {
        let engine = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(CONTEXT_DELAY).await;
            let ours = {
                let model = lock(&engine.model);
                model.playing_here()
                    && model
                        .playback
                        .track
                        .as_ref()
                        .is_some_and(|t| t.uri == track)
            };
            if !ours || engine.web.cooling() {
                return;
            }
            let web = engine.web.clone();
            let answer = tokio::task::spawn_blocking(move || web.get("/me/player", &[])).await;
            let Ok(Ok(value)) = answer else { return };
            // An answer about another song is stale.
            if value["item"]["uri"].as_str() != Some(track.as_str()) {
                return;
            }
            let Some(context) = value["context"]["uri"].as_str().map(map::context_uri) else {
                return;
            };
            engine.remember_mix(&context);
            lock(&engine.model).playback.context_uri = Some(context);
            engine.emit_playback();
        });
    }

    pub(crate) fn fetch_lyrics_later(self: &Arc<Self>, generation: u64) {
        let engine = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(LYRICS_DEBOUNCE).await;
            engine.fetch_lyrics(generation);
        });
    }

    fn fetch_lyrics(self: &Arc<Self>, generation: u64) {
        let meta = {
            let model = lock(&self.model);
            if model.generation != generation {
                return;
            }
            let Some(track) = &model.playback.track else {
                return;
            };
            TrackMeta {
                track_id: track.uri.clone(),
                artist: track
                    .artists
                    .first()
                    .map(|a| a.name.clone())
                    .unwrap_or_default(),
                title: track.title.clone(),
                album: Some(track.album.name.clone()).filter(|a| !a.is_empty()),
                duration_ms: track.duration_ms.min(u32::MAX as u64) as u32,
            }
        };
        // Nothing to look up, and a search by such a title would find another
        // song's words.
        if meta.track_id == "spotify:unknown" || meta.track_id.starts_with("spotify:episode:") {
            return self.lyrics_answer(generation, Lyrics::NotFound);
        }
        // Bound first, so no lock is held during the request.
        let live = lock(&self.live).clone();
        match live {
            Some(live) => self.lyrics.request(&live.session, generation, meta),
            None => self.lyrics_answer(
                generation,
                Lyrics::Error {
                    message: "Lyrics load once Anacrusis is connected".into(),
                },
            ),
        }
    }

    fn spawn_lyrics_reader(self: &Arc<Self>) {
        let Some(rx) = lock(&self.lyrics_rx).take() else {
            return;
        };
        let engine = Arc::downgrade(self);
        std::thread::spawn(move || {
            for (generation, cached) in rx {
                let Some(engine) = engine.upgrade() else {
                    return;
                };
                engine.lyrics_answer(generation, lyrics::from_cached(cached));
            }
        });
    }

    /// Shows an answer, then its romanized form once that is ready. Blocking
    /// for CJK text, so call it off the async threads.
    pub(crate) fn lyrics_answer(&self, generation: u64, answer: Lyrics) {
        let cjk = lyrics::has_cjk(&answer);
        if !lock(&self.model).apply_lyrics(generation, answer.clone(), cjk) {
            return;
        }
        self.emit_lyrics();
        if cjk {
            let romanized = lyrics::romanized(answer);
            if lock(&self.model).apply_lyrics(generation, romanized, true) {
                self.emit_lyrics();
            }
        }
    }

    /// Fills in what the player's own events lack (album link, liked).
    fn enrich_track(self: &Arc<Self>, uri: String) {
        if lock(&self.model).auth.state != AuthState::SignedIn {
            return;
        }
        let engine = self.clone();
        tokio::task::spawn_blocking(move || {
            let Some(id) = uri.strip_prefix("spotify:track:") else {
                return;
            };
            let found = engine
                .web
                .get(&format!("/tracks/{id}"), &[])
                .ok()
                .and_then(|v| map::track(&v));
            let liked = engine.web.contains(std::slice::from_ref(&uri));
            let context = engine.local_context(&uri);
            {
                let mut model = lock(&engine.model);
                let liked = liked.and_then(|l| l.first().copied());
                let fill = |track: &mut Track| {
                    if let Some(found) = &found {
                        track.album = found.album.clone();
                        track.artists = found.artists.clone();
                        track.cover_url = found.cover_url.clone().or(track.cover_url.take());
                    }
                    track.liked = liked.or(track.liked);
                };
                model.amend_local_track(&uri, |track, _| fill(track));
                let Some(track) = model.playback.track.as_mut().filter(|t| t.uri == uri) else {
                    return;
                };
                fill(track);
                model.queue.current = model.playback.track.clone();
                if let Some(context) = context
                    && !model.remote
                {
                    model.playback.context_uri = context;
                }
            }
            engine.emit_playback();
            engine.emit_queue();
        });
    }

    /// What this device is playing `uri` from, as Spotify sees it: librespot's
    /// events don't say, and another client may have started it. `None` when
    /// Spotify has not caught up with this track yet. Blocking.
    fn local_context(&self, uri: &str) -> Option<Option<String>> {
        let this = lock(&self.model).this_device.as_ref()?.id.clone();
        let playing = self.web.get("/me/player", &[]).ok()?;
        (playing["device"]["id"].as_str() == Some(this.as_str())
            && playing["item"]["uri"].as_str() == Some(uri))
        .then(|| playing["context"]["uri"].as_str().map(map::context_uri))
    }

    /// Refetches the queue shortly, once for a burst of requests.
    pub(crate) fn refresh_queue(self: &Arc<Self>) {
        let request = self.queue_request.fetch_add(1, Ordering::SeqCst) + 1;
        let engine = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(700)).await;
            if engine.queue_request.load(Ordering::SeqCst) != request
                || engine.web.cooling()
                || lock(&engine.model).auth.state != AuthState::SignedIn
            {
                return;
            }
            let fetching = engine.clone();
            let _ = tokio::task::spawn_blocking(move || fetching.load_queue()).await;
        });
    }

    /// Fetches the queue and announces it. Blocking.
    pub(crate) fn load_queue(&self) -> Result<Queue, BackendError> {
        let generation = lock(&self.model).generation;
        let answer = self.web.get("/me/player/queue", &[])?;
        let items: Vec<Track> = map::list(&answer["queue"])
            .iter()
            // Unplayable rows stay: `skip_to_queue_index` counts them.
            .filter_map(map::track)
            .collect();
        let queue = {
            let mut model = lock(&self.model);
            // The track changed meanwhile: a newer request is on its way.
            if model.generation != generation {
                return Ok(model.queue.clone());
            }
            model.queue = Queue {
                current: model.playback.track.clone(),
                items,
            };
            model.queue.clone()
        };
        self.emit(event::QUEUE, &queue);
        Ok(queue)
    }

    /// Once a second: the position, and now and then another device's state,
    /// the queue and the account name.
    async fn tick(self: Arc<Self>) {
        let mut ticks = 0u64;
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            ticks += 1;
            let (signed_in, playing, playing_here) = {
                let model = lock(&self.model);
                (
                    model.auth.state == AuthState::SignedIn,
                    model.playback.position.playing,
                    model.playing_here(),
                )
            };
            if playing {
                self.emit_position();
            }
            self.check_login();
            let signed_in = signed_in && lock(&self.model).auth.state == AuthState::SignedIn;
            if !signed_in || self.web.cooling() {
                continue;
            }
            if !playing_here && self.poll_due() {
                let engine = self.clone();
                tokio::spawn(async move { engine.poll_remote().await });
            }
            if playing && ticks.is_multiple_of(QUEUE_EVERY) {
                self.refresh_queue();
            }
            if ticks % 30 == 1 && lock(&self.user).is_none() {
                let engine = self.clone();
                tokio::task::spawn_blocking(move || engine.load_user());
            }
        }
    }

    /// Whether it is time to ask about other devices again.
    fn poll_due(&self) -> bool {
        let left = {
            let model = lock(&self.model);
            let position = model.position_at(unix_ms());
            model
                .playback
                .track
                .as_ref()
                .filter(|_| model.remote && position.playing)
                .map(|t| Duration::from_millis(t.duration_ms.saturating_sub(position.position_ms)))
        };
        lock(&self.polled_at)
            .is_none_or(|at| at.elapsed() >= poll_wait(left, self.pushed.load(Ordering::SeqCst)))
    }

    /// The signed-in account, fetched once. Blocking.
    pub(crate) fn load_user(&self) -> Option<(String, String)> {
        if let Some(user) = lock(&self.user).clone() {
            return Some(user);
        }
        let me = self.web.get("/me", &[]).ok()?;
        let id = me["id"].as_str()?.to_string();
        let name = me["display_name"].as_str().unwrap_or(&id).to_string();
        {
            let mut model = lock(&self.model);
            // Signed out meanwhile: don't remember the old account.
            if model.auth.state != AuthState::SignedIn {
                return None;
            }
            *lock(&self.user) = Some((id.clone(), name.clone()));
            model.auth.user_name = Some(name.clone());
        }
        self.emit_auth();
        Some((id, name))
    }

    /// Asks what is playing when it is not this app.
    pub(crate) async fn poll_remote(self: &Arc<Self>) {
        let (seq, this_device) = {
            let model = lock(&self.model);
            (
                model.local_seq,
                model.this_device.as_ref().map(|d| d.id.clone()),
            )
        };
        *lock(&self.polled_at) = Some(Instant::now());
        let web = self.web.clone();
        let answer = tokio::task::spawn_blocking(move || {
            web.get("/me/player", &[("additional_types", "episode")])
        })
        .await;
        match answer {
            Ok(Ok(value)) => {
                let remote = map::remote(&value, this_device.as_deref());
                if let Some(context) = remote.as_ref().and_then(|r| r.context_uri.as_deref()) {
                    self.remember_mix(context);
                }
                let offset = remote.as_ref().map_or(0, |r| self.offset_for(&r.track.uri));
                let effects = lock(&self.model).apply_remote(remote, seq, offset, unix_ms());
                self.apply(effects);
            }
            Ok(Err(e)) => match e.code {
                ErrorCode::NotSignedIn => self.check_login(),
                _ => log::debug!("poll failed: {}", e.message),
            },
            Err(e) => log::warn!("poll task failed: {e}"),
        }
    }
}
