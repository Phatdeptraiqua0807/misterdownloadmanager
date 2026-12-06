//! "Saved somewhere else" (#2544): when MDM couldn't write where it wanted and found another
//! place that works (mdm_ipc::writable), it says so calmly, once, with the place, Open folder,
//! and for a download, what to do next time. Not an error: everything goes on.

use std::path::{Path, PathBuf};

use crate::dialogs::{Offer, Outcome};
use crate::i18n::{fmt, t};

/// What went somewhere else.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// The helpers (yt-dlp, ffmpeg...), at a start.
    Helpers,
    /// A portable copy's list and settings, at a start: its `data` folder is read-only.
    Portable,
    /// A download: its id and category (whose folder "Use this folder from now on" sets).
    Download {
        id: u64,
        category: crate::model::Category,
    },
}

/// What a button of the notice does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Ok,
    OpenFolder,
    UseFromNow,
    Change,
}

impl Act {
    fn label(self) -> &'static str {
        match self {
            Act::Ok => crate::i18n::mark("OK"),
            Act::OpenFolder => crate::i18n::mark("Open folder"),
            // i18n: button in the window that says a download went to another folder because its own can't be written: that folder becomes its category's folder
            Act::UseFromNow => crate::i18n::mark("Use this folder from now on"),
            // i18n: button in the window that says a download went to another folder because its own can't be written: pick another folder for it; the ... means it opens a window: keep it
            Act::Change => crate::i18n::mark("Change..."),
        }
    }
}

/// What the app does when the notice closes with a choice.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// The download's category saves into `dir` from now on.
    UseFromNow {
        category: crate::model::Category,
        dir: PathBuf,
    },
    /// The download is moved to a folder the user picks (the list's Move to folder).
    Change { id: u64 },
}

/// The notice.
pub struct Notice {
    kind: Kind,
    place: PathBuf,
    acts: Vec<Act>,
    choice: Offer,
}

fn shown(p: &Path) -> String {
    crate::i18n::ltr(&crate::dialogs::display_path(p))
}

impl Notice {
    /// The helpers went to `place`: `original` can't be written.
    pub fn helpers(original: &Path, place: &Path) -> Self {
        let text = fmt(
            // i18n: a start's notice: MDM's helpers' folder can't be written, so its helper programs are kept in another folder; nothing is wrong otherwise; {folder} and {place} = folders' paths
            t(
                "MDM can't write to its helpers' folder ({folder}), so it keeps yt-dlp, ffmpeg and its other helpers in {place} instead. Everything works as before, and MDM goes back to its own folder once it can write there again.",
            ),
            &[("folder", &shown(original)), ("place", &shown(place))],
        );
        Notice::new(
            Kind::Helpers,
            // i18n: title of the window that says MDM keeps its helper programs in another folder than its own
            crate::i18n::mark("Helpers' folder"),
            text,
            place,
            vec![Act::Ok, Act::OpenFolder],
        )
    }

    /// A portable copy's data went to `place`: its `data` folder (`original`) is read-only.
    pub fn portable(original: &Path, place: &Path) -> Self {
        let text = fmt(
            // i18n: a start's notice in a portable copy (one that keeps its list and settings in a "data" folder next to it): that folder can't be written (a write-protected USB stick, or a folder such as Program Files); {folder} and {place} = folders' paths
            t(
                "This portable copy can't write to its data folder ({folder}): the drive may be write-protected, or the folder is one only administrators can change, such as Program Files. MDM keeps its list and settings in {place} for now. To keep them next to MDM, move it to a folder you can write to, or turn off the drive's write protection.",
            ),
            &[("folder", &shown(original)), ("place", &shown(place))],
        );
        Notice::new(
            Kind::Portable,
            // i18n: title of the window that says a portable copy can't write to its own data folder
            crate::i18n::mark("Portable copy"),
            text,
            place,
            vec![Act::Ok, Act::OpenFolder],
        )
    }

    /// Download `id` (`name`) went to `place`: its folder (`original`) can't be written.
    pub fn download(
        id: u64,
        name: &str,
        category: crate::model::Category,
        original: &Path,
        place: &Path,
    ) -> Self {
        let text = fmt(
            // i18n: a notice when a download's folder can't be written (no permission, a read-only drive): the download goes on in another folder; {name} = the file's name, {folder} and {place} = folders' paths
            t("MDM can't save into {folder}, so {name} is downloading to {place} instead."),
            &[
                ("name", &crate::i18n::isolate(name)),
                ("folder", &shown(original)),
                ("place", &shown(place)),
            ],
        );
        Notice::new(
            Kind::Download { id, category },
            // i18n: title of the window that says a download went to another folder than its own
            crate::i18n::mark("Saved to another folder"),
            text,
            place,
            vec![Act::Ok, Act::UseFromNow, Act::Change, Act::OpenFolder],
        )
    }

    fn new(kind: Kind, title: &'static str, text: String, place: &Path, acts: Vec<Act>) -> Self {
        let id = match &kind {
            Kind::Helpers => "moved-helpers".to_owned(),
            Kind::Portable => "moved-portable".to_owned(),
            Kind::Download { id, .. } => format!("moved-download-{id}"),
        };
        Notice {
            choice: Offer {
                id,
                title,
                text,
                buttons: acts.iter().map(|a| a.label()).collect(),
                dont_show: None,
            },
            kind,
            place: place.to_owned(),
            acts,
        }
    }

