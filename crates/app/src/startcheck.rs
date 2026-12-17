//! The app's own check at every start (#2544): the cheap rows of what MDM needs
//! (selfcheck.rs `NEEDS`, [`Need::at_start`]) are asked on a thread of their own as the app
//! starts, and what is missing is offered in MDM's own window, with what can be done about it
//! (Check again, Open folder, Help). Every result is logged, also where nothing is shown: a
//! headless run, a check the user turned off with "Don't show this again" (the settings'
//! `start_checks_off`), a cause this file has no words for, or a check that couldn't tell.
//!
//! A folder of MDM's that can't be written (the helpers') isn't a problem shown first: another
//! place that works is found (mdm_ipc::writable: the per-user places, then the system's
//! temporary folder), proved by a test write, remembered in the settings (`moved_places`) and
//! forgotten once the folder can be written again; a calm notice says where things went
//! (moved.rs). The window shows only when every place failed. A portable copy whose `data` folder
//! is read-only says so the same way.
//!
//! A new row of `NEEDS` asked at start gets its words in [`explain`]. The network's row
//! (#2545, `netcheck::self_check` in #2551) goes there once it is on main: its causes, each with
//! its text and its fixes (a [`Fix::Help`] page of its own, or a new [`Fix`] for a button that
//! opens a window of MDM's, such as Options → Connection).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::dialogs::{Offer, Outcome};
use crate::i18n::{fmt, t};
use crate::selfcheck::{Found, Lack, Need};
use mdm_ipc::writable::{Moved, Settled};

type Slot<T> = Arc<Mutex<Option<T>>>;

/// What the start's thread found: each need's answer, the places remembered after it, and the
/// moves to tell the user about (where it belongs, where it went).
struct Answer {
    found: Vec<(&'static Need, Found)>,
    remembered: Vec<Moved>,
    told: Vec<(PathBuf, PathBuf)>,
}

/// The helpers' folder: where it belongs when it can be used there (what was remembered for it
/// forgotten), else the first other place that works (`others`, then remembered), its answer
/// made `Ok` then. The folder to use instead of `original` (none: `original`), and a move to
/// tell (a new one).
fn place_helpers(
    found: &mut Found,
    original: &Path,
    others: &[PathBuf],
    remembered: &mut Vec<Moved>,
    prove: impl Fn(&Path) -> Result<(), String>,
) -> (Option<PathBuf>, Option<(PathBuf, PathBuf)>) {
    let movable = match found {
        Found::Ok(_) => true,
        Found::Missing(l) => matches!(l.cause, "not-writable" | "noexec"),
        _ => false,
    };
    if !movable {
        return (None, None);
    }
    match mdm_ipc::writable::settle("helpers", original, others, remembered, prove) {
        Settled::Original { .. } => {
            if matches!(found, Found::Missing(_)) {
                *found = Found::Ok(format!("{} can be used", original.display()));
            }
            (None, None)
        }
        Settled::Elsewhere { dir, why, new } => {
            *found = Found::Ok(format!("{why}: using {} instead", dir.display()));
            let tell = new.then(|| (original.to_owned(), dir.clone()));
            (Some(dir), tell)
        }
        // Nowhere: the window says so (found stays missing).
        Settled::AllFailed(_) => (None, None),
    }
}

/// [`place_helpers`] for this computer's places, its answer put to use (mdm_tools::use_tools_dir).
fn place_helpers_here(
    found: &mut Found,
    remembered: &mut Vec<Moved>,
) -> Option<(PathBuf, PathBuf)> {
    let original = mdm_tools::own_tools_dir()?;
    let (used, tell) = place_helpers(
        found,
        &original,
        &mdm_ipc::writable::app_places("tools"),
        remembered,
        crate::selfcheck::helpers_usable,
    );
    mdm_tools::use_tools_dir(used);
    // The helpers are looked for in the folder used from now on (helperstatus.rs).
    crate::helperstatus::refresh();
    tell
}

/// The help page's part about the helpers' folder (docs/troubleshooting.md).
const HELPERS_HELP: &str = "troubleshooting.md#helpers-folder";

/// What a button of the window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// Asks the check again (on a thread of its own); fixed, the window closes.
    Again,
    /// Opens the helpers' folder (or the nearest of its parents that is there).
    OpenFolder,
    /// Opens a help page (a doc's name, `troubleshooting.md#...`) in the interface's language.
    Help(&'static str),
    /// Closes the window.
    Close,
}

impl Fix {
    /// Its button's label, in English (translated by the window).
    fn label(self) -> &'static str {
        match self {
            // i18n: button in the window that says what MDM found missing at its start: look again (after fixing it)
            Fix::Again => crate::i18n::mark("Check again"),
            Fix::OpenFolder => crate::i18n::mark("Open folder"),
            Fix::Help(_) => crate::i18n::mark("Help"),
            // Not "Close": the title bar has a button of that name.
            Fix::Close => crate::i18n::mark("Not now"),
        }
    }
}

