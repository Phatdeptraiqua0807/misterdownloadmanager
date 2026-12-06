//! The remote control's web server: the page (`web/`, built in) and its API. Every API request
//! but pairing and the page's texts needs a paired device's token (`Authorization: Bearer …`);
//! every request must name this server (`Host`) and come from its own page (`Origin`), and
//! every answer forbids framing, sniffing and caching.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Query, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;

use crate::Inner;
use crate::pairing::Check;

/// The largest .torrent file taken (as the app's own limit, mdm_torrent::MAX_TORRENT_FILE).
const MAX_TORRENT: usize = 10 << 20;
/// The largest other request body.
const MAX_BODY: usize = 64 << 10;
/// The longest address taken.
const MAX_URL: usize = 8192;
/// The longest Cookie, Referer or User-Agent taken with an address (#2141).
const MAX_HEADER: usize = 16 << 10;
/// The largest piece of a file handed over (#2141), a little over the sender's.
const MAX_PIECE: usize = crate::client::CHUNK + (64 << 10);
/// How long the app gets to answer.
const ANSWER_WAIT: Duration = Duration::from_secs(5);

pub struct State {
    inner: Arc<Inner>,
    pub hosts: Vec<String>,
    generation: u64,
}

impl State {
    pub fn new(inner: Arc<Inner>, hosts: Vec<String>, generation: u64) -> Arc<State> {
        Arc::new(State {
            inner,
            hosts,
            generation,
        })
    }
}

type S = axum::extract::State<Arc<State>>;

/// The connection's other end (for the log of pairing tries; tokens are never logged).
#[derive(Clone, Copy, Debug)]
pub struct Peer(pub SocketAddr);

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, crate::tls::Listener>>
    for Peer
{
    fn connect_info(stream: axum::serve::IncomingStream<'_, crate::tls::Listener>) -> Self {
        Peer(*stream.remote_addr())
    }
}

pub fn router(state: Arc<State>) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { asset("text/html; charset=utf-8", PAGE) }),
        )
        .route(
            "/app.js",
            get(|| async { asset("text/javascript; charset=utf-8", SCRIPT) }),
        )
        .route(
            "/app.css",
            get(|| async { asset("text/css; charset=utf-8", STYLE) }),
        )
        .route(
            "/icon.png",
            get(|| async { ([(header::CONTENT_TYPE, "image/png")], ICON).into_response() }),
        )
        .route(
            "/manifest.webmanifest",
            get(|| async { asset("application/manifest+json", MANIFEST) }),
        )
        .route("/api/texts", get(texts))
        .route("/api/pair", post(pair))
        .route("/api/pair/spake", post(pair_spake))
        .route("/api/pair/confirm", post(pair_confirm))
        .route("/api/list", get(list))
        .route("/api/add", post(add))
        .route(
            "/api/torrent",
            post(torrent).layer(DefaultBodyLimit::max(MAX_TORRENT)),
        )
        .route("/api/act", post(act))
        .route("/api/queue", post(queue))
        .route("/api/forget", post(forget))
        .route("/api/about", get(about))
        .route("/api/file", post(file_start))
        .route(
            "/api/file/{id}",
            axum::routing::put(file_piece).layer(DefaultBodyLimit::max(MAX_PIECE)),
        )
        .route("/api/file/{id}/done", post(file_done))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(axum::middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

static PAGE: &str = include_str!("../web/index.html");
static SCRIPT: &str = include_str!("../web/app.js");
static STYLE: &str = include_str!("../web/app.css");
/// The app's icon (art/), for the page's tab and a phone's home screen.
static ICON: &[u8] = include_bytes!("../../app/assets/icons/app/mdm-256.png");
static MANIFEST: &str = include_str!("../web/manifest.webmanifest");

fn asset(kind: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, kind)], body).into_response()
}

