//! Anacrusis began inside spot-tui and shared its folders. On the first launch
//! under its own name it copies the settings and logins across, leaving the
//! originals for spot-tui. Caches rebuild themselves and are not copied.

use crate::paths::{self, ensure_private_dir, write_private};
use directories::ProjectDirs;
use std::path::Path;

const CACHE_FILES: [&str; 4] = [
    "librespot/credentials.json",
    "spotify_token.json",
    "pinned_playlists.json",
    "pinned_tracks.json",
];
/// `config.toml` goes last: its presence says the copy finished.
const CONFIG_FILES: [&str; 2] = ["app-settings.json", "config.toml"];

pub fn from_spot_tui() {
    let (Some(old), Some(new)) = (
        ProjectDirs::from("", "", "spot-tui"),
        ProjectDirs::from("", "", paths::APP),
    ) else {
        return;
    };
    if let Err(e) = copy_once(
        (old.config_dir(), old.cache_dir()),
        (new.config_dir(), new.cache_dir()),
    ) {
        log::warn!("could not bring spot-tui's settings across: {e}");
    }
}

/// Each pair is (settings folder, cache folder).
fn copy_once(old: (&Path, &Path), new: (&Path, &Path)) -> std::io::Result<()> {
    if new.0.join("config.toml").exists() || !old.0.join("config.toml").exists() {
        return Ok(());
    }
    let files = CACHE_FILES
        .iter()
        .map(|name| (old.1.join(name), new.1.join(name)))
        .chain(
            CONFIG_FILES
                .iter()
                .map(|name| (old.0.join(name), new.0.join(name))),
        );
    for (from, to) in files {
        let contents = match std::fs::read(&from) {
            Ok(contents) => contents,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if let Some(dir) = to.parent() {
            ensure_private_dir(dir)?;
        }
        // These hold logins and keys: owner-only, like the originals.
        write_private(&to, &contents)?;
    }
    ensure_private_dir(new.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_logins_are_copied_once_and_the_originals_stay() {
        let root =
            std::env::temp_dir().join(format!("anacrusis-test-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = ["old-config", "old-cache", "new-config", "new-cache"].map(|d| root.join(d));
        let [old_config, old_cache, new_config, new_cache] = &dirs;
        std::fs::create_dir_all(old_config).unwrap();
        std::fs::create_dir_all(old_cache.join("librespot")).unwrap();
        std::fs::write(old_config.join("config.toml"), "a").unwrap();
        std::fs::write(old_cache.join("librespot/credentials.json"), "login").unwrap();

        let run = || copy_once((old_config, old_cache), (new_config, new_cache)).unwrap();
        run();
        let copied = new_cache.join("librespot/credentials.json");
        assert_eq!(std::fs::read_to_string(&copied).unwrap(), "login");
        assert_eq!(
            std::fs::read_to_string(new_config.join("config.toml")).unwrap(),
            "a"
        );
        assert!(old_config.join("config.toml").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&copied).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        // A later launch never overwrites what Anacrusis has since written.
        std::fs::write(&copied, "newer").unwrap();
        run();
        assert_eq!(std::fs::read_to_string(&copied).unwrap(), "newer");
        std::fs::remove_dir_all(root).unwrap();
    }
}
