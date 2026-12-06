//! Somewhere MDM can write (#2544): when the folder MDM wants (its helpers' folder, its data
//! folder, a download's folder) can't be written, the first of a short list of places that are
//! usually writable is used instead, proved by a real write, remembered, and forgotten again
//! when the folder it belongs in can be written once more. The caller tells the user where things
//! went; only when every place failed does it say something can't work.
//!
//! [`find_writable`] tries places in order; [`settle`] adds what is remembered ([`Moved`], kept in
//! the app's settings) around it. [`probe`] is the test write; [`app_places`] and
//! [`download_places`] are the lists.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The name of the folder of MDM's own in the places that aren't MDM's (Downloads, the system's
/// temporary folder).
const OWN: &str = "misterdownloadmanager";

/// Proves `dir` can be written: made when it isn't there, a small file written and removed.
/// Why not, in the system's words, when it can't.
pub fn probe(dir: &Path) -> Result<(), String> {
    try_write(dir).map_err(|(step, e)| format!("{} {step}: {e}", dir.display()))
}

/// [`probe`] with the system's error, and which step failed ("can't be made", "takes no file").
pub fn try_write(dir: &Path) -> Result<(), (&'static str, std::io::Error)> {
    std::fs::create_dir_all(dir).map_err(|e| ("can't be made", e))?;
    let file = dir.join(format!(".mdm-write-check-{}", std::process::id()));
    std::fs::write(&file, b"MDM").map_err(|e| ("takes no file", e))?;
    let _ = std::fs::remove_file(&file);
    Ok(())
}

/// A place tried, and why it can't be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tried {
    pub dir: PathBuf,
    pub why: String,
}

/// The first of `places` that `prove` accepts, with its index; else why each one failed. A
/// place listed twice is tried once.
pub fn find_writable(
    places: &[PathBuf],
    prove: impl Fn(&Path) -> Result<(), String>,
) -> Result<(usize, PathBuf), Vec<Tried>> {
    let mut tried: Vec<Tried> = Vec::new();
    for (k, dir) in places.iter().enumerate() {
        if places[..k].contains(dir) {
            continue;
        }
        match prove(dir) {
            Ok(()) => return Ok((k, dir.clone())),
            Err(why) => tried.push(Tried {
                dir: dir.clone(),
                why,
            }),
        }
    }
    Err(tried)
}

/// Something of MDM's kept elsewhere than where it belongs, remembered (the app's settings) so
/// that it stays where it went: `what` (`helpers`...), the folder it belongs in, and the one used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moved {
    pub what: String,
    pub original: PathBuf,
    pub used: PathBuf,
}

/// Where [`settle`] put something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settled {
    /// Where it belongs; `forgot`: the place it had gone to, forgotten now.
    Original { forgot: Option<PathBuf> },
    /// Elsewhere: `why` the original can't be used, `new` when it wasn't there at the last
    /// start (the user is told once).
    Elsewhere {
        dir: PathBuf,
        why: String,
        new: bool,
    },
    /// Nowhere: why each place failed, the original first.
    AllFailed(Vec<Tried>),
}

impl Settled {
    /// The folder to use, if any.
    pub fn dir<'a>(&'a self, original: &'a Path) -> Option<&'a Path> {
        match self {
            Settled::Original { .. } => Some(original),
            Settled::Elsewhere { dir, .. } => Some(dir),
            Settled::AllFailed(_) => None,
        }
    }
}

/// `what`'s folder: `original` when `prove` accepts it (what was remembered for it is forgotten),
/// else the place remembered for it in `remembered`, else the first of `others` that works (then
/// remembered). Each step logged, with its cause.
pub fn settle(
    what: &str,
    original: &Path,
    others: &[PathBuf],
    remembered: &mut Vec<Moved>,
    prove: impl Fn(&Path) -> Result<(), String>,
) -> Settled {
    let before = remembered.iter().position(|m| m.what == what);
    let why = match prove(original) {
        Ok(()) => {
            let forgot = before.map(|k| remembered.remove(k).used);
            if let Some(f) = &forgot {
                tracing::info!(
                    "{what}: {} can be written again: {} is no longer used",
                    original.display(),
                    f.display()
                );
            }
            return Settled::Original { forgot };
        }
        Err(why) => why,
    };
    tracing::warn!("{what}: {why}");
    // The place it went to before first: what is there (downloaded helpers) stays in use.
    let mut places: Vec<PathBuf> = before
        .filter(|&k| remembered[k].original == original)
        .map(|k| remembered[k].used.clone())
        .into_iter()
        .collect();
    places.extend(others.iter().filter(|p| p.as_path() != original).cloned());
    match find_writable(&places, &prove) {
        Ok((_, dir)) => {
            let new = before.is_none_or(|k| remembered[k].used != dir);
            if let Some(k) = before {
                remembered.remove(k);
            }
            remembered.push(Moved {
                what: what.to_owned(),
                original: original.to_owned(),
                used: dir.clone(),
            });
            tracing::info!("{what}: using {} instead", dir.display());
            Settled::Elsewhere { dir, why, new }
        }
        Err(mut tried) => {
            for t in &tried {
                tracing::warn!("{what}: {}", t.why);
            }
            tried.insert(
                0,
                Tried {
                    dir: original.to_owned(),
                    why,
                },
            );
            Settled::AllFailed(tried)
        }
    }
}

