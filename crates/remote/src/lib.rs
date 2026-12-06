//! Mister Download Manager's remote control (#141): a phone or another computer on the local
//! network adds downloads and torrents, sees the list and controls it, from a small web page
//! MDM serves over HTTPS. Off by default (Options → Remote).
//!
//! * One command path: every request becomes an [`mdm_ipc::Command`] marked `remote`, handed to
//!   the app through its command channel ([`mdm_ipc::Sink`]) and answered by the app as the
//!   automation API is: downloads added this way get the categories, queues, limits, adapter
//!   and kill switch of any other.
//! * Paired devices only: a code shown in MDM pairs a device ([`pairing`]), which gets a token of
//!   its own ([`devices`]), removable in Options.
//! * Local network only: one listener per local network address ([`addrs`]), never all at once.
//! * HTTPS with a certificate made once and kept ([`tls`]); plain `http://` is redirected.
//! * Send to device (#2141): this MDM pairs with another one's remote control and hands it
//!   downloads, as addresses or as files ([`client`], [`files`]); the MDMs on the network are
//!   found by DNS-SD ([`discovery`]), which only lists them.
//!
//! The threats and how each is handled: docs/remote-control.md#security.

pub mod addrs;
pub mod client;
pub mod devices;
pub mod discovery;
pub mod edition;
pub mod files;
mod http;
pub mod pairing;
pub mod pake;
pub mod tls;

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

pub use client::Peer;
pub use devices::Device;
pub use discovery::Found;
pub use edition::Edition;

/// Where and whether to listen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub on: bool,
    /// 0: any free port (tests).
    pub port: u16,
    /// "" every local network address; an address; an adapter's name ([`addrs::chosen`]).
    pub listen: String,
    /// Names besides the addresses a request may be sent to (`Host`): a server's name in DNS,
    /// a reverse proxy's.
    pub hosts: Vec<String>,
    /// This MDM's name for the others (#2141): the one it pairs under, announces and gives in
    /// `GET /api/about` (the computer's, a phone's model).
    pub name: String,
    /// This build's edition: what it downloads from (edition.rs).
    pub edition: Edition,
}

/// The default port.
pub const PORT: u16 = 8463;

/// [`loopback_only`]'s state: 0 any address, 1 this computer's only (refused quietly), 2 this
/// computer's only, and anything else is a test's mistake (a panic).
static LOOPBACK_ONLY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Bind this computer's addresses only, from now on, in this process: a test, or a test copy of
/// the app on a developer's computer. Listening on another address (the remote control on a
/// local network address, multicast DNS on every one) makes Windows ask whether to let the
/// program through its firewall, a window over the user's work. `strict` (tests): such a bind
/// panics, so the test that tries it fails; else it is refused and logged.
pub fn loopback_only(strict: bool) {
    LOOPBACK_ONLY.store(
        if strict { 2 } else { 1 },
        std::sync::atomic::Ordering::SeqCst,
    );
}

/// Whether this process may listen on `ip` ([`loopback_only`]).
pub fn may_bind(ip: IpAddr) -> bool {
    if ip.is_loopback() {
        return true;
    }
    match LOOPBACK_ONLY.load(std::sync::atomic::Ordering::SeqCst) {
        0 => true,
        1 => {
            tracing::info!("not listening on {ip}: this copy listens on 127.0.0.1 only");
            false
        }
        _ => panic!("a test tried to listen on {ip}: tests listen on 127.0.0.1 only"),
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            on: false,
            port: PORT,
            listen: String::new(),
            hosts: Vec::new(),
            name: addrs::display_name(),
            edition: Edition::Full,
        }
    }
}

/// What the remote control is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    /// Listening at these addresses.
    Listening(Vec<SocketAddr>),
    /// On, but no address to listen on (no local network now, or the address chosen is gone);
    /// it starts when one comes.
    NoAddress,
    /// The port is taken by another program.
    PortInUse(u16),
    /// Anything else (the certificate could not be made…).
    Failed(String),
}

/// The page's texts in one language: `texts` maps each English text to its translation.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct PageTexts {
    pub lang: String,
    pub rtl: bool,
    pub texts: std::collections::BTreeMap<String, String>,
}

/// The app's translations for the page: given the browser's languages (`de-DE,de,en`), the
/// texts in the best one MDM has.
pub type Texts = Arc<dyn Fn(&str) -> PageTexts + Send + Sync>;

