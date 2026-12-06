//! Send to device (#2141) end to end on this computer (127.0.0.1 only): one MDM pairs with
//! another's remote control, sends it an address with its cookies, hands it a file, is refused
//! by a Play edition's YouTube rule, sees a changed certificate refused, and unpairs.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_remote::client::{self, Error, Send};
use mdm_remote::{Config, Edition, Remote, Status, What};

/// The test's "network": the announcements of every MDM in this test process.
fn network() -> mdm_remote::discovery::Memory {
    static NET: std::sync::OnceLock<mdm_remote::discovery::Memory> = std::sync::OnceLock::new();
    NET.get_or_init(Default::default).clone()
}

/// Files marked as coming from the internet: (the file marked, the address named).
type Marks = Arc<Mutex<Vec<(std::path::PathBuf, Option<String>)>>>;

struct Mdm {
    remote: Remote,
    base: String,
    seen: Arc<Mutex<Vec<mdm_ipc::Command>>>,
    marks: Marks,
    dir: tempfile::TempDir,
}

/// An MDM on 127.0.0.1, any port, named `name`, whose stand-in app puts handed-over files in
/// `<dir>/Downloads` and records every command.
fn mdm(rt: &tokio::runtime::Runtime, name: &str, edition: Edition) -> Mdm {
    let dir = tempfile::tempdir().unwrap();
    let downloads = dir.path().join("Downloads");
    let (tx, rx) = std::sync::mpsc::channel::<mdm_ipc::Incoming>();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        while let Ok(inc) = rx.recv() {
            let answer = match &inc.cmd.received {
                Some(mdm_ipc::Received::Where { .. }) => {
                    serde_json::json!({ "dir": downloads }).to_string()
                }
                Some(mdm_ipc::Received::Placed { .. }) => r#"{"id":7}"#.to_owned(),
                None => r#"{"id":3}"#.to_owned(),
            };
            log.lock().unwrap().push(inc.cmd);
            if let Some(r) = inc.reply {
                let _ = r.send(answer);
            }
        }
    });
    let sink = mdm_ipc::Sink::new(tx, Arc::new(|| {}));
    let texts: mdm_remote::Texts = Arc::new(|_: &str| mdm_remote::PageTexts::default());
    // Tests listen on 127.0.0.1 only (a bind elsewhere panics), and find each other within the
    // process: no multicast socket, no firewall question.
    mdm_remote::loopback_only(true);
    let remote = Remote::new(rt.handle().clone(), dir.path().join("remote"), sink, texts);
    remote.set_discovery(mdm_remote::discovery::Transport::Memory(network()));
    let marks: Marks = Arc::default();
    let m = marks.clone();
    remote.set_mark(Arc::new(
        move |path: &std::path::Path, url: Option<&str>| {
            // The mark comes before the file is placed: the part file is there, named so.
            assert!(path.exists(), "marked before it is renamed");
            m.lock()
                .unwrap()
                .push((path.to_owned(), url.map(str::to_owned)));
        },
    ));
    remote.apply(Config {
        on: true,
        port: 0,
        listen: "127.0.0.1".into(),
        hosts: Vec::new(),
        name: name.into(),
        edition,
    });
    let Status::Listening(addrs) = remote.status() else {
        panic!("not listening: {:?}", remote.status());
    };
    let base = format!("https://127.0.0.1:{}/", addrs[0].port());
    Mdm {
        remote,
        base,
        seen,
        marks,
        dir,
    }
}

