//! The phone browser's ad and tracker blocker (Android's `BrowserActivity`, through
//! crates/android's JNI): Brave's [adblock-rust](https://github.com/brave/adblock-rust)
//! (MPL-2.0) over the filter lists the app downloads (EasyList and EasyPrivacy, never bundled:
//! `BrowserLists.kt`).
//!
//! The lists are compiled once into adblock-rust's own binary form and kept on disk beside
//! them (`engine.dat`), so a later start loads in milliseconds instead of parsing 80 000 rules.
//! Every request a page makes is asked about here ([`should_block`]), from WebView's own
//! threads: the engine is shared read-only behind a lock that only a new list set takes for
//! writing.
//!
//! Cosmetic filtering: the page's own hiding rules ([`cosmetic`]), injected as a style sheet when
//! the document starts, and the generic ones for the classes and ids the page has
//! ([`hidden`]), asked by a small script as the page grows.

use std::collections::HashSet;
use std::path::Path;
use std::sync::RwLock;

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;

/// The engine the lists made, once loaded (None before, or with no lists yet).
static ENGINE: RwLock<Option<Engine>> = RwLock::new(None);

/// The compiled engine's file, in the lists' folder.
pub const ENGINE_FILE: &str = "engine.dat";

/// The lists' files in their folder, in the order they are compiled.
pub const LISTS: [&str; 2] = ["easylist.txt", "easyprivacy.txt"];

/// An engine compiled from `lists` (each a list's whole text) and the number of rules read.
pub fn compile(lists: &[String]) -> (Engine, usize) {
    let mut set = FilterSet::new(false);
    let mut rules = 0;
    for text in lists {
        rules += text
            .lines()
            .filter(|l| {
                let l = l.trim();
                !l.is_empty() && !l.starts_with('!') && !l.starts_with('[')
            })
            .count();
        set.add_filter_list(text.clone(), ParseOptions::default());
    }
    (Engine::new_with_filter_set(set), rules)
}

/// Loads the blocker from `dir`: its compiled engine when there is one newer than the lists,
/// else the lists compiled now and the engine saved for the next start. Returns how many rules
/// were compiled (0 when the saved engine was loaded) or why nothing was.
pub fn load_dir(dir: &Path, rebuild: bool) -> Result<usize, String> {
    let saved = dir.join(ENGINE_FILE);
    let newest_list = LISTS
        .iter()
        .filter_map(|l| {
            std::fs::metadata(dir.join(l))
                .and_then(|m| m.modified())
                .ok()
        })
        .max();
    let saved_time = std::fs::metadata(&saved).and_then(|m| m.modified()).ok();
    if !rebuild
        && let (Some(at), Some(lists)) = (saved_time, newest_list)
        && at >= lists
        && let Ok(bytes) = std::fs::read(&saved)
    {
        let mut engine = Engine::default();
        if engine.deserialize(&bytes).is_ok() {
            set(Some(engine));
            return Ok(0);
        }
    }
    let texts: Vec<String> = LISTS
        .iter()
        .filter_map(|l| std::fs::read_to_string(dir.join(l)).ok())
        .collect();
    if texts.is_empty() {
        return Err("no block lists yet".into());
    }
    let (engine, rules) = compile(&texts);
    // Written beside, then put in place: a start that reads it half written would compile again.
    let part = dir.join(format!("{ENGINE_FILE}.part"));
    if std::fs::write(&part, engine.serialize()).is_ok() {
        let _ = std::fs::rename(&part, &saved);
    }
    set(Some(engine));
    Ok(rules)
}

/// The engine in use (None: no blocking at all).
pub fn set(engine: Option<Engine>) {
    *ENGINE.write().unwrap_or_else(|e| e.into_inner()) = engine;
}

/// Whether the blocker has lists loaded.
pub fn ready() -> bool {
    ENGINE.read().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The kind of request adblock-rust's rules name (`$script`, `$image`…), guessed from what
/// WebView tells of a request (it says no more): a frame's own page, the type its Accept asks
/// for, or the address's extension.
pub fn request_type(url: &str, accept: &str, main_frame: bool) -> &'static str {
    if main_frame {
        return "document";
    }
    let accept = accept.to_ascii_lowercase();
    if accept.starts_with("text/html") {
        return "sub_frame";
    }
    if accept.starts_with("text/css") {
        return "stylesheet";
    }
    if accept.starts_with("image/") {
        return "image";
    }
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    match ext {
        "js" | "mjs" => "script",
        "css" => "stylesheet",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "avif" => "image",
        "woff" | "woff2" | "ttf" | "otf" => "font",
        "mp4" | "webm" | "m3u8" | "mpd" | "mp3" | "m4a" | "ts" => "media",
        _ if accept.contains("application/json") => "xmlhttprequest",
        _ => "other",
    }
}

/// Whether the request for `url` from the page at `source` should be blocked. False with no
/// lists loaded, for an address the engine can't read, and for the page itself (a top-level
/// page is never blocked: the person asked for it).
pub fn should_block(url: &str, source: &str, kind: &str) -> bool {
    if kind == "document" {
        return false;
    }
    let guard = ENGINE.read().unwrap_or_else(|e| e.into_inner());
    let Some(engine) = guard.as_ref() else {
        return false;
    };
    match Request::new(url, source, kind, "get") {
        Ok(request) => engine.check_network_request(&request).should_block(),
        Err(_) => false,
    }
}

