//! Playback commands. They go to the local player, or through the Web API
//! when another device is the one playing.

use super::model::volume_to_mixer;
use super::{Engine, Live, backup, lock, unix_ms, web};
use crate::contract::*;
use anacrusis_core::{api, player};
use librespot_connect::{LoadRequest, LoadRequestOptions, PlayingTrack};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;

type Reply<T> = Result<T, BackendError>;

/// What to load, from a `PlayRequest`.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// A context URI, or else a list of tracks.
    pub context: Option<String>,
    pub tracks: Vec<String>,
    pub offset_uri: Option<String>,
    pub offset_index: Option<u32>,
    pub position_ms: u64,
}

pub fn plan(request: PlayRequest, user_id: Option<&str>) -> Reply<Plan> {
    let bad = |m: &str| BackendError::new(ErrorCode::NotFound, m);
    let context = match request.context_uri {
        Some(uri) if uri == LIKED_CONTEXT => Some(player::liked_songs_context_uri(
            user_id.ok_or_else(|| bad("Your account is still loading; try again"))?,
        )),
        other => other,
    };
    let tracks = request.uris.unwrap_or_default();
    if context.is_none() && tracks.is_empty() {
        return Err(bad("Nothing to play"));
    }
    // In a plain list the row number is exact, while a URI finds the first
    // copy of a song listed twice.
    let exact_row = context.is_none()
        && request
            .offset_index
            .is_some_and(|i| tracks.get(i as usize) == request.offset_uri.as_ref());
    Ok(Plan {
        context,
        tracks,
        offset_uri: request.offset_uri.filter(|_| !exact_row),
        offset_index: request.offset_index,
        position_ms: request.position_ms.unwrap_or(0),
    })
}

impl Plan {
    /// The body of `PUT /me/player/play`.
    pub fn web_body(&self) -> Value {
        let mut body = match &self.context {
            Some(context) => json!({ "context_uri": context }),
            None => json!({ "uris": self.tracks }),
        };
        if let Some(uri) = &self.offset_uri {
            body["offset"] = json!({ "uri": uri });
        } else if let Some(index) = self.offset_index {
            body["offset"] = json!({ "position": index });
        }
        if self.position_ms > 0 {
            body["position_ms"] = json!(self.position_ms);
        }
        body
    }

    /// librespot's request, keeping the current shuffle and repeat.
    pub fn load_request(&self, shuffle: ShuffleMode, repeat: RepeatMode) -> LoadRequest {
        let options = LoadRequestOptions {
            start_playing: true,
            seek_to: self.position_ms.min(u32::MAX as u64) as u32,
            playing_track: self
                .offset_uri
                .clone()
                .map(PlayingTrack::Uri)
                .or(self.offset_index.map(PlayingTrack::Index)),
            ..Default::default()
        };
        let options = player::carry_modes(shuffle != ShuffleMode::Off, tui_repeat(repeat), options);
        match &self.context {
            Some(context) => LoadRequest::from_context_uri(context.clone(), options),
            None => LoadRequest::from_tracks(self.tracks.clone(), options),
        }
    }
}

fn tui_repeat(repeat: RepeatMode) -> player::RepeatMode {
    match repeat {
        RepeatMode::Off => player::RepeatMode::Off,
        RepeatMode::Context => player::RepeatMode::Context,
        RepeatMode::Track => player::RepeatMode::Track,
    }
}

fn sent(result: Result<(), librespot_core::Error>) -> Reply<()> {
    result.map_err(|e| BackendError::new(ErrorCode::Internal, format!("The player refused: {e}")))
}

fn send_shuffle(live: &Live, mode: ShuffleMode) -> Reply<()> {
    sent(match mode {
        ShuffleMode::Off => live.spirc.shuffle(false),
        ShuffleMode::On => live.spirc.shuffle(true),
        ShuffleMode::Smart => live.spirc.smart_shuffle(),
    })
}

fn send_repeat(live: &Live, mode: RepeatMode) -> Reply<()> {
    let (context, track) = tui_repeat(mode).flags();
    sent(live.spirc.repeat(context))?;
    sent(live.spirc.repeat_track(track))
}

/// Where a command goes.
pub(crate) enum Target {
    Local(Live),
    Remote,
}

impl Engine {
    pub(crate) fn require_sign_in(&self) -> Reply<()> {
        let model = lock(&self.model);
        if !model.auth.has_client_id {
            return Err(BackendError::new(
                ErrorCode::NoClientId,
                "Add your Spotify client ID first",
            ));
        }
        if model.auth.state != AuthState::SignedIn {
            return Err(web::signed_out());
        }
        Ok(())
    }