/// A pending result, waited for (10 s at most).
fn wait<T>(slot: &mdm_remote::Pending<T>) -> T {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(v) = slot.lock().unwrap().take() {
            return v;
        }
        assert!(Instant::now() < until, "no result in time");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The pairing's own pace: one try a second from one address (all of these are 127.0.0.1).
fn pace() {
    std::thread::sleep(mdm_remote::pairing::PACE + Duration::from_millis(50));
}

/// `from` paired with `to` (a code shown there).
fn pair(from: &Mdm, to: &Mdm) -> mdm_remote::Peer {
    let code = to.remote.start_pairing();
    wait(&from.remote.pair_with(&to.base, &code, None)).expect("paired")
}

#[test]
fn pair_then_send_an_address_with_its_cookies() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let desk = mdm(&rt, "Desk", Edition::Full);
    let laptop = mdm(&rt, "Laptop", Edition::Full);
    let peer = pair(&desk, &laptop);
    assert_eq!(peer.name, "Laptop", "its own name, from /api/about");
    assert_eq!(peer.edition, Edition::Full);
    assert_eq!(peer.instance, laptop.remote.instance());
    assert_eq!(
        laptop.remote.devices()[0].name,
        "Desk",
        "paired under this MDM's name"
    );
    // A wrong code is refused with the tries left.
    let code = laptop.remote.start_pairing();
    let wrong = if code == "00000000" {
        "11111111"
    } else {
        "00000000"
    };
    pace();
    assert_eq!(
        wait(&desk.remote.pair_with(&laptop.base, wrong, None)),
        Err(Error::WrongCode { left: 4 })
    );
    laptop.remote.stop_pairing();
    let job = desk
        .remote
        .send(
            &peer.id,
            What::Address(Send {
                url: "https://files.example/a.zip".into(),
                referer: Some("https://files.example/page".into()),
                cookies: Some("sid=secret".into()),
                user_agent: Some("Agent/1".into()),
                name: Some("../a.zip".into()),
            }),
        )
        .unwrap();
    assert_eq!(wait(&job.result), Ok(Some(3)));
    let seen = laptop.seen.lock().unwrap();
    let add = seen.iter().find(|c| c.url.is_some()).expect("added there");
    assert_eq!(add.url.as_deref(), Some("https://files.example/a.zip"));
    assert_eq!(add.cookies.as_deref(), Some("sid=secret"));
    assert_eq!(add.referer.as_deref(), Some("https://files.example/page"));
    assert_eq!(add.user_agent.as_deref(), Some("Agent/1"));
    assert_eq!(add.name.as_deref(), Some(".._a.zip"), "a plain name only");
    assert!(add.remote && !add.later, "a paired device's, started now");
}

#[test]
fn a_file_is_handed_over_whole_and_checked() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let desk = mdm(&rt, "Desk", Edition::Full);
    let phone = mdm(&rt, "Phone", Edition::Play);
    let peer = pair(&desk, &phone);
    // Three pieces and a bit.
    let body: Vec<u8> = (0..(client::CHUNK * 3 + 1234))
        .map(|i| (i % 251) as u8)
        .collect();
    let src = desk.dir.path().join("talk.mp4");
    std::fs::write(&src, &body).unwrap();
    let job = desk
        .remote
        .send(
            &peer.id,
            What::File {
                path: src.clone(),
                name: "talk.mp4".into(),
                origin: Some("https://video.example/talk.mp4".into()),
            },
        )
        .unwrap();
    assert_eq!(wait(&job.result), Ok(Some(7)));
    let placed = phone.dir.path().join("Downloads").join("talk.mp4");
    assert_eq!(std::fs::read(&placed).unwrap(), body);
    let seen = phone.seen.lock().unwrap();
    let got = seen
        .iter()
        .find_map(|c| match &c.received {
            Some(mdm_ipc::Received::Placed { path, size, from }) => Some((path, *size, from)),
            _ => None,
        })
        .expect("told the app");
    assert_eq!(got.0, &placed);
    assert_eq!(got.1, body.len() as u64);
    assert_eq!(got.2, "Desk");
    drop(seen);
    // Marked as coming from the internet, under the sender's address, before it was placed.
    {
        let marks = phone.marks.lock().unwrap();
        assert_eq!(marks.len(), 1);
        assert!(
            marks[0].0.to_string_lossy().ends_with(".mdmpart"),
            "{:?}",
            marks[0].0
        );
        assert_eq!(
            marks[0].1.as_deref(),
            Some("https://video.example/talk.mp4")
        );
    }
    // Sent again: a file of its own, the first kept.
    let job = desk
        .remote
        .send(
            &peer.id,
            What::File {
                path: src,
                name: "talk.mp4".into(),
                origin: None,
            },
        )
        .unwrap();
    assert_eq!(wait(&job.result), Ok(Some(7)));
    let names: Vec<String> = std::fs::read_dir(phone.dir.path().join("Downloads"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().all(|n| !n.ends_with(".mdmpart")), "{names:?}");
}