/// The remote control: one per app, cheap to clone.
#[derive(Clone)]
pub struct Remote {
    inner: Arc<Inner>,
}

struct Inner {
    rt: tokio::runtime::Handle,
    /// `remote/` in the data folder: certificate, paired devices.
    dir: PathBuf,
    sink: mdm_ipc::Sink,
    texts: Texts,
    state: Mutex<State>,
    devices: Mutex<devices::Devices>,
    pairing: Mutex<pairing::Pairing>,
    /// This install's id (`remote/instance`), random: said to paired MDMs only (`/api/about`).
    instance: String,
    /// The id it announces on the network: random for each run, so nothing on the network
    /// follows this install from one run to the next.
    announced_id: String,
    /// The MDMs this one sends to, the files handed to it, the network's MDMs (#2141).
    peers: Mutex<client::Peers>,
    files: files::Files,
    discovery: Mutex<discovery::Discovery>,
    /// SPAKE2 pairings waiting for the sender's proof, by session (pake.rs).
    pake: Mutex<std::collections::HashMap<String, http::PakeWait>>,
    /// One file handover starts at a time (a part file each, never two for one file).
    file_starts: tokio::sync::Mutex<()>,
    /// The app's Mark of the Web for a file handed over, before it is placed.
    mark: Mutex<Option<Mark>>,
}

/// Marks a file handed over as coming from the internet (the app's `webmark`, as its Options
/// say), given the address the sender downloaded it from, when it said.
pub type Mark = Arc<dyn Fn(&std::path::Path, Option<&str>) + Send + Sync>;

/// A result coming: None until it is there.
pub type Pending<T> = Arc<Mutex<Option<T>>>;

/// What to send another MDM (#2141).
#[derive(Clone, Debug)]
pub enum What {
    /// A download's address, with what its request needs.
    Address(client::Send),
    /// A finished file, under `name`.
    File {
        path: PathBuf,
        name: String,
        /// The address it was downloaded from, when it has one: the receiver's mark names it.
        origin: Option<String>,
    },
}

/// A download being sent to another MDM.
#[derive(Clone)]
pub struct Job {
    /// The MDM's id here and its name.
    pub peer: String,
    pub peer_name: String,
    pub what: What,
    /// The bytes of a file it has so far.
    pub done: Arc<AtomicU64>,
    /// Its download's id there (an address' or a file's), or why it didn't go.
    pub result: Pending<Result<Option<u64>, client::Error>>,
}

/// The names this MDM's certificate is made for, besides the addresses it listens on: the
/// computer's and `localhost`, and its local network addresses now.
fn own_names() -> Vec<String> {
    let mut names = vec!["localhost".to_owned()];
    names.extend(addrs::host_name());
    names.extend(
        addrs::chosen("", &mdm_engine::net::adapters())
            .iter()
            .map(IpAddr::to_string),
    );
    names.sort();
    names.dedup();
    names
}

/// This install's id, made once.
fn instance_id(dir: &std::path::Path) -> String {
    let path = dir.join("instance");
    if let Ok(id) = std::fs::read_to_string(&path) {
        let id = id.trim();
        if id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit()) {
            return id.to_owned();
        }
    }
    let id = hex::encode(devices::random(8));
    let _ = mdm_ipc::private_dir(dir);
    let _ = mdm_ipc::private_write(&path, id.as_bytes());
    id
}

#[derive(Default)]
struct State {
    config: Config,
    status: Option<Status>,
    /// The addresses listened on, and their tasks.
    ips: Vec<IpAddr>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    fingerprint: Option<String>,
    /// The address watch (every local network address: they come and go).
    watch: Option<tokio::task::JoinHandle<()>>,
    /// Counts the restarts: a connection still open from before one is refused.
    generation: u64,
}

