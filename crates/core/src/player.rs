//! The Spotify Connect player: connecting, and the helpers around loading
//! a context.

use crate::output::{Metered, Queued};
use librespot_connect::{ConnectConfig, LoadContextOptions, LoadRequestOptions, Options, Spirc};
use librespot_core::config::{DeviceType, SessionConfig};
use librespot_core::session::Session;
use librespot_playback::audio_backend;
use librespot_playback::config::{AudioFormat, Bitrate, PlayerConfig};
use librespot_playback::mixer::{self, MixerConfig};
use librespot_playback::player::{Player, PlayerEventChannel};
use tokio::task::JoinHandle;

/// librespot's defaults, but for the stream: Ogg Vorbis at 320 kbps, the most
/// it can play (its default is 160, and lossless is not available to it).
fn player_config() -> PlayerConfig {
    PlayerConfig {
        bitrate: Bitrate::Bitrate320,
        // Always read each track's gain; `set_levelling` decides whether it
        // is applied.
        normalisation: true,
        ..PlayerConfig::default()
    }
}

/// Turns volume levelling on or off, at once. Needs the vendored patch.
pub fn set_levelling(on: bool) {
    librespot_playback::player::set_levelling(on);
}

/// The volume a fresh player starts at (see `connect`).
pub const INITIAL_VOLUME: u16 = u16::MAX;

/// A live Connect session. `task` finishing means the session dropped.
pub struct Connection {
    pub spirc: Spirc,
    pub task: JoinHandle<()>,
    pub events: PlayerEventChannel,
    pub session: Session,
    /// Audio decoded but not yet heard.
    pub queued: Queued,
}

/// Why a connect attempt failed. `NoCredentials` needs the user to act; every
/// other failure is treated as transient and retried.
#[derive(Debug, PartialEq)]
pub enum ConnectError {
    NoCredentials,
    Other(String),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoCredentials => f.write_str("not signed in"),
            Self::Other(e) => f.write_str(e),
        }
    }
}

impl From<String> for ConnectError {
    fn from(e: String) -> Self {
        Self::Other(e)
    }
}

impl From<&str> for ConnectError {
    fn from(e: &str) -> Self {
        Self::Other(e.to_string())
    }
}

/// Whether Spotify refused the stored login itself, as opposed to a network or
/// server problem. Retrying a refused login can never succeed. The token login
/// reports a refusal as a generic "invalid state" error, so its message decides.
fn is_login_rejection(e: &librespot_core::Error) -> bool {
    e.kind == librespot_core::error::ErrorKind::Unauthenticated
        || e.to_string().contains("INVALID_CREDENTIALS")
}

