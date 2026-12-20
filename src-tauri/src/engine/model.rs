//! The engine's state and the pure rules that change it. No I/O, no clocks of
//! its own: callers pass `now`, and act on the returned `Effect`s.

use crate::contract::*;
use anacrusis_core::position::PositionTracker;
use librespot_playback::player::PlayerEvent;
use std::time::Instant;

/// What the caller must do after a change.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Send `playback` (and the Now Playing play state).
    Playback,
    /// Send `position`.
    Position,
    /// A different track is current: fetch its details, lyrics and the queue.
    /// Carries the new generation.
    TrackStarted(u64),
    /// Send `lyrics`.
    Lyrics,
    /// Remember this volume.
    Volume(u8),
    /// The player could not play the track (URI) it was asked for.
    Unavailable(String),
    /// Hand the player a volume chosen while it could not take it.
    ApplyVolume(u8),
}

/// What `/me/player` says another device is doing.
#[derive(Debug, Clone, PartialEq)]
pub struct Remote {
    pub track: Track,
    pub device: Device,
    pub context_uri: Option<String>,
    pub playing: bool,
    pub progress_ms: u64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
}

/// librespot's volume range.
pub fn volume_to_mixer(percent: u8) -> u16 {
    ((percent.min(100) as u32 * u16::MAX as u32 + 50) / 100) as u16
}

pub fn mixer_to_volume(volume: u16) -> u8 {
    ((volume as u32 * 100 + u16::MAX as u32 / 2) / u16::MAX as u32) as u8
}

pub struct Model {
    /// The last track the local player started loading.
    loading_uri: String,
    /// Audio the local player has decoded but not yet played.
    pub output_delay_ms: u64,
    pub auth: AuthStatus,
    pub connection: ConnectionStatus,
    pub playback: PlaybackState,
    pub queue: Queue,
    pub lyrics: LyricsState,
    /// Bumped on every track change and attached to every answer about the
    /// current track, so one for a skipped track is dropped.
    pub generation: u64,
    /// Another device is the one playing.
    pub remote: bool,
    /// Bumped by every local player event: a remote poll that started before
    /// one is out of date.
    pub local_seq: u64,
    /// This app's own Connect device, while connected.
    pub this_device: Option<Device>,
    /// This device is the account's active one. librespot ignores playback
    /// commands while it is not.
    pub active: bool,
    /// A volume chosen while inactive, to apply on activation.
    pub pending_volume: Option<u8>,
    tracker: PositionTracker,
    /// The local player's track and its lyrics offset, also while another
    /// device's is shown.
    local_track: Option<(Track, i64)>,
    /// The local volume, kept while a remote device's volume is shown.
    local_volume: u8,
}

fn idle_lyrics() -> LyricsState {
    LyricsState {
        track_uri: None,
        offset_ms: 0,
        romanizable: false,
        lyrics: Lyrics::None,
    }
}

impl Model {
    pub fn new(auth: AuthStatus, volume: u8) -> Self {
        Self {
            loading_uri: String::new(),
            output_delay_ms: 0,
            auth,
            connection: ConnectionStatus {
                state: ConnectionState::Connecting,
                message: None,
            },
            playback: PlaybackState {
                track: None,
                context_uri: None,
                position: PositionUpdate {
                    position_ms: 0,
                    playing: false,
                    sent_at_ms: 0,
                },
                loading: false,
                volume,
                shuffle: ShuffleMode::Off,
                repeat: RepeatMode::Off,
                device: None,
            },
            queue: Queue {
                current: None,
                items: Vec::new(),
            },
            lyrics: idle_lyrics(),
            generation: 0,
            remote: false,
            local_seq: 0,
            this_device: None,
            active: false,
            pending_volume: None,
            tracker: PositionTracker::new(),
            local_track: None,
            local_volume: volume,
        }
    }

    /// Whether this app is playing right now.
    pub fn playing_here(&self) -> bool {
        !self.remote && self.tracker.is_playing()
    }

    /// Whether "play" can simply be told to the local player.
    pub fn loaded_here(&self) -> bool {
        self.active && self.local_track.is_some()
    }

