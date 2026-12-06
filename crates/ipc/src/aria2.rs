//! What the aria2-compatible RPC server (#2171, crates/aria2) asks the app, and the app's answers:
//! the downloads as aria2's programs see them, an add with aria2's options already read, and the
//! actions on downloads by GID. Sent inside the app's own process only ([`crate::Command::aria2`]
//! is never read from a request line), each answered with one [`Answer`] as JSON.
//!
//! A GID is aria2's name for a download: 16 hexadecimal digits. The app keeps the GID an aria2
//! program's add got with that download (saved with the list, so it survives a restart); every
//! other download's GID is made from its id ([`gid_of`]).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A question to the app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ask {
    /// Every download as aria2 sees it ([`Answer::Snapshot`]).
    List,
    /// Add a download ([`Answer::Gid`]).
    Add(Box<Add>),
    /// Act on downloads by GID ([`Answer::Acted`]); [`Act::PauseAll`], [`Act::UnpauseAll`] and
    /// [`Act::Purge`] take no GID.
    Act { act: Act, gids: Vec<String> },
    /// Change a download's options (`gid`), or the global ones (None) ([`Answer::Ok`]).
    Change { gid: Option<String>, change: Change },
}

/// An add, its aria2 options read and checked by the server.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Add {
    /// The GID it gets (the program's `gid` option, else a new random one), not in use.
    pub gid: String,
    /// The address: http(s), ftp(s) or a magnet link (none with `torrent`).
    pub uri: Option<String>,
    /// A .torrent file's bytes (`aria2.addTorrent`).
    pub torrent: Option<Vec<u8>>,
    /// `dir`: the folder, absolute; None: the category's.
    pub dir: Option<PathBuf>,
    /// `out`: the file's name (the app keeps a plain name of it).
    pub out: Option<String>,
    /// `header`: (name, value) each.
    pub headers: Vec<(String, String)>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    /// `split` / `max-connection-per-server`: its connections (the app keeps them within its
    /// limits).
    pub connections: Option<u32>,
    /// `all-proxy` (or `http-proxy`, `https-proxy`): "" none (direct), else an address.
    pub proxy: Option<String>,
    /// `max-download-limit`, bytes/s (None: no limit of its own).
    pub limit: Option<u64>,
    /// `pause`: added paused, not started.
    pub pause: bool,
    /// `select-file`: a torrent's files to download, from 0 (None: every file).
    pub select: Option<Vec<usize>>,
    /// `checksum`, as the command line's `--checksum` takes it (`sha256:…`).
    pub checksum: Option<String>,
    /// The call came from this computer (127.0.0.1): `dir` may be any folder. From the local
    /// network it must be one of MDM's download folders, or inside one.
    pub local: bool,
}

/// An action on downloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Act {
    /// `aria2.pause` / `forcePause`: a running download stops, a waiting one doesn't start.
    Pause,
    /// `aria2.unpause`: a paused download starts again.
    Unpause,
    /// `aria2.remove` / `forceRemove`: off MDM's list, its file kept (a running one is stopped
    /// first); its result stays, `removed`, until purged.
    Remove,
    /// `aria2.removeDownloadResult`: a finished, failed or removed download no longer shown to
    /// aria2's programs (MDM's list keeps a finished or failed one).
    Forget,
    /// `aria2.pauseAll` / `forcePauseAll`.
    PauseAll,
    /// `aria2.unpauseAll`.
    UnpauseAll,
    /// `aria2.purgeDownloadResult`: [`Act::Forget`] for every finished, failed or removed one.
    Purge,
}

/// Options changed with `aria2.changeOption` (one download) or `aria2.changeGlobalOption`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// `max-download-limit` (one download) or `max-overall-download-limit` (all together),
    /// bytes/s: Some(0) no limit.
    pub limit: Option<u64>,
    /// `split` / `max-connection-per-server` (one download): its connections from its next start.
    pub connections: Option<u32>,
    /// `max-concurrent-downloads` (global): the main queue's downloads at once.
    pub max_concurrent: Option<u32>,
}

