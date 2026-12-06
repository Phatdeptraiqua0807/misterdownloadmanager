//! Mister Download Manager as an aria2 RPC server (#2171): programs that hand downloads to
//! aria2 over its JSON-RPC (AriaNg and the other web front-ends, browser add-ons that send to
//! aria2, NAS tools, scripts) hand them to MDM instead, with no change on their side.
//!
//! Built from aria2's public manual (its RPC interface), not from its code:
//!
//! * [`rpc`]: the requests and batches, the methods, the `token:` secret ([`rpc::Auth`]).
//! * [`options`]: aria2's options read into MDM's (`dir`, `out`, `header`, `split`…).
//! * [`notify`]: the WebSocket notifications, from what changed in the downloads.
//! * The server (feature `server`): `/jsonrpc` over HTTP (POST, and GET with Base64 params) and
//!   WebSocket, on `127.0.0.1` and, when the user allows the local network, the remote
//!   control's addresses too (never every address at once). Off by default (Options → Remote →
//!   aria2 RPC...).
//!
//! Every call goes to the app as an [`mdm_ipc::aria2::Ask`] through its command channel, and a
//! download added so is like any other of MDM's (its category, queue, list and notices).
//! Security: docs/aria2-rpc.md#security.

pub mod notify;
pub mod options;
pub mod rpc;

#[cfg(feature = "server")]
mod http;
#[cfg(feature = "server")]
pub use http::{MAX_BODY, MAX_LAN_BODY, MAX_MESSAGE, READ_WAIT};
#[cfg(feature = "server")]
pub use server::*;

