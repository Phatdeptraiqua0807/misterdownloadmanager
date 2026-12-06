//! The aria2 RPC server over real sockets on this computer (127.0.0.1 only: any other bind fails
//! the test, `mdm_remote::loopback_only`): JSON-RPC over HTTP POST and GET, the secret and its
//! pacing, the Host and Origin checks, CORS for pages let in, who may choose any folder, the
//! limits (size, bodies at once, idle connections), and a WebSocket with its answers, its
//! notifications (once it gave the secret) and its limits. The app is played by a list of rows.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::{SinkExt, StreamExt};
use mdm_aria2::{Config, Server, Status};
use mdm_ipc::aria2::{Acted, Answer, Ask, Global, Row, Snapshot};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

const SECRET: &str = "a-long-test-secret";

#[derive(Default)]
struct App {
    rows: Mutex<Vec<Row>>,
    /// Each add's `local` (may choose any folder).
    locals: Mutex<Vec<bool>>,
    /// Asks answered at once now, and the most at once so far; `slow`: each takes this long.
    now: AtomicUsize,
    most: AtomicUsize,
    /// The lists asked for so far (each a snapshot of the downloads).
    lists: AtomicUsize,
    slow: Option<Duration>,
}

impl mdm_aria2::rpc::Backend for App {
    fn ask(&self, ask: Ask) -> Option<Answer> {
        let n = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(n, Ordering::SeqCst);
        if let Some(d) = self.slow {
            std::thread::sleep(d);
        }
        self.now.fetch_sub(1, Ordering::SeqCst);
        if let Ask::Add(a) = &ask {
            self.locals.lock().unwrap().push(a.local);
        }
        if ask == Ask::List {
            self.lists.fetch_add(1, Ordering::SeqCst);
        }
        let mut rows = self.rows.lock().unwrap();
        Some(match ask {
            Ask::List => Answer::Snapshot(Snapshot {
                rows: rows.clone(),
                global: Global::default(),
            }),
            Ask::Add(a) => {
                rows.push(Row {
                    gid: a.gid.clone(),
                    id: Some(1),
                    status: "waiting".into(),
                    uri: a.uri.clone().unwrap_or_default(),
                    ..Default::default()
                });
                Answer::Gid(a.gid)
            }
            Ask::Act { gids, .. } => Answer::Acted(Acted {
                done: gids,
                skipped: Vec::new(),
            }),
            Ask::Change { .. } => Answer::Ok,
        })
    }
}

struct Running {
    server: Server,
    app: Arc<App>,
    port: u16,
}

fn start(rt: &tokio::runtime::Handle, pages: bool) -> Running {
    start_with(
        rt,
        App::default(),
        Config {
            pages,
            ..Default::default()
        },
    )
}

/// A server for `app` on 127.0.0.1, any free port, with `config` (its secret: [`SECRET`]).
fn start_with(rt: &tokio::runtime::Handle, app: App, config: Config) -> Running {
    mdm_remote::loopback_only(true);
    let app = Arc::new(app);
    let server = Server::new(rt.clone(), app.clone(), "0.0.0-test");
    server.apply(Config {
        on: true,
        port: 0,
        secret: SECRET.into(),
        ..config
    });
    let Status::Listening(addrs) = server.status() else {
        panic!("not listening: {:?}", server.status());
    };
    assert!(addrs.iter().all(|a| a.ip().is_loopback()), "{addrs:?}");
    Running {
        port: addrs[0].port(),
        server,
        app,
    }
}

fn call(method: &str, token: &str, params: Value) -> Value {
    let mut p = vec![json!(format!("token:{token}"))];
    if let Value::Array(a) = params {
        p.extend(a);
    }
    json!({"jsonrpc": "2.0", "id": "t", "method": method, "params": p})
}

