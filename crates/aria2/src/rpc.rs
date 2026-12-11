//! aria2's JSON-RPC, as its manual documents it (<https://aria2.github.io/manual/en/html/aria2c.html#rpc-interface>):
//! a request or a batch of them in, the answers out; each method's parameters read and checked
//! here, then asked of the app ([`Backend`]). Pure over its input: no network, no file; the
//! fuzz target (fuzz/fuzz_targets/aria2_rpc.rs) runs it on any bytes.
//!
//! Every method but `system.listMethods` and `system.listNotifications` needs the secret, as
//! aria2's first parameter `token:<secret>`; `system.multicall`'s calls each carry their own.
//! A wrong or missing one is answered `Unauthorized`. While a caller is paced (it sent a wrong
//! one a moment ago, [`Auth::paced`]) every secret it sends is answered so, unread.

use std::cell::{Cell, RefCell};

use mdm_ipc::aria2::{Act, Add, Answer, Ask, Change, Row, Snapshot};
use serde_json::{Map, Value, json};

/// The aria2 version MDM answers as (its last release's): programs that check it find the
/// methods they expect. `aria2.getVersion` names MDM too.
pub const ARIA2_VERSION: &str = "1.37.0";
/// The most calls a batch or a `system.multicall` holds.
pub const MAX_CALLS: usize = 256;
/// The largest .torrent file taken (as the app's own limit).
pub const MAX_TORRENT: usize = 10 << 20;
/// The longest address taken.
pub const MAX_URI: usize = 8192;
/// The most addresses one `aria2.addUri` lists (MDM downloads from the first).
pub const MAX_URIS: usize = 64;

/// The methods MDM answers.
pub const METHODS: &[&str] = &[
    "aria2.addUri",
    "aria2.addTorrent",
    "aria2.remove",
    "aria2.forceRemove",
    "aria2.pause",
    "aria2.pauseAll",
    "aria2.forcePause",
    "aria2.forcePauseAll",
    "aria2.unpause",
    "aria2.unpauseAll",
    "aria2.tellStatus",
    "aria2.getUris",
    "aria2.getFiles",
    "aria2.getPeers",
    "aria2.getServers",
    "aria2.tellActive",
    "aria2.tellWaiting",
    "aria2.tellStopped",
    "aria2.getOption",
    "aria2.changeOption",
    "aria2.getGlobalOption",
    "aria2.changeGlobalOption",
    "aria2.getGlobalStat",
    "aria2.purgeDownloadResult",
    "aria2.removeDownloadResult",
    "aria2.getVersion",
    "aria2.getSessionInfo",
    "aria2.saveSession",
    "system.multicall",
    "system.listMethods",
    "system.listNotifications",
];

/// The notifications sent over a WebSocket.
pub const NOTIFICATIONS: &[&str] = &[
    "aria2.onDownloadStart",
    "aria2.onDownloadPause",
    "aria2.onDownloadStop",
    "aria2.onDownloadComplete",
    "aria2.onDownloadError",
    "aria2.onBtDownloadComplete",
];

/// The app, as the server reaches it: `ask` waits for its answer (None: it gave none in time).
pub trait Backend {
    fn ask(&self, ask: Ask) -> Option<Answer>;
}

/// A refusal: JSON-RPC's codes for a request that can't be read, aria2's 1 for the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub code: i64,
    pub message: String,
}

impl Fault {
    fn aria2(message: impl Into<String>) -> Fault {
        Fault {
            code: 1,
            message: message.into(),
        }
    }
}

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const NO_METHOD: i64 = -32601;

/// The secret, and how this request's caller stands.
pub struct Auth<'a> {
    pub secret: &'a str,
    /// The caller sent a wrong secret a moment ago: none is read now.
    pub paced: bool,
    /// Set when a wrong (or missing) secret came: the server paces the caller from now, and no
    /// other secret of this request is read.
    pub wrong: Cell<bool>,
    /// Set when a call carried the right secret (a WebSocket is told the notifications from
    /// then on).
    right: Cell<bool>,
}

impl<'a> Auth<'a> {
    pub fn new(secret: &'a str, paced: bool) -> Auth<'a> {
        Auth {
            secret,
            paced,
            wrong: Cell::new(false),
            right: Cell::new(false),
        }
    }

    /// Whether a call of this request carried the right secret.
    pub fn right_seen(&self) -> bool {
        self.right.get()
    }

    /// Whether `given` (what followed `token:`) is the secret, in a time that doesn't depend on
    /// where it differs. Once one secret of a request was wrong, none after it is read: a batch
    /// or a multicall tries one secret, not hundreds.
    fn right(&self, given: &str) -> bool {
        if self.paced || self.wrong.get() || self.secret.is_empty() {
            self.wrong.set(true);
            return false;
        }
        let (a, b) = (given.as_bytes(), self.secret.as_bytes());
        let mut diff = a.len() ^ b.len();
        for (i, want) in b.iter().enumerate() {
            diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ want);
        }
        if diff != 0 {
            self.wrong.set(true);
        } else {
            self.right.set(true);
        }
        diff == 0
    }
}

/// The most JSON values one request may hold, and how deep: checked on the bytes before they
/// are parsed ([`too_big`]), so a request can't make the server build a huge tree. A batch of
/// [`MAX_CALLS`] multicalls of as many calls is far beyond what a program sends.
pub const MAX_VALUES: usize = 100_000;
pub const MAX_DEPTH: usize = 32;

/// Why `body` is refused before it is parsed: too many values, too deep, or a batch of more
/// than [`MAX_CALLS`] calls. One pass over the bytes, nothing kept.
pub fn too_big(body: &[u8]) -> Option<&'static str> {
    let (mut depth, mut values, mut top) = (0usize, 0usize, 0usize);
    let (mut in_string, mut escaped) = (false, false);
    let top_array = body
        .iter()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|b| *b == b'[');
    for &b in body {
        if in_string {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' | b'{' => {
                depth += 1;
                values += 1;
                if depth > MAX_DEPTH {
                    return Some("too deep");
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            b',' => {
                values += 1;
                if top_array && depth == 1 {
                    top += 1;
                    if top >= MAX_CALLS {
                        return Some("too many calls");
                    }
                }
            }
            _ => {}
        }
        if values > MAX_VALUES {
            return Some("too many values");
        }
    }
    None
}

/// What the server knows besides the app: where it listens, whether pages may call it.
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub port: u16,
    pub network: bool,
    pub pages: bool,
    /// This run's id (`aria2.getSessionInfo`).
    pub session: String,
    /// MDM's version.
    pub version: String,
}

/// One request's calls: the snapshot of the downloads is asked once for them all, and again
/// after a call that changed something.
pub struct Calls<'a> {
    backend: &'a dyn Backend,
    auth: &'a Auth<'a>,
    info: &'a Info,
    /// The call came from this computer.
    local: bool,
    snap: RefCell<Option<Snapshot>>,
    /// A call changed something (the server looks for notifications at once).
    pub changed: Cell<bool>,
}

impl<'a> Calls<'a> {
    pub fn new(backend: &'a dyn Backend, auth: &'a Auth<'a>, info: &'a Info, local: bool) -> Self {
        Calls {
            backend,
            auth,
            info,
            local,
            snap: RefCell::new(None),
            changed: Cell::new(false),
        }
    }

