//! What MDM needs to run on this computer, and whether it is there (#2544): one table of checks
//! ([`NEEDS`]), asked by `misterdownloadmanager --self-check` (Windows' setup runs it as its last
//! step, tools/installer/mdm.iss) and, for its cheap rows ([`Need::at_start`]), by the app at
//! every start, off the window's thread, whose window offers the fix (startcheck.rs).
//!
//! `--self-check` opens no window and never reads or writes the data folder, the settings or the
//! log: nothing of the app starts (lib.rs runs it before anything else). It prints one line on
//! standard output, the result in words a program reads ([`line`]):
//!
//! ```text
//! mdm-self-check/1 code=0 missing= runtime=ok libraries=skipped renderer=ok helpers=skipped
//! ```
//!
//! and, on standard error, one line per check saying what it found, in English (as the log is),
//! and ends with an exit code ([`code`]):
//!
//! | Code | Meaning |
//! |---|---|
//! | 0 | everything MDM needs is there |
//! | 10 | `runtime`: Microsoft's Visual C++ runtime (Windows) |
//! | 11 | `libraries`: the system libraries MDM's window needs (Linux) |
//! | 12 | `renderer`: no way to draw the windows (Windows: Direct3D 12, on a card or on WARP) |
//! | 13 | `helpers`: the helpers' folder can't be used (only at the app's start: `--self-check` never opens the data folder) |
//! | 20 | a check couldn't finish (it took too long, or failed): nothing is known missing |
//!
//! Several missing: the code of the first in [`NEEDS`]' order (what can be installed comes
//! first); the line lists them all. A check that doesn't apply on this system says `skipped`.
//! Each check's code is its own and never reused: setup's table (mdm.iss `InitNeeds`) maps them.
//!
//! A program that can't start at all can't say why: Windows ends it with its loader's code
//! (`0xC0000135`, a library not found; `0xC000007B`, the wrong library, #785), which setup reads
//! as `runtime`. Since 0.6.0 MDM's programs carry the C runtime inside (.cargo/config.toml), so
//! that is a safety net.
//!
//! Testing: `MDM_SELF_CHECK_TEST` (read only by `--self-check`) makes the checks it names report
//! missing without being asked (`runtime`, `renderer,runtime`...), and `cannot-start` ends the
//! program as Windows' loader ends one whose library is missing (`0xC0000135`; elsewhere 127, a
//! shell's "can't run"): setup's every path can be tried on a computer that lacks nothing.
//! Off-screen test copies' `MDM_TEST_NO_HARDWARE=1` and `MDM_TEST_NO_SOFTWARE=1` (renderer.rs)
//! take the renderer's adapters away for real.

use std::io::Write as _;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// The argument (first on the command line).
pub const ARG: &str = "--self-check";

/// The testing variable (see the module's documentation).
pub const TEST_VAR: &str = "MDM_SELF_CHECK_TEST";

/// The line's first word: its format's version. A key added keeps it; a changed meaning bumps it.
const FORMAT: &str = "mdm-self-check/1";

/// Everything is there.
pub const OK: u8 = 0;

/// A check couldn't finish (too long, or it failed): nothing is known missing.
pub const UNFINISHED: u8 = 20;

/// How long all the checks may take together: setup waits for them.
const WITHIN: Duration = Duration::from_millis(4500);

/// Windows' STATUS_DLL_NOT_FOUND: the loader's code for a program whose library is missing.
#[cfg(windows)]
const CANNOT_START: i32 = 0xC000_0135_u32 as i32;
/// A shell's "can't run" elsewhere.
#[cfg(not(windows))]
const CANNOT_START: i32 = 127;

/// One thing MDM needs.
pub struct Need {
    /// Its name in the line, in [`TEST_VAR`], in setup's table and in the settings' list of
    /// checks the user turned off (`start_checks_off`).
    pub id: &'static str,
    /// The exit code when it is missing (never reused for another check).
    pub code: u8,
    /// What it is, for the line on standard error and the log.
    pub what: &'static str,
    /// Asked at every start of the app too (startcheck.rs): cheap (no device opened, a few
    /// file calls at most), and about something the running app can't tell by itself. The
    /// renderer isn't: a running app draws already, and says how (renderer.rs, softgl.rs).
    pub at_start: bool,
    /// Asked by `--self-check`: never what needs the data folder (it isn't opened there).
    pub in_self_check: bool,
    /// Looks for it.
    pub check: fn() -> Found,
}

