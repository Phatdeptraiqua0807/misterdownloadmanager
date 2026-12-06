//! Sending to another MDM (#2141): this MDM pairs with another one's remote control, as a
//! phone's browser or the browser add-on does (its code, `POST /api/pair`), and then hands it
//! downloads: an address with what the request needs (`POST /api/add`), or, for what that MDM's
//! edition doesn't download itself and for downloads finished here, the file itself (`POST
//! /api/file`, resumable, checked by its SHA-256 at the end).
//!
//! * Its certificate is pinned when it pairs: every later connection must show the same one
//!   (its SHA-256), and its signature is checked, so nothing else on the network can take its
//!   place. A QR code's `fp=` gives the pin before the first connection.
//! * Only local network addresses (and this computer's own): never an address the internet
//!   reaches, whatever was typed.
//! * The paired MDMs (`remote/peers.json`, readable by the user only) keep the token each gave.
//!   Cookies go only to a paired MDM, in the request's body, and are never logged.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::Digest;

use crate::edition::Edition;

/// The protocol version this MDM speaks (`GET /api/about`'s `protocol`).
pub const PROTOCOL: u32 = 1;
/// One piece of a file handed over.
pub const CHUNK: usize = 4 << 20;
/// How long one request may take (a piece over a slow Wi-Fi included).
const REQUEST: Duration = Duration::from_secs(60);
/// How long reaching it may take.
const CONNECT: Duration = Duration::from_secs(5);
/// Tries for one piece before the handover stops (it resumes from there when sent again).
const TRIES: u32 = 4;

/// Another MDM this one sends to.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Peer {
    /// Its id here (Remove names it).
    pub id: String,
    /// Its name, as it said (`GET /api/about`).
    pub name: String,
    /// Its remote control's address, `https://192.168.1.20:8463/`: updated when discovery finds
    /// it at another one.
    pub url: String,
    /// SHA-256 of its certificate, lowercase hex without colons: the pin.
    pub fingerprint: String,
    /// Its edition, as last heard.
    #[serde(default)]
    pub edition: Edition,
    /// Its own install's id (`GET /api/about`'s `id`; discovery's `id=`), to find it again.
    #[serde(default)]
    pub instance: String,
    /// When it was paired, Unix seconds.
    pub added: i64,
    /// The token it gave (never shown, never logged).
    token: String,
}

/// What `GET /api/about` says.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct About {
    pub name: String,
    pub edition: Edition,
    pub version: String,
    pub protocol: u32,
    /// Its install's id.
    pub id: String,
}

// Debug never shows a token or a cookie (logs, panics).
impl std::fmt::Debug for Peer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Peer")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("url", &self.url)
            .field("fingerprint", &self.fingerprint)
            .field("edition", &self.edition)
            .field("token", &"<hidden>")
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Send {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Send")
            .field("url", &self.url)
            .field("referer", &self.referer)
            .field("cookies", &self.cookies.as_ref().map(|_| "<hidden>"))
            .field("user_agent", &self.user_agent)
            .field("name", &self.name)
            .finish()
    }
}

