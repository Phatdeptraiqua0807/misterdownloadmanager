//! Content codings (#2643): a file a server stores compressed and sends with
//! `Content-Encoding` (S3 or CloudFront with the coding in the object's metadata) is saved as
//! the file itself, as browsers save it, on one connection or many, resumed or not; a file that
//! is itself compressed stays so; data that doesn't uncompress fails the download.

use std::io::Read;
use std::time::Duration;

use mdm_engine::download::State;
use mdm_engine::{Destination, Download, Error, Options, Outcome, Request, Snapshot};
use mdm_labserver::{Config, Faults, LabServer, content};

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

fn fast_opts() -> Options {
    Options {
        retry_delay: Duration::from_millis(50),
        ..Options::default()
    }
}

fn plain(seed: u64, size: usize) -> Vec<u8> {
    let mut v = vec![0; size];
    content::fill(seed, 0, &mut v);
    v
}

fn said(snap: &Snapshot, part: &str) -> bool {
    snap.events.iter().any(|e| e.text.contains(part))
}

/// Download `path` into a fresh folder, to its end: the outcome, the last snapshot, the folder.
async fn to_its_end(
    s: &LabServer,
    path: &str,
    opts: Options,
) -> (Result<Outcome, Error>, Snapshot, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url(path).parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let dl = Download::start(req, opts);
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let snap = loop {
        let snap = dl.snapshot();
        if matches!(snap.state, State::Done | State::Failed) {
            break snap;
        }
        assert!(std::time::Instant::now() < deadline, "never ended");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    (dl.wait().await, snap, dir)
}

/// Nothing but the finished file is left in `dir`: no part file, no half-decoded one.
fn only_the_file(dir: &std::path::Path, name: &str) {
    let names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec![name.to_owned()]);
}

/// The issue's case on one connection: the file saved is the installer, not its gzip stream,
/// and the size the download ends with is the file's.
#[tokio::test]
async fn a_gzip_coded_file_is_saved_uncompressed() {
    let s = server("").await;
    let opts = Options {
        max_connections: 1,
        ..fast_opts()
    };
    let (out, snap, dir) =
        to_its_end(&s, "/gen/2M/Setup.exe?seed=41&coding=gzip&magic=mp4", opts).await;
    let out = out.expect("completes");
    let mut want = plain(41, 2 << 20);
    content::fill_with_head(41, 0, &mut want, content::media_head("mp4").unwrap());
    let got = std::fs::read(&out.path).unwrap();
    assert!(got == want, "the file itself");
    assert_eq!(out.size, 2 << 20);
    assert_eq!((snap.size, snap.downloaded), (Some(2 << 20), 2 << 20));
    assert!(said(&snap, "compressed (gzip)"), "{:?}", snap.events);
    assert!(said(&snap, "Uncompressed (gzip)"), "{:?}", snap.events);
    // What the server sent was the compressed bytes, a size of their own.
    let log = s.log();
    assert!(log.iter().all(|e| e.body_len != 2 << 20), "{log:?}");
    only_the_file(dir.path(), "Setup.exe");
}

/// On many connections, each asking for its part of the compressed bytes.
#[tokio::test]
async fn a_gzip_coded_file_downloads_in_parts() {
    let s = server("rate=2M").await;
    let (out, _snap, _dir) =
        to_its_end(&s, "/gen/8M/Setup.exe?seed=42&coding=gzip", fast_opts()).await;
    let out = out.expect("completes");
    assert!(std::fs::read(&out.path).unwrap() == plain(42, 8 << 20));
    assert_eq!(out.size, 8 << 20);
    tokio::time::timeout(Duration::from_secs(20), s.settled())
        .await
        .unwrap();
    let ranged = s.log().iter().filter(|e| e.status == 206).count();
    assert!(ranged >= 1, "segmented: {ranged} ranged answers");
}