/// An error answer, shaped as the automation API's (`mdm_ipc::api::ErrorAnswer`).
fn error(status: StatusCode, code: &str) -> Response {
    let body = mdm_ipc::api::line(&mdm_ipc::api::ErrorAnswer {
        error: code.replace('-', " "),
        code: Some(code.to_owned()),
    });
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

fn json(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

/// Checks every request before it is handled, and hardens every answer.
async fn guard(s: S, req: Request, next: Next) -> Response {
    // A connection opened before the remote control was turned off or moved.
    if s.inner.state.lock().unwrap().generation != s.generation {
        return error(StatusCode::SERVICE_UNAVAILABLE, "stopped");
    }
    let headers = req.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    // DNS rebinding: a web page's own name pointed at this computer.
    if !crate::addrs::host_allowed(crate::addrs::host_of(&host), &s.hosts) {
        return error(StatusCode::MISDIRECTED_REQUEST, "unknown-host");
    }
    // Another site's page sending requests here (its scripts can't read the token, but none of
    // its requests are taken either). The page itself may be opened from a link anywhere.
    if req.uri().path().starts_with("/api/") && !same_origin(headers, &host) {
        return error(StatusCode::FORBIDDEN, "other-origin");
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
             connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; \
             frame-ancestors 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        h.insert(name, HeaderValue::from_static(value));
    }
    h.insert(
        "cross-origin-opener-policy",
        HeaderValue::from_static("same-origin"),
    );
    h.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    res
}

/// No `Origin`, or this server's own (`https://` + the `Host` asked for); and not a request a
/// browser marks as sent from another site.
fn same_origin(headers: &HeaderMap, host: &str) -> bool {
    let cross = headers
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("cross-site"));
    let origin = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok());
    // MDM's browser extension (#157): its requests carry its own origin, which no web page can
    // send, and a token like any other.
    if origin.is_some_and(|o| {
        [
            "chrome-extension://",
            "moz-extension://",
            "safari-web-extension://",
        ]
        .iter()
        .any(|p| o.starts_with(p))
    }) {
        return true;
    }
    let origin_ok = match origin {
        None => true,
        Some(o) => o.eq_ignore_ascii_case(&format!("https://{host}")),
    };
    origin_ok && !cross
}

/// A request from a paired device: its id and kind.
pub struct Paired {
    id: String,
    kind: crate::devices::Kind,
}

/// A request from a browser's page or the browser add-on (`Kind::Browser`): the routes paired
/// devices had before #2141 (list, act, queue, torrent). Another MDM's token is refused them.
pub struct Browser;

/// A request from another MDM (Send to device, `Kind::Peer`): about and file handovers. A
/// browser's token is refused them.
pub struct PeerMdm(String);

fn wrong_kind() -> Response {
    error(StatusCode::FORBIDDEN, "wrong-kind")
}

impl FromRequestParts<Arc<State>> for Browser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, s: &Arc<State>) -> Result<Self, Response> {
        let p = Paired::from_request_parts(parts, s).await?;
        match p.kind {
            crate::devices::Kind::Browser => Ok(Browser),
            _ => Err(wrong_kind()),
        }
    }
}

impl FromRequestParts<Arc<State>> for PeerMdm {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, s: &Arc<State>) -> Result<Self, Response> {
        let p = Paired::from_request_parts(parts, s).await?;
        match p.kind {
            crate::devices::Kind::Peer => Ok(PeerMdm(p.id)),
            _ => Err(wrong_kind()),
        }
    }
}

impl FromRequestParts<Arc<State>> for Paired {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, s: &Arc<State>) -> Result<Self, Response> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|t| !t.is_empty() && t.len() <= 128);
        let device = token.and_then(|t| s.inner.devices.lock().unwrap().check(t));
        match device {
            Some(d) => Ok(Paired {
                id: d.id,
                kind: d.kind,
            }),
            None => Err(error(StatusCode::UNAUTHORIZED, "not-paired")),
        }
    }
}