/// A download handed over as an address.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Send {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    /// The `Cookie` header the download needs (the browser's): to the paired MDM only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cookies: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// The file's name, when known here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Why a pairing or a send didn't work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not an `https://` address of the local network (or this computer).
    NotLocal,
    /// Nothing answered there (not running, its remote control off, another network).
    Unreachable,
    /// Its certificate isn't the one it had when it paired.
    CertChanged,
    WrongCode {
        left: u8,
    },
    /// It shows no pairing code now.
    NoCode,
    TooSoon,
    /// It unpaired this MDM (its token is refused): removed here too.
    Unpaired,
    /// Its edition doesn't download from this site ([`Edition::refuses`]): send the file.
    Refuses(String),
    /// Not enough free space there for the file.
    NoSpace,
    /// The file it got isn't the one sent (its SHA-256 differs): send it again.
    Damaged,
    /// The file here can't be read.
    File(String),
    /// Anything else it answered (its error code).
    Refused(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

/// The address `typed` as a remote control's base (`https://ip:port/`), when it names this
/// computer or the local network: an address, or a name that resolves only to such addresses
/// (the first one is kept). `http://` and a missing scheme become `https://`; no port: 8463.
pub async fn base_of(typed: &str) -> Result<String, Error> {
    let typed = typed.trim();
    let with_scheme = if typed.contains("://") {
        typed.replacen("http://", "https://", 1)
    } else {
        format!("https://{typed}")
    };
    let url = url::Url::parse(&with_scheme).map_err(|_| Error::NotLocal)?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err(Error::NotLocal);
    }
    let port = url.port().unwrap_or(crate::PORT);
    let ip: IpAddr = match url.host() {
        Some(url::Host::Ipv4(v)) => v.into(),
        Some(url::Host::Ipv6(v)) => v.into(),
        Some(url::Host::Domain(name)) => {
            let found: Vec<IpAddr> = tokio::net::lookup_host((name, port))
                .await
                .map_err(|_| Error::Unreachable)?
                .map(|a| a.ip())
                .collect();
            // A name the internet's addresses are behind is refused, even with a local one.
            if found.is_empty() || !found.iter().all(|ip| allowed(*ip)) {
                return Err(Error::NotLocal);
            }
            found[0]
        }
        None => return Err(Error::NotLocal),
    };
    if !allowed(ip) {
        return Err(Error::NotLocal);
    }
    Ok(crate::addrs::url(ip, port))
}

/// An address sending may go to: the local network's, or this computer's.
pub fn allowed(ip: IpAddr) -> bool {
    crate::addrs::is_local_network(ip) || ip.is_loopback()
}

/// The certificate's SHA-256, as `fingerprint` keeps it.
pub fn fingerprint_of(der: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(der))
}

