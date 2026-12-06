//! aria2's options as its RPC methods take them (a struct of option names and values, each a
//! string; `header` may be an array), read into what MDM does with them. The names are aria2's
//! documented ones (its manual's "Input File" list, and the global options
//! `aria2.changeGlobalOption` lists); a name aria2 wouldn't take there is refused, one it takes
//! that MDM has no use for is accepted and ignored. No option runs anything: aria2's
//! `on-download-*` commands are never run (accepted and ignored).

use std::path::PathBuf;

use serde_json::{Map, Value};

/// A download's options (aria2's manual, "Input File").
pub const INPUT: &[&str] = &[
    "all-proxy",
    "all-proxy-passwd",
    "all-proxy-user",
    "allow-overwrite",
    "allow-piece-length-change",
    "always-resume",
    "async-dns",
    "auto-file-renaming",
    "bt-enable-hook-after-hash-check",
    "bt-enable-lpd",
    "bt-exclude-tracker",
    "bt-external-ip",
    "bt-force-encryption",
    "bt-hash-check-seed",
    "bt-load-saved-metadata",
    "bt-max-peers",
    "bt-metadata-only",
    "bt-min-crypto-level",
    "bt-prioritize-piece",
    "bt-remove-unselected-file",
    "bt-request-peer-speed-limit",
    "bt-require-crypto",
    "bt-save-metadata",
    "bt-seed-unverified",
    "bt-stop-timeout",
    "bt-tracker",
    "bt-tracker-connect-timeout",
    "bt-tracker-interval",
    "bt-tracker-timeout",
    "check-integrity",
    "checksum",
    "conditional-get",
    "connect-timeout",
    "content-disposition-default-utf8",
    "continue",
    "dir",
    "dry-run",
    "enable-http-keep-alive",
    "enable-http-pipelining",
    "enable-mmap",
    "enable-peer-exchange",
    "file-allocation",
    "follow-metalink",
    "follow-torrent",
    "force-save",
    "ftp-passwd",
    "ftp-pasv",
    "ftp-proxy",
    "ftp-proxy-passwd",
    "ftp-proxy-user",
    "ftp-reuse-connection",
    "ftp-type",
    "ftp-user",
    "gid",
    "hash-check-only",
    "header",
    "http-accept-gzip",
    "http-auth-challenge",
    "http-no-cache",
    "http-passwd",
    "http-proxy",
    "http-proxy-passwd",
    "http-proxy-user",
    "http-user",
    "https-proxy",
    "https-proxy-passwd",
    "https-proxy-user",
    "index-out",
    "lowest-speed-limit",
    "max-connection-per-server",
    "max-download-limit",
    "max-file-not-found",
    "max-mmap-limit",
    "max-resume-failure-tries",
    "max-tries",
    "max-upload-limit",
    "metalink-base-uri",
    "metalink-enable-unique-protocol",
    "metalink-language",
    "metalink-location",
    "metalink-os",
    "metalink-preferred-protocol",
    "metalink-version",
    "min-split-size",
    "no-file-allocation-limit",
    "no-netrc",
    "no-proxy",
    "out",
    "parameterized-uri",
    "pause",
    "pause-metadata",
    "piece-length",
    "proxy-method",
    "realtime-chunk-checksum",
    "referer",
    "remote-time",
    "remove-control-file",
    "retry-wait",
    "reuse-uri",
    "rpc-save-upload-metadata",
    "seed-ratio",
    "seed-time",
    "select-file",
    "split",
    "ssh-host-key-md",
    "stream-piece-selector",
    "timeout",
    "uri-selector",
    "use-head",
    "user-agent",
];

/// The global options `aria2.changeGlobalOption` takes besides [`INPUT`]'s.
pub const GLOBAL: &[&str] = &[
    "bt-max-open-files",
    "download-result",
    "keep-unfinished-download-result",
    "log",
    "log-level",
    "max-concurrent-downloads",
    "max-download-result",
    "max-overall-download-limit",
    "max-overall-upload-limit",
    "optimize-concurrent-downloads",
    "save-cookies",
    "save-session",
    "server-stat-of",
];

/// [`INPUT`]'s options `aria2.changeOption` refuses.
const NOT_CHANGED: &[&str] = &[
    "dry-run",
    "metalink-base-uri",
    "parameterized-uri",
    "pause",
    "piece-length",
    "rpc-save-upload-metadata",
];

