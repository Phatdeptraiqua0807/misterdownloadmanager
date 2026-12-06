//! Automatic crash reports, the app's side (#2707; the payload, the outbox and sending are
//! mdm-crash's `auto`). The report window offers **Send automatically** beside **Send manually**:
//! it sends that report at once and keeps the answer (in `crash-reports.json`, changed in
//! Options → General), so every report after it goes by itself, with the user's note if any
//! (kept privately by the relay). Until then, or for a report that can't go automatically, the
//! report window's browser flow stays as it was. Nothing here runs on a window's thread: files
//! and the network are on threads of their own.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::Duration;

use mdm_crash::auto::{self, Outcome, Payload};
use mdm_crash::protocol::Session;

/// How long the monitor keeps sending after the report window closed.
pub const AFTER_CLOSE: Duration = Duration::from_secs(8);

/// What the report window offers for a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Send automatically (this report now, and every one after it) beside Send manually (the
    /// browser's way).
    Offer,
    /// Sent by itself when the window closes (with the note); Send manually stays.
    Auto,
    /// The browser's way only, as before automatic reports.
    Browser,
}

/// The mode for a report: `consent` as kept (None: never answered), `sendable`: the report can go
/// automatically (`auto::payload` made one).
pub fn mode(consent: Option<bool>, sendable: bool) -> Mode {
    match (sendable, consent) {
        (false, _) => Mode::Browser,
        (true, Some(true)) => Mode::Auto,
        (true, _) => Mode::Offer,
    }
}

/// What Options writes when it closes with OK: `was` as read when it opened, `ticked` its box.
/// None leaves the file as it is: never answered stays so while the box was left unticked.
pub fn options_answer(was: Option<bool>, ticked: bool) -> Option<bool> {
    (was.unwrap_or(false) != ticked).then_some(ticked)
}

/// Whether this build is a published release, the only kind the relay files (a pre-release's
/// and a build from source's functions aren't published). Test copies (MDM_CRASH_TEST=1) count
/// as one with MDM_CRASH_TEST_RELEASE=1, sending to a test relay (MDM_CRASH_RELAY_URL).
pub fn release(s: &Session) -> bool {
    let test = crate::crash::testing()
        && std::env::var_os("MDM_CRASH_TEST_RELEASE").is_some_and(|v| v == "1");
    test || is_release(s, cfg!(debug_assertions))
}

fn is_release(s: &Session, debug: bool) -> bool {
    !debug
        && !mdm_version::is_pre(&s.version)
        && s.install != mdm_tools::update::Install::Source.label()
}

/// MDM's own network (Options → Proxy / Socks and DNS, as its updates and symbols go) to the
/// relay.
fn client(url: &str) -> Option<reqwest::Client> {
    let url = url::Url::parse(url).ok()?;
    mdm_engine::http_client(&crate::settings::own_net(), &url).ok()
}

/// The settings' proxy and DNS for this process's own connections: the monitor, a process
/// without the app's settings in memory, reads them first.
pub fn use_settings_network() {
    if let Some(s) = crate::store::settings_only() {
        crate::settings::share_proxy(s.proxy());
        crate::settings::share_dns(s.dns());
    }
}

fn runtime() -> Option<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()
}

/// At each start of the monitor: what waits in the outbox goes, on a thread of its own (with
/// automatic reports off, it is dropped unsent).
pub fn flush_at_start(data: PathBuf) {
    let _ = std::thread::Builder::new()
        .name("crash outbox".into())
        .spawn(move || {
            if !auto::waiting(&data) {
                return;
            }
            match auto::consent(&data) {
                Some(true) => {}
                Some(false) => {
                    tracing::info!("automatic reports are off: the outbox is emptied");
                    auto::clear_outbox(&data);
                    return;
                }
                None => return,
            }
            use_settings_network();
            let url = auto::relay_url();
            let (Some(rt), Some(http)) = (runtime(), client(&url)) else {
                return;
            };
            rt.block_on(auto::flush(&data, &http, &url));
        });
}

/// Keep `p` in the outbox now (a report the window may still add a note to), on a thread.
pub fn keep(data: PathBuf, p: Payload) {
    let _ = std::thread::Builder::new()
        .name("crash outbox".into())
        .spawn(move || {
            if let Err(e) = auto::queue(&data, &p) {
                tracing::warn!("automatic report {}: not kept ({e})", p.id);
            }
        });
}

/// Send `p` now, on a thread; `done` gets the relay's answer for it.
pub fn send_now(data: PathBuf, p: Payload, done: impl FnOnce(Outcome) + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("crash send".into())
        .spawn(move || {
            let outcome = send_kept(&data, &p, None);
            done(outcome.unwrap_or_else(|| Outcome::Later("not sent".into())));
        });
}

/// After the report window closed (the monitor's last work): `p`, with the note as it was then,
/// joins the outbox, and the outbox is sent for [`AFTER_CLOSE`] at most. Whatever isn't
/// answered by then waits for the next start.
pub fn send_after_close(data: &Path, p: &Payload) -> Option<Outcome> {
    send_kept(data, p, Some(AFTER_CLOSE))
}

