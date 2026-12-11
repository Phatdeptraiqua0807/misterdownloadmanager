//! #2738: right-click → Torrent → Save .torrent file as... writes the .torrent MDM keeps for a
//! torrent. The real app, off the screens, with a data folder and a download folder of its own:
//! a finished torrent in the list and its kept .torrent, the command (`/show save-torrent`), the
//! Save dialog answered by MDM_TEST_SAVE_AS. The file written is the kept one, byte for byte.
//!
//! It opens windows, which needs OpenGL or Direct3D, so it runs on request:
//! `cargo test -p mdm-app --test save_torrent -- --ignored`.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_misterdownloadmanager");

fn log(data: &Path) -> String {
    std::fs::read_to_string(data.join("logs").join("mdm.log")).unwrap_or_default()
}

fn wait_for(what: &str, data: &Path, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(45);
    while !done() {
        assert!(Instant::now() < until, "no {what}:\n{}", log(data));
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[ignore = "opens windows; run on request"]
fn save_torrent_file_as_writes_the_kept_torrent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (data, dl, out) = (root.join("data"), root.join("dl"), root.join("out"));
    for d in [&data, &dl, &out] {
        std::fs::create_dir_all(d).unwrap();
    }
    // A neutral .torrent, kept where MDM keeps them (its bytes needn't be a real swarm's).
    let hash = "0123456789abcdef0123456789abcdef01234567";
    let kept: &[u8] = b"d8:announce27:https://tracker.example/ann4:infod6:lengthi3e4:name8:demo.bin12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee";
    let files = data.join("torrents").join("files");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join(format!("{hash}.torrent")), kept).unwrap();
    std::fs::write(dl.join("demo.bin"), b"abc").unwrap();
    let item = serde_json::json!({
        "id": 1, "url": format!("magnet:?xt=urn:btih:{hash}"), "file_name": "demo.bin",
        "dest": dl.join("demo.bin"), "size": 3, "downloaded": 3, "status": "Complete",
        "category": "Torrents", "description": "", "last_try": null, "error": null,
        "resumable": null,
        "torrent": { "hash": hash, "files": null, "folder": dl },
    });
    // No update check, no first-start questions; the torrent engine stays on this computer.
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false,
        "torrent_dht": false, "torrent_lsd": false, "torrent_upnp": false,
        "torrent_incoming": false, "torrent_keep_sharing": false, "torrent_share_asked": true,
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 2, "items": [item], "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    let saved = out.join("copy of demo.torrent");
    let mut app = Command::new(APP)
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_DOWNLOADS", &dl)
        .env("MDM_TEST_SAVE_AS", &saved)
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_for("main window", &data, || {
            log(&data).contains("window opened: main")
        });
        let status = Command::new(APP)
            .args(["/show", "save-torrent"])
            .env("MDM_DATA_DIR", &data)
            .env("MDM_OFFSCREEN", "1")
            .env("MDM_DOWNLOADS", &dl)
            .status()
            .unwrap();
        assert!(status.success(), "/show save-torrent: {status}");
        wait_for("the saved .torrent", &data, || {
            std::fs::read(&saved).is_ok_and(|b| b == kept)
        });
    }));
    let _ = Command::new(APP)
        .args(["/exit"])
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .status();
    let _ = app.wait();
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}
