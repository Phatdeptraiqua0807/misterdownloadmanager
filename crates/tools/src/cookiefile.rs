//! Options → Sites Logins → Cookies for video sites → From a file (#2691): the person's own
//! cookie file (a browser add-on's export: the Netscape `cookies.txt` format yt-dlp reads, or a
//! JSON list), read for the site of each look-up and download.
//!
//! The file is only ever read, never written or moved: yt-dlp writes its `--cookies` file back
//! when it ends, so it is never given the person's file. Each run gets a private copy holding the
//! cookies of its own site only ([`crate::proc::FromBrowser::args`]), removed when the run ends.
//! The file is read again for every run, so a newer export is used from the next look-up on.
//! Nothing here logs a cookie's value; the log says how many were used, and for which site.

use std::path::{Path, PathBuf};

use mdm_ipc::BrowserCookie;

/// Most bytes read from a cookie file: a browser's whole export stays far below it.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// The cookie file chosen in Options (None: not this choice).
static CHOSEN: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// Options → Sites Logins → Cookies for video sites → From a file: the file (None: another
/// choice, or no file named).
pub fn set_chosen(file: Option<PathBuf>) {
    if *CHOSEN.read().unwrap() != file {
        *CHOSEN.write().unwrap() = file;
    }
}

pub fn chosen() -> Option<PathBuf> {
    CHOSEN.read().unwrap().clone()
}

/// Why a cookie file gave nothing.
#[derive(Debug)]
pub enum FileError {
    /// It couldn't be read (gone, no permission, too big).
    Unreadable(std::io::Error),
    /// It was read and holds no cookie in a known format.
    NoCookies,
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileError::Unreadable(e) => write!(f, "can't be read: {e}"),
            FileError::NoCookies => f.write_str("holds no cookies in a known format"),
        }
    }
}

/// Every cookie of the file at `path` that hasn't expired at `now` (seconds since 1970).
pub fn read(path: &Path, now: f64) -> Result<Vec<BrowserCookie>, FileError> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(FileError::Unreadable)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(FileError::Unreadable)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(FileError::Unreadable(std::io::Error::other(
            "larger than a cookie file can be",
        )));
    }
    let text = String::from_utf8_lossy(&bytes);
    let all = parse(&text).ok_or(FileError::NoCookies)?;
    Ok(all.into_iter().filter(|c| !expired(c, now)).collect())
}

/// The cookies `text` holds: a JSON export when it starts like one, else the Netscape format.
/// None when it holds no cookie in either.
pub fn parse(text: &str) -> Option<Vec<BrowserCookie>> {
    let text = text.trim_start_matches('\u{feff}');
    let json = matches!(text.trim_start().chars().next(), Some('[' | '{'));
    let cookies = if json {
        parse_json(text)?
    } else {
        parse_netscape(text)
    };
    (!cookies.is_empty()).then_some(cookies)
}

/// The Netscape format (curl's, yt-dlp's, most "export cookies.txt" add-ons'): one cookie a line,
/// seven fields separated by tabs: domain, sent to its subdomains (TRUE, FALSE), path, HTTPS only
/// (TRUE, FALSE), expiry (seconds since 1970; 0, a session cookie), name, value. `#` starts a
/// comment, except `#HttpOnly_`, curl's mark of a cookie scripts can't read, before its domain.
/// A line that isn't a cookie is skipped.
pub fn parse_netscape(text: &str) -> Vec<BrowserCookie> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let line = match line.strip_prefix("#HttpOnly_") {
            Some(rest) => rest,
            None if line.trim_start().starts_with('#') => continue,
            None => line,
        };
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        // A cookie whose value is empty may have lost its last tab.
        let (domain, subdomains, path, secure, expires, name, value) = match fields[..] {
            [d, s, p, sec, e, n, v] => (d, s, p, sec, e, n, v),
            [d, s, p, sec, e, n] => (d, s, p, sec, e, n, ""),
            _ => continue,
        };
        let domain = domain.trim();
        let name = name.trim();
        if domain.is_empty() || name.is_empty() {
            continue;
        }
        let Ok(expires) = expires.trim().parse::<f64>() else {
            continue;
        };
        let flag = |s: &str| s.trim().eq_ignore_ascii_case("TRUE");
        // A domain starting with a dot is the site's and its subdomains', whatever the flag says.
        let host_only = !flag(subdomains) && !domain.starts_with('.');
        out.push(BrowserCookie {
            name: name.to_owned(),
            value: value.to_owned(),
            domain: domain.to_owned(),
            host_only,
            path: if path.starts_with('/') { path } else { "/" }.to_owned(),
            secure: flag(secure),
            expires: (expires > 0.0).then_some(expires),
        });
    }
    out
}

