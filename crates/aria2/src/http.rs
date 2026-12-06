//! The server's one address, `/jsonrpc`: POST (a request or a batch), GET (aria2's Base64
//! `params`; no JSONP) and the WebSocket upgrade, which also carries the notifications.
//!
//! Each request is checked before any call is read:
//!
//! * `Host` must name this computer (an address, `localhost`, its name, or a name the user
//!   added): a web page's own name pointed at 127.0.0.1 (DNS rebinding) is refused, as the
//!   remote control refuses it.
//! * Who sends it: a program (no `Origin`), a browser add-on (its extension origin), or a page
//!   of this server itself are taken; a web page of another site (its `Origin`, or a request the
//!   browser marks `Sec-Fetch-Site: cross-site`) only while the user lets pages in, and only
//!   with the secret like any other. Pages let in get CORS headers (and Chrome's private network
//!   preflight answered); others get none, so their scripts can't read an answer either. Only a
//!   program on this computer may choose any folder; pages and add-ons get the local network's
//!   rule (MDM's download folders only).
//! * A caller that sent a wrong secret is paced: nothing it sends is read for a second. A caller
//!   is its address (an `Origin` is a program's to choose); only a page on this computer, whose
//!   origin its browser sets, is paced apart, so a page that guesses slows only itself. Every
//!   caller together gets a few wrong secrets a second at most.
//! * Size and time: a request's declared length, a few bodies read at once (the rest wait),
//!   none read for longer than [`READ_WAIT`]; a request whose JSON holds too many values is
//!   refused before it is parsed (`rpc::too_big`).

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, FromRequestParts, Query, Request};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use futures::{SinkExt, StreamExt};

use crate::rpc::{Auth, Calls};
use crate::server::{Inner, Peer};

/// The largest request from this computer: a .torrent file of 10 MB in Base64, and room
/// around it.
pub const MAX_BODY: usize = 16 << 20;
/// The largest request from the local network.
pub const MAX_LAN_BODY: usize = 4 << 20;
/// The largest WebSocket message (a .torrent file of about 1.5 MB; larger ones over HTTP).
pub const MAX_MESSAGE: usize = 2 << 20;
/// The longest a request's body may take to come.
pub const READ_WAIT: Duration = Duration::from_secs(30);
/// The longest a request waits for its turn to be read (bodies read at once:
/// `server::BODIES`).
const TURN_WAIT: Duration = Duration::from_secs(10);

pub(crate) struct State {
    pub(crate) inner: Arc<Inner>,
    pub(crate) generation: u64,
    pub(crate) secret: String,
    pub(crate) hosts: Vec<String>,
    pub(crate) pages: bool,
    /// How long a WebSocket has to send a call with the right secret.
    pub(crate) auth_wait: Duration,
    /// How often a WebSocket is pinged (it answers, and so isn't idle).
    pub(crate) ping: Duration,
}

type S = axum::extract::State<Arc<State>>;

pub(crate) fn router(state: Arc<State>) -> Router {
    Router::new()
        .route("/jsonrpc", any(jsonrpc))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(axum::middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

/// Who sends a request, by what the browser says (programs say nothing).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Caller {
    Program,
    /// A browser add-on: its origin (`chrome-extension://…`), which no web page can send.
    Extension(String),
    /// A page of this server itself.
    Same(String),
    /// A web page of another site: its origin ("" when the browser named none).
    Page(String),
}

impl Caller {
    fn of(headers: &HeaderMap, host: &str) -> Caller {
        let origin = headers
            .get(header::ORIGIN)
            .and_then(|o| o.to_str().ok())
            .map(str::to_owned);
        let cross = headers
            .get("sec-fetch-site")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("cross-site"));
        match origin {
            None if cross => Caller::Page(String::new()),
            None => Caller::Program,
            Some(o)
                if [
                    "chrome-extension://",
                    "moz-extension://",
                    "safari-web-extension://",
                ]
                .iter()
                .any(|p| o.starts_with(p)) =>
            {
                Caller::Extension(o)
            }
            Some(o) if o.eq_ignore_ascii_case(&format!("http://{host}")) && !cross => {
                Caller::Same(o)
            }
            Some(o) => Caller::Page(o),
        }
    }

    /// The origin to name in CORS headers.
    fn origin(&self) -> Option<&str> {
        match self {
            Caller::Extension(o) | Caller::Same(o) => Some(o),
            Caller::Page(o) if !o.is_empty() => Some(o),
            _ => None,
        }
    }

    /// Who is paced as one caller after a wrong secret ([`key`]).
    fn key(&self, ip: IpAddr) -> (IpAddr, String) {
        key(ip, matches!(self, Caller::Page(_)), self.origin())
    }

    /// May choose any folder: a program on this computer, as MDM's command line can.
    fn local(&self, ip: IpAddr) -> bool {
        ip.is_loopback() && *self == Caller::Program
    }
}

