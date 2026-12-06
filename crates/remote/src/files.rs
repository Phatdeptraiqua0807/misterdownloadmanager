//! Files handed over by a paired MDM (#2141): what it sends instead of an address this MDM's
//! edition doesn't download, or a download it finished. Started with the file's name, size and
//! SHA-256 (`POST /api/file`); sent piece by piece, each at the length held so far (`PUT
//! /api/file/<id>?at=`), so a handover cut off goes on from there, after a restart too; then
//! checked (`POST /api/file/<id>/done`): the whole file's SHA-256 must be the one announced.
//!
//! The file is written next to where it ends up (the folder the app names for it: its
//! category's), as `<name>.mdmpart`, and only renamed into place once checked, under a name of
//! its own: it never replaces a file. A handover's record (`remote/incoming/<id>.json`) says
//! which file is its; a record left a week is removed with its file.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use sha2::Digest;

/// The suffix of a file being handed over.
pub const PART: &str = ".mdmpart";
/// How long a handover left halfway is kept.
const KEPT_DAYS: i64 = 7;

/// One handover.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    /// The device sending it (only it may go on with it).
    pub device: String,
    /// The file's name, made safe ([`mdm_engine::naming::sanitize`]).
    pub name: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
    /// The file being written (`<folder>/<name>.mdmpart`).
    pub part: PathBuf,
    /// When it started, Unix seconds.
    pub started: i64,
    /// The address the sender downloaded it from, for its Mark of the Web.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// The handovers going on, each behind a lock of its own (a piece written, a file checked).
#[derive(Default)]
pub struct Files {
    dir: Option<PathBuf>,
    open: Mutex<HashMap<String, Arc<Mutex<Record>>>>,
    /// When the records were last swept (Unix seconds).
    swept: std::sync::atomic::AtomicI64,
}

/// How often the records left are swept while handovers come.
const SWEEP_EVERY: i64 = 3600;

/// A handover's id: the same for the same file from the same device, so one sent again after a
/// restart (either side's) goes on where it stopped.
pub fn id_of(device: &str, sha256: &str, size: u64) -> String {
    let h = sha2::Sha256::digest(format!("{device}\n{sha256}\n{size}").as_bytes());
    hex::encode(&h[..16])
}

