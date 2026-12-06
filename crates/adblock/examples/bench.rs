//! How long the blocker takes: compiling the lists, loading the saved engine, and one check.
//!
//!     cargo run --release -p mdm-adblock --example bench -- <folder with easylist.txt and easyprivacy.txt>
//!
//! The requests are a news page's kind: its own files, a CDN's, ad and tracker addresses.

use std::time::Instant;

const PAGE: &str = "https://www.example-news.com/news/article-123.html";
const REQUESTS: &[(&str, &str)] = &[
    ("https://www.example-news.com/static/app.js", "script"),
    ("https://www.example-news.com/static/site.css", "stylesheet"),
    (
        "https://i.example-news.com/photo/2026/11/30/hero.jpg",
        "image",
    ),
    (
        "https://cdn.jsdelivr.net/npm/lib@1.0.0/dist/lib.min.js",
        "script",
    ),
    ("https://fonts.gstatic.com/s/roboto/v30/font.woff2", "font"),
    (
        "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
        "script",
    ),
    (
        "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
        "script",
    ),
    (
        "https://www.googletagmanager.com/gtm.js?id=GTM-ABC",
        "script",
    ),
    ("https://www.google-analytics.com/analytics.js", "script"),
    ("https://connect.facebook.net/en_US/fbevents.js", "script"),
    ("https://c.amazon-adsystem.com/aax2/apstag.js", "script"),
    ("https://sb.scorecardresearch.com/beacon.js", "script"),
    ("https://cdn.taboola.com/libtrc/site/loader.js", "script"),
    ("https://widgets.outbrain.com/outbrain.js", "script"),
    ("https://ib.adnxs.com/ut/v3/prebid", "xmlhttprequest"),
    (
        "https://www.example-news.com/api/comments?id=123",
        "xmlhttprequest",
    ),
    (
        "https://www.example-news.com/ads/banner-300x250.png",
        "image",
    ),
    ("https://static.criteo.net/js/ld/publishertag.js", "script"),
    ("https://cdn.example-news.com/video/clip.m3u8", "media"),
    ("https://www.example-news.com/favicon.ico", "image"),
];

fn main() {
    let dir = std::env::args().nth(1).expect("the lists' folder");
    let dir = std::path::Path::new(&dir);
    let texts: Vec<String> = mdm_adblock::LISTS
        .iter()
        .filter_map(|l| std::fs::read_to_string(dir.join(l)).ok())
        .collect();
    let t = Instant::now();
    let (engine, rules) = mdm_adblock::compile(&texts);
    println!("compiled {rules} rules in {} ms", t.elapsed().as_millis());
    let bytes = engine.serialize();
    println!("saved engine: {} KB", bytes.len() / 1024);
    let t = Instant::now();
    let mut loaded = adblock::Engine::default();
    loaded.deserialize(&bytes).expect("the saved engine");
    println!("loaded the saved engine in {} ms", t.elapsed().as_millis());
    mdm_adblock::set(Some(loaded));
    let blocked = REQUESTS
        .iter()
        .filter(|(u, k)| mdm_adblock::should_block(u, PAGE, k))
        .count();
    println!("{blocked} of {} requests blocked", REQUESTS.len());
    let page = mdm_adblock::cosmetic(PAGE);
    println!("the page's own hiding rules: {} bytes", page.len());
    let generic = mdm_adblock::hidden("ad-slot\narticle-body", "", "");
    println!(
        "generic rules for .ad-slot and .article-body: {}",
        generic.trim()
    );
    for url in [
        "http://127.0.0.1:8799/",
        "https://www.dailymail.com/home/index.html",
    ] {
        let c = mdm_adblock::cosmetic(url);
        println!("{url}: {}", &c[c.len().saturating_sub(120)..]);
    }
    let rounds = 2000;
    let t = Instant::now();
    for _ in 0..rounds {
        for (u, k) in REQUESTS {
            std::hint::black_box(mdm_adblock::should_block(u, PAGE, k));
        }
    }
    let n = rounds * REQUESTS.len();
    println!(
        "one check: {:.1} µs on average ({n} checks)",
        t.elapsed().as_secs_f64() * 1e6 / n as f64
    );
}