    /// The position to send: the last anchor, carried forward to `unix_ms`.
    pub fn position_at(&self, unix_ms: u64) -> PositionUpdate {
        let p = &self.playback.position;
        let elapsed = if p.playing {
            unix_ms.saturating_sub(p.sent_at_ms)
        } else {
            0
        };
        let duration = self
            .playback
            .track
            .as_ref()
            .map(|t| t.duration_ms)
            .filter(|d| *d > 0)
            .unwrap_or(u64::MAX);
        PositionUpdate {
            position_ms: p.position_ms.saturating_add(elapsed).min(duration),
            playing: p.playing,
            // A start still waiting behind queued audio stays in the future.
            sent_at_ms: unix_ms.max(p.sent_at_ms),
        }
    }

    pub fn set_position(&mut self, position_ms: u64, playing: bool, unix_ms: u64) {
        self.playback.position = PositionUpdate {
            position_ms,
            playing,
            sent_at_ms: unix_ms,
        };
    }

    /// The local playback device takes over (again).
    fn become_local(&mut self) {
        if self.remote {
            self.remote = false;
            self.playback.volume = self.local_volume;
        }
        self.playback.device = self.this_device.clone().map(|mut d| {
            d.volume_percent = Some(self.local_volume as u32);
            d
        });
    }

    pub fn on_player(&mut self, event: &PlayerEvent, now: Instant, unix_ms: u64) -> Vec<Effect> {
        if let PlayerEvent::Loading { track_id, .. } = event
            && let Ok(uri) = track_id.to_uri()
        {
            self.loading_uri = uri;
        }
        match event {
            PlayerEvent::SessionConnected { .. } => {
                self.active = true;
                Vec::new()
            }
            PlayerEvent::SessionDisconnected { .. } => {
                self.active = false;
                Vec::new()
            }
            PlayerEvent::VolumeChanged { volume } => {
                let volume = mixer_to_volume(*volume);
                // Activation announces the old volume: the newer choice wins.
                if let Some(wanted) = self.pending_volume.take()
                    && wanted != volume
                {
                    return vec![Effect::ApplyVolume(wanted)];
                }
                self.local_volume = volume;
                if self.remote {
                    return vec![Effect::Volume(volume)];
                }
                self.playback.volume = volume;
                if let Some(device) = &mut self.playback.device {
                    device.volume_percent = Some(volume as u32);
                }
                vec![Effect::Volume(volume), Effect::Playback]
            }
            PlayerEvent::ShuffleChanged { shuffle } if !self.remote => {
                self.playback.shuffle = match (shuffle, self.playback.shuffle) {
                    (false, _) => ShuffleMode::Off,
                    (true, ShuffleMode::Smart) => ShuffleMode::Smart,
                    (true, _) => ShuffleMode::On,
                };
                vec![Effect::Playback]
            }
            PlayerEvent::RepeatChanged { context, track } if !self.remote => {
                self.playback.repeat = match (context, track) {
                    (_, true) => RepeatMode::Track,
                    (true, false) => RepeatMode::Context,
                    (false, false) => RepeatMode::Off,
                };
                vec![Effect::Playback]
            }
            // A failed preload of the next track is not this: only the track
            // the player was last asked to load counts.
            PlayerEvent::Unavailable { track_id, .. } => match track_id.to_uri() {
                Ok(uri) if uri == self.loading_uri => vec![Effect::Unavailable(uri)],
                _ => Vec::new(),
            },
            PlayerEvent::Loading { .. }
            | PlayerEvent::Playing { .. }
            | PlayerEvent::Paused { .. }
            | PlayerEvent::Stopped { .. }
            | PlayerEvent::EndOfTrack { .. }
            | PlayerEvent::Seeked { .. }
            | PlayerEvent::PositionCorrection { .. }
            | PlayerEvent::PositionChanged { .. } => {
                self.tracker.on_event(event, now);
                // While another device plays, only a local start takes over;
                // the stop events of losing playback must not.
                if self.remote
                    && !matches!(
                        event,
                        PlayerEvent::Loading { .. } | PlayerEvent::Playing { .. }
                    )
                {
                    return Vec::new();
                }
                self.local_seq += 1;
                self.become_local();
                match event {
                    PlayerEvent::Loading { .. } => self.playback.loading = true,
                    PlayerEvent::Playing { .. }
                    | PlayerEvent::Paused { .. }
                    | PlayerEvent::Stopped { .. } => self.playback.loading = false,
                    _ => {}
                }
                let decoded = self.tracker.progress_ms(now) as u64;
                let playing = self.tracker.is_playing();
                // Sound lags the decoder by what is queued, except after a
                // pause, which plays the queue out.
                let lag = if playing { self.output_delay_ms } else { 0 };
                self.set_position(
                    decoded.saturating_sub(lag),
                    playing,
                    unix_ms + lag.saturating_sub(decoded),
                );
                let mut effects = self.restore_local_track();
                effects.extend([Effect::Playback, Effect::Position]);
                effects
            }
            _ => Vec::new(),
        }
    }

