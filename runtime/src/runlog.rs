//! `<program>.log` (such as `z-rust.log`): the launcher's steps, what was started
//! and any crash, for a player to send. Each line is written at once, so the log
//! still says how far the launcher got when SDL or a driver kills the program
//! without a panic. Named after the program, so two ports in one folder keep
//! their own logs.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// `<program>.log`.
pub fn file_name() -> String {
    format!("{}.log", crate::host::launcher::program_name())
}

/// The run before's log, `<program>-previous.log`, so starting again doesn't lose the one to send.
pub fn previous_file_name() -> String {
    format!("{}-previous.log", crate::host::launcher::program_name())
}

static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);
static PATH: OnceLock<PathBuf> = OnceLock::new();

fn open_in(folder: PathBuf) -> Option<(PathBuf, std::fs::File)> {
    let path = folder.join(file_name());
    if path.is_file() {
        let _ = std::fs::rename(&path, folder.join(previous_file_name()));
    }
    std::fs::File::create(&path).ok().map(|file| (path, file))
}

/// Starts the log beside the program, as the settings are, else in `fallback`.
pub fn start(title: &str, version: &str, fallback: impl FnOnce() -> Option<PathBuf>) {
    let opened = crate::host::launcher::files_folder().and_then(open_in).or_else(|| fallback().and_then(open_in));
    if let Some((path, file)) = opened {
        // A crash report goes to this log too: its handler can't open files.
        if let Ok(crash) = std::fs::OpenOptions::new().append(true).open(&path) {
            crate::sys::crash_log(crash);
        }
        let _ = PATH.set(path);
        *LOG.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(file);
    }
    line(&format!("{title} {version}, on {} {}", std::env::consts::OS, std::env::consts::ARCH));
}

/// Adds a line. Never waits, so the panic hook can use it.
pub fn line(text: &str) {
    if let Ok(mut log) = LOG.try_lock() {
        if let Some(file) = log.as_mut() {
            let _ = file.write_all(format!("{text}\n").as_bytes());
        }
    }
}

/// Prints a line and adds it to the log too, for what a player's log should tell, such as why
/// the game ended.
pub fn say(text: &str) {
    println!("{text}");
    line(text);
}

/// For tests: the log goes to this file from now on.
#[cfg(test)]
pub fn start_at(path: &std::path::Path) {
    *LOG.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = std::fs::File::create(path).ok();
}

pub fn path() -> Option<PathBuf> {
    PATH.get().cloned()
}

/// A scripted or headless run must never wait on a message box.
pub fn automated() -> bool {
    std::env::var("RECOMP_SCRIPT").is_ok_and(|script| !script.trim().is_empty()) || std::env::var_os("RECOMP_HEADLESS").is_some()
}
