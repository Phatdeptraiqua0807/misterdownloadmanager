//! The browser's quality menu asks MDM to look a video up as MDM starts (the browser started it
//! for that click, or it was starting anyway). The app took commands on its window's frames
//! only, and a slow start draws the first frame seconds later (about 5 s in a debug build):
//! the command channel's 2 s for an answer ran out, the browser's host said `busy`, and the
//! look-up the app took at its first frame ran for nobody. Now the menu's look-ups and questions
//! about them are answered where they arrive (videolookup.rs `answer_here`), frame or not.
//!
//! The real app, off the screens (MDM_OFFSCREEN), with a data folder of its own; its start made
//! slower than the channel's wait (MDM_TEST_SLOW_START) and its helpers' first read slower still
//! (MDM_TEST_SLOW_HELPERS, so no yt-dlp runs: nothing is looked up on any site). A look-up sent
//! on the app's channel before the first frame is answered `pending` with its token, and a
//! question about it is answered too, both before the first frame.
//!
//! It opens a window, which needs OpenGL or Direct3D, so it runs on request:
//! `cargo test -p mdm-app --test menu_before_first_frame -- --ignored`.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_misterdownloadmanager");

/// How much slower the app's start is made: far past the channel's 2 s wait for an answer, and
/// far past the moment this test asks (its channel opens before the slow part).
const SLOW_START_MS: u64 = 20_000;

/// The app's log so far (every file of `logs/`).
fn log(data: &Path) -> String {
    let mut all = String::new();
    if let Ok(dir) = std::fs::read_dir(data.join("logs")) {
        for f in dir.flatten() {
            all += &std::fs::read_to_string(f.path()).unwrap_or_default();
        }
    }
    all
}

/// Wait until `done` holds, failing if the app quits first or `wait` passes.
fn wait_until(app: &mut Child, data: &Path, what: &str, wait: Duration, done: impl Fn() -> bool) {
    let until = Instant::now() + wait;
    loop {
        if done() {
            return;
        }
        if let Some(status) = app.try_wait().unwrap() {
            panic!("the app closed ({status}) before {what}:\n{}", log(data));
        }
        assert!(
            Instant::now() < until,
            "no {what} after {wait:?}:\n{}",
            log(data)
        );
        std::thread::sleep(Duration::from_millis(100)); // sleep-ok: poll interval while the app starts
    }
}

/// One question on the app's channel (as the browser's host asks it: the token from ipc.json,
/// the command's fields), and its one-line answer.
fn ask(data: &Path, question: serde_json::Value) -> String {
    let ep: serde_json::Value =
        serde_json::from_slice(&std::fs::read(data.join("ipc.json")).unwrap()).unwrap();
    let port = ep["port"].as_u64().unwrap() as u16;
    let mut line = question;
    line["token"] = ep["token"].clone();
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // Only for a failure: the answer that is right comes at once; one waited for by the window
    // comes after the channel's own 2 s (`timeout`).
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    s.write_all(format!("{line}\n").as_bytes()).unwrap();
    let mut answer = String::new();
    BufReader::new(s).read_line(&mut answer).unwrap();
    answer.trim_end().to_owned()
}

/// A second launch with `args`: it hands them to the running app and quits.
fn second_launch(data: &Path, args: &[&str]) {
    let status = Command::new(APP)
        .args(args)
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .status()
        .unwrap();
    assert!(status.success(), "second launch {args:?}: {status}");
}

#[test]
#[ignore = "opens the app's window (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn a_look_up_before_the_first_frame_is_answered() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    // No update check, no first-start questions; the torrent engine stays on this computer.
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false,
        "torrent_dht": false, "torrent_lsd": false, "torrent_upnp": false,
        "torrent_incoming": false,
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 1, "items": [], "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    let mut app = Command::new(APP)
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_TEST_SLOW_START", SLOW_START_MS.to_string())
        // The helpers aren't known before the test ends: the look-up waits for them on its own
        // thread, and no yt-dlp is run.
        .env("MDM_TEST_SLOW_HELPERS", "120000")
        .spawn()
        .unwrap();
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_until(
            &mut app,
            data,
            "the command channel",
            Duration::from_secs(120),
            || data.join("ipc.json").is_file() && log(data).contains("making the app"),
        );
        // A loopback address: nothing would be asked of any site even if a yt-dlp ran.
        let asked = Instant::now();
        let answer = ask(
            data,
            serde_json::json!({
                "video_lookup": { "address": "http://127.0.0.1:9/talk.mp4", "title": "A talk" },
                "referer": "http://127.0.0.1:9/",
                "startup": true,
            }),
        );
        let took = asked.elapsed();
        assert!(
            !log(data).contains("first frame drawn"),
            "asked before the first frame:\n{}",
            log(data)
        );
        let answer: serde_json::Value = serde_json::from_str(&answer)
            .unwrap_or_else(|_| panic!("a look-up's answer, not {answer:?} (after {took:?})"));
        assert_eq!(answer["state"], "pending", "{answer}");
        let token = answer["token"].as_str().unwrap().to_owned();
        // And a question about it, before the first frame too.
        let poll = ask(
            data,
            serde_json::json!({ "video_poll": token, "startup": true }),
        );
        let poll: serde_json::Value = serde_json::from_str(&poll)
            .unwrap_or_else(|_| panic!("a question's answer, not {poll:?}"));
        assert_eq!(poll["state"], "pending", "{poll}");
        assert!(
            !log(data).contains("first frame drawn"),
            "asked before the first frame:\n{}",
            log(data)
        );
        println!("look-up answered in {took:?}, before the first frame");
    }));
    // Handed over now, taken at the first frame.
    second_launch(data, &["/exit"]);
    let until = Instant::now() + Duration::from_secs(120);
    while app.try_wait().unwrap().is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(250)); // sleep-ok: poll interval while the app quits
    }
    let _ = app.kill();
    if let Err(e) = ended {
        std::panic::resume_unwind(e);
    }
}
