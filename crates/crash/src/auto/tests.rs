use std::io::{Read, Write};
use std::net::TcpListener;

use super::*;
use crate::analyze::{Analysis, Frame, ModuleInfo, Thread};
use crate::protocol::{Busy, Freeze, Notes, Panic, Session};
use crate::report::{Input, Made};

const HOME: &str = r"C:\Users\Someone";

fn system(module: &str, offset: u64) -> Frame {
    Frame {
        module: Some(module.into()),
        offset,
        ..Default::default()
    }
}

fn own(function: &str, offset: u64) -> Frame {
    Frame {
        function: Some(function.into()),
        file: Some(r"D:\a\mdm\crates\app\src\winui.rs".into()),
        line: Some(2088),
        module: Some("misterdownloadmanager.exe".into()),
        offset,
    }
}

fn session(os_version: &str, renderer: &str) -> Session {
    Session {
        version: "0.5.2".into(),
        commit: "605a0c7".into(),
        install: "The installer (setup.exe)".into(),
        os: "Windows".into(),
        os_version: os_version.into(),
        arch: "x86_64".into(),
        language: "ar".into(),
        dark: true,
        pid: 4242,
        exe: format!(r"{HOME}\AppData\Local\Programs\MDM\misterdownloadmanager.exe"),
        started: 1_764_700_000,
        renderer: renderer.into(),
    }
}

/// A report made as the monitor makes it (report.rs), the text included.
fn made(kind: Kind, notes: Notes, analysis: Option<Analysis>, log: Vec<String>) -> Made {
    let input = Input {
        kind: Some(kind),
        time: "2026-12-04T10:50:19Z".into(),
        notes: notes.clone(),
        analysis: analysis.as_ref(),
        log_tail: log,
        dump: Some("2026-12-04_12-49-09-freeze.dmp".into()),
    };
    let text = crate::report::text(&input, Some(Path::new(HOME)));
    let signature = crate::report::signature(kind, &input);
    Made {
        kind,
        text,
        signature,
        path: PathBuf::from("x.txt"),
        dump: None,
        analysis,
        notes,
    }
}