/// Why something is missing: a cause the app's window explains in its own words (`cause`, one
/// of the check's own, stable: startcheck.rs `explain`), and the details for the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lack {
    pub cause: &'static str,
    pub detail: String,
}

impl Lack {
    pub fn missing(cause: &'static str, detail: impl Into<String>) -> Found {
        Found::Missing(Lack {
            cause,
            detail: detail.into(),
        })
    }
}

/// What a check found, with its words for the line on standard error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Ok(String),
    Missing(Lack),
    /// It couldn't tell (took too long, failed).
    Unknown(String),
    /// Not a need on this system, or not something this program can ask here (why).
    Skipped(&'static str),
}

impl Found {
    /// Its word in the line.
    fn word(&self) -> &'static str {
        match self {
            Found::Ok(_) => "ok",
            Found::Missing(_) => "missing",
            Found::Unknown(_) => "unknown",
            Found::Skipped(_) => "skipped",
        }
    }

    fn said(&self) -> &str {
        match self {
            Found::Ok(s) | Found::Unknown(s) => s.as_str(),
            Found::Missing(l) => l.detail.as_str(),
            Found::Skipped(s) => s,
        }
    }
}

/// Everything checked, in this order (it decides the exit code when several are missing: what
/// setup can install first). A new check (#1380's Windows 7 updates, the network) is one more
/// row here, with a code of its own; one in mdm.iss `InitNeeds` when setup acts on it, and its
/// words in startcheck.rs `explain` when the app's start asks it.
///
/// The network (#2545): `netcheck::self_check` (#2551) becomes a row here once it is on main,
/// `at_start` and `in_self_check`, code 14, with an explanation row (and its optional button) in
/// setup's table and its causes in startcheck.rs `explain`.
pub const NEEDS: &[Need] = &[
    Need {
        id: "runtime",
        code: 10,
        what: "Microsoft's Visual C++ runtime",
        at_start: false,
        in_self_check: true,
        check: runtime,
    },
    Need {
        id: "libraries",
        code: 11,
        what: "the system libraries MDM's window needs",
        // The app asks them itself before its window opens, and says what is missing (lib.rs).
        at_start: false,
        in_self_check: true,
        check: libraries,
    },
    Need {
        id: "renderer",
        code: 12,
        what: "a way to draw MDM's windows",
        at_start: false,
        in_self_check: true,
        check: renderer,
    },
    Need {
        id: "helpers",
        code: 13,
        what: "the helpers' folder (yt-dlp, ffmpeg)",
        at_start: true,
        in_self_check: false,
        check: helpers,
    },
];

/// Is this start `--self-check`?
pub fn asked() -> bool {
    std::env::args_os().nth(1).is_some_and(|a| a == ARG)
}

/// What [`TEST_VAR`] asks for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Forced {
    /// These checks report missing.
    missing: Vec<String>,
    /// The program ends as one that can't start.
    cannot_start: bool,
}

impl Forced {
    /// Its value: names separated by commas or spaces, in any case; unknown ones are ignored.
    fn parse(value: Option<&str>) -> Forced {
        let mut f = Forced::default();
        for name in value
            .unwrap_or_default()
            .split([',', ' ', ';'])
            .map(|n| n.trim().to_ascii_lowercase())
            .filter(|n| !n.is_empty())
        {
            if name == "cannot-start" {
                f.cannot_start = true;
            } else if NEEDS.iter().any(|n| n.id == name) {
                f.missing.push(name);
            }
        }
        f
    }
}