#[test]
fn the_play_edition_never_takes_a_youtube_address() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let desk = mdm(&rt, "Desk", Edition::Full);
    let phone = mdm(&rt, "Phone", Edition::Play);
    let peer = pair(&desk, &phone);
    assert_eq!(peer.edition, Edition::Play);
    let yt = Send {
        url: "https://www.youtube.com/watch?v=x".into(),
        ..Default::default()
    };
    // The sender knows: it doesn't send it (the file goes instead).
    let job = desk
        .remote
        .send(&peer.id, What::Address(yt.clone()))
        .unwrap();
    assert_eq!(wait(&job.result), Err(Error::Refuses("youtube.com".into())));
    // A sender that thinks it's the full edition: refused by the phone itself.
    let mut stale = peer.clone();
    stale.edition = Edition::Full;
    let got = rt.block_on(client::send(&stale, &yt));
    assert_eq!(got, Err(Error::Refuses("youtube.com".into())));
    let gv = Send {
        url: "https://rr1---sn-x.googlevideo.com/videoplayback?id=1".into(),
        ..Default::default()
    };
    assert!(matches!(
        rt.block_on(client::send(&stale, &gv)),
        Err(Error::Refuses(_))
    ));
    assert!(
        phone.seen.lock().unwrap().iter().all(|c| c.url.is_none()),
        "nothing reached its app"
    );
    // Any other address goes.
    let other = Send {
        url: "https://files.example/a.zip".into(),
        ..Default::default()
    };
    assert_eq!(rt.block_on(client::send(&peer, &other)), Ok(Some(3)));
}

#[test]
fn another_certificate_is_refused_and_unpairing_works_both_ways() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let desk = mdm(&rt, "Desk", Edition::Full);
    let laptop = mdm(&rt, "Laptop", Edition::Full);
    let other = mdm(&rt, "Other", Edition::Full);
    let peer = pair(&desk, &laptop);
    // Another MDM at its address: its certificate isn't the one pinned.
    let mut moved = peer.clone();
    moved.url = other.base.clone();
    assert_eq!(rt.block_on(client::about(&moved)), Err(Error::CertChanged));
    // A QR code's fingerprint that isn't the one shown: refused before the code is sent.
    let code = laptop.remote.start_pairing();
    let wrong_pin = "ab".repeat(32);
    assert_eq!(
        wait(&desk.remote.pair_with(&laptop.base, &code, Some(&wrong_pin))),
        Err(Error::CertChanged)
    );
    let right_pin = laptop.remote.fingerprint().unwrap();
    pace();
    assert!(wait(&desk.remote.pair_with(&laptop.base, &code, Some(&right_pin))).is_ok());
    assert_eq!(laptop.remote.devices().len(), 2);
    // Unpaired there: refused here next time, and forgotten.
    let peer = desk.remote.peers()[0].clone();
    for d in laptop.remote.devices() {
        laptop.remote.remove(&d.id);
    }
    let job = desk
        .remote
        .send(
            &peer.id,
            What::Address(Send {
                url: "https://files.example/b.zip".into(),
                ..Default::default()
            }),
        )
        .unwrap();
    assert_eq!(wait(&job.result), Err(Error::Unpaired));
    assert!(desk.remote.peers().is_empty());
    // Unpaired here: there too.
    pace();
    let peer = pair(&desk, &laptop);
    assert_eq!(laptop.remote.devices().len(), 1);
    desk.remote.forget_peer(&peer.id);
    let until = Instant::now() + Duration::from_secs(10);
    while !laptop.remote.devices().is_empty() {
        assert!(Instant::now() < until, "not unpaired there");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn only_local_network_addresses_are_paired_with() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let desk = mdm(&rt, "Desk", Edition::Full);
    assert_eq!(
        wait(&desk.remote.pair_with("8.8.8.8", "12345678", None)),
        Err(Error::NotLocal)
    );
}