/// Who is paced as one caller: its address. An `Origin` is a program's to choose (it could send
/// a new one with every guess, and so never be paced); only a web page on this computer has one
/// its browser sets, so such a page is paced apart from the other callers there (a page that
/// guesses slows only itself, not AriaNg).
pub(crate) fn key(ip: IpAddr, page: bool, origin: Option<&str>) -> (IpAddr, String) {
    match origin {
        Some(o) if page && ip.is_loopback() => (ip, o.to_owned()),
        _ => (ip, String::new()),
    }
}

/// The largest body taken from `ip`.
pub(crate) fn body_limit(ip: IpAddr) -> usize {
    if ip.is_loopback() {
        MAX_BODY
    } else {
        MAX_LAN_BODY
    }
}

/// JSON-RPC's error answer, for a request refused before it was read.
fn refused(status: StatusCode, message: &str) -> Response {
    let body = serde_json::json!({
        "id": null, "jsonrpc": "2.0", "error": { "code": 1, "message": message },
    });
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

/// Checks every request before it is handled, and hardens every answer.
async fn guard(s: S, req: Request, next: Next) -> Response {
    // A connection opened before the server was turned off, moved or given a new secret.
    if s.inner.state.lock().unwrap().generation != s.generation {
        return refused(StatusCode::SERVICE_UNAVAILABLE, "stopped");
    }
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    // DNS rebinding: a web page's own name pointed at this computer.
    if !mdm_remote::addrs::host_allowed(mdm_remote::addrs::host_of(&host), &s.hosts) {
        return refused(StatusCode::MISDIRECTED_REQUEST, "unknown host");
    }
    let from = Caller::of(req.headers(), &host);
    if matches!(from, Caller::Page(_)) && !s.pages {
        return refused(
            StatusCode::FORBIDDEN,
            "web pages may not call MDM (Options → Remote → aria2 RPC)",
        );
    }
    let preflight = req.method() == Method::OPTIONS;
    let mut res = if preflight {
        StatusCode::NO_CONTENT.into_response()
    } else {
        let mut req = req;
        req.extensions_mut().insert(from.clone());
        next.run(req).await
    };
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Some(o) = from.origin().and_then(|o| HeaderValue::from_str(o).ok()) {
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, o);
        h.insert(header::VARY, HeaderValue::from_static("Origin"));
        if preflight {
            h.insert(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("POST, GET, OPTIONS"),
            );
            h.insert(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("content-type, authorization"),
            );
            h.insert(
                header::ACCESS_CONTROL_MAX_AGE,
                HeaderValue::from_static("600"),
            );
            h.insert(
                "access-control-allow-private-network",
                HeaderValue::from_static("true"),
            );
        }
    }
    res
}

#[derive(serde::Deserialize)]
struct GetQuery {
    method: Option<String>,
    id: Option<String>,
    params: Option<String>,
    jsoncallback: Option<String>,
}

/// One request's calls: who sent them, and how it is paced.
#[derive(Clone)]
struct Who {
    key: (IpAddr, String),
    local: bool,
}

