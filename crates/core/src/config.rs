// `config.toml`, optional: every field has a default, so a missing or partial file
// is fine. Looked up as `anacrusis/config.toml` under the platform config dir
// (macOS `~/Library/Application Support`, Linux `~/.config`). It can hold a
// secret API key, so keep it private (`chmod 600`).

use serde::Deserialize;
use std::fmt;
use std::path::Path;

/// A secret API key. Its `Debug` never prints the value, so a stray
/// `{:?}` of the `Config` (or of anything holding one) can't leak it into a
/// log -- this app's log file is plain text and gets pasted into bug reports.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct ApiKey(String);

impl ApiKey {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The raw key, for the one place that has to put it in a header.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(<redacted>)")
    }
}

/// Env var that overrides `spicy_lyrics_key` from the config file.
pub const SPICY_LYRICS_KEY_ENV: &str = "SPICY_LYRICS_API_KEY";

/// Env var that overrides `spotify_client_id` from the config file.
pub const SPOTIFY_CLIENT_ID_ENV: &str = "ANACRUSIS_CLIENT_ID";

/// The key to use: the environment wins over the config file, both are
/// trimmed, and a blank value counts as unset -- `SPICY_LYRICS_API_KEY=`
/// (set but empty) is a common shell accident and must not shadow a good
/// key in the file.
pub fn resolve_key(config_value: Option<&ApiKey>, env_value: Option<&str>) -> Option<ApiKey> {
    let usable = |raw: &str| {
        let trimmed = raw.trim();
        (!trimmed.is_empty()).then(|| ApiKey::new(trimmed))
    };
    env_value
        .and_then(usable)
        .or_else(|| config_value.and_then(|k| usable(k.expose())))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Key for Spicy Lyrics' developer API (`sl_sk_...`, secret). Kept outside the
    /// repo and never logged. Optional: without one that source is skipped.
    /// `SPICY_LYRICS_API_KEY` in the environment overrides it.
    pub spicy_lyrics_key: Option<ApiKey>,
    /// Client ID of your own Spotify developer app, used for the Web API login
    /// (library, playlists, queue, devices). Required; see docs/GUIDE.md.
    /// A client ID is public, not a secret. `ANACRUSIS_CLIENT_ID` overrides it.
    pub spotify_client_id: Option<String>,
    /// Start with lyrics romanized (Japanese, Chinese, Korean shown in Latin
    /// letters), until it is toggled in the app.
    pub romanize_lyrics: bool,
    /// Publish the current track to macOS Now Playing and accept media keys.
    pub media_controls: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            spicy_lyrics_key: None,
            spotify_client_id: None,
            romanize_lyrics: false,
            media_controls: true,
        }
    }
}

impl Config {
    /// The Spicy Lyrics key in effect (environment first, then the file).
    pub fn spicy_lyrics_key(&self) -> Option<ApiKey> {
        resolve_key(
            self.spicy_lyrics_key.as_ref(),
            std::env::var(SPICY_LYRICS_KEY_ENV).ok().as_deref(),
        )
    }
}

impl Config {
    /// The Spotify client ID in effect (environment first, then the file).
    pub fn spotify_client_id(&self) -> Option<String> {
        let from_file = self.spotify_client_id.as_deref().map(ApiKey::new);
        resolve_key(
            from_file.as_ref(),
            std::env::var(SPOTIFY_CLIENT_ID_ENV).ok().as_deref(),
        )
        .map(|k| k.expose().to_owned())
    }
}

/// Writes one top-level setting of the file at `path`, or removes it, leaving
/// every other line as the user had it. The file stays readable by its owner
/// only, and a file that does not parse is left alone. Errors never quote the
/// file, which holds keys.
pub fn set_value(path: &Path, key: &str, value: Option<&str>) -> Result<(), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Could not read config.toml: {e}")),
    };
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|_| "config.toml has a mistake in it; fix or delete it first".to_string())?;
    match value {
        Some(value) => document[key] = toml_edit::value(value),
        None => {
            document.remove(key);
        }
    }
    let write = || {
        if let Some(dir) = path.parent() {
            crate::paths::ensure_private_dir(dir)?;
        }
        let next = path.with_extension("toml.tmp");
        crate::paths::write_private(&next, document.to_string().as_bytes())?;
        std::fs::rename(&next, path)
    };
    write().map_err(|e: std::io::Error| format!("Could not save config.toml: {e}"))
}