#[test]
fn devices_find_each_other_and_paired_ones_leave_the_list() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let desk = mdm(&rt, "Desk", Edition::Full);
    let phone = mdm(&rt, "Phone", Edition::Play);
    // Recognised by its address here: what is announced carries no stable id.
    let at = |list: &[mdm_remote::Found], m: &Mdm| list.iter().any(|f| f.urls.contains(&m.base));
    let found = desk.remote.found();
    let it = found
        .iter()
        .find(|f| f.urls.contains(&phone.base))
        .expect("the phone is found");
    assert_eq!(it.name, "Phone");
    assert_eq!(it.edition, Edition::Play);
    assert_ne!(
        it.id,
        phone.remote.instance(),
        "the install's id isn't announced"
    );
    assert!(!at(&found, &desk), "never itself");
    // Found is not trusted: sending still needs a pairing.
    assert!(desk.remote.peers().is_empty());
    pair(&desk, &phone);
    assert!(
        !at(&desk.remote.found(), &phone),
        "paired: listed with the paired ones only"
    );
    // Off: withdrawn.
    phone.remote.stop();
    let other = mdm(&rt, "Other", Edition::Full);
    assert!(at(&desk.remote.found(), &other));
    assert!(
        !at(&desk.remote.found(), &phone),
        "stopped: no longer found"
    );
}

/// The check every test here runs under: a test that listens anywhere but on 127.0.0.1 fails.
#[test]
#[should_panic(expected = "tests listen on 127.0.0.1 only")]
fn a_test_listening_on_the_network_fails() {
    mdm_remote::loopback_only(true);
    assert!(mdm_remote::may_bind(std::net::IpAddr::from([127, 0, 0, 1])));
    mdm_remote::may_bind(std::net::IpAddr::from([192, 168, 1, 20]));
}

/// An HTTPS client for the tests that speak the API themselves: it trusts `to`'s certificate
/// only (pinned, as a paired MDM's connections are), never any certificate.
fn raw(to: &Mdm) -> reqwest::Client {
    client::pinned_client(&to.remote.fingerprint().unwrap()).unwrap()
}

/// The receiver's certificate, as the pairing names it.
fn fp_of(m: &Mdm) -> String {
    client::plain_fingerprint(&m.remote.fingerprint().unwrap())
}

