//! yt-dlp for Windows 7's build of MDM (docs/windows-7.md), with QuickJS for YouTube. yt-dlp's
//! own Windows builds no longer start on Windows 7 (since 2024.11.04: Python 3.8, the last Python
//! for Windows 7, was dropped), so MDM's maintainer builds it for Windows 7 from yt-dlp's source
//! (anefzaoui/mdm-win7-helpers: PyInstaller on a Python patched for Windows 7, and QuickJS-NG, a
//! JavaScript runtime that still runs there, for YouTube's challenges). Those builds aren't signed
//! by yt-dlp's key, so MDM can't check them the way it checks yt-dlp's own releases.
//!
//! MDM takes them only as its own signed list names them, the way it takes ffmpeg and Mesa
//! ([`crate::ffmpeg`]): the list's `helper` lines (`tools/release/ffmpeg_list.py ytdlp-win7`), one
//! per file, each with its SHA-256 and size. The list must carry MDM's release key's signature
//! ([`crate::signed_by_mdm`]) and be no older than the newest one seen here (kept in
//! `tools/yt-dlp/builds-list.json`); each file is installed only when its SHA-256 is the list's.
//! The files of one build go side by side into a folder of their own under `tools/yt-dlp/`
//! (`yt-dlp.exe`, `qjs.exe`, and whatever else the build needs), which then becomes current as any
//! yt-dlp of MDM's does ([`crate::autoupdate::settle`]). Nothing about the build is in MDM itself:
//! a new list is a new yt-dlp, found by the same automatic checks as yt-dlp's elsewhere
//! ([`crate::autoupdate`]).
//!
//! yt-dlp is then told of the QuickJS beside it (`--js-runtimes quickjs:<path>`,
//! [`crate::jsruntime::own`]): Node.js, MDM's runtime elsewhere, stopped running on Windows 7.

use std::path::{Path, PathBuf};

use crate::autoupdate::Got;
use crate::ffmpeg::{ListError, Source};
use crate::{Error, Installed, newer};

/// The helper the list names for MDM's Windows 7 build: yt-dlp, its folder in the tools folder.
pub(crate) const TOOL: &str = "yt-dlp";
/// The program run as yt-dlp: every build the list names has one.
pub const YTDLP: &str = "yt-dlp.exe";
/// QuickJS, the JavaScript runtime installed beside it.
pub const QUICKJS: &str = "qjs.exe";

/// One file of a helper the list names (a `helper` line).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// The helper it belongs to (`yt-dlp`), the system and the processor it is for, as MDM names
    /// them (`windows7`, [`crate::OS`]; `x86_64`, `x86`), and its build's version (`2026.12.06`).
    pub(crate) tool: String,
    pub(crate) os: String,
    pub(crate) arch: String,
    pub(crate) version: String,
    /// The name it is installed under, beside the build's other files (`qjs.exe`).
    pub(crate) name: String,
    pub(crate) sha256: [u8; 32],
    pub(crate) size: u64,
    /// Where it is downloaded from.
    pub(crate) url: String,
}

impl File {
    /// A `helper` line's words after its kind:
    /// `<tool> <os> <arch> <version> <name> <sha256> <size> <address>`.
    pub(crate) fn parse(words: &[&str]) -> Result<File, String> {
        let [tool, os, arch, version, name, sum, size, url] = words else {
            return Err(format!("helper line {:?}", words.join(" ")));
        };
        let word = |w: &str| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b))
        };
        for w in [tool, os, arch] {
            if !word(w) {
                return Err(format!("helper {w:?}"));
            }
        }
        let numeric = version
            .split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        if !numeric {
            return Err(format!("helper version {version:?}"));
        }
        if !plain_name(name) {
            return Err(format!("helper file {name:?}"));
        }
        let sha256: [u8; 32] = hex::decode(sum)
            .ok()
            .and_then(|v| v.try_into().ok())
            .ok_or_else(|| format!("SHA-256 {sum:?}"))?;
        let size = size
            .parse::<u64>()
            .ok()
            .filter(|s| *s > 0)
            .ok_or_else(|| format!("size {size:?}"))?;
        let named = url::Url::parse(url)
            .ok()
            .filter(|u| matches!(u.scheme(), "https" | "http"))
            .and_then(|u| Some(u.path_segments()?.next_back()?.to_owned()))
            .is_some_and(|n| !n.is_empty());
        if !named {
            return Err(format!("address {url:?}"));
        }
        Ok(File {
            tool: (*tool).into(),
            os: (*os).into(),
            arch: (*arch).into(),
            version: (*version).into(),
            name: (*name).into(),
            sha256,
            size,
            url: (*url).into(),
        })
    }

    /// Whether `file` can join the list's `files`: the files of one helper, system and processor
    /// are one build (one version), installed side by side (no two of the same name, whatever
    /// their case: Windows' names aren't told apart by it).
    pub(crate) fn fits(files: &[File], file: &File) -> Result<(), String> {
        let same = |f: &&File| f.tool == file.tool && f.os == file.os && f.arch == file.arch;
        for f in files.iter().filter(same) {
            if f.version != file.version {
                return Err(format!(
                    "two versions of {} for {} {}",
                    file.tool, file.os, file.arch
                ));
            }
            if f.name.eq_ignore_ascii_case(&file.name) {
                return Err(format!(
                    "two files named {} for {} {}",
                    file.name, file.os, file.arch
                ));
            }
        }
        Ok(())
    }
}

