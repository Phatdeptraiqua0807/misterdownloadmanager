//! MDM's version, from its one source (Cargo.toml's `[workspace.package] version`), and the
//! forms each consumer needs. `tools/release/version.py` is the same definition for the scripts;
//! both, and the extension's `displayVersion`, are tested against
//! `tools/release/version-cases.json`.
//!
//! The format is `X.Y.Z` for a release and `X.Y.Z-pre.N` for main between releases: each
//! number at most four digits without leading zeros, `N` from 1. So every number derived from it
//! stays at most 65535, which Chrome, Firefox (AMO), Safari and Windows all take.

use std::fmt;

/// A Windows program's icon and version info, for build scripts (feature `winres`).
#[cfg(all(windows, feature = "winres"))]
pub mod winres;

/// The running version, as Cargo.toml has it (`0.6.0-pre.1`, `0.6.0`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The largest number a part of a Windows version or a Chrome add-on version takes.
const TOP: u16 = 65535;

/// A version in MDM's format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
    /// `N` of `-pre.N`; none for a release.
    pub pre: Option<u16>,
}

/// Why a text isn't a version in MDM's format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid(pub String);

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} isn't a version MDM uses: X.Y.Z or X.Y.Z-pre.N (numbers of at most four digits, \
             no leading zeros, N from 1)",
            self.0
        )
    }
}

impl std::error::Error for Invalid {}

/// A number of at most four digits without a leading zero.
fn number(s: &str) -> Option<u16> {
    let ok = !s.is_empty()
        && s.len() <= 4
        && s.bytes().all(|b| b.is_ascii_digit())
        && (s == "0" || !s.starts_with('0'));
    ok.then(|| s.parse().ok()).flatten()
}

impl Version {
    /// `X.Y.Z` or `X.Y.Z-pre.N`, nothing else.
    pub fn parse(s: &str) -> Result<Version, Invalid> {
        let bad = || Invalid(s.to_owned());
        let (main, pre) = match s.split_once('-') {
            Some((main, rest)) => {
                let n = rest.strip_prefix("pre.").ok_or_else(bad)?;
                let n = number(n).filter(|&n| n > 0).ok_or_else(bad)?;
                (main, Some(n))
            }
            None => (s, None),
        };
        let mut parts = main.split('.');
        let (Some(a), Some(b), Some(c), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(bad());
        };
        let v = Version {
            major: number(a).ok_or_else(bad)?,
            minor: number(b).ok_or_else(bad)?,
            patch: number(c).ok_or_else(bad)?,
            pre,
        };
        // 0.0.0 has nothing before it, so no pre-release (its add-on number would be negative).
        if v.pre.is_some() && (v.major, v.minor, v.patch) == (0, 0, 0) {
            return Err(bad());
        }
        Ok(v)
    }

    /// The running version ([`VERSION`]); its format is checked by this crate's tests.
    pub fn current() -> Version {
        Version::parse(VERSION).unwrap_or(Version {
            major: 0,
            minor: 0,
            patch: 0,
            pre: None,
        })
    }

    pub fn is_pre(&self) -> bool {
        self.pre.is_some()
    }

    /// What people read: `0.6.0-pre.1`, `0.6.0`.
    pub fn display(&self) -> String {
        self.to_string()
    }

    /// The release it is or leads to: `0.6.0` for both.
    pub fn base(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }

    /// The git tag of a release (`v0.6.0`); a pre-release is never tagged.
    pub fn tag(&self) -> String {
        format!("v{self}")
    }

    /// A release's own three numbers; a pre-release's are its release's predecessor (the largest
    /// numbers below it no release uses) with `N` as a fourth part: above every earlier release,
    /// below its own.
    fn numbers(&self) -> Vec<u16> {
        let Some(n) = self.pre else {
            return vec![self.major, self.minor, self.patch];
        };
        let before = if self.patch > 0 {
            [self.major, self.minor, self.patch - 1]
        } else if self.minor > 0 {
            [self.major, self.minor - 1, TOP]
        } else {
            [self.major - 1, TOP, TOP]
        };
        vec![before[0], before[1], before[2], n]
    }

    /// Windows' four numbers (the exe's FILEVERSION, the setup's VersionInfoVersion): `0.6.0.0`
    /// for a release, `0.5.65535.1` for `0.6.0-pre.1`. They order as the versions do, so nothing
    /// that compares file versions takes a release for older than its pre-releases.
    pub fn win4(&self) -> [u16; 4] {
        let n = self.numbers();
        [n[0], n[1], n[2], n.get(3).copied().unwrap_or(0)]
    }

    /// [`Version::win4`] as text.
    pub fn win4_text(&self) -> String {
        join(&self.win4())
    }

    /// Apple's CFBundleVersion (at most three numbers): the release's.
    pub fn apple(&self) -> String {
        self.base()
    }

