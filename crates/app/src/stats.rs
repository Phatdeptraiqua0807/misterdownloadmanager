//! MDM's own statistics record (#2434): one line for each download that finished, failed or
//! was removed before it finished, in `statistics.jsonl` in MDM's data folder. The Statistics
//! window (statswin.rs) reads it, so its history stays after downloads leave the list. It
//! never leaves the computer: nothing here sends anything anywhere.
//!
//! A line is one JSON object (`{"at":…,"outcome":"finished",…}`), written whole at the end of
//! the file. A line that can't be read (cut short by a crash, edited by hand) is skipped and
//! counted; the lines around it still count.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{Datelike, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};

/// The record's file name, in MDM's data folder.
pub const FILE: &str = "statistics.jsonl";

/// How a download's run ended, as the record keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Finished,
    Failed,
    /// Removed from the list before it finished, with something downloaded.
    Cancelled,
}

/// What kind of download it was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    File,
    Video,
    Torrent,
    Ftp,
    Gallery,
}

impl Kind {
    /// Every kind, in the window's order.
    pub const ALL: [Kind; 5] = [
        Kind::File,
        Kind::Video,
        Kind::Torrent,
        Kind::Ftp,
        Kind::Gallery,
    ];

    /// Its name in the window.
    pub fn label(self) -> &'static str {
        match self {
            // i18n: Statistics window: a kind of download: an ordinary file from a web address
            Kind::File => crate::i18n::t("Files"),
            // i18n: Statistics window: a kind of download: videos from a page (yt-dlp)
            Kind::Video => crate::i18n::t("Videos"),
            // i18n: Statistics window: a kind of download: torrents and magnet links
            Kind::Torrent => crate::i18n::t("Torrents"),
            // i18n: Statistics window: a kind of download: from an FTP server
            Kind::Ftp => crate::i18n::t("FTP"),
            // i18n: Statistics window: a kind of download: image galleries (gallery-dl)
            Kind::Gallery => crate::i18n::t("Galleries"),
        }
    }
}

/// One line of the record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// When it ended, Unix seconds.
    pub at: i64,
    pub outcome: Outcome,
    /// Bytes downloaded: a finished download's size, else what it had.
    #[serde(default)]
    pub bytes: u64,
    /// Its active downloading time, milliseconds (#2116): only while it received data. None
    /// when unknown (a download from before the time was kept).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_ms: Option<u64>,
    /// Its server's host name only, never its address (addresses carry tokens); empty for a
    /// torrent and for a download from a private browser window.
    #[serde(default)]
    pub host: String,
    /// Its category's key ([`crate::model::Category::key`]).
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub kind: Kind,
    /// Why it failed, as a short key ([`reason_of`]): `http-404`, `network`, `disk` …
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl Entry {
    /// The line for `item`, which just ended as `outcome` at `at` (Unix seconds).
    pub fn of(item: &crate::model::Item, outcome: Outcome, at: i64) -> Entry {
        let kind = if item.torrent.is_some() || item.remote.is_some() {
            Kind::Torrent
        } else if item.video.is_some() {
            Kind::Video
        } else if item.gallery.is_some() {
            Kind::Gallery
        } else if matches!(item.url.scheme(), "ftp" | "ftps" | "sftp") {
            Kind::Ftp
        } else {
            Kind::File
        };
        let host = if kind == Kind::Torrent || item.is_private_window() {
            String::new()
        } else {
            let h = item.url.host_str().unwrap_or_default();
            h.strip_prefix("www.").unwrap_or(h).to_ascii_lowercase()
        };
        let bytes = match outcome {
            Outcome::Finished => item.size.unwrap_or(item.downloaded).max(item.downloaded),
            _ => item.downloaded,
        };
        Entry {
            at,
            outcome,
            bytes,
            active_ms: item.active_ms,
            host,
            category: item.category.key().into_owned(),
            kind,
            reason: (outcome == Outcome::Failed)
                .then(|| reason_of(item.snap.as_ref().and_then(|s| s.failure.as_ref())).to_owned()),
        }
    }
}