/// Whether `name` is a plain program or library name that can be written in a build's folder and
/// nowhere else: letters, digits, `.`, `_` and `-`, not starting with a `.`, ending in `.exe` or
/// `.dll`, and not a name Windows keeps for a device whatever its extension (`con.exe` is CON).
pub(crate) fn plain_name(name: &str) -> bool {
    let chars_ok = name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    let lower = name.to_ascii_lowercase();
    let kind_ok = (lower.ends_with(".exe") || lower.ends_with(".dll")) && name.len() > 4;
    let stem = lower.split('.').next().unwrap_or_default();
    let device = matches!(stem, "con" | "prn" | "aux" | "nul")
        || ((stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    chars_ok && kind_ok && !name.starts_with('.') && !device
}

/// The build the list names for a helper, system and processor: its version and its files.
#[derive(Debug)]
struct Build<'a> {
    version: &'a str,
    files: Vec<&'a File>,
}

impl Build<'_> {
    /// The list's build of `tool` for `os` and `arch`; [`ListError::NoBuild`] when it names none,
    /// and unreadable when it names one without its program ([`YTDLP`] for yt-dlp).
    fn of<'a>(files: &'a [File], tool: &str, os: &str, arch: &str) -> Result<Build<'a>, ListError> {
        let files: Vec<&File> = files
            .iter()
            .filter(|f| f.tool == tool && f.os == os && f.arch == arch)
            .collect();
        let Some(first) = files.first() else {
            return Err(ListError::NoBuild(format!("{tool} {os} {arch}")));
        };
        if tool == TOOL && !files.iter().any(|f| f.name.eq_ignore_ascii_case(YTDLP)) {
            return Err(ListError::Unreadable(format!("no {YTDLP} for {os} {arch}")));
        }
        Ok(Build {
            version: &first.version,
            files,
        })
    }

    /// The folder it is installed in under the helper's own: its version, then the first bytes of
    /// a SHA-256 of its files' names and SHA-256s, so that another build of the same version (the
    /// same yt-dlp built again, a QuickJS changed) is a folder of its own, and the folder of one
    /// build always holds that build.
    fn folder(&self) -> String {
        use sha2::Digest as _;
        let mut named: Vec<(String, [u8; 32])> = self
            .files
            .iter()
            .map(|f| (f.name.to_ascii_lowercase(), f.sha256))
            .collect();
        named.sort();
        let mut sha = sha2::Sha256::new();
        for (name, sum) in &named {
            sha.update(name.as_bytes());
            sha.update(b"=");
            sha.update(hex::encode(sum).as_bytes());
            sha.update(b"\n");
        }
        format!("{}-{}", self.version, hex::encode(&sha.finalize()[..4]))
    }
}

/// The folder of `root` an install's program is in (`2026.12.06-1a2b3c4d`).
fn folder_of(root: &Path, i: &Installed) -> Option<String> {
    i.exe
        .strip_prefix(root)
        .ok()
        .and_then(|p| p.components().next())
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
}

/// The QuickJS that came with MDM's own yt-dlp in the tools folder `dir` (the one in use, whether
/// or not the person chose a yt-dlp of their own: theirs needs a runtime as much), if it is there.
pub fn quickjs(dir: &Path) -> Option<PathBuf> {
    let current = crate::autoupdate::current_in(&dir.join(TOOL))?;
    Some(current.exe.with_file_name(QUICKJS)).filter(|q| q.is_file())
}