/// Hand `cmd` (marked remote) to the app: its answer, None when it gave none in time.
async fn ask_raw(s: &State, mut cmd: mdm_ipc::Command) -> Option<String> {
    cmd.remote = true;
    let sink = s.inner.sink.clone();
    tokio::task::spawn_blocking(move || sink.ask(cmd, ANSWER_WAIT))
        .await
        .ok()
        .flatten()
}

/// Hand `cmd` (marked remote) to the app and answer with what it says.
async fn ask(s: &State, cmd: mdm_ipc::Command) -> Response {
    match ask_raw(s, cmd).await {
        Some(a) => json(a),
        None => error(StatusCode::SERVICE_UNAVAILABLE, "no-answer"),
    }
}

#[derive(Deserialize)]
struct LangQuery {
    #[serde(default)]
    lang: String,
}

async fn texts(s: S, Query(q): Query<LangQuery>) -> Response {
    let lang: String = q.lang.chars().take(200).collect();
    let texts = (s.inner.texts)(&lang);
    json(serde_json::to_string(&texts).unwrap_or_default())
}

#[derive(Deserialize)]
struct PairBody {
    code: String,
    #[serde(default)]
    name: String,
}

async fn pair(
    s: S,
    ConnectInfo(peer): ConnectInfo<Peer>,
    axum::Json(b): axum::Json<PairBody>,
) -> Response {
    let check = s.inner.pairing.lock().unwrap().check(&b.code, peer.0.ip());
    match check {
        Check::Right => {
            let (device, token) = s.inner.devices.lock().unwrap().add(&b.name);
            s.inner.pairing.lock().unwrap().done(&device.name);
            tracing::info!("remote control: {} paired ({})", device.name, peer.0.ip());
            // The app shows it (Options' list, the pairing window).
            s.inner.sink.wake();
            json(
                serde_json::json!({ "token": token, "id": device.id, "name": device.name })
                    .to_string(),
            )
        }
        Check::Wrong { left } => {
            tracing::info!("remote control: a wrong pairing code ({})", peer.0.ip());
            let body = serde_json::json!({
                "error": "wrong code", "code": "wrong-code", "left": left
            });
            (
                StatusCode::FORBIDDEN,
                [(header::CONTENT_TYPE, "application/json")],
                body.to_string(),
            )
                .into_response()
        }
        Check::NoCode => error(StatusCode::GONE, "no-code"),
        Check::TooSoon => error(StatusCode::TOO_MANY_REQUESTS, "too-soon"),
    }
}

async fn list(s: S, _: Browser) -> Response {
    ask(
        &s,
        mdm_ipc::Command {
            query: Some("list".into()),
            ..Default::default()
        },
    )
    .await
}

#[derive(Deserialize)]
struct SpakeBody {
    /// The sender's SPAKE2 message, hex.
    msg: String,
    /// The sender's own certificate's SHA-256, hex.
    fp: String,
    #[serde(default)]
    name: String,
}

/// An exchange waiting for the sender's proof.
pub struct PakeWait {
    key: crate::pake::Key,
    code: String,
    name: String,
    sender_fp: String,
    receiver_fp: String,
    peer: std::net::IpAddr,
    until: std::time::Instant,
}

/// How long a sender has to prove itself, and how many exchanges may wait at once.
const PAKE_WAIT: Duration = Duration::from_secs(30);
const PAKE_MOST: usize = 32;

fn hex_of(s: &str, most: usize) -> Option<Vec<u8>> {
    (s.len() <= most * 2)
        .then(|| hex::decode(s.trim()).ok())
        .flatten()
}