#[cfg(feature = "server")]
mod server {
    use std::collections::{HashMap, VecDeque};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, Weak};
    use std::time::{Duration, Instant};

    use crate::rpc::Backend;

    /// aria2's own port: what its programs try first.
    pub const PORT: u16 = 6800;
    /// How long the app gets to answer a call.
    pub const ANSWER_WAIT: Duration = Duration::from_secs(5);

    /// Where and whether to listen, and the secret.
    #[derive(Clone, Default, PartialEq, Eq)]
    pub struct Config {
        pub on: bool,
        /// 0: any free port (tests).
        pub port: u16,
        /// The local network addresses to listen on besides 127.0.0.1 (the user allowed the
        /// local network): the remote control's.
        pub network: Vec<IpAddr>,
        /// Names besides the addresses a request may be sent to (`Host`), as the remote
        /// control's.
        pub hosts: Vec<String>,
        /// The secret every call carries (`token:<secret>`); never empty while on.
        pub secret: String,
        /// Web pages of other sites may call it (AriaNg opened in a browser tab), as aria2's
        /// `--rpc-allow-origin-all`; without it only programs, browser add-ons and pages of
        /// the server itself may.
        pub pages: bool,
        /// A connection on which nothing was read or written for this long is closed (None:
        /// [`IDLE`]). Tests shorten it.
        pub idle: Option<Duration>,
        /// How long a WebSocket has to send a call with the right secret before it is closed
        /// (None: [`AUTH_WAIT`]).
        pub auth_wait: Option<Duration>,
    }

    /// Never the secret.
    impl std::fmt::Debug for Config {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("Config")
                .field("on", &self.on)
                .field("port", &self.port)
                .field("network", &self.network)
                .field("hosts", &self.hosts)
                .field("secret", &if self.secret.is_empty() { "" } else { "(set)" })
                .field("pages", &self.pages)
                .field("idle", &self.idle)
                .field("auth_wait", &self.auth_wait)
                .finish()
        }
    }

    /// A connection's other end (`ConnectInfo`).
    #[derive(Clone, Copy, Debug)]
    pub struct Peer(pub SocketAddr);

    impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, Listener>> for Peer {
        fn connect_info(stream: axum::serve::IncomingStream<'_, Listener>) -> Self {
            Peer(*stream.remote_addr())
        }
    }

    /// One accepted connection: closed once idle (`mdm_remote::tls::Idle`, as the remote
    /// control's), and its place among [`MAX_CONNECTIONS`].
    pub struct Conn {
        io: mdm_remote::tls::Idle<tokio::net::TcpStream>,
        _slot: tokio::sync::OwnedSemaphorePermit,
    }

    impl tokio::io::AsyncRead for Conn {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::pin::Pin::new(&mut self.io).poll_read(cx, buf)
        }
    }

    impl tokio::io::AsyncWrite for Conn {
        fn poll_write(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &[u8],
        ) -> std::task::Poll<std::io::Result<usize>> {
            std::pin::Pin::new(&mut self.io).poll_write(cx, buf)
        }
        fn poll_flush(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::pin::Pin::new(&mut self.io).poll_flush(cx)
        }
        fn poll_shutdown(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::pin::Pin::new(&mut self.io).poll_shutdown(cx)
        }
    }

    /// The plain HTTP listener axum serves from: at most [`MAX_CONNECTIONS`] at once (the next
    /// one waits), each closed once idle.
    pub struct Listener {
        tcp: tokio::net::TcpListener,
        idle: Duration,
        slots: Arc<tokio::sync::Semaphore>,
    }

    impl axum::serve::Listener for Listener {
        type Io = Conn;
        type Addr = SocketAddr;

        async fn accept(&mut self) -> (Self::Io, Self::Addr) {
            loop {
                let Ok(slot) = self.slots.clone().acquire_owned().await else {
                    return std::future::pending().await;
                };
                match self.tcp.accept().await {
                    Ok((tcp, peer)) => {
                        let _ = tcp.set_nodelay(true);
                        let io = mdm_remote::tls::Idle::new(tcp, self.idle);
                        return (Conn { io, _slot: slot }, peer);
                    }
                    // Out of file handles and the like: try again in a moment.
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                }
            }
        }

        fn local_addr(&self) -> std::io::Result<Self::Addr> {
            self.tcp.local_addr()
        }
    }

    /// What the server is doing.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Status {
        Off,
        Listening(Vec<SocketAddr>),
        /// The port is taken by another program (aria2 itself, often).
        PortInUse(u16),
        Failed(String),
        /// On, but no secret: nothing listens until one is set.
        NoSecret,
    }

    /// The app through its command channel.
    pub struct SinkBackend(pub mdm_ipc::Sink);

    impl Backend for SinkBackend {
        fn ask(&self, ask: mdm_ipc::aria2::Ask) -> Option<mdm_ipc::aria2::Answer> {
            let line = self.0.ask(
                mdm_ipc::Command {
                    aria2: Some(ask),
                    ..Default::default()
                },
                ANSWER_WAIT,
            )?;
            serde_json::from_str(&line).ok()
        }
    }

    /// The server: one per app, cheap to clone.
    #[derive(Clone)]
    pub struct Server {
        pub(crate) inner: Arc<Inner>,
    }

    pub(crate) struct Inner {
        pub(crate) rt: tokio::runtime::Handle,
        pub(crate) backend: Arc<dyn Backend + Send + Sync>,
        pub(crate) state: Mutex<State>,
        pub(crate) info: Mutex<crate::rpc::Info>,
        /// Callers that sent a wrong secret, by address (and page): until when they are paced.
        pub(crate) paced: Mutex<HashMap<(IpAddr, String), Instant>>,
        /// Every wrong secret of the last second, whoever sent it ([`GUESSES`]).
        pub(crate) guesses: Mutex<VecDeque<Instant>>,
        /// Turns to have a body read and handled ([`BODIES`] at once).
        pub(crate) bodies: Arc<tokio::sync::Semaphore>,
        /// The notifications, to every open WebSocket.
        pub(crate) notes: tokio::sync::broadcast::Sender<String>,
        /// Open WebSockets: the downloads are looked at only while there are some.
        pub(crate) sockets: AtomicUsize,
        /// Look now (a call changed something, a WebSocket opened).
        pub(crate) nudge: tokio::sync::Notify,
    }

    #[derive(Default)]
    pub(crate) struct State {
        pub(crate) config: Config,
        pub(crate) status: Option<Status>,
        tasks: Vec<tokio::task::JoinHandle<()>>,
        /// Counts the restarts: a connection (a WebSocket) still open from before one is closed.
        pub(crate) generation: u64,
    }

    /// The most callers paced at once; more are refused until some are past their pace.
    const PACED_MOST: usize = 256;
    /// How long a caller waits after a wrong secret before one is read again.
    pub const PACE: Duration = Duration::from_secs(1);
    /// The most WebSockets open at once.
    pub const MAX_SOCKETS: usize = 16;
    /// The most connections open at once (the next one waits for one to close).
    pub const MAX_CONNECTIONS: usize = 64;
    /// Bodies read and handled at once: a request's memory (a body, its JSON) is bounded by
    /// this many times its limit.
    pub const BODIES: usize = 4;
    /// The most wrong secrets taken in a second from every caller together; past them, no
    /// secret is read until the second is over.
    pub const GUESSES: usize = 10;
    /// A connection idle this long is closed (headers, a body or a WebSocket that stopped).
    pub const IDLE: Duration = Duration::from_secs(30);
    /// How long a WebSocket has to send a call with the right secret.
    pub const AUTH_WAIT: Duration = Duration::from_secs(10);

    impl Server {
        /// A server for the app behind `backend` (`version`: MDM's), off until
        /// [`Server::apply`] turns it on.
        pub fn new(
            rt: tokio::runtime::Handle,
            backend: Arc<dyn Backend + Send + Sync>,
            version: &str,
        ) -> Server {
            let (notes, _) = tokio::sync::broadcast::channel(256);
            let session = {
                use std::hash::{BuildHasher, Hasher};
                let mut h = std::collections::hash_map::RandomState::new().build_hasher();
                h.write_u64(u64::from(std::process::id()));
                format!("{:016x}{:016x}", h.finish(), h.finish().rotate_left(17))
            };
            let inner = Arc::new(Inner {
                rt: rt.clone(),
                backend,
                state: Mutex::default(),
                info: Mutex::new(crate::rpc::Info {
                    session,
                    version: version.to_owned(),
                    ..Default::default()
                }),
                paced: Mutex::default(),
                guesses: Mutex::default(),
                bodies: Arc::new(tokio::sync::Semaphore::new(BODIES)),
                notes,
                sockets: AtomicUsize::new(0),
                nudge: tokio::sync::Notify::new(),
            });
            rt.spawn(watch(Arc::downgrade(&inner)));
            Server { inner }
        }

        /// Listen as `config` says (started, stopped or moved when it changed).
        pub fn apply(&self, config: Config) {
            let mut st = self.inner.state.lock().unwrap();
            if st.config == config && st.status.is_some() {
                return;
            }
            st.config = config;
            Inner::restart(&self.inner, &mut st);
        }

        pub fn status(&self) -> Status {
            self.inner
                .state
                .lock()
                .unwrap()
                .status
                .clone()
                .unwrap_or(Status::Off)
        }

        /// The address programs are given (`http://127.0.0.1:6800/jsonrpc`) while it listens.
        pub fn url(&self) -> Option<String> {
            match self.status() {
                Status::Listening(addrs) => addrs
                    .iter()
                    .find(|a| a.ip().is_loopback())
                    .map(|a| format!("http://{a}/jsonrpc")),
                _ => None,
            }
        }

        /// Stop listening (the app quits).
        pub fn stop(&self) {
            let mut st = self.inner.state.lock().unwrap();
            st.config.on = false;
            Inner::restart(&self.inner, &mut st);
        }
    }

    impl Inner {
        fn restart(this: &Arc<Inner>, st: &mut State) {
            for t in st.tasks.drain(..) {
                t.abort();
            }
            st.generation += 1;
            this.paced.lock().unwrap().clear();
            if !st.config.on {
                st.status = Some(Status::Off);
                return;
            }
            if st.config.secret.trim().is_empty() {
                st.status = Some(Status::NoSecret);
                return;
            }
            let mut ips = vec![IpAddr::V4(Ipv4Addr::LOCALHOST)];
            for ip in &st.config.network {
                if !ip.is_unspecified() && !ips.contains(ip) && mdm_remote::may_bind(*ip) {
                    ips.push(*ip);
                }
            }
            let mut failure = None;
            let mut addrs = Vec::new();
            for ip in ips {
                if !mdm_remote::may_bind(ip) {
                    continue;
                }
                let l = match std::net::TcpListener::bind((ip, st.config.port)) {
                    Ok(l) => l,
                    Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                        failure = Some(Status::PortInUse(st.config.port));
                        continue;
                    }
                    Err(e) => {
                        failure.get_or_insert(Status::Failed(e.to_string()));
                        continue;
                    }
                };
                let Ok(addr) = l.local_addr() else { continue };
                if l.set_nonblocking(true).is_err() {
                    continue;
                }
                let idle = st.config.idle.unwrap_or(IDLE);
                let state = crate::http::State {
                    inner: this.clone(),
                    generation: st.generation,
                    secret: st.config.secret.clone(),
                    hosts: st.config.hosts.clone(),
                    pages: st.config.pages,
                    auth_wait: st.config.auth_wait.unwrap_or(AUTH_WAIT),
                    ping: (idle / 2).max(Duration::from_millis(200)),
                };
                st.tasks.push(this.rt.spawn(async move {
                    let Ok(tcp) = tokio::net::TcpListener::from_std(l) else {
                        return;
                    };
                    let tcp = Listener {
                        tcp,
                        idle,
                        slots: Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS)),
                    };
                    let app = crate::http::router(Arc::new(state))
                        .into_make_service_with_connect_info::<Peer>();
                    if let Err(e) = axum::serve(tcp, app).await {
                        tracing::warn!("aria2 RPC stopped: {e}");
                    }
                }));
                addrs.push(addr);
            }
            {
                let mut info = this.info.lock().unwrap();
                info.port = addrs.first().map_or(st.config.port, SocketAddr::port);
                info.network = addrs.iter().any(|a| !a.ip().is_loopback());
                info.pages = st.config.pages;
            }
            // 127.0.0.1 is the one that must work: without it, nothing does.
            if !addrs.iter().any(|a| a.ip().is_loopback()) {
                for t in st.tasks.drain(..) {
                    t.abort();
                }
                tracing::warn!("aria2 RPC: not listening ({failure:?})");
                st.status = Some(failure.unwrap_or(Status::Failed("no address".into())));
                return;
            }
            tracing::info!("aria2 RPC: listening on {addrs:?}");
            st.status = Some(Status::Listening(addrs));
        }

        /// Whether `key` is paced now (and room to remember one more), or every caller is
        /// (too many wrong secrets this second).
        pub(crate) fn is_paced(&self, key: &(IpAddr, String)) -> bool {
            let now = Instant::now();
            if !guess_room(&mut self.guesses.lock().unwrap(), now) {
                return true;
            }
            let mut p = self.paced.lock().unwrap();
            if p.len() >= PACED_MOST {
                p.retain(|_, until| *until > now);
                if p.len() >= PACED_MOST && !p.contains_key(key) {
                    // Hundreds of callers guessing at once: none more until they slow.
                    return true;
                }
            }
            p.get(key).is_some_and(|until| *until > now)
        }

        /// `key` sent a wrong secret: paced from now, and counted among this second's.
        pub(crate) fn pace(&self, key: (IpAddr, String)) {
            tracing::info!("aria2 RPC: a wrong or missing secret ({})", key.0);
            let now = Instant::now();
            self.guesses.lock().unwrap().push_back(now);
            self.paced.lock().unwrap().insert(key, now + PACE);
        }
    }

    /// Whether another wrong secret may be read now: fewer than [`GUESSES`] in the last second
    /// (`seen`, oldest first; the older ones are forgotten here).
    pub(crate) fn guess_room(seen: &mut VecDeque<Instant>, now: Instant) -> bool {
        while seen
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(1))
        {
            seen.pop_front();
        }
        seen.len() < GUESSES
    }

    /// While WebSockets are open: the downloads every second (or at once when nudged), and the
    /// notifications of what changed.
    async fn watch(weak: Weak<Inner>) {
        let mut seen: Option<crate::notify::Seen> = None;
        loop {
            let Some(this) = weak.upgrade() else { return };
            if this.sockets.load(Ordering::SeqCst) == 0 {
                seen = None;
                let _ = tokio::time::timeout(Duration::from_secs(5), this.nudge.notified()).await;
                continue;
            }
            let backend = this.backend.clone();
            let snap = tokio::task::spawn_blocking(move || backend.ask(mdm_ipc::aria2::Ask::List))
                .await
                .ok()
                .flatten();
            if let Some(mdm_ipc::aria2::Answer::Snapshot(s)) = snap {
                if let Some(before) = &seen {
                    for (method, gid) in crate::notify::diff(before, &s) {
                        let _ = this.notes.send(crate::rpc::notification(method, &gid));
                    }
                }
                seen = Some(crate::notify::Seen::of(&s));
            }
            let _ = tokio::time::timeout(Duration::from_secs(1), this.nudge.notified()).await;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn every_caller_together_gets_a_few_wrong_secrets_a_second() {
            let mut seen = VecDeque::new();
            let t = Instant::now();
            for _ in 0..GUESSES {
                assert!(guess_room(&mut seen, t));
                seen.push_back(t);
            }
            assert!(!guess_room(&mut seen, t + Duration::from_millis(500)));
            assert!(guess_room(&mut seen, t + Duration::from_millis(1001)));
        }

        #[test]
        fn the_secret_stays_out_of_logs() {
            let c = Config {
                secret: "do-not-print-me-ever".into(),
                ..Default::default()
            };
            let shown = format!("{c:?}");
            assert!(!shown.contains("do-not-print"), "{shown}");
            assert!(shown.contains("(set)"));
        }
    }
}
