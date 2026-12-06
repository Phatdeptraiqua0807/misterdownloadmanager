//! Download video's sign-in on a phone: a site that lets only signed-in viewers have a video
//! (Instagram's reels, a private video) is signed in to in MDM's own browser, never with
//! credentials MDM asks for. "Signed in, try again" then takes the cookies the browser's normal
//! tabs send to that one site (Android's CookieManager, `Browser.kt`'s `cookies`), keeps them in
//! the app's private files as a Netscape cookie file for that site alone, and looks the page up
//! again with them, as the desktop's browser add-on passes a page's cookies on: the same cookie
//! jar (`mdm_ipc::Command::cookie_jar`) goes to yt-dlp (`--cookies`, a private copy) and to the
//! download. A later look-up of the same site uses the file again. Settings → Browser → Clear
//! browsing data removes every file with the browser's cookies (`Browser.kt`'s `clearData`).

use std::path::PathBuf;

/// The folder in the app's private files (`mdm_ipc::data_dir`) the sites' cookie files are in;
/// `Browser.kt` removes it with the browser's data.
pub const DIR: &str = "video-sign-ins";

/// The site a page's cookies are kept for: its host without `www.`, `m.` or `mobile.` (the
/// site's sign-in covers them, and yt-dlp asks other hosts of it, i.instagram.com's API for
/// one), every YouTube host as youtube.com. Lower case; None for an address without a host.
pub fn site(page: &str) -> Option<String> {
    let url = url::Url::parse(page.trim()).ok()?;
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    if host == "youtube.com" || host.ends_with(".youtube.com") {
        return Some("youtube.com".into());
    }
    let mut site = host.as_str();
    for sub in ["www.", "m.", "mobile."] {
        if let Some(rest) = site.strip_prefix(sub)
            && rest.contains('.')
        {
            site = rest;
            break;
        }
    }
    (!site.is_empty()).then(|| site.to_owned())
}

/// A site's cookie file: one per site, its name the site's (letters, digits, dots and dashes).
fn file_in(dir: &std::path::Path, site: &str) -> PathBuf {
    let name: String = site
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!("{name}.txt"))
}

fn dir() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join(DIR))
}

/// Can `s` go in a cookie file's field (no tab or line break to shift the others)?
fn field_ok(s: &str) -> bool {
    !s.is_empty() && !s.contains(['\t', '\r', '\n', '\0'])
}

/// A browser's Cookie header for a page (`a=1; b=2`: Android's CookieManager says no domains)
/// as a Netscape cookie file for `site` and its hosts: session cookies, sent over HTTP and HTTPS.
pub fn netscape(site: &str, header: &str) -> String {
    let mut text = String::from("# Netscape HTTP Cookie File\n");
    for pair in header.split(';') {
        let Some((name, value)) = pair.trim().split_once('=') else {
            continue;
        };
        let name = name.trim();
        if !field_ok(name) || value.contains(['\t', '\r', '\n', '\0']) || !field_ok(site) {
            continue;
        }
        text.push_str(&format!(".{site}\tTRUE\t/\tFALSE\t0\t{name}\t{value}\n"));
    }
    text
}

/// A Netscape cookie file's cookies, as the browser add-on's jar has them.
pub fn parse(text: &str) -> Vec<mdm_ipc::BrowserCookie> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let [domain, subs, path, secure, expires, name, value] = f[..] else {
                return None;
            };
            Some(mdm_ipc::BrowserCookie {
                name: name.to_owned(),
                value: value.to_owned(),
                domain: domain.to_owned(),
                host_only: subs != "TRUE",
                path: path.to_owned(),
                secure: secure == "TRUE",
                expires: expires.parse::<f64>().ok().filter(|e| *e >= 1.0),
            })
        })
        .collect()
}

/// Keeps `header` (the browser's cookies for `page`) as `page`'s site's cookie file, in a file
/// only the app reads. The cookies kept: none when the browser has none for it (not signed in).
pub fn save(page: &str, header: &str) -> std::io::Result<usize> {
    let site = site(page).ok_or_else(|| std::io::Error::other("no site"))?;
    let dir = dir().ok_or_else(|| std::io::Error::other("no data folder"))?;
    save_in(&dir, &site, header)
}

fn save_in(dir: &std::path::Path, site: &str, header: &str) -> std::io::Result<usize> {
    let text = netscape(site, header);
    let n = parse(&text).len();
    if n == 0 {
        return Ok(0);
    }
    std::fs::create_dir_all(dir)?;
    let path = file_in(dir, site);
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    std::io::Write::write_all(&mut open.open(&path)?, text.as_bytes())?;
    Ok(n)
}

/// The cookies kept for `page`'s site (empty: none kept, or cleared with the browser's data).
pub fn load(page: &str) -> Vec<mdm_ipc::BrowserCookie> {
    match (site(page), dir()) {
        (Some(site), Some(dir)) => load_in(&dir, &site),
        _ => Vec::new(),
    }
}

fn load_in(dir: &std::path::Path, site: &str) -> Vec<mdm_ipc::BrowserCookie> {
    std::fs::read_to_string(file_in(dir, site))
        .map(|t| parse(&t))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_its_host_without_www_or_mobile() {
        assert_eq!(
            site("https://www.instagram.com/reel/abc/").as_deref(),
            Some("instagram.com")
        );
        assert_eq!(
            site("https://m.facebook.com/x").as_deref(),
            Some("facebook.com")
        );
        assert_eq!(
            site("https://music.youtube.com/watch?v=1").as_deref(),
            Some("youtube.com")
        );
        assert_eq!(
            site("http://127.0.0.1:8080/watch").as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(site("https://www.com/").as_deref(), Some("www.com"));
        assert_eq!(site("not an address"), None);
    }

    #[test]
    fn the_browsers_header_becomes_the_sites_cookie_file_and_back() {
        let text = netscape("instagram.com", "sessionid=abc; csrftoken=x=y; bad");
        assert_eq!(
            text,
            "# Netscape HTTP Cookie File\n.instagram.com\tTRUE\t/\tFALSE\t0\tsessionid\tabc\n.instagram.com\tTRUE\t/\tFALSE\t0\tcsrftoken\tx=y\n"
        );
        let jar = parse(&text);
        assert_eq!(jar.len(), 2);
        assert_eq!(jar[0].domain, ".instagram.com");
        assert!(!jar[0].host_only);
        assert_eq!(jar[1].value, "x=y");
        assert_eq!(jar[0].expires, None);
        // A tab or a line break would shift a line's fields: such a cookie is left out.
        assert_eq!(parse(&netscape("a.b", "x=1\t2")).len(), 0);
    }

    #[test]
    fn each_site_has_its_own_file_which_is_removed_with_the_browsers_data() {
        let dir = std::env::temp_dir().join(format!("mdm-signin-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(save_in(&dir, "instagram.com", "sessionid=abc").unwrap(), 1);
        assert_eq!(save_in(&dir, "127.0.0.1", "mdmtest=ok").unwrap(), 1);
        // Not signed in: nothing kept.
        assert_eq!(save_in(&dir, "x.com", "").unwrap(), 0);
        assert!(!file_in(&dir, "x.com").exists());
        assert_eq!(load_in(&dir, "instagram.com")[0].value, "abc");
        assert_eq!(load_in(&dir, "127.0.0.1")[0].name, "mdmtest");
        assert!(load_in(&dir, "youtube.com").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(load_in(&dir, "instagram.com").is_empty());
    }
}
