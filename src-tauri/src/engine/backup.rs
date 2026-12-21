//! The backup player: Spotify's own headless client, Soloist, run as a second
//! Connect device. librespot can be refused a track's audio key; when a track
//! fails here, playback is handed to that device.
//!
//! Soloist is downloaded from Spotify on request (its terms forbid shipping it)
//! and must carry Spotify's code signature. It needs the user's own API key,
//! which it stores itself, and one pairing from a Spotify app.

use crate::contract::{BackendError, BackupStatus, ErrorCode};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

pub const DEVICE_NAME: &str = "Anacrusis Player";
const URL: &str = "https://soloist-builds.spotifycdn.com/soloist_release_osx_arm64.tar.gz";
const TEAM_ID: &str = "2FNC3A47ZF";
/// Soloist builds stop working some months after release.
const EXIT_EXPIRED: i32 = 10;
const CACHE_MB: &str = "500";

type Reply<T> = Result<T, BackendError>;

fn failed(message: impl Into<String>) -> BackendError {
    BackendError::new(ErrorCode::Internal, message)
}

pub struct Backup {
    dir: PathBuf,
    child: Mutex<Option<Child>>,
    /// Why it last stopped, if it stopped on its own.
    problem: Mutex<Option<String>>,
    /// Where the running process writes its log, which says when its build expires.
    log: Mutex<Option<PathBuf>>,
}

/// Days left on a build, from the line Soloist prints at start.
const WARN_DAYS: u32 = 14;

fn days_left(log: &str) -> Option<u32> {
    let line = log.lines().find(|l| l.contains("client expires in"))?;
    let rest = line.split("client expires in").nth(1)?;
    rest.split_whitespace().next()?.parse().ok()
}

