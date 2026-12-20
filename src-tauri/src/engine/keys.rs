//! The client ID and lyrics key entered in the app, kept in config.toml.

use super::signin::{PLAYBACK_PORT, WEB_PORT, abort_listeners};
use super::{Control, Engine, lock};
use crate::contract::*;
use anacrusis_core::api;
use anacrusis_core::config::{self, ApiKey, Config};
use anacrusis_core::lyrics::spicy::SpicyClient;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// What the UI may know of them: the client ID is public, the key is not.
#[derive(Clone)]
pub(super) struct Keys {
    pub client_id: Option<String>,
    pub spicy: bool,
}

impl Keys {
    pub fn of(config: &Config) -> Self {
        Self {
            client_id: config.spotify_client_id(),
            spicy: config.spicy_lyrics_key().is_some(),
        }
    }
}

fn refused(message: &str) -> BackendError {
    BackendError::new(ErrorCode::Internal, message)
}

impl Engine {
    fn save_key(&self, name: &str, value: Option<&str>) -> Result<(), BackendError> {
        config::set_value(&self.config_file, name, value).map_err(|e| refused(&e))
    }

    pub async fn set_client_id(self: &Arc<Self>, id: String) -> Result<AuthStatus, BackendError> {
        let id = id.trim().to_string();
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(refused(
                "A client ID is 32 letters and numbers, from your app's page on Spotify for Developers.",
            ));
        }
        if lock(&self.keys).client_id.as_deref() == Some(id.as_str()) {
            return Ok(lock(&self.model).auth.clone());
        }
        self.save_key("spotify_client_id", Some(&id))?;
        let changing = lock(&self.keys).client_id.replace(id.clone()).is_some();
        // A sign-in still waiting on the old ID holds the callback ports.
        if self.signing_in.load(Ordering::SeqCst) {
            abort_listeners(&[PLAYBACK_PORT, WEB_PORT]);
        }
        api::set_client_id(id);
        lock(&self.model).auth.has_client_id = true;
        if changing {
            // A library login belongs to the app that made it.
            self.web.tokens.delete();
            self.forget_account();
            self.set_auth(
                AuthState::SignedOut,
                Some("Client ID saved. Sign in again.".into()),
            );
            // Ends the session, which no longer has a signed-in account.
            let _ = self.control.send(Control::Wake);
        } else {
            self.emit_auth();
        }
        self.emit_settings();
        Ok(lock(&self.model).auth.clone())
    }

    pub async fn set_spicy_key(self: &Arc<Self>, key: String) -> Result<Settings, BackendError> {
        let key = key.trim();
        if key.len() > 200 || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(refused("That does not look like a Spicy Lyrics key."));
        }
        let entered = (!key.is_empty()).then_some(key);
        self.save_key("spicy_lyrics_key", entered)?;
        // As at launch, a key in the environment wins over the file's.
        let effective = Config {
            spicy_lyrics_key: entered.map(ApiKey::new),
            ..Config::default()
        }
        .spicy_lyrics_key();
        lock(&self.keys).spicy = effective.is_some();
        self.lyrics.set_spicy(effective.map(SpicyClient::new));
        // Ask again for the song on screen.
        if lock(&self.live).is_some() {
            let generation = lock(&self.model).restart_lyrics();
            if let Some(generation) = generation {
                self.emit_lyrics();
                self.fetch_lyrics_later(generation);
            }
        }
        self.emit_settings();
        Ok(self.settings())
    }
}