/// [`crate::install_with`] in Windows 7's build: the build MDM's signed list names for this
/// processor, installed when it isn't the one in use already, is no older than it, and is newer
/// than `floor` (a version the person went back from).
#[cfg_attr(not(target_vendor = "win7"), allow(dead_code))]
pub(crate) async fn install_with(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
    floor: Option<&str>,
) -> Result<Got, Error> {
    let list = crate::ffmpeg::list_url();
    let source = Source {
        list: &list,
        signed: &crate::signed_by_mdm,
    };
    let system = (crate::OS, std::env::consts::ARCH);
    install_from(dir, net, progress, floor, &source, system).await
}

/// [`install_with`] from the list at `source`, for `system` (as MDM names it, and its processor).
async fn install_from(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
    floor: Option<&str>,
    source: &Source<'_>,
    (os, arch): (&str, &str),
) -> Result<Got, Error> {
    let root = dir.join(TOOL);
    let _installing = crate::autoupdate::installing(&root, TOOL)?;
    let list = crate::ffmpeg::checked_list(&root, net, source)
        .await
        .map_err(Error::YtDlpList)?;
    let build = Build::of(&list.helpers, TOOL, os, arch).map_err(Error::YtDlpList)?;
    let version = build.version.to_owned();
    let folder = build.folder();
    let none = || Got {
        latest: version.clone(),
        settled: None,
    };
    // Never older than the one in use, nor the same build again; never at or below `floor`. The
    // same version built again (another folder) is a new build: a new list is a new yt-dlp.
    if let Some(current) = crate::autoupdate::current_in(&root)
        && (newer(&current.version, &version)
            || folder_of(&root, &current).as_deref() == Some(folder.as_str()))
    {
        return Ok(none());
    }
    if floor.is_some_and(|f| !newer(&version, f)) {
        return Ok(none());
    }
    // Already here (staged, or kept after going back): switched to, not downloaded again.
    let here = [
        crate::autoupdate::staged_in(&root),
        crate::autoupdate::previous_in(&root),
    ]
    .into_iter()
    .flatten()
    .find(|i| folder_of(&root, i).as_deref() == Some(folder.as_str()) && i.exe.is_file());
    if let Some(here) = here {
        let settled = Some(crate::autoupdate::settle(&root, here)?);
        return Ok(Got {
            latest: version,
            settled,
        });
    }
    std::fs::create_dir_all(&root)?;
    // Each file beside the install first, named by its checksum (one build's cut-off download
    // resumes, never another's), checked against the list's SHA-256; the small ones first, so the
    // progress shown is mostly the program's.
    let mut files = build.files.clone();
    files.sort_by_key(|f| f.size);
    let mut fetched: Vec<(PathBuf, &File)> = Vec::new();
    let forget = |fetched: &[(PathBuf, &File)]| {
        for (path, _) in fetched {
            let _ = std::fs::remove_file(path);
        }
    };
    for f in files {
        let path = root.join(format!(
            "{}-{}.download",
            f.name,
            hex::encode(&f.sha256[..8])
        ));
        match crate::fetch_verified(&f.url, &path, f.sha256, net, progress).await {
            Ok(()) => fetched.push((path, f)),
            Err(e) => {
                forget(&fetched);
                return Err(match e {
                    Error::BadChecksum => Error::YtDlpList(ListError::NotListed),
                    e => e,
                });
            }
        }
    }
    // Then into the build's own folder, by their own names: nothing else is ever in it.
    let place = || -> Result<PathBuf, Error> {
        let target = root.join(&folder);
        if target.exists() {
            // A folder of this build that isn't in use (checked above): one left by an install cut
            // off before it was made current.
            std::fs::remove_dir_all(&target)?;
        }
        std::fs::create_dir_all(&target)?;
        for (path, f) in &fetched {
            let dest = target.join(&f.name);
            std::fs::rename(path, &dest)?;
            crate::mark_downloaded(&dest, &f.url);
        }
        Ok(target.join(YTDLP))
    };
    let placed = place();
    forget(&fetched);
    let exe = placed?;
    tracing::info!(
        "yt-dlp {version} for Windows 7 verified against MDM's signed list and installed"
    );
    let settled = Some(crate::autoupdate::settle(
        &root,
        Installed {
            version: version.clone(),
            exe,
        },
    )?);
    Ok(Got {
        latest: version,
        settled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(text: &str) -> Result<File, String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        File::parse(&words[1..])
    }

    fn line(arch: &str, version: &str, name: &str, sum: &[u8; 32], url: &str) -> String {
        format!(
            "helper yt-dlp windows7 {arch} {version} {name} {} 5 {url}",
            hex::encode(sum)
        )
    }

    /// A line reads; a name that isn't a plain program's or library's, a device's name, or any
    /// other field that isn't as it should be is refused.
    #[test]
    fn helper_lines_that_read_and_that_dont() {
        let s = [1u8; 32];
        let f = parse_line(&line(
            "x86_64",
            "2026.12.06",
            "yt-dlp.exe",
            &s,
            "https://github.com/anefzaoui/mdm-win7-helpers/releases/download/yt-dlp-2026.12.06/yt-dlp.exe",
        ))
        .unwrap();
        assert_eq!(
            (f.tool.as_str(), f.os.as_str(), f.arch.as_str(), f.size),
            ("yt-dlp", "windows7", "x86_64", 5)
        );
        assert!(
            parse_line(&line(
                "x86",
                "2026.12.06.003813",
                "vcruntime140.dll",
                &s,
                "https://x/a"
            ))
            .is_ok()
        );
        let hex = hex::encode(s);
        for bad in [
            line("x86_64", "2026.12.06", "../yt-dlp.exe", &s, "https://x/a"),
            line("x86_64", "2026.12.06", "a\\yt-dlp.exe", &s, "https://x/a"),
            line("x86_64", "2026.12.06", "C:yt-dlp.exe", &s, "https://x/a"),
            line("x86_64", "2026.12.06", ".exe", &s, "https://x/a"),
            line("x86_64", "2026.12.06", "yt-dlp.bat", &s, "https://x/a"),
            line("x86_64", "2026.12.06", "con.exe", &s, "https://x/a"),
            line("x86_64", "2026.12.06", "NUL.dll", &s, "https://x/a"),
            line("x86_64", "2026.12.06", "com1.exe", &s, "https://x/a"),
            line("x86_64", "2026.12.06", "lpt9.dll", &s, "https://x/a"),
            line("x86_64", "2026.12.x", "yt-dlp.exe", &s, "https://x/a"),
            line("x86_64", "../1", "yt-dlp.exe", &s, "https://x/a"),
            line("x86_64", "2026.12.06", "yt-dlp.exe", &s, "file:///C:/a"),
            line("x86_64", "2026.12.06", "yt-dlp.exe", &s, "https://x/"),
            line("X86/../", "2026.12.06", "yt-dlp.exe", &s, "https://x/a"),
            format!("helper yt-dlp windows7 x86_64 2026.12.06 yt-dlp.exe {hex} 0 https://x/a"),
            format!("helper yt-dlp windows7 x86_64 2026.12.06 yt-dlp.exe {hex} big https://x/a"),
            format!(
                "helper yt-dlp windows7 x86_64 2026.12.06 yt-dlp.exe {} 5 https://x/a",
                &hex[2..]
            ),
            format!("helper yt-dlp windows7 x86_64 2026.12.06 yt-dlp.exe {hex} 5"),
            format!(
                "helper yt-dlp windows7 x86_64 2026.12.06 yt-dlp.exe {hex} 5 https://x/a extra"
            ),
        ] {
            assert!(parse_line(&bad).is_err(), "{bad}");
        }
        // Compound names are plain names; a device's name with more after it isn't a device.
        assert!(plain_name("api-ms-win-core-path-l1-1-0.dll"));
        assert!(plain_name("console.exe"));
        assert!(plain_name("com10.exe"));
    }

    /// The list's `helper` lines: an MDM that reads only ffmpeg's lines passes over them (they are
    /// a kind of line it doesn't know); two versions or two files of one name for a system make
    /// the list unreadable; a build without its program is refused.
    #[test]
    fn helper_lines_beside_ffmpegs() {
        let s = [3u8; 32];
        let y = line("x86_64", "2026.12.06", "yt-dlp.exe", &s, "https://x/a");
        let q = line("x86_64", "2026.12.06", "qjs.exe", &s, "https://x/b");
        let text = format!("mdm-ffmpeg-builds 1\nsequence 3\n{y}\n{q}\n");
        let list = crate::ffmpeg::parse(&text).unwrap();
        assert_eq!(list.helpers.len(), 2);
        let b = Build::of(&list.helpers, TOOL, "windows7", "x86_64").unwrap();
        assert_eq!((b.version, b.files.len()), ("2026.12.06", 2));
        assert!(b.folder().starts_with("2026.12.06-"));
        assert!(matches!(
            Build::of(&list.helpers, TOOL, "windows7", "x86"),
            Err(ListError::NoBuild(_))
        ));
        for bad in [
            format!("{text}{y}\n"),
            format!("{text}{}\n", y.replace("yt-dlp.exe", "YT-DLP.EXE")),
            format!(
                "{text}{}\n",
                line("x86_64", "2026.12.07", "a.dll", &s, "https://x/c")
            ),
        ] {
            assert!(crate::ffmpeg::parse(&bad).is_err(), "{bad}");
        }
        let alone =
            crate::ffmpeg::parse(&format!("mdm-ffmpeg-builds 1\nsequence 3\n{q}\n")).unwrap();
        assert!(matches!(
            Build::of(&alone.helpers, TOOL, "windows7", "x86_64"),
            Err(ListError::Unreadable(_))
        ));
        // Another build of the same version: another folder.
        let other = crate::ffmpeg::parse(&format!(
            "mdm-ffmpeg-builds 1\nsequence 4\n{y}\n{}\n",
            line("x86_64", "2026.12.06", "qjs.exe", &[4; 32], "https://x/b")
        ))
        .unwrap();
        let o = Build::of(&other.helpers, TOOL, "windows7", "x86_64").unwrap();
        assert_ne!(o.folder(), b.folder());
    }

    /// The list release.yml signs and publishes reads with Windows 7's yt-dlp and QuickJS, for
    /// 64-bit and 32-bit Windows 7, from the maintainer's Windows 7 builds on GitHub.
    #[test]
    fn the_list_a_release_publishes_has_windows_7s_ytdlp() {
        let list =
            crate::ffmpeg::parse(include_str!("../../../tools/release/ffmpeg-builds.txt")).unwrap();
        for arch in ["x86_64", "x86"] {
            let b = Build::of(&list.helpers, TOOL, "windows7", arch).unwrap();
            let mut names: Vec<&str> = b.files.iter().map(|f| f.name.as_str()).collect();
            names.sort();
            assert!(
                names.contains(&YTDLP) && names.contains(&QUICKJS),
                "{names:?}"
            );
            for f in &b.files {
                assert!(
                    f.url.starts_with(
                        "https://github.com/anefzaoui/mdm-win7-helpers/releases/download/"
                    ),
                    "{}",
                    f.url
                );
            }
        }
    }

    fn sum(data: &[u8]) -> [u8; 32] {
        <sha2::Sha256 as sha2::Digest>::digest(data).into()
    }

    /// End to end against a lab server: a list signed by a key made here (as MDM's release key
    /// signs the real one) installs yt-dlp and QuickJS side by side, QuickJS then found beside it;
    /// the same list again installs nothing; a newer list (the same version built again) installs
    /// that build and keeps the one before; a file that isn't the one the list names, another
    /// key's signature and an older list are refused, and nothing of them is installed.
    #[tokio::test]
    async fn installs_only_what_a_signed_list_names() {
        let files = tempfile::tempdir().unwrap();
        let f = files.path();
        let put = |name: &str, data: &[u8]| {
            std::fs::write(f.join(name), data).unwrap();
            sum(data)
        };
        let ytdlp = put("yt-dlp_x86.exe", b"yt-dlp for Windows 7");
        let qjs = put("qjs_x86.exe", b"QuickJS for Windows 7");
        let qjs2 = put("qjs2_x86.exe", b"QuickJS built again");
        let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
            files: Some(f.to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
        let key = crate::openpgp::TestKey::new();
        let other = crate::openpgp::TestKey::new();
        let public = key.public_armored();
        let signed = move |data: &[u8], sig: &[u8]| crate::signed_by(&public, data, sig);
        let publish = |name: &str, text: &str, by: &crate::openpgp::TestKey| {
            std::fs::write(f.join(name), text).unwrap();
            std::fs::write(f.join(format!("{name}.sig")), by.sign(text.as_bytes())).unwrap();
            lab.url(&format!("/files/{name}"))
        };
        let url = |name: &str| lab.url(&format!("/files/{name}"));
        let list_of = |seq: u64, files: &[(&str, [u8; 32], &str)]| {
            let mut text = format!("mdm-ffmpeg-builds 1\nsequence {seq}\n");
            for (name, sha, served) in files {
                text += &format!(
                    "helper yt-dlp windows7 x86 2026.12.06 {name} {} 20 {}\n",
                    hex::encode(sha),
                    url(served)
                );
            }
            text
        };
        let net = crate::net(mdm_engine::Proxy::None);
        let install = |dir: PathBuf, list: String| {
            let signed = signed.clone();
            let net = net.clone();
            async move {
                let source = Source {
                    list: &list,
                    signed: &signed,
                };
                install_from(&dir, &net, None, None, &source, ("windows7", "x86")).await
            }
        };

        // Accepted: both files, by the names the list gives them, and only them.
        let tools = tempfile::tempdir().unwrap();
        let d = tools.path().to_owned();
        let first = list_of(
            5,
            &[
                (YTDLP, ytdlp, "yt-dlp_x86.exe"),
                (QUICKJS, qjs, "qjs_x86.exe"),
            ],
        );
        let list = publish("good.txt", &first, &key);
        let got = install(d.clone(), list.clone()).await.unwrap();
        assert_eq!(got.latest, "2026.12.06");
        // The record the install wrote (not `crate::installed`: on macOS it passes over a one-file
        // build, which these Windows 7 files are, and it falls back to a yt-dlp on the PATH).
        let now = crate::autoupdate::current_in(&d.join(TOOL)).unwrap();
        assert_eq!(now.version, "2026.12.06");
        assert_eq!(std::fs::read(&now.exe).unwrap(), b"yt-dlp for Windows 7");
        let folder = now.exe.parent().unwrap().to_owned();
        let mut names: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, [QUICKJS, YTDLP]);
        assert_eq!(quickjs(&d), Some(folder.join(QUICKJS)));
        // No download left behind.
        assert!(
            !std::fs::read_dir(d.join(TOOL))
                .unwrap()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().ends_with(".download"))
        );
        // The same list again: nothing to install.
        assert!(
            install(d.clone(), list.clone())
                .await
                .unwrap()
                .settled
                .is_none()
        );

        // A newer list naming the same version built again: installed, the one before kept.
        let second = list_of(
            6,
            &[
                (YTDLP, ytdlp, "yt-dlp_x86.exe"),
                (QUICKJS, qjs2, "qjs2_x86.exe"),
            ],
        );
        let newer_list = publish("newer.txt", &second, &key);
        let got = install(d.clone(), newer_list.clone()).await.unwrap();
        assert!(got.settled.is_some());
        let now = crate::autoupdate::current_in(&d.join(TOOL)).unwrap();
        assert_ne!(now.exe.parent().unwrap(), folder);
        assert_eq!(
            std::fs::read(quickjs(&d).unwrap()).unwrap(),
            b"QuickJS built again"
        );
        assert!(folder.join(YTDLP).is_file(), "the build before is kept");
        assert!(
            install(d.clone(), newer_list)
                .await
                .unwrap()
                .settled
                .is_none()
        );

        // Older than the list seen before (6): refused, though signed.
        let err = install(d.clone(), list).await;
        assert!(
            matches!(
                err,
                Err(Error::YtDlpList(ListError::Older { got: 5, seen: 6 }))
            ),
            "{err:?}"
        );

        // A file that isn't the one the list names: refused, and nothing of it kept.
        let fresh = tempfile::tempdir().unwrap();
        let wrong = publish(
            "wrong.txt",
            &list_of(
                5,
                &[
                    (YTDLP, ytdlp, "yt-dlp_x86.exe"),
                    (QUICKJS, [9; 32], "qjs_x86.exe"),
                ],
            ),
            &key,
        );
        let err = install(fresh.path().to_owned(), wrong).await;
        assert!(
            matches!(err, Err(Error::YtDlpList(ListError::NotListed))),
            "{err:?}"
        );
        // (Not `crate::installed`: it falls back to a yt-dlp on the test computer's PATH.)
        assert!(crate::autoupdate::current_in(&fresh.path().join(TOOL)).is_none());
        let left: Vec<_> = std::fs::read_dir(fresh.path().join(TOOL))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .filter(|n| n != "builds-list.json")
            .collect();
        assert!(left.is_empty(), "{left:?}");

        // Signed by another key: refused.
        let forged = publish("forged.txt", &first, &other);
        let err = install(fresh.path().to_owned(), forged).await;
        assert!(
            matches!(err, Err(Error::YtDlpList(ListError::Unsigned))),
            "{err:?}"
        );
        // (Not `crate::installed`: it falls back to a yt-dlp on the test computer's PATH.)
        assert!(crate::autoupdate::current_in(&fresh.path().join(TOOL)).is_none());
    }
}