    /// The answer to `body` (one request, or a batch), as JSON.
    pub fn handle(&self, body: &[u8]) -> String {
        if let Some(why) = too_big(body) {
            return reply(Value::Null, Err(fault(INVALID_REQUEST, why))).to_string();
        }
        let v: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(_) => {
                return reply(Value::Null, Err(fault(PARSE_ERROR, "Parse error"))).to_string();
            }
        };
        self.handle_value(v).to_string()
    }

    /// The answer to a request already read.
    pub fn handle_value(&self, v: Value) -> Value {
        match v {
            Value::Array(calls) if calls.is_empty() || calls.len() > MAX_CALLS => {
                reply(Value::Null, Err(fault(INVALID_REQUEST, "Invalid Request")))
            }
            Value::Array(calls) => Value::Array(calls.into_iter().map(|c| self.one(c)).collect()),
            other => self.one(other),
        }
    }

    /// The answer to `aria2.tellStatus`-like questions from `GET /jsonrpc?method=…&params=…`
    /// (`params` Base64 JSON): a request built from them.
    pub fn handle_get(
        &self,
        method: Option<&str>,
        id: Option<&str>,
        params: Option<&str>,
    ) -> String {
        let params: Option<Value> = match params {
            None => None,
            Some(p) => {
                let Some(raw) = decode_get_params(p) else {
                    return reply(Value::Null, Err(fault(PARSE_ERROR, "Parse error"))).to_string();
                };
                if let Some(why) = too_big(&raw) {
                    return reply(Value::Null, Err(fault(INVALID_REQUEST, why))).to_string();
                }
                match serde_json::from_slice(&raw) {
                    Ok(v) => Some(v),
                    Err(_) => {
                        return reply(Value::Null, Err(fault(PARSE_ERROR, "Parse error")))
                            .to_string();
                    }
                }
            }
        };
        let v = match (method, params) {
            // A batch: the whole request in `params`.
            (None, Some(batch @ Value::Array(_))) => batch,
            (Some(m), p) => json!({
                "jsonrpc": "2.0",
                "id": id.map_or(Value::Null, |i| Value::String(i.to_owned())),
                "method": m,
                "params": p.unwrap_or(Value::Array(Vec::new())),
            }),
            _ => {
                return reply(Value::Null, Err(fault(INVALID_REQUEST, "Invalid Request")))
                    .to_string();
            }
        };
        self.handle_value(v).to_string()
    }

    fn one(&self, call: Value) -> Value {
        let Value::Object(mut m) = call else {
            return reply(Value::Null, Err(fault(INVALID_REQUEST, "Invalid Request")));
        };
        let id = m.remove("id").unwrap_or(Value::Null);
        let id = match id {
            Value::Null | Value::String(_) | Value::Number(_) => id,
            _ => return reply(Value::Null, Err(fault(INVALID_REQUEST, "Invalid Request"))),
        };
        let Some(Value::String(method)) = m.remove("method") else {
            return reply(id, Err(fault(INVALID_REQUEST, "Invalid Request")));
        };
        let params = match m.remove("params") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(p)) => p,
            Some(_) => return reply(id, Err(Fault::aria2("params must be an array"))),
        };
        reply(id, self.call(&method, params, false))
    }

    /// One method's result.
    fn call(&self, method: &str, mut params: Vec<Value>, nested: bool) -> Result<Value, Fault> {
        if !METHODS.contains(&method) {
            return Err(fault(NO_METHOD, "Method not found"));
        }
        // aria2 takes a leading `token:` away from any method's parameters.
        let token = match params.first() {
            Some(Value::String(s)) if s.starts_with("token:") => {
                let t = s["token:".len()..].to_owned();
                params.remove(0);
                Some(t)
            }
            _ => None,
        };
        match method {
            "system.listMethods" => return Ok(json!(METHODS)),
            "system.listNotifications" => return Ok(json!(NOTIFICATIONS)),
            "system.multicall" if nested => {
                return Err(Fault::aria2("system.multicall can't be nested"));
            }
            "system.multicall" => return self.multicall(params),
            _ => {}
        }
        match token {
            Some(t) if self.auth.right(&t) => {}
            _ => {
                self.auth.wrong.set(true);
                return Err(Fault::aria2("Unauthorized"));
            }
        }
        let p = Params(&params);
        match method {
            "aria2.addUri" => self.add_uri(&p),
            "aria2.addTorrent" => self.add_torrent(&p),
            "aria2.remove" | "aria2.forceRemove" => self.act_one(Act::Remove, &p),
            "aria2.pause" | "aria2.forcePause" => self.act_one(Act::Pause, &p),
            "aria2.unpause" => self.act_one(Act::Unpause, &p),
            "aria2.pauseAll" | "aria2.forcePauseAll" => self.act_all(Act::PauseAll),
            "aria2.unpauseAll" => self.act_all(Act::UnpauseAll),
            "aria2.purgeDownloadResult" => self.act_all(Act::Purge),
            "aria2.removeDownloadResult" => {
                let row = self.row(&p)?;
                if !matches!(row.status.as_str(), "complete" | "error" | "removed") {
                    return Err(Fault::aria2(format!(
                        "GID {} is not a finished, failed or removed download",
                        row.gid
                    )));
                }
                self.act(Act::Forget, vec![row.gid])?;
                Ok(json!("OK"))
            }
            "aria2.tellStatus" => {
                let row = self.row(&p)?;
                Ok(status(&row, &keys(p.get(1))?))
            }
            "aria2.getUris" => Ok(uris(&self.row(&p)?)),
            "aria2.getFiles" => Ok(files(&self.row(&p)?)),
            "aria2.getPeers" => {
                self.row(&p)?;
                Ok(json!([]))
            }
            "aria2.getServers" => {
                let row = self.row(&p)?;
                if row.status != "active" || row.torrent.is_some() {
                    return Ok(json!([]));
                }
                Ok(json!([{
                    "index": "1",
                    "servers": [{
                        "uri": row.uri,
                        "currentUri": row.uri,
                        "downloadSpeed": row.speed.to_string(),
                    }],
                }]))
            }
            "aria2.tellActive" => {
                let keys = keys(p.get(0))?;
                let snap = self.snapshot()?;
                Ok(Value::Array(
                    snap.rows
                        .iter()
                        .filter(|r| r.status == "active")
                        .map(|r| status(r, &keys))
                        .collect(),
                ))
            }
            "aria2.tellWaiting" => self.tell(&p, &["waiting", "paused"]),
            "aria2.tellStopped" => self.tell(&p, &["complete", "error", "removed"]),
            "aria2.getOption" => Ok(row_options(&self.row(&p)?)),
            "aria2.changeOption" => {
                let row = self.row(&p)?;
                let opts = p.get(1).ok_or_else(|| Fault::aria2("options are needed"))?;
                let change = crate::options::read_change(opts, false).map_err(Fault::aria2)?;
                if row.id.is_none() {
                    return Err(Fault::aria2(format!(
                        "GID {} can't be changed now",
                        row.gid
                    )));
                }
                self.change(Some(row.gid), change)
            }
            "aria2.getGlobalOption" => {
                let snap = self.snapshot()?;
                Ok(crate::options::global(
                    &snap.global,
                    self.info.port,
                    self.info.network,
                    self.info.pages,
                ))
            }
            "aria2.changeGlobalOption" => {
                let opts = p.get(0).ok_or_else(|| Fault::aria2("options are needed"))?;
                let change = crate::options::read_change(opts, true).map_err(Fault::aria2)?;
                self.change(None, change)
            }
            "aria2.getGlobalStat" => {
                let snap = self.snapshot()?;
                let n = |s: &[&str]| {
                    snap.rows
                        .iter()
                        .filter(|r| s.contains(&r.status.as_str()))
                        .count()
                };
                let stopped = n(&["complete", "error", "removed"]);
                Ok(json!({
                    "downloadSpeed": snap.global.speed.to_string(),
                    "uploadSpeed": snap.global.up_speed.to_string(),
                    "numActive": n(&["active"]).to_string(),
                    "numWaiting": n(&["waiting", "paused"]).to_string(),
                    "numStopped": stopped.to_string(),
                    "numStoppedTotal": stopped.to_string(),
                }))
            }
            "aria2.getVersion" => Ok(json!({
                "version": ARIA2_VERSION,
                "enabledFeatures": [
                    "Async DNS",
                    "BitTorrent",
                    "GZip",
                    "HTTPS",
                    "Message Digest",
                    format!("Mister Download Manager {}", self.info.version),
                ],
                "server": format!("Mister Download Manager {}", self.info.version),
            })),
            "aria2.getSessionInfo" => Ok(json!({ "sessionId": self.info.session })),
            // MDM saves its list by itself, at every change.
            "aria2.saveSession" => Ok(json!("OK")),
            _ => Err(fault(NO_METHOD, "Method not found")),
        }
    }

    fn multicall(&self, params: Vec<Value>) -> Result<Value, Fault> {
        let Some(Value::Array(calls)) = params.into_iter().next() else {
            return Err(Fault::aria2("system.multicall takes an array of calls"));
        };
        if calls.len() > MAX_CALLS {
            return Err(Fault::aria2("too many calls"));
        }
        let mut out = Vec::with_capacity(calls.len());
        for c in calls {
            let got = match c {
                Value::Object(mut m) => match (m.remove("methodName"), m.remove("params")) {
                    (Some(Value::String(name)), params) => {
                        let params = match params {
                            None | Some(Value::Null) => Ok(Vec::new()),
                            Some(Value::Array(p)) => Ok(p),
                            Some(_) => Err(Fault::aria2("params must be an array")),
                        };
                        params.and_then(|p| self.call(&name, p, true))
                    }
                    _ => Err(Fault::aria2("methodName is needed")),
                },
                _ => Err(Fault::aria2("a call is a struct")),
            };
            out.push(match got {
                Ok(v) => json!([v]),
                Err(f) => json!({ "code": f.code, "message": f.message }),
            });
        }
        Ok(Value::Array(out))
    }

    /// The downloads now, asked once per request (and again after a change).
    fn snapshot(&self) -> Result<std::cell::Ref<'_, Snapshot>, Fault> {
        if self.snap.borrow().is_none() {
            match self.backend.ask(Ask::List) {
                Some(Answer::Snapshot(s)) => *self.snap.borrow_mut() = Some(s),
                Some(Answer::Error(e)) => return Err(Fault::aria2(e)),
                _ => return Err(Fault::aria2("MDM didn't answer in time")),
            }
        }
        Ok(std::cell::Ref::map(self.snap.borrow(), |s| {
            s.as_ref().expect("just asked")
        }))
    }

    /// Something changed: the next question asks the app again.
    fn changed(&self) {
        *self.snap.borrow_mut() = None;
        self.changed.set(true);
    }

    /// The download the first parameter names: a GID, or the start of one only it has.
    fn row(&self, p: &Params) -> Result<Row, Fault> {
        let Some(Value::String(gid)) = p.get(0) else {
            return Err(Fault::aria2("a GID is needed"));
        };
        let gid = gid.trim().to_ascii_lowercase();
        if gid.is_empty() || gid.len() > 16 || !gid.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Fault::aria2(format!("{gid}: not a GID")));
        }
        let snap = self.snapshot()?;
        if let Some(r) = snap.rows.iter().find(|r| r.gid == gid) {
            return Ok(r.clone());
        }
        let mut found = snap.rows.iter().filter(|r| r.gid.starts_with(&gid));
        match (found.next(), found.next()) {
            (Some(r), None) => Ok(r.clone()),
            (Some(_), Some(_)) => Err(Fault::aria2(format!(
                "GID {gid} names more than one download"
            ))),
            _ => Err(Fault::aria2(format!("GID {gid} is not found"))),
        }
    }

    fn tell(&self, p: &Params, statuses: &[&str]) -> Result<Value, Fault> {
        let offset = p.int(0, "offset")?;
        let num = p.int(1, "num")?;
        let keys = keys(p.get(2))?;
        let snap = self.snapshot()?;
        let rows: Vec<&Row> = snap
            .rows
            .iter()
            .filter(|r| statuses.contains(&r.status.as_str()))
            .collect();
        Ok(Value::Array(
            page(&rows, offset, num)
                .into_iter()
                .map(|r| status(r, &keys))
                .collect(),
        ))
    }

    fn add_uri(&self, p: &Params) -> Result<Value, Fault> {
        let Some(Value::Array(list)) = p.get(0) else {
            return Err(Fault::aria2("uris must be an array of addresses"));
        };
        if list.is_empty() || list.len() > MAX_URIS {
            return Err(Fault::aria2("uris must list 1 to 64 addresses"));
        }
        let mut uris = Vec::new();
        for u in list {
            let Value::String(u) = u else {
                return Err(Fault::aria2("uris must be an array of addresses"));
            };
            let u = u.trim();
            if u.is_empty() || u.len() > MAX_URI || u.chars().any(char::is_control) {
                return Err(Fault::aria2("an address is empty or too long"));
            }
            uris.push(u.to_owned());
        }
        // MDM downloads from the first address; the others name the same file.
        let uri = uris.swap_remove(0);
        // Bytes, not a str slice: byte 7 may fall inside a multi-byte character (the fuzzer's find).
        let magnet = uri
            .as_bytes()
            .get(..7)
            .is_some_and(|b| b.eq_ignore_ascii_case(b"magnet:"));
        if !magnet {
            match url::Url::parse(&uri) {
                Ok(u) if matches!(u.scheme(), "http" | "https" | "ftp" | "ftps") => {}
                _ => {
                    return Err(Fault::aria2(
                        "MDM downloads http, https, ftp and magnet addresses",
                    ));
                }
            }
        }
        let opts = crate::options::read_add(p.get(1)).map_err(Fault::aria2)?;
        self.add(Some(uri), None, opts)
    }

    fn add_torrent(&self, p: &Params) -> Result<Value, Fault> {
        use base64::Engine;
        let Some(Value::String(b64)) = p.get(0) else {
            return Err(Fault::aria2("the .torrent file is needed, in Base64"));
        };
        if b64.len() > MAX_TORRENT / 3 * 4 + 8 {
            return Err(Fault::aria2("the .torrent file is too large"));
        }
        let clean: String = b64.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&clean)
            .map_err(|_| Fault::aria2("the .torrent file isn't Base64"))?;
        if bytes.len() > MAX_TORRENT {
            return Err(Fault::aria2("the .torrent file is too large"));
        }
        // A .torrent file is a bencoded dictionary.
        if bytes.first() != Some(&b'd') {
            return Err(Fault::aria2("not a .torrent file"));
        }
        // p[1] lists web seeds: MDM downloads a torrent from its peers.
        let opts = crate::options::read_add(p.get(2)).map_err(Fault::aria2)?;
        self.add(None, Some(bytes), opts)
    }

    fn add(
        &self,
        uri: Option<String>,
        torrent: Option<Vec<u8>>,
        o: crate::options::AddOptions,
    ) -> Result<Value, Fault> {
        let taken = |g: &str| -> Result<bool, Fault> {
            Ok(self.snapshot()?.rows.iter().any(|r| r.gid == g))
        };
        let gid = match &o.gid {
            Some(g) if taken(g)? => return Err(Fault::aria2(format!("GID {g} is in use"))),
            Some(g) => g.clone(),
            None => loop {
                let g = new_gid();
                if !taken(&g)? {
                    break g;
                }
            },
        };
        let referer = match (&o.referer, &uri) {
            (Some(r), Some(u)) if r == "*" => Some(u.clone()),
            (Some(r), None) if r == "*" => None,
            (r, _) => r.clone(),
        };
        let add = Add {
            gid,
            proxy: uri.as_deref().and_then(|u| o.proxy_for(u)),
            connections: o.connections(),
            uri,
            torrent,
            dir: o.dir,
            out: o.out,
            headers: o.headers,
            referer,
            user_agent: o.user_agent,
            limit: o.limit,
            pause: o.pause,
            select: o.select,
            checksum: o.checksum,
            local: self.local,
        };
        let got = self.backend.ask(Ask::Add(Box::new(add)));
        self.changed();
        match got {
            Some(Answer::Gid(g)) => Ok(Value::String(g)),
            Some(Answer::Error(e)) => Err(Fault::aria2(e)),
            _ => Err(Fault::aria2("MDM didn't answer in time")),
        }
    }

    fn act(&self, act: Act, gids: Vec<String>) -> Result<mdm_ipc::aria2::Acted, Fault> {
        let got = self.backend.ask(Ask::Act { act, gids });
        self.changed();
        match got {
            Some(Answer::Acted(a)) => Ok(a),
            Some(Answer::Ok) => Ok(Default::default()),
            Some(Answer::Error(e)) => Err(Fault::aria2(e)),
            _ => Err(Fault::aria2("MDM didn't answer in time")),
        }
    }

    fn act_one(&self, act: Act, p: &Params) -> Result<Value, Fault> {
        let row = self.row(p)?;
        let acted = self.act(act, vec![row.gid.clone()])?;
        if let Some((_, why)) = acted.skipped.first() {
            return Err(Fault::aria2(format!("GID {}: {why}", row.gid)));
        }
        Ok(Value::String(row.gid))
    }

    fn act_all(&self, act: Act) -> Result<Value, Fault> {
        self.act(act, Vec::new())?;
        Ok(json!("OK"))
    }

    fn change(&self, gid: Option<String>, change: Change) -> Result<Value, Fault> {
        let got = self.backend.ask(Ask::Change { gid, change });
        self.changed();
        match got {
            Some(Answer::Ok) => Ok(json!("OK")),
            Some(Answer::Error(e)) => Err(Fault::aria2(e)),
            _ => Err(Fault::aria2("MDM didn't answer in time")),
        }
    }
}