/// What the window says about a missing need: its title (English, translated by the window),
/// its text (translated) and its buttons, the first the default.
#[derive(Debug)]
pub struct Explained {
    pub title: &'static str,
    pub text: String,
    pub fixes: Vec<Fix>,
}

/// The words for need `id` missing for `lack`'s cause; `None` for a cause with no words of its
/// own (logged only). `folder`: the helpers' folder, as said in the text.
pub fn explain(id: &str, lack: &Lack, folder: Option<&Path>) -> Option<Explained> {
    let folder = folder
        .map(|f| crate::i18n::ltr(&crate::dialogs::display_path(f)))
        .unwrap_or_default();
    // i18n: title of the window that says MDM can't use its helpers' folder (where it keeps yt-dlp, ffmpeg and its other helper programs)
    let title = crate::i18n::mark("Helpers' folder");
    let (text, fixes) = match (id, lack.cause) {
        ("helpers", "not-writable") => (
            fmt(
                // i18n: the helpers' folder window, at a start where MDM can't make or write its helpers' folder; {folder} = the folder's path
                t("MDM can't save files in its helpers' folder ({folder}), so it can't download or update yt-dlp, ffmpeg and its other helpers there, and videos may not download. Check that your user may write there and that its drive has free space, then choose Check again."),
                &[("folder", &folder)],
            ),
            vec![Fix::Again, Fix::OpenFolder, Fix::Help(HELPERS_HELP), Fix::Close],
        ),
        ("helpers", "noexec") => (
            fmt(
                // i18n: the helpers' folder window (Linux, macOS), at a start where the folder is on a drive mounted "noexec" (keep the word): no program can run from it; {folder} = the folder's path; MDM_DATA_DIR = keep the name
                t("MDM's helpers' folder ({folder}) is on a drive that doesn't let programs run (mounted noexec), so yt-dlp, ffmpeg and MDM's other helpers can't start, and videos won't download. Mount the drive without noexec, or start MDM with its data folder on another drive (MDM_DATA_DIR), then choose Check again."),
                &[("folder", &folder)],
            ),
            vec![Fix::Again, Fix::Help(HELPERS_HELP), Fix::Close],
        ),
        ("helpers", "no-data-folder") => (
            // i18n: the helpers' folder window, at a start where the system names no folder for MDM's data (the user's application data)
            t("MDM found no folder for its data (your user folder's application data), so it has nowhere to keep yt-dlp, ffmpeg and its other helpers, and videos won't download. Check that your user folder is there and can be written to, then choose Check again.").to_owned(),
            vec![Fix::Again, Fix::Help(HELPERS_HELP), Fix::Close],
        ),
        _ => return None,
    };
    Some(Explained { title, text, fixes })
}

/// A window about one missing need.
struct Shown {
    need: &'static Need,
    fixes: Vec<Fix>,
    choice: Offer,
    /// "Check again", while it runs.
    again: Option<Slot<Found>>,
}

impl Shown {
    /// Its window for `need` missing for `lack`, `None` when [`explain`] has no words for it.
    fn of(need: &'static Need, lack: &Lack, still: bool) -> Option<Shown> {
        let folder = mdm_tools::tools_dir();
        let e = explain(need.id, lack, folder.as_deref())?;
        let text = if still {
            // i18n: added under the text of the window that says what MDM found missing at its start, when Check again found it still missing
            format!("{}\n\n{}", e.text, t("MDM checked again: it is still so."))
        } else {
            e.text
        };
        Some(Shown {
            need,
            choice: Offer {
                id: format!("start-check-{}", need.id),
                title: e.title,
                text,
                buttons: e.fixes.iter().map(|f| f.label()).collect(),
                dont_show: Some(false),
            },
            fixes: e.fixes,
            again: None,
        })
    }
}

/// The start's check: its answer, while the thread works, then a window per missing need, and
/// the notices of what went elsewhere.
pub struct StartCheck {
    found: Option<Slot<Answer>>,
    shown: VecDeque<Shown>,
    notices: VecDeque<crate::moved::Notice>,
}