/// A JSON export: a list of cookies (or `{"cookies": [...]}`), each with `name`, `value` and
/// `domain`, and as each exporter names them: `path`, `secure`, `hostOnly` / `host_only`, the
/// expiry as `expirationDate` / `expires` / `expiry` (seconds since 1970). None when it isn't
/// JSON of that shape.
pub fn parse_json(text: &str) -> Option<Vec<BrowserCookie>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let list = match &value {
        serde_json::Value::Array(list) => list,
        serde_json::Value::Object(o) => o.get("cookies")?.as_array()?,
        _ => return None,
    };
    let text_of = |c: &serde_json::Value, key: &str| {
        c.get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let mut out = Vec::new();
    for c in list {
        let (Some(name), Some(domain)) = (text_of(c, "name"), text_of(c, "domain")) else {
            continue;
        };
        let domain = domain.trim().to_owned();
        if name.is_empty() || domain.is_empty() {
            continue;
        }
        let flag = |key: &str| c.get(key).and_then(serde_json::Value::as_bool);
        let host_only = flag("hostOnly")
            .or(flag("host_only"))
            .unwrap_or(!domain.starts_with('.'));
        let expires = ["expirationDate", "expires", "expiry"]
            .iter()
            .find_map(|k| c.get(*k).and_then(serde_json::Value::as_f64))
            .filter(|e| e.is_finite() && *e > 0.0);
        let path = text_of(c, "path").filter(|p| p.starts_with('/'));
        out.push(BrowserCookie {
            name,
            value: text_of(c, "value").unwrap_or_default(),
            domain,
            host_only,
            path: path.unwrap_or_else(|| "/".to_owned()),
            secure: flag("secure").unwrap_or(false),
            expires,
        });
    }
    Some(out)
}

/// Has `c` expired at `now`? A session cookie (no expiry) never has.
fn expired(c: &BrowserCookie, now: f64) -> bool {
    c.expires.is_some_and(|e| e <= now)
}

/// The cookies of `all` that belong to `url`'s site: its host's, its subdomains' and those of
/// the domain it is under (`.youtube.com`'s for music.youtube.com), never another site's.
pub fn for_site(all: &[BrowserCookie], url: &str) -> Vec<BrowserCookie> {
    let Some(host) = url::Url::parse(url).ok().and_then(|u| {
        u.host_str()
            .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
    }) else {
        return Vec::new();
    };
    let site = site_key(&host);
    all.iter()
        .filter(|c| {
            let domain = c.domain.trim_start_matches('.').to_ascii_lowercase();
            // A public suffix (`.co.uk`) or a bare top-level name is nobody's site.
            domain.contains(['.', ':']) && site_key(&domain) == site
        })
        .cloned()
        .collect()
}

/// The site `host` belongs to: its registrable domain (music.youtube.com's is youtube.com), and
/// an address by number (127.0.0.1, [::1]) its own alone.
fn site_key(host: &str) -> String {
    let bare = host.trim_matches(['[', ']']);
    if bare.parse::<std::net::IpAddr>().is_ok() {
        return bare.to_owned();
    }
    mdm_engine::download::registrable_domain(host).to_owned()
}

