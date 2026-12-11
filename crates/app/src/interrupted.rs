//! The downloads that were running when MDM ended without stopping them, saved beside the list
//! (`resume.json`) to go on at the next start. Android ends the app itself (the activity closed,
//! the app swiped away, the process killed). On every system MDM ends itself to start again when
//! its window's graphics device is lost (a driver reset or update: renderer.rs `start_again`,
//! #2278): the downloads aren't the window's, and the new copy carries them on.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What the list's downloads are doing now, as the app last shared it ([`share_running`]): the
/// ids of those running. Read by [`note_running`] when this copy ends to start again, from any
/// thread (wgpu's device-lost callback, a panic's hook).
static RUNNING: Mutex<Vec<u64>> = Mutex::new(Vec::new());

fn file() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("resume.json"))
}

/// The app's downloads running now (each frame, from `App::tick`). Kept in place: a frame whose
/// running downloads didn't change allocates nothing.
pub fn share_running(ids: impl Iterator<Item = u64>) {
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    running.clear();
    running.extend(ids);
}

/// This copy ends to start again (renderer.rs `start_again`): the downloads running now go on in
/// the next ([`take`]).
pub fn note_running() {
    let ids = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if ids.is_empty() {
        return;
    }
    // Written beside the window's thread (#1292, diskwatch.rs), which may be the caller: a disk
    // that holds the write holds the start again a moment at most, and those downloads stay
    // stopped then, as before.
    let (done, wait) = std::sync::mpsc::channel();
    let writer = std::thread::Builder::new()
        .name("resume-note".into())
        .spawn(move || {
            note(&ids);
            let _ = done.send(());
        });
    if writer.is_ok() && wait.recv_timeout(NOTE_WAIT).is_err() {
        tracing::warn!("the running downloads weren't noted in time: they stay stopped");
    }
}

/// How long a copy that ends to start again waits for [`note_running`]'s write.
const NOTE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Downloads `ids` go on at the next start (added to those already noted).
pub fn note(ids: &[u64]) {
    if let Some(path) = file() {
        note_in(&path, ids);
    }
}

fn note_in(path: &Path, ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    let mut all = read(path);
    for id in ids {
        if !all.contains(id) {
            all.push(*id);
        }
    }
    if let Ok(text) = serde_json::to_string(&all)
        && let Err(e) = std::fs::write(path, text)
    {
        tracing::warn!("{}: {e}", path.display());
    }
}

fn read(path: &Path) -> Vec<u64> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// [`note`]'s downloads, once: the file goes.
pub fn take() -> Vec<u64> {
    file().map(|path| take_in(&path)).unwrap_or_default()
}

fn take_in(path: &Path) -> Vec<u64> {
    let ids = read(path);
    let _ = std::fs::remove_file(path);
    ids
}

/// The queues running when Android ended the app (`resume-queues.json`), to run on at the next
/// start with their downloads: a queue the Scheduler started while MDM was closed goes on when
/// MDM's screen opens, which starts the app again in a new process (#2515).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn queues_file() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("resume-queues.json"))
}

/// Queues `names` run on at the next start ([`take_queues`]).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn note_queues(names: &[String]) {
    if let Some(path) = queues_file() {
        note_queues_in(&path, names);
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn note_queues_in(path: &Path, names: &[String]) {
    if names.is_empty() {
        return;
    }
    let mut all: Vec<String> = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    for name in names {
        if !all.contains(name) {
            all.push(name.clone());
        }
    }
    if let Ok(text) = serde_json::to_string(&all)
        && let Err(e) = std::fs::write(path, text)
    {
        tracing::warn!("{}: {e}", path.display());
    }
}

/// [`note_queues`]' queues, once: the file goes.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn take_queues() -> Vec<String> {
    queues_file()
        .map(|path| take_queues_in(&path))
        .unwrap_or_default()
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn take_queues_in(path: &Path) -> Vec<String> {
    let names = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let _ = std::fs::remove_file(path);
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noted_downloads_are_taken_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("resume.json");
        note_in(&path, &[3, 7]);
        note_in(&path, &[7, 9]);
        note_in(&path, &[]);
        assert_eq!(take_in(&path), vec![3, 7, 9]);
        assert!(!path.exists(), "taken once: the file goes");
        assert!(take_in(&path).is_empty());
    }

    #[test]
    fn noted_queues_are_taken_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("resume-queues.json");
        let names = |n: &[&str]| n.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        note_queues_in(&path, &names(&["night"]));
        note_queues_in(&path, &names(&["night", "music"]));
        note_queues_in(&path, &[]);
        assert_eq!(take_queues_in(&path), names(&["night", "music"]));
        assert!(!path.exists(), "taken once: the file goes");
        assert!(take_queues_in(&path).is_empty());
    }

    #[test]
    fn nothing_noted_when_nothing_runs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("resume.json");
        note_in(&path, &[]);
        assert!(!path.exists());
    }
}