/// Paused and resumed: the resume state keeps the coding, and the resumed download ends with
/// the file itself.
#[tokio::test]
async fn a_resumed_gzip_coded_file_is_saved_uncompressed() {
    let s = server("rate=1M").await;
    s.set_faults(Faults {
        stall_at: Some(4 << 20),
        ..s.faults()
    });
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s
            .url("/gen/8M/Setup.exe?seed=43&coding=gzip")
            .parse()
            .unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        save_interval: Duration::from_millis(100),
        ..fast_opts()
    };
    let dl = Download::start(req, opts);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let file = loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let snap = dl.snapshot();
        if let Some(f) = snap.file.filter(|_| snap.downloaded >= 1 << 20) {
            break f;
        }
        assert!(std::time::Instant::now() < deadline, "never started");
    };
    dl.cancel();
    assert!(matches!(dl.wait().await, Err(Error::Cancelled)));
    s.set_faults(Faults::parse("rate=1M").unwrap());
    tokio::time::timeout(Duration::from_secs(20), s.settled())
        .await
        .unwrap();
    let state = mdm_engine::state::state_path(&file);
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    assert_eq!(saved.content_encoding.as_deref(), Some("gzip"));
    assert!(saved.size != 8 << 20, "the compressed bytes' size");
    let out = Download::resume(state, Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .expect("completes");
    assert!(std::fs::read(&out.path).unwrap() == plain(43, 8 << 20));
    assert_eq!(out.size, 8 << 20);
    only_the_file(dir.path(), "Setup.exe");
}

/// A `.tar.gz` sent as `Content-Encoding: gzip` (Apache's `AddEncoding x-gzip .gz`) is a gzip
/// file: kept as it came, as browsers keep it.
#[tokio::test]
async fn a_tar_gz_labelled_gzip_stays_compressed() {
    let s = server("").await;
    let (out, snap, _dir) =
        to_its_end(&s, "/gen/1M/backup.tar.gz?seed=44&coding=gzip", fast_opts()).await;
    let out = out.expect("completes");
    let saved = std::fs::read(&out.path).unwrap();
    assert_eq!(&saved[..2], &[0x1f, 0x8b], "still gzip");
    assert_eq!(out.size, saved.len() as u64);
    let mut inside = Vec::new();
    flate2::read::GzDecoder::new(&saved[..])
        .read_to_end(&mut inside)
        .unwrap();
    assert!(inside == plain(44, 1 << 20));
    assert!(said(&snap, "itself compressed"), "{:?}", snap.events);
    assert!(!said(&snap, "Uncompressed"));
}

/// Compressed data that doesn't uncompress (a changed byte) fails the download: not Complete,
/// the part file kept as it came, nothing half-decoded left.
#[tokio::test]
async fn damaged_compressed_data_fails_the_download() {
    let s = server("").await;
    let (out, snap, dir) = to_its_end(
        &s,
        "/gen/1M/Setup.exe?seed=45&coding=gzip-damaged",
        fast_opts(),
    )
    .await;
    let err = out.unwrap_err();
    assert!(
        matches!(&err, Error::Undecodable { coding: "gzip", .. }),
        "{err}"
    );
    assert_eq!(snap.state, State::Failed);
    // The part as it came and its resume state, as a checksum that doesn't match leaves them.
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Setup.exe.mdm.json", "Setup.exe.mdm.part"]);
}

/// A coding MDM doesn't know: saved as it came, and the log says so.
#[tokio::test]
async fn an_unknown_coding_is_saved_as_it_came_and_said() {
    let s = server("").await;
    let (out, snap, _dir) =
        to_its_end(&s, "/gen/1M/data.bin?seed=46&coding=x-bogus", fast_opts()).await;
    let out = out.expect("completes");
    assert!(std::fs::read(&out.path).unwrap() == plain(46, 1 << 20));
    assert!(said(&snap, "doesn't know (x-bogus)"), "{:?}", snap.events);
}

/// `deflate` (zlib's format), and a checksum the user gave, which is of the file itself.
#[tokio::test]
async fn a_deflate_coded_file_is_checked_against_the_users_checksum_once_uncompressed() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let want = dir.path().join("want");
    std::fs::write(&want, plain(47, 1 << 20)).unwrap();
    let algo = mdm_engine::verify::Algo::Sha256;
    let hash = mdm_engine::verify::Hash {
        algo,
        value: mdm_engine::verify::digest(&want, algo).unwrap(),
        origin: mdm_engine::verify::Origin::User,
    };
    let opts = Options {
        checksum: Some(hash),
        ..fast_opts()
    };
    let (out, snap, _dir) = to_its_end(&s, "/gen/1M/data.bin?seed=47&coding=deflate", opts).await;
    let out = out.expect("completes");
    assert!(std::fs::read(&out.path).unwrap() == plain(47, 1 << 20));
    assert!(
        said(&snap, "Checksum verified (SHA-256)"),
        "{:?}",
        snap.events
    );
}