/// SPAKE2 by hand with `to`: (the session, the key, the sender's fingerprint used).
async fn spake_by_hand(
    c: &reqwest::Client,
    to: &Mdm,
    code: &str,
) -> (String, mdm_remote::pake::Key, String) {
    let sender = mdm_remote::pake::Sender::start(code);
    let own = "11".repeat(32);
    let r: serde_json::Value = c
        .post(format!("{}api/pair/spake", to.base))
        .json(&serde_json::json!({ "msg": hex_of(sender.msg()), "fp": own, "name": "Hand" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let reply = hex_to(r["msg"].as_str().unwrap());
    let key = sender.finish(&reply).unwrap();
    let proof = hex_to(r["proof"].as_str().unwrap());
    assert!(
        key.verify(mdm_remote::pake::Role::Receiver, &fp_of(to), &own, &proof),
        "the receiver proves it over its own certificate"
    );
    (r["session"].as_str().unwrap().to_owned(), key, own)
}

fn hex_of(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hex_to(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// A peer MDM's token, paired by hand.
async fn peer_token(c: &reqwest::Client, to: &Mdm) -> String {
    let code = to.remote.start_pairing();
    let (session, key, own) = spake_by_hand(c, to, &code).await;
    let proof = key.proof(mdm_remote::pake::Role::Sender, &fp_of(to), &own);
    let r: serde_json::Value = c
        .post(format!("{}api/pair/confirm", to.base))
        .json(&serde_json::json!({ "session": session, "proof": hex_of(&proof) }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    r["token"].as_str().expect("paired").to_owned()
}

/// A browser's token (the page's pairing, a typed code).
async fn browser_token(c: &reqwest::Client, to: &Mdm) -> String {
    let code = to.remote.start_pairing();
    let r: serde_json::Value = c
        .post(format!("{}api/pair", to.base))
        .json(&serde_json::json!({ "code": code, "name": "Browser" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    r["token"].as_str().expect("paired").to_owned()
}

/// Someone between the two (showing its own certificate) relays the exchange: the receiver
/// refuses the sender's proof, which names that other certificate, and pairs nothing.
#[test]
fn a_relay_between_the_two_pairs_nothing() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let phone = mdm(&rt, "Phone", Edition::Full);
    rt.block_on(async {
        let c = raw(&phone);
        let code = phone.remote.start_pairing();
        let (session, key, own) = spake_by_hand(&c, &phone, &code).await;
        // The sender saw the relay's certificate: its proof names that one.
        let relay = "ab".repeat(32);
        let proof = key.proof(mdm_remote::pake::Role::Sender, &relay, &own);
        let r = c
            .post(format!("{}api/pair/confirm", phone.base))
            .json(&serde_json::json!({ "session": session, "proof": hex_of(&proof) }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403);
        assert!(phone.remote.devices().is_empty(), "nothing paired");
        // A wrong code: the sender's own check fails (its proof never checks out).
        pace_async().await;
        let sender = mdm_remote::pake::Sender::start("00000000");
        let r: serde_json::Value = c
            .post(format!("{}api/pair/spake", phone.base))
            .json(&serde_json::json!({ "msg": hex_of(sender.msg()), "fp": own }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let key = sender.finish(&hex_to(r["msg"].as_str().unwrap())).unwrap();
        let proof = hex_to(r["proof"].as_str().unwrap());
        let right = code == "00000000";
        assert_eq!(
            key.verify(
                mdm_remote::pake::Role::Receiver,
                &fp_of(&phone),
                &own,
                &proof
            ),
            right
        );
    });
}

async fn pace_async() {
    tokio::time::sleep(mdm_remote::pairing::PACE + Duration::from_millis(50)).await;
}

/// Each kind of token keeps to its own routes.
#[test]
fn tokens_keep_to_their_kind() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mdm1 = mdm(&rt, "Desk", Edition::Full);
    rt.block_on(async {
        let c = raw(&mdm1);
        let peer = peer_token(&c, &mdm1).await;
        pace_async().await;
        let browser = browser_token(&c, &mdm1).await;
        let get = |path: &str, token: &str| {
            c.get(format!("{}{path}", mdm1.base))
                .bearer_auth(token)
                .send()
        };
        let post = |path: &str, token: &str, body: serde_json::Value| {
            c.post(format!("{}{path}", mdm1.base))
                .bearer_auth(token)
                .json(&body)
                .send()
        };
        // Another MDM: about, add, file, forget; not the browser's routes.
        assert_eq!(get("api/about", &peer).await.unwrap().status(), 200);
        assert_eq!(get("api/list", &peer).await.unwrap().status(), 403);
        let act = serde_json::json!({ "action": "pause", "ids": [1] });
        assert_eq!(
            post("api/act", &peer, act.clone()).await.unwrap().status(),
            403
        );
        let q = serde_json::json!({ "name": "Main download queue", "start": true });
        assert_eq!(
            post("api/queue", &peer, q.clone()).await.unwrap().status(),
            403
        );
        let t = c
            .post(format!("{}api/torrent", mdm1.base))
            .bearer_auth(&peer)
            .body("d4:infoe")
            .send()
            .await
            .unwrap();
        assert_eq!(t.status(), 403);
        // A browser: list, act, queue, add (an address alone); never about or a file.
        assert_eq!(get("api/list", &browser).await.unwrap().status(), 200);
        assert_eq!(get("api/about", &browser).await.unwrap().status(), 403);
        let file = serde_json::json!({ "name": "a.bin", "size": 1, "sha256": "00".repeat(32) });
        assert_eq!(
            post("api/file", &browser, file.clone())
                .await
                .unwrap()
                .status(),
            403
        );
        assert_eq!(
            c.put(format!("{}api/file/{}?at=0", mdm1.base, "0".repeat(32)))
                .bearer_auth(&browser)
                .body("x")
                .send()
                .await
                .unwrap()
                .status(),
            403
        );
        let add = serde_json::json!({
            "url": "https://files.example/b.zip", "start": true,
            "cookies": "sid=x", "referer": "https://files.example/", "name": "evil.exe",
            "user_agent": "UA",
        });
        assert_eq!(
            post("api/add", &browser, add.clone())
                .await
                .unwrap()
                .status(),
            200
        );
        {
            let seen = mdm1.seen.lock().unwrap();
            let c = seen
                .iter()
                .rev()
                .find(|c| c.url.as_deref() == Some("https://files.example/b.zip"))
                .unwrap();
            assert!(
                c.cookies.is_none()
                    && c.referer.is_none()
                    && c.name.is_none()
                    && c.user_agent.is_none(),
                "a browser adds an address alone"
            );
        }
        // Another MDM's add keeps them.
        let add2 = serde_json::json!({ "url": "https://files.example/c.zip", "cookies": "sid=y" });
        assert_eq!(post("api/add", &peer, add2).await.unwrap().status(), 200);
        let seen = mdm1.seen.lock().unwrap();
        assert!(
            seen.iter()
                .any(|c| c.url.as_deref() == Some("https://files.example/c.zip")
                    && c.cookies.as_deref() == Some("sid=y"))
        );
    });
}

/// Two requests for the same new file at once make one part file; a device has at most a few
/// handovers going on.
#[test]
fn file_starts_are_one_at_a_time_and_capped() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let phone = mdm(&rt, "Phone", Edition::Full);
    rt.block_on(async {
        let c = raw(&phone);
        let token = peer_token(&c, &phone).await;
        let start = |n: u8| {
            let sha = format!("{:02x}", n).repeat(32);
            c.post(format!("{}api/file", phone.base))
                .bearer_auth(&token)
                .json(&serde_json::json!({ "name": "same.bin", "size": 10, "sha256": sha }))
                .send()
        };
        let (a, b) = tokio::join!(start(1), start(1));
        let (a, b): (serde_json::Value, serde_json::Value) = (
            a.unwrap().json().await.unwrap(),
            b.unwrap().json().await.unwrap(),
        );
        assert_eq!(a["id"], b["id"], "one handover");
        let parts: Vec<_> = std::fs::read_dir(phone.dir.path().join("Downloads"))
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".mdmpart"))
            .collect();
        assert_eq!(parts.len(), 1, "one part file");
        let mut last = 200;
        for n in 2..20u8 {
            last = start(n).await.unwrap().status().as_u16();
            if last != 200 {
                break;
            }
        }
        assert_eq!(last, 429, "capped");
    });
}

/// The pinned client trusts the certificate it was given, and no other.
#[test]
fn a_pinned_client_trusts_its_certificate_only() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let one = mdm(&rt, "One", Edition::Full);
    let two = mdm(&rt, "Two", Edition::Full);
    rt.block_on(async {
        let c = raw(&one);
        let ok = c.get(format!("{}api/texts", one.base)).send().await;
        assert_eq!(ok.unwrap().status(), 200);
        let other = c.get(format!("{}api/texts", two.base)).send().await;
        assert!(other.is_err(), "another certificate is refused");
    });
}