/// [`INPUT`]'s options `aria2.changeGlobalOption` refuses.
const NOT_GLOBAL: &[&str] = &["checksum", "index-out", "out", "pause", "select-file"];

/// The commands aria2 runs on a download's events: MDM never runs one (accepted, ignored).
pub const HOOKS: &[&str] = &[
    "on-bt-download-complete",
    "on-download-complete",
    "on-download-error",
    "on-download-pause",
    "on-download-start",
    "on-download-stop",
];

/// The longest header value, Referer or User-Agent taken.
pub const MAX_HEADER: usize = 16 << 10;
/// The most headers one download takes.
pub const MAX_HEADERS: usize = 64;
/// The longest folder or file name taken.
pub const MAX_PATH: usize = 4096;
/// The most files a torrent's `select-file` may name.
pub const MAX_SELECTED: usize = 100_000;
/// The most connections asked for (MDM keeps a download within its own limit).
pub const MAX_CONNECTIONS: u32 = 128;

/// Headers a program may not set: the request's own framing, which the engine writes.
const FRAMING: &[&str] = &[
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "range",
    "if-range",
    "te",
    "trailer",
    "upgrade",
    "proxy-authorization",
    "proxy-connection",
];

/// What an add's options say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddOptions {
    pub gid: Option<String>,
    pub dir: Option<PathBuf>,
    pub out: Option<String>,
    pub headers: Vec<(String, String)>,
    /// `referer`; `*` (the address itself) is kept as `*`.
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub split: Option<u32>,
    pub per_server: Option<u32>,
    pub all_proxy: Option<String>,
    pub http_proxy: Option<String>,
    pub https_proxy: Option<String>,
    pub limit: Option<u64>,
    pub pause: bool,
    pub select: Option<Vec<usize>>,
    pub checksum: Option<String>,
}

impl AddOptions {
    /// The connections asked for: `split`, at most `max-connection-per-server` (one address).
    pub fn connections(&self) -> Option<u32> {
        match (self.split, self.per_server) {
            (Some(s), Some(p)) => Some(s.min(p)),
            (s, p) => s.or(p),
        }
    }

    /// The proxy for `uri`: `https-proxy` for an https address, `http-proxy` for http, else
    /// `all-proxy`. None: MDM's own (Options → Proxy / Socks).
    pub fn proxy_for(&self, uri: &str) -> Option<String> {
        let scheme = uri.split(':').next().unwrap_or("").to_ascii_lowercase();
        let own = match scheme.as_str() {
            "https" => self.https_proxy.clone(),
            "http" => self.http_proxy.clone(),
            _ => None,
        };
        own.or_else(|| self.all_proxy.clone())
    }
}

/// An option's value as a string (aria2 takes strings; numbers and true/false are taken too).
fn text(name: &str, v: &Value) -> Result<String, String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        _ => Err(format!("{name}: the value must be a string")),
    }
}

/// One line of text: no control character, at most `max` bytes.
fn line(name: &str, s: &str, max: usize) -> Result<String, String> {
    let s = s.trim();
    if s.len() > max || s.chars().any(char::is_control) {
        return Err(format!("{name}: the value is too long or not one line"));
    }
    Ok(s.to_owned())
}

/// `true` or `false`.
fn flag(name: &str, s: &str) -> Result<bool, String> {
    match s.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("{name}: true or false")),
    }
}

/// A whole number from 1 to `max`.
fn count(name: &str, s: &str, max: u32) -> Result<u32, String> {
    s.trim()
        .parse::<u32>()
        .ok()
        .filter(|n| (1..=max).contains(n))
        .ok_or_else(|| format!("{name}: a number from 1 to {max}"))
}

/// A size or speed as aria2 writes one: bytes, or with `K` (1024) or `M` (1024K) after it.
pub fn size(name: &str, s: &str) -> Result<u64, String> {
    let s = s.trim();
    let (digits, unit) = match s.char_indices().last() {
        Some((at, c)) if c.eq_ignore_ascii_case(&'k') => (&s[..at], 1u64 << 10),
        Some((at, c)) if c.eq_ignore_ascii_case(&'m') => (&s[..at], 1u64 << 20),
        _ => (s, 1),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{name}: a size, as 0, 500K or 2M"));
    }
    digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(unit))
        .ok_or_else(|| format!("{name}: too large"))
}