/// `AB:CD:…` (as Options and browsers show it) or bare hex: lowercase hex without colons.
pub fn plain_fingerprint(shown: &str) -> String {
    shown
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Checks the certificate against the pin (any one when there is none yet, the first time),
/// records the one seen, and checks the server's signature with it.
#[derive(Debug)]
struct Pinned {
    want: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        let fp = fingerprint_of(end_entity.as_ref());
        *self.seen.lock().unwrap() = Some(fp.clone());
        match &self.want {
            Some(want) if *want != fp => Err(rustls::Error::General("certificate changed".into())),
            _ => Ok(rustls::client::danger::ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// A client for one MDM: its certificate pinned to `want` (or recorded in `seen` when none).
fn client(
    want: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
) -> Result<reqwest::Client, Error> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut tls = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| Error::Refused(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned {
            want,
            seen,
            provider,
        }))
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        // Straight to it: a proxy is for the internet, and would see the cookies sent.
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT)
        .timeout(REQUEST)
        .http1_only()
        .build()
        .map_err(|e| Error::Refused(e.to_string()))
}

/// The most of an answer read (they are small JSON objects).
const MAX_ANSWER: usize = 64 << 10;

/// A client that trusts only the certificate whose SHA-256 is `fingerprint` (`AB:CD:…` or hex),
/// its signature checked, as every connection to a paired MDM is: for whoever speaks the API
/// itself (the phone's app, tests).
pub fn pinned_client(fingerprint: &str) -> Result<reqwest::Client, Error> {
    client(Some(plain_fingerprint(fingerprint)), Arc::default())
}

/// Its answer to a request: (status, the body as JSON when it is). At most [`MAX_ANSWER`]
/// bytes are read: a longer one is no answer.
async fn answer(mut r: reqwest::Response) -> (u16, serde_json::Value) {
    let status = r.status().as_u16();
    let mut body = Vec::new();
    while let Ok(Some(chunk)) = r.chunk().await {
        if body.len() + chunk.len() > MAX_ANSWER {
            return (status, serde_json::Value::Null);
        }
        body.extend_from_slice(&chunk);
    }
    (
        status,
        serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
    )
}

/// A request that failed on the way: the pin's refusal, or nothing reached.
fn on_the_way(e: &reqwest::Error, seen: &Mutex<Option<String>>, want: Option<&str>) -> Error {
    let changed = want.is_some_and(|w| seen.lock().unwrap().as_deref().is_some_and(|s| s != w));
    if changed {
        return Error::CertChanged;
    }
    // A certificate refused is reported as a connection error by reqwest: its source says.
    let mut src: Option<&dyn std::error::Error> = Some(e);
    while let Some(s) = src {
        if s.to_string().contains("certificate changed") {
            return Error::CertChanged;
        }
        src = s.source();
    }
    Error::Unreachable
}

fn code_of(body: &serde_json::Value) -> String {
    body.get("code")
        .and_then(|c| c.as_str())
        .unwrap_or("failed")
        .to_owned()
}

/// Pair with the MDM at `typed` with the code it shows, under the name `name` (pake.rs): SPAKE2
/// over the code, which never crosses the network, both certificates bound into the proofs.
/// `own_fp`: this MDM's own certificate's fingerprint (hex); `pin`: the other's when known
/// beforehand (a QR code's `fp=`). The other is pinned only once its proof checks out over the
/// certificate this connection saw: a relay between the two can't be pinned.
pub async fn pair(
    typed: &str,
    code: &str,
    name: &str,
    own_fp: &str,
    pin: Option<&str>,
) -> Result<Peer, Error> {
    let base = base_of(typed).await?;
    let seen = Arc::new(Mutex::new(None));
    let pin = pin.map(plain_fingerprint).filter(|p| p.len() == 64);
    let c = client(pin.clone(), seen.clone())?;
    let sender = crate::pake::Sender::start(code);
    let r = c
        .post(format!("{base}api/pair/spake"))
        .json(&serde_json::json!({
            "msg": hex::encode(sender.msg()),
            "fp": own_fp,
            "name": name,
        }))
        .send()
        .await
        .map_err(|e| on_the_way(&e, &seen, pin.as_deref()))?;
    let (status, body) = answer(r).await;
    let fingerprint = seen.lock().unwrap().clone().ok_or(Error::Unreachable)?;
    match status {
        200 => {}
        403 => {
            let left = body.get("left").and_then(|l| l.as_u64()).unwrap_or(0) as u8;
            return Err(Error::WrongCode { left });
        }
        410 => return Err(Error::NoCode),
        429 => return Err(Error::TooSoon),
        _ => return Err(Error::Refused(code_of(&body))),
    }
    let field = |k: &str| {
        body.get(k)
            .and_then(|v| v.as_str())
            .and_then(|v| hex::decode(v).ok())
    };
    let left = body.get("left").and_then(|l| l.as_u64()).unwrap_or(0) as u8;
    let (Some(reply), Some(proof), Some(session)) = (
        field("msg"),
        field("proof"),
        body.get("session")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
    ) else {
        return Err(Error::Refused("bad-answer".into()));
    };
    let Some(key) = sender.finish(&reply) else {
        return Err(Error::Refused("bad-answer".into()));
    };
    // Its proof over the certificate this connection saw: a wrong code, or someone else's
    // certificate (a relay's), fails here, and nothing is pinned or sent.
    if !key.verify(crate::pake::Role::Receiver, &fingerprint, own_fp, &proof) {
        return Err(Error::WrongCode { left });
    }
    let mine = key.proof(crate::pake::Role::Sender, &fingerprint, own_fp);
    let r = c
        .post(format!("{base}api/pair/confirm"))
        .json(&serde_json::json!({ "session": session, "proof": hex::encode(mine) }))
        .send()
        .await
        .map_err(|e| on_the_way(&e, &seen, Some(&fingerprint)))?;
    let (status, body) = answer(r).await;
    if seen.lock().unwrap().as_deref() != Some(fingerprint.as_str()) {
        return Err(Error::CertChanged);
    }
    match status {
        200 => {}
        403 => return Err(Error::WrongCode { left }),
        410 => return Err(Error::NoCode),
        _ => return Err(Error::Refused(code_of(&body))),
    }
    let Some(token) = body.get("token").and_then(|t| t.as_str()) else {
        return Err(Error::Refused("no-token".into()));
    };
    let mut peer = Peer {
        id: hex::encode(crate::devices::random(4)),
        name: String::new(),
        url: base,
        fingerprint,
        edition: Edition::Full,
        instance: String::new(),
        added: crate::devices::now(),
        token: token.to_owned(),
    };
    // Its own name and edition.
    if let Ok(about) = about(&peer).await {
        peer.name = crate::devices::clean_name(&about.name);
        peer.edition = about.edition;
        peer.instance = about.id;
    }
    if peer.name.is_empty() {
        peer.name = peer.url.clone();
    }
    Ok(peer)
}

/// The certificate a connection saw (its fingerprint), once it saw one.
type Seen = Arc<Mutex<Option<String>>>;

/// A client for `peer`, its certificate pinned.
fn for_peer(peer: &Peer) -> Result<(reqwest::Client, Seen), Error> {
    let seen = Arc::new(Mutex::new(None));
    Ok((client(Some(peer.fingerprint.clone()), seen.clone())?, seen))
}

/// An answer that means the token is refused (it unpaired this MDM).
fn unpaired(status: u16) -> bool {
    status == 401
}

/// What `peer` says about itself.
pub async fn about(peer: &Peer) -> Result<About, Error> {
    let (c, seen) = for_peer(peer)?;
    let r = c
        .get(format!("{}api/about", peer.url))
        .bearer_auth(&peer.token)
        .send()
        .await
        .map_err(|e| on_the_way(&e, &seen, Some(&peer.fingerprint)))?;
    let (status, body) = answer(r).await;
    match status {
        200 => serde_json::from_value(body).map_err(|e| Error::Refused(e.to_string())),
        s if unpaired(s) => Err(Error::Unpaired),
        _ => Err(Error::Refused(code_of(&body))),
    }
}

/// Hand `peer` the address `send`, started there at once: its download's id there. Refused
/// before anything is sent when its edition doesn't download from the site ([`Error::Refuses`]):
/// the file goes instead ([`send_file`]).
pub async fn send(peer: &Peer, send: &Send) -> Result<Option<u64>, Error> {
    if let Some(site) = peer.edition.refuses(&send.url) {
        return Err(Error::Refuses(site));
    }
    let (c, seen) = for_peer(peer)?;
    let mut body = serde_json::to_value(send).map_err(|e| Error::Refused(e.to_string()))?;
    body["start"] = serde_json::Value::Bool(true);
    let r = c
        .post(format!("{}api/add", peer.url))
        .bearer_auth(&peer.token)
        .json(&body)
        .send()
        .await
        .map_err(|e| on_the_way(&e, &seen, Some(&peer.fingerprint)))?;
    let (status, body) = answer(r).await;
    match status {
        200 if body.get("error").is_none() => Ok(body.get("id").and_then(|i| i.as_u64())),
        s if unpaired(s) => Err(Error::Unpaired),
        _ if code_of(&body) == "edition-refuses" => Err(Error::Refuses(
            body.get("site")
                .and_then(|s| s.as_str())
                .unwrap_or_default()
                .to_owned(),
        )),
        _ => Err(Error::Refused(code_of(&body))),
    }
}

/// The SHA-256 of the file at `path`, hex (read off the caller's thread: it may be large).
pub async fn file_hash(path: PathBuf) -> Result<String, Error> {
    tokio::task::spawn_blocking(move || -> std::io::Result<String> {
        use std::io::Read;
        let mut f = std::fs::File::open(&path)?;
        let mut h = sha2::Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(hex::encode(h.finalize()))
    })
    .await
    .map_err(|e| Error::File(e.to_string()))?
    .map_err(|e| Error::File(e.to_string()))
}

/// One piece of `path` from `at`, at most [`CHUNK`] bytes.
async fn piece(path: PathBuf, at: u64) -> Result<Vec<u8>, Error> {
    tokio::task::spawn_blocking(move || -> std::io::Result<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(&path)?;
        f.seek(SeekFrom::Start(at))?;
        let mut buf = Vec::with_capacity(CHUNK);
        f.take(CHUNK as u64).read_to_end(&mut buf)?;
        Ok(buf)
    })
    .await
    .map_err(|e| Error::File(e.to_string()))?
    .map_err(|e| Error::File(e.to_string()))
}