impl StartCheck {
    /// Asks the [`Need::at_start`] rows on a thread of its own; the window draws again when they
    /// have answered.
    /// `remembered`: the settings' `moved_places`.
    pub fn start(ctx: &egui::Context, mut remembered: Vec<Moved>) -> Self {
        let slot: Slot<Answer> = Arc::new(Mutex::new(None));
        let (out, ctx) = (slot.clone(), ctx.clone());
        crate::launch::spawn("start-check", move || {
            let mut found = crate::selfcheck::at_start();
            let mut told = Vec::new();
            for (need, f) in &mut found {
                if need.id == "helpers"
                    && let Some(t) = place_helpers_here(f, &mut remembered)
                {
                    told.push(t);
                }
            }
            if let Ok(mut s) = out.lock() {
                *s = Some(Answer {
                    found,
                    remembered,
                    told,
                });
            }
            ctx.request_repaint();
            // The ffmpeg MDM's Windows installer or zip brought, placed as MDM's own copy where
            // none is there yet (#2350): once the helpers' folder is settled above, after the
            // answer (unpacking it takes a moment).
            if let Some(dir) = mdm_tools::tools_dir()
                && let Some(placed) = mdm_tools::ffmpeg::place_bundled(&dir)
            {
                tracing::info!("start: ffmpeg {} ready, no download needed", placed.version);
            }
        });
        StartCheck {
            found: Some(slot),
            shown: VecDeque::new(),
            notices: VecDeque::new(),
        }
    }

    /// `/show startcheck:<cause>` (screenshots, the translations' fit check): the helpers'
    /// folder's window for that cause, as a start would show it, without asking anything.
    pub fn sample(cause: &str) -> Self {
        let need = crate::selfcheck::NEEDS
            .iter()
            .find(|n| n.id == "helpers")
            .expect("the helpers' row");
        let cause = ["not-writable", "noexec", "no-data-folder"]
            .into_iter()
            .find(|c| *c == cause)
            .unwrap_or("not-writable");
        let lack = Lack {
            cause,
            detail: "sample".into(),
        };
        StartCheck {
            found: None,
            shown: Shown::of(need, &lack, false).into_iter().collect(),
            notices: VecDeque::new(),
        }
    }

    /// `/show moved:<kind>` (screenshots): the notice that the helpers (`helpers`) or a portable
    /// copy's data (`portable`) went elsewhere, with sample folders.
    pub fn sample_notice(kind: &str) -> Self {
        let data = mdm_ipc::data_dir().unwrap_or_default();
        let notice = if kind == "portable" {
            crate::moved::Notice::portable(Path::new(r"E:\MDM\data"), &data)
        } else {
            crate::moved::Notice::helpers(
                &data.join("tools"),
                &std::env::temp_dir()
                    .join("misterdownloadmanager")
                    .join("tools"),
            )
        };
        StartCheck {
            found: None,
            shown: VecDeque::new(),
            notices: VecDeque::from([notice]),
        }
    }

    /// Whether a window waits to be shown: the answer taken when it came, the needs turned off
    /// (`off`, the settings' `start_checks_off`) and the causes with no words left out. A need
    /// turned off and found there again leaves `off` (`true` in `changed`): "Don't show this
    /// again" lasts as long as the problem, and a new one shows.
    /// `remembered`: the settings' `moved_places`, made what the check left.
    pub fn waiting(
        &mut self,
        off: &mut Vec<String>,
        remembered: &mut Vec<Moved>,
        changed: &mut bool,
    ) -> bool {
        let answer = self
            .found
            .as_ref()
            .and_then(|s| s.lock().ok().and_then(|mut s| s.take()));
        if let Some(Answer {
            found,
            remembered: now,
            told,
        }) = answer
        {
            self.found = None;
            if *remembered != now {
                *remembered = now;
                *changed = true;
            }
            for (original, place) in told {
                self.notices
                    .push_back(crate::moved::Notice::helpers(&original, &place));
            }
            if let (Some(portable), Some(data)) =
                (mdm_ipc::portable_read_only(), mdm_ipc::data_dir())
            {
                self.notices
                    .push_back(crate::moved::Notice::portable(&portable, &data));
            }
            for (need, f) in found {
                let turned_off = off.iter().any(|o| o == need.id);
                let lack = match f {
                    Found::Missing(lack) => lack,
                    Found::Ok(_) if turned_off => {
                        tracing::info!("start check: {} is fixed: its window is on again", need.id);
                        off.retain(|o| o != need.id);
                        *changed = true;
                        continue;
                    }
                    _ => continue,
                };
                if turned_off {
                    tracing::info!("start check: {}'s window is turned off", need.id);
                } else if let Some(s) = Shown::of(need, &lack, false) {
                    self.shown.push_back(s);
                }
            }
        }
        !self.shown.is_empty() || !self.notices.is_empty()
    }