/// Another MDM pairs (#2141, pake.rs): SPAKE2 over the code shown here, paced and counted as a
/// typed code. Answered with this side's message and its proof; the sender's proof comes next
/// (`/api/pair/confirm`), and only then is it paired.
async fn pair_spake(
    s: S,
    ConnectInfo(peer): ConnectInfo<Peer>,
    axum::Json(b): axum::Json<SpakeBody>,
) -> Response {
    let (Some(msg), Some(sender_fp)) = (hex_of(&b.msg, 256), hex_of(&b.fp, 32)) else {
        return error(StatusCode::BAD_REQUEST, "bad-request");
    };
    let Some(receiver_fp) = s
        .inner
        .state
        .lock()
        .unwrap()
        .fingerprint
        .as_deref()
        .map(crate::client::plain_fingerprint)
    else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "no-certificate");
    };
    let attempt = s.inner.pairing.lock().unwrap().attempt(peer.0.ip());
    let (code, left) = match attempt {
        Ok(a) => a,
        Err(Check::Wrong { left }) => {
            let body =
                serde_json::json!({ "error": "no tries left", "code": "wrong-code", "left": left });
            return (
                StatusCode::FORBIDDEN,
                [(header::CONTENT_TYPE, "application/json")],
                body.to_string(),
            )
                .into_response();
        }
        Err(Check::NoCode) => return error(StatusCode::GONE, "no-code"),
        Err(_) => return error(StatusCode::TOO_MANY_REQUESTS, "too-soon"),
    };
    let Some((reply, key)) = crate::pake::receive(&code, &msg) else {
        return error(StatusCode::BAD_REQUEST, "bad-request");
    };
    let sender_fp = hex::encode(sender_fp);
    let proof = key.proof(crate::pake::Role::Receiver, &receiver_fp, &sender_fp);
    let session = hex::encode(crate::devices::random(16));
    {
        let mut waits = s.inner.pake.lock().unwrap();
        let now = std::time::Instant::now();
        waits.retain(|_, w| w.until > now);
        if waits.len() >= PAKE_MOST {
            return error(StatusCode::TOO_MANY_REQUESTS, "too-soon");
        }
        waits.insert(
            session.clone(),
            PakeWait {
                key,
                code,
                name: b.name,
                sender_fp,
                receiver_fp,
                peer: peer.0.ip(),
                until: now + PAKE_WAIT,
            },
        );
    }
    json(
        serde_json::json!({
            "session": session,
            "msg": hex::encode(reply),
            "proof": hex::encode(proof),
            "left": left,
        })
        .to_string(),
    )
}

#[derive(Deserialize)]
struct ConfirmBody {
    session: String,
    proof: String,
}

/// The sender proves it derived the same key over the same certificates: it is paired, as
/// another MDM (`Kind::Peer`), and gets its token.
async fn pair_confirm(
    s: S,
    ConnectInfo(peer): ConnectInfo<Peer>,
    axum::Json(b): axum::Json<ConfirmBody>,
) -> Response {
    let wait = s.inner.pake.lock().unwrap().remove(b.session.trim());
    let Some(w) = wait.filter(|w| w.until > std::time::Instant::now() && w.peer == peer.0.ip())
    else {
        return error(StatusCode::GONE, "no-code");
    };
    let Some(proof) = hex_of(&b.proof, 64) else {
        return error(StatusCode::BAD_REQUEST, "bad-request");
    };
    if !w.key.verify(
        crate::pake::Role::Sender,
        &w.receiver_fp,
        &w.sender_fp,
        &proof,
    ) {
        tracing::info!(
            "remote control: a pairing proof didn't match ({})",
            peer.0.ip()
        );
        return error(StatusCode::FORBIDDEN, "wrong-code");
    }
    if !s.inner.pairing.lock().unwrap().confirmed(&w.code) {
        return error(StatusCode::GONE, "no-code");
    }
    let (device, token) = s.inner.devices.lock().unwrap().add_kind(
        &w.name,
        crate::devices::Kind::Peer,
        Some(w.sender_fp),
    );
    s.inner.pairing.lock().unwrap().done(&device.name);
    tracing::info!("send to device: {} paired ({})", device.name, peer.0.ip());
    s.inner.sink.wake();
    json(serde_json::json!({ "token": token, "id": device.id, "name": device.name }).to_string())
}