    /// The local player loaded `track`; shown unless another device is.
    pub fn set_local_track(&mut self, track: Track, offset_ms: i64) -> Vec<Effect> {
        self.local_track = Some((track.clone(), offset_ms));
        if self.remote {
            return Vec::new();
        }
        self.set_track(track, offset_ms)
    }

    /// Keeps what is known of the local player's track up to date, shown or not:
    /// it is what comes back after another device has been on screen.
    pub fn amend_local_track(&mut self, uri: &str, change: impl FnOnce(&mut Track, &mut i64)) {
        if let Some((track, offset)) = &mut self.local_track
            && track.uri == uri
        {
            change(track, offset);
        }
    }

    /// After showing another device, goes back to the local player's track.
    fn restore_local_track(&mut self) -> Vec<Effect> {
        let shown = self.playback.track.as_ref().map(|t| t.uri.as_str());
        let Some((track, offset)) = self.local_track.clone().filter(|(t, _)| {
            self.tracker.current_track_id() == Some(t.uri.as_str()) && shown != Some(t.uri.as_str())
        }) else {
            return Vec::new();
        };
        let mut effects = self.set_track(track, offset);
        effects.retain(|e| *e != Effect::Playback);
        effects
    }

    /// Makes `track` current. A repeat of the current one only updates its
    /// details; a new one starts a new generation with lyrics loading.
    pub fn set_track(&mut self, track: Track, offset_ms: i64) -> Vec<Effect> {
        let same = self
            .playback
            .track
            .as_ref()
            .is_some_and(|t| t.uri == track.uri);
        let mut track = track;
        if same && let Some(old) = &self.playback.track {
            // Polls and player events know less than the Web API lookup did.
            track.liked = track.liked.or(old.liked);
            if track.album.uri.is_empty() {
                track.album.uri = old.album.uri.clone();
            }
            if track.cover_url.is_none() {
                track.cover_url = old.cover_url.clone();
            }
        }
        self.queue.current = Some(track.clone());
        if same {
            self.playback.track = Some(track);
            return vec![Effect::Playback];
        }
        // Skipping on: the queue still leads with this song until it is
        // refetched, which would list it twice.
        if self.queue.items.first().is_some_and(|t| t.uri == track.uri) {
            self.queue.items.remove(0);
        }
        self.generation += 1;
        self.lyrics = LyricsState {
            track_uri: Some(track.uri.clone()),
            offset_ms,
            romanizable: false,
            lyrics: Lyrics::Loading,
        };
        self.playback.track = Some(track);
        vec![
            Effect::Playback,
            Effect::Lyrics,
            Effect::TrackStarted(self.generation),
        ]
    }

    /// Starts the current track's lyrics over, under a new generation.
    pub fn restart_lyrics(&mut self) -> Option<u64> {
        self.playback.track.as_ref()?;
        self.generation += 1;
        self.lyrics.lyrics = Lyrics::Loading;
        self.lyrics.romanizable = false;
        Some(self.generation)
    }