/// The cookies of the file at `path` for `url`'s site, read now; empty when it can't be read or
/// holds none for that site. Says in the log what it found, never a cookie's value.
pub fn for_url(path: &Path, url: &str) -> Vec<BrowserCookie> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    match read(path, now) {
        Ok(all) => {
            let mine = for_site(&all, url);
            let site = url::Url::parse(url)
                .ok()
                .and_then(|u| u.host_str().map(|h| site_key(&h.to_ascii_lowercase())))
                .unwrap_or_default();
            tracing::info!(
                "cookie file: {} of its {} cookies are for {site}",
                mine.len(),
                all.len()
            );
            mine
        }
        Err(e) => {
            tracing::warn!("cookie file {}: {e}", path.display());
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_800_000_000.0;

    fn netscape() -> String {
        [
            "# Netscape HTTP Cookie File",
            "# https://curl.se/docs/http-cookies.html",
            "",
            ".video.test\tTRUE\t/\tTRUE\t1900000000\tsid\tabc",
            "#HttpOnly_.video.test\tTRUE\t/\tTRUE\t0\tsecret\tdef",
            "www.video.test\tFALSE\t/watch\tFALSE\t1900000000\tlang\ten",
            ".video.test\tTRUE\t/\tFALSE\t1700000000\told\tgone",
            ".other.test\tTRUE\t/\tFALSE\t0\tsid\tnot-yours",
            "not a cookie line",
            ".video.test\tTRUE\t/\tFALSE\t0\tempty",
        ]
        .join("\r\n")
    }

    #[test]
    fn netscape_lines_comments_and_httponly() {
        let all = parse(&netscape()).unwrap();
        let names: Vec<&str> = all.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["sid", "secret", "lang", "old", "sid", "empty"]);
        let secret = &all[1];
        assert_eq!(
            secret.domain, ".video.test",
            "the HttpOnly mark is not the domain"
        );
        assert!(!secret.host_only && secret.secure && secret.expires.is_none());
        let lang = &all[2];
        assert!(lang.host_only);
        assert_eq!(lang.path, "/watch");
        assert_eq!(
            all[5].value, "",
            "a value-less cookie that lost its last tab"
        );
    }

    #[test]
    fn expired_lines_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cookies.txt");
        std::fs::write(&path, netscape()).unwrap();
        let all = read(&path, NOW).unwrap();
        assert!(all.iter().all(|c| c.name != "old"), "expired in 2023");
        assert_eq!(all.len(), 5);
    }

    #[test]
    fn json_exports() {
        let list = r#"[
            {"domain": ".video.test", "name": "sid", "value": "abc", "path": "/",
             "secure": true, "hostOnly": false, "expirationDate": 1900000000.5},
            {"domain": "www.video.test", "name": "lang", "value": "en", "hostOnly": true},
            {"name": "nodomain", "value": "x"}
        ]"#;
        let all = parse(list).unwrap();
        assert_eq!(all.len(), 2);
        assert!(all[0].secure && !all[0].host_only);
        assert_eq!(all[0].expires, Some(1900000000.5));
        assert!(all[1].host_only && all[1].expires.is_none());
        let wrapped =
            r#"{"cookies": [{"domain": "video.test", "name": "a", "value": "1", "expires": 5}]}"#;
        let all = parse(wrapped).unwrap();
        assert_eq!(all[0].expires, Some(5.0));
        assert!(all[0].host_only, "no dot, no flag: its host only");
        assert!(parse("{\"other\": 1}").is_none());
        assert!(parse("[]").is_none());
        assert!(parse("# Netscape HTTP Cookie File\n").is_none());
    }

    #[test]
    fn only_the_sites_own_cookies() {
        let all = parse(&netscape()).unwrap();
        let names = |url: &str| -> Vec<String> {
            for_site(&all, url)
                .into_iter()
                .map(|c| format!("{}={}", c.name, c.value))
                .collect()
        };
        let mine = names("https://music.video.test/watch?v=1");
        assert!(mine.contains(&"sid=abc".to_owned()));
        assert!(
            mine.contains(&"lang=en".to_owned()),
            "yt-dlp sends it to www. only"
        );
        assert!(!mine.iter().any(|c| c.contains("not-yours")));
        assert_eq!(names("https://other.test/v"), ["sid=not-yours"]);
        assert!(names("https://unrelated.test/").is_empty());
        assert!(
            names("https://evilvideo.test/").is_empty(),
            "not a suffix match"
        );
        assert!(names("not an address").is_empty());
        let suffix = parse(".co.uk\tTRUE\t/\tFALSE\t0\ta\t1\n").unwrap();
        assert!(for_site(&suffix, "https://shop.co.uk/").is_empty());
        let numbers =
            parse("127.0.0.1\tFALSE\t/\tFALSE\t0\ta\t1\n10.0.0.1\tFALSE\t/\tFALSE\t0\tb\t2\n")
                .unwrap();
        let found = for_site(&numbers, "http://127.0.0.1:8080/v");
        assert_eq!(
            found.len(),
            1,
            "another address ending the same is another site"
        );
        assert_eq!(found[0].name, "a");
    }
}
