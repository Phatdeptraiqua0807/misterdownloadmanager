//! Which edition of MDM answers (`GET /api/about`), and the one rule that differs between them
//! for what a paired device sends: the Google Play edition of the Android app never downloads
//! from YouTube or its video servers, whoever sends the address (Play's rules). A computer
//! sending such an address to it downloads it itself and hands over the finished file instead
//! (`POST /api/file`, docs/remote-control.md#editions): the phone never contacts those sites.
//!
//! The list lives here, in the protocol both sides share, so the sender's choice (address or
//! file) and the receiver's refusal can't drift apart.

use serde::{Deserialize, Serialize};

/// An MDM's edition, as `GET /api/about` names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edition {
    /// Every desktop build, a server's, and the Android app from GitHub or F-Droid: it
    /// downloads any address itself.
    #[default]
    Full,
    /// The Android app from Google Play: no downloads from [`PLAY_REFUSED`]'s sites.
    Play,
    /// A newer MDM's edition this one doesn't know: taken as the strictest ([`Edition::Play`]).
    #[serde(other)]
    Unknown,
}

/// The sites the Play edition doesn't download from, each with its subdomains.
pub const PLAY_REFUSED: [&str; 6] = [
    "youtube.com",
    "youtu.be",
    "music.youtube.com",
    "m.youtube.com",
    "youtube-nocookie.com",
    "googlevideo.com",
];

/// Whether `host` is one of `sites` or under one (`www.youtube.com`), whatever its case or a
/// trailing dot.
fn host_in(host: &str, sites: &[&str]) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    sites.iter().any(|site| {
        host == *site
            || host
                .strip_suffix(site)
                .is_some_and(|rest| rest.ends_with('.'))
    })
}

/// The host of `address`, when it is one of [`PLAY_REFUSED`]'s sites: the one shown when an
/// edition refuses it (`youtube.com`). Read as the downloader reads it (`url`), so no spelling
/// of the address gets past this check and still reaches the site.
pub fn refused_site_of(address: &str) -> Option<String> {
    let url = url::Url::parse(address.trim()).ok()?;
    let host = url.host_str()?;
    host_in(host, &PLAY_REFUSED).then(|| {
        host.trim_end_matches('.')
            .to_ascii_lowercase()
            .trim_start_matches("www.")
            .to_owned()
    })
}

impl Edition {
    /// The site of `address` when this edition doesn't download from it.
    pub fn refuses(self, address: &str) -> Option<String> {
        match self {
            Edition::Full => None,
            Edition::Play | Edition::Unknown => refused_site_of(address),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_play_edition_refuses_youtube_and_its_hosts_only() {
        for a in [
            "https://www.youtube.com/watch?v=x",
            "https://youtube.com/shorts/x",
            "https://m.youtube.com/watch?v=x",
            "https://music.youtube.com/watch?v=x",
            "https://youtu.be/x",
            "https://www.youtube-nocookie.com/embed/x",
            "https://rr3---sn-abc.googlevideo.com/videoplayback?x",
            "HTTPS://WWW.YOUTUBE.COM./watch",
            "https://user:pw@www.youtube.com:443/watch",
        ] {
            assert!(Edition::Play.refuses(a).is_some(), "{a}");
            assert!(Edition::Unknown.refuses(a).is_some(), "{a}");
            assert!(Edition::Full.refuses(a).is_none(), "{a}");
        }
        for a in [
            "https://notyoutube.com/a.zip",
            "https://youtube.com.example.net/a.zip",
            "https://example.com/?u=https://youtube.com/watch",
            "https://example.com/youtube.com",
            "magnet:?xt=urn:btih:abc",
            "not an address",
        ] {
            assert!(Edition::Play.refuses(a).is_none(), "{a}");
        }
        assert_eq!(
            Edition::Play
                .refuses("https://www.youtube.com/watch")
                .as_deref(),
            Some("youtube.com")
        );
    }

    #[test]
    fn an_unknown_edition_reads_as_unknown() {
        let e: Edition = serde_json::from_str("\"tv\"").unwrap();
        assert_eq!(e, Edition::Unknown);
        let e: Edition = serde_json::from_str("\"play\"").unwrap();
        assert_eq!(e, Edition::Play);
        assert_eq!(serde_json::to_string(&Edition::Full).unwrap(), "\"full\"");
    }
}