    /// Stores a lyrics answer unless its track has been skipped past.
    pub fn apply_lyrics(&mut self, generation: u64, lyrics: Lyrics, romanizable: bool) -> bool {
        if generation != self.generation || self.playback.track.is_none() {
            return false;
        }
        self.lyrics.lyrics = lyrics;
        self.lyrics.romanizable = romanizable;
        true
    }

    /// Applies what polling another device found. `seq` is `local_seq` from
    /// when the poll started.
    pub fn apply_remote(
        &mut self,
        remote: Option<Remote>,
        seq: u64,
        offset_ms: i64,
        unix_ms: u64,
    ) -> Vec<Effect> {
        if seq != self.local_seq || self.playing_here() {
            return Vec::new();
        }
        let ours = |d: &Device| {
            self.this_device
                .as_ref()
                .is_some_and(|mine| mine.id == d.id)
        };
        let Some(remote) = remote.filter(|r| !ours(&r.device)) else {
            if !self.remote {
                return Vec::new();
            }
            // The other device went away or handed playback back.
            let position = self.position_at(unix_ms).position_ms;
            self.remote = false;
            self.playback.volume = self.local_volume;
            self.playback.device = None;
            self.set_position(position, false, unix_ms);
            return vec![Effect::Playback, Effect::Position];
        };
        self.remote = true;
        self.playback.loading = false;
        self.playback.volume = remote
            .device
            .volume_percent
            .map_or(self.playback.volume, |v| v.min(100) as u8);
        self.playback.device = Some(remote.device);
        self.playback.context_uri = remote.context_uri;
        self.playback.shuffle = match (remote.shuffle, self.playback.shuffle) {
            (false, _) => ShuffleMode::Off,
            (true, ShuffleMode::Smart) => ShuffleMode::Smart,
            (true, _) => ShuffleMode::On,
        };
        self.playback.repeat = remote.repeat;
        self.set_position(remote.progress_ms, remote.playing, unix_ms);
        let mut effects = self.set_track(remote.track, offset_ms);
        effects.push(Effect::Position);
        effects
    }

    /// The local session is gone (dropped or signed out).
    pub fn disconnected(&mut self, unix_ms: u64) {
        self.this_device = None;
        self.local_track = None;
        self.active = false;
        self.pending_volume = None;
        self.tracker = PositionTracker::new();
        if !self.remote {
            let position = self.position_at(unix_ms).position_ms;
            self.set_position(position, false, unix_ms);
            self.playback.loading = false;
            self.playback.device = None;
        }
    }