#[derive(Deserialize)]
struct AddBody {
    url: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    queue: Option<String>,
    /// Start now (else it waits in `queue`, the main queue by default).
    #[serde(default)]
    start: bool,
    /// Another MDM sending a download (#2141): what its request needs, and its file's name.
    #[serde(default)]
    referer: Option<String>,
    #[serde(default)]
    cookies: Option<String>,
    #[serde(default)]
    user_agent: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

/// A header's value as sent: none when empty, refused when too long or not one line.
fn header_value(v: Option<String>) -> Result<Option<String>, ()> {
    match v.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()) {
        Some(v) if v.len() > MAX_HEADER || v.chars().any(char::is_control) => Err(()),
        v => Ok(v),
    }
}

async fn add(s: S, p: Paired, axum::Json(mut b): axum::Json<AddBody>) -> Response {
    // A browser's page or add-on adds an address as before #2141: what a request needs and a
    // file's name come from another MDM only.
    if p.kind == crate::devices::Kind::Browser {
        b.referer = None;
        b.cookies = None;
        b.user_agent = None;
        b.name = None;
    }
    let url = b.url.trim();
    if url.is_empty() || url.len() > MAX_URL {
        return error(StatusCode::BAD_REQUEST, "bad-address");
    }
    // The Play edition never downloads from these sites, whoever sends the address: the sender
    // hands over the file instead (edition.rs).
    let edition = s.inner.state.lock().unwrap().config.edition;
    if let Some(site) = edition.refuses(url) {
        let body = serde_json::json!({
            "error": "this edition doesn't download from this site",
            "code": "edition-refuses",
            "site": site,
        });
        return (
            StatusCode::FORBIDDEN,
            [(header::CONTENT_TYPE, "application/json")],
            body.to_string(),
        )
            .into_response();
    }
    let (Ok(referer), Ok(cookies), Ok(user_agent)) = (
        header_value(b.referer),
        header_value(b.cookies),
        header_value(b.user_agent),
    ) else {
        return error(StatusCode::BAD_REQUEST, "bad-header");
    };
    // A plain file name only: the app numbers it in the category's folder.
    let name = b
        .name
        .map(|n| mdm_engine::naming::sanitize(&n))
        .filter(|n| n != "download");
    ask(
        &s,
        mdm_ipc::Command {
            url: Some(url.to_owned()),
            category: b.category.filter(|c| !c.is_empty()),
            queue: b.queue.filter(|q| !q.is_empty()),
            later: !b.start,
            silent: true,
            referer,
            cookies,
            user_agent,
            name,
            ..Default::default()
        },
    )
    .await
}

#[derive(Deserialize)]
struct TorrentQuery {
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    queue: Option<String>,
    #[serde(default)]
    start: bool,
}

async fn torrent(s: S, _: Browser, Query(q): Query<TorrentQuery>, body: Bytes) -> Response {
    // A .torrent file is a bencoded dictionary.
    if body.first() != Some(&b'd') {
        return error(StatusCode::BAD_REQUEST, "not-a-torrent");
    }
    ask(
        &s,
        mdm_ipc::Command {
            torrent_file: Some(body.to_vec()),
            category: q.category.filter(|c| !c.is_empty()),
            queue: q.queue.filter(|q| !q.is_empty()),
            later: !q.start,
            silent: true,
            ..Default::default()
        },
    )
    .await
}

#[derive(Deserialize)]
struct ActBody {
    action: String,
    ids: Vec<u64>,
}

async fn act(s: S, _: Browser, axum::Json(b): axum::Json<ActBody>) -> Response {
    if !matches!(b.action.as_str(), "pause" | "start" | "remove" | "delete") || b.ids.len() > 10_000
    {
        return error(StatusCode::BAD_REQUEST, "bad-action");
    }
    ask(
        &s,
        mdm_ipc::Command {
            action: Some(b.action),
            ids: b.ids,
            ..Default::default()
        },
    )
    .await
}

#[derive(Deserialize)]
struct QueueBody {
    name: String,
    start: bool,
}