pub fn load() -> Config {
    let Some(raw) = crate::paths::config_file().and_then(|path| std::fs::read_to_string(path).ok())
    else {
        return Config::default();
    };
    toml::from_str(&raw).unwrap_or_else(|e| {
        // Not `{e}`: it quotes the offending line, which may hold a key.
        log::warn!("ignoring config.toml, it did not parse: {}", e.message());
        Config::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_setting_keeps_the_rest_of_the_file_private() {
        let dir =
            std::env::temp_dir().join(format!("anacrusis-test-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        set_value(&path, "spotify_client_id", Some("abc")).unwrap();
        let with_note =
            std::fs::read_to_string(&path).unwrap() + "# mine\nromanize_lyrics = true\n";
        std::fs::write(&path, with_note).unwrap();
        set_value(&path, "spicy_lyrics_key", Some("sl_sk_\"quoted\"")).unwrap();
        set_value(&path, "spotify_client_id", Some("def")).unwrap();

        let config: Config = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(config.spotify_client_id.as_deref(), Some("def"));
        assert_eq!(
            config.spicy_lyrics_key.unwrap().expose(),
            "sl_sk_\"quoted\""
        );
        assert!(config.romanize_lyrics);
        assert!(std::fs::read_to_string(&path).unwrap().contains("# mine"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        set_value(&path, "spicy_lyrics_key", None).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("sl_sk_"));

        std::fs::write(&path, "spicy_lyrics_key = \"sl_sk_secret").unwrap();
        let error = set_value(&path, "spotify_client_id", Some("abc")).unwrap_err();
        assert!(!error.contains("sl_sk_"));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .ends_with("sl_sk_secret")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn romanized_lyrics_start_off_and_can_start_on() {
        let cfg: Config = toml::from_str("").unwrap();
        assert!(!cfg.romanize_lyrics);
        let cfg: Config = toml::from_str("romanize_lyrics = true").unwrap();
        assert!(cfg.romanize_lyrics);
    }

    #[test]
    fn media_controls_default_on_and_can_be_disabled() {
        let cfg: Config = toml::from_str("").unwrap();
        assert!(cfg.media_controls);
        let cfg: Config = toml::from_str("media_controls = false").unwrap();
        assert!(!cfg.media_controls);
    }

    #[test]
    fn spicy_lyrics_key_defaults_to_none() {
        let cfg: Config = toml::from_str("").unwrap();
        assert!(cfg.spicy_lyrics_key.is_none());
    }

    #[test]
    fn spicy_lyrics_key_is_read_from_toml() {
        let cfg: Config = toml::from_str(r#"spicy_lyrics_key = "sl_sk_from_toml""#).unwrap();
        assert_eq!(cfg.spicy_lyrics_key.unwrap().expose(), "sl_sk_from_toml");
    }

    #[test]
    fn debug_output_never_contains_the_key() {
        let cfg: Config = toml::from_str(r#"spicy_lyrics_key = "sl_sk_super_secret""#).unwrap();
        let printed = format!("{cfg:?} {:?}", cfg.spicy_lyrics_key);
        assert!(!printed.contains("sl_sk_super_secret"), "leaked: {printed}");
        assert!(printed.contains("redacted"));
    }

    #[test]
    fn env_key_beats_the_config_file() {
        let cfg = Some(ApiKey::new("from_config"));
        assert_eq!(
            resolve_key(cfg.as_ref(), Some("from_env"))
                .unwrap()
                .expose(),
            "from_env"
        );
    }

    #[test]
    fn config_key_is_used_when_env_is_unset() {
        let cfg = Some(ApiKey::new("from_config"));
        assert_eq!(
            resolve_key(cfg.as_ref(), None).unwrap().expose(),
            "from_config"
        );
    }

    #[test]
    fn a_blank_env_var_does_not_shadow_the_config_key() {
        // `SPICY_LYRICS_API_KEY=` (set but empty) is a common shell accident.
        let cfg = Some(ApiKey::new("from_config"));
        assert_eq!(
            resolve_key(cfg.as_ref(), Some("   ")).unwrap().expose(),
            "from_config"
        );
    }

    #[test]
    fn keys_are_trimmed() {
        assert_eq!(
            resolve_key(None, Some("  sl_sk_x \n")).unwrap().expose(),
            "sl_sk_x"
        );
        let cfg = Some(ApiKey::new("  sl_sk_y "));
        assert_eq!(resolve_key(cfg.as_ref(), None).unwrap().expose(), "sl_sk_y");
    }

    #[test]
    fn no_usable_key_anywhere_is_none() {
        assert!(resolve_key(None, None).is_none());
        assert!(resolve_key(Some(&ApiKey::new("  ")), Some("")).is_none());
    }

    #[test]
    fn spotify_client_id_comes_from_the_file_and_is_trimmed() {
        let cfg: Config = toml::from_str(r#"spotify_client_id = "  abc123 ""#).unwrap();
        assert_eq!(cfg.spotify_client_id.as_deref(), Some("  abc123 "));
        assert_eq!(cfg.spotify_client_id(), Some("abc123".to_owned()));
    }

    #[test]
    fn spotify_client_id_defaults_to_none() {
        let cfg: Config = toml::from_str("").unwrap();
        assert!(cfg.spotify_client_id.is_none());
    }

    #[test]
    fn keys_from_the_terminal_app_are_ignored_not_rejected() {
        let cfg: Config = toml::from_str("big_lyrics = false\nromanize_lyrics = true").unwrap();
        assert!(cfg.romanize_lyrics);
    }
}
