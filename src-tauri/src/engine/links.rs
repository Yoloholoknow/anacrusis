//! Pages and files the window hands to macOS. Web links are limited to the
//! sites Anacrusis names itself, so nothing else on screen can open one.

use super::Engine;
use crate::contract::{BackendError, ErrorCode};
use std::process::Command;

const HOSTS: [&str; 8] = [
    "developer.spotify.com",
    "spicylyrics.org",
    "lrclib.net",
    "unison.betterlyrics.org",
    "github.com",
    "music.youtube.com",
    "music.163.com",
    "www.kugou.com",
];

fn allowed(url: &str) -> bool {
    url.strip_prefix("https://")
        .is_some_and(|rest| HOSTS.contains(&rest.split('/').next().unwrap_or_default()))
}

fn open(args: &[&std::ffi::OsStr]) -> bool {
    Command::new("/usr/bin/open")
        .args(args)
        .status()
        .is_ok_and(|status| status.success())
}

fn handed_off(done: bool, what: &str) -> Result<(), BackendError> {
    done.then_some(())
        .ok_or_else(|| BackendError::new(ErrorCode::Internal, format!("Could not {what}")))
}

impl Engine {
    /// Opens one of those sites in the default browser.
    pub fn open_link(&self, url: &str) -> Result<(), BackendError> {
        handed_off(allowed(url) && open(&[url.as_ref()]), "open that page")
    }

    /// Selects config.toml in Finder.
    pub fn show_config(&self) -> Result<(), BackendError> {
        let shown = open(&["-R".as_ref(), self.config_file.as_os_str()]);
        handed_off(shown, "show the configuration file")
    }
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn only_https_pages_on_the_named_sites_open() {
        assert!(allowed("https://developer.spotify.com/dashboard"));
        assert!(allowed("https://lrclib.net"));
        for url in [
            "http://lrclib.net",
            "file:///etc/passwd",
            "https://lrclib.net.example.com",
            "https://lrclib.net@example.com/",
            "https://example.com/https://lrclib.net",
            "-a Calculator",
        ] {
            assert!(!allowed(url), "{url}");
        }
    }
}
