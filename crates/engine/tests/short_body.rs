//! An answer cut short is never a finished file (#2222). A server that says no length ends its
//! answer the same way whether the file ended there or its connection was cut: a clean close
//! (HTTP/1.0, no chunks) or a last chunk, which a proxy or the server's own time limit sends too.
//! The engine asks once more for the bytes from the last one that arrived: the file's size, when
//! the server says it then, tells whether all of it came. Where nothing tells, it is finished and
//! its log says the size couldn't be checked.

use std::path::Path;
use std::time::{Duration, Instant};

use mdm_engine::download::State;
use mdm_engine::{Destination, Download, Error, Options, Outcome, Request};
use mdm_labserver::{Config, Faults, LabServer, content};

const PATIENCE: Duration = Duration::from_secs(60);

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

fn request(s: &LabServer, path: &str, dest: Destination) -> Request {
    Request {
        url: s.url(path).parse().unwrap(),
        headers: Default::default(),
        dest,
    }
}

/// Runs `dl` to its end: its result and its log.
async fn to_the_end(dl: Download) -> (Result<Outcome, Error>, Vec<String>) {
    let deadline = Instant::now() + PATIENCE;
    let events = loop {
        let snap = dl.snapshot();
        if matches!(snap.state, State::Done | State::Failed | State::Cancelled) {
            break snap.events.iter().map(|e| e.text.clone()).collect();
        }
        assert!(Instant::now() < deadline, "never ended: {snap:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    (dl.wait().await, events)
}

async fn download(s: &LabServer, path: &str, dir: &Path) -> (Result<Outcome, Error>, Vec<String>) {
    let req = request(s, path, Destination::Dir(dir.to_owned()));
    to_the_end(Download::start(req, Options::default())).await
}

/// The files in `dir`, by name.
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// The file at `path` holds seed `seed`'s first `len` bytes, and no more.
fn holds(path: &Path, seed: u64, len: u64) {
    let data = std::fs::read(path).unwrap();
    assert_eq!(data.len() as u64, len, "{}", path.display());
    let mut want = vec![0; data.len()];
    content::fill(seed, 0, &mut want);
    assert!(data == want, "content mismatch in {}", path.display());
}

/// The server's log once every answer it began has ended: an answer is logged as its connection
/// closes, which may come after the download ended on its side.
async fn settled_log(s: &LabServer) -> Vec<mdm_labserver::LogEntry> {
    tokio::time::timeout(PATIENCE, s.settled())
        .await
        .expect("the server's answers end");
    s.log()
}

fn said(events: &[String], words: &str) -> bool {
    events.iter().any(|e| e.contains(words))
}

/// The issue's case: no length, a clean close at 1 MB of 4 MB (as plain HTTP shows a cut
/// connection). Asked again from the last byte, the server says the file's size: cut short, a
/// failure, and no finished file.
#[tokio::test]
async fn a_clean_close_before_the_end_is_cut_short() {
    for faults in [
        "no_length=close&drop_after=1M",
        "no_length=close&end_after=1M",
    ] {
        let s = server(faults).await;
        let dir = tempfile::tempdir().unwrap();
        let (r, events) = download(&s, "/gen/4M/setup.exe?seed=41", dir.path()).await;
        assert!(
            matches!(r, Err(Error::ShortBody)),
            "{faults}: {r:?} {events:?}"
        );
        assert!(
            said(&events, "but the file is 4.00 MB: it was cut short"),
            "{events:?}"
        );
        assert!(
            !dir.path().join("setup.exe").exists(),
            "{faults}: no finished file"
        );
        // What arrived stays as the part file; a dropped connection may deliver less than the
        // server sent before it dropped.
        let got = std::fs::metadata(dir.path().join("setup.exe.mdm.part"))
            .unwrap()
            .len();
        assert!(got > 0 && got <= 1 << 20, "{faults}: {got}");
        let log = settled_log(&s).await;
        assert_eq!(log.len(), 2, "{faults}: the answer and one look: {log:?}");
        let asked = format!("bytes={}-", got - 1);
        assert_eq!(log[1].range.as_deref(), Some(asked.as_str()), "{faults}");
        assert_eq!(log[1].status, 206);
    }
}

/// A chunked answer whose last chunk came early (a proxy's or the server's own time limit) is
/// found the same way.
#[tokio::test]
async fn a_last_chunk_before_the_end_is_cut_short() {
    let s = server("no_length=chunked&end_after=1M").await;
    let dir = tempfile::tempdir().unwrap();
    let (r, events) = download(&s, "/gen/4M/setup.exe?seed=42", dir.path()).await;
    assert!(matches!(r, Err(Error::ShortBody)), "{r:?} {events:?}");
    assert!(!dir.path().join("setup.exe").exists());
}

/// A chunked answer cut without its last chunk is an error of its own: never finished, never
/// asked again.
#[tokio::test]
async fn a_chunked_answer_cut_without_its_last_chunk_fails() {
    let s = server("no_length=chunked&drop_after=1M").await;
    let dir = tempfile::tempdir().unwrap();
    let (r, events) = download(&s, "/gen/4M/setup.exe?seed=43", dir.path()).await;
    assert!(r.is_err(), "{r:?} {events:?}");
    assert!(!dir.path().join("setup.exe").exists());
    assert_eq!(settled_log(&s).await.len(), 1, "not asked again");
}

/// Over HTTPS, a close without TLS's own end (close_notify) is an error too: the server's
/// connection was cut, not ended.
#[tokio::test]
async fn over_https_a_cut_close_fails() {
    let s = LabServer::start(Config {
        faults: Faults::parse("no_length=close&drop_after=1M").unwrap(),
        tls: true,
        ..Config::default()
    })
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let opts = Options {
        extra_roots: vec![s.ca_der().unwrap()],
        ..Options::default()
    };
    let req = request(
        &s,
        "/gen/4M/setup.exe?seed=44",
        Destination::Dir(dir.path().to_owned()),
    );
    let (r, events) = to_the_end(Download::start(req, opts)).await;
    assert!(r.is_err(), "{r:?} {events:?}");
    assert!(!dir.path().join("setup.exe").exists());
}

/// With a length, a cut is an error wherever the answer is read: on one connection (a server
/// without ranges) it fails; with ranges, the connections take up the rest and the file comes
/// whole.
#[tokio::test]
async fn a_cut_with_a_length_is_never_finished_short() {
    let s = server("drop_after=1M&no_range=1").await;
    let dir = tempfile::tempdir().unwrap();
    let (r, events) = download(&s, "/gen/4M/one.bin?seed=45", dir.path()).await;
    assert!(r.is_err(), "{r:?} {events:?}");
    assert!(!dir.path().join("one.bin").exists());

    let s = server("drop_after=1M&drop_every=2").await;
    let dir = tempfile::tempdir().unwrap();
    let (r, events) = download(&s, "/gen/4M/parts.bin?seed=46", dir.path()).await;
    let out = r.unwrap_or_else(|e| panic!("{e}: {events:?}"));
    holds(&out.path, 46, 4 << 20);
}

/// A whole file without a length: the look confirms its size, and it is finished, checked.
#[tokio::test]
async fn a_whole_file_without_a_length_is_confirmed() {
    for faults in ["no_length=close", "no_length=chunked"] {
        let s = server(faults).await;
        let dir = tempfile::tempdir().unwrap();
        let (r, events) = download(&s, "/gen/2M/whole.bin?seed=47", dir.path()).await;
        let out = r.unwrap_or_else(|e| panic!("{faults}: {e}: {events:?}"));
        assert!(!out.size_unchecked, "{faults}");
        holds(&out.path, 47, 2 << 20);
        assert!(said(&events, "all of it arrived"), "{faults}: {events:?}");
        assert_eq!(names(dir.path()), ["whole.bin"]);
    }
}

/// Where nothing tells (no length and no ranges, this time either), the file is finished as it
/// came, and its log and outcome say the size couldn't be checked: HTTP can't tell a clean
/// close from the file's end.
#[tokio::test]
async fn where_nothing_tells_it_is_finished_and_says_so() {
    for (faults, len) in [
        ("no_length=close&no_range=1", 2u64 << 20),
        ("no_length=close&no_range=1&end_after=1M", 1 << 20),
    ] {
        let s = server(faults).await;
        let dir = tempfile::tempdir().unwrap();
        let (r, events) = download(&s, "/gen/2M/plain.bin?seed=48", dir.path()).await;
        let out = r.unwrap_or_else(|e| panic!("{faults}: {e}: {events:?}"));
        assert!(out.size_unchecked, "{faults}");
        holds(&out.path, 48, len);
        assert!(said(&events, "can't be checked"), "{faults}: {events:?}");
    }
}

/// A content coding is a signal of its own: a gzip answer cut short doesn't uncompress, and the
/// download fails rather than keep it (#2643), even where the size can't be checked.
#[tokio::test]
async fn a_compressed_answer_cut_short_fails_to_uncompress() {
    let s = server("no_length=chunked&no_range=1&end_after=100K").await;
    let dir = tempfile::tempdir().unwrap();
    let (r, events) = download(&s, "/gen/1M/data.bin?seed=49&coding=gzip", dir.path()).await;
    assert!(
        matches!(r, Err(Error::Undecodable { .. })),
        "{r:?} {events:?}"
    );
    assert!(!dir.path().join("data.bin").exists());
}

/// Stopped and kept (#1780), what arrived is the file the user chose: not asked again.
#[tokio::test]
async fn a_kept_answer_is_not_asked_again() {
    let s = server("no_length=close&rate=256K").await;
    let dir = tempfile::tempdir().unwrap();
    let dl = Download::start(
        request(
            &s,
            "/gen/8M/live.bin?seed=50",
            Destination::Dir(dir.path().to_owned()),
        ),
        Options::default(),
    );
    let deadline = Instant::now() + PATIENCE;
    while !(dl.snapshot().endless() && dl.snapshot().downloaded >= 64 << 10) {
        assert!(Instant::now() < deadline, "never got there");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(dl.keep());
    let (r, _) = to_the_end(dl).await;
    let out = r.expect("kept");
    assert!(!out.size_unchecked);
    assert_eq!(settled_log(&s).await.len(), 1, "not asked again");
}

/// Its retry (Resume on a download that had no resume state): from the start, over the part file
/// the cut left, never appended to it: the file comes whole.
#[tokio::test]
async fn a_retry_after_a_cut_starts_over_and_comes_whole() {
    let s = server("no_length=close&end_after=1M").await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("again.bin");
    let path = "/gen/3M/again.bin?seed=51";
    let (r, events) = to_the_end(Download::start(
        request(&s, path, Destination::File(dest.clone())),
        Options::default(),
    ))
    .await;
    assert!(matches!(r, Err(Error::ShortBody)), "{r:?} {events:?}");
    assert!(!dest.exists());
    // The server's time limit is gone: the retry gets the whole file.
    s.set_faults(Faults::parse("no_length=close").unwrap());
    let state = mdm_engine::state::state_path(&dest);
    assert!(
        !state.exists(),
        "an answer without a length leaves no resume state"
    );
    let (r, events) = to_the_end(Download::resume_or_start(
        state,
        request(&s, path, Destination::File(dest.clone())),
        Options::default(),
        None,
        1 << 20,
    ))
    .await;
    let out = r.unwrap_or_else(|e| panic!("{e}: {events:?}"));
    assert_eq!(out.path, dest);
    holds(&dest, 51, 3 << 20);
    assert_eq!(names(dir.path()), ["again.bin"]);
}

/// #2730: how a clean end is told from a cut. A close-delimited answer (HTTP/1.0, no length,
/// no chunks) ended by a reset rather than a clean close is a cut, never a finished file, even
/// from a server without ranges, where a clean close can't be checked (above). A real cut (a
/// server or a filter on the way dropping the connection) comes as a reset or as silence (the
/// read timeout); a clean close is all a finished close-delimited answer can show.
#[tokio::test]
async fn a_close_delimited_answer_ended_by_a_reset_is_never_finished() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let _ = s.read(&mut [0u8; 4096]).await;
            let _ = s
                .write_all(b"HTTP/1.0 200 OK\r\nContent-Type: application/octet-stream\r\n\r\n")
                .await;
            let _ = s.write_all(&vec![7u8; 256 * 1024]).await;
            let _ = s.flush().await;
            // A zero linger: the connection is reset, not closed.
            let _ = socket2::SockRef::from(&s).set_linger(Some(Duration::ZERO));
            drop(s);
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: format!("http://127.0.0.1:{port}/setup.exe")
            .parse()
            .unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        max_retries: 1,
        retry_delay: Duration::from_millis(10),
        ..Options::default()
    };
    let (r, events) = to_the_end(Download::start(req, opts)).await;
    let words = match r {
        Err(e) => e.to_string(),
        Ok(o) => panic!("a reset is a cut, not a file: {o:?} {events:?}"),
    };
    // Its words name the server (#2730), as a body's error carries no address of its own.
    assert!(
        words.starts_with(&format!("the connection to 127.0.0.1:{port} ")),
        "{words}"
    );
    assert!(
        !dir.path().join("setup.exe").exists(),
        "no finished file: {:?}",
        names(dir.path())
    );
}