async fn queue(s: S, _: Browser, axum::Json(b): axum::Json<QueueBody>) -> Response {
    let action = if b.start { "start_queue" } else { "stop_queue" };
    ask(
        &s,
        mdm_ipc::Command {
            action: Some(action.into()),
            queue: Some(b.name),
            ..Default::default()
        },
    )
    .await
}

/// This MDM: its name, edition and version, and its install's id (#2141). A paired MDM asks
/// before sending, to know whether to send the address or the file.
async fn about(s: S, _: PeerMdm) -> Response {
    let (name, edition) = {
        let st = s.inner.state.lock().unwrap();
        (st.config.name.clone(), st.config.edition)
    };
    json(
        serde_json::to_string(&crate::client::About {
            name,
            edition,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            protocol: crate::client::PROTOCOL,
            id: s.inner.instance.clone(),
        })
        .unwrap_or_default(),
    )
}

#[derive(Deserialize)]
struct FileBody {
    name: String,
    size: u64,
    sha256: String,
    /// The address the sender downloaded it from, when it has one: the received file's Mark of
    /// the Web names it.
    #[serde(default)]
    url: Option<String>,
}

/// Handovers one device may have going on at once.
const OPEN_PER_DEVICE: usize = 8;

fn ok_start(started: Result<std::io::Result<(String, u64)>, tokio::task::JoinError>) -> Response {
    match started {
        Ok(Ok((id, at))) => json(serde_json::json!({ "id": id, "at": at }).to_string()),
        _ => error(StatusCode::INTERNAL_SERVER_ERROR, "cannot-write"),
    }
}

/// A file handover starts, or goes on (files.rs): its id and the bytes held already.
async fn file_start(
    s: S,
    PeerMdm(device): PeerMdm,
    axum::Json(b): axum::Json<FileBody>,
) -> Response {
    let sha = b.sha256.trim().to_ascii_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|c| c.is_ascii_hexdigit()) {
        return error(StatusCode::BAD_REQUEST, "bad-checksum");
    }
    let name = b.name.trim();
    if name.is_empty() || name.len() > 1024 {
        return error(StatusCode::BAD_REQUEST, "bad-name");
    }
    let name = mdm_engine::naming::sanitize(name);
    let origin = b
        .url
        .filter(|u| u.len() <= MAX_URL)
        .and_then(|u| url::Url::parse(u.trim()).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https" | "ftp" | "ftps"))
        .map(String::from);
    let id = crate::files::id_of(&device, &sha, b.size);
    let inner = s.inner.clone();
    // One start at a time: two requests for the same new file make one part file, not two.
    let _one = s.inner.file_starts.lock().await;
    s.inner.files.sweep();
    // Going on with one: in its own folder.
    if inner.files.get(&id, &device).is_some() {
        return ok_start(
            tokio::task::spawn_blocking(move || {
                inner
                    .files
                    .start(&device, &name, b.size, &sha, Path::new(""))
            })
            .await,
        );
    }
    if inner.files.open_for(&device) >= OPEN_PER_DEVICE {
        return error(StatusCode::TOO_MANY_REQUESTS, "too-many-files");
    }
    // A new one: the folder the app puts such a file in, and room there for it.
    let answer = ask_raw(
        &s,
        mdm_ipc::Command {
            received: Some(mdm_ipc::Received::Where { name: name.clone() }),
            ..Default::default()
        },
    )
    .await;
    let Some(dir) = answer
        .as_deref()
        .and_then(|a| serde_json::from_str::<serde_json::Value>(a).ok())
        .and_then(|v| v.get("dir").and_then(|d| d.as_str()).map(PathBuf::from))
        .filter(|d| d.is_absolute())
    else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "no-folder");
    };
    let room = tokio::task::spawn_blocking({
        let dir = dir.clone();
        move || {
            let at = dir.ancestors().find(|d| d.is_dir()).map(Path::to_owned)?;
            mdm_engine::disk::volume_of(&at).map(|v| v.free)
        }
    })
    .await
    .ok()
    .flatten();
    if room.is_some_and(|free| free < b.size) {
        return error(StatusCode::INSUFFICIENT_STORAGE, "no-space");
    }
    ok_start(
        tokio::task::spawn_blocking(move || {
            inner
                .files
                .start_from(&device, &name, b.size, &sha, &dir, origin)
        })
        .await,
    )
}