/// #2549 as 0.5.2 reported it: a freeze in Windows' text input, every frame the system's, the
/// last an unwinder's guess ("? + 0xfffffffffffffe"); the log full of window titles in Arabic.
fn issue_2549() -> Made {
    let renderer = "OpenGL on AMD Radeon HD 7470 (3.3.13399 Core Profile Context 15.201.1201.0) — Direct3D 12 didn't start: WGPU error: Adapter selection failed: no hardware Direct3D 12 adapter among [Direct3D 12 on Microsoft Basic Render Driver (driver 10.0.28000.3365) [software]]";
    let analysis = Analysis {
        threads: vec![Thread {
            id: 8100,
            name: Some("main".into()),
            frames: vec![
                system("CoreUIComponents.dll", 0x1aa2a),
                system("CoreUIComponents.dll", 0x1a3a7),
                system("textinputframework.dll", 0x756db),
                system("msctf.dll", 0xa64ba),
                system("user32.dll", 0x434b5),
                system("ntdll.dll", 0x165cf4),
                Frame {
                    offset: 0xfffffffffffffe,
                    ..Default::default()
                },
            ],
        }],
        modules: vec![ModuleInfo {
            name: "misterdownloadmanager.exe".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let notes = Notes {
        session: Some(session("Windows 11 Pro 26H1 (build 28000)", renderer)),
        freeze: Some(Freeze {
            ui_thread: 8100,
            main: false,
            seconds: 8,
            busy: Some(Busy {
                wall_ms: 8005,
                cpu_ms: 46,
                faults: Some(6029),
                pageins: None,
            }),
            step: String::new(),
        }),
        recovered: true,
        ..Default::default()
    };
    made(
        Kind::Freeze,
        notes,
        Some(analysis),
        vec![
            "INFO main misterdownloadmanager::dialogs: window \"استعد لتنزيلات الفيديو\" shown"
                .into(),
            format!(
                "INFO main saving to {HOME}\\Downloads\\holiday.mp4 from https://example.com/v.mp4"
            ),
        ],
    )
}

fn id() -> String {
    "0123456789abcdef0123456789abcdef".into()
}

#[test]
fn a_real_freeze_sends_only_its_fields() {
    let m = issue_2549();
    // The text report has all of it; the payload none of the personal part.
    assert!(m.text.contains("استعد"));
    assert!(m.text.contains("holiday.mp4"));
    let p = payload(&m, &id(), true).expect("sent");
    assert_eq!(p.kind, "freeze");
    assert_eq!(p.signature, "freeze in CoreUIComponents.dll+0x1aa2a");
    assert_eq!(
        p.mdm,
        Mdm {
            version: "0.5.2".into(),
            build: "605a0c7".into()
        }
    );
    assert_eq!(p.os.version, "Windows 11 Pro 26H1 (build 28000)");
    assert_eq!(
        p.renderer,
        "OpenGL on AMD Radeon HD 7470 (3.3.13399 Core Profile Context 15.201.1201.0)"
    );
    assert_eq!(
        p.freeze,
        Some(FreezeInfo {
            seconds: 8,
            verdict: "waiting".into()
        })
    );
    // The unwinder's guess and what follows it are left out.
    assert_eq!(p.frames.len(), 6);
    assert_eq!(
        p.frames[0],
        SentFrame {
            module: "CoreUIComponents.dll".into(),
            offset: 0x1aa2a,
            function: None
        }
    );
    let json = p.pretty();
    for never in [
        "Someone",
        "Users",
        "holiday",
        "example.com",
        "استعد",
        "Direct3D 12 didn't start",
        "setup.exe",
        "4242",
        "\"ar\"",
    ] {
        assert!(!json.contains(never), "{never} in {json}");
    }
    // Exactly the schema's fields.
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "frames",
            "freeze",
            "id",
            "kind",
            "mdm",
            "os",
            "renderer",
            "schema",
            "signature"
        ]
    );
    if let Ok(out) = std::env::var("MDM_AUTO_SAMPLE_OUT") {
        std::fs::write(out, &json).unwrap();
    }
}

#[test]
fn mdms_own_functions_go_trimmed_and_the_systems_dont() {
    let analysis = Analysis {
        threads: vec![Thread {
            id: 1,
            name: Some("main".into()),
            frames: vec![
                Frame {
                    function: Some("NtWaitForAlertByThreadId".into()),
                    module: Some("ntdll.dll".into()),
                    offset: 0x10,
                    ..Default::default()
                },
                own(
                    "parking_lot::raw_rwlock::RawRwLock::lock_exclusive_slow",
                    0x1010,
                ),
                own(
                    "egui::context::Context::write<egui::memory::Memory>",
                    0x1200,
                ),
                own(
                    "misterdownloadmanager::winui::combo_edit::{{closure}}",
                    0x2010,
                ),
                own("<T as core::fmt::Debug>::fmt", 0x2020),
                own("misterdownloadmanager::dialogs::AddUrl::show", 0x9050),
            ],
        }],
        modules: vec![ModuleInfo {
            name: "misterdownloadmanager.exe".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let notes = Notes {
        session: Some(session(
            "Windows 11 Pro 24H2 (26100)",
            "Direct3D 12 on NVIDIA GeForce RTX 3060",
        )),
        freeze: Some(Freeze {
            ui_thread: 1,
            seconds: 9,
            busy: Some(Busy {
                wall_ms: 7500,
                cpu_ms: 10,
                faults: None,
                pageins: None,
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    let m = made(Kind::Freeze, notes, Some(analysis), vec![]);
    let p = payload(&m, &id(), true).unwrap();
    assert_eq!(
        p.signature,
        "freeze in misterdownloadmanager::winui::combo_edit"
    );
    let names: Vec<Option<&str>> = p.frames.iter().map(|f| f.function.as_deref()).collect();
    assert_eq!(
        names,
        [
            None, // the system's: module and offset only
            Some("parking_lot::raw_rwlock::RawRwLock::lock_exclusive_slow"),
            Some("egui::context::Context::write"),
            Some("misterdownloadmanager::winui::combo_edit"),
            None, // "T as core::fmt::Debug" has spaces: no name, the frame stays
            Some("misterdownloadmanager::dialogs::AddUrl::show"),
        ]
    );
    assert_eq!(p.freeze.unwrap().verdict, "waiting");
}

#[test]
fn a_panic_sends_its_place_never_its_message() {
    let notes = Notes {
        session: Some(session("Windows 11 Pro 24H2 (26100)", "")),
        panic: Some(Panic {
            message: format!("could not open {HOME}\\Downloads\\secret.zip: denied"),
            location: "crates/app/src/list.rs:120:9".into(),
            thread: "main".into(),
            backtrace: String::new(),
        }),
        ..Default::default()
    };
    let m = made(Kind::Panic, notes, None, vec![]);
    let p = payload(&m, &id(), true).unwrap();
    assert_eq!(p.kind, "panic");
    assert_eq!(p.signature, "panic in crates/app/src/list.rs:120");
    assert!(p.frames.is_empty());
    assert!(p.freeze.is_none());
    assert!(p.renderer.is_empty());
    let json = p.pretty();
    assert!(!json.contains("secret") && !json.contains("Someone") && !json.contains("denied"));

    // Built on Windows, the place reads with `\`: it goes with `/`, as from every other system
    // (the relay takes no `\`), and the same problem keeps its signature.
    let mut notes = m.notes.clone();
    notes.panic.as_mut().unwrap().location = r"crates\app\src\list.rs:120:9".into();
    let w = made(Kind::Panic, notes, None, vec![]);
    assert_eq!(w.signature, r"panic in crates\app\src\list.rs:120");
    let p = payload(&w, &id(), true).unwrap();
    assert_eq!(p.signature, "panic in crates/app/src/list.rs:120");
    // Still never a way out of the source folder, nor an absolute path.
    for odd in [r"..\..\x.rs:1:1", r"C:\x.rs:1:1", r"\x.rs:1:1"] {
        let mut notes = m.notes.clone();
        notes.panic.as_mut().unwrap().location = odd.into();
        let o = made(Kind::Panic, notes, None, vec![]);
        assert_eq!(
            payload(&o, &id(), true),
            Err(NotSent::Shape("signature")),
            "{odd}"
        );
    }
}

#[test]
fn what_is_never_sent_automatically() {
    let m = issue_2549();
    assert_eq!(payload(&m, &id(), false), Err(NotSent::NotARelease));
    let mut exit = m.clone();
    exit.kind = Kind::Exit;
    assert_eq!(payload(&exit, &id(), true), Err(NotSent::Kind));
    // A signature the relay couldn't tie to the stack (its function's name has spaces).
    let mut odd = m.clone();
    odd.signature = "freeze in T as core::fmt::Debug::fmt".into();
    assert_eq!(payload(&odd, &id(), true), Err(NotSent::Shape("signature")));
    // A system or a renderer that reads like a path or an address is left out whole.
    let mut m = issue_2549();
    let s = m.notes.session.as_mut().unwrap();
    s.os_version = format!(r"{HOME}\weird");
    s.renderer = "OpenGL on http://192.168.1.10/gpu".into();
    let p = payload(&m, &id(), true).unwrap();
    assert_eq!(p.os.version, "");
    assert_eq!(p.renderer, "");
}

#[test]
fn personal_shapes() {
    for s in [
        r"C:\Users\Someone",
        "/home/someone/x",
        "~/x",
        "someone@example.com",
        "10.0.0.12",
        "https://example.com",
    ] {
        assert!(looks_personal(s), "{s}");
    }
    for s in [
        "Windows 11 Pro 26H1 (build 28000)",
        "Ubuntu 24.04.1 LTS",
        "OpenGL on AMD Radeon HD 7470 (3.3.13399 Core Profile Context 15.201.1201.0)",
        "misterdownloadmanager::app::impl$2::ui",
        "freeze in CoreUIComponents.dll+0x1aa2a",
    ] {
        assert!(!looks_personal(s), "{s}");
    }
}

#[test]
fn the_note_is_trimmed_and_cut() {
    let p = payload(&issue_2549(), &id(), true).unwrap();
    assert_eq!(p.clone().with_note("  \n ").note, None);
    let long = "é".repeat(MAX_NOTE + 50);
    assert_eq!(
        p.clone().with_note(&long).note.unwrap().chars().count(),
        MAX_NOTE
    );
    assert_eq!(
        p.with_note("opened\u{7}Add URL\n").note.as_deref(),
        Some("openedAdd URL")
    );
}

#[test]
fn ids_are_random_hex() {
    let (a, b) = (new_id(), new_id());
    assert_eq!(a.len(), 32);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
}

#[test]
fn the_answer_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(consent(dir.path()), None);
    set_consent(dir.path(), true).unwrap();
    assert_eq!(consent(dir.path()), Some(true));
    set_consent(dir.path(), false).unwrap();
    assert_eq!(consent(dir.path()), Some(false));
}

/// A relay on 127.0.0.1 answering each request in turn with one of `answers` (status, body).
fn relay(answers: Vec<(u16, &'static str)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1/report", l.local_addr().unwrap());
    let h = std::thread::spawn(move || {
        let mut bodies = Vec::new();
        for (status, body) in answers {
            let (mut c, _) = l.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            // Headers, then Content-Length bytes of body.
            loop {
                let n = c.read(&mut chunk).unwrap();
                buf.extend_from_slice(&chunk[..n]);
                if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
                    let len: usize = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0);
                    while buf.len() < end + 4 + len {
                        let n = c.read(&mut chunk).unwrap();
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    bodies.push(String::from_utf8_lossy(&buf[end + 4..end + 4 + len]).into_owned());
                    break;
                }
            }
            let _ = write!(
                c,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
        bodies
    });
    (url, h)
}

#[test]
fn the_outbox_keeps_what_waits_and_drops_what_was_answered() {
    let dir = tempfile::tempdir().unwrap();
    let p = payload(&issue_2549(), &id(), true)
        .unwrap()
        .with_note("opened a video page");
    let mut q = p.clone();
    q.id = "fedcba9876543210fedcba9876543210".into();
    queue(dir.path(), &p).unwrap();
    queue(dir.path(), &q).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let http = reqwest::Client::new();

    // The first goes, the relay is busy for the second: it waits.
    let (url, server) = relay(vec![
        (200, r#"{"status":"filed","issue":2549}"#),
        (503, r#"{"error":"try later"}"#),
    ]);
    let got = rt.block_on(flush(dir.path(), &http, &url));
    assert_eq!(got[0], (p.id.clone(), Outcome::Filed(Some(2549))));
    assert!(matches!(got[1].1, Outcome::Later(_)));
    let sent = server.join().unwrap();
    // What went is exactly the payload, the note included (the relay keeps it privately).
    assert_eq!(serde_json::from_str::<Payload>(&sent[0]).unwrap(), p);
    // The one that waits, with its try counted beside it.
    assert_eq!(reports_waiting(dir.path()), 1);
    assert_eq!(tries(&outbox(dir.path()).join(format!("{}.json", q.id))), 1);

    // Next time: refused (never again) — the outbox is empty.
    let (url, server) = relay(vec![(400, r#"{"error":"signature: not from this stack"}"#)]);
    let got = rt.block_on(flush(dir.path(), &http, &url));
    assert_eq!(
        got[0].1,
        Outcome::Refused("signature: not from this stack".into())
    );
    server.join().unwrap();
    assert_eq!(std::fs::read_dir(outbox(dir.path())).unwrap().count(), 0);

    // Nothing listening: later.
    queue(dir.path(), &p).unwrap();
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let got = rt.block_on(flush(
        dir.path(),
        &http,
        &format!("http://{closed}/v1/report"),
    ));
    assert!(matches!(got[0].1, Outcome::Later(_)));
    assert_eq!(reports_waiting(dir.path()), 1);
}

/// The reports in the outbox (their tries beside them aside).
fn reports_waiting(data: &Path) -> usize {
    std::fs::read_dir(outbox(data))
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .count()
}

#[test]
fn the_relay_url_can_be_overridden_for_tests() {
    assert!(RELAY_URL.starts_with("https://"));
}

#[test]
fn a_report_the_relay_never_takes_is_dropped_after_its_tries() {
    let dir = tempfile::tempdir().unwrap();
    let p = payload(&issue_2549(), &id(), true).unwrap();
    queue(dir.path(), &p).unwrap();
    assert!(waiting(dir.path()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let http = reqwest::Client::new();
    // Busy at every try.
    let (url, server) = relay(vec![(503, r#"{"error":"try later"}"#); MAX_TRIES as usize]);
    for n in 1..MAX_TRIES {
        let got = rt.block_on(flush(dir.path(), &http, &url));
        assert!(matches!(got[0].1, Outcome::Later(_)), "try {n}");
        assert!(waiting(dir.path()), "kept after try {n}");
    }
    // The last try: dropped, nothing left beside it.
    let got = rt.block_on(flush(dir.path(), &http, &url));
    assert!(matches!(got[0].1, Outcome::Later(_)));
    server.join().unwrap();
    assert!(!waiting(dir.path()));
    assert_eq!(std::fs::read_dir(outbox(dir.path())).unwrap().count(), 0);
}

#[test]
fn a_bounded_flush_ends_on_time_and_keeps_the_report() {
    let dir = tempfile::tempdir().unwrap();
    let p = payload(&issue_2549(), &id(), true).unwrap();
    queue(dir.path(), &p).unwrap();
    // A relay that takes the connection and never answers.
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1/report", l.local_addr().unwrap());
    let (release, hold) = std::sync::mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let (_c, _) = l.accept().unwrap();
        let _ = hold.recv();
    });
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let limit = std::time::Duration::from_millis(400);
    let started = std::time::Instant::now();
    let got = rt.block_on(flush_within(
        dir.path(),
        &reqwest::Client::new(),
        &url,
        limit,
    ));
    let took = started.elapsed();
    release.send(()).unwrap();
    server.join().unwrap();
    assert_eq!(got, None);
    // On time: never before the limit, and well before one report's own wait (30 s).
    assert!(took >= limit, "{took:?}");
    assert!(took < std::time::Duration::from_secs(10), "{took:?}");
    // Cut off in the middle: it waits for a later try, which isn't counted.
    assert!(waiting(dir.path()));
    assert_eq!(tries(&outbox(dir.path()).join(format!("{}.json", p.id))), 0);
}

#[test]
fn a_filed_report_is_remembered_with_its_issue() {
    let dir = tempfile::tempdir().unwrap();
    let p = payload(&issue_2549(), &id(), true).unwrap();
    queue(dir.path(), &p).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (url, server) = relay(vec![(200, r#"{"status":"filed","issue":2549}"#)]);
    let got = rt.block_on(flush_within(
        dir.path(),
        &reqwest::Client::new(),
        &url,
        std::time::Duration::from_secs(20),
    ));
    server.join().unwrap();
    assert_eq!(got.unwrap()[0].1, Outcome::Filed(Some(2549)));
    let r = reported(dir.path());
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].id.as_str(), r[0].issue), (p.id.as_str(), 2549));
    assert_eq!(r[0].signature, p.signature);
    assert!(issue_url(2549).ends_with("/misterdownloadmanager/issues/2549"));

    // Turned off: what waits is dropped unsent.
    queue(dir.path(), &p).unwrap();
    clear_outbox(dir.path());
    assert!(!waiting(dir.path()));
}
