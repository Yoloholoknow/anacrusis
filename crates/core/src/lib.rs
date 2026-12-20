//! The engine behind the Anacrusis app: sign-in, the Spotify Web API, playback and
//! lyrics. No UI here; the app is in `src-tauri/`.

pub mod api;
pub mod auth;
pub mod config;
pub mod http;
pub mod lyrics;
pub mod media;
pub mod migrate;
pub mod output;
pub mod paths;
pub mod pins;
pub mod player;
pub mod position;