/// A proxy's address as aria2 takes it (`[http://][user:password@]host[:port]`): "" none.
fn proxy(name: &str, s: &str) -> Result<Option<String>, String> {
    let s = line(name, s, 2048)?;
    if s.is_empty() {
        return Ok(None);
    }
    let full = if s.contains("://") {
        s
    } else {
        format!("http://{s}")
    };
    match url::Url::parse(&full) {
        Ok(u) if matches!(u.scheme(), "http" | "https") && u.host_str().is_some() => {
            Ok(Some(u.to_string().trim_end_matches('/').to_owned()))
        }
        _ => Err(format!("{name}: an HTTP proxy's address (host:port)")),
    }
}

/// A `Name: value` header.
fn header(s: &str) -> Result<Option<(String, String)>, String> {
    let Some((name, value)) = s.split_once(':') else {
        return Err("header: Name: value".into());
    };
    let name = name.trim();
    let token = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
    if name.is_empty() || name.len() > 256 || !name.bytes().all(token) {
        return Err("header: not a header's name".into());
    }
    let value = line("header", value, MAX_HEADER)?;
    if FRAMING.iter().any(|f| f.eq_ignore_ascii_case(name)) {
        return Ok(None);
    }
    Ok(Some((name.to_owned(), value)))
}

/// `select-file`: `1,3-5` (from 1), as indexes from 0.
pub fn selected(s: &str) -> Result<Vec<usize>, String> {
    let bad = || "select-file: file numbers, as 1,3-5".to_owned();
    let mut out = Vec::new();
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let a: usize = a.trim().parse().map_err(|_| bad())?;
        let b: usize = b.trim().parse().map_err(|_| bad())?;
        if a == 0 || b < a {
            return Err(bad());
        }
        if b - a >= MAX_SELECTED || out.len() + (b - a) >= MAX_SELECTED {
            return Err("select-file: too many files".into());
        }
        out.extend((a..=b).map(|n| n - 1));
    }
    if out.is_empty() {
        return Err(bad());
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

/// aria2's `checksum` (`sha-256=…`) as MDM's (`sha256:…`).
fn checksum(s: &str) -> Result<String, String> {
    let bad = || "checksum: TYPE=DIGEST (md5, sha-1, sha-256 or sha-512)".to_owned();
    let (kind, digest) = s.trim().split_once('=').ok_or_else(bad)?;
    let kind = match kind.trim().to_ascii_lowercase().as_str() {
        "md5" => "md5",
        "sha-1" | "sha1" => "sha1",
        "sha-256" | "sha256" => "sha256",
        "sha-512" | "sha512" => "sha512",
        _ => return Err(bad()),
    };
    let digest = digest.trim();
    if digest.is_empty() || digest.len() > 128 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    Ok(format!("{kind}:{}", digest.to_ascii_lowercase()))
}

/// The options of an add (`aria2.addUri`, `aria2.addTorrent`).
pub fn read_add(opts: Option<&Value>) -> Result<AddOptions, String> {
    let mut out = AddOptions::default();
    let Some(opts) = opts else {
        return Ok(out);
    };
    let Value::Object(map) = opts else {
        return Err("options must be a struct".into());
    };
    for (name, v) in map {
        if !INPUT.contains(&name.as_str()) {
            return Err(format!("{name}: not an option of a download"));
        }
        if name == "header" {
            let lines = match v {
                Value::Array(a) => a.iter().map(|v| text(name, v)).collect::<Result<_, _>>()?,
                v => vec![text(name, v)?],
            };
            for l in lines {
                if out.headers.len() >= MAX_HEADERS {
                    return Err("header: too many headers".into());
                }
                if let Some(h) = header(&l)? {
                    out.headers.push(h);
                }
            }
            continue;
        }
        let s = text(name, v)?;
        match name.as_str() {
            "gid" => {
                let g = s.trim().to_ascii_lowercase();
                if !mdm_ipc::aria2::is_gid(&g) {
                    return Err("gid: 16 hexadecimal digits".into());
                }
                // MDM's own downloads' GIDs (`gid_of`) are never given out.
                if g.starts_with(mdm_ipc::aria2::OWN_GIDS) {
                    return Err("gid: GIDs starting 6d646d are MDM's own".into());
                }
                out.gid = Some(g);
            }
            "dir" => {
                let d = line(name, &s, MAX_PATH)?;
                if !d.is_empty() {
                    let p = PathBuf::from(&d);
                    if !p.is_absolute() {
                        return Err("dir: a folder's whole path".into());
                    }
                    out.dir = Some(p);
                }
            }
            "out" => {
                let o = line(name, &s, MAX_PATH)?;
                out.out = (!o.is_empty()).then_some(o);
            }
            "referer" => {
                let r = line(name, &s, MAX_HEADER)?;
                out.referer = (!r.is_empty()).then_some(r);
            }
            "user-agent" => {
                let u = line(name, &s, MAX_HEADER)?;
                out.user_agent = (!u.is_empty()).then_some(u);
            }
            "split" => out.split = Some(count(name, &s, MAX_CONNECTIONS)?),
            "max-connection-per-server" => {
                out.per_server = Some(count(name, &s, MAX_CONNECTIONS)?);
            }
            "all-proxy" => out.all_proxy = proxy(name, &s)?,
            "http-proxy" => out.http_proxy = proxy(name, &s)?,
            "https-proxy" => out.https_proxy = proxy(name, &s)?,
            "max-download-limit" => out.limit = Some(size(name, &s)?).filter(|l| *l > 0),
            "pause" => out.pause = flag(name, &s)?,
            "select-file" => out.select = Some(selected(&s)?),
            "checksum" => out.checksum = Some(checksum(&s)?),
            // Accepted, as aria2 does, and left to MDM's own settings.
            _ => {}
        }
    }
    Ok(out)
}

/// The options of `aria2.changeOption` (`global` false) or `aria2.changeGlobalOption`.
pub fn read_change(opts: &Value, global: bool) -> Result<mdm_ipc::aria2::Change, String> {
    let Value::Object(map) = opts else {
        return Err("options must be a struct".into());
    };
    let mut out = mdm_ipc::aria2::Change::default();
    let (mut split, mut per_server) = (None, None);
    for (name, v) in map {
        let n = name.as_str();
        let known = if global {
            GLOBAL.contains(&n)
                || HOOKS.contains(&n)
                || (INPUT.contains(&n) && !NOT_GLOBAL.contains(&n))
        } else {
            INPUT.contains(&n) && !NOT_CHANGED.contains(&n)
        };
        if !known {
            return Err(format!("{name}: this option can't be changed here"));
        }
        if n == "header" {
            // A download's headers stay those it was added with.
            continue;
        }
        let s = text(name, v)?;
        match (n, global) {
            ("max-overall-download-limit", true) | ("max-download-limit", false) => {
                out.limit = Some(size(name, &s)?);
            }
            ("max-concurrent-downloads", true) => out.max_concurrent = Some(count(name, &s, 100)?),
            ("split", false) => split = Some(count(name, &s, MAX_CONNECTIONS)?),
            ("max-connection-per-server", false) => {
                per_server = Some(count(name, &s, MAX_CONNECTIONS)?);
            }
            // Accepted and ignored: aria2's own settings MDM has no use for (its log, its
            // session file), the commands it would run (never run), and what MDM's Options
            // decide (a new download's folder).
            _ => {}
        }
    }
    out.connections = match (split, per_server) {
        (Some(s), Some(p)) => Some(s.min(p)),
        (s, p) => s.or(p),
    };
    Ok(out)
}

/// The struct of `aria2.getGlobalOption`, from the app's numbers.
pub fn global(g: &mdm_ipc::aria2::Global, port: u16, network: bool, pages: bool) -> Value {
    let mut m = Map::new();
    let mut put = |k: &str, v: String| {
        m.insert(k.to_owned(), Value::String(v));
    };
    put("dir", g.dir.clone());
    put("max-concurrent-downloads", g.max_concurrent.to_string());
    put("max-overall-download-limit", g.limit.to_string());
    put("max-overall-upload-limit", "0".into());
    put("max-download-limit", "0".into());
    put("max-upload-limit", "0".into());
    put("max-connection-per-server", g.connections.to_string());
    put("split", g.connections.to_string());
    put("continue", "true".into());
    put("allow-overwrite", "false".into());
    put("auto-file-renaming", "true".into());
    put("pause", "false".into());
    put("enable-rpc", "true".into());
    put("rpc-listen-port", port.to_string());
    put("rpc-listen-all", network.to_string());
    put("rpc-allow-origin-all", pages.to_string());
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sizes_read_as_aria2_writes_them() {
        assert_eq!(size("x", "0"), Ok(0));
        assert_eq!(size("x", "500K"), Ok(500 << 10));
        assert_eq!(size("x", "2m"), Ok(2 << 20));
        assert!(size("x", "").is_err());
        assert!(size("x", "K").is_err());
        assert!(size("x", "-1").is_err());
        assert!(size("x", "1.5M").is_err());
        assert!(size("x", "99999999999999999999M").is_err());
    }

    #[test]
    fn an_add_reads_what_maps_and_accepts_the_rest() {
        let dir = if cfg!(windows) { "D:\\Files" } else { "/files" };
        let o = read_add(Some(&json!({
            "dir": dir,
            "out": "a.zip",
            "header": ["Accept-Language: ja", "Cookie: a=1", "Host: evil.example"],
            "referer": "https://page.example/",
            "user-agent": "Agent/1",
            "split": "16",
            "max-connection-per-server": 4,
            "all-proxy": "127.0.0.1:3128",
            "max-download-limit": "1M",
            "pause": "true",
            "select-file": "3-4,1",
            "checksum": "sha-256=ABCDEF",
            "seed-ratio": "0",
            "gid": "2089B05ECCA3D829",
        })))
        .unwrap();
        assert_eq!(o.dir, Some(PathBuf::from(dir)));
        assert_eq!(o.out.as_deref(), Some("a.zip"));
        // The request's own framing (Host) is the engine's to write.
        assert_eq!(
            o.headers,
            vec![
                ("Accept-Language".to_owned(), "ja".to_owned()),
                ("Cookie".to_owned(), "a=1".to_owned())
            ]
        );
        assert_eq!(o.connections(), Some(4));
        assert_eq!(
            o.proxy_for("https://a.example/").as_deref(),
            Some("http://127.0.0.1:3128")
        );
        assert_eq!(o.limit, Some(1 << 20));
        assert!(o.pause);
        assert_eq!(o.select, Some(vec![0, 2, 3]));
        assert_eq!(o.checksum.as_deref(), Some("sha256:abcdef"));
        assert_eq!(o.gid.as_deref(), Some("2089b05ecca3d829"));
    }

    #[test]
    fn an_add_refuses_what_aria2_wouldnt_take() {
        for bad in [
            json!({"no-such-option": "1"}),
            json!({"max-concurrent-downloads": "2"}),
            json!({"on-download-complete": "/bin/sh"}),
            json!({"dir": "relative/folder"}),
            json!({"split": "0"}),
            json!({"split": "1000"}),
            json!({"pause": "yes"}),
            json!({"gid": "xyz"}),
            json!({"gid": "6d646d0000000001"}),
            json!({"header": "no colon"}),
            json!({"header": "Bad Name: x"}),
            json!({"referer": "a\r\nInjected: 1"}),
            json!({"select-file": "0"}),
            json!({"select-file": "1-999999999"}),
            json!({"checksum": "crc32=1234"}),
            json!({"all-proxy": "socks5://127.0.0.1:1080"}),
            json!({"out": {"nested": 1}}),
            json!(["not", "a", "struct"]),
        ] {
            assert!(read_add(Some(&bad)).is_err(), "{bad}");
        }
        let many: Vec<String> = (0..=MAX_HEADERS).map(|i| format!("X-{i}: 1")).collect();
        assert!(read_add(Some(&json!({ "header": many }))).is_err());
    }

    #[test]
    fn changes_take_what_maps() {
        let c = read_change(
            &json!({"max-download-limit": "100K", "split": "8", "bt-max-peers": "10"}),
            false,
        )
        .unwrap();
        assert_eq!(c.limit, Some(100 << 10));
        assert_eq!(c.connections, Some(8));
        assert!(read_change(&json!({"pause": "true"}), false).is_err());
        assert!(read_change(&json!({"max-concurrent-downloads": "3"}), false).is_err());
        let g = read_change(
            &json!({
                "max-overall-download-limit": "0",
                "max-concurrent-downloads": "3",
                "log": "/etc/passwd",
                "on-download-complete": "/bin/sh -c x",
                "dir": "/somewhere",
            }),
            true,
        )
        .unwrap();
        assert_eq!(g.limit, Some(0));
        assert_eq!(g.max_concurrent, Some(3));
        assert!(read_change(&json!({"out": "x"}), true).is_err());
        assert!(read_change(&json!({"rpc-secret": "x"}), true).is_err());
    }
}