impl Backup {
    /// Everything lives under `dir`, which is private to the user.
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            child: Mutex::default(),
            problem: Mutex::default(),
            log: Mutex::default(),
        }
    }

    /// A heads-up while the build still works but is about to stop.
    pub fn expiry_warning(&self) -> Option<String> {
        let path = super::lock(&self.log).clone()?;
        let days = days_left(&std::fs::read_to_string(path).ok()?)?;
        (days <= WARN_DAYS).then(|| match days {
            0 => "This Soloist build expires today. Press Update below to get a new one.".into(),
            1 => "This Soloist build expires tomorrow. Press Update below to get a new one.".into(),
            n => format!(
                "This Soloist build expires in {n} days. Press Update below to get a new one."
            ),
        })
    }

    fn binary(&self) -> PathBuf {
        self.dir.join("bin/soloist")
    }

    fn data(&self) -> PathBuf {
        self.dir.join("data")
    }

    fn installed(&self) -> bool {
        self.binary().is_file()
    }

    fn has_key(&self) -> bool {
        self.data().join("credentials/api_key").is_file()
    }

    pub fn ready(&self) -> bool {
        self.installed() && self.has_key()
    }

    /// Whether the process is up, noting why if it quit.
    fn running(&self) -> bool {
        let mut child = super::lock(&self.child);
        let Some(process) = child.as_mut() else {
            return false;
        };
        let Ok(Some(status)) = process.try_wait() else {
            return true;
        };
        *child = None;
        *super::lock(&self.problem) = Some(match status.code() {
            Some(EXIT_EXPIRED) => "This Soloist build has expired. Download it again.".into(),
            _ => format!("Soloist stopped ({status}). See soloist.log in Anacrusis's logs folder."),
        });
        false
    }

    pub fn status(&self) -> BackupStatus {
        let running = self.running();
        BackupStatus {
            installed: self.installed(),
            has_key: self.has_key(),
            running,
            // Only the Web API's device list knows; the engine fills it in.
            paired: false,
            message: super::lock(&self.problem)
                .clone()
                .or_else(|| running.then(|| self.expiry_warning()).flatten()),
        }
    }

    /// Downloads the current build, checks Spotify signed it, and puts it in
    /// place. Blocking.
    pub fn install(&self) -> Reply<()> {
        self.stop();
        private_dir(&self.dir)?;
        let staging = self.dir.join("download");
        let _ = std::fs::remove_dir_all(&staging);
        private_dir(&staging)?;
        let result = self.install_from(&staging);
        let _ = std::fs::remove_dir_all(&staging);
        result
    }

    fn install_from(&self, staging: &Path) -> Reply<()> {
        let archive = staging.join("soloist.tar.gz");
        output(
            Command::new("/usr/bin/curl")
                .args(["-fsSL", "--proto", "=https", "--max-time", "180", "-o"])
                .arg(&archive)
                .arg(URL),
            "download Soloist",
        )?;
        // Only the one file is taken out of the archive.
        output(
            Command::new("/usr/bin/tar")
                .arg("-xzf")
                .arg(&archive)
                .arg("-C")
                .arg(staging)
                .arg("soloist"),
            "unpack Soloist",
        )?;
        let fresh = staging.join("soloist");
        verify(&fresh)?;
        let bin = self.dir.join("bin");
        private_dir(&bin)?;
        std::fs::rename(&fresh, self.binary())
            .map_err(|e| failed(format!("Could not install Soloist: {e}")))?;
        *super::lock(&self.problem) = None;
        Ok(())
    }

    /// Has Soloist store the API key, given on its standard input so it is
    /// never visible in the process list. Blocking.
    pub fn set_key(&self, key: &str) -> Reply<()> {
        let key = key.trim();
        if key.is_empty() || key.len() > 4096 || key.contains(char::is_whitespace) {
            return Err(failed("An API key is one word without spaces"));
        }
        if !self.installed() {
            return Err(failed("Download Soloist first"));
        }
        self.stop();
        private_dir(&self.data())?;
        let mut child = Command::new(self.binary())
            .arg("setup-api-key")
            .arg("-D")
            .arg(self.data())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| failed(format!("Could not run Soloist: {e}")))?;
        let written = child.stdin.take().map(|mut stdin| writeln!(stdin, "{key}"));
        let status = child
            .wait()
            .map_err(|e| failed(format!("Could not run Soloist: {e}")))?;
        if !status.success() || !matches!(written, Some(Ok(()))) {
            return Err(failed("Soloist did not accept the key"));
        }
        *super::lock(&self.problem) = None;
        Ok(())
    }

    /// Starts the device if it is not already up.
    pub fn start(&self, volume: u8, log: &Path) -> Reply<()> {
        if !self.ready() {
            return Err(failed("The backup player is not set up yet"));
        }
        if self.running() {
            return Ok(());
        }
        // One left behind by a crash would hold the data folder's lock.
        let _ = Command::new("/usr/bin/pkill")
            .arg("-f")
            .arg(self.binary())
            .status();
        let cache = self.dir.join("cache");
        private_dir(&cache)?;
        let out = std::fs::File::create(log).map_err(|e| failed(format!("No log file: {e}")))?;
        let errors = out
            .try_clone()
            .map_err(|e| failed(format!("No log file: {e}")))?;
        let child = Command::new(self.binary())
            .args(["-n", DEVICE_NAME, "-z", CACHE_MB, "-i"])
            .arg(volume.min(100).to_string())
            .arg("-D")
            .arg(self.data())
            .arg("-C")
            .arg(cache)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(errors)
            .spawn()
            .map_err(|e| failed(format!("Could not start Soloist: {e}")))?;
        *super::lock(&self.child) = Some(child);
        *super::lock(&self.log) = Some(log.to_path_buf());
        *super::lock(&self.problem) = None;
        Ok(())
    }

    pub fn stop(&self) {
        if let Some(mut child) = super::lock(&self.child).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Deletes the player with its key and pairing.
    pub fn remove(&self) -> Reply<()> {
        self.stop();
        *super::lock(&self.problem) = None;
        match std::fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(failed(format!("Could not remove it: {e}")))
            }
            _ => Ok(()),
        }
    }
}