    pub(crate) fn target(&self) -> Reply<Target> {
        self.require_sign_in()?;
        if lock(&self.model).remote {
            return Ok(Target::Remote);
        }
        lock(&self.live)
            .clone()
            .map(Target::Local)
            .ok_or_else(|| BackendError::new(ErrorCode::Offline, "Not connected to Spotify yet"))
    }

    /// Runs blocking Web API work off the async threads.
    pub(crate) async fn blocking<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Engine) -> Reply<T> + Send + 'static,
    ) -> Reply<T> {
        let engine = self.clone();
        tokio::task::spawn_blocking(move || work(&engine))
            .await
            .map_err(|e| BackendError::new(ErrorCode::Internal, e.to_string()))?
    }

    /// A player endpoint, then a poll so the UI follows quickly.
    async fn remote_command(
        self: &Arc<Self>,
        method: &'static str,
        path: &'static str,
        query: Vec<(&'static str, String)>,
        body: Option<Value>,
    ) -> Reply<()> {
        self.blocking(move |engine| {
            let query: Vec<(&str, &str)> = query.iter().map(|(k, v)| (*k, v.as_str())).collect();
            engine
                .web
                .request(method, path, &query, body.as_ref())
                .map(drop)
        })
        .await?;
        let engine = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            engine.poll_remote().await;
        });
        Ok(())
    }

    pub async fn play(self: &Arc<Self>, request: PlayRequest) -> Reply<()> {
        let context_uri = request.context_uri.clone();
        let target = self.target()?;
        let user_id = if context_uri.as_deref() == Some(LIKED_CONTEXT) {
            self.blocking(|engine| Ok(engine.load_user().map(|u| u.0)))
                .await?
        } else {
            None
        };
        let plan = plan(request, user_id.as_deref())?;
        log::info!(
            "play requested: {}",
            if matches!(target, Target::Local(_)) {
                "this device is the player"
            } else {
                "another device is the player"
            }
        );
        if let Some(context) = &context_uri {
            self.remember_mix(context);
        }
        if matches!(target, Target::Local(_)) && self.try_lossless(&plan).await {
            return Ok(());
        }
        match target {
            Target::Local(live) => {
                let (shuffle, repeat, active) = {
                    let mut model = lock(&self.model);
                    model.playback.context_uri = context_uri;
                    let p = &model.playback;
                    (p.shuffle, p.repeat, model.active)
                };
                // Spirc ignores a load while inactive (and this while active).
                sent(live.spirc.activate())?;
                sent(live.spirc.load(plan.load_request(shuffle, repeat)))?;
                sent(live.spirc.play())?;
                // Activation announces the old modes and a load announces none,
                // so say them again.
                if !active {
                    if shuffle != ShuffleMode::Off {
                        send_shuffle(&live, shuffle)?;
                    }
                    if repeat != RepeatMode::Off {
                        send_repeat(&live, repeat)?;
                    }
                }
                self.emit_playback();
                self.refresh_queue();
                Ok(())
            }
            Target::Remote => {
                self.remote_command("PUT", "/me/player/play", vec![], Some(plan.web_body()))
                    .await
            }
        }
    }

    pub async fn pause(self: &Arc<Self>) -> Reply<()> {
        match self.target()? {
            Target::Local(live) => sent(live.spirc.pause()),
            Target::Remote => {
                self.remote_command("PUT", "/me/player/pause", vec![], None)
                    .await
            }
        }
    }

    pub async fn resume(self: &Arc<Self>) -> Reply<()> {
        match self.target()? {
            Target::Local(live) => {
                // With lossless wanted, whatever is loaded here moves to that
                // player and carries on from the same place.
                if let Some(device) = self.lossless_device().await {
                    let body = json!({ "device_ids": [device], "play": true });
                    match self
                        .remote_command("PUT", "/me/player", vec![], Some(body))
                        .await
                    {
                        Ok(()) => {
                            log::info!("resumed on the lossless player");
                            self.refresh_after_transfer();
                            return Ok(());
                        }
                        Err(e) => {
                            log::warn!("lossless player refused the hand-over: {}", e.message)
                        }
                    }
                }
                let (loaded, active, this) = {
                    let model = lock(&self.model);
                    let this = model.this_device.as_ref().map(|d| d.id.clone());
                    (model.loaded_here(), model.active, this)
                };
                if loaded {
                    return sent(live.spirc.play());
                }
                // Take over whatever the account was last playing, and start it.
                let body = json!({ "device_ids": [this], "play": true });
                let moved = self
                    .remote_command("PUT", "/me/player", vec![], Some(body))
                    .await;
                match moved {
                    // Spirc only honours a transfer while inactive.
                    Err(_) if !active => sent(live.spirc.transfer(None)),
                    other => other,
                }
            }
            Target::Remote => {
                self.remote_command("PUT", "/me/player/play", vec![], None)
                    .await
            }
        }
    }

    pub async fn next(self: &Arc<Self>) -> Reply<()> {
        match self.target()? {
            Target::Local(live) => sent(live.spirc.next()),
            Target::Remote => {
                self.remote_command("POST", "/me/player/next", vec![], None)
                    .await
            }
        }
    }

    pub async fn previous(self: &Arc<Self>) -> Reply<()> {
        match self.target()? {
            Target::Local(live) => sent(live.spirc.prev()),
            Target::Remote => {
                self.remote_command("POST", "/me/player/previous", vec![], None)
                    .await
            }
        }
    }

    pub async fn seek(self: &Arc<Self>, position_ms: u64) -> Reply<()> {
        let target = self.target()?;
        // librespot silently ignores a seek past the end.
        let position_ms = {
            let model = lock(&self.model);
            let duration = model.playback.track.as_ref().map_or(0, |t| t.duration_ms);
            if duration == 0 {
                position_ms
            } else {
                position_ms.min(duration)
            }
        }
        .min(u32::MAX as u64);
        match target {
            Target::Local(live) => sent(live.spirc.set_position_ms(position_ms as u32))?,
            Target::Remote => {
                let query = vec![("position_ms", position_ms.to_string())];
                self.remote_command("PUT", "/me/player/seek", query, None)
                    .await?;
                let playing = lock(&self.model).playback.position.playing;
                lock(&self.model).set_position(position_ms, playing, unix_ms());
                self.emit_position();
            }
        }
        Ok(())
    }

    pub async fn set_volume(self: &Arc<Self>, percent: u8) -> Reply<()> {
        let percent = percent.min(100);
        // Remembered even while offline: it applies at the next connect.
        if !lock(&self.model).remote {
            self.store(|s| s.volume = percent);
        }
        match self.target()? {
            Target::Local(live) => {
                let active = {
                    let mut model = lock(&self.model);
                    model.pending_volume = (!model.active).then_some(percent);
                    model.active
                };
                if active {
                    sent(live.spirc.set_volume(volume_to_mixer(percent)))?;
                }
            }
            Target::Remote => {
                let query = vec![("volume_percent", percent.to_string())];
                self.remote_command("PUT", "/me/player/volume", query, None)
                    .await?;
            }
        }
        lock(&self.model).playback.volume = percent;
        self.emit_playback();
        self.emit_settings();
        Ok(())
    }

    pub async fn set_shuffle(self: &Arc<Self>, mode: ShuffleMode) -> Reply<()> {
        match self.target()? {
            // While inactive it is only remembered; the next play carries it.
            Target::Local(live) => {
                if lock(&self.model).active {
                    send_shuffle(&live, mode)?;
                }
            }
            Target::Remote => {
                let query = vec![("state", (mode != ShuffleMode::Off).to_string())];
                self.remote_command("PUT", "/me/player/shuffle", query, None)
                    .await?;
            }
        }
        lock(&self.model).playback.shuffle = mode;
        self.emit_playback();
        self.refresh_queue();
        Ok(())
    }

    pub async fn set_repeat(self: &Arc<Self>, mode: RepeatMode) -> Reply<()> {
        match self.target()? {
            Target::Local(live) => {
                if lock(&self.model).active {
                    send_repeat(&live, mode)?;
                }
            }
            Target::Remote => {
                let state = match mode {
                    RepeatMode::Off => "off",
                    RepeatMode::Context => "context",
                    RepeatMode::Track => "track",
                };
                let query = vec![("state", state.to_string())];
                self.remote_command("PUT", "/me/player/repeat", query, None)
                    .await?;
            }
        }
        lock(&self.model).playback.repeat = mode;
        self.emit_playback();
        self.refresh_queue();
        Ok(())
    }

    pub async fn add_to_queue(self: &Arc<Self>, uri: String) -> Reply<()> {
        self.require_sign_in()?;
        let client = self.api_client().await?;
        api::queue::add_to_queue(&client, &uri)
            .await
            .map_err(web::text_error)?;
        self.refresh_queue();
        Ok(())
    }

    /// Skips ahead to `queue.items[index]`, keeping the context and modes.
    pub async fn skip_to_queue_index(self: &Arc<Self>, index: u32) -> Reply<()> {
        if index as usize >= lock(&self.model).queue.items.len() {
            return Err(BackendError::new(
                ErrorCode::NotFound,
                "The queue has changed; try again",
            ));
        }
        for _ in 0..player::queue_row_skips(index as usize) {
            self.next().await?;
        }
        Ok(())
    }

    pub async fn get_queue(self: &Arc<Self>) -> Reply<Queue> {
        self.require_sign_in()?;
        self.blocking(Engine::load_queue).await
    }

    pub async fn get_devices(self: &Arc<Self>) -> Reply<Vec<Device>> {
        self.require_sign_in()?;
        self.blocking(Engine::load_devices).await
    }

    /// The account's devices, this one always among them. Blocking.
    fn load_devices(&self) -> Reply<Vec<Device>> {
        let answer = self.web.get("/me/player/devices", &[])?;
        let this = lock(&self.model).this_device.clone();
        let mut devices: Vec<Device> = super::map::list(&answer["devices"])
            .iter()
            .filter_map(|d| super::map::device(d, this.as_ref().map(|t| t.id.as_str())))
            .collect();
        if let Some(mut mine) = this
            && !devices.iter().any(|d| d.is_this_device)
        {
            mine.is_active = !devices.iter().any(|d| d.is_active);
            mine.volume_percent = Some(lock(&self.stored).volume as u32);
            devices.insert(0, mine);
        }
        self.emit(event::DEVICES, &devices);
        Ok(devices)
    }

    /// A track the local player could not play: hand it to the backup player.
    pub(crate) fn fall_back(self: &Arc<Self>, uri: String) {
        if self.handing_off.swap(true, Ordering::SeqCst) {
            return;
        }
        let engine = self.clone();
        tokio::spawn(async move {
            let message = match engine.play_on_backup(&uri).await {
                Ok(()) => "That song failed here, so the backup player has it".to_string(),
                Err(e) => e.message,
            };
            engine.emit_error(&BackendError::new(ErrorCode::NotFound, message));
            engine.handing_off.store(false, Ordering::SeqCst);
        });
    }

    async fn play_on_backup(self: &Arc<Self>, uri: &str) -> Reply<()> {
        let fail = |message: &str| BackendError::new(ErrorCode::NotFound, message);
        if !self.backup.ready() {
            return Err(fail(
                "That track could not be played. If this keeps happening, set up the backup player in Settings",
            ));
        }
        let context = lock(&self.model).playback.context_uri.clone();
        // librespot skips on by itself; stop it before it burns through the queue.
        if let Some(live) = lock(&self.live).clone() {
            sent(live.spirc.pause())?;
        }
        self.start_backup().await?;
        let device = self.backup_device().await.ok_or_else(|| {
            fail("The backup player is running but not paired: pick Anacrusis Player once in a Spotify app")
        })?;
        // A single track's own context has nothing to resume within.
        let context = context.filter(|c| !c.starts_with("spotify:track:"));
        let plan = Plan {
            tracks: match context {
                Some(_) => Vec::new(),
                None => vec![uri.to_string()],
            },
            offset_uri: context.is_some().then(|| uri.to_string()),
            context,
            offset_index: None,
            position_ms: 0,
        };
        self.play_on_device(device, &plan).await
    }

    async fn play_on_device(self: &Arc<Self>, device: String, plan: &Plan) -> Reply<()> {
        self.remote_command(
            "PUT",
            "/me/player/play",
            vec![("device_id", device)],
            Some(plan.web_body()),
        )
        .await?;
        self.refresh_after_transfer();
        Ok(())
    }

    /// The lossless player's device id, if it is wanted and up right now. It
    /// never waits: a player that is not ready must not slow every song down.
    async fn lossless_device(self: &Arc<Self>) -> Option<String> {
        if !lock(&self.stored).lossless {
            return None;
        }
        let status = self.backup.status();
        if !status.installed || !status.has_key {
            // Never set up: nothing to report.
            return None;
        }
        let why = if !status.running {
            Some(
                status
                    .message
                    .unwrap_or_else(|| "it is not running".to_string()),
            )
        } else {
            match self.get_devices().await {
                Err(e) => Some(format!("no device list ({})", e.message)),
                Ok(devices) => {
                    let found = devices.iter().find(|d| d.name == backup::DEVICE_NAME);
                    if let Some(device) = found {
                        self.lossless_told.store(false, Ordering::SeqCst);
                        return Some(device.id.clone());
                    }
                    Some("it is not paired yet: pick Anacrusis Player once in a Spotify app".into())
                }
            }
        };
        let why = why?;
        log::info!("lossless player not used: {why}");
        if !self.lossless_told.swap(true, Ordering::SeqCst) {
            self.emit_error(&BackendError::new(
                ErrorCode::NotFound,
                format!("Playing in the built-in player (320 kbps): {why}"),
            ));
        }
        None
    }

    /// Plays on the lossless player. Whatever stops that, the built-in player
    /// still can: false hands the song back to it.
    pub(crate) async fn try_lossless(self: &Arc<Self>, plan: &Plan) -> bool {
        let Some(device) = self.lossless_device().await else {
            return false;
        };
        match self.play_on_device(device, plan).await {
            Ok(()) => {
                log::info!("playing on the lossless player");
                true
            }
            Err(e) => {
                log::warn!("lossless player refused: {}", e.message);
                self.emit_error(&BackendError::new(
                    ErrorCode::NotFound,
                    format!(
                        "The lossless player would not play it, so the built-in one does: {}",
                        e.message
                    ),
                ));
                false
            }
        }
    }

    /// Starts Soloist in the background when lossless is wanted and set up.
    pub(crate) fn start_lossless(self: &Arc<Self>) {
        if !lock(&self.stored).lossless || !self.backup.ready() {
            return;
        }
        let engine = self.clone();
        tokio::spawn(async move {
            let _ = engine
                .blocking(|engine| {
                    let volume = lock(&engine.stored).volume;
                    let log = super::logging::path().with_file_name("soloist.log");
                    engine.backup.start(volume, &log)
                })
                .await;
            // Soloist prints its remaining days a moment after it starts.
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            if let Some(warning) = engine.backup.expiry_warning() {
                log::warn!("{warning}");
                engine.emit_error(&BackendError::new(ErrorCode::NotFound, warning));
            }
        });
    }

    pub async fn backup_status(self: &Arc<Self>) -> Reply<BackupStatus> {
        let mut status = self.blocking(|engine| Ok(engine.backup.status())).await?;
        if status.running && self.require_sign_in().is_ok() {
            status.paired = self
                .get_devices()
                .await
                .is_ok_and(|d| d.iter().any(|d| d.name == backup::DEVICE_NAME));
        }
        Ok(status)
    }

    pub async fn install_backup(self: &Arc<Self>) -> Reply<BackupStatus> {
        self.blocking(|engine| {
            engine.backup.install()?;
            Ok(engine.backup.status())
        })
        .await
    }

    pub async fn set_backup_key(self: &Arc<Self>, key: String) -> Reply<BackupStatus> {
        self.blocking(move |engine| {
            engine.backup.set_key(&key)?;
            Ok(engine.backup.status())
        })
        .await
    }

    pub async fn remove_backup(self: &Arc<Self>) -> Reply<BackupStatus> {
        self.blocking(|engine| {
            engine.backup.remove()?;
            Ok(engine.backup.status())
        })
        .await
    }

    pub(crate) async fn start_backup(self: &Arc<Self>) -> Reply<()> {
        self.require_sign_in()?;
        self.blocking(|engine| {
            let volume = lock(&engine.stored).volume;
            let log = super::logging::path().with_file_name("soloist.log");
            engine.backup.start(volume, &log)
        })
        .await
    }

    /// The backup player's device id, waiting a while for it to register.
    async fn backup_device(self: &Arc<Self>) -> Option<String> {
        for _ in 0..10 {
            if let Ok(devices) = self.get_devices().await
                && let Some(device) = devices.iter().find(|d| d.name == backup::DEVICE_NAME)
            {
                return Some(device.id.clone());
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        None
    }

    fn refresh_after_transfer(self: &Arc<Self>) {
        let engine = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            engine.poll_remote().await;
            let _ = engine.blocking(Engine::load_devices).await;
        });
    }

    pub async fn transfer_playback(self: &Arc<Self>, device_id: String) -> Reply<()> {
        self.require_sign_in()?;
        let ours = lock(&self.model)
            .this_device
            .as_ref()
            .is_some_and(|d| d.id == device_id);
        let client = self.api_client().await?;
        if let Err(e) = api::devices::transfer_to(&client, &device_id).await {
            // This device may not be listed yet: take playback directly.
            match lock(&self.live).clone().filter(|_| ours) {
                // Not after `activate`: Spirc ignores a transfer once active.
                Some(live) => sent(live.spirc.transfer(None))?,
                None => return Err(web::text_error(e)),
            }
        }
        self.refresh_after_transfer();
        Ok(())
    }

    /// A client for the `anacrusis_core::api` writes, holding a fresh token.
    pub(crate) async fn api_client(self: &Arc<Self>) -> Reply<rspotify::AuthCodeSpotify> {
        let token = self.blocking(|engine| engine.web.tokens.token()).await?;
        Ok(api::client_from_token(token).await)
    }
}