impl Remote {
    /// The remote control of the app whose commands go to `sink`, keeping its files in `dir`;
    /// off until [`Remote::apply`] turns it on.
    pub fn new(
        rt: tokio::runtime::Handle,
        dir: PathBuf,
        sink: mdm_ipc::Sink,
        texts: Texts,
    ) -> Remote {
        let devices = devices::Devices::load(Some(dir.join("devices.json")));
        let peers = client::Peers::load(Some(dir.join("peers.json")));
        let files = files::Files::load(Some(dir.join("incoming")));
        Remote {
            inner: Arc::new(Inner {
                rt,
                instance: instance_id(&dir),
                announced_id: hex::encode(devices::random(8)),
                dir,
                sink,
                texts,
                state: Mutex::default(),
                devices: Mutex::new(devices),
                pairing: Mutex::default(),
                peers: Mutex::new(peers),
                files,
                discovery: Mutex::default(),
                pake: Mutex::default(),
                file_starts: tokio::sync::Mutex::new(()),
                mark: Mutex::default(),
            }),
        }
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

    /// The page's addresses (`https://192.168.1.20:8463/`) while it listens, the one a phone
    /// most likely reaches first ([`addrs::rank`]).
    pub fn urls(&self) -> Vec<String> {
        match self.status() {
            Status::Listening(mut addrs) => {
                addrs.sort_by_key(|a| addrs::rank(a.ip()));
                addrs.iter().map(|a| addrs::url(a.ip(), a.port())).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The certificate's SHA-256 fingerprint, once it is made.
    pub fn fingerprint(&self) -> Option<String> {
        self.inner.state.lock().unwrap().fingerprint.clone()
    }

    pub fn devices(&self) -> Vec<Device> {
        self.inner.devices.lock().unwrap().list()
    }

    /// Unpair device `id`: refused from its next request on.
    pub fn remove(&self, id: &str) {
        self.inner.devices.lock().unwrap().remove(id);
    }

    /// Show a new pairing code (Pair a device).
    pub fn start_pairing(&self) -> String {
        self.inner.pairing.lock().unwrap().start()
    }

    /// The pairing window closed.
    pub fn stop_pairing(&self) {
        self.inner.pairing.lock().unwrap().stop();
    }

    /// The code shown and its time left; the device it paired, once it has.
    pub fn pairing(&self) -> (Option<(String, Duration)>, Option<String>) {
        let p = self.inner.pairing.lock().unwrap();
        (p.shown(), p.paired())
    }

    /// Stop listening (the app quits).
    pub fn stop(&self) {
        let mut st = self.inner.state.lock().unwrap();
        st.config.on = false;
        Inner::restart(&self.inner, &mut st);
    }

    /// The pairing link a QR code shows: the page's address, the code, and the certificate's
    /// fingerprint (`fp=`), which an app scanning it pins before its first connection (#2141).
    pub fn pair_link(&self, url: &str, code: &str) -> String {
        match self.fingerprint() {
            Some(fp) => format!("{url}#pair={code}&fp={}", client::plain_fingerprint(&fp)),
            None => format!("{url}#pair={code}"),
        }
    }

    /// How discovery travels ([`discovery::Transport`]): tests find each other within the
    /// process; `Off` for a copy that must not be found.
    pub fn set_discovery(&self, transport: discovery::Transport) {
        let mut d = self.inner.discovery.lock().unwrap();
        d.withdraw();
        d.transport = transport;
    }

    /// How a file handed over is marked as coming from the internet (the app's hook).
    pub fn set_mark(&self, mark: Mark) {
        *self.inner.mark.lock().unwrap() = Some(mark);
    }

    /// This install's id.
    pub fn instance(&self) -> String {
        self.inner.instance.clone()
    }

    /// The MDMs this one sends to (#2141).
    pub fn peers(&self) -> Vec<Peer> {
        self.inner.peers.lock().unwrap().list()
    }

    /// The MDMs on the network now, other than this one and those paired already: a look
    /// starts when none goes on (and stops a minute after the last ask).
    pub fn found(&self) -> Vec<Found> {
        let paired: Vec<String> = self.peers().into_iter().map(|p| p.url).collect();
        let (found, start) = self
            .inner
            .discovery
            .lock()
            .unwrap()
            .found(&self.inner.announced_id);
        if start {
            let inner = self.inner.clone();
            self.inner
                .rt
                .spawn_blocking(move || discovery::Discovery::start_look(&inner.discovery));
        }
        found
            .into_iter()
            .filter(|f| !f.urls.iter().any(|u| paired.contains(u)))
            .collect()
    }

    /// Pair with the MDM at `address` with the code it shows (`pin`: its certificate's
    /// fingerprint when known, a QR code's): the paired MDM, or why not.
    pub fn pair_with(
        &self,
        address: &str,
        code: &str,
        pin: Option<&str>,
    ) -> Pending<Result<Peer, client::Error>> {
        let slot: Pending<_> = Arc::default();
        let (inner, out) = (self.inner.clone(), slot.clone());
        let (address, code, pin) = (address.to_owned(), code.to_owned(), pin.map(str::to_owned));
        let name = self.inner.state.lock().unwrap().config.name.clone();
        self.inner.rt.spawn(async move {
            // This MDM's own certificate, named in the exchange (made now if the remote
            // control never ran).
            let dir = inner.dir.clone();
            let own = tokio::task::spawn_blocking(move || {
                tls::identity(&dir, &own_names()).map(|i| client::plain_fingerprint(&i.fingerprint))
            })
            .await
            .ok()
            .and_then(Result::ok);
            let got = match own {
                Some(own) => client::pair(&address, &code, &name, &own, pin.as_deref()).await,
                None => Err(client::Error::Refused("no-certificate".into())),
            };
            if let Ok(peer) = &got {
                tracing::info!("send to device: paired with {}", peer.name);
                inner.peers.lock().unwrap().add(peer.clone());
            }
            *out.lock().unwrap() = Some(got);
            inner.sink.wake();
        });
        slot
    }

    /// Unpair from the MDM `id`: on its side when it answers, and here at once.
    pub fn forget_peer(&self, id: &str) {
        let Some(peer) = self.inner.peers.lock().unwrap().remove(id) else {
            return;
        };
        self.inner
            .rt
            .spawn(async move { client::forget(&peer).await });
    }

    /// Send `what` to the MDM `id`: an address goes as it is unless that MDM's edition doesn't
    /// download it ([`client::Error::Refuses`]: the caller downloads it here and sends the
    /// file). Its edition is asked first; an MDM that moved to another address is looked for on
    /// the network; one that unpaired this MDM is forgotten here.
    pub fn send(&self, id: &str, what: What) -> Option<Job> {
        let peer = self.inner.peers.lock().unwrap().get(id)?;
        let job = Job {
            peer: peer.id.clone(),
            peer_name: peer.name.clone(),
            what: what.clone(),
            done: Arc::default(),
            result: Arc::default(),
        };
        let (inner, j) = (self.inner.clone(), job.clone());
        self.inner.rt.spawn(async move {
            let got = Inner::send(&inner, peer, &j).await;
            if let Err(e) = &got {
                tracing::info!("send to device: not sent to {}: {e:?}", j.peer_name);
            }
            *j.result.lock().unwrap() = Some(got);
            inner.sink.wake();
        });
        Some(job)
    }
}

impl Inner {
    /// [`Remote::send`]'s work.
    async fn send(
        this: &Arc<Inner>,
        mut peer: Peer,
        job: &Job,
    ) -> Result<Option<u64>, client::Error> {
        use client::Error;
        // Its name and edition now, and where it is: found again when it moved.
        let about = match client::about(&peer).await {
            Err(Error::Unreachable) => {
                let moved = this.find_again(&peer).await;
                match moved {
                    Some(url) => {
                        peer.url = url;
                        client::about(&peer).await
                    }
                    None => Err(Error::Unreachable),
                }
            }
            other => other,
        };
        match about {
            Ok(a) => {
                peer.edition = a.edition;
                if !a.name.trim().is_empty() {
                    peer.name = devices::clean_name(&a.name);
                }
                let (url, name, edition) = (peer.url.clone(), peer.name.clone(), peer.edition);
                this.peers.lock().unwrap().update(&peer.id, |p| {
                    p.url = url;
                    p.name = name;
                    p.edition = edition;
                });
            }
            Err(Error::Unpaired) => {
                this.peers.lock().unwrap().remove(&peer.id);
                return Err(Error::Unpaired);
            }
            Err(e) => return Err(e),
        }
        let got = match &job.what {
            What::Address(send) => client::send(&peer, send).await,
            What::File { path, name, origin } => {
                client::send_file(&peer, path, name, origin.as_deref(), job.done.clone()).await
            }
        };
        if got == Err(Error::Unpaired) {
            this.peers.lock().unwrap().remove(&peer.id);
        }
        got
    }

    /// Where `peer` is now, when the network says it moved (its install's id announced at
    /// another address): looked for up to 4 s.
    async fn find_again(self: &Arc<Self>, peer: &Peer) -> Option<String> {
        for _ in 0..8 {
            let (found, start) = self.discovery.lock().unwrap().found(&self.announced_id);
            if start {
                let this = self.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    discovery::Discovery::start_look(&this.discovery);
                })
                .await;
            }
            // Each address found, tried with the certificate pinned: only the paired MDM shows
            // it (and says the same install id).
            for url in found.into_iter().flat_map(|f| f.urls) {
                if url == peer.url {
                    continue;
                }
                let mut moved = peer.clone();
                moved.url = url.clone();
                if let Ok(a) = client::about(&moved).await
                    && (peer.instance.is_empty() || a.id == peer.instance)
                {
                    return Some(url);
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        None
    }
}

impl Inner {
    /// Stop what listens, then listen again as `st.config` says.
    fn restart(this: &Arc<Inner>, st: &mut State) {
        for t in st.tasks.drain(..) {
            t.abort();
        }
        if let Some(w) = st.watch.take() {
            w.abort();
        }
        st.ips.clear();
        st.generation += 1;
        this.discovery.lock().unwrap().withdraw();
        if !st.config.on {
            st.status = Some(Status::Off);
            return;
        }
        let adapters = mdm_engine::net::adapters();
        let ips = addrs::chosen(&st.config.listen, &adapters);
        // Every local network address: watched, as they come and go (Wi-Fi joined, DHCP).
        if st.config.listen.trim().is_empty() {
            let weak = Arc::downgrade(this);
            st.watch = Some(this.rt.spawn(watch(weak)));
        }
        if ips.is_empty() {
            st.status = Some(Status::NoAddress);
            return;
        }
        // The certificate names the computer, `localhost` and the addresses found the first time.
        let mut names = own_names();
        names.extend(ips.iter().map(IpAddr::to_string));
        names.sort();
        names.dedup();
        let identity = match tls::identity(&this.dir, &names) {
            Ok(i) => i,
            Err(e) => {
                tracing::warn!("remote control: no certificate: {e}");
                st.status = Some(Status::Failed(e));
                return;
            }
        };
        st.fingerprint = Some(identity.fingerprint.clone());
        let mut bound = Vec::new();
        let mut failure = None;
        for ip in &ips {
            if !may_bind(*ip) {
                continue;
            }
            match std::net::TcpListener::bind((*ip, st.config.port)) {
                Ok(l) => bound.push(l),
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                    failure = Some(Status::PortInUse(st.config.port));
                }
                Err(e) => {
                    failure.get_or_insert(Status::Failed(e.to_string()));
                }
            }
        }
        let mut addrs = Vec::new();
        for l in bound {
            let Ok(addr) = l.local_addr() else { continue };
            if l.set_nonblocking(true).is_err() {
                continue;
            }
            let state = http::State::new(this.clone(), st.config.hosts.clone(), st.generation);
            let tls = identity.config.clone();
            let task = this.rt.spawn(async move {
                let Ok(tcp) = tokio::net::TcpListener::from_std(l) else {
                    return;
                };
                let hosts = state.hosts.clone();
                let host_ok: Arc<dyn Fn(&str) -> bool + Send + Sync> =
                    Arc::new(move |h: &str| addrs::host_allowed(h, &hosts));
                let Ok(listener) = tls::Listener::new(tcp, tls, host_ok) else {
                    return;
                };
                let app = http::router(state).into_make_service_with_connect_info::<http::Peer>();
                let _ = axum::serve(listener, app).await;
            });
            st.tasks.push(task);
            addrs.push(addr);
        }
        tracing::info!("remote control: listening on {addrs:?}");
        // Found by the other MDMs on the network where it listens (#2141).
        if let Some(port) = addrs.first().map(SocketAddr::port) {
            let ips: Vec<IpAddr> = addrs.iter().map(SocketAddr::ip).collect();
            discovery::Discovery::announce(
                &this.discovery,
                &this.announced_id,
                &st.config.name,
                st.config.edition,
                &ips,
                port,
            );
        }
        st.ips = ips;
        st.status = Some(match (addrs.is_empty(), failure) {
            (true, Some(f)) => f,
            (true, None) => Status::NoAddress,
            (false, _) => Status::Listening(addrs),
        });
    }
}

/// Every 10 s: listen again when the local network addresses changed.
async fn watch(weak: Weak<Inner>) {
    loop {
        tokio::time::sleep(Duration::from_secs(10)).await;
        let Some(this) = weak.upgrade() else { return };
        let ips = tokio::task::spawn_blocking(|| addrs::chosen("", &mdm_engine::net::adapters()))
            .await
            .unwrap_or_default();
        let mut st = this.state.lock().unwrap();
        if st.config.on && st.config.listen.trim().is_empty() && ips != st.ips {
            // The watch is restarted with the rest: this task ends here.
            st.watch = None;
            Inner::restart(&this, &mut st);
            return;
        }
    }
}
