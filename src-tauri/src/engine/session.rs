//! The Connect session: connect with backoff, apply player events and media
//! keys, reconnect when it drops.

use super::model::volume_to_mixer;
use super::{Control, DEVICE_NAME, Engine, Live, lock, unix_ms};
use crate::contract::*;
use anacrusis_core::media::MediaCommand;
use anacrusis_core::paths;
use anacrusis_core::player::{self, ConnectError, Connection};
use futures_util::StreamExt;
use librespot_metadata::audio::{AudioItem, UniqueFields};
use librespot_playback::player::PlayerEvent;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;

const INITIAL_BACKOFF: Duration = Duration::from_millis(500);
const MAX_BACKOFF: Duration = Duration::from_secs(10);
/// A connect attempt that takes longer counts as failed.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

pub fn next_backoff(current: Duration) -> Duration {
    (current * 2).min(MAX_BACKOFF)
}

/// librespot's description of the loaded track. Its album has no link; the
/// Web API fills that in afterwards.
pub fn track_of(item: &AudioItem) -> Track {
    let (artists, album) = match &item.unique_fields {
        UniqueFields::Track { artists, album, .. } => (
            artists
                .0
                .iter()
                .map(|a| ArtistRef {
                    uri: a.id.to_string(),
                    name: a.name.clone(),
                })
                .collect(),
            album.clone(),
        ),
        _ => (Vec::new(), String::new()),
    };
    Track {
        uri: item.track_id.to_string(),
        title: item.name.clone(),
        artists,
        album: AlbumRef {
            uri: String::new(),
            name: album,
        },
        duration_ms: item.duration_ms as u64,
        cover_url: item
            .covers
            .iter()
            .max_by_key(|c| c.width * c.height)
            .map(|c| c.url.clone()),
        explicit: item.is_explicit,
        playable: true,
        liked: None,
        added_at: None,
    }
}

impl Engine {
    fn wants_session(&self) -> bool {
        let model = lock(&self.model);
        model.auth.state == AuthState::SignedIn && model.auth.has_client_id
    }

    pub(crate) async fn supervise(self: Arc<Self>, mut control: UnboundedReceiver<Control>) {
        let mut backoff = INITIAL_BACKOFF;
        let mut dropped = false;
        loop {
            if !self.wants_session() {
                // Nothing to connect to is not a network problem.
                self.set_connection(ConnectionState::Online, None);
                match control.recv().await {
                    Some(Control::Stop(done)) => {
                        let _ = done.send(());
                    }
                    Some(Control::Wake) => {}
                    None => return,
                }
                dropped = false;
                backoff = INITIAL_BACKOFF;
                continue;
            }
            let state = if dropped {
                ConnectionState::Reconnecting
            } else {
                ConnectionState::Connecting
            };
            self.set_connection(state, None);
            let volume = volume_to_mixer(lock(&self.stored).volume);
            let attempt =
                tokio::time::timeout(CONNECT_TIMEOUT, player::connect_named(DEVICE_NAME, volume));
            let connected = tokio::select! {
                result = attempt => result,
                message = control.recv() => {
                    if let Some(Control::Stop(done)) = message {
                        let _ = done.send(());
                    }
                    continue;
                }
            };
            let failure = match connected {
                Ok(Ok(conn)) => {
                    log::info!("connected");
                    backoff = INITIAL_BACKOFF;
                    self.clone().run_session(conn, &mut control).await;
                    dropped = true;
                    if !self.wants_session() {
                        continue;
                    }
                    "The connection to Spotify dropped".to_string()
                }
                Ok(Err(ConnectError::NoCredentials)) => {
                    log::warn!("no usable stored login");
                    // A corrupt file would otherwise count as signed in for ever.
                    let _ = std::fs::remove_file(paths::librespot_cache().join("credentials.json"));
                    self.forget_account();
                    self.set_auth(
                        AuthState::SignedOut,
                        Some("Your Spotify login is no longer valid. Sign in again.".into()),
                    );
                    continue;
                }
                Ok(Err(e)) => {
                    log::warn!("connect failed: {e}");
                    format!("Could not connect to Spotify: {e}")
                }
                Err(_) => "Connecting to Spotify timed out".to_string(),
            };
            self.set_connection(ConnectionState::Offline, Some(failure));
            tokio::select! {
                _ = tokio::time::sleep(backoff) => {}
                message = control.recv() => {
                    if let Some(Control::Stop(done)) = message {
                        let _ = done.send(());
                        continue;
                    }
                }
            }
            backoff = next_backoff(backoff);
            dropped = true;
        }
    }