    /// The first waiting window, one at a time. A window closed with "Don't show this again"
    /// ticked returns its need's id, for the settings' `start_checks_off`.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<&'static str> {
        let Some(s) = self.shown.front_mut() else {
            // Then what went elsewhere, one notice at a time.
            if let Some(n) = self.notices.front_mut()
                && !matches!(n.show(ctx), Outcome::Open)
            {
                self.notices.pop_front();
            }
            return None;
        };
        // "Check again" answered: fixed closes the window, still missing says so.
        let again = s
            .again
            .as_ref()
            .and_then(|a| a.lock().ok().and_then(|mut a| a.take()));
        if let Some(found) = again {
            s.again = None;
            match found {
                Found::Ok(_) | Found::Skipped(_) => {
                    self.shown.pop_front();
                    return None;
                }
                Found::Missing(lack) => {
                    let ticked = s.choice.dont_show;
                    if let Some(mut next) = Shown::of(s.need, &lack, true) {
                        next.choice.dont_show = ticked;
                        *s = next;
                    }
                }
                Found::Unknown(_) => {}
            }
        }
        let close = match s.choice.show(ctx) {
            Outcome::Open => false,
            Outcome::Closed => true,
            Outcome::Done(k) => match s.fixes.get(k).copied().unwrap_or(Fix::Close) {
                Fix::Again => {
                    if s.again.is_none() {
                        s.again = Some(ask_again(s.need, ctx));
                    }
                    false
                }
                Fix::OpenFolder => {
                    if let Some(dir) = mdm_tools::tools_dir() {
                        crate::launch::open_folder(nearest_there(&dir));
                    }
                    false
                }
                Fix::Help(doc) => {
                    crate::help::open_page(doc);
                    false
                }
                Fix::Close => true,
            },
        };
        if !close {
            return None;
        }
        let s = self.shown.pop_front()?;
        (s.choice.dont_show == Some(true)).then_some(s.need.id)
    }
}

/// `need` asked again on a thread of its own.
fn ask_again(need: &'static Need, ctx: &egui::Context) -> Slot<Found> {
    let slot: Slot<Found> = Arc::new(Mutex::new(None));
    let (out, ctx) = (slot.clone(), ctx.clone());
    crate::launch::spawn("start-check", move || {
        let mut found = crate::selfcheck::again(need);
        // Fixed by another place that works now (a drive with room again, a folder made
        // writable): used from now on, remembered at the next start.
        if need.id == "helpers" {
            let _ = place_helpers_here(&mut found, &mut Vec::new());
        }
        if let Ok(mut s) = out.lock() {
            *s = Some(found);
        }
        ctx.request_repaint();
    });
    slot
}