fn send_kept(data: &Path, p: &Payload, limit: Option<Duration>) -> Option<Outcome> {
    if let Err(e) = auto::queue(data, p) {
        tracing::warn!("automatic report {}: not kept ({e})", p.id);
        return None;
    }
    use_settings_network();
    let url = auto::relay_url();
    let (rt, http) = (runtime()?, client(&url)?);
    let answers = match limit {
        Some(limit) => rt.block_on(auto::flush_within(data, &http, &url, limit)),
        None => Some(rt.block_on(auto::flush(data, &http, &url))),
    };
    let Some(answers) = answers else {
        tracing::info!("automatic report {}: no answer in time, it waits", p.id);
        return None;
    };
    answers
        .into_iter()
        .find(|(id, _)| *id == p.id)
        .map(|(_, o)| o)
}

// ---- Options -----------------------------------------------------------------------------

/// The answer as Options last read it: [`NOT_READ`], or [`UNANSWERED`], [`NO`], [`YES`].
static CONSENT: AtomicU8 = AtomicU8::new(NOT_READ);
const NOT_READ: u8 = 0;
const UNANSWERED: u8 = 1;
const NO: u8 = 2;
const YES: u8 = 3;
/// The last filed report's issue (0: none), read with the answer.
static LAST_ISSUE: AtomicU64 = AtomicU64::new(0);

/// What Options shows: None until read (a moment after it opens), else the kept answer.
pub fn consent_read() -> Option<Option<bool>> {
    match CONSENT.load(Ordering::Acquire) {
        UNANSWERED => Some(None),
        NO => Some(Some(false)),
        YES => Some(Some(true)),
        _ => None,
    }
}

/// The issue of the last report the relay filed, as read with the answer.
pub fn last_issue() -> Option<u64> {
    Some(LAST_ISSUE.load(Ordering::Acquire)).filter(|n| *n > 0)
}

/// Read the answer (and the last filed report) for Options, off the window's thread: the
/// report window, another process, may have written it since the app started.
pub fn read_for_options(ctx: &egui::Context) {
    CONSENT.store(NOT_READ, Ordering::Release);
    let Some(data) = mdm_ipc::data_dir() else {
        CONSENT.store(UNANSWERED, Ordering::Release);
        return;
    };
    let ctx = ctx.clone();
    let _ = std::thread::Builder::new()
        .name("crash consent".into())
        .spawn(move || {
            let issue = auto::reported(&data).last().map_or(0, |r| r.issue);
            LAST_ISSUE.store(issue, Ordering::Release);
            CONSENT.store(
                match auto::consent(&data) {
                    None => UNANSWERED,
                    Some(false) => NO,
                    Some(true) => YES,
                },
                Ordering::Release,
            );
            ctx.request_repaint();
        });
}

/// Options' OK: keep the new answer (off the window's thread). Turned off, what waits in the
/// outbox is dropped.
pub fn save_from_options(send: bool) {
    CONSENT.store(if send { YES } else { NO }, Ordering::Release);
    let Some(data) = mdm_ipc::data_dir() else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("crash consent".into())
        .spawn(move || {
            if let Err(e) = auto::set_consent(&data, send) {
                tracing::warn!("automatic reports: the answer wasn't kept ({e})");
            }
            if !send {
                auto::clear_outbox(&data);
            }
            tracing::info!("automatic reports {}", if send { "on" } else { "off" });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Send automatically is offered for a report that can go by itself until it is chosen once;
    /// from then on every report goes by itself. A report that can't go keeps the browser's way
    /// whatever the answer.
    #[test]
    fn send_automatically_is_offered_until_chosen_and_then_kept() {
        assert_eq!(mode(None, true), Mode::Offer);
        assert_eq!(mode(Some(true), true), Mode::Auto);
        // Turned off in Options: offered again, never sent by itself.
        assert_eq!(mode(Some(false), true), Mode::Offer);
        for consent in [None, Some(true), Some(false)] {
            assert_eq!(mode(consent, false), Mode::Browser, "{consent:?}");
        }
        // Kept in the data folder, read by the next report.
        let dir = tempfile::tempdir().unwrap();
        let next = || mode(auto::consent(dir.path()), true);
        assert_eq!(next(), Mode::Offer);
        auto::set_consent(dir.path(), true).unwrap();
        assert_eq!(next(), Mode::Auto);
        auto::set_consent(dir.path(), false).unwrap();
        assert_eq!(next(), Mode::Offer);
    }

    /// Options writes only a change: OK with the box left unticked keeps "never answered".
    #[test]
    fn options_writes_only_a_change() {
        assert_eq!(options_answer(None, false), None);
        assert_eq!(options_answer(None, true), Some(true));
        assert_eq!(options_answer(Some(true), true), None);
        assert_eq!(options_answer(Some(true), false), Some(false));
        assert_eq!(options_answer(Some(false), false), None);
        assert_eq!(options_answer(Some(false), true), Some(true));
    }

    #[test]
    fn only_a_published_release_goes_by_itself() {
        use mdm_tools::update::Install;
        let s = |version: &str, install: Install| Session {
            version: version.into(),
            install: install.label().into(),
            ..Default::default()
        };
        assert!(is_release(&s("0.6.0", Install::Installer), false));
        assert!(is_release(&s("0.6.1", Install::AppImage), false));
        assert!(!is_release(&s("0.6.0-pre.2", Install::Installer), false));
        assert!(!is_release(&s("0.6.0", Install::Source), false));
        assert!(!is_release(&s("0.6.0", Install::Installer), true));
    }
}
