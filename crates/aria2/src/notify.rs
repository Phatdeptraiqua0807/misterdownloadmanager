//! aria2's WebSocket notifications (`aria2.onDownloadStart`…), from two snapshots of the
//! downloads: what changed between them. MDM's engine has no aria2 events of its own, so the
//! server looks at the downloads every second while a WebSocket is open (and at once after a
//! call that changed something), and says what moved.

use std::collections::HashMap;

use mdm_ipc::aria2::Snapshot;

/// Each download's status (and whether a torrent only shares now), by GID.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen(HashMap<String, (String, bool)>);

impl Seen {
    pub fn of(s: &Snapshot) -> Seen {
        Seen(
            s.rows
                .iter()
                .map(|r| {
                    let seeder = r.torrent.as_ref().is_some_and(|t| t.seeder);
                    (r.gid.clone(), (r.status.clone(), seeder))
                })
                .collect(),
        )
    }
}

/// The notifications from `before` to `now`, as (method, GID), in the rows' order. A download
/// new since `before` that already finished or failed (a small file goes in under a second)
/// gets its start too.
pub fn diff(before: &Seen, now: &Snapshot) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for r in &now.rows {
        let seeder = r.torrent.as_ref().is_some_and(|t| t.seeder);
        let prev = before.0.get(&r.gid);
        let was = prev.map(|(s, _)| s.as_str());
        let mut say = |m: &'static str| out.push((m, r.gid.clone()));
        match (r.status.as_str(), was) {
            ("active", Some("active")) => {}
            ("active", _) => say("aria2.onDownloadStart"),
            ("paused", Some("active" | "waiting")) => say("aria2.onDownloadPause"),
            ("removed", Some("active" | "waiting" | "paused")) => say("aria2.onDownloadStop"),
            ("complete", Some("complete")) | ("error", Some("error")) => {}
            ("complete", None) => {
                say("aria2.onDownloadStart");
                say("aria2.onDownloadComplete");
            }
            ("complete", Some(_)) => say("aria2.onDownloadComplete"),
            ("error", None) => {
                say("aria2.onDownloadStart");
                say("aria2.onDownloadError");
            }
            ("error", Some(_)) => say("aria2.onDownloadError"),
            _ => {}
        }
        // A torrent that has everything and goes on sharing.
        if r.status == "active"
            && seeder
            && !prev.is_some_and(|(s, was_seeder)| s == "active" && *was_seeder)
        {
            say("aria2.onBtDownloadComplete");
        }
    }
    // Gone from the list while it wasn't done: removed.
    for (gid, (status, _)) in &before.0 {
        if matches!(status.as_str(), "active" | "waiting" | "paused")
            && !now.rows.iter().any(|r| &r.gid == gid)
        {
            out.push(("aria2.onDownloadStop", gid.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_ipc::aria2::{Row, TorrentRow};

    fn snap(rows: &[(&str, &str)]) -> Snapshot {
        Snapshot {
            rows: rows
                .iter()
                .map(|(g, s)| Row {
                    gid: (*g).into(),
                    status: (*s).into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn each_change_is_said_once() {
        let a = snap(&[
            ("a", "waiting"),
            ("b", "active"),
            ("c", "active"),
            ("d", "paused"),
            ("e", "active"),
        ]);
        let b = snap(&[
            ("a", "active"),
            ("b", "paused"),
            ("c", "complete"),
            ("d", "removed"),
            ("f", "complete"),
        ]);
        assert_eq!(
            diff(&Seen::of(&a), &b),
            vec![
                ("aria2.onDownloadStart", "a".into()),
                ("aria2.onDownloadPause", "b".into()),
                ("aria2.onDownloadComplete", "c".into()),
                ("aria2.onDownloadStop", "d".into()),
                ("aria2.onDownloadStart", "f".into()),
                ("aria2.onDownloadComplete", "f".into()),
                ("aria2.onDownloadStop", "e".into()),
            ]
        );
        // Nothing moved: nothing said.
        assert!(diff(&Seen::of(&b), &b).is_empty());
        let c = snap(&[("a", "error")]);
        assert_eq!(
            diff(&Seen::of(&b), &c)[0],
            ("aria2.onDownloadError", "a".into())
        );
    }

    #[test]
    fn a_torrent_that_goes_on_sharing() {
        let mut s = snap(&[("t", "active")]);
        s.rows[0].torrent = Some(TorrentRow::default());
        let before = Seen::of(&s);
        s.rows[0].torrent.as_mut().unwrap().seeder = true;
        assert_eq!(
            diff(&before, &s),
            vec![("aria2.onBtDownloadComplete", "t".into())]
        );
        assert!(diff(&Seen::of(&s), &s).is_empty());
    }
}