/// Base64-encoded `params` from `GET /jsonrpc`: standard or URL-safe, with or without `=` padding.
fn decode_get_params(p: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
    let s = p.trim();
    STANDARD
        .decode(s)
        .or_else(|_| STANDARD_NO_PAD.decode(s))
        .or_else(|_| URL_SAFE.decode(s))
        .or_else(|_| URL_SAFE_NO_PAD.decode(s))
        .ok()
}

fn fault(code: i64, message: &str) -> Fault {
    Fault {
        code,
        message: message.to_owned(),
    }
}

/// A JSON-RPC 2.0 answer.
fn reply(id: Value, result: Result<Value, Fault>) -> Value {
    match result {
        Ok(r) => json!({ "id": id, "jsonrpc": "2.0", "result": r }),
        Err(f) => json!({
            "id": id,
            "jsonrpc": "2.0",
            "error": { "code": f.code, "message": f.message },
        }),
    }
}

/// A notification of `method` about `gid`, as a WebSocket sends it.
pub fn notification(method: &str, gid: &str) -> String {
    json!({ "jsonrpc": "2.0", "method": method, "params": [{ "gid": gid }] }).to_string()
}

/// A new GID: 64 random bits (not a secret: the std hasher's per-process keys are enough).
fn new_gid() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    loop {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(std::process::id() as u64);
        let g = format!("{:016x}", h.finish());
        if mdm_ipc::aria2::is_gid(&g) && !g.starts_with("6d646d") {
            return g;
        }
    }
}

