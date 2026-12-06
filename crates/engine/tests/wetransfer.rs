//! WeTransfer links (#2706) against the lab's fake WeTransfer (`mdm_labserver::wetransfer`): its
//! host names resolve to the lab server, which answers as WeTransfer does (short links to a
//! transfer's page, a page that downloads only with its scripts, the API that gives the file's
//! signed address, a file host that refuses it once it expired), over plain http on the lab's
//! port.

use std::time::{Duration, Instant};

use mdm_engine::{Destination, Download, Error, Options, Refusal, Request};
use mdm_labserver::{Config, Faults, LabServer, LogEntry, content, wetransfer};
use url::Url;

#[path = "support/resume.rs"]
mod resume;
use resume::on_disk;

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

/// WeTransfer's hosts at the lab server.
fn opts() -> Options {
    Options {
        hosts: wetransfer::HOSTS
            .iter()
            .map(|h| (h.to_string(), vec!["127.0.0.1".parse().unwrap()]))
            .collect(),
        retry_delay: Duration::from_millis(50),
        ..Options::default()
    }
}

/// The file is the fake transfer `id`'s, byte for byte, of `size` bytes.
fn check(path: &std::path::Path, id: &str, size: usize) {
    let data = std::fs::read(path).unwrap();
    let mut want = vec![0; size];
    content::fill(wetransfer::seed(id), 0, &mut want);
    assert_eq!(data.len(), size, "{}", path.display());
    assert!(data == want, "content mismatch: {}", path.display());
}

/// The log once the server has logged every request, the bodies the client dropped too.
async fn log(s: &LabServer) -> Vec<LogEntry> {
    tokio::time::timeout(Duration::from_secs(20), s.settled())
        .await
        .expect("the lab server settles");
    s.log()
}

fn on(e: &LogEntry, host: &str) -> bool {
    e.host.as_deref().is_some_and(|h| h.starts_with(host))
}

fn api(e: &LogEntry) -> bool {
    on(e, wetransfer::SITE) && e.method == "POST" && e.path.starts_with("/api/v4/transfers/")
}

/// A transfer's page, its short link (one whose page sends the visitor on to its preview too)
/// and the address its Download button hands the browser (the reporter's) each give the file: the API is asked for its address, which is downloaded
/// over several connections, named by the file host.
#[tokio::test]
async fn every_kind_of_link_gives_the_file() {
    let s = server("").await;
    let port = s.addr().port();
    let id = wetransfer::transfer("4M", 600_000);
    for link in [
        wetransfer::page(port, &id),
        wetransfer::short_to_preview(port, &id),
        wetransfer::short(port, &id),
        wetransfer::button(port, &id),
    ] {
        s.clear_log();
        let dir = tempfile::tempdir().unwrap();
        let out = Download::start(
            Request {
                url: link.parse().unwrap(),
                headers: Default::default(),
                dest: Destination::Dir(dir.path().to_owned()),
            },
            opts(),
        )
        .wait()
        .await
        .unwrap_or_else(|e| panic!("{link}: {e}"));
        assert_eq!(out.path, dir.path().join(wetransfer::FILE_NAME), "{link}");
        check(&out.path, &id, 4 << 20);
        let log = log(&s).await;
        let asked: Vec<&LogEntry> = log.iter().filter(|e| api(e)).collect();
        assert_eq!(asked.len(), 1, "{link}: the API asked once");
        assert_eq!(
            asked[0].req_content_type.as_deref(),
            Some("application/json"),
            "{link}"
        );
        assert!(
            !log.iter()
                .any(|e| e.path.starts_with("/download/local-bartender")),
            "{link}: the button's address itself is never asked (only the browser answers it)"
        );
        if link.contains("lab_preview") {
            assert!(
                log.iter()
                    .any(|e| e.status == 200 && e.path.starts_with("/previews/")),
                "{link}: sent on to the preview, read there"
            );
        }
        let parts = log
            .iter()
            .filter(|e| on(e, wetransfer::FILES) && e.status == 206)
            .count();
        assert!(parts >= 2, "{link}: several connections, {parts} ranges");
    }
}

