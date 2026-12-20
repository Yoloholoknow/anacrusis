//! The app's log file, `~/Library/Logs/anacrusis/anacrusis.log`.

use std::path::PathBuf;

/// A log this big is set aside at launch.
const ROTATE_AT: u64 = 5 * 1024 * 1024;

pub fn path() -> PathBuf {
    anacrusis_core::paths::log_file().with_file_name("anacrusis.log")
}

/// Best effort: the app runs without a log.
pub fn init() {
    let path = path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > ROTATE_AT) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    else {
        return;
    };
    // OAuth at info logs sign-in URLs; keep it quiet.
    let _ = env_logger::Builder::new()
        .parse_filters("info,librespot_oauth=warn,symphonia=warn")
        .target(env_logger::Target::Pipe(Box::new(file)))
        .try_init();
    std::panic::set_hook(Box::new(|panic| log::error!("panic: {panic}")));
}