/// A failure's short key, kept in the record (stable, never translated, never an address).
pub fn reason_of(failure: Option<&mdm_engine::Error>) -> String {
    use mdm_engine::Error as E;
    match failure {
        Some(E::Status(code)) => format!("http-{}", code.as_u16()),
        Some(E::Throttled(..) | E::BotCheck | E::GotWebPage) => "site".into(),
        Some(E::Http(_) | E::Adapter(_)) => "network".into(),
        Some(E::FileChanged | E::BadRange(_) | E::NoRanges | E::ShortBody) => "changed".into(),
        Some(
            E::Io(_)
            | E::NoSpace { .. }
            | E::DiskFull
            | E::TooBigForDrive { .. }
            | E::InUse(_)
            | E::DestinationUnavailable(_)
            | E::DriveGone
            | E::PathTooLong(_),
        ) => "disk".into(),
        _ => "other".into(),
    }
}

/// A reason key in words, for the window.
pub fn reason_text(key: &str) -> String {
    if let Some(code) = key.strip_prefix("http-") {
        return crate::i18n::fmt(
            // i18n: Statistics window, Reliability: a failure reason: the server answered with an error code; {code} is its number (404, 503)
            crate::i18n::t("The server refused (HTTP {code})"),
            &[("code", code)],
        );
    }
    match key {
        // i18n: Statistics window, Reliability: a failure reason: the connection failed (no network, a timeout, a refused connection)
        "network" => crate::i18n::t("The connection failed"),
        // i18n: Statistics window, Reliability: a failure reason: the site sent a web page, a bot check or asked to wait
        "site" => crate::i18n::t("The site held it back"),
        // i18n: Statistics window, Reliability: a failure reason: the file on the server changed, or the server couldn't resume it
        "changed" => crate::i18n::t("The file changed on the server"),
        // i18n: Statistics window, Reliability: a failure reason: the disk (full, gone, a path too long, the file in use)
        "disk" => crate::i18n::t("A problem with the disk"),
        // i18n: Statistics window, Reliability: a failure reason none of the others
        _ => crate::i18n::t("Something else"),
    }
    .to_owned()
}

/// The record's path in MDM's data folder.
pub fn path() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join(FILE))
}

/// Adds `entries` to the record at `path`, each a line, in one write.
pub fn append(path: &Path, entries: &[Entry]) -> std::io::Result<()> {
    let mut text = String::new();
    for e in entries {
        text.push_str(&serde_json::to_string(e).map_err(std::io::Error::other)?);
        text.push('\n');
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    f.write_all(text.as_bytes())
}

/// The record's writes and resets, one at a time, and how many resets there have been: a line
/// for a download that ended before a reset, written after it, would bring the emptied record
/// back, so it is dropped instead.
static RESETS: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

/// Adds `entries` to the record off the window's thread (a disk can be slow to answer), when
/// the record is `on` (Options → General → Keep statistics of downloads): off, nothing is
/// written.
pub fn record(rt: &tokio::runtime::Handle, on: bool, entries: Vec<Entry>) {
    let Some(path) = path() else {
        return;
    };
    record_at(rt, on, path, entries);
}

/// [`record`] into the record at `path`.
fn record_at(rt: &tokio::runtime::Handle, on: bool, path: PathBuf, entries: Vec<Entry>) {
    if !on || entries.is_empty() {
        return;
    }
    let resets = *RESETS.lock().unwrap_or_else(|e| e.into_inner());
    rt.spawn_blocking(move || {
        if let Err(e) = append_unless_reset(&path, resets, &entries) {
            tracing::warn!("statistics: {} line(s) not recorded: {e}", entries.len());
        }
    });
}

/// [`append`], unless the record was reset since `resets` was read: those lines belong to
/// the statistics the user deleted.
fn append_unless_reset(path: &Path, resets: u64, entries: &[Entry]) -> std::io::Result<()> {
    let now = RESETS.lock().unwrap_or_else(|e| e.into_inner());
    if *now != resets {
        return Ok(());
    }
    append(path, entries)
}

/// Empties the record at `path` (Statistics → Reset statistics..., and turning the record off
/// with its statistics deleted): its file, by that one path, is deleted. None there already
/// is an empty record. Lines on their way to it when it is reset aren't written.
pub fn clear(path: &Path) -> std::io::Result<()> {
    let mut resets = RESETS.lock().unwrap_or_else(|e| e.into_inner());
    *resets += 1;
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Whether the record's statistics are deleted after Options was closed with OK: the record
/// was `was_on`, is `on` now, and the question that came when it was turned off was answered
/// `delete`. Turned off and kept, or not turned off at all: nothing is deleted.
pub fn delete_after_options(was_on: bool, on: bool, delete: bool) -> bool {
    was_on && !on && delete
}

/// Empties MDM's record ([`clear`] at [`path`]).
pub fn reset() -> std::io::Result<()> {
    match path() {
        Some(p) => clear(&p),
        None => Ok(()),
    }
}

/// The record as read: its lines, and how many couldn't be read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub entries: Vec<Entry>,
    pub skipped: usize,
}

/// Reads the record at `path`; none yet is an empty one.
pub fn read(path: &Path) -> std::io::Result<Record> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(parse(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Record::default()),
        Err(e) => Err(e),
    }
}

