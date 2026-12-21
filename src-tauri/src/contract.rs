//! Rust side of the UI contract; mirrors `src/lib/backend/types.ts`.
//! `fixtures/contract/*.json` is checked by `tests/contract.rs` and by
//! the vitest suite. Change all of them together, additively.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Word timing is exactly what the lyrics sources already produce.
pub use anacrusis_core::lyrics::WordSeg as Word;

/// Context URI the UI sends for Liked Songs.
pub const LIKED_CONTEXT: &str = "spotify:collection:tracks";

/// Tauri event names (`Backend.on` keys with a "anacrusis:" prefix).
pub mod event {
    pub const AUTH: &str = "anacrusis:auth";
    pub const CONNECTION: &str = "anacrusis:connection";
    pub const PLAYBACK: &str = "anacrusis:playback";
    pub const POSITION: &str = "anacrusis:position";
    pub const QUEUE: &str = "anacrusis:queue";
    pub const DEVICES: &str = "anacrusis:devices";
    pub const LYRICS: &str = "anacrusis:lyrics";
    pub const SETTINGS: &str = "anacrusis:settings";
    pub const LIBRARY_CHANGED: &str = "anacrusis:libraryChanged";
    pub const ERROR: &str = "anacrusis:error";
}

/// Declares a camelCase serde struct with public fields.
macro_rules! dto {
    ($($(#[$meta:meta])* struct $name:ident { $($(#[$fmeta:meta])* $field:ident: $ty:ty,)* })*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name { $($(#[$fmeta])* pub $field: $ty,)* }
    )*};
}

/// Declares a fieldless enum serialized as camelCase strings.
macro_rules! names {
    ($($(#[$meta:meta])* enum $name:ident { $($variant:ident,)* })*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum $name { $($variant,)* }
    )*};
}

names! {
    enum ViewName { Home, Search, Liked, Playlist, Album, Artist, Queue, Devices, Lyrics, Settings, }
    enum ShuffleMode { Off, On, Smart, }
    enum RepeatMode { Off, Context, Track, }
    enum AuthState { SignedOut, SigningIn, SignedIn, }
    enum ConnectionState { Connecting, Online, Reconnecting, Offline, }
    enum PinKind { Playlist, Track, }
    enum LibraryKind { Liked, Playlists, Albums, Artists, Playlist, }
    enum ErrorCode {
        NotImplemented, NotSignedIn, NoClientId, Offline, RateLimited, NotFound, Forbidden, Internal,
    }
}

dto! {
    struct ArtistRef { uri: String, name: String, }
    struct AlbumRef { uri: String, name: String, }
    struct Track {
        uri: String,
        title: String,
        artists: Vec<ArtistRef>,
        album: AlbumRef,
        /// 0 when unknown.
        duration_ms: u64,
        cover_url: Option<String>,
        explicit: bool,
        playable: bool,
        liked: Option<bool>,
        added_at: Option<String>,
    }
    struct Album {
        uri: String,
        name: String,
        artists: Vec<ArtistRef>,
        cover_url: Option<String>,
        year: Option<u32>,
        track_count: Option<u32>,
        saved: Option<bool>,
    }
    struct Artist { uri: String, name: String, cover_url: Option<String>, followed: Option<bool>, }
    struct Playlist {
        uri: String,
        name: String,
        description: String,
        owner: String,
        track_count: u32,
        cover_url: Option<String>,
        editable: bool,
        followed: bool,
        pinned: bool,
    }
    struct HomeData {
        recently_played: Vec<Track>,
        top_tracks: Vec<Track>,
        top_artists: Vec<Artist>,
        playlists: Vec<Playlist>,
        albums: Vec<Album>,
    }
    struct PlaylistDetail { playlist: Playlist, tracks: Page<Track>, }
    struct AlbumDetail { album: Album, tracks: Vec<Track>, }
    struct ArtistDetail {
        artist: Artist,
        genres: Vec<String>,
        top_tracks: Vec<Track>,
        albums: Vec<Album>,
    }
    struct SearchResults {
        tracks: Vec<Track>,
        albums: Vec<Album>,
        artists: Vec<Artist>,
        playlists: Vec<Playlist>,
    }
    struct Device {
        id: String,
        name: String,
        kind: String,
        is_active: bool,
        is_this_device: bool,
        volume_percent: Option<u32>,
    }
    struct PositionUpdate {
        position_ms: u64,
        playing: bool,
        /// Unix epoch milliseconds.
        sent_at_ms: u64,
    }
    struct PlaybackState {
        track: Option<Track>,
        context_uri: Option<String>,
        position: PositionUpdate,
        loading: bool,
        /// 0-100.
        volume: u8,
        shuffle: ShuffleMode,
        repeat: RepeatMode,
        device: Option<Device>,
    }
    struct PlayRequest {
        context_uri: Option<String>,
        uris: Option<Vec<String>>,
        offset_uri: Option<String>,
        offset_index: Option<u32>,
        position_ms: Option<u64>,
    }
    struct Queue { current: Option<Track>, items: Vec<Track>, }
    struct AuthStatus {
        state: AuthState,
        has_client_id: bool,
        user_name: Option<String>,
        config_path: String,
        message: Option<String>,
    }
    struct ConnectionStatus { state: ConnectionState, message: Option<String>, }
    struct Romanized { text: String, words: Vec<Word>, }
    struct LyricLine {
        /// Seconds.
        start: f64,
        end: Option<f64>,
        text: String,
        words: Vec<Word>,
        romanized: Option<Romanized>,
    }
    struct LyricsState {
        track_uri: Option<String>,
        offset_ms: i64,
        romanizable: bool,
        lyrics: Lyrics,
    }
    struct LastView { view: ViewName, uri: Option<String>, }
    struct Settings {
        volume: u8,
        last_view: LastView,
        romanize: bool,
        lyrics_offsets: BTreeMap<String, i64>,
        pinned_playlists: Vec<String>,
        pinned_tracks: Vec<String>,
        levelling: bool,
        /// Play through the lossless player when it is paired, else built in.
        lossless: bool,
        /// Public, unlike the keys, which are never sent to the UI.
        client_id: Option<String>,
        has_spicy_key: bool,
    }
    #[derive(Default)]
    struct SettingsPatch {
        volume: Option<u8>,
        last_view: Option<LastView>,
        romanize: Option<bool>,
        levelling: Option<bool>,
        lossless: Option<bool>,
    }
    struct Snapshot {
        auth: AuthStatus,
        connection: ConnectionStatus,
        playback: PlaybackState,
        queue: Queue,
        lyrics: LyricsState,
        settings: Settings,
    }
    /// The looping clip behind a track's lyrics; `video` is false for a still.
    struct Canvas { url: String, video: bool, }
    /// The backup player (Spotify Soloist); `message` says why it is not up.
    struct BackupStatus { installed: bool, has_key: bool, running: bool, paired: bool, message: Option<String>, }
    struct LibraryChange { kind: LibraryKind, uri: Option<String>, }
    struct BackendError { code: ErrorCode, message: String, }
}

impl BackendError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    pub offset: u32,
    pub limit: u32,
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Lyrics {
    None,
    Loading,
    Synced {
        word_synced: bool,
        source: String,
        credit: Option<String>,
        lines: Vec<LyricLine>,
    },
    Plain {
        source: String,
        credit: Option<String>,
        text: String,
        romanized: Option<String>,
    },
    Instrumental,
    NotFound,
    Error {
        message: String,
    },
}