async fn jsonrpc(s: S, ConnectInfo(Peer(peer)): ConnectInfo<Peer>, req: Request) -> Response {
    let from = req
        .extensions()
        .get::<Caller>()
        .cloned()
        .unwrap_or(Caller::Program);
    let who = Who {
        key: from.key(peer.ip()),
        local: from.local(peer.ip()),
    };
    let wants_socket = req
        .headers()
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    match *req.method() {
        Method::GET if wants_socket => {
            let (mut parts, _) = req.into_parts();
            let ws = match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
                Ok(ws) => ws,
                Err(e) => return e.into_response(),
            };
            // Its place among the open WebSockets, taken now: let go when it closes, or when
            // the upgrade doesn't happen.
            let Some(slot) = Slot::take(&s.inner) else {
                return refused(StatusCode::TOO_MANY_REQUESTS, "too many WebSockets");
            };
            let s = s.0.clone();
            ws.max_message_size(MAX_MESSAGE)
                .max_frame_size(MAX_MESSAGE)
                .on_upgrade(move |socket| socket_loop(socket, s, who, slot))
                .into_response()
        }
        Method::GET => {
            let q = Query::<GetQuery>::try_from_uri(req.uri());
            let Ok(Query(q)) = q else {
                return refused(StatusCode::BAD_REQUEST, "bad query");
            };
            // JSONP would let any page read an answer through a script tag.
            if q.jsoncallback.is_some() {
                return refused(StatusCode::BAD_REQUEST, "JSONP isn't answered");
            }
            let Some(turn) = turn(&s.inner).await else {
                return refused(StatusCode::SERVICE_UNAVAILABLE, "busy: try again");
            };
            let (answer, _) = run(s.0.clone(), who, move |c| {
                c.handle_get(q.method.as_deref(), q.id.as_deref(), q.params.as_deref())
            })
            .await;
            drop(turn);
            json(answer)
        }
        Method::POST => {
            let limit = body_limit(peer.ip());
            // Refused by its declared length before any of it is read.
            let declared = req
                .headers()
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u64>().ok());
            if declared.is_some_and(|n| n > limit as u64) {
                return refused(StatusCode::PAYLOAD_TOO_LARGE, "too large");
            }
            // A few bodies read and handled at once; the others wait their turn.
            let Some(turn) = turn(&s.inner).await else {
                return refused(StatusCode::SERVICE_UNAVAILABLE, "busy: try again");
            };
            let read =
                tokio::time::timeout(READ_WAIT, axum::body::to_bytes(req.into_body(), limit)).await;
            let body = match read {
                Ok(Ok(b)) => b,
                Ok(Err(_)) => return refused(StatusCode::PAYLOAD_TOO_LARGE, "too large"),
                Err(_) => return refused(StatusCode::REQUEST_TIMEOUT, "too slow"),
            };
            let (answer, _) = run(s.0.clone(), who, move |c| c.handle(&body)).await;
            drop(turn);
            json(answer)
        }
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

/// A turn to have a body read and handled ([`crate::server::BODIES`] at once), waited for
/// [`TURN_WAIT`] at most.
async fn turn(inner: &Arc<Inner>) -> Option<tokio::sync::OwnedSemaphorePermit> {
    tokio::time::timeout(TURN_WAIT, inner.bodies.clone().acquire_owned())
        .await
        .ok()?
        .ok()
}

fn json(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

/// Run one request's calls off the async threads (the app's answers are waited for), pacing
/// the caller after a wrong secret and looking for notifications after a change. With whether
/// a call carried the right secret.
async fn run<F>(s: Arc<State>, who: Who, f: F) -> (String, bool)
where
    F: FnOnce(&Calls) -> String + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let paced = s.inner.is_paced(&who.key);
        let auth = Auth::new(&s.secret, paced);
        let info = s.inner.info.lock().unwrap().clone();
        let calls = Calls::new(s.inner.backend.as_ref(), &auth, &info, who.local);
        let answer = f(&calls);
        if auth.wrong.get() && !paced {
            s.inner.pace(who.key);
        }
        if calls.changed.get() {
            s.inner.nudge.notify_one();
        }
        (answer, auth.right_seen())
    })
    .await
    .unwrap_or_default()
}

