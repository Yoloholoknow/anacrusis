//! The app's own settings file. Pins live in `anacrusis_core::pins` (shared with the
//! terminal app) and are not stored here.

use crate::contract::{LastView, ViewName};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Stored {
    pub volume: u8,
    pub last_view: LastView,
    /// `None` until toggled in the app: config.toml's `romanize_lyrics` applies.
    pub romanize: Option<bool>,
    pub lyrics_offsets: BTreeMap<String, i64>,
    /// Spotify mixes played here or elsewhere, latest first.
    pub mixes: Vec<String>,
    /// Play quiet and loud songs at a similar volume.
    pub levelling: bool,
    /// Play through Soloist (lossless) whenever it is set up.
    pub lossless: bool,
}

impl Default for Stored {
    fn default() -> Self {
        Self {
            volume: 100,
            last_view: LastView {
                view: ViewName::Home,
                uri: None,
            },
            romanize: None,
            lyrics_offsets: BTreeMap::new(),
            mixes: Vec::new(),
            levelling: false,
            lossless: true,
        }
    }
}

/// Next to config.toml: unlike the cache directory, it is never purged.
pub fn path() -> PathBuf {
    anacrusis_core::paths::config_file()
        .and_then(|p| p.parent().map(|d| d.join("app-settings.json")))
        .unwrap_or_else(|| anacrusis_core::paths::cache_dir().join("app-settings.json"))
}

/// A missing file is the defaults; a corrupt one too, after being set aside.
pub fn load(path: &Path) -> Stored {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Stored::default();
    };
    match serde_json::from_str::<Stored>(&raw) {
        Ok(mut stored) => {
            stored.volume = stored.volume.min(100);
            stored
        }
        Err(e) => {
            log::warn!("settings file is corrupt, starting from defaults: {e}");
            let _ = std::fs::rename(path, path.with_extension("json.bad"));
            Stored::default()
        }
    }
}

/// Writes a temporary file and renames it over the old one, so a crash never
/// leaves half a file.
pub fn save(path: &Path, stored: &Stored) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(stored)?)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "anacrusis-test-store-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_round_trip_and_leave_no_temporary_file() {
        let d = dir("round");
        let file = d.join("sub/app-settings.json");
        let mut stored = Stored {
            volume: 35,
            romanize: Some(true),
            ..Stored::default()
        };
        stored.last_view = LastView {
            view: ViewName::Album,
            uri: Some("spotify:album:x".into()),
        };
        stored.lyrics_offsets.insert("spotify:track:t".into(), -300);
        save(&file, &stored).unwrap();
        assert_eq!(load(&file), stored);
        assert_eq!(
            std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
            1
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_missing_file_is_the_defaults() {
        assert_eq!(load(Path::new("/nonexistent/x.json")), Stored::default());
    }

    #[test]
    fn a_corrupt_file_is_set_aside_and_the_defaults_used() {
        let d = dir("corrupt");
        let file = d.join("app-settings.json");
        std::fs::write(&file, "{\"volume\": 3").unwrap();
        assert_eq!(load(&file), Stored::default());
        assert!(d.join("app-settings.json.bad").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_partial_or_out_of_range_file_is_repaired() {
        let d = dir("partial");
        let file = d.join("app-settings.json");
        std::fs::write(&file, "{\"volume\": 250}").unwrap();
        let stored = load(&file);
        assert_eq!(stored.volume, 100);
        assert_eq!(stored.last_view.view, ViewName::Home);
        let _ = std::fs::remove_dir_all(d);
    }
}