/// `dir`, or the nearest of its parents that is a folder (one that can't be made is opened at
/// the folder that holds it).
fn nearest_there(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|d| d.is_dir())
        .unwrap_or(dir)
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::NEEDS;

    fn asked_at_start() -> impl Iterator<Item = &'static Need> {
        NEEDS.iter().filter(|n| n.at_start)
    }

    fn lack(cause: &'static str) -> Lack {
        match Lack::missing(cause, "test") {
            Found::Missing(l) => l,
            _ => unreachable!(),
        }
    }

    #[test]
    fn every_cause_of_the_helpers_folder_is_explained_with_its_fixes() {
        let dir = Path::new("/data/tools");
        for cause in ["not-writable", "noexec", "no-data-folder"] {
            let e = explain("helpers", &lack(cause), Some(dir)).expect(cause);
            assert!(!e.text.is_empty(), "{cause}");
            assert_eq!(e.fixes.first(), Some(&Fix::Again), "{cause}");
            assert_eq!(e.fixes.last(), Some(&Fix::Close), "{cause}");
            assert!(e.fixes.contains(&Fix::Help(HELPERS_HELP)), "{cause}");
        }
        let e = explain("helpers", &lack("not-writable"), Some(dir)).unwrap();
        assert!(e.text.contains("tools"), "{}", e.text);
    }

    #[test]
    fn a_cause_with_no_words_is_only_logged() {
        assert!(explain("helpers", &lack("forced"), None).is_none());
        assert!(explain("renderer", &lack("missing"), None).is_none());
    }

    #[test]
    fn every_need_asked_at_start_has_words() {
        // Its causes are its own; each row asked at start explains one at least.
        let causes = ["not-writable", "noexec", "no-data-folder", "missing"];
        for n in asked_at_start() {
            assert!(
                causes
                    .iter()
                    .any(|c| explain(n.id, &lack(c), None).is_some()),
                "{} has no words in startcheck.rs explain",
                n.id
            );
        }
    }

    #[test]
    fn a_folder_that_cant_be_made_opens_where_it_would_be() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("data").join("tools");
        assert_eq!(nearest_there(&missing), tmp.path());
        assert_eq!(nearest_there(tmp.path()), tmp.path());
    }

    /// A start check whose thread answered `found`.
    fn answered(found: Vec<(&'static Need, Found)>) -> StartCheck {
        StartCheck {
            found: Some(Arc::new(Mutex::new(Some(Answer {
                found,
                remembered: Vec::new(),
                told: Vec::new(),
            })))),
            shown: VecDeque::new(),
            notices: VecDeque::new(),
        }
    }

    #[test]
    fn turned_off_and_wordless_needs_wait_for_no_window_and_fixed_ones_are_on_again() {
        let need = NEEDS.iter().find(|n| n.id == "helpers").unwrap();
        let answer = |cause| answered(vec![(need, Lack::missing(cause, "test"))]);
        let (mut changed, mut places) = (false, Vec::new());
        assert!(answer("not-writable").waiting(&mut Vec::new(), &mut places, &mut changed));
        let mut off = vec!["helpers".to_owned()];
        assert!(!answer("not-writable").waiting(&mut off, &mut places, &mut changed));
        assert_eq!(off, ["helpers"]);
        assert!(!answer("forced").waiting(&mut Vec::new(), &mut places, &mut changed));
        assert!(!changed);
        // Nothing missing: nothing waits, and a need turned off is on again.
        let mut ok = answered(vec![(need, Found::Ok("fine".into()))]);
        assert!(!ok.waiting(&mut off, &mut places, &mut changed));
        assert!(off.is_empty() && changed);
    }

    /// A prover that accepts only the folders named.
    fn only(good: &'static [&'static str]) -> impl Fn(&Path) -> Result<(), String> {
        move |p: &Path| {
            if good.iter().any(|g| Path::new(g) == p) {
                Ok(())
            } else {
                Err(format!("{} is read-only", p.display()))
            }
        }
    }

    #[test]
    fn an_unwritable_helpers_folder_goes_elsewhere_and_shows_no_window() {
        let others = [PathBuf::from("local"), PathBuf::from("temp")];
        let mut remembered = Vec::new();
        let mut found = Lack::missing("not-writable", "orig is read-only");
        let (used, tell) = place_helpers(
            &mut found,
            Path::new("orig"),
            &others,
            &mut remembered,
            only(&["temp"]),
        );
        assert_eq!(used, Some(PathBuf::from("temp")));
        assert_eq!(tell, Some((PathBuf::from("orig"), PathBuf::from("temp"))));
        assert!(matches!(found, Found::Ok(_)), "{found:?}");
        assert_eq!(remembered.len(), 1);
        // The next start: the same place, nothing new to tell.
        let mut found = Lack::missing("not-writable", "orig is read-only");
        let (used, tell) = place_helpers(
            &mut found,
            Path::new("orig"),
            &others,
            &mut remembered,
            only(&["temp", "local"]),
        );
        assert_eq!(used, Some(PathBuf::from("temp")));
        assert_eq!(tell, None);
        // Writable again: back home, forgotten.
        let mut found = Found::Ok("orig can be used".into());
        let (used, _) = place_helpers(
            &mut found,
            Path::new("orig"),
            &others,
            &mut remembered,
            only(&["orig"]),
        );
        assert_eq!(used, None);
        assert!(remembered.is_empty());
    }

    #[test]
    fn every_place_failed_keeps_the_window() {
        let mut remembered = Vec::new();
        let mut found = Lack::missing("not-writable", "orig is read-only");
        let (used, tell) = place_helpers(
            &mut found,
            Path::new("orig"),
            &[PathBuf::from("temp")],
            &mut remembered,
            only(&[]),
        );
        assert_eq!((used, tell), (None, None));
        assert!(matches!(found, Found::Missing(_)));
        // No data folder at all: nothing to move.
        let mut none = Lack::missing("no-data-folder", "MDM has no data folder");
        let (used, _) = place_helpers(
            &mut none,
            Path::new("orig"),
            &[],
            &mut remembered,
            only(&["orig"]),
        );
        assert_eq!(used, None);
        assert!(matches!(none, Found::Missing(_)));
    }
}