/// The record's lines: each one read on its own, an unreadable one skipped and counted.
pub fn parse(bytes: &[u8]) -> Record {
    let mut r = Record::default();
    for line in bytes.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match serde_json::from_slice::<Entry>(line) {
            Ok(e) => r.entries.push(e),
            Err(_) => r.skipped += 1,
        }
    }
    r
}

/// The window's period picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Today,
    Week,
    Month,
    Year,
    All,
}

impl Period {
    pub const ALL: [Period; 5] = [
        Period::Today,
        Period::Week,
        Period::Month,
        Period::Year,
        Period::All,
    ];

    /// Its name in the picker, in English (the picker translates it).
    pub fn label(self) -> &'static str {
        match self {
            // i18n: Statistics window: period picker: since midnight
            Period::Today => crate::i18n::mark("Today"),
            // i18n: Statistics window: period picker: today and the 6 days before
            Period::Week => crate::i18n::mark("Last 7 days"),
            // i18n: Statistics window: period picker: today and the 29 days before
            Period::Month => crate::i18n::mark("Last 30 days"),
            // i18n: Statistics window: period picker: since January 1
            Period::Year => crate::i18n::mark("This year"),
            // i18n: Statistics window: period picker: everything recorded
            Period::All => crate::i18n::mark("All time"),
        }
    }

    /// The first day it counts, `today` being today (None: from the start).
    fn first_day(self, today: NaiveDate) -> Option<NaiveDate> {
        match self {
            Period::Today => Some(today),
            Period::Week => today.checked_sub_days(chrono::Days::new(6)),
            Period::Month => today.checked_sub_days(chrono::Days::new(29)),
            Period::Year => NaiveDate::from_ymd_opt(today.year(), 1, 1),
            Period::All => None,
        }
    }

    /// Whether its chart has a bar a month (a year, all time) rather than a day.
    pub fn by_month(self) -> bool {
        matches!(self, Period::Year | Period::All)
    }
}

/// A site's line in Top sites.
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub host: String,
    pub bytes: u64,
    pub files: u64,
    /// Bytes a second over the active time of its downloads that have one.
    pub speed: Option<f64>,
}

/// What the window shows for a period.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// Data in finished downloads.
    pub bytes: u64,
    /// Downloads finished.
    pub files: u64,
    /// Time spent downloading (active time only), milliseconds.
    pub active_ms: u64,
    /// Bytes a second over the finished downloads whose active time is known.
    pub speed: Option<f64>,
    pub failed: u64,
    pub cancelled: u64,
    /// Data per day (or per month: its first day), oldest first, every day of the period.
    pub over_time: Vec<(NaiveDate, u64)>,
    /// By category key: data, files; most data first.
    pub categories: Vec<(String, u64, u64)>,
    /// By kind: data, files; in [`Kind::ALL`]'s order, the kinds with none left out.
    pub kinds: Vec<(Kind, u64, u64)>,
    /// The five sites with the most data.
    pub sites: Vec<Site>,
    /// The most common failure reasons (key, count), at most three.
    pub reasons: Vec<(String, u64)>,
    /// The largest file finished.
    pub largest: Option<u64>,
    /// The fastest finished download (bytes a second, over at least a second of active time).
    pub fastest: Option<f64>,
    /// The day with the most data.
    pub busiest: Option<(NaiveDate, u64)>,
}