struct Params<'a>(&'a [Value]);

impl Params<'_> {
    fn get(&self, i: usize) -> Option<&Value> {
        self.0.get(i).filter(|v| !v.is_null())
    }

    fn int(&self, i: usize, name: &str) -> Result<i64, Fault> {
        match self.get(i) {
            Some(Value::Number(n)) => n.as_i64(),
            Some(Value::String(s)) => s.trim().parse().ok(),
            _ => None,
        }
        .ok_or_else(|| Fault::aria2(format!("{name} must be a whole number")))
    }
}

/// The `keys` parameter: the status keys wanted (none: all of them).
fn keys(v: Option<&Value>) -> Result<Vec<String>, Fault> {
    match v {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) if a.len() <= 64 => a
            .iter()
            .map(|k| match k {
                Value::String(s) => Ok(s.clone()),
                _ => Err(Fault::aria2("keys must be strings")),
            })
            .collect(),
        Some(_) => Err(Fault::aria2("keys must be an array of strings")),
    }
}

/// `tellWaiting` / `tellStopped`'s page: `[offset, offset + num)`, or from the end backwards
/// for a negative offset (-1 the last).
pub fn page<T: Copy>(items: &[T], offset: i64, num: i64) -> Vec<T> {
    if num <= 0 {
        return Vec::new();
    }
    let num = usize::try_from(num).unwrap_or(usize::MAX);
    if offset >= 0 {
        let start = usize::try_from(offset).unwrap_or(usize::MAX);
        items.iter().skip(start).take(num).copied().collect()
    } else {
        let back = usize::try_from(offset.unsigned_abs()).unwrap_or(usize::MAX);
        if back > items.len() {
            return Vec::new();
        }
        let last = items.len() - back;
        items[..=last].iter().rev().take(num).copied().collect()
    }
}

/// aria2's piece length for its `numPieces` (MDM has segments, not pieces).
const PIECE: u64 = 1 << 20;