impl Drop for Backup {
    fn drop(&mut self) {
        self.stop();
    }
}

fn private_dir(dir: &Path) -> Reply<()> {
    anacrusis_core::paths::ensure_private_dir(dir)
        .map_err(|e| failed(format!("Could not create {}: {e}", dir.display())))
}

/// Runs a system tool, returning what it said on standard error.
fn output(command: &mut Command, what: &str) -> Reply<String> {
    let done = command
        .output()
        .map_err(|e| failed(format!("Could not {what}: {e}")))?;
    let said = String::from_utf8_lossy(&done.stderr).into_owned();
    if done.status.success() {
        Ok(said)
    } else {
        Err(failed(format!("Could not {what}: {}", said.trim())))
    }
}

/// An intact signature from Spotify's developer team, or nothing runs.
fn verify(binary: &Path) -> Reply<()> {
    let requirement =
        format!("=anchor apple generic and certificate leaf[subject.OU] = \"{TEAM_ID}\"");
    output(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "-R"])
            .arg(requirement)
            .arg(binary),
        "verify Spotify's signature",
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A backup folder whose "Soloist" is a shell script.
    fn fake(name: &str, script: &str) -> Backup {
        let dir = std::env::temp_dir().join(format!(
            "anacrusis-test-backup-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let binary = dir.join("bin/soloist");
        std::fs::write(&binary, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
        Backup::new(dir)
    }

    const STORES_KEY: &str = r#"mkdir -p "$3/credentials" && cat > "$3/credentials/api_key""#;

    #[test]
    fn the_key_goes_in_on_standard_input_and_makes_it_ready() {
        let backup = fake("key", STORES_KEY);
        assert!(!backup.ready());
        assert!(backup.set_key("two words").is_err());
        backup.set_key("  abc123\n").unwrap();
        assert!(backup.ready());
        assert_eq!(
            std::fs::read_to_string(backup.data().join("credentials/api_key")).unwrap(),
            "abc123\n"
        );
        backup.remove().unwrap();
        assert!(!backup.status().installed);
    }

    #[test]
    fn an_expired_build_says_so() {
        let backup = fake("expired", "exit 10");
        std::fs::create_dir_all(backup.data().join("credentials")).unwrap();
        std::fs::write(backup.data().join("credentials/api_key"), "k").unwrap();
        backup.start(50, &backup.dir.join("log")).unwrap();
        for _ in 0..100 {
            if !backup.status().running {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let status = backup.status();
        assert!(!status.running);
        assert!(status.message.unwrap().contains("expired"));
        let _ = backup.remove();
    }

    #[test]
    fn days_left_reads_the_start_up_line() {
        let log = "soloist 2.0.0.40 build 1\n2026-12-20 22:59:41.422: client expires in 87 days\n";
        assert_eq!(days_left(log), Some(87));
        assert_eq!(days_left("nothing here"), None);
    }

    #[test]
    fn a_build_close_to_expiry_warns_while_running() {
        let backup = fake("warn", "echo 'client expires in 3 days'; sleep 30");
        std::fs::create_dir_all(backup.data().join("credentials")).unwrap();
        std::fs::write(backup.data().join("credentials/api_key"), "k").unwrap();
        let log = backup.dir.join("log");
        backup.start(50, &log).unwrap();
        for _ in 0..100 {
            if backup.expiry_warning().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let status = backup.status();
        assert!(status.running);
        assert!(status.message.unwrap().contains("3 days"));
        let _ = backup.remove();
    }

    #[test]
    fn an_unsigned_binary_is_refused() {
        let backup = fake("unsigned", "exit 0");
        assert!(verify(&backup.binary()).is_err());
        let _ = backup.remove();
    }
}