impl Summary {
    /// The `period` of `entries` as of `now` (days begin at midnight in `now`'s time zone).
    pub fn of<Tz: TimeZone>(entries: &[Entry], period: Period, now: &chrono::DateTime<Tz>) -> Self {
        let tz = now.timezone();
        let today = now.date_naive();
        let day_of = |at: i64| {
            tz.timestamp_opt(at, 0)
                .earliest()
                .map(|t| t.date_naive())
                .unwrap_or(today)
        };
        let first = period.first_day(today);
        let mut s = Summary::default();
        let mut timed = (0u64, 0u64); // bytes, ms of finished downloads with a time
        let mut days: HashMap<NaiveDate, u64> = HashMap::new();
        let mut cats: HashMap<&str, (u64, u64)> = HashMap::new();
        let mut kinds: HashMap<Kind, (u64, u64)> = HashMap::new();
        let mut sites: HashMap<&str, (u64, u64, u64, u64)> = HashMap::new();
        let mut reasons: HashMap<&str, u64> = HashMap::new();
        let mut oldest = today;
        for e in entries {
            let day = day_of(e.at);
            if first.is_some_and(|f| day < f) || day > today {
                continue;
            }
            match e.outcome {
                Outcome::Failed => {
                    s.failed += 1;
                    *reasons
                        .entry(e.reason.as_deref().unwrap_or("other"))
                        .or_default() += 1;
                    continue;
                }
                Outcome::Cancelled => {
                    s.cancelled += 1;
                    continue;
                }
                Outcome::Finished => {}
            }
            oldest = oldest.min(day);
            s.bytes += e.bytes;
            s.files += 1;
            let ms = e.active_ms.unwrap_or(0);
            s.active_ms += ms;
            if ms > 0 {
                timed.0 += e.bytes;
                timed.1 += ms;
            }
            if ms >= 1000 {
                let bps = e.bytes as f64 * 1000.0 / ms as f64;
                s.fastest = Some(s.fastest.map_or(bps, |f: f64| f.max(bps)));
            }
            s.largest = Some(s.largest.map_or(e.bytes, |l| l.max(e.bytes)));
            *days.entry(day).or_default() += e.bytes;
            let c = cats.entry(e.category.as_str()).or_default();
            c.0 += e.bytes;
            c.1 += 1;
            let k = kinds.entry(e.kind).or_default();
            k.0 += e.bytes;
            k.1 += 1;
            if !e.host.is_empty() {
                let h = sites.entry(e.host.as_str()).or_default();
                h.0 += e.bytes;
                h.1 += 1;
                if ms > 0 {
                    h.2 += e.bytes;
                    h.3 += ms;
                }
            }
        }
        s.speed = (timed.1 > 0).then(|| timed.0 as f64 * 1000.0 / timed.1 as f64);
        s.busiest = days
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|(d, b)| (*d, *b));
        // Every day (or month) of the period, the empty ones too.
        let start = first.unwrap_or(oldest).min(today);
        let mut over: Vec<(NaiveDate, u64)> = Vec::new();
        let mut d = start;
        while d <= today {
            let key = if period.by_month() {
                d.with_day(1).unwrap_or(d)
            } else {
                d
            };
            let b = days.get(&d).copied().unwrap_or(0);
            match over.last_mut() {
                Some((k, sum)) if *k == key => *sum += b,
                _ => over.push((key, b)),
            }
            let Some(next) = d.succ_opt() else { break };
            d = next;
        }
        s.over_time = over;
        let mut cats: Vec<(String, u64, u64)> = cats
            .into_iter()
            .map(|(k, (b, n))| (k.to_owned(), b, n))
            .collect();
        cats.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
        s.categories = cats;
        s.kinds = Kind::ALL
            .iter()
            .filter_map(|k| kinds.get(k).map(|(b, n)| (*k, *b, *n)))
            .collect();
        let mut sites: Vec<Site> = sites
            .into_iter()
            .map(|(host, (bytes, files, tb, tms))| Site {
                host: host.to_owned(),
                bytes,
                files,
                speed: (tms > 0).then(|| tb as f64 * 1000.0 / tms as f64),
            })
            .collect();
        sites.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.host.cmp(&b.host)));
        sites.truncate(5);
        s.sites = sites;
        let mut reasons: Vec<(String, u64)> = reasons
            .into_iter()
            .map(|(k, n)| (k.to_owned(), n))
            .collect();
        reasons.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        reasons.truncate(3);
        s.reasons = reasons;
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn entry(at: i64, outcome: Outcome, bytes: u64, ms: Option<u64>, host: &str) -> Entry {
        Entry {
            at,
            outcome,
            bytes,
            active_ms: ms,
            host: host.into(),
            category: "General".into(),
            kind: Kind::File,
            reason: (outcome == Outcome::Failed).then(|| "network".into()),
        }
    }

    /// Lines appended one write at a time read back as they were, in order, after a reopen.
    #[test]
    fn appended_lines_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(FILE);
        assert_eq!(read(&p).unwrap(), Record::default(), "no record yet: empty");
        let a = entry(
            1_700_000_000,
            Outcome::Finished,
            1000,
            Some(2000),
            "example.org",
        );
        let b = entry(1_700_000_100, Outcome::Failed, 10, None, "example.net");
        append(&p, std::slice::from_ref(&a)).unwrap();
        append(&p, std::slice::from_ref(&b)).unwrap();
        let r = read(&p).unwrap();
        assert_eq!(r.entries, vec![a, b]);
        assert_eq!(r.skipped, 0);
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(text.lines().count(), 2, "one line each");
        assert!(text.ends_with('\n'));
        assert!(!text.contains("active_ms\":null"), "unknown time left out");
    }

    /// The tests that reset a record, one at a time: resets are counted for every record.
    static RESETTING: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Reset statistics... empties the record: its file is gone, it reads empty (the window
    /// shows nothing), resetting it again is fine, and the next download starts a new one.
    #[test]
    fn reset_empties_the_record() {
        let _one = RESETTING.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(FILE);
        let a = entry(1_700_000_000, Outcome::Finished, 1000, None, "example.org");
        append(&p, &[a.clone(), a.clone()]).unwrap();
        assert_eq!(read(&p).unwrap().entries.len(), 2);
        clear(&p).unwrap();
        assert!(!p.exists(), "the file is deleted");
        assert_eq!(read(&p).unwrap(), Record::default(), "nothing to show");
        let now = chrono::Utc::now();
        let s = Summary::of(&read(&p).unwrap().entries, Period::All, &now);
        assert_eq!((s.files, s.failed, s.cancelled, s.bytes), (0, 0, 0, 0));
        clear(&p).unwrap();
        // A file of the same name beside it (another folder) isn't touched.
        let other = tempfile::tempdir().unwrap();
        let q = other.path().join(FILE);
        append(&q, std::slice::from_ref(&a)).unwrap();
        clear(&p).unwrap();
        assert!(q.exists(), "only the record's own path is deleted");
        let resets = *RESETS.lock().unwrap();
        append_unless_reset(&p, resets, std::slice::from_ref(&a)).unwrap();
        assert_eq!(read(&p).unwrap().entries, vec![a]);
    }

    /// A line for a download that ended before a reset, written after it, is dropped: the
    /// emptied record stays empty.
    #[test]
    fn a_line_from_before_a_reset_is_dropped() {
        let _one = RESETTING.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(FILE);
        let a = entry(1_700_000_000, Outcome::Failed, 5, None, "example.org");
        let before = *RESETS.lock().unwrap();
        clear(&p).unwrap();
        append_unless_reset(&p, before, std::slice::from_ref(&a)).unwrap();
        assert!(!p.exists(), "nothing written after the reset");
    }

    /// Off (Options → General), nothing is written; on, the lines are.
    #[test]
    fn off_writes_nothing() {
        let _one = RESETTING.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(FILE);
        let a = entry(
            1_700_000_000,
            Outcome::Finished,
            1000,
            Some(10),
            "example.org",
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        record_at(rt.handle(), false, p.clone(), vec![a.clone()]);
        // The blocking pool's work is done when the runtime shuts down.
        rt.shutdown_timeout(std::time::Duration::from_secs(30));
        assert!(!p.exists(), "off: no record at all");
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        record_at(rt.handle(), true, p.clone(), vec![a.clone()]);
        rt.shutdown_timeout(std::time::Duration::from_secs(30));
        assert_eq!(read(&p).unwrap().entries, vec![a], "on: written");
    }

    /// Turning the record off in Options and answering Yes (delete) deletes the file; No keeps
    /// it; leaving it on, or turning it on, deletes nothing.
    #[test]
    fn turning_off_deletes_only_when_asked() {
        let _one = RESETTING.lock().unwrap_or_else(|e| e.into_inner());
        let a = entry(1_700_000_000, Outcome::Finished, 1000, None, "example.org");
        for (was_on, on, delete, gone) in [
            (true, false, true, true),
            (true, false, false, false),
            (true, true, true, false),
            (false, true, true, false),
            (false, false, true, false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let p = dir.path().join(FILE);
            append(&p, std::slice::from_ref(&a)).unwrap();
            if delete_after_options(was_on, on, delete) {
                clear(&p).unwrap();
            }
            assert_eq!(!p.exists(), gone, "{was_on} -> {on}, delete: {delete}");
        }
    }

    /// A line cut short (a crash mid-write), a line edited into nonsense and a line of an
    /// unknown outcome are skipped and counted; every good line around them still counts, and
    /// a line from a newer MDM with fields this one doesn't know reads.
    #[test]
    fn unreadable_lines_are_skipped_and_counted() {
        let good = serde_json::to_string(&entry(5, Outcome::Finished, 7, None, "a.org")).unwrap();
        let text = format!(
            "{good}\n{{\"at\":6,\"outcome\":\"fin\nnot json at all\r\n\n{{\"at\":7,\"outcome\":\"exploded\"}}\n{{\"at\":8,\"outcome\":\"cancelled\",\"bytes\":3,\"new_field\":1}}\r\n{good}"
        );
        let r = parse(text.as_bytes());
        assert_eq!(r.skipped, 3);
        assert_eq!(r.entries.len(), 3);
        assert_eq!(r.entries[1].outcome, Outcome::Cancelled);
        assert_eq!(r.entries[1].bytes, 3);
        assert_eq!(
            r.entries[1].kind,
            Kind::File,
            "missing fields take their default"
        );
        // Not UTF-8 at all: skipped too.
        assert_eq!(parse(b"\xff\xfe\n").skipped, 1);
    }

    /// The window's sums for a period: finished data, files, active time and the average
    /// speed over the timed ones; failed and cancelled counted apart; days before the period
    /// and after today left out; every day of the period in the chart.
    #[test]
    fn sums_for_a_period() {
        let tz = FixedOffset::east_opt(3600).unwrap();
        let now = tz.with_ymd_and_hms(2026, 12, 11, 23, 0, 0).unwrap();
        let day = |d: u32, h: u32| {
            tz.with_ymd_and_hms(2026, 12, d, h, 0, 0)
                .unwrap()
                .timestamp()
        };
        let mut v = vec![
            entry(
                day(11, 0),
                Outcome::Finished,
                4_000_000,
                Some(2_000),
                "example.org",
            ),
            entry(
                day(11, 22),
                Outcome::Finished,
                1_000_000,
                None,
                "example.org",
            ),
            entry(
                day(10, 12),
                Outcome::Finished,
                6_000_000,
                Some(1_000),
                "example.net",
            ),
            entry(day(9, 12), Outcome::Failed, 10, None, "example.net"),
            entry(day(9, 13), Outcome::Cancelled, 500, Some(10), "example.net"),
            // Before the week.
            entry(
                day(1, 12),
                Outcome::Finished,
                99_000_000,
                Some(1_000),
                "old.example",
            ),
        ];
        v[1].category = "Video".into();
        v[1].kind = Kind::Video;
        let today = Summary::of(&v, Period::Today, &now);
        assert_eq!((today.bytes, today.files), (5_000_000, 2));
        assert_eq!(today.speed, Some(2_000_000.0), "only the timed one's speed");
        assert_eq!(today.over_time.len(), 1);
        let week = Summary::of(&v, Period::Week, &now);
        assert_eq!((week.bytes, week.files), (11_000_000, 3));
        assert_eq!(week.active_ms, 3_000);
        assert_eq!(week.speed, Some(10_000_000.0 * 1000.0 / 3_000.0));
        assert_eq!((week.failed, week.cancelled), (1, 1));
        assert_eq!(week.reasons, vec![("network".to_owned(), 1)]);
        assert_eq!(week.over_time.len(), 7);
        assert_eq!(week.over_time.iter().map(|d| d.1).sum::<u64>(), 11_000_000);
        assert_eq!(
            week.over_time.last(),
            Some(&(NaiveDate::from_ymd_opt(2026, 12, 11).unwrap(), 5_000_000))
        );
        assert_eq!(week.largest, Some(6_000_000));
        assert_eq!(week.fastest, Some(6_000_000.0));
        assert_eq!(
            week.busiest,
            Some((NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(), 6_000_000))
        );
        assert_eq!(
            week.categories,
            vec![
                ("General".to_owned(), 10_000_000, 2),
                ("Video".to_owned(), 1_000_000, 1)
            ]
        );
        assert_eq!(
            week.kinds,
            vec![(Kind::File, 10_000_000, 2), (Kind::Video, 1_000_000, 1)]
        );
        assert_eq!(week.sites[0].host, "example.net");
        assert_eq!(week.sites[0].speed, Some(6_000_000.0));
        assert_eq!(week.sites[1].host, "example.org");
        assert_eq!(week.sites[1].files, 2);
        assert_eq!(week.sites[1].speed, Some(2_000_000.0));
        let all = Summary::of(&v, Period::All, &now);
        assert_eq!(all.bytes, 110_000_000);
        assert_eq!(all.over_time.len(), 1, "one month, by month");
        let month = Summary::of(&v, Period::Month, &now);
        assert_eq!(month.over_time.len(), 30);
        assert_eq!(month.bytes, 110_000_000);
    }

    /// Midnight is the time zone's: a download at 00:30 local (23:30 UTC the day before)
    /// counts for today.
    #[test]
    fn days_begin_at_local_midnight() {
        let tz = FixedOffset::east_opt(3600).unwrap();
        let now = tz.with_ymd_and_hms(2026, 12, 11, 9, 0, 0).unwrap();
        let at = tz
            .with_ymd_and_hms(2026, 12, 11, 0, 30, 0)
            .unwrap()
            .timestamp();
        let v = vec![entry(at, Outcome::Finished, 1, None, "")];
        assert_eq!(Summary::of(&v, Period::Today, &now).files, 1);
        let utc = now.with_timezone(&chrono::Utc);
        assert_eq!(Summary::of(&v, Period::Today, &utc).files, 0);
    }

    /// Nothing recorded: zeros, no speed, no records, and a chart of empty days.
    #[test]
    fn empty_record() {
        let now = chrono::Utc.with_ymd_and_hms(2026, 12, 11, 9, 0, 0).unwrap();
        let s = Summary::of(&[], Period::Week, &now);
        assert_eq!((s.bytes, s.files, s.failed), (0, 0, 0));
        assert_eq!(s.speed, None);
        assert_eq!(s.largest, None);
        assert_eq!(s.busiest, None);
        assert_eq!(s.over_time.len(), 7);
        assert!(Summary::of(&[], Period::All, &now).over_time.len() == 1);
    }
}