/// `aria2.getFiles`' list.
fn files(r: &Row) -> Value {
    let uris = uris(r);
    match &r.torrent {
        Some(t) if t.metadata => json!([{
            "index": "1",
            "path": format!("[METADATA]{}", t.name),
            "length": "0",
            "completedLength": "0",
            "selected": "true",
            "uris": [],
        }]),
        Some(t) if !t.files.is_empty() => {
            let chosen: u64 = t.files.iter().filter(|f| f.2).map(|f| f.1).sum();
            Value::Array(
                t.files
                    .iter()
                    .enumerate()
                    .map(|(i, (path, len, selected))| {
                        // MDM counts a torrent's bytes, not each file's: each chosen file's
                        // share of them.
                        let done = if !selected || chosen == 0 {
                            0
                        } else if r.status == "complete" {
                            *len
                        } else {
                            (u128::from(r.done) * u128::from(*len) / u128::from(chosen)) as u64
                        };
                        json!({
                            "index": (i + 1).to_string(),
                            "path": path,
                            "length": len.to_string(),
                            "completedLength": done.min(*len).to_string(),
                            "selected": selected.to_string(),
                            "uris": [],
                        })
                    })
                    .collect(),
            )
        }
        _ => json!([{
            "index": "1",
            "path": r.path,
            "length": r.total.to_string(),
            "completedLength": r.done.to_string(),
            "selected": "true",
            "uris": if r.torrent.is_some() { json!([]) } else { uris },
        }]),
    }
}

fn uris(r: &Row) -> Value {
    if r.torrent.is_some() {
        return json!([]);
    }
    json!([{ "uri": r.uri, "status": "used" }])
}

/// The status struct of `aria2.tellStatus`, only `keys` when some are named.
pub fn status(r: &Row, keys: &[String]) -> Value {
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| {
        if keys.is_empty() || keys.iter().any(|w| w == k) {
            m.insert(k.to_owned(), v);
        }
    };
    let s = |n: u64| Value::String(n.to_string());
    put("gid", Value::String(r.gid.clone()));
    put("status", Value::String(r.status.clone()));
    put("totalLength", s(r.total));
    put("completedLength", s(r.done));
    put("uploadLength", s(r.uploaded));
    put("downloadSpeed", s(r.speed));
    put("uploadSpeed", s(r.up_speed));
    put("connections", s(u64::from(r.connections)));
    put("dir", Value::String(r.dir.clone()));
    put("pieceLength", s(PIECE));
    put("numPieces", s(r.total.div_ceil(PIECE)));
    match r.status.as_str() {
        "complete" => put("errorCode", Value::String("0".into())),
        "error" => {
            put("errorCode", Value::String(r.error_code.max(1).to_string()));
            put(
                "errorMessage",
                Value::String(r.error.clone().unwrap_or_default()),
            );
        }
        _ => {}
    }
    if let Some(t) = &r.torrent {
        put("infoHash", Value::String(t.hash.clone()));
        put("numSeeders", Value::String("0".into()));
        put("seeder", Value::String(t.seeder.to_string()));
        if !t.metadata {
            put(
                "bittorrent",
                json!({
                    "announceList": [],
                    "mode": if t.files.len() > 1 { "multi" } else { "single" },
                    "info": { "name": t.name },
                }),
            );
        }
    }
    put("files", files(r));
    Value::Object(m)
}