    /// The Debian package's version: `0.6.0~pre.1` sorts before `0.6.0`.
    pub fn deb(&self) -> String {
        match self.pre {
            Some(n) => format!("{}~pre.{n}", self.base()),
            None => self.base(),
        }
    }

    /// The RPM package's version: as Debian's (RPM 4.10 and later sort `~` first too).
    pub fn rpm(&self) -> String {
        self.deb()
    }

    /// The browser add-on's manifest `version` (numbers only): a release's own `0.6.0`, a
    /// pre-release's `0.5.65535.1` (see [`Version::win4`]).
    pub fn addon(&self) -> String {
        join(&self.numbers())
    }

    /// The add-on's `version_name` (Chromium and Safari show it): a pre-release's display.
    pub fn addon_name(&self) -> Option<String> {
        self.pre.map(|_| self.display())
    }

    /// The version an add-on number was packed from ([`Version::addon`] backwards).
    pub fn addon_decode(addon: &str) -> Option<Version> {
        let parts: Vec<u32> = addon
            .split('.')
            .map(|p| p.parse().ok())
            .collect::<Option<_>>()?;
        let v = match parts[..] {
            [a, b, c] => format!("{a}.{b}.{c}"),
            [a, b, c, n] if c == TOP as u32 && b == TOP as u32 => format!("{}.0.0-pre.{n}", a + 1),
            [a, b, c, n] if c == TOP as u32 => format!("{a}.{}.0-pre.{n}", b + 1),
            [a, b, c, n] => format!("{a}.{b}.{}-pre.{n}", c + 1),
            _ => return None,
        };
        Version::parse(&v).ok()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(n) = self.pre {
            write!(f, "-pre.{n}")?;
        }
        Ok(())
    }
}

fn join(n: &[u16]) -> String {
    n.iter().map(u16::to_string).collect::<Vec<_>>().join(".")
}

/// Whether `v` (any version a feed may name) is a pre-release: it has a `-…` part.
pub fn is_pre(v: &str) -> bool {
    v.split_once('+').map_or(v, |(v, _)| v).contains('-')
}

/// `a` is a later version than `b`, by SemVer's precedence, for any version a release feed may
/// name (not only MDM's format): the numbers (`1.0` is `1.0.0`), then a pre-release before its
/// release; a pre-release's parts compare numbers by value and words by ASCII, a number before a
/// word, and fewer parts first (`0.6.0-pre` < `0.6.0-pre.1` < `0.6.0-pre.2` < `0.6.0-rc.1`).
/// A number that isn't one counts as 0 (the update check refuses such a tag first:
/// [`tag_version`]).
pub fn newer(a: &str, b: &str) -> bool {
    key(a) > key(b)
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Ident<'a> {
    Number(u64),
    Word(&'a str),
}

fn key(v: &str) -> (Vec<u64>, bool, Vec<Ident<'_>>) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split_once('+').map_or(v, |(v, _)| v);
    let (main, pre) = v.split_once('-').map_or((v, None), |(m, p)| (m, Some(p)));
    let mut nums: Vec<u64> = main
        .split('.')
        .map(|p| p.trim().parse().unwrap_or(0))
        .collect();
    // "1.0" is "1.0.0"; trailing zeros past three never make a version newer.
    while nums.len() > 3 && nums.last() == Some(&0) {
        nums.pop();
    }
    nums.resize(nums.len().max(3), 0);
    let ids = pre.map_or_else(Vec::new, |p| {
        p.split('.')
            .map(|s| match s.parse() {
                Ok(n) if s.bytes().all(|b| b.is_ascii_digit()) => Ident::Number(n),
                _ => Ident::Word(s),
            })
            .collect()
    });
    (nums, pre.is_none(), ids)
}

/// The version a release's tag names (`v0.5.2` → `0.5.2`), when it is one: its numbers must be
/// numbers (a tag like `next` or `1.x` would otherwise pass for older).
pub fn tag_version(tag: &str) -> Option<&str> {
    let version = tag.trim().trim_start_matches(['v', 'V']);
    let main = version.split_once('-').map_or(version, |(main, _)| main);
    let numeric = main.split('.').all(|p| p.parse::<u64>().is_ok());
    (!version.is_empty() && numeric).then_some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_running_version_is_in_the_format() {
        let v = Version::parse(VERSION).expect("Cargo.toml's version");
        assert_eq!(v.display(), VERSION);
        assert_eq!(Version::current(), v);
    }

    #[test]
    fn newer_pads_and_orders() {
        assert!(!newer("1.0", "1.0.0") && !newer("1.0.0", "1.0"));
        assert!(!newer("1.0.0.0", "1.0.0"));
        assert!(newer("v0.6.0", "0.6.0-pre.1"));
    }
}