#[derive(Deserialize)]
struct PieceQuery {
    at: u64,
}

/// One piece of a file handed over, written at the length held when that is `at`.
async fn file_piece(
    s: S,
    PeerMdm(device): PeerMdm,
    axum::extract::Path(id): axum::extract::Path<String>,
    Query(q): Query<PieceQuery>,
    body: Bytes,
) -> Response {
    let Some(rec) = s.inner.files.get(&id, &device) else {
        return error(StatusCode::NOT_FOUND, "no-such-file");
    };
    let wrote = tokio::task::spawn_blocking(move || {
        let rec = rec.lock().unwrap();
        crate::files::write(&rec, q.at, &body)
    })
    .await;
    use crate::files::Wrote;
    match wrote {
        Ok(Ok(Wrote::At(at))) => json(serde_json::json!({ "at": at }).to_string()),
        Ok(Ok(Wrote::Elsewhere(at))) => (
            StatusCode::CONFLICT,
            [(header::CONTENT_TYPE, "application/json")],
            serde_json::json!({ "error": "wrong offset", "code": "wrong-offset", "at": at })
                .to_string(),
        )
            .into_response(),
        Ok(Ok(Wrote::TooLong)) => error(StatusCode::BAD_REQUEST, "too-long"),
        _ => error(StatusCode::INTERNAL_SERVER_ERROR, "cannot-write"),
    }
}

/// A file handed over is all there: checked by its SHA-256, placed, and added to the list as a
/// finished download.
async fn file_done(
    s: S,
    PeerMdm(device): PeerMdm,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    let Some(rec) = s.inner.files.get(&id, &device) else {
        return error(StatusCode::NOT_FOUND, "no-such-file");
    };
    let from = s
        .inner
        .devices
        .lock()
        .unwrap()
        .list()
        .into_iter()
        .find(|d| d.id == device)
        .map(|d| d.name)
        .unwrap_or_default();
    let mark = s.inner.mark.lock().unwrap().clone();
    let checked = tokio::task::spawn_blocking(move || {
        let rec = rec.lock().unwrap();
        // Marked as coming from the internet before it is renamed into place, as every
        // download is (the app's hook, as its Options say).
        let mark = |part: &Path| {
            if let Some(m) = &mark {
                m(part, rec.url.as_deref());
            }
        };
        (rec.size, crate::files::finish(&rec, &mark))
    })
    .await;
    let (size, checked) = match checked {
        Ok((size, Ok(c))) => (size, c),
        _ => return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot-write"),
    };
    use crate::files::Checked;
    match checked {
        Checked::Short(at) => (
            StatusCode::CONFLICT,
            [(header::CONTENT_TYPE, "application/json")],
            serde_json::json!({ "error": "not all there", "code": "short", "at": at }).to_string(),
        )
            .into_response(),
        Checked::Damaged => {
            s.inner.files.end(&id);
            tracing::info!("send to device: a file handed over was damaged on the way");
            error(StatusCode::UNPROCESSABLE_ENTITY, "checksum-mismatch")
        }
        Checked::Placed(path) => {
            s.inner.files.end(&id);
            tracing::info!("send to device: a file was handed over by {from}");
            ask(
                &s,
                mdm_ipc::Command {
                    received: Some(mdm_ipc::Received::Placed { path, size, from }),
                    ..Default::default()
                },
            )
            .await
        }
    }
}

/// The device unpairs itself (the page's Forget this device).
async fn forget(s: S, Paired { id, .. }: Paired) -> Response {
    s.inner.devices.lock().unwrap().remove(&id);
    s.inner.sink.wake();
    StatusCode::NO_CONTENT.into_response()
}