/// Whether `id` is one [`id_of`] makes (it names a file in `incoming/`).
pub fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Files {
    /// The handovers kept in `dir` (`remote/incoming/`); those left a week are removed.
    pub fn load(dir: Option<PathBuf>) -> Files {
        let files = Files {
            dir,
            open: Mutex::default(),
            swept: std::sync::atomic::AtomicI64::new(0),
        };
        files.sweep();
        files
    }

    /// Remove the handovers left a week, with their part files: at the start, then at most once
    /// an hour as handovers come.
    pub fn sweep(&self) {
        use std::sync::atomic::Ordering;
        let now = crate::devices::now();
        if now - self.swept.load(Ordering::Relaxed) < SWEEP_EVERY {
            return;
        }
        self.swept.store(now, Ordering::Relaxed);
        if let Some(d) = &self.dir
            && let Ok(entries) = std::fs::read_dir(d)
        {
            for e in entries.flatten() {
                let path = e.path();
                let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !valid_id(id) || path.extension().is_none_or(|x| x != "json") {
                    continue;
                }
                let rec: Option<Record> = std::fs::read(&path)
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok());
                let old = rec
                    .as_ref()
                    .is_none_or(|r| crate::devices::now() - r.started > KEPT_DAYS * 86_400);
                if old {
                    self.open.lock().unwrap().remove(id);
                    if let Some(r) = rec
                        && is_part(&r.part)
                    {
                        let _ = std::fs::remove_file(&r.part);
                    }
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }

    /// The handovers `device` has going on.
    pub fn open_for(&self, device: &str) -> usize {
        self.open
            .lock()
            .unwrap()
            .values()
            .filter(|r| r.lock().unwrap().device == device)
            .count()
    }

    fn record_path(&self, id: &str) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join(format!("{id}.json")))
    }

    fn save(&self, id: &str, rec: &Record) {
        if let Some(path) = self.record_path(id)
            && let Ok(json) = serde_json::to_vec(rec)
        {
            if let Some(d) = path.parent() {
                let _ = mdm_ipc::private_dir(d);
            }
            let _ = mdm_ipc::private_write(&path, &json);
        }
    }

    /// The handover `id` of `device`, from memory or its record.
    pub fn get(&self, id: &str, device: &str) -> Option<Arc<Mutex<Record>>> {
        if !valid_id(id) {
            return None;
        }
        let mut open = self.open.lock().unwrap();
        if let Some(r) = open.get(id).cloned() {
            let (mine, there) = {
                let r = r.lock().unwrap();
                (r.device == device, r.part.is_file())
            };
            // Its part file was removed meanwhile: the handover starts again.
            if mine && !there {
                open.remove(id);
                drop(open);
                self.end(id);
                return None;
            }
            return mine.then_some(r);
        }
        let rec: Record = std::fs::read(self.record_path(id)?)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())?;
        if rec.device != device || !is_part(&rec.part) || !rec.part.is_absolute() {
            return None;
        }
        if !rec.part.is_file() {
            drop(open);
            self.end(id);
            return None;
        }
        let rec = Arc::new(Mutex::new(rec));
        open.insert(id.to_owned(), rec.clone());
        Some(rec)
    }

    /// Start (or go on with) the handover of `name` into `folder`: its id and the bytes held.
    pub fn start(
        &self,
        device: &str,
        name: &str,
        size: u64,
        sha256: &str,
        folder: &Path,
    ) -> std::io::Result<(String, u64)> {
        self.start_from(device, name, size, sha256, folder, None)
    }

    /// [`Files::start`], for a file the sender downloaded from `url`.
    pub fn start_from(
        &self,
        device: &str,
        name: &str,
        size: u64,
        sha256: &str,
        folder: &Path,
        url: Option<String>,
    ) -> std::io::Result<(String, u64)> {
        let id = id_of(device, sha256, size);
        if let Some(rec) = self.get(&id, device) {
            let len = std::fs::metadata(&rec.lock().unwrap().part).map_or(0, |m| m.len());
            return Ok((id, len.min(size)));
        }
        // Only into the folder the app named (never a relative one, which would be the
        // program's own working folder).
        if !folder.is_absolute() {
            return Err(std::io::Error::other("no folder for it"));
        }
        let name = mdm_engine::naming::sanitize(name);
        std::fs::create_dir_all(folder)?;
        // A part file of its own: never one already there (another handover's, a user's).
        let mut n = 0;
        let part = loop {
            let stem = if n == 0 {
                format!("{name}{PART}")
            } else {
                format!("{name}.{n}{PART}")
            };
            let path = folder.join(stem);
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => break path,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => n += 1,
                Err(e) => return Err(e),
            }
        };
        let rec = Record {
            device: device.to_owned(),
            name,
            size,
            sha256: sha256.to_owned(),
            part,
            started: crate::devices::now(),
            url,
        };
        self.save(&id, &rec);
        self.open
            .lock()
            .unwrap()
            .insert(id.clone(), Arc::new(Mutex::new(rec)));
        Ok((id, 0))
    }

    /// The handover `id` is over (placed, or given up): its record goes.
    pub fn end(&self, id: &str) {
        self.open.lock().unwrap().remove(id);
        if let Some(p) = self.record_path(id) {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// A file a handover writes (its name ends in [`PART`]): the only kind it removes.
fn is_part(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(PART))
}

/// What a piece's write found.
#[derive(Debug, PartialEq, Eq)]
pub enum Wrote {
    /// The bytes held now.
    At(u64),
    /// The piece isn't at the length held (this one): sent twice, or one lost.
    Elsewhere(u64),
    /// More than the size announced.
    TooLong,
}

/// Write `bytes` at `at` in `rec`'s file, when that is the length it holds.
pub fn write(rec: &Record, at: u64, bytes: &[u8]) -> std::io::Result<Wrote> {
    let mut f = std::fs::OpenOptions::new().append(true).open(&rec.part)?;
    let len = f.metadata()?.len();
    if len != at {
        return Ok(Wrote::Elsewhere(len));
    }
    if at + bytes.len() as u64 > rec.size {
        return Ok(Wrote::TooLong);
    }
    f.write_all(bytes)?;
    Ok(Wrote::At(at + bytes.len() as u64))
}

/// What checking a handover found.
#[derive(Debug, PartialEq, Eq)]
pub enum Checked {
    /// Placed at this path.
    Placed(PathBuf),
    /// Not all there yet: the bytes held.
    Short(u64),
    /// Its SHA-256 isn't the one announced: its file is removed (send it again).
    Damaged,
}

/// Check `rec`'s file, `mark` it (the Mark of the Web, before it is renamed: a rename keeps
/// it) and move it into place under a name of its own in its folder.
pub fn finish(rec: &Record, mark: &dyn Fn(&Path)) -> std::io::Result<Checked> {
    use std::io::Read;
    let len = std::fs::metadata(&rec.part)?.len();
    if len != rec.size {
        return Ok(Checked::Short(len));
    }
    let mut f = std::fs::File::open(&rec.part)?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    drop(f);
    if hex::encode(h.finalize()) != rec.sha256 {
        if is_part(&rec.part) {
            let _ = std::fs::remove_file(&rec.part);
        }
        return Ok(Checked::Damaged);
    }
    mark(&rec.part);
    let folder = rec.part.parent().unwrap_or(Path::new("."));
    // Its own name: an empty file made for it (never one already there), then replaced by the
    // checked file.
    let mut tries = 0;
    let dest = loop {
        let path = mdm_engine::naming::unique_path(folder, &rec.name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => break path,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 100 => tries += 1,
            Err(e) => return Err(e),
        }
    };
    if let Err(e) = std::fs::rename(&rec.part, &dest) {
        let _ = std::fs::remove_file(&dest);
        return Err(e);
    }
    Ok(Checked::Placed(dest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(b: &[u8]) -> String {
        hex::encode(sha2::Sha256::digest(b))
    }

    #[test]
    fn a_file_goes_on_where_it_stopped_and_is_checked() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Video");
        let body = b"0123456789abcdef".repeat(10);
        let files = Files::load(Some(dir.path().join("incoming")));
        let (id, at) = files
            .start(
                "dev",
                "../clip.mp4",
                body.len() as u64,
                &sha(&body),
                &folder,
            )
            .unwrap();
        assert_eq!(at, 0);
        let rec = files.get(&id, "dev").unwrap();
        assert!(files.get(&id, "other").is_none(), "another device's");
        let r = rec.lock().unwrap().clone();
        assert_eq!(r.name, ".._clip.mp4", "a plain name");
        assert_eq!(write(&r, 0, &body[..50]).unwrap(), Wrote::At(50));
        assert_eq!(write(&r, 10, &body[..5]).unwrap(), Wrote::Elsewhere(50));
        // A restart: the record is read back, the handover goes on from 50.
        drop(files);
        let files = Files::load(Some(dir.path().join("incoming")));
        let (again, at) = files
            .start("dev", "clip.mp4", body.len() as u64, &sha(&body), &folder)
            .unwrap();
        assert_eq!((again.as_str(), at), (id.as_str(), 50));
        let r = files.get(&id, "dev").unwrap().lock().unwrap().clone();
        assert_eq!(finish(&r, &|_| {}).unwrap(), Checked::Short(50));
        assert_eq!(write(&r, 50, &body[50..]).unwrap(), Wrote::At(160));
        assert_eq!(write(&r, 160, b"x").unwrap(), Wrote::TooLong);
        // A file of that name is there already: kept, the new one numbered.
        std::fs::write(folder.join(".._clip.mp4"), b"mine").unwrap();
        let Checked::Placed(dest) = finish(&r, &|_| {}).unwrap() else {
            panic!("not placed")
        };
        assert_ne!(dest, folder.join(".._clip.mp4"));
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert_eq!(std::fs::read(folder.join(".._clip.mp4")).unwrap(), b"mine");
        files.end(&id);
        assert!(!r.part.exists());
    }

    #[test]
    fn a_damaged_file_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::load(None);
        let (id, _) = files
            .start("dev", "a.bin", 3, &sha(b"abc"), dir.path())
            .unwrap();
        let r = files.get(&id, "dev").unwrap().lock().unwrap().clone();
        write(&r, 0, b"abd").unwrap();
        assert_eq!(finish(&r, &|_| {}).unwrap(), Checked::Damaged);
        assert!(!r.part.exists());
    }
}
