//! Automatic reports (#2707): for a user who agreed once, a crash, freeze or internal error is
//! sent as a small structured report to MDM's crash relay (services/crash-relay), which files it
//! on GitHub as a bot, one issue per signature. MDM holds no token or secret.
//!
//! Only what is in [`Payload`] leaves the computer, and the report window's "See what's sent"
//! shows it as sent ([`Payload::pretty`]): the signature, the kind, MDM's version and build, the
//! system's name, version and processor, what draws, and the stack as modules, offsets and MDM's
//! own function names. Never the text report, the log, the dump, paths, addresses, file names,
//! the computer's or the user's name. The user's optional note goes to the relay's private store,
//! never to GitHub. The relay checks all of it again (validate.js), so the two must agree: a
//! payload this module makes is one the relay accepts.
//!
//! A report waits in `crashes/outbox/` until the relay has answered, so one made offline goes
//! out at a later start.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::protocol::Kind;
use crate::report::{Made, trimmed_function};

/// Where reports go. `MDM_CRASH_RELAY_URL` overrides it (tests: a relay on 127.0.0.1).
pub const RELAY_URL: &str = "https://crash.misterdownloadmanager.com/v1/report";

pub fn relay_url() -> String {
    std::env::var("MDM_CRASH_RELAY_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| RELAY_URL.to_owned())
}

pub const SCHEMA: u32 = 1;
const MAX_FRAMES: usize = 48;
pub const MAX_NOTE: usize = 1000;
/// Reports older than this in the outbox are dropped unsent.
const OUTBOX_DAYS: u64 = 30;
/// A report the relay couldn't take (offline, busy, no answer) is tried this many times (at
/// each start, and when a report window closes), then dropped unsent.
pub const MAX_TRIES: u32 = 10;
/// How long one report's answer is waited for; past it, it is tried again later.
const SEND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// How many filed reports [`reported`] remembers.
const REPORTED_KEPT: usize = 20;

/// Everything an automatic report sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Payload {
    pub schema: u32,
    /// Random, per report: the relay drops a report it has seen.
    pub id: String,
    /// `crash`, `freeze` or `panic`.
    pub kind: String,
    pub signature: String,
    pub mdm: Mdm,
    pub os: Os,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub renderer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freeze: Option<FreezeInfo>,
    pub frames: Vec<SentFrame>,
    /// The user's own words: kept privately by the relay, never posted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mdm {
    pub version: String,
    pub build: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Os {
    pub name: String,
    pub version: String,
    pub arch: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FreezeInfo {
    pub seconds: u64,
    pub verdict: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SentFrame {
    pub module: String,
    pub offset: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
}

/// Why a report isn't sent automatically (the browser's way stays).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotSent {
    /// An exit nothing caught: only saved, never reported.
    Kind,
    /// A build that isn't a release (between releases, or from source): the relay knows only
    /// releases' functions.
    NotARelease,
    /// Something in it isn't of the shape the relay takes (said why, for the log).
    Shape(&'static str),
}

impl Payload {
    /// As "See what's sent" shows it: exactly what goes, indented.
    pub fn pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// With the user's note (trimmed, control characters out, at most [`MAX_NOTE`] characters);
    /// none when it is empty.
    pub fn with_note(mut self, note: &str) -> Payload {
        let clean: String = note
            .chars()
            .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
            .take(MAX_NOTE)
            .collect();
        let clean = clean.trim();
        self.note = (!clean.is_empty()).then(|| clean.to_owned());
        self
    }
}

/// The automatic report for `made`, or why there is none. `release`: the build is a published
/// release (not a pre-release, not built from source).
pub fn payload(made: &Made, id: &str, release: bool) -> Result<Payload, NotSent> {
    let kind = match made.kind {
        Kind::Crash => "crash",
        Kind::Freeze => "freeze",
        Kind::Panic => "panic",
        Kind::Exit => return Err(NotSent::Kind),
    };
    if !release {
        return Err(NotSent::NotARelease);
    }
    let session = made.notes.session.clone().unwrap_or_default();
    let version = session.version.trim().to_owned();
    if !is_version(&version) {
        return Err(NotSent::Shape("version"));
    }
    let build: String = session
        .commit
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .take(40)
        .collect::<String>()
        .to_ascii_lowercase();
    if build.len() < 7 {
        return Err(NotSent::Shape("build"));
    }
    let name = match session.os.as_str() {
        n @ ("Windows" | "Linux" | "macOS" | "Android") => n.to_owned(),
        _ => return Err(NotSent::Shape("system")),
    };
    let arch = match session.arch.as_str() {
        a @ ("x86_64" | "aarch64" | "x86" | "arm") => a.to_owned(),
        _ => return Err(NotSent::Shape("processor")),
    };
    let frames = frames(made.key_frames());
    // A panic's place in the source as a Windows build writes it ("crates\app\src\list.rs:120")
    // goes with forward slashes: the relay takes no `\`, and one problem keeps one signature on
    // every system.
    let signature = if kind == "panic" {
        made.signature.replace('\\', "/")
    } else {
        made.signature.clone()
    };
    if !signature_fits(kind, &signature, &frames) {
        return Err(NotSent::Shape("signature"));
    }
    let p = Payload {
        schema: SCHEMA,
        id: id.to_owned(),
        kind: kind.to_owned(),
        signature,
        mdm: Mdm { version, build },
        os: Os {
            name,
            // Text shaped like a path or an address is no system's name: left out whole, not
            // scrubbed into words.
            version: if looks_personal(&session.os_version) {
                String::new()
            } else {
                plain(&session.os_version, OS_CHARS, 80)
            },
            arch,
        },
        renderer: renderer(&session.renderer),
        freeze: (made.kind == Kind::Freeze).then(|| FreezeInfo {
            seconds: made
                .notes
                .freeze
                .as_ref()
                .map_or(0, |f| f.seconds.min(86_400)),
            verdict: made.freeze_verdict().to_owned(),
        }),
        frames,
        note: None,
    };
    if public_texts(&p).any(looks_personal) {
        return Err(NotSent::Shape("personal"));
    }
    Ok(p)
}

/// The stack as sent: module file names and offsets, and MDM's own functions' names. It stops
/// at the first frame without a module or past 4 GB (an unwinder's guess), and at 48 frames.
fn frames(stack: &[crate::analyze::Frame]) -> Vec<SentFrame> {
    let mut out = Vec::new();
    for f in stack.iter().take(MAX_FRAMES) {
        let Some(module) = f.module.as_deref().map(file_name) else {
            break;
        };
        if !is_module(module) || f.offset > u64::from(u32::MAX) {
            break;
        }
        // Only MDM's own programs' functions: the relay checks them against the release; the
        // system's are left as module and offset.
        let function = f
            .function
            .as_deref()
            .filter(|_| {
                module
                    .to_ascii_lowercase()
                    .starts_with("misterdownloadmanager")
            })
            .map(trimmed_function)
            .filter(|n| is_function(n));
        out.push(SentFrame {
            module: module.to_owned(),
            offset: f.offset,
            function,
        });
    }
    out
}

fn file_name(m: &str) -> &str {
    m.rsplit(['/', '\\']).next().unwrap_or(m)
}

/// `0.6.0`, `0.6.0-pre.2`.
fn is_version(v: &str) -> bool {
    let (main, pre) = match v.split_once('-') {
        Some((m, p)) => (m, Some(p)),
        None => (v, None),
    };
    let nums: Vec<&str> = main.split('.').collect();
    let num = |s: &str| !s.is_empty() && s.len() <= 3 && s.chars().all(|c| c.is_ascii_digit());
    nums.len() == 3
        && nums.iter().all(|n| num(n))
        && pre.is_none_or(|p| {
            p.split_once('.').is_some_and(|(w, n)| {
                !w.is_empty() && w.len() <= 8 && w.chars().all(|c| c.is_ascii_lowercase()) && num(n)
            })
        })
}

/// A module's file name: `[A-Za-z0-9_][A-Za-z0-9_.+-]{0,63}` (validate.js MODULE).
fn is_module(m: &str) -> bool {
    let mut c = m.chars();
    m.len() <= 64
        && c.next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && c.all(|c| c.is_ascii_alphanumeric() || "_.+-".contains(c))
}

/// A function's path: plain segments joined by `::` (validate.js FUNCTION).
fn is_function(f: &str) -> bool {
    let seg = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_$.@?".contains(c))
    };
    let parts: Vec<&str> = f.split("::").collect();
    f.len() <= 200
        && parts.len() <= 16
        && parts.iter().all(|s| seg(s))
        && f.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
}

/// The signature is one the relay can tie to this stack (validate.js checkSignatureShape).
fn signature_fits(kind: &str, sig: &str, frames: &[SentFrame]) -> bool {
    if sig.len() > 200
        || !sig
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_:$.@?/+ -".contains(c))
    {
        return false;
    }
    if kind == "freeze"
        && (sig == "freeze over before the snapshot" || sig == "freeze while the computer was busy")
    {
        return true;
    }
    let Some(place) = sig.strip_prefix(&format!("{kind} in ")) else {
        return false;
    };
    if place == "unknown" || frames.iter().any(|f| f.function.as_deref() == Some(place)) {
        return true;
    }
    if let Some((m, off)) = place.split_once("+0x")
        && let Some(first) = frames.first()
        && first.module == m
        && u64::from_str_radix(off, 16).ok() == Some(first.offset)
        && off.len() <= 8
        && off
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return true;
    }
    // A panic without symbols: its place in the source ("crates/app/src/list.rs:120").
    kind == "panic"
        && !place.contains("..")
        && !place.starts_with('/')
        && place.rsplit_once(':').is_some_and(|(file, line)| {
            file.ends_with(".rs")
                && !line.is_empty()
                && line.len() <= 6
                && line.chars().all(|c| c.is_ascii_digit())
                && file
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.-/".contains(c))
        })
}

const OS_CHARS: &str = " ._()!/+,-";

/// `s` with only letters, digits and `allowed`, at most `max` characters, spaces collapsed.
fn plain(s: &str, allowed: &str, max: usize) -> String {
    let kept: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || allowed.contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    let mut out = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    out.truncate(max);
    out.trim().to_owned()
}

/// What draws, its first sentence only ("OpenGL on AMD Radeon HD 7470 (…)"), not what failed
/// before it (that part quotes driver errors).
fn renderer(r: &str) -> String {
    let head = r.split(" — ").next().unwrap_or("");
    if looks_personal(head) {
        return String::new();
    }
    plain(head, " ._()!/+,:;=-", 200)
}

fn public_texts(p: &Payload) -> impl Iterator<Item = &str> {
    [
        p.signature.as_str(),
        p.os.version.as_str(),
        p.renderer.as_str(),
    ]
    .into_iter()
    .chain(
        p.frames
            .iter()
            .flat_map(|f| [Some(f.module.as_str()), f.function.as_deref()])
            .flatten(),
    )
}

/// Text shaped like something personal: a URL, a path, an e-mail, an IP address, the home
/// folder (validate.js looksPersonal, checked here first).
pub fn looks_personal(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if s.contains("://")
        || s.contains('\\')
        || s.contains('~')
        || lower.contains("users/")
        || lower.contains("home/")
        || lower.contains("documents and settings")
    {
        return true;
    }
    // e-mail: something@something.tld
    if let Some((a, b)) = s.split_once('@')
        && a.chars().last().is_some_and(|c| c.is_ascii_alphanumeric())
        && b.split_whitespace().next().is_some_and(|d| {
            d.contains('.')
                && d.rsplit('.')
                    .next()
                    .is_some_and(|t| t.len() >= 2 && t.chars().all(|c| c.is_ascii_alphabetic()))
        })
    {
        return true;
    }
    // IPv4: four numbers of up to three digits joined by dots.
    s.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .any(|w| {
            let parts: Vec<&str> = w.split('.').collect();
            parts.len() >= 4
                && parts
                    .windows(4)
                    .any(|q| q.iter().all(|p| !p.is_empty() && p.len() <= 3))
        })
}

/// A new report's id: 128 random bits, as hex.
pub fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..2u64 {
        // A fresh RandomState holds keys from the system's random source.
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

// ---- The user's answer -------------------------------------------------------------------

/// The file that keeps the answer: its own, beside the settings, as the monitor (a process of
/// its own, while the app may run) and Options both read and write it.
fn consent_file(data: &Path) -> PathBuf {
    data.join("crash-reports.json")
}

#[derive(Serialize, Deserialize)]
struct Consent {
    send: bool,
}

/// Whether to send reports automatically: None until the user answered.
pub fn consent(data: &Path) -> Option<bool> {
    let text = std::fs::read_to_string(consent_file(data)).ok()?;
    serde_json::from_str::<Consent>(&text).ok().map(|c| c.send)
}

pub fn set_consent(data: &Path, send: bool) -> std::io::Result<()> {
    write_atomic(
        &consent_file(data),
        serde_json::to_string(&Consent { send })
            .unwrap_or_default()
            .as_bytes(),
    )
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

// ---- Sending -----------------------------------------------------------------------------

pub fn outbox(data: &Path) -> PathBuf {
    crate::monitor::crashes_dir(data).join("outbox")
}

/// Keep a report to send (sent at once by [`flush`], or at a later start when offline).
pub fn queue(data: &Path, p: &Payload) -> std::io::Result<PathBuf> {
    let path = outbox(data).join(format!("{}.json", p.id));
    write_atomic(
        &path,
        serde_json::to_string(p).unwrap_or_default().as_bytes(),
    )?;
    Ok(path)
}

/// What the relay answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Filed on GitHub (the issue's number), or a report it already had.
    Filed(Option<u64>),
    /// Kept back by the relay (not a release it knows, or its daily limit): not posted.
    Held,
    /// Refused (said why): never sent again.
    Refused(String),
    /// Not now (offline, busy, the relay down): tried again later.
    Later(String),
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    status: String,
    #[serde(default)]
    issue: Option<u64>,
    #[serde(default)]
    error: Option<String>,
}

pub async fn send(http: &reqwest::Client, url: &str, p: &Payload) -> Outcome {
    let r = match http
        .post(url)
        .header("Content-Type", "application/json")
        .body(serde_json::to_vec(p).unwrap_or_default())
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return Outcome::Later(e.to_string()),
    };
    let status = r.status().as_u16();
    let a: Option<Answer> = r
        .bytes()
        .await
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    match (status, a) {
        (200, Some(a)) if a.status == "filed" || a.status == "duplicate" => Outcome::Filed(a.issue),
        (202, _) => Outcome::Held,
        (200, Some(a)) if a.status == "held" => Outcome::Held,
        (400 | 413 | 415, a) => Outcome::Refused(
            a.and_then(|a| a.error)
                .unwrap_or_else(|| format!("HTTP {status}")),
        ),
        (s, _) => Outcome::Later(format!("HTTP {s}")),
    }
}

/// Whether reports wait in the outbox (a cheap look, before any network is set up).
pub fn waiting(data: &Path) -> bool {
    std::fs::read_dir(outbox(data)).is_ok_and(|mut d| {
        d.any(|e| e.is_ok_and(|e| e.path().extension().is_some_and(|x| x == "json")))
    })
}

/// Drop every report waiting (automatic reports were turned off: what waits isn't sent).
pub fn clear_outbox(data: &Path) {
    if let Ok(entries) = std::fs::read_dir(outbox(data)) {
        for e in entries.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The tries counted beside a waiting report (`<id>.tries`).
fn tries_file(report: &Path) -> PathBuf {
    report.with_extension("tries")
}

fn tries(report: &Path) -> u32 {
    std::fs::read_to_string(tries_file(report))
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0)
}

fn drop_report(report: &Path) {
    let _ = std::fs::remove_file(report);
    let _ = std::fs::remove_file(tries_file(report));
}

/// Send every report waiting in the outbox; each answered one leaves it. A report the relay
/// couldn't take now stays for a later try, [`MAX_TRIES`] times at most; reports older than 30
/// days are dropped unsent. The answers, by report id.
pub async fn flush(data: &Path, http: &reqwest::Client, url: &str) -> Vec<(String, Outcome)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(outbox(data)) else {
        return out;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    for path in files {
        let old = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() > OUTBOX_DAYS * 86_400);
        let p: Option<Payload> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let Some(p) = p.filter(|_| !old && tries(&path) < MAX_TRIES) else {
            drop_report(&path);
            continue;
        };
        let o = tokio::time::timeout(SEND_TIMEOUT, send(http, url, &p))
            .await
            .unwrap_or_else(|_| Outcome::Later("no answer".into()));
        if matches!(o, Outcome::Later(_)) {
            let n = tries(&path) + 1;
            if n >= MAX_TRIES {
                tracing::warn!("automatic report {}: dropped after {n} tries", p.id);
                drop_report(&path);
            } else {
                let _ = std::fs::write(tries_file(&path), n.to_string());
            }
        } else {
            drop_report(&path);
        }
        if let Outcome::Filed(Some(issue)) = o {
            remember_reported(data, &p, issue);
        }
        tracing::info!("automatic report {}: {o:?}", p.id);
        out.push((p.id, o));
    }
    out
}

/// [`flush`] for at most `limit`; None when the time ran out (a report cut off in the middle
/// waits for a later try: the relay drops a report it has already seen).
pub async fn flush_within(
    data: &Path,
    http: &reqwest::Client,
    url: &str,
    limit: std::time::Duration,
) -> Option<Vec<(String, Outcome)>> {
    tokio::time::timeout(limit, flush(data, http, url))
        .await
        .ok()
}

// ---- What was filed ----------------------------------------------------------------------

/// A report the relay filed, with its issue for the user to follow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reported {
    pub id: String,
    pub signature: String,
    pub issue: u64,
    /// When (Unix seconds).
    pub at: i64,
}

fn reported_file(data: &Path) -> PathBuf {
    crate::monitor::crashes_dir(data).join("reported.json")
}

/// The reports filed lately, the newest last.
pub fn reported(data: &Path) -> Vec<Reported> {
    std::fs::read(reported_file(data))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn remember_reported(data: &Path, p: &Payload, issue: u64) {
    let mut all = reported(data);
    all.retain(|r| r.id != p.id);
    all.push(Reported {
        id: p.id.clone(),
        signature: p.signature.clone(),
        issue,
        at: chrono::Utc::now().timestamp(),
    });
    let skip = all.len().saturating_sub(REPORTED_KEPT);
    let _ = write_atomic(
        &reported_file(data),
        serde_json::to_string(&all[skip..])
            .unwrap_or_default()
            .as_bytes(),
    );
}

/// A filed report's issue on GitHub.
pub fn issue_url(issue: u64) -> String {
    format!("https://github.com/{}/issues/{issue}", crate::github::REPO)
}

#[cfg(test)]
mod tests;