/// `--self-check`: the checks, the line, the code.
pub fn main() -> ExitCode {
    // A windowed program has no console: the one it was started from, if any. Setup reads its
    // output through pipes, which stay.
    #[cfg(windows)]
    crate::win32::cli_console(None);
    let forced = Forced::parse(std::env::var(TEST_VAR).ok().as_deref());
    if forced.cannot_start {
        std::process::exit(CANNOT_START);
    }
    let until = Instant::now() + WITHIN;
    let results: Vec<(&Need, Found)> = NEEDS
        .iter()
        .map(|n| {
            let found = if !n.in_self_check {
                Found::Skipped("asked at the app's start: --self-check never opens the data folder")
            } else if forced.missing.iter().any(|m| m == n.id) {
                Lack::missing("forced", format!("as {TEST_VAR} asks"))
            } else {
                within(until, n.check)
            };
            (n, found)
        })
        .collect();
    let code = code(&results);
    let mut err = std::io::stderr().lock();
    for (n, found) in &results {
        let _ = writeln!(
            err,
            "{}: {} ({}): {}",
            n.id,
            found.word(),
            n.what,
            found.said()
        );
    }
    let _ = writeln!(std::io::stdout().lock(), "{}", line(&results, code));
    ExitCode::from(code)
}

/// The app's start (startcheck.rs, on a thread of its own): the [`Need::at_start`] rows, each
/// until the same deadline as `--self-check`'s. What each found is logged (also the ones whose
/// window the user turned off: startcheck.rs doesn't show those).
pub fn at_start() -> Vec<(&'static Need, Found)> {
    let until = Instant::now() + WITHIN;
    NEEDS
        .iter()
        .filter(|n| n.at_start)
        .map(|n| {
            let found = within(until, n.check);
            match &found {
                Found::Missing(l) => {
                    tracing::warn!("start check: {} ({}): missing: {}", n.id, n.what, l.detail)
                }
                f => tracing::info!("start check: {}: {}: {}", n.id, f.word(), f.said()),
            }
            (n, found)
        })
        .collect()
}

/// One check asked again (the start check's "Check again", on a thread of its own), logged.
pub fn again(n: &Need) -> Found {
    let found = within(Instant::now() + WITHIN, n.check);
    tracing::info!(
        "start check: {}, again: {}: {}",
        n.id,
        found.word(),
        found.said()
    );
    found
}

/// A check, on a thread of its own, until `until`: a driver that hangs doesn't hold setup.
fn within(until: Instant, check: fn() -> Found) -> Found {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("self-check".into())
        .spawn(move || {
            let _ = tx.send(check());
        });
    if let Err(e) = spawned {
        return Found::Unknown(format!("couldn't start: {e}"));
    }
    let left = until.saturating_duration_since(Instant::now());
    match rx.recv_timeout(left) {
        Ok(found) => found,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Found::Unknown(format!("no answer within {} s", WITHIN.as_secs_f32()))
        }
        // The thread ended without an answer: the check panicked (said on standard error).
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Found::Unknown("the check failed".into())
        }
    }
}

/// The exit code: the first missing need's, else [`UNFINISHED`] if a check couldn't tell, else
/// [`OK`].
pub fn code(results: &[(&Need, Found)]) -> u8 {
    if let Some((n, _)) = results.iter().find(|(_, f)| matches!(f, Found::Missing(_))) {
        return n.code;
    }
    if results.iter().any(|(_, f)| matches!(f, Found::Unknown(_))) {
        return UNFINISHED;
    }
    OK
}

/// The line on standard output: `mdm-self-check/1 code=<n> missing=<ids> <id>=<word>...`, the
/// missing ones separated by commas (none: empty). Words: ok, missing, unknown, skipped.
pub fn line(results: &[(&Need, Found)], code: u8) -> String {
    let missing: Vec<&str> = results
        .iter()
        .filter(|(_, f)| matches!(f, Found::Missing(_)))
        .map(|(n, _)| n.id)
        .collect();
    let mut s = format!("{FORMAT} code={code} missing={}", missing.join(","));
    for (n, f) in results {
        s.push_str(&format!(" {}={}", n.id, f.word()));
    }
    s
}

/// Microsoft's Visual C++ runtime: inside MDM's programs since 0.6.0 (#785). A program built
/// without it that got this far found it; one that can't find it doesn't start, and Windows'
/// loader says so in its exit code (setup reads that). Linux and macOS: the C library is the
/// system's own, part of every installation.
fn runtime() -> Found {
    #[cfg(windows)]
    {
        if cfg!(target_feature = "crt-static") {
            Found::Ok("built into the program".into())
        } else {
            Found::Ok("loaded from Windows".into())
        }
    }
    #[cfg(not(windows))]
    Found::Skipped("the system's own C library")
}