    /// One connected session, until it drops or `Stop` arrives.
    async fn run_session(
        self: Arc<Self>,
        mut conn: Connection,
        control: &mut UnboundedReceiver<Control>,
    ) {
        let spirc = Arc::new(conn.spirc);
        *lock(&self.live) = Some(Live {
            spirc: spirc.clone(),
            session: conn.session.clone(),
        });
        let lyrics_waiting = {
            let mut model = lock(&self.model);
            model.this_device = Some(Device {
                id: conn.session.device_id().to_string(),
                name: DEVICE_NAME.into(),
                kind: "computer".into(),
                is_active: true,
                is_this_device: true,
                volume_percent: None,
            });
            matches!(model.lyrics.lyrics, Lyrics::Error { .. })
        };
        self.set_connection(ConnectionState::Online, None);
        // Bring back the last song, but only if no device holds playback: a
        // reconnect must never pull it off a phone or a speaker.
        let (engine, claim) = (self.clone(), spirc.clone());
        tokio::spawn(async move {
            if engine.nobody_holds_playback().await
                && let Err(e) = claim.transfer(None)
            {
                log::warn!("transfer(None) failed: {e}");
            }
        });
        if lyrics_waiting {
            let generation = lock(&self.model).restart_lyrics();
            if let Some(generation) = generation {
                self.emit_lyrics();
                self.fetch_lyrics_later(generation);
            }
        }

        // Keys pressed while disconnected are not replayed now.
        while lock(&self.media)
            .as_ref()
            .and_then(|m| m.try_recv())
            .is_some()
        {}

        let mut media = tokio::time::interval(Duration::from_millis(200));
        let mut changes = super::push::updates(&conn.session);
        let stopped = loop {
            tokio::select! {
                event = conn.events.recv() => match event {
                    Some(event) => {
                        lock(&self.model).output_delay_ms = conn.queued.ms() as u64;
                        self.player_event(&event);
                    }
                    None => break None,
                },
                Some(hint) = changes.next() => self.connect_changed(hint),
                _ = &mut conn.task => break None,
                _ = media.tick() => {
                    self.media_commands();
                    self.smart_shuffle();
                    if conn.session.is_invalid() {
                        break None;
                    }
                }
                message = control.recv() => match message {
                    Some(Control::Stop(done)) => break Some(done),
                    Some(Control::Wake) if self.wants_session() => {}
                    _ => break None,
                },
            }
        };

        *lock(&self.live) = None;
        self.pushed
            .store(false, std::sync::atomic::Ordering::SeqCst);
        let _ = spirc.shutdown();
        // Let Spirc pause and remove the device before the session goes.
        if !conn.task.is_finished()
            && tokio::time::timeout(Duration::from_secs(2), &mut conn.task)
                .await
                .is_err()
        {
            conn.task.abort();
            let _ = (&mut conn.task).await;
        }
        conn.session.shutdown();
        lock(&self.model).disconnected(unix_ms());
        self.clear_media();
        self.emit_playback();
        if let Some(done) = stopped {
            let _ = done.send(());
        }
    }

    /// Whether Spotify reports no active device. Unknown counts as held.
    pub(crate) async fn nobody_holds_playback(self: &Arc<Self>) -> bool {
        self.blocking(|engine| Ok(engine.web.get("/me/player", &[])?.is_null()))
            .await
            .unwrap_or(false)
    }

    pub(crate) fn player_event(self: &Arc<Self>, event: &PlayerEvent) {
        let effects = if let PlayerEvent::TrackChanged { audio_item } = event {
            let track = track_of(audio_item);
            let offset = self.offset_for(&track.uri);
            lock(&self.model).set_local_track(track, offset)
        } else {
            lock(&self.model).on_player(event, Instant::now(), unix_ms())
        };
        self.apply(effects);
    }

    /// No player event carries smart shuffle, so read librespot's state.
    fn smart_shuffle(&self) {
        let changed = {
            let mut model = lock(&self.model);
            // While inactive the mode is only a choice waiting for the next
            // play; librespot's flag says nothing about it.
            if model.remote || !model.active || model.playback.shuffle == ShuffleMode::Off {
                false
            } else {
                let mode = if librespot_connect::smart_shuffle_active() {
                    ShuffleMode::Smart
                } else {
                    ShuffleMode::On
                };
                std::mem::replace(&mut model.playback.shuffle, mode) != mode
            }
        };
        if changed {
            self.emit_playback();
        }
    }

    /// Media keys and Now Playing buttons.
    fn media_commands(self: &Arc<Self>) {
        loop {
            let command = lock(&self.media).as_ref().and_then(|m| m.try_recv());
            let Some(command) = command else { return };
            let engine = self.clone();
            tokio::spawn(async move {
                let (position, playing) = {
                    let model = lock(&engine.model);
                    let p = model.position_at(unix_ms());
                    (p.position_ms, p.playing)
                };
                let result = match command {
                    MediaCommand::Play => engine.resume().await,
                    MediaCommand::Pause => engine.pause().await,
                    MediaCommand::Toggle if playing => engine.pause().await,
                    MediaCommand::Toggle => engine.resume().await,
                    MediaCommand::Next => engine.next().await,
                    MediaCommand::Previous => engine.previous().await,
                    MediaCommand::SeekTo(ms) => engine.seek(ms as u64).await,
                    MediaCommand::SeekBy(delta) => {
                        engine.seek(position.saturating_add_signed(delta)).await
                    }
                };
                if let Err(e) = result {
                    engine.emit_error(&e);
                }
            });
        }
    }
}