/// The places for a folder of MDM's own (`sub`: `tools`...) when its data folder's can't be
/// written: the per-user places of the system (Windows: Local, then Roaming application data;
/// Linux: XDG data home; macOS: Application Support), then the system's temporary folder. A data
/// folder chosen with `MDM_DATA_DIR` (a test copy, a second setup) keeps out of the per-user
/// ones, which are the installed copy's: the temporary folder only.
pub fn app_places(sub: &str) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = if std::env::var_os("MDM_DATA_DIR").is_some() {
        Vec::new()
    } else {
        [dirs::data_local_dir(), dirs::data_dir()]
            .into_iter()
            .flatten()
            .map(|d| d.join(OWN).join(sub))
            .collect()
    };
    places.push(std::env::temp_dir().join(OWN).join(sub));
    places.dedup();
    places
}

/// The places for a download whose folder can't be written: Downloads\Mister Download Manager,
/// then Documents. `MDM_TEST_DOWNLOAD_PLACES` (folders separated as in PATH) replaces them in
/// test runs, which never write into the user's own folders.
pub fn download_places() -> Vec<PathBuf> {
    if let Some(list) = std::env::var_os("MDM_TEST_DOWNLOAD_PLACES") {
        return std::env::split_paths(&list).collect();
    }
    [
        dirs::download_dir().map(|d| d.join("Mister Download Manager")),
        dirs::document_dir(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A prover that accepts only `good`, and says which it was asked, in order.
    fn prover<'a>(
        good: &'a [&'a str],
        asked: &'a RefCell<Vec<String>>,
    ) -> impl Fn(&Path) -> Result<(), String> + 'a {
        move |p: &Path| {
            let s = p.to_string_lossy().into_owned();
            asked.borrow_mut().push(s.clone());
            if good.contains(&s.as_str()) {
                Ok(())
            } else {
                Err(format!("{s} is read-only"))
            }
        }
    }

    fn paths(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn the_first_place_that_works_is_used_in_order() {
        let asked = RefCell::new(Vec::new());
        let got = find_writable(&paths(&["a", "b", "c", "b"]), prover(&["b", "c"], &asked));
        assert_eq!(got, Ok((1, PathBuf::from("b"))));
        assert_eq!(*asked.borrow(), ["a", "b"]);
    }

    #[test]
    fn all_failed_says_why_for_each_once() {
        let asked = RefCell::new(Vec::new());
        let got = find_writable(&paths(&["a", "b", "a"]), prover(&[], &asked)).unwrap_err();
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].why, "b is read-only");
    }

    #[test]
    fn the_test_write_makes_the_folder_and_leaves_it_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("x").join("tools");
        assert_eq!(probe(&dir), Ok(()));
        assert!(dir.is_dir());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        // A file where the folder goes: it can't be made.
        let file = tmp.path().join("file");
        std::fs::write(&file, b"").unwrap();
        assert!(
            probe(&file.join("tools"))
                .unwrap_err()
                .contains("can't be made")
        );
    }

    #[test]
    fn a_place_that_worked_is_remembered_kept_and_forgotten() {
        let mut remembered = Vec::new();
        let asked = RefCell::new(Vec::new());
        // The original is read-only: the first other that works, remembered and new.
        let s = settle(
            "helpers",
            Path::new("orig"),
            &paths(&["x", "y"]),
            &mut remembered,
            prover(&["y"], &asked),
        );
        assert!(matches!(&s, Settled::Elsewhere { dir, new: true, .. } if dir == Path::new("y")));
        assert_eq!(remembered.len(), 1);
        assert_eq!(remembered[0].used, PathBuf::from("y"));
        // The next start: the remembered place first (before x, which works now too), not new.
        asked.borrow_mut().clear();
        let s = settle(
            "helpers",
            Path::new("orig"),
            &paths(&["x", "y"]),
            &mut remembered,
            prover(&["x", "y"], &asked),
        );
        assert!(matches!(&s, Settled::Elsewhere { dir, new: false, .. } if dir == Path::new("y")));
        assert_eq!(*asked.borrow(), ["orig", "y"]);
        // The original works again: used, and the other one forgotten.
        let s = settle(
            "helpers",
            Path::new("orig"),
            &paths(&["x", "y"]),
            &mut remembered,
            prover(&["orig"], &asked),
        );
        assert_eq!(
            s,
            Settled::Original {
                forgot: Some(PathBuf::from("y"))
            }
        );
        assert!(remembered.is_empty());
    }

    #[test]
    fn nowhere_lists_the_original_first_and_remembers_nothing() {
        let mut remembered = Vec::new();
        let asked = RefCell::new(Vec::new());
        let s = settle(
            "helpers",
            Path::new("orig"),
            &paths(&["x"]),
            &mut remembered,
            prover(&[], &asked),
        );
        let Settled::AllFailed(tried) = s else {
            panic!("{s:?}")
        };
        assert_eq!(tried[0].dir, PathBuf::from("orig"));
        assert_eq!(tried.len(), 2);
        assert!(remembered.is_empty());
    }

    #[test]
    fn the_lists_end_with_what_is_usually_writable() {
        let app = app_places("tools");
        assert!(app.last().unwrap().starts_with(std::env::temp_dir()));
        assert!(!app.is_empty());
        assert!(
            app.iter()
                .all(|p| p.ends_with(Path::new(OWN).join("tools")))
        );
    }
}