/// Linux: the libraries the window system MDM would choose needs (#265), found as the app finds
/// them (unix.rs `window_libraries_missing`, without the saved View → Window system choice: the
/// settings aren't read). Windows and macOS: their own, part of every installation; a program
/// whose library is missing doesn't start (setup reads Windows' loader's code).
fn libraries() -> Found {
    #[cfg(target_os = "linux")]
    {
        match crate::unix::window_libraries_missing() {
            None => Found::Skipped("no display session (DISPLAY, WAYLAND_DISPLAY)"),
            Some(missing) if missing.is_empty() => Found::Ok("all found".into()),
            Some(missing) => Lack::missing("missing", missing.join(", ")),
        }
    }
    #[cfg(not(target_os = "linux"))]
    Found::Skipped("part of the system")
}

/// Windows: Direct3D 12 on a graphics card or on Microsoft's software renderer (WARP), asked as a
/// start asks it (renderer.rs `probe`). Without it MDM still tries OpenGL, which can't be asked
/// without a window; Windows 10 and 11 have WARP, so none at all means Direct3D itself is broken
/// or the graphics driver is. Linux and macOS draw with OpenGL by default, which needs the
/// display's connection to ask: not checked here.
fn renderer() -> Found {
    #[cfg(all(windows, gpu))]
    {
        match crate::renderer::probe() {
            Ok(adapter) => Found::Ok(adapter),
            Err(why) => Lack::missing("missing", why),
        }
    }
    #[cfg(not(all(windows, gpu)))]
    Found::Skipped("OpenGL is asked when the window opens")
}

/// The helpers' folder (`tools` in the data folder): where MDM downloads and keeps yt-dlp, ffmpeg,
/// Node.js and Mesa's llvmpipe, and runs them from. It must be there or makeable, take a file
/// ([`helpers_in`]), and, on Linux and macOS, let programs run (a drive mounted `noexec` doesn't:
/// unix.rs `mounted_noexec`). Windows can't tell whether a policy or an antivirus would stop a
/// program there without running one: not asked.
fn helpers() -> Found {
    // Where they belong: the start check finds another place itself when this one fails
    // (startcheck.rs, mdm_ipc::writable).
    match mdm_tools::own_tools_dir() {
        Some(dir) => helpers_in(&dir),
        None => Lack::missing("no-data-folder", "MDM has no data folder"),
    }
}

/// [`helpers_in`] as a test of a place for mdm_ipc::writable: why it can't be used.
pub fn helpers_usable(dir: &std::path::Path) -> Result<(), String> {
    match helpers_in(dir) {
        Found::Missing(l) => Err(l.detail),
        _ => Ok(()),
    }
}