/// The page at `url`'s own hiding rules, as `{"css": "<style sheet>", "generic": <whether to
/// ask for the generic ones>, "exceptions": [...]}` (JSON) for the browser's script.
pub fn cosmetic(url: &str) -> String {
    let guard = ENGINE.read().unwrap_or_else(|e| e.into_inner());
    let Some(engine) = guard.as_ref() else {
        return r#"{"css":"","generic":false,"exceptions":[]}"#.to_owned();
    };
    let res = engine.url_cosmetic_resources(url);
    let mut selectors: Vec<&str> = res.hide_selectors.iter().map(String::as_str).collect();
    selectors.sort_unstable();
    serde_json::json!({
        "css": style_sheet(&selectors),
        "generic": !res.generichide,
        "exceptions": res.exceptions.iter().collect::<Vec<_>>(),
    })
    .to_string()
}

/// The generic hiding rules for the classes and ids a page has (each list one per line), less
/// the page's `exceptions` (one per line, from [`cosmetic`]): a style sheet, empty for none.
pub fn hidden(classes: &str, ids: &str, exceptions: &str) -> String {
    let guard = ENGINE.read().unwrap_or_else(|e| e.into_inner());
    let Some(engine) = guard.as_ref() else {
        return String::new();
    };
    let words = |s: &str| -> Vec<String> {
        s.lines()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let exceptions: HashSet<String> = words(exceptions).into_iter().collect();
    let found = engine.hidden_class_id_selectors(words(classes), words(ids), &exceptions);
    let found: Vec<&str> = found.iter().map(String::as_str).collect();
    style_sheet(&found)
}

/// `selectors` hidden, in groups (one bad selector spoils only its own group's rule).
fn style_sheet(selectors: &[&str]) -> String {
    let mut out = String::new();
    for group in selectors.chunks(64) {
        out.push_str(&group.join(",\n"));
        out.push_str("{display:none!important}\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests share the one engine: one at a time.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    const LIST: &str = "! A test list\n\
        ||ads.example.net^\n\
        ||tracker.example.org^$third-party\n\
        /banner/*$image\n\
        @@||ads.example.net/allowed/*\n\
        example.com##.ad-slot\n\
        ##.sponsored-box\n";

    #[test]
    fn blocks_listed_requests_and_keeps_exceptions() {
        let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let (engine, rules) = compile(&[LIST.to_owned()]);
        assert_eq!(rules, 6);
        set(Some(engine));
        let page = "https://example.com/article";
        assert!(should_block("https://ads.example.net/x.js", page, "script"));
        assert!(!should_block(
            "https://ads.example.net/allowed/x.js",
            page,
            "script"
        ));
        assert!(should_block(
            "https://tracker.example.org/p.gif",
            page,
            "image"
        ));
        assert!(!should_block(
            "https://tracker.example.org/p.gif",
            "https://tracker.example.org/",
            "image"
        ));
        assert!(should_block(
            "https://cdn.example.com/banner/1.png",
            page,
            "image"
        ));
        assert!(!should_block(
            "https://cdn.example.com/banner/1.png",
            page,
            "script"
        ));
        assert!(!should_block("https://example.com/", page, "document"));
        assert!(!should_block(
            "https://good.example.com/app.js",
            page,
            "script"
        ));

        let c: serde_json::Value = serde_json::from_str(&cosmetic(page)).unwrap();
        assert!(c["css"].as_str().unwrap().contains(".ad-slot"));
        assert_eq!(c["generic"], true);
        let generic = hidden("sponsored-box\nother", "", "");
        assert!(generic.contains(".sponsored-box"), "{generic}");
        assert!(hidden("other", "", "").is_empty());
    }

    #[test]
    fn the_saved_engine_loads_and_blocks_the_same() {
        let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mdm-adblock-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(LISTS[0]), LIST).unwrap();
        assert_eq!(load_dir(&dir, false).unwrap(), 6);
        assert!(dir.join(ENGINE_FILE).exists());
        set(None);
        assert!(!should_block(
            "https://ads.example.net/x.js",
            "https://example.com/",
            "script"
        ));
        // The second start reads the saved engine (0 rules compiled).
        assert_eq!(load_dir(&dir, false).unwrap(), 0);
        assert!(should_block(
            "https://ads.example.net/x.js",
            "https://example.com/",
            "script"
        ));
        for f in [LISTS[0], ENGINE_FILE] {
            std::fs::remove_file(dir.join(f)).unwrap();
        }
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn request_types_from_what_webview_tells() {
        assert_eq!(
            request_type("https://a.com/", "text/html", true),
            "document"
        );
        assert_eq!(
            request_type("https://a.com/f", "text/html,application/xhtml+xml", false),
            "sub_frame"
        );
        assert_eq!(
            request_type("https://a.com/s.css?v=1", "*/*", false),
            "stylesheet"
        );
        assert_eq!(
            request_type("https://a.com/x", "image/avif,image/webp", false),
            "image"
        );
        assert_eq!(
            request_type("https://a.com/app.js#x", "*/*", false),
            "script"
        );
        assert_eq!(
            request_type("https://a.com/api", "application/json", false),
            "xmlhttprequest"
        );
        assert_eq!(request_type("https://a.com/api", "*/*", false), "other");
    }
}