/// `aria2.getOption`'s struct for one download: what it was set to. Never its headers (they
/// may carry cookies) nor a proxy's login.
fn row_options(r: &Row) -> Value {
    let name = std::path::Path::new(&r.path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| r.name.clone());
    json!({
        "dir": r.dir,
        "out": name,
        "split": r.connections_set.to_string(),
        "max-connection-per-server": r.connections_set.to_string(),
        "max-download-limit": r.limit.unwrap_or(0).to_string(),
        "pause": (r.status == "paused").to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_ipc::aria2::{Acted, Global, TorrentRow};
    use std::sync::Mutex;

    /// The app, played: a list of rows, and every question it was asked.
    #[derive(Default)]
    struct App {
        rows: Mutex<Vec<Row>>,
        asked: Mutex<Vec<Ask>>,
    }

    impl Backend for App {
        fn ask(&self, ask: Ask) -> Option<Answer> {
            self.asked.lock().unwrap().push(ask.clone());
            let mut rows = self.rows.lock().unwrap();
            Some(match ask {
                Ask::List => Answer::Snapshot(Snapshot {
                    rows: rows.clone(),
                    global: Global {
                        speed: 10,
                        dir: "/dl".into(),
                        max_concurrent: 4,
                        connections: 8,
                        max_connections: 32,
                        version: "0.6.0".into(),
                        ..Default::default()
                    },
                }),
                Ask::Add(a) => {
                    let n = rows.len() as u64 + 1;
                    rows.push(Row {
                        gid: a.gid.clone(),
                        id: Some(n),
                        status: if a.pause { "paused" } else { "active" }.into(),
                        uri: a.uri.clone().unwrap_or_default(),
                        ..Default::default()
                    });
                    Answer::Gid(a.gid)
                }
                Ask::Act { act, gids } => {
                    let mut acted = Acted::default();
                    for g in gids {
                        match rows.iter_mut().find(|r| r.gid == g) {
                            Some(r) if act == Act::Pause && r.status != "active" => {
                                acted.skipped.push((g, "not running".into()));
                            }
                            Some(r) => {
                                r.status = match act {
                                    Act::Pause => "paused",
                                    Act::Remove => "removed",
                                    _ => "active",
                                }
                                .into();
                                acted.done.push(g);
                            }
                            None => acted.skipped.push((g, "gone".into())),
                        }
                    }
                    Answer::Acted(acted)
                }
                Ask::Change { .. } => Answer::Ok,
            })
        }
    }

    fn row(gid: &str, status: &str) -> Row {
        Row {
            gid: gid.into(),
            id: Some(1),
            status: status.into(),
            uri: "https://a.example/f.bin".into(),
            dir: "/dl".into(),
            path: "/dl/f.bin".into(),
            name: "f.bin".into(),
            total: 3 << 20,
            done: 1 << 20,
            speed: 100,
            connections: 4,
            connections_set: 8,
            ..Default::default()
        }
    }

    const SECRET: &str = "s3cret-s3cret";
    fn info() -> Info {
        Info {
            port: 6800,
            ..Default::default()
        }
    }

    fn rpc(app: &App, body: &str) -> Value {
        let auth = Auth::new(SECRET, false);
        let info = info();
        let c = Calls::new(app, &auth, &info, true);
        serde_json::from_str(&c.handle(body.as_bytes())).unwrap()
    }

    fn call(app: &App, method: &str, params: Value) -> Value {
        let mut p = vec![json!(format!("token:{SECRET}"))];
        if let Value::Array(a) = params {
            p.extend(a);
        }
        rpc(
            app,
            &json!({"jsonrpc": "2.0", "id": "q", "method": method, "params": p}).to_string(),
        )
    }

    #[test]
    fn every_call_needs_the_secret_but_the_lists() {
        let app = App::default();
        for params in [json!([]), json!(["token:wrong"]), json!(["s3cret-s3cret"])] {
            let r = rpc(
                &app,
                &json!({"jsonrpc":"2.0","id":1,"method":"aria2.getGlobalStat","params":params})
                    .to_string(),
            );
            assert_eq!(r["error"]["message"], "Unauthorized", "{params}");
            assert_eq!(r["error"]["code"], 1);
            assert_eq!(r["id"], 1);
        }
        // Nothing was asked of the app without the secret.
        assert!(app.asked.lock().unwrap().is_empty());
        let r = rpc(
            &app,
            r#"{"jsonrpc":"2.0","id":2,"method":"system.listMethods"}"#,
        );
        assert!(
            r["result"]
                .as_array()
                .unwrap()
                .contains(&json!("aria2.addUri"))
        );
        let r = rpc(
            &app,
            r#"{"jsonrpc":"2.0","id":2,"method":"system.listNotifications","params":["token:x"]}"#,
        );
        assert_eq!(r["result"][0], "aria2.onDownloadStart");
        // A paced caller's secret isn't read, even the right one.
        let auth = Auth::new(SECRET, true);
        let info = info();
        let c = Calls::new(&app, &auth, &info, true);
        let r: Value = serde_json::from_str(
            &c.handle(
                json!({"id":1,"method":"aria2.getVersion","params":[format!("token:{SECRET}")]})
                    .to_string()
                    .as_bytes(),
            ),
        )
        .unwrap();
        assert_eq!(r["error"]["message"], "Unauthorized");
        assert!(auth.wrong.get());
    }

    #[test]
    fn bad_requests_get_json_rpc_errors() {
        let app = App::default();
        assert_eq!(rpc(&app, "{not json")["error"]["code"], PARSE_ERROR);
        assert_eq!(rpc(&app, "[]")["error"]["code"], INVALID_REQUEST);
        assert_eq!(rpc(&app, "42")["error"]["code"], INVALID_REQUEST);
        assert_eq!(rpc(&app, r#"{"id":1}"#)["error"]["code"], INVALID_REQUEST);
        assert_eq!(
            rpc(&app, r#"{"id":1,"method":"aria2.shutdown","params":[]}"#)["error"]["code"],
            NO_METHOD
        );
        assert_eq!(
            rpc(&app, r#"{"id":{"x":1},"method":"aria2.getVersion"}"#)["error"]["code"],
            INVALID_REQUEST
        );
        let many = format!("[{}]", vec!["{}"; MAX_CALLS + 1].join(","));
        assert_eq!(rpc(&app, &many)["error"]["code"], INVALID_REQUEST);
        // Deep nesting is refused before it is read, not a crash.
        let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
        assert_eq!(rpc(&app, &deep)["error"]["code"], INVALID_REQUEST);
    }

    #[test]
    fn add_uri_with_a_multibyte_character_near_the_start_is_refused_not_a_panic() {
        // The fuzzer's find: byte 7 inside "€" made the magnet check slice mid-character.
        let app = App::default();
        for uri in [
            "ab\u{20ac}\u{20ac}x",
            "magnet\u{20ac}",
            "\u{20ac}\u{20ac}\u{20ac}",
        ] {
            let r = call(&app, "aria2.addUri", json!([[uri]]));
            assert!(r["error"].is_object(), "{uri}: {r}");
        }
        // A real magnet in any case still passes the check.
        let r = call(
            &app,
            "aria2.addUri",
            json!([["MAGNET:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"]]),
        );
        assert!(r["result"].is_string(), "{r}");
    }

    #[test]
    fn add_uri_hands_its_options_to_the_app() {
        let app = App::default();
        let r = call(
            &app,
            "aria2.addUri",
            json!([["https://a.example/f.bin", "https://mirror.example/f.bin"], {
                "out": "g.bin",
                "header": "Cookie: k=v",
                "referer": "*",
                "split": "4",
                "pause": "true",
            }]),
        );
        let gid = r["result"].as_str().unwrap().to_owned();
        assert!(mdm_ipc::aria2::is_gid(&gid), "{r}");
        let asked = app.asked.lock().unwrap();
        let Some(Ask::Add(a)) = asked.iter().find(|a| matches!(a, Ask::Add(_))) else {
            panic!("no add: {asked:?}");
        };
        assert_eq!(a.uri.as_deref(), Some("https://a.example/f.bin"));
        assert_eq!(a.out.as_deref(), Some("g.bin"));
        assert_eq!(a.referer.as_deref(), Some("https://a.example/f.bin"));
        assert_eq!(a.headers, vec![("Cookie".into(), "k=v".into())]);
        assert_eq!(a.connections, Some(4));
        assert!(a.pause && a.local);
        drop(asked);
        for bad in [
            json!([[]]),
            json!([["file:///etc/passwd"]]),
            json!([["sftp://a.example/x"]]),
            json!(["https://a.example/not-in-an-array"]),
            json!([["https://a.example/"], {"bad-option": "1"}]),
        ] {
            assert_eq!(
                call(&app, "aria2.addUri", bad.clone())["error"]["code"],
                1,
                "{bad}"
            );
        }
        // A GID in use can't be given again.
        let r = call(
            &app,
            "aria2.addUri",
            json!([["https://a.example/"], {"gid": gid}]),
        );
        assert!(r["error"]["message"].as_str().unwrap().contains("in use"));
        // A magnet link.
        let r = call(
            &app,
            "aria2.addUri",
            json!([["magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"]]),
        );
        assert!(r["result"].is_string(), "{r}");
    }

    #[test]
    fn add_torrent_takes_base64() {
        use base64::Engine;
        let app = App::default();
        let t = base64::engine::general_purpose::STANDARD.encode(b"d4:infod4:name1:aee");
        let r = call(
            &app,
            "aria2.addTorrent",
            json!([t, [], {"select-file": "2"}]),
        );
        assert!(r["result"].is_string(), "{r}");
        let asked = app.asked.lock().unwrap();
        let Some(Ask::Add(a)) = asked.iter().find(|a| matches!(a, Ask::Add(_))) else {
            panic!("no add");
        };
        assert_eq!(a.select, Some(vec![1]));
        assert!(a.torrent.as_ref().unwrap().starts_with(b"d4:info"));
        drop(asked);
        let not = base64::engine::general_purpose::STANDARD.encode(b"<html>");
        assert_eq!(
            call(&app, "aria2.addTorrent", json!([not]))["error"]["code"],
            1
        );
        assert_eq!(
            call(&app, "aria2.addTorrent", json!(["%%%"]))["error"]["code"],
            1
        );
    }

    #[test]
    fn status_and_lists_follow_the_rows() {
        let app = App::default();
        *app.rows.lock().unwrap() = vec![
            row("1000000000000001", "active"),
            row("1000000000000002", "waiting"),
            row("1000000000000003", "paused"),
            row("1000000000000004", "complete"),
            Row {
                error: Some("not found".into()),
                error_code: 3,
                ..row("2000000000000005", "error")
            },
        ];
        let s = call(&app, "aria2.tellStatus", json!(["1000000000000001"]))["result"].clone();
        assert_eq!(s["status"], "active");
        assert_eq!(s["totalLength"], (3u64 << 20).to_string());
        assert_eq!(s["files"][0]["uris"][0]["uri"], "https://a.example/f.bin");
        assert_eq!(s["numPieces"], "3");
        // Only the keys asked; a unique GID prefix names its download.
        let s = call(
            &app,
            "aria2.tellStatus",
            json!(["2", ["gid", "errorCode", "nope"]]),
        )["result"]
            .clone();
        assert_eq!(s, json!({"gid": "2000000000000005", "errorCode": "3"}));
        assert_eq!(
            call(&app, "aria2.tellStatus", json!(["1"]))["error"]["code"],
            1
        );
        assert_eq!(
            call(&app, "aria2.tellStatus", json!(["ffff"]))["error"]["code"],
            1
        );
        assert_eq!(
            call(&app, "aria2.tellActive", json!([["gid"]]))["result"],
            json!([{"gid": "1000000000000001"}])
        );
        let w = call(&app, "aria2.tellWaiting", json!([0, 10, ["gid"]]))["result"].clone();
        assert_eq!(w.as_array().unwrap().len(), 2);
        let w = call(&app, "aria2.tellWaiting", json!([-1, 10, ["gid"]]))["result"].clone();
        assert_eq!(w[0]["gid"], "1000000000000003");
        let st = call(&app, "aria2.tellStopped", json!([0, 1000]))["result"].clone();
        assert_eq!(st.as_array().unwrap().len(), 2);
        assert_eq!(st[1]["errorMessage"], "not found");
        let g = call(&app, "aria2.getGlobalStat", json!([]))["result"].clone();
        assert_eq!(
            g,
            json!({"downloadSpeed": "10", "uploadSpeed": "0", "numActive": "1",
                   "numWaiting": "2", "numStopped": "2", "numStoppedTotal": "2"})
        );
        let o = call(&app, "aria2.getOption", json!(["1000000000000001"]))["result"].clone();
        assert_eq!(o["out"], "f.bin");
        assert!(o.get("header").is_none());
        let v = call(&app, "aria2.getVersion", json!([]))["result"].clone();
        assert_eq!(v["version"], ARIA2_VERSION);
        assert!(
            v["enabledFeatures"]
                .to_string()
                .contains("Mister Download Manager")
        );
    }

    #[test]
    fn torrents_show_their_files() {
        let r = Row {
            torrent: Some(TorrentRow {
                hash: "ab".repeat(20),
                name: "Album".into(),
                files: vec![
                    ("/dl/Album/1.flac".into(), 300, true),
                    ("/dl/Album/2.flac".into(), 100, false),
                ],
                ..Default::default()
            }),
            total: 300,
            done: 150,
            ..row("3000000000000001", "active")
        };
        let s = status(&r, &[]);
        assert_eq!(s["bittorrent"]["info"]["name"], "Album");
        assert_eq!(s["bittorrent"]["mode"], "multi");
        assert_eq!(s["files"][0]["completedLength"], "150");
        assert_eq!(s["files"][1]["selected"], "false");
        assert_eq!(s["files"][1]["completedLength"], "0");
        assert_eq!(s["infoHash"], "ab".repeat(20));
    }

    #[test]
    fn actions_answer_as_aria2() {
        let app = App::default();
        *app.rows.lock().unwrap() = vec![
            row("1000000000000001", "active"),
            row("1000000000000002", "waiting"),
        ];
        assert_eq!(
            call(&app, "aria2.pause", json!(["1000000000000001"]))["result"],
            "1000000000000001"
        );
        assert_eq!(
            call(&app, "aria2.pause", json!(["1000000000000002"]))["error"]["code"],
            1
        );
        assert_eq!(
            call(&app, "aria2.unpause", json!(["1000000000000001"]))["result"],
            "1000000000000001"
        );
        assert_eq!(
            call(&app, "aria2.forceRemove", json!(["1000000000000001"]))["result"],
            "1000000000000001"
        );
        assert_eq!(call(&app, "aria2.pauseAll", json!([]))["result"], "OK");
        assert_eq!(
            call(&app, "aria2.purgeDownloadResult", json!([]))["result"],
            "OK"
        );
        // Only a stopped one's result can go.
        assert_eq!(
            call(
                &app,
                "aria2.removeDownloadResult",
                json!(["1000000000000002"])
            )["error"]["code"],
            1
        );
        assert_eq!(
            call(
                &app,
                "aria2.removeDownloadResult",
                json!(["1000000000000001"])
            )["result"],
            "OK"
        );
        assert_eq!(
            call(
                &app,
                "aria2.changeGlobalOption",
                json!([{"max-overall-download-limit": "1M"}])
            )["result"],
            "OK"
        );
        assert_eq!(
            call(
                &app,
                "aria2.changeOption",
                json!(["1000000000000002", {"pause": "true"}])
            )["error"]["code"],
            1
        );
    }

    #[test]
    fn batches_and_multicalls() {
        let app = App::default();
        let tok = format!("token:{SECRET}");
        let r = rpc(
            &app,
            &json!([
                {"jsonrpc":"2.0","id":"a","method":"aria2.getVersion","params":[tok]},
                {"jsonrpc":"2.0","id":"b","method":"aria2.getVersion","params":["token:no"]},
            ])
            .to_string(),
        );
        assert_eq!(r[0]["id"], "a");
        assert!(r[0]["result"].is_object());
        assert_eq!(r[1]["error"]["message"], "Unauthorized");
        let r = call(&app, "system.multicall", json!([]));
        // The token goes inside each call, not before the list: here it was taken as the
        // list itself, so the list is missing.
        assert_eq!(r["error"]["code"], 1);
        let r = rpc(
            &app,
            &json!({"jsonrpc":"2.0","id":"m","method":"system.multicall","params":[[
                {"methodName":"aria2.getGlobalStat","params":[tok]},
                {"methodName":"aria2.tellActive","params":["token:wrong"]},
                {"methodName":"system.multicall","params":[[]]},
            ]]})
            .to_string(),
        );
        assert!(r["result"][0][0]["numActive"].is_string(), "{r}");
        assert_eq!(r["result"][1]["message"], "Unauthorized");
        assert_eq!(r["result"][2]["code"], 1);
    }

    #[test]
    fn get_requests_carry_base64_params() {
        use base64::Engine;
        let app = App::default();
        let auth = Auth::new(SECRET, false);
        let info = info();
        let c = Calls::new(&app, &auth, &info, true);
        let p = base64::engine::general_purpose::STANDARD
            .encode(json!([format!("token:{SECRET}")]).to_string());
        let r: Value =
            serde_json::from_str(&c.handle_get(Some("aria2.getVersion"), Some("foo"), Some(&p)))
                .unwrap();
        assert_eq!(r["id"], "foo");
        assert!(r["result"]["version"].is_string());
        let r: Value = serde_json::from_str(&c.handle_get(None, None, Some("!!"))).unwrap();
        assert_eq!(r["error"]["code"], PARSE_ERROR);
    }

    #[test]
    fn get_requests_accept_unpadded_and_url_safe_base64() {
        use base64::Engine;
        use base64::engine::general_purpose::{
            STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD,
        };
        let app = App::default();
        let auth = Auth::new(SECRET, false);
        let info = info();
        let c = Calls::new(&app, &auth, &info, true);
        // 23 bytes: padded forms end in '=', unpadded omit it.
        let version_params = json!([format!("token:{SECRET}")]).to_string();
        for encoded in [
            STANDARD.encode(&version_params),
            STANDARD_NO_PAD.encode(&version_params),
            URL_SAFE.encode(&version_params),
            URL_SAFE_NO_PAD.encode(&version_params),
        ] {
            let r: Value = serde_json::from_str(&c.handle_get(
                Some("aria2.getVersion"),
                Some("u"),
                Some(&encoded),
            ))
            .unwrap();
            assert_eq!(r["id"], "u", "{encoded}: {r}");
            assert!(r["result"]["version"].is_string(), "{encoded}: {r}");
        }
        // Payload whose standard encoding carries '+' and '/' and URL-safe carries '-' and '_'.
        let batch = json!([
            {"jsonrpc":"2.0","id":">>>???","method":"aria2.getVersion","params":[format!("token:{SECRET}")]}
        ])
        .to_string();
        let std_nopad = STANDARD_NO_PAD.encode(&batch);
        let url_nopad = URL_SAFE_NO_PAD.encode(&batch);
        assert!(std_nopad.contains('+') || std_nopad.contains('/'));
        assert!(url_nopad.contains('-') || url_nopad.contains('_'));
        assert!(!url_nopad.ends_with('='));
        for encoded in [std_nopad, url_nopad, URL_SAFE.encode(&batch)] {
            let r: Value = serde_json::from_str(&c.handle_get(None, None, Some(&encoded))).unwrap();
            assert_eq!(r[0]["id"], ">>>???", "{encoded}: {r}");
            assert!(r[0]["result"]["version"].is_string(), "{encoded}: {r}");
        }
        // Broken padding and mixed standard/URL-safe alphabets are still refused.
        for bad in ["W10==", "YWJj=", "+-_="] {
            let r: Value =
                serde_json::from_str(&c.handle_get(Some("aria2.getVersion"), Some("b"), Some(bad)))
                    .unwrap();
            assert_eq!(r["error"]["code"], PARSE_ERROR, "{bad}: {r}");
        }
    }

    #[test]
    fn get_requests_refuse_huge_params_before_parsing() {
        use base64::Engine;
        use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
        let app = App::default();
        let auth = Auth::new(SECRET, false);
        let info = info();
        let c = Calls::new(&app, &auth, &info, true);
        // Deep nesting is refused before serde_json reads it (both just over MAX_DEPTH and huge).
        for depth in [MAX_DEPTH + 1, 10_000] {
            let deep = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
            let p = STANDARD.encode(&deep);
            let r: Value =
                serde_json::from_str(&c.handle_get(Some("aria2.getVersion"), Some("d"), Some(&p)))
                    .unwrap();
            assert_eq!(r["error"]["code"], INVALID_REQUEST, "depth {depth}: {r}");
            assert_eq!(r["error"]["message"], "too deep", "depth {depth}: {r}");
        }
        // Too many JSON values inside params.
        let many = format!("[[{}]]", vec!["0"; MAX_VALUES + 2].join(","));
        let p = URL_SAFE_NO_PAD.encode(&many);
        let r: Value =
            serde_json::from_str(&c.handle_get(Some("aria2.getVersion"), Some("v"), Some(&p)))
                .unwrap();
        assert_eq!(r["error"]["code"], INVALID_REQUEST, "{r}");
        assert_eq!(r["error"]["message"], "too many values", "{r}");
        // Oversized GET batch.
        let batch = format!("[{}]", vec!["{}"; MAX_CALLS + 1].join(","));
        let p = STANDARD.encode(&batch);
        let r: Value = serde_json::from_str(&c.handle_get(None, None, Some(&p))).unwrap();
        assert_eq!(r["error"]["code"], INVALID_REQUEST, "{r}");
        assert_eq!(r["error"]["message"], "too many calls", "{r}");
        assert!(app.asked.lock().unwrap().is_empty());
        assert!(!auth.wrong.get());
        // A valid MAX_CALLS multicall over GET still passes (nested inside one top-level param).
        let call = json!({"methodName":"aria2.getVersion","params":[format!("token:{SECRET}")]});
        let multi = json!([vec![call; MAX_CALLS]]).to_string();
        let p = URL_SAFE_NO_PAD.encode(&multi);
        let r: Value =
            serde_json::from_str(&c.handle_get(Some("system.multicall"), Some("m"), Some(&p)))
                .unwrap();
        assert_eq!(r["result"].as_array().unwrap().len(), MAX_CALLS, "{r}");
    }

    #[test]
    fn one_wrong_secret_ends_the_requests_guesses() {
        let app = App::default();
        let auth = Auth::new(SECRET, false);
        let info = info();
        let c = Calls::new(&app, &auth, &info, true);
        let tok = format!("token:{SECRET}");
        let r: Value = serde_json::from_str(
            &c.handle(
                json!({"jsonrpc":"2.0","id":"m","method":"system.multicall","params":[[
                    {"methodName":"aria2.getVersion","params":["token:guess-1"]},
                    {"methodName":"aria2.getVersion","params":[tok]},
                ]]})
                .to_string()
                .as_bytes(),
            ),
        )
        .unwrap();
        // The right secret after a wrong one isn't read.
        assert_eq!(r["result"][1]["message"], "Unauthorized", "{r}");
        assert!(auth.wrong.get() && !auth.right_seen());
        // In a batch too.
        let auth = Auth::new(SECRET, false);
        let c = Calls::new(&app, &auth, &info, true);
        let r: Value = serde_json::from_str(&c.handle(
            json!([
                {"jsonrpc":"2.0","id":1,"method":"aria2.getVersion","params":["token:guess-2"]},
                {"jsonrpc":"2.0","id":2,"method":"aria2.getVersion","params":[format!("token:{SECRET}")]},
            ])
            .to_string()
            .as_bytes(),
        ))
        .unwrap();
        assert_eq!(r[1]["error"]["message"], "Unauthorized");
        // The right one first: taken, and seen.
        let auth = Auth::new(SECRET, false);
        let c = Calls::new(&app, &auth, &info, true);
        c.handle(
            json!({"jsonrpc":"2.0","id":1,"method":"aria2.getVersion","params":[format!("token:{SECRET}")]})
                .to_string()
                .as_bytes(),
        );
        assert!(auth.right_seen() && !auth.wrong.get());
    }

    #[test]
    fn huge_requests_are_refused_before_they_are_parsed() {
        assert_eq!(too_big(br#"{"a":[1,2,3],"b":"x,[{"}"#), None);
        // A batch of more calls than are taken.
        let batch = format!("[{}]", vec!["{}"; MAX_CALLS + 1].join(","));
        assert_eq!(too_big(batch.as_bytes()), Some("too many calls"));
        // Commas inside strings don't count.
        let quoted = format!("[\"{}\"]", ",".repeat(MAX_VALUES * 2));
        assert_eq!(too_big(quoted.as_bytes()), None);
        // Too many values, inside one call.
        let many = format!("{{\"params\":[{}]}}", vec!["0"; MAX_VALUES + 2].join(","));
        assert_eq!(too_big(many.as_bytes()), Some("too many values"));
        let deep = format!("{}{}", "[".repeat(MAX_DEPTH + 1), "]".repeat(MAX_DEPTH + 1));
        assert_eq!(too_big(deep.as_bytes()), Some("too deep"));
        let app = App::default();
        let auth = Auth::new(SECRET, false);
        let info = info();
        let c = Calls::new(&app, &auth, &info, true);
        let r: Value = serde_json::from_str(&c.handle(many.as_bytes())).unwrap();
        assert_eq!(r["error"]["code"], INVALID_REQUEST);
    }

    #[test]
    fn pages_count_from_either_end() {
        let v = [1, 2, 3];
        assert_eq!(page(&v, 0, 1), vec![1]);
        assert_eq!(page(&v, 1, 2), vec![2, 3]);
        assert_eq!(page(&v, -1, 2), vec![3, 2]);
        assert_eq!(page(&v, -3, 10), vec![1]);
        assert_eq!(page(&v, -4, 10), Vec::<i32>::new());
        assert_eq!(page(&v, 5, 10), Vec::<i32>::new());
        assert_eq!(page(&v, 0, 0), Vec::<i32>::new());
        assert_eq!(page(&v, i64::MIN, i64::MAX), Vec::<i32>::new());
    }
}
