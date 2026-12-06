//! What a program sends MDM's aria2 RPC (`mdm_aria2::rpc`: anyone who can reach its port can
//! send it anything): a request, a batch or a multicall, read and answered with a stand-in app
//! that holds a few downloads; and the GET form's three parameters. The answer is always JSON,
//! and with no secret set nothing gets past the check to the app.
#![no_main]

use std::cell::Cell;

use libfuzzer_sys::fuzz_target;
use mdm_aria2::rpc::{Auth, Backend, Calls, Info};
use mdm_ipc::aria2::{Acted, Answer, Ask, Row, Snapshot, TorrentRow};

/// The app, played: three downloads; counts what it was asked.
struct App(Cell<u32>);

impl Backend for App {
    fn ask(&self, ask: Ask) -> Option<Answer> {
        self.0.set(self.0.get() + 1);
        Some(match ask {
            Ask::List => Answer::Snapshot(Snapshot {
                rows: ["active", "paused", "complete"]
                    .iter()
                    .enumerate()
                    .map(|(i, s)| Row {
                        gid: format!("{:016x}", i + 1),
                        id: Some(i as u64),
                        status: (*s).into(),
                        total: 3 << 20,
                        done: 1 << 20,
                        torrent: (i == 2).then(|| TorrentRow {
                            files: vec![("a".into(), 7, true), ("b".into(), 0, false)],
                            ..Default::default()
                        }),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }),
            Ask::Add(a) => Answer::Gid(a.gid),
            Ask::Act { gids, .. } => Answer::Acted(Acted {
                done: gids,
                skipped: Vec::new(),
            }),
            Ask::Change { .. } => Answer::Ok,
        })
    }
}

fuzz_target!(|data: &[u8]| {
    let info = Info::default();
    for secret in ["fuzz-secret", ""] {
        let app = App(Cell::new(0));
        let auth = Auth::new(secret, false);
        let local = data.first().is_some_and(|b| b & 1 == 0);
        let calls = Calls::new(&app, &auth, &info, local);
        let answer = calls.handle(data);
        assert!(serde_json::from_str::<serde_json::Value>(&answer).is_ok());
        if secret.is_empty() {
            assert_eq!(app.0.get(), 0);
        }
    }
    let app = App(Cell::new(0));
    let auth = Auth::new("fuzz-secret", false);
    let calls = Calls::new(&app, &auth, &info, true);
    let text = String::from_utf8_lossy(data);
    let mut parts = text.splitn(3, '&');
    let (m, i, p) = (parts.next(), parts.next(), parts.next());
    let answer = calls.handle_get(m, i, p);
    assert!(serde_json::from_str::<serde_json::Value>(&answer).is_ok());
});