/// A transfer the API doesn't know, or one its sender deleted (refused as a wrong hash is, then
/// not found by `prepare-download`), says so, without asking anything but the API.
#[tokio::test]
async fn a_transfer_that_is_gone_says_so() {
    let s = server("").await;
    let port = s.addr().port();
    let gone = "zz".repeat(23);
    for link in [
        wetransfer::page(port, &gone),
        wetransfer::button(port, &gone),
        wetransfer::page(port, &wetransfer::deleted()),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let err = Download::start(
            Request {
                url: link.parse().unwrap(),
                headers: Default::default(),
                dest: Destination::Dir(dir.path().to_owned()),
            },
            opts(),
        )
        .wait()
        .await
        .unwrap_err();
        assert!(
            matches!(&err, Error::Refused(Refusal::Expired { site }) if site == "WeTransfer"),
            "{link}: {err}"
        );
    }
    let log = log(&s).await;
    assert!(
        log.iter().all(api),
        "only the API asked: {:?}",
        log.iter().map(|e| &e.path).collect::<Vec<_>>()
    );
}

/// A link whose security hash isn't the transfer's: WeTransfer refuses it (403, "No download
/// access", for the file and for what became of the transfer), and MDM says to open it in the
/// browser, without retrying.
#[tokio::test]
async fn a_wrong_security_hash_needs_the_browser() {
    let s = server("").await;
    let id = wetransfer::transfer("1M", 600_000);
    let link = format!(
        "http://{}:{}/downloads/{id}/ffffff",
        wetransfer::SITE,
        s.addr().port()
    );
    let dir = tempfile::tempdir().unwrap();
    let err = Download::start(
        Request {
            url: link.parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts(),
    )
    .wait()
    .await
    .unwrap_err();
    assert!(
        matches!(&err, Error::Refused(Refusal::NeedsBrowser { site }) if site == "WeTransfer"),
        "{err}"
    );
    let log = log(&s).await;
    let asked: Vec<String> = log.iter().map(|e| e.path.clone()).collect();
    assert_eq!(
        asked,
        [
            format!("/api/v4/transfers/{id}/download"),
            format!("/api/v4/transfers/{id}/prepare-download"),
        ],
        "the file asked once, then why not"
    );
    assert!(log.iter().all(|e| e.status == 403));
}

/// The worker's own address (an end-to-end encrypted transfer's) is refused as needing the
/// browser, before anything is asked.
#[tokio::test]
async fn the_workers_own_address_needs_the_browser() {
    let s = server("").await;
    let url: Url = format!(
        "http://{}:{}/download/local-bartender/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0",
        wetransfer::SITE,
        s.addr().port()
    )
    .parse()
    .unwrap();
    let err = mdm_engine::probe(url, Default::default(), &opts())
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::Refused(Refusal::NeedsBrowser { site }) if site == "WeTransfer"),
        "{err}"
    );
    assert!(log(&s).await.is_empty(), "nothing asked");
}

/// A look-up (Download File Info) names the file and its size from the file host.
#[tokio::test]
async fn a_look_up_names_the_file() {
    let s = server("").await;
    let id = wetransfer::transfer("2M", 600_000);
    let url: Url = wetransfer::button(s.addr().port(), &id).parse().unwrap();
    let info = mdm_engine::probe(url, Default::default(), &opts())
        .await
        .unwrap();
    assert_eq!(info.file_name, wetransfer::FILE_NAME);
    assert_eq!(info.size, Some(2 << 20));
    assert!(!info.web_page);
}