    /// `Done`: closed, with what to do (if anything); Open folder leaves it open.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Option<Answer>> {
        match self.choice.show(ctx) {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => Outcome::Done(None),
            Outcome::Done(k) => match self.acts.get(k).copied().unwrap_or(Act::Ok) {
                Act::Ok => Outcome::Done(None),
                Act::OpenFolder => {
                    crate::launch::open_folder(self.place.clone());
                    Outcome::Open
                }
                Act::UseFromNow => match &self.kind {
                    Kind::Download { category, .. } => Outcome::Done(Some(Answer::UseFromNow {
                        category: *category,
                        dir: self.place.clone(),
                    })),
                    _ => Outcome::Done(None),
                },
                Act::Change => match &self.kind {
                    Kind::Download { id, .. } => Outcome::Done(Some(Answer::Change { id: *id })),
                    _ => Outcome::Done(None),
                },
            },
        }
    }
}

/// Whether a download that failed with `e` may have failed because its folder can't be written
/// ([`refused`] then asks the folder). No disk work: asked on the window's thread.
pub fn may_be_unwritable(e: &mdm_engine::Error) -> bool {
    use std::io::ErrorKind;
    match e {
        mdm_engine::Error::Io(io) => matches!(
            io.kind(),
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
        ),
        mdm_engine::Error::DestinationUnavailable(_) => true,
        _ => false,
    }
}

/// Where download `id` (`name`), whose folder `dir` refused it, goes instead: the first of the
/// usual places a test write proves (mdm_ipc::writable `download_places`), and its new path
/// there. None, each step logged: `dir` doesn't refuse now ([`refused`]), or no place works.
/// Disk work (a folder on a share may take its time): on a thread of its own, never the
/// window's.
pub fn elsewhere(id: u64, dir: &Path, name: &str) -> Option<(PathBuf, PathBuf)> {
    let why = refused(dir)?;
    tracing::warn!("download {id}: {why}");
    let places = mdm_ipc::writable::download_places();
    match mdm_ipc::writable::find_writable(&places, mdm_ipc::writable::probe) {
        Ok((_, place)) => {
            let dest = mdm_engine::naming::unique_path(&place, name);
            Some((place, dest))
        }
        Err(tried) => {
            for t in tried {
                tracing::warn!("download {id}: {}", t.why);
            }
            None
        }
    }
}

/// Whether folder `dir` refuses a write now (not a drive that went away: that one waits for the
/// drive), and why. Disk work: off the window's thread.
pub fn refused(dir: &Path) -> Option<String> {
    use std::io::ErrorKind;
    // Proved by a write now, and only a refusal counts: a folder that can be written now (a
    // moment's lock) isn't moved from, and one that isn't there (a drive or share gone) waits.
    let (step, err) = mdm_ipc::writable::try_write(dir).err()?;
    let refused = matches!(
        err.kind(),
        ErrorKind::PermissionDenied
            | ErrorKind::ReadOnlyFilesystem
            | ErrorKind::NotADirectory
            | ErrorKind::AlreadyExists
    );
    refused.then(|| format!("{} {step}: {err}", dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// What the app asks of a failed download, both halves at once.
    fn unwritable(e: &mdm_engine::Error, dir: &Path) -> Option<String> {
        if may_be_unwritable(e) {
            refused(dir)
        } else {
            None
        }
    }

    #[test]
    fn only_a_refused_write_moves_a_download() {
        let tmp = tempfile::tempdir().unwrap();
        let denied = mdm_engine::Error::Io(Arc::new(std::io::Error::from(
            std::io::ErrorKind::PermissionDenied,
        )));
        // A folder that can be written now (a moment's lock): not moved.
        assert!(unwritable(&denied, tmp.path()).is_none());
        // Another failure: not ours.
        assert!(unwritable(&mdm_engine::Error::DiskFull, tmp.path()).is_none());
        #[cfg(unix)]
        {
            // A folder its user can't write to (root writes anywhere: not asked then).
            use std::os::unix::fs::PermissionsExt;
            let ro = tmp.path().join("ro");
            std::fs::create_dir(&ro).unwrap();
            std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
            if mdm_ipc::writable::probe(&ro).is_err() {
                assert!(unwritable(&denied, &ro).is_some());
                let unavailable = mdm_engine::Error::DestinationUnavailable(ro.join("sub"));
                assert!(unwritable(&unavailable, &ro.join("sub")).is_some());
            }
            std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// Windows: a drive letter that isn't there. (On Linux and macOS a removed drive's mount
    /// point is a folder of the system's that refuses: it moves, as a read-only one would.)
    #[cfg(windows)]
    #[test]
    fn a_drive_that_went_away_is_waited_for() {
        // A letter no drive has on this computer: the test write would make folders on one.
        let Some(letter) = ('D'..='Z')
            .rev()
            .find(|l| !Path::new(&format!(r"{l}:\")).exists())
        else {
            return;
        };
        let gone = PathBuf::from(format!(r"{letter}:\no-such-drive\folder"));
        let e = mdm_engine::Error::DestinationUnavailable(gone.clone());
        assert!(unwritable(&e, &gone).is_none());
    }

    #[test]
    fn a_downloads_notice_offers_next_time_and_the_others_dont() {
        let p = Path::new("p");
        let d = Notice::download(1, "a.zip", crate::model::Category::General, p, p);
        assert!(d.acts.contains(&Act::UseFromNow) && d.acts.contains(&Act::Change));
        let h = Notice::helpers(p, p);
        assert!(!h.acts.contains(&Act::UseFromNow));
        assert_eq!(h.acts[0], Act::Ok);
    }
}