/// Hand `peer` the finished file at `path` under `name`: piece by piece from where it has got
/// to (a handover stopped halfway goes on from there), then checked by its SHA-256 there. `done`
/// follows the bytes it has. Its download's id there.
pub async fn send_file(
    peer: &Peer,
    path: &Path,
    name: &str,
    origin: Option<&str>,
    done: Arc<AtomicU64>,
) -> Result<Option<u64>, Error> {
    let size = std::fs::metadata(path)
        .map_err(|e| Error::File(e.to_string()))?
        .len();
    let sha256 = file_hash(path.to_owned()).await?;
    let (c, seen) = for_peer(peer)?;
    let way = |e: reqwest::Error| on_the_way(&e, &seen, Some(&peer.fingerprint));
    // Where it has got to: 0 for a new handover, more for one stopped halfway.
    let start = || async {
        let r = c
            .post(format!("{}api/file", peer.url))
            .bearer_auth(&peer.token)
            .json(&serde_json::json!({
                "name": name, "size": size, "sha256": sha256, "url": origin,
            }))
            .send()
            .await
            .map_err(way)?;
        let (status, body) = answer(r).await;
        match status {
            200 => {
                let id = body.get("id").and_then(|i| i.as_str()).unwrap_or_default();
                let at = body.get("at").and_then(|a| a.as_u64()).unwrap_or(0);
                Ok((id.to_owned(), at))
            }
            s if unpaired(s) => Err(Error::Unpaired),
            507 => Err(Error::NoSpace),
            _ => Err(Error::Refused(code_of(&body))),
        }
    };
    let (id, mut at) = start().await?;
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Refused("bad-id".into()));
    }
    if at > 0 {
        tracing::info!("send to device: a file handover goes on from {at} of {size} bytes");
    }
    let mut tries = 0;
    while at < size {
        done.store(at, Ordering::Relaxed);
        let bytes = piece(path.to_owned(), at).await?;
        if bytes.is_empty() {
            return Err(Error::File("the file got shorter".into()));
        }
        let sent = c
            .put(format!("{}api/file/{id}?at={at}", peer.url))
            .bearer_auth(&peer.token)
            .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
            .body(bytes)
            .send()
            .await;
        let r = match sent {
            Ok(r) => r,
            Err(e) => {
                let e = way(e);
                tries += 1;
                if e == Error::CertChanged || tries >= TRIES {
                    return Err(e);
                }
                tokio::time::sleep(Duration::from_millis(500 * u64::from(tries))).await;
                // Where it got to, from its own side.
                at = start().await?.1;
                continue;
            }
        };
        let (status, body) = answer(r).await;
        match status {
            200 => {
                tries = 0;
                at = body.get("at").and_then(|a| a.as_u64()).unwrap_or(size);
            }
            // It holds another length (a piece sent twice): go on from its own.
            409 => {
                tries += 1;
                if tries >= TRIES {
                    return Err(Error::Refused("wrong-offset".into()));
                }
                at = body.get("at").and_then(|a| a.as_u64()).unwrap_or(0);
            }
            s if unpaired(s) => return Err(Error::Unpaired),
            507 => return Err(Error::NoSpace),
            _ => return Err(Error::Refused(code_of(&body))),
        }
    }
    done.store(size, Ordering::Relaxed);
    let r = c
        .post(format!("{}api/file/{id}/done", peer.url))
        .bearer_auth(&peer.token)
        .send()
        .await
        .map_err(way)?;
    let (status, body) = answer(r).await;
    match status {
        200 if body.get("error").is_none() => Ok(body.get("id").and_then(|i| i.as_u64())),
        422 => Err(Error::Damaged),
        s if unpaired(s) => Err(Error::Unpaired),
        _ => Err(Error::Refused(code_of(&body))),
    }
}