/// A WebSocket's place among [`crate::server::MAX_SOCKETS`], taken before its upgrade and let
/// go when it is dropped (the socket closed, or the upgrade never happened).
pub(crate) struct Slot(Arc<Inner>);

impl Slot {
    fn take(inner: &Arc<Inner>) -> Option<Slot> {
        let mut n = inner.sockets.load(Ordering::SeqCst);
        loop {
            if n >= crate::server::MAX_SOCKETS {
                return None;
            }
            match inner
                .sockets
                .compare_exchange(n, n + 1, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return Some(Slot(inner.clone())),
                Err(now) => n = now,
            }
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.sockets.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One WebSocket: each text frame a request (or batch), answered in a text frame. It must send
/// a call with the right secret within `auth_wait`, or it is closed; the notifications go to it
/// only once it has. Pinged now and then (its answers keep it from being idle); closed when the
/// server restarts (turned off, moved, a new secret).
async fn socket_loop(socket: WebSocket, s: Arc<State>, who: Who, _slot: Slot) {
    s.inner.nudge.notify_one();
    let mut notes = s.inner.notes.subscribe();
    let (mut tx, mut rx) = socket.split();
    let current = || s.inner.state.lock().unwrap().generation == s.generation;
    let mut tick = tokio::time::interval(s.ping);
    tick.tick().await;
    // A restart (off, moved, a new secret) is looked for every second.
    let mut check = tokio::time::interval(Duration::from_secs(1));
    let deadline = tokio::time::sleep(s.auth_wait);
    tokio::pin!(deadline);
    let mut authed = false;
    loop {
        tokio::select! {
            msg = rx.next() => {
                let body: Bytes = match msg {
                    Some(Ok(Message::Text(t))) => Bytes::from(t.as_str().to_owned()),
                    Some(Ok(Message::Binary(b))) => b,
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    _ => break,
                };
                if !current() {
                    break;
                }
                let Some(turn) = turn(&s.inner).await else {
                    break;
                };
                let (answer, right) = run(s.clone(), who.clone(), move |c| c.handle(&body)).await;
                drop(turn);
                authed |= right;
                if tx.send(Message::Text(answer.into())).await.is_err() {
                    break;
                }
            }
            note = notes.recv() => match note {
                Ok(n) if authed => {
                    if !current() || tx.send(Message::Text(n.into())).await.is_err() {
                        break;
                    }
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            },
            _ = &mut deadline, if !authed => break,
            _ = check.tick() => {
                if !current() {
                    break;
                }
            }
            _ = tick.tick() => {
                if !current() || tx.send(Message::Ping(Bytes::new())).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = tx.send(Message::Close(None)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callers_are_paced_by_their_address_but_pages_here() {
        let here: IpAddr = "127.0.0.1".parse().unwrap();
        let lan: IpAddr = "192.168.1.9".parse().unwrap();
        // A program's Origin is its own choice: the address alone.
        assert_eq!(key(here, false, Some("chrome-extension://a")).1, "");
        assert_eq!(key(lan, true, Some("https://page.example")).1, "");
        // A page on this computer, whose origin its browser sets, apart.
        assert_eq!(
            key(here, true, Some("https://page.example")).1,
            "https://page.example"
        );
    }

    #[test]
    fn only_a_program_here_chooses_any_folder() {
        let here: IpAddr = "127.0.0.1".parse().unwrap();
        let lan: IpAddr = "192.168.1.9".parse().unwrap();
        assert!(Caller::Program.local(here));
        assert!(!Caller::Program.local(lan));
        assert!(!Caller::Extension("chrome-extension://a".into()).local(here));
        assert!(!Caller::Page("https://p.example".into()).local(here));
        assert!(!Caller::Same("http://127.0.0.1:6800".into()).local(here));
        assert_eq!(body_limit(here), MAX_BODY);
        assert_eq!(body_limit(lan), MAX_LAN_BODY);
    }
}