    /// Forgets the signed-out account.
    pub fn reset_account(&mut self) {
        let generation = self.generation + 1;
        // A poll still in flight for the old account must stay stale.
        let local_seq = self.local_seq + 1;
        let (auth, connection, volume) = (
            self.auth.clone(),
            self.connection.clone(),
            self.local_volume,
        );
        *self = Self::new(auth, volume);
        self.connection = connection;
        self.generation = generation;
        self.local_seq = local_seq;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use librespot_core::spotify_uri::SpotifyUri;
    use std::time::Duration;

    const A: &str = "spotify:track:4WFgvKVfEhb3IUAFGrutTR";
    const B: &str = "spotify:track:1Fid2jjqsHViMX6xNH70hE";

    fn auth() -> AuthStatus {
        AuthStatus {
            state: AuthState::SignedIn,
            has_client_id: true,
            user_name: None,
            config_path: String::new(),
            message: None,
        }
    }

    fn device(id: &str) -> Device {
        Device {
            id: id.into(),
            name: id.into(),
            kind: "computer".into(),
            is_active: true,
            is_this_device: id == "me",
            volume_percent: Some(30),
        }
    }

    fn model() -> Model {
        let mut m = Model::new(auth(), 80);
        m.this_device = Some(device("me"));
        m
    }

    fn track(uri: &str) -> Track {
        Track {
            uri: uri.into(),
            title: "t".into(),
            artists: vec![],
            album: AlbumRef {
                uri: String::new(),
                name: String::new(),
            },
            duration_ms: 100_000,
            cover_url: None,
            explicit: false,
            playable: true,
            liked: None,
            added_at: None,
        }
    }

    fn playing(position_ms: u32) -> PlayerEvent {
        PlayerEvent::Playing {
            play_request_id: 0,
            track_id: SpotifyUri::from_uri(A).unwrap(),
            position_ms,
        }
    }

    fn paused(position_ms: u32) -> PlayerEvent {
        PlayerEvent::Paused {
            play_request_id: 0,
            track_id: SpotifyUri::from_uri(A).unwrap(),
            position_ms,
        }
    }

    fn remote(uri: &str, device_id: &str) -> Remote {
        Remote {
            track: track(uri),
            device: device(device_id),
            context_uri: Some("spotify:album:x".into()),
            playing: true,
            progress_ms: 5_000,
            shuffle: true,
            repeat: RepeatMode::Context,
        }
    }

    #[test]
    fn playing_and_paused_events_drive_the_position() {
        let mut m = model();
        let now = Instant::now();
        m.set_track(track(A), 0);
        m.on_player(&playing(1_000), now, 10_000);
        assert_eq!(m.position_at(12_000).position_ms, 3_000);
        assert!(m.playback.position.playing);
        assert_eq!(m.playback.device.as_ref().unwrap().id, "me");
        m.on_player(&paused(4_000), now + Duration::from_secs(3), 13_000);
        assert_eq!(m.position_at(99_000).position_ms, 4_000);
        assert!(!m.playback.position.playing);
    }

    #[test]
    fn the_position_never_runs_past_the_end_of_the_track() {
        let mut m = model();
        m.set_track(track(A), 0);
        m.on_player(&playing(99_000), Instant::now(), 0);
        assert_eq!(m.position_at(60_000).position_ms, 100_000);
    }

    #[test]
    fn a_new_track_starts_a_generation_with_lyrics_loading_and_its_offset() {
        let mut m = model();
        let effects = m.set_track(track(A), -250);
        assert!(effects.contains(&Effect::TrackStarted(1)));
        assert_eq!(m.lyrics.lyrics, Lyrics::Loading);
        assert_eq!(m.lyrics.offset_ms, -250);
        assert_eq!(m.queue.current.as_ref().unwrap().uri, A);
    }

    #[test]
    fn the_same_track_again_keeps_its_lyrics() {
        let mut m = model();
        m.set_track(track(A), 0);
        assert!(m.apply_lyrics(1, Lyrics::Instrumental, false));
        assert_eq!(m.set_track(track(A), 0), vec![Effect::Playback]);
        assert_eq!(m.lyrics.lyrics, Lyrics::Instrumental);
        assert_eq!(m.generation, 1);
    }

    #[test]
    fn a_lyrics_answer_for_a_skipped_track_is_dropped() {
        let mut m = model();
        m.set_track(track(A), 0);
        m.set_track(track(B), 0);
        assert!(!m.apply_lyrics(1, Lyrics::NotFound, false));
        assert_eq!(m.lyrics.lyrics, Lyrics::Loading);
        assert!(m.apply_lyrics(2, Lyrics::NotFound, false));
    }

    #[test]
    fn reloading_lyrics_drops_the_answer_still_in_flight() {
        let mut m = model();
        assert_eq!(m.restart_lyrics(), None, "nothing is playing");
        m.set_track(track(A), 0);
        assert_eq!(m.restart_lyrics(), Some(2));
        assert!(!m.apply_lyrics(1, Lyrics::NotFound, false));
    }

    #[test]
    fn a_new_track_leaves_the_head_of_the_queue_it_came_from() {
        let mut m = model();
        m.set_track(track(A), 0);
        m.queue.items = vec![track(B), track(A)];
        m.set_track(track(B), 0);
        assert_eq!(m.queue.items, vec![track(A)]);
        // Only the head: a later copy further down is still to come.
        m.set_track(track("spotify:track:other"), 0);
        assert_eq!(m.queue.items, vec![track(A)]);
    }

    #[test]
    fn changes_to_the_local_track_survive_another_device() {
        let mut m = model();
        m.set_local_track(track(A), 0);
        m.amend_local_track(A, |t, offset| {
            t.liked = Some(true);
            *offset = 500;
        });
        m.amend_local_track(B, |_, offset| *offset = 9);
        let (kept, offset) = m.local_track.clone().unwrap();
        assert_eq!((kept.liked, offset), (Some(true), 500));
    }

    #[test]
    fn the_clock_runs_behind_the_decoder_by_the_queued_audio() {
        let now = Instant::now();
        let mut m = model();
        m.output_delay_ms = 600;
        m.on_player(&playing(60_000), now, 10_000);
        assert_eq!(m.position_at(11_000).position_ms, 60_400);
        // At a track's start the old track is still sounding.
        m.on_player(&playing(0), now, 20_000);
        assert_eq!(
            m.position_at(20_300),
            PositionUpdate {
                position_ms: 0,
                playing: true,
                sent_at_ms: 20_600,
            }
        );
        assert_eq!(m.position_at(21_600).position_ms, 1_000);
        // A pause plays the queue out, so it needs no correction.
        m.on_player(&paused(5_000), now, 30_000);
        assert_eq!(m.position_at(31_000).position_ms, 5_000);
    }

    #[test]
    fn only_a_failed_load_not_a_failed_preload_asks_for_the_backup_player() {
        let mut m = model();
        let uri = |u: &str| librespot_core::SpotifyUri::from_uri(u).unwrap();
        m.on_player(
            &PlayerEvent::Loading {
                play_request_id: 1,
                track_id: uri(A),
                position_ms: 0,
            },
            Instant::now(),
            0,
        );
        let mut unavailable = |id: &str| {
            m.on_player(
                &PlayerEvent::Unavailable {
                    play_request_id: 1,
                    track_id: uri(id),
                },
                Instant::now(),
                0,
            )
        };
        assert!(unavailable(B).is_empty());
        assert_eq!(unavailable(A), [Effect::Unavailable(A.to_string())]);
    }

    #[test]
    fn volume_converts_both_ways_without_drifting() {
        for percent in 0..=100 {
            assert_eq!(mixer_to_volume(volume_to_mixer(percent)), percent);
        }
        assert_eq!(volume_to_mixer(100), u16::MAX);
        let mut m = model();
        let effects = m.on_player(
            &PlayerEvent::VolumeChanged {
                volume: volume_to_mixer(40),
            },
            Instant::now(),
            0,
        );
        assert!(effects.contains(&Effect::Volume(40)));
        assert_eq!(m.playback.volume, 40);
    }

    #[test]
    fn shuffle_and_repeat_events_are_mirrored() {
        let mut m = model();
        let now = Instant::now();
        m.on_player(&PlayerEvent::ShuffleChanged { shuffle: true }, now, 0);
        let repeat = PlayerEvent::RepeatChanged {
            context: true,
            track: true,
        };
        m.on_player(&repeat, now, 0);
        assert_eq!(m.playback.shuffle, ShuffleMode::On);
        assert_eq!(m.playback.repeat, RepeatMode::Track);
    }

    #[test]
    fn another_device_playing_is_shown_as_its_state() {
        let mut m = model();
        let effects = m.apply_remote(Some(remote(B, "phone")), 0, 0, 1_000);
        assert!(effects.contains(&Effect::TrackStarted(1)));
        assert!(m.remote);
        assert_eq!(m.playback.device.as_ref().unwrap().id, "phone");
        assert_eq!(m.playback.volume, 30);
        assert_eq!(m.playback.shuffle, ShuffleMode::On);
        assert_eq!(m.playback.context_uri.as_deref(), Some("spotify:album:x"));
        assert_eq!(m.position_at(2_000).position_ms, 6_000);
    }

    #[test]
    fn a_poll_is_ignored_while_playing_here_or_when_it_is_out_of_date() {
        let mut m = model();
        let seq = m.local_seq;
        m.on_player(&playing(0), Instant::now(), 0);
        assert!(
            m.apply_remote(Some(remote(B, "phone")), seq, 0, 1)
                .is_empty()
        );
        assert!(
            m.apply_remote(Some(remote(B, "phone")), m.local_seq, 0, 1)
                .is_empty()
        );
        assert!(!m.remote);
    }

    #[test]
    fn losing_playback_stops_events_do_not_steal_it_back() {
        let mut m = model();
        m.apply_remote(Some(remote(B, "phone")), 0, 0, 1_000);
        assert!(
            m.on_player(&paused(9_000), Instant::now(), 2_000)
                .is_empty()
        );
        assert!(m.remote);
        assert_eq!(m.position_at(2_000).position_ms, 6_000);
        m.on_player(&playing(0), Instant::now(), 3_000);
        assert!(!m.remote, "starting here takes over");
        assert_eq!(m.playback.volume, 80, "the local volume comes back");
    }

    #[test]
    fn when_the_other_device_goes_away_playback_stops() {
        let mut m = model();
        m.apply_remote(Some(remote(B, "phone")), 0, 0, 1_000);
        let effects = m.apply_remote(None, 0, 0, 3_000);
        assert!(effects.contains(&Effect::Playback));
        assert!(!m.remote && !m.playback.position.playing);
        assert_eq!(m.playback.position.position_ms, 7_000);
        assert_eq!(m.playback.device, None);
    }

    #[test]
    fn the_same_track_again_keeps_what_the_web_api_added() {
        let mut m = model();
        let mut full = track(A);
        full.liked = Some(true);
        full.album.uri = "spotify:album:a".into();
        full.cover_url = Some("c".into());
        m.set_track(full.clone(), 0);
        m.set_track(track(A), 0);
        assert_eq!(m.playback.track, Some(full.clone()));
        assert_eq!(m.queue.current, Some(full));
    }

    #[test]
    fn a_volume_chosen_while_inactive_survives_activation() {
        let mut m = model();
        m.pending_volume = Some(30);
        let old = PlayerEvent::VolumeChanged {
            volume: volume_to_mixer(100),
        };
        let effects = m.on_player(&old, Instant::now(), 0);
        assert_eq!(effects, vec![Effect::ApplyVolume(30)]);
        let new = PlayerEvent::VolumeChanged {
            volume: volume_to_mixer(30),
        };
        assert!(
            m.on_player(&new, Instant::now(), 0)
                .contains(&Effect::Volume(30))
        );
    }

    #[test]
    fn play_is_local_only_while_active_with_something_loaded() {
        let mut m = model();
        m.set_local_track(track(A), 0);
        assert!(!m.loaded_here(), "inactive");
        m.on_player(
            &PlayerEvent::SessionConnected {
                connection_id: String::new(),
                user_name: String::new(),
            },
            Instant::now(),
            0,
        );
        assert!(m.loaded_here());
    }

    #[test]
    fn signing_out_forgets_the_account_but_never_reuses_a_generation() {
        let mut m = model();
        m.set_track(track(A), 0);
        let seq = m.local_seq;
        m.reset_account();
        assert!(m.local_seq > seq, "a poll in flight stays stale");
        assert_eq!(m.playback.track, None);
        assert_eq!(m.lyrics.lyrics, Lyrics::None);
        assert!(m.generation > 1);
        assert_eq!(m.playback.volume, 80);
    }
    #[test]
    fn a_track_loaded_while_another_device_shows_appears_when_playback_moves_here() {
        let mut m = model();
        m.apply_remote(Some(remote(B, "phone")), 0, 0, 1_000);
        assert!(m.set_local_track(track(A), -100).is_empty());
        assert_eq!(m.playback.track.as_ref().unwrap().uri, B);
        let effects = m.on_player(&playing(0), Instant::now(), 2_000);
        assert!(effects.contains(&Effect::TrackStarted(2)), "{effects:?}");
        assert_eq!(m.playback.track.as_ref().unwrap().uri, A);
        assert_eq!(m.lyrics.offset_ms, -100);
    }
}