/// Unpair from `peer` on its side (best effort: it may be off; it is forgotten here anyway).
pub async fn forget(peer: &Peer) {
    let Ok((c, _)) = for_peer(peer) else { return };
    let _ = c
        .post(format!("{}api/forget", peer.url))
        .bearer_auth(&peer.token)
        .send()
        .await;
}

/// The MDMs this one sends to (`remote/peers.json`, readable by the user only).
pub struct Peers {
    path: Option<PathBuf>,
    list: Vec<Peer>,
}

impl Peers {
    pub fn load(path: Option<PathBuf>) -> Peers {
        let list = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Peers { path, list }
    }

    fn save(&self) {
        if let Some(path) = &self.path
            && let Ok(json) = serde_json::to_vec_pretty(&self.list)
        {
            if let Some(dir) = path.parent() {
                let _ = mdm_ipc::private_dir(dir);
            }
            if let Err(e) = mdm_ipc::private_write(path, &json) {
                tracing::warn!("send to device: the paired devices could not be saved: {e}");
            }
        }
    }

    pub fn list(&self) -> Vec<Peer> {
        self.list.clone()
    }

    pub fn get(&self, id: &str) -> Option<Peer> {
        self.list.iter().find(|p| p.id == id).cloned()
    }

    /// Keep `peer`: one entry per MDM (its install, else its address), the newest pairing.
    pub fn add(&mut self, peer: Peer) {
        self.list.retain(|p| {
            !((!peer.instance.is_empty() && p.instance == peer.instance) || p.url == peer.url)
        });
        self.list.push(peer);
        self.save();
    }