/// Full librespot bootstrap under a Connect device name and starting volume.
/// Returns `Err` instead of panicking so a failed attempt can back off and
/// retry rather than crash.
pub async fn connect_named(name: &str, initial_volume: u16) -> Result<Connection, ConnectError> {
    let cache = crate::auth::session_cache()?;
    let credentials = cache.credentials().ok_or(ConnectError::NoCredentials)?;

    let session = Session::new(SessionConfig::default(), Some(cache));
    let mixer_fn = mixer::find(None).ok_or("no default mixer available")?;
    let mixer = mixer_fn(MixerConfig::default()).map_err(|e| e.to_string())?;
    let backend = audio_backend::find(None).ok_or("no default audio backend")?;
    let soft_volume = mixer.get_soft_volume();
    let queued = Queued::default();
    let player = Player::new(player_config(), session.clone(), soft_volume, {
        let queued = queued.clone();
        move || Box::new(Metered::new(backend(None, AudioFormat::default()), queued))
    });
    let events = player.get_player_event_channel();

    let config = ConnectConfig {
        name: name.to_string(),
        device_type: DeviceType::Computer,
        // The default of 50% feeds the mixer's soft-volume attenuation, a
        // real loudness drop on every launch. Start at max; loudness is
        // controlled with the system volume.
        initial_volume,
        ..ConnectConfig::default()
    };
    // `Spirc::new` consumes the session; keep a handle for lyrics lookups.
    let lyrics_session = session.clone();
    let (spirc, spirc_task) = match Spirc::new(config, session, credentials, player, mixer).await {
        Ok(parts) => parts,
        // Spotify refused the stored login (revoked, or the account's password
        // changed): retrying can never help, so sign out and ask for a new one.
        Err(e) if is_login_rejection(&e) => {
            log::warn!("stored login rejected, signing out: {e}");
            crate::auth::sign_out();
            return Err(ConnectError::NoCredentials);
        }
        Err(e) => return Err(e.to_string().into()),
    };

    Ok(Connection {
        spirc,
        task: tokio::spawn(spirc_task),
        events,
        session: lyrics_session,
        queued,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    Context,
    Track,
}

impl RepeatMode {
    /// librespot's two flags: (repeat context, repeat track).
    pub fn flags(self) -> (bool, bool) {
        match self {
            Self::Off => (false, false),
            Self::Context => (true, false),
            Self::Track => (true, true),
        }
    }
}

/// librespot resets shuffle and repeat on every `load` unless the request
/// carries explicit options, and emits no event when it does. Every load
/// therefore hands the current values back in, as Spotify's own clients do.
pub fn carry_modes(
    shuffle: bool,
    repeat: RepeatMode,
    mut opts: LoadRequestOptions,
) -> LoadRequestOptions {
    let (repeat_context, repeat_track) = repeat.flags();
    opts.context_options = Some(LoadContextOptions::Options(Options {
        shuffle,
        repeat: repeat_context,
        repeat_track,
    }));
    opts
}

/// The context Spotify uses for the whole Liked Songs library.
pub fn liked_songs_context_uri(username: &str) -> String {
    format!("spotify:user:{username}:collection")
}

/// Skips needed to reach `queue[row]`: it is the (row + 1)-th upcoming track.
pub fn queue_row_skips(row: usize) -> usize {
    row + 1
}

#[cfg(test)]
mod queue_skip_tests {
    use super::*;

    #[test]
    fn queue_row_i_takes_i_plus_one_skips() {
        assert_eq!(queue_row_skips(0), 1);
        assert_eq!(queue_row_skips(3), 4);
    }
}

#[cfg(test)]
mod liked_context_tests {
    use super::*;

    #[test]
    fn liked_songs_is_the_users_collection_context() {
        assert_eq!(
            liked_songs_context_uri("abc"),
            "spotify:user:abc:collection"
        );
    }
}

/// Guards the vendored librespot patch (see `[patch.crates-io]` in
/// Cargo.toml): upstream's `SetOptionsCommand` drops the `modes` map, which
/// is how the official app sets smart shuffle. If a librespot upgrade swaps
/// the vendored crates back for stock ones, this stops compiling or fails.
#[cfg(test)]
mod smart_shuffle_patch_tests {
    use librespot_core::dealer::protocol::{Command, Request};

    /// Shape captured live from the phone's `set_options` command (ids
    /// shortened): smart shuffle on = shuffle on + `context_enhancement`
    /// set to `RECOMMENDATION`.
    fn set_options_json(modes: &str) -> String {
        format!(
            r#"{{"message_id":1104469769,"sent_by_device_id":"7151e96b","target_alias_id":null,
            "command":{{"endpoint":"set_options","modes":{modes},"shuffling_context":true,
            "options":{{"only_for_local_device":false,"override_restrictions":false,"system_initiated":false}},
            "logging_params":{{"command_id":"abc","device_identifier":"7151e96b",
            "command_initiated_time":1789958347649,"command_received_time":1789958347649,
            "interaction_ids":["x"],"page_instance_ids":["y"]}}}}}}"#
        )
    }

    fn parse(json: &str) -> librespot_core::dealer::protocol::SetOptionsCommand {
        match serde_json::from_str::<Request>(json)
            .expect("valid request")
            .command
        {
            Command::SetOptions(o) => o,
            other => panic!("expected set_options, got {other:?}"),
        }
    }

    #[test]
    fn smart_shuffle_mode_survives_deserialization() {
        let cmd = parse(&set_options_json(
            r#"{"context_enhancement":"RECOMMENDATION"}"#,
        ));
        assert_eq!(cmd.shuffling_context, Some(true));
        let modes = cmd.modes.expect("modes must not be dropped");
        assert_eq!(
            modes.get("context_enhancement").map(String::as_str),
            Some("RECOMMENDATION")
        );
    }

    #[test]
    fn plain_shuffle_mode_is_none_not_recommendation() {
        let cmd = parse(&set_options_json(r#"{"context_enhancement":"NONE"}"#));
        let modes = cmd.modes.expect("modes must not be dropped");
        assert_eq!(
            modes.get("context_enhancement").map(String::as_str),
            Some("NONE")
        );
    }

    #[test]
    fn a_command_without_modes_still_parses() {
        let json = set_options_json("null");
        let cmd = parse(&json);
        assert!(cmd.modes.is_none());
        assert_eq!(cmd.shuffling_context, Some(true));
    }
}

#[cfg(test)]
mod carry_modes_tests {
    use super::*;
    use librespot_connect::LoadContextOptions;

    fn carried(shuffle: bool, repeat: RepeatMode) -> (bool, bool, bool) {
        match carry_modes(shuffle, repeat, LoadRequestOptions::default()).context_options {
            Some(LoadContextOptions::Options(o)) => (o.shuffle, o.repeat, o.repeat_track),
            other => panic!("expected explicit options, got {other:?}"),
        }
    }

    #[test]
    fn a_load_keeps_shuffle_on_instead_of_silently_resetting_it() {
        // librespot resets shuffle/repeat on every load unless told otherwise,
        // which left the bottom bar lit while Spotify showed shuffle off.
        assert_eq!(carried(true, RepeatMode::Off), (true, false, false));
    }

    #[test]
    fn repeat_album_and_repeat_song_map_to_the_two_player_flags() {
        assert_eq!(carried(false, RepeatMode::Context), (false, true, false));
        assert_eq!(carried(false, RepeatMode::Track), (false, true, true));
    }

    #[test]
    fn everything_off_is_still_sent_explicitly() {
        assert_eq!(carried(false, RepeatMode::Off), (false, false, false));
    }

    #[test]
    fn the_rest_of_the_load_request_is_untouched() {
        let opts = LoadRequestOptions {
            start_playing: true,
            seek_to: 42,
            ..Default::default()
        };
        let out = carry_modes(true, RepeatMode::Off, opts);
        assert!(out.start_playing);
        assert_eq!(out.seek_to, 42);
    }
}

#[cfg(test)]
mod quality_tests {
    use super::*;

    #[test]
    fn streams_at_the_highest_quality() {
        assert_eq!(player_config().bitrate, Bitrate::Bitrate320);
    }

    #[test]
    fn levelling_starts_off_and_can_be_switched() {
        assert!(player_config().normalisation);
        assert!(!librespot_playback::player::levelling());
        set_levelling(true);
        assert!(librespot_playback::player::levelling());
        set_levelling(false);
    }
}