async fn post(port: u16, body: &Value, headers: &[(&str, &str)]) -> (u16, Value) {
    let mut r = reqwest::Client::new()
        .post(format!("http://127.0.0.1:{port}/jsonrpc"))
        .body(body.to_string());
    for (k, v) in headers {
        r = r.header(*k, *v);
    }
    let res = r.send().await.unwrap();
    let status = res.status().as_u16();
    (status, res.json().await.unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread")]
async fn calls_need_the_secret_and_a_wrong_one_is_paced() {
    let s = start(&tokio::runtime::Handle::current(), false);
    let (code, r) = post(s.port, &call("aria2.getVersion", SECRET, json!([])), &[]).await;
    assert_eq!(code, 200);
    assert_eq!(r["result"]["version"], mdm_aria2::rpc::ARIA2_VERSION, "{r}");
    let (_, r) = post(s.port, &call("aria2.getVersion", "wrong", json!([])), &[]).await;
    assert_eq!(r["error"]["message"], "Unauthorized");
    // Right after a wrong one, even the right secret isn't read.
    let (_, r) = post(s.port, &call("aria2.getVersion", SECRET, json!([])), &[]).await;
    assert_eq!(r["error"]["message"], "Unauthorized");
    // An Origin a program sends is its own choice: the same address is the same caller,
    // whatever Origin it names.
    for origin in [
        "chrome-extension://abcdefghijklmnop",
        "chrome-extension://another",
    ] {
        let ext = [("origin", origin)];
        let (_, r) = post(s.port, &call("aria2.getVersion", SECRET, json!([])), &ext).await;
        assert_eq!(r["error"]["message"], "Unauthorized", "{origin}");
    }
    // Its pace over, the script's right secret is taken again.
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let (_, r) = post(s.port, &call("aria2.getVersion", SECRET, json!([])), &[]).await;
        if r["result"].is_object() {
            break;
        }
        assert!(Instant::now() < until, "still paced: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // The lists need no secret.
    let (_, r) = post(
        s.port,
        &json!({"jsonrpc":"2.0","id":1,"method":"system.listMethods"}),
        &[],
    )
    .await;
    assert!(r["result"].as_array().unwrap().len() > 20);
    s.server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn hosts_and_pages_are_checked() {
    let s = start(&tokio::runtime::Handle::current(), false);
    let v = call("aria2.getGlobalStat", SECRET, json!([]));
    // DNS rebinding: a page's own name pointed at 127.0.0.1.
    let (code, _) = post(s.port, &v, &[("host", "rebind.example:6800")]).await;
    assert_eq!(code, 421);
    let (code, _) = post(s.port, &v, &[("host", "localhost:6800")]).await;
    assert_eq!(code, 200);
    // Another site's page: refused unless pages are let in, whatever it sends.
    let (code, r) = post(s.port, &v, &[("origin", "https://evil.example")]).await;
    assert_eq!((code, r["error"]["code"].clone()), (403, json!(1)));
    let (code, _) = post(s.port, &v, &[("sec-fetch-site", "cross-site")]).await;
    assert_eq!(code, 403);
    let (code, _) = post(s.port, &v, &[("origin", "null")]).await;
    assert_eq!(code, 403);
    // Its preflight too: no CORS headers, so its scripts can't read anything.
    let pre = reqwest::Client::new()
        .request(
            reqwest::Method::OPTIONS,
            format!("http://127.0.0.1:{}/jsonrpc", s.port),
        )
        .header("origin", "https://evil.example")
        .header("access-control-request-method", "POST")
        .send()
        .await
        .unwrap();
    assert_eq!(pre.status().as_u16(), 403);
    assert!(pre.headers().get("access-control-allow-origin").is_none());
    // A page of the server itself is its own.
    let (code, _) = post(
        s.port,
        &v,
        &[("origin", &format!("http://127.0.0.1:{}", s.port))],
    )
    .await;
    assert_eq!(code, 200);
    s.server.stop();

    // Pages let in (AriaNg in a tab): CORS for their origin, Chrome's private network asked.
    let s = start(&tokio::runtime::Handle::current(), true);
    let res = reqwest::Client::new()
        .post(format!("http://127.0.0.1:{}/jsonrpc", s.port))
        .header("origin", "http://127.0.0.1:6880")
        .body(v.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(
        res.headers().get("access-control-allow-origin").unwrap(),
        "http://127.0.0.1:6880"
    );
    let pre = reqwest::Client::new()
        .request(
            reqwest::Method::OPTIONS,
            format!("http://127.0.0.1:{}/jsonrpc", s.port),
        )
        .header("origin", "https://ariang.example")
        .header("access-control-request-method", "POST")
        .header("access-control-request-private-network", "true")
        .send()
        .await
        .unwrap();
    assert_eq!(pre.status().as_u16(), 204);
    assert_eq!(
        pre.headers()
            .get("access-control-allow-private-network")
            .unwrap(),
        "true"
    );
    // Still with the secret only.
    let (_, r) = post(
        s.port,
        &call("aria2.getGlobalStat", "guess", json!([])),
        &[("origin", "https://ariang.example")],
    )
    .await;
    assert_eq!(r["error"]["message"], "Unauthorized");
    // A page on this computer that guesses slows only itself: a program goes on.
    let (_, r) = post(s.port, &call("aria2.getGlobalStat", SECRET, json!([])), &[]).await;
    assert!(r["result"].is_object(), "{r}");
    s.server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_program_here_chooses_any_folder() {
    let s = start(&tokio::runtime::Handle::current(), true);
    let add = call("aria2.addUri", SECRET, json!([["https://a.example/f.bin"]]));
    post(s.port, &add, &[]).await;
    post(
        s.port,
        &add,
        &[("origin", "chrome-extension://abcdefghijklmnop")],
    )
    .await;
    post(s.port, &add, &[("origin", "https://ariang.example")]).await;
    // The app is told: a program may choose any folder; an add-on or a page only MDM's own.
    assert_eq!(*s.app.locals.lock().unwrap(), vec![true, false, false]);
    s.server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_few_bodies_at_once() {
    let app = App {
        slow: Some(Duration::from_millis(300)),
        ..Default::default()
    };
    let s = start_with(&tokio::runtime::Handle::current(), app, Config::default());
    let calls = (0..mdm_aria2::BODIES * 3).map(|_| {
        let port = s.port;
        tokio::spawn(async move {
            post(port, &call("aria2.getGlobalStat", SECRET, json!([])), &[]).await
        })
    });
    for c in futures::future::join_all(calls).await {
        let (code, r) = c.unwrap();
        assert_eq!(code, 200, "{r}");
    }
    // Every call was answered, never more than BODIES at once.
    let most = s.app.most.load(Ordering::SeqCst);
    assert!(most <= mdm_aria2::BODIES && most > 0, "{most} at once");
    s.server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn idle_connections_are_closed() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let config = Config {
        idle: Some(Duration::from_millis(500)),
        ..Default::default()
    };
    let s = start_with(&tokio::runtime::Handle::current(), App::default(), config);
    // Nothing sent at all; then half a request's headers; then a body that stops coming.
    for sent in [
        String::new(),
        "POST /jsonrpc HTTP/1.1\r\nHost: 127.0.0.1\r\n".to_owned(),
        "POST /jsonrpc HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 100\r\n\r\n{\"id\":"
            .to_owned(),
    ] {
        let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", s.port))
            .await
            .unwrap();
        tcp.write_all(sent.as_bytes()).await.unwrap();
        let mut rest = Vec::new();
        let read = tokio::time::timeout(Duration::from_secs(20), tcp.read_to_end(&mut rest)).await;
        assert!(read.is_ok(), "still open: {sent:?}");
    }
    s.server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn get_requests_and_limits() {
    use base64::Engine;
    let s = start(&tokio::runtime::Handle::current(), false);
    let params = base64::engine::general_purpose::STANDARD
        .encode(json!([format!("token:{SECRET}")]).to_string());
    let base = format!("http://127.0.0.1:{}/jsonrpc", s.port);
    let r: Value = reqwest::get(format!(
        "{base}?method=aria2.getVersion&id=foo&params={}",
        params.replace('=', "%3D")
    ))
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    assert_eq!(r["id"], "foo");
    assert!(r["result"]["enabledFeatures"].is_array(), "{r}");
    // JSONP would hand any page the answer through a script tag.
    let jsonp = reqwest::get(format!(
        "{base}?method=aria2.getVersion&id=foo&params={params}&jsoncallback=cb"
    ))
    .await
    .unwrap();
    assert_eq!(jsonp.status().as_u16(), 400);
    // Too large a request is refused by its length, before any of it is read: only the headers
    // are sent (a client still writing a large body may see the connection close instead of
    // the answer, as macOS's does).
    {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", s.port))
            .await
            .unwrap();
        let head = format!(
            "POST /jsonrpc HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\n\r\n",
            s.port,
            mdm_aria2::rpc::MAX_TORRENT * 2
        );
        tcp.write_all(head.as_bytes()).await.unwrap();
        let mut answer = vec![0u8; 512];
        let n = tokio::time::timeout(Duration::from_secs(10), tcp.read(&mut answer))
            .await
            .expect("an answer before the body")
            .unwrap();
        let answer = String::from_utf8_lossy(&answer[..n]);
        assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");
    }
    // Only /jsonrpc is served.
    let other = reqwest::get(format!("http://127.0.0.1:{}/rpc", s.port))
        .await
        .unwrap();
    assert_eq!(other.status().as_u16(), 404);
    s.server.stop();
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn socket(port: u16) -> Socket {
    tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/jsonrpc"))
        .await
        .unwrap()
        .0
}

/// Whether the socket closes (or fails) within `wait`, whatever it sends before.
async fn closes(ws: &mut Socket, wait: Duration) -> bool {
    let until = Instant::now() + wait;
    while Instant::now() < until {
        if let Ok(None | Some(Err(_)) | Some(Ok(Message::Close(_)))) =
            tokio::time::timeout(Duration::from_millis(500), ws.next()).await
        {
            return true;
        }
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn a_websocket_must_give_the_secret() {
    let config = Config {
        auth_wait: Some(Duration::from_millis(500)),
        ..Default::default()
    };
    let s = start_with(&tokio::runtime::Handle::current(), App::default(), config);
    // Silent: closed.
    let mut silent = socket(s.port).await;
    assert!(closes(&mut silent, Duration::from_secs(20)).await);
    // Only lists, or a wrong secret: closed too.
    let mut lister = socket(s.port).await;
    lister
        .send(Message::text(
            json!({"jsonrpc":"2.0","id":1,"method":"system.listMethods"}).to_string(),
        ))
        .await
        .unwrap();
    assert!(closes(&mut lister, Duration::from_secs(20)).await);
    // Too large a message: closed.
    let mut big = socket(s.port).await;
    let _ = big
        .send(Message::text("x".repeat(mdm_aria2::MAX_MESSAGE + 1)))
        .await;
    assert!(closes(&mut big, Duration::from_secs(20)).await);
    s.server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn notifications_only_after_the_secret() {
    let s = start(&tokio::runtime::Handle::current(), false);
    s.app.rows.lock().unwrap().push(Row {
        gid: "1000000000000001".into(),
        status: "waiting".into(),
        ..Default::default()
    });
    let mut stranger = socket(s.port).await;
    let mut owner = socket(s.port).await;
    owner
        .send(Message::text(
            call("aria2.getVersion", SECRET, json!([])).to_string(),
        ))
        .await
        .unwrap();
    // The server's first look at the downloads (with a WebSocket open: getVersion asks the app
    // nothing) is what changes are told against: the download starts only after it.
    let until = Instant::now() + Duration::from_secs(30);
    while s.app.lists.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < until, "the downloads were never looked at");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    s.app.rows.lock().unwrap()[0].status = "active".into();
    let mut told = false;
    while !told {
        assert!(Instant::now() < until, "no notification");
        if let Ok(Some(Ok(Message::Text(t)))) =
            tokio::time::timeout(Duration::from_secs(2), owner.next()).await
        {
            told = t.as_str().contains("aria2.onDownloadStart");
        }
    }
    // The socket that never gave the secret got nothing (pings aside).
    while let Ok(Some(Ok(m))) =
        tokio::time::timeout(Duration::from_millis(300), stranger.next()).await
    {
        assert!(!matches!(m, Message::Text(_)), "{m:?}");
    }
    s.server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_websocket_answers_and_is_told() {
    let s = start(&tokio::runtime::Handle::current(), false);
    let (mut ws, _) =
        tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{}/jsonrpc", s.port))
            .await
            .unwrap();
    ws.send(Message::text(
        call("aria2.addUri", SECRET, json!([["https://a.example/f.bin"]])).to_string(),
    ))
    .await
    .unwrap();
    let mut gid = None;
    let mut started = false;
    let until = Instant::now() + Duration::from_secs(20);
    while !(gid.is_some() && started) {
        assert!(Instant::now() < until, "no answer or notification");
        // The app starts the download it was given.
        if let Some(g) = &gid {
            for r in s.app.rows.lock().unwrap().iter_mut() {
                if &r.gid == g {
                    r.status = "active".into();
                }
            }
        }
        let next = tokio::time::timeout(Duration::from_secs(2), ws.next()).await;
        let Ok(Some(Ok(Message::Text(t)))) = next else {
            continue;
        };
        let v: Value = serde_json::from_str(t.as_str()).unwrap();
        if v["id"] == "t" {
            gid = Some(v["result"].as_str().unwrap().to_owned());
        } else if v["method"] == "aria2.onDownloadStart" {
            assert_eq!(
                Some(v["params"][0]["gid"].as_str().unwrap()),
                gid.as_deref()
            );
            assert!(v.get("id").is_none());
            started = true;
        }
    }
    // A new secret ends the open WebSocket: its old secret is no good.
    s.server.apply(Config {
        on: true,
        port: s.port,
        secret: "another-long-secret".into(),
        ..Default::default()
    });
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < until, "the WebSocket stayed open");
        if let Ok(None | Some(Err(_)) | Some(Ok(Message::Close(_)))) =
            tokio::time::timeout(Duration::from_secs(3), ws.next()).await
        {
            break;
        }
    }
    s.server.stop();
}

#[test]
fn a_taken_port_says_so() {
    mdm_remote::loopback_only(true);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let server = Server::new(rt.handle().clone(), Arc::new(App::default()), "0");
    server.apply(Config {
        on: true,
        port,
        secret: SECRET.into(),
        ..Default::default()
    });
    assert_eq!(server.status(), Status::PortInUse(port));
    // Without a secret nothing listens.
    server.apply(Config {
        on: true,
        port: 0,
        ..Default::default()
    });
    assert_eq!(server.status(), Status::NoSecret);
    server.stop();
    assert_eq!(server.status(), Status::Off);
}