    /// `id`'s name, edition and address as last heard.
    pub fn update(&mut self, id: &str, f: impl FnOnce(&mut Peer)) {
        if let Some(p) = self.list.iter_mut().find(|p| p.id == id) {
            let before = p.clone();
            f(p);
            if *p != before {
                self.save();
            }
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<Peer> {
        let at = self.list.iter().position(|p| p.id == id)?;
        let p = self.list.remove(at);
        self.save();
        Some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_local_addresses() {
        assert_eq!(
            base_of("192.168.1.20").await.unwrap(),
            "https://192.168.1.20:8463/"
        );
        assert_eq!(
            base_of("http://10.0.0.5:9000/x").await.unwrap(),
            "https://10.0.0.5:9000/"
        );
        assert_eq!(
            base_of("https://127.0.0.1:1234").await.unwrap(),
            "https://127.0.0.1:1234/"
        );
        assert_eq!(
            base_of("[fd00::1]:8463").await.unwrap(),
            "https://[fd00::1]:8463/"
        );
        for bad in [
            "8.8.8.8",
            "https://1.1.1.1:8463/",
            "ftp://192.168.1.2/",
            "https://user@192.168.1.2/",
            "",
            "https://0.0.0.0/",
        ] {
            assert!(base_of(bad).await.is_err(), "{bad}");
        }
    }

    #[test]
    fn fingerprints_read_as_shown() {
        assert_eq!(plain_fingerprint("AB:cd:0F"), "abcd0f");
    }

    #[test]
    fn peers_are_kept_one_per_install() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peers.json");
        let peer = |id: &str, url: &str, instance: &str| Peer {
            id: id.into(),
            name: "Phone".into(),
            url: url.into(),
            fingerprint: "00".repeat(32),
            edition: Edition::Play,
            instance: instance.into(),
            added: 1,
            token: "secret".into(),
        };
        let mut p = Peers::load(Some(path.clone()));
        p.add(peer("a", "https://192.168.1.2:8463/", "i1"));
        p.add(peer("b", "https://192.168.1.9:8463/", "i1"));
        p.add(peer("c", "https://192.168.1.3:8463/", "i2"));
        let p = Peers::load(Some(path));
        let ids: Vec<_> = p.list().into_iter().map(|p| p.id).collect();
        assert_eq!(ids, ["b", "c"], "paired again: the newest pairing only");
        assert_eq!(p.get("b").unwrap().edition, Edition::Play);
    }
}