/// A download stopped and resumed once the file's address has expired (WeTransfer's are signed
/// for a while): the download asks the API again, through the link it was given, and goes on
/// from where it stopped, asking only for what it lacked.
#[tokio::test]
async fn a_download_resumed_after_its_address_expired_goes_on() {
    let s = server("rate=1M").await;
    let ttl = 1500;
    let id = wetransfer::transfer("4M", ttl);
    let size = 4usize << 20;
    let faults = s.faults();
    s.set_faults(Faults {
        stall_at: Some(2 << 20),
        ..faults.clone()
    });
    let dir = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let dl = Download::start(
        Request {
            url: wetransfer::page(s.addr().port(), &id).parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        Options {
            save_interval: Duration::from_millis(100),
            ..opts()
        },
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let snap = dl.snapshot();
        if snap.file.is_some() && snap.downloaded >= 512 << 10 {
            break;
        }
        assert!(Instant::now() < deadline, "the download never started");
    }
    dl.cancel();
    assert!(matches!(dl.wait().await, Err(Error::Cancelled)));
    s.set_faults(Faults::default());
    tokio::time::timeout(Duration::from_secs(10), s.settled())
        .await
        .expect("the lab server settles");
    let state = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with(".mdm.json"))
        .expect("a resume state");
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    let kept = saved.downloaded();
    assert!(kept > 0 && kept < size as u64, "partly downloaded: {kept}");
    assert!(
        saved.final_url.host_str() == Some(wetransfer::FILES),
        "the file host's address kept: {}",
        saved.final_url
    );
    // The address the API gave expires meanwhile.
    let expired = Duration::from_millis(ttl + 300);
    if let Some(left) = expired.checked_sub(started.elapsed()) {
        tokio::time::sleep(left).await;
    }
    s.clear_log();

    let out = Download::resume(state.clone(), Default::default(), opts())
        .unwrap()
        .wait()
        .await
        .unwrap();
    check(&out.path, &id, size);
    assert!(!state.exists(), "state file removed on completion");
    let log = log(&s).await;
    // A resume asks the link it was given for today's address first (`run_resume`): the API,
    // never the expired address.
    assert!(log.iter().any(api), "a fresh address asked of the API");
    assert!(
        !log.iter()
            .any(|e| on(e, wetransfer::FILES) && e.path == saved.final_url.path()),
        "the expired address not asked"
    );
    // Only what was missing is asked again of the fresh address (as with MediaFire's, #952):
    // at most the few bytes each part re-reads to check it is the same file.
    let overlap = opts().verify_overlap;
    let asked: Vec<&LogEntry> = log
        .iter()
        .filter(|e| on(e, wetransfer::FILES) && matches!(e.status, 200 | 206))
        .collect();
    assert!(!asked.is_empty(), "the file asked of the fresh address");
    for e in asked {
        let again = on_disk(e.range.as_deref(), &saved);
        assert!(
            again <= overlap,
            "asked again for {again} bytes it had kept: {:?}, {kept} kept",
            e.range
        );
    }
}

/// The file's address expires while the download runs (a slow connection, a long file): a
/// connection that reconnects meets the file host's 403, and the download asks the API for a
/// fresh address through the link it was given and goes on, never failing.
#[tokio::test]
async fn an_address_that_expires_during_the_download_is_given_again() {
    // Each answer ends after 1 MB, at 1 MB/s: with 16 MB, every connection reconnects after the
    // address's 800 ms are over.
    let s = server("rate=1M&drop_after=1M").await;
    let id = wetransfer::transfer("16M", 800);
    let dir = tempfile::tempdir().unwrap();
    let out = Download::start(
        Request {
            url: wetransfer::button(s.addr().port(), &id).parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts(),
    )
    .wait()
    .await
    .unwrap();
    check(&out.path, &id, 16 << 20);
    let log = log(&s).await;
    assert!(
        log.iter()
            .any(|e| on(e, wetransfer::FILES) && e.status == 403),
        "an expired address refused"
    );
    assert!(
        log.iter().filter(|e| api(e)).count() >= 2,
        "a fresh address asked of the API"
    );
}