/// The app's answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Answer {
    Snapshot(Snapshot),
    Gid(String),
    Acted(Acted),
    Ok,
    /// Refused, and why (aria2's error message).
    Error(String),
}

/// What an action did: the GIDs it acted on, and those it didn't, with why.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acted {
    pub done: Vec<String>,
    pub skipped: Vec<(String, String)>,
}

/// Every download as aria2 sees it, and the global numbers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// In the list's order (the waiting ones in the order they start).
    pub rows: Vec<Row>,
    pub global: Global,
}

/// aria2's statuses.
pub const STATUSES: [&str; 6] = [
    "active", "waiting", "paused", "error", "complete", "removed",
];

/// One download.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub gid: String,
    /// Its id in MDM's list; None while a torrent's files are looked up, and once removed.
    pub id: Option<u64>,
    /// One of [`STATUSES`].
    pub status: String,
    /// Its address, without a password (a torrent's magnet link).
    pub uri: String,
    /// The folder it is saved in, and its file (a torrent's folder).
    pub dir: String,
    pub path: String,
    /// Its file's name (a torrent's name).
    pub name: String,
    /// Bytes: its size (0 while unknown) and what is there.
    pub total: u64,
    pub done: u64,
    /// Bytes per second.
    pub speed: u64,
    pub up_speed: u64,
    /// Bytes a torrent sent to peers.
    pub uploaded: u64,
    /// Servers' connections, or a torrent's peers.
    pub connections: u32,
    /// Why it failed (`error`).
    pub error: Option<String>,
    /// aria2's code for that failure (its exit statuses: 1 unknown, 2 time-out, 3 not found,
    /// 6 network, 9 disk full, 19 name not resolved, 24 not authorized…).
    pub error_code: u8,
    /// Its own speed limit, bytes/s.
    pub limit: Option<u64>,
    /// Its connections (its own number, else Options').
    pub connections_set: u32,
    pub torrent: Option<TorrentRow>,
}

/// A torrent's part of a [`Row`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TorrentRow {
    /// Its info hash, 40 hexadecimal digits.
    pub hash: String,
    pub name: String,
    /// Its files, as last seen (none while unknown): path in the torrent, size, chosen.
    pub files: Vec<(String, u64, bool)>,
    /// It has every chosen piece (it shares only).
    pub seeder: bool,
    /// Its files are still being looked up (a magnet link).
    pub metadata: bool,
}

/// The global numbers and options.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Global {
    /// Bytes per second, every download together.
    pub speed: u64,
    pub up_speed: u64,
    /// The folder a new download goes to by default (General's).
    pub dir: String,
    /// The main queue's downloads at once.
    pub max_concurrent: u32,
    /// The limit for every download together, bytes/s (0: none).
    pub limit: u64,
    /// Options' connections for a new download, and the most a download may have.
    pub connections: u32,
    pub max_connections: u32,
    /// MDM's version.
    pub version: String,
}

/// The start of the GIDs [`gid_of`] makes ("mdm"): never one a program chooses.
pub const OWN_GIDS: &str = "6d646d";

/// The GID of download `id` when no aria2 program gave it one: [`OWN_GIDS`] and the id in ten
/// hexadecimal digits.
pub fn gid_of(id: u64) -> String {
    format!("{OWN_GIDS}{:010x}", id & 0xff_ffff_ffff)
}

/// A GID as aria2 writes one: 16 hexadecimal digits, lower case, not all zeros.
pub fn is_gid(s: &str) -> bool {
    s.len() == 16
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && s != "0000000000000000"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gids_from_ids_are_gids() {
        assert_eq!(gid_of(3), "6d646d0000000003");
        assert!(is_gid(&gid_of(u64::from(u32::MAX) * 200)));
        assert!(!is_gid("6D646D0000000003"));
        assert!(!is_gid("0000000000000000"));
        assert!(!is_gid("6d646d00000000"));
    }

    #[test]
    fn answers_go_as_json_and_back() {
        let a = Answer::Snapshot(Snapshot {
            rows: vec![Row {
                gid: gid_of(1),
                status: "active".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        let line = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<Answer>(&line).unwrap(), a);
    }
}