/// [`helpers`] for the folder `dir`: made if it isn't there, a small file written and removed.
pub fn helpers_in(dir: &std::path::Path) -> Found {
    let shown = dir.display();
    if let Err(e) = std::fs::create_dir_all(dir) {
        return Lack::missing("not-writable", format!("{shown} can't be made: {e}"));
    }
    let probe = dir.join(format!(".mdm-write-check-{}", std::process::id()));
    if let Err(e) = std::fs::write(&probe, b"MDM") {
        return Lack::missing("not-writable", format!("{shown} takes no file: {e}"));
    }
    let _ = std::fs::remove_file(&probe);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if crate::unix::mounted_noexec(dir) == Some(true) {
        return Lack::missing(
            "noexec",
            format!("{shown} is on a drive mounted noexec: no program runs from it"),
        );
    }
    Found::Ok(format!("{shown} can be used"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn need(id: &str) -> &'static Need {
        NEEDS.iter().find(|n| n.id == id).unwrap()
    }

    fn ok() -> Found {
        Found::Ok("here".into())
    }

    #[test]
    fn codes_are_distinct_and_not_the_others() {
        let mut codes: Vec<u8> = NEEDS.iter().map(|n| n.code).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), NEEDS.len());
        assert!(!codes.contains(&OK) && !codes.contains(&UNFINISHED));
        // Not 1 (a Rust error) nor 101 (a panic): setup would take those for a need.
        assert!(!codes.contains(&1) && !codes.contains(&101));
        let mut ids: Vec<&str> = NEEDS.iter().map(|n| n.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), NEEDS.len());
        // Ids are single words in the line.
        assert!(
            NEEDS
                .iter()
                .all(|n| n.id.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
        );
    }

    #[test]
    fn all_there_is_zero() {
        let results: Vec<_> = NEEDS.iter().map(|n| (n, ok())).collect();
        assert_eq!(code(&results), OK);
        assert_eq!(
            line(&results, OK),
            "mdm-self-check/1 code=0 missing= runtime=ok libraries=ok renderer=ok helpers=ok"
        );
    }

    #[test]
    fn skipped_counts_as_there() {
        let results = vec![
            (need("runtime"), Found::Skipped("not here")),
            (need("renderer"), ok()),
        ];
        assert_eq!(code(&results), OK);
    }

    #[test]
    fn one_missing_gives_its_code() {
        let results = vec![
            (need("runtime"), ok()),
            (need("libraries"), Found::Skipped("not here")),
            (need("renderer"), Lack::missing("missing", "no adapter")),
        ];
        assert_eq!(code(&results), 12);
        assert_eq!(
            line(&results, 12),
            "mdm-self-check/1 code=12 missing=renderer runtime=ok libraries=skipped renderer=missing"
        );
    }

    #[test]
    fn the_first_missing_wins_and_all_are_listed() {
        let results = vec![
            (need("runtime"), Lack::missing("missing", "x")),
            (need("libraries"), ok()),
            (need("renderer"), Lack::missing("missing", "y")),
        ];
        assert_eq!(code(&results), 10);
        assert!(line(&results, 10).contains(" missing=runtime,renderer "));
    }

    #[test]
    fn unknown_is_unfinished_but_missing_comes_first() {
        let unknown = vec![
            (need("runtime"), ok()),
            (need("renderer"), Found::Unknown("slow".into())),
        ];
        assert_eq!(code(&unknown), UNFINISHED);
        let both = vec![
            (need("runtime"), Lack::missing("missing", "x")),
            (need("renderer"), Found::Unknown("slow".into())),
        ];
        assert_eq!(code(&both), 10);
    }

    #[test]
    fn test_variable() {
        assert_eq!(Forced::parse(None), Forced::default());
        assert_eq!(Forced::parse(Some("")), Forced::default());
        assert_eq!(
            Forced::parse(Some(" Renderer, runtime;nonsense ")),
            Forced {
                missing: vec!["renderer".into(), "runtime".into()],
                cannot_start: false
            }
        );
        assert!(Forced::parse(Some("cannot-start")).cannot_start);
    }

    #[test]
    fn a_hanging_check_doesnt_hold() {
        fn hangs() -> Found {
            std::thread::sleep(Duration::from_secs(60));
            Found::Ok(String::new())
        }
        let started = Instant::now();
        let found = within(Instant::now() + Duration::from_millis(50), hangs);
        assert!(matches!(found, Found::Unknown(_)));
        assert!(started.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn a_failing_check_is_unknown() {
        fn fails() -> Found {
            panic!("on purpose")
        }
        let found = within(Instant::now() + Duration::from_secs(30), fails);
        assert_eq!(found, Found::Unknown("the check failed".into()));
    }

    #[test]
    fn every_row_is_asked_somewhere_and_the_renderer_not_at_start() {
        assert!(NEEDS.iter().all(|n| n.at_start || n.in_self_check));
        assert!(!need("renderer").at_start);
        // What needs the data folder never runs in --self-check.
        assert!(!need("helpers").in_self_check);
    }

    #[test]
    fn a_usable_helpers_folder_is_made_and_left_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("data").join("tools");
        assert!(matches!(helpers_in(&dir), Found::Ok(_)));
        assert!(dir.is_dir());
        // The probe file is gone.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn a_helpers_folder_that_cant_be_made_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        // A file where the folder's parent should be: nothing can be made under it.
        let file = tmp.path().join("data");
        std::fs::write(&file, b"not a folder").unwrap();
        match helpers_in(&file.join("tools")) {
            Found::Missing(l) => assert_eq!(l.cause, "not-writable"),
            f => panic!("{f:?}"),
        }
    }

    /// The checks that open no device answer on any computer (what they find depends on it).
    #[test]
    fn checks_answer() {
        for n in ["runtime", "libraries"].map(need) {
            let found = within(Instant::now() + WITHIN, n.check);
            assert!(!matches!(found, Found::Unknown(_)), "{}: {found:?}", n.id);
        }
    }
}
