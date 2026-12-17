//! Mister Download Manager updating itself: how this copy was installed, the release file that
//! replaces it, and that file fetched and checked against the release's SHA256SUMS.txt, whose
//! signature by MDM's release key ([`crate::signed_by_mdm`]) is checked first. Putting the file
//! in place is the app's (`crates/app/src/update.rs`): it has to close itself to do it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Error, signed_by_mdm, sum_for};

/// How this copy of MDM was installed: what an update replaces, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    /// Windows, the setup program.
    Installer,
    /// Windows, the portable zip (a `data` folder next to the program).
    PortableZip,
    /// Windows, the plain zip.
    PlainZip,
    /// macOS, the app from the .dmg.
    Dmg,
    AppImage,
    Deb,
    Rpm,
    /// Linux, the plain programs.
    TarGz,
    /// Linux, a package of another package manager (pacman, …): that package manager updates
    /// it, never MDM.
    System,
    /// Built here: never updated from a release.
    Source,
}

impl Install {
    /// This copy's, from where its program is (found once: on Linux it asks the package
    /// managers).
    pub fn detect() -> Install {
        static FOUND: std::sync::OnceLock<Install> = std::sync::OnceLock::new();
        *FOUND.get_or_init(Install::find)
    }

    fn find() -> Install {
        if cfg!(debug_assertions) {
            return Install::Source;
        }
        if mdm_ipc::portable_dir().is_some() {
            return Install::PortableZip;
        }
        let Some(exe) = std::env::current_exe().ok() else {
            return Install::Source;
        };
        let dir = exe.parent().unwrap_or(Path::new("."));
        if cfg!(windows) {
            // The installer leaves its uninstaller next to the program; the zips don't.
            return if dir.join("unins000.exe").is_file() {
                Install::Installer
            } else {
                Install::PlainZip
            };
        }
        if cfg!(target_os = "macos") {
            return if app_bundle(&exe).is_some() {
                Install::Dmg
            } else {
                Install::Source
            };
        }
        if std::env::var_os("APPIMAGE").is_some() {
            return Install::AppImage;
        }
        // A Flatpak: Flatpak updates it (its programs are read-only, in /app), so MDM only says
        // there's a new version, as for another package manager's copy. Every Flatpak sandbox
        // has /.flatpak-info at its root.
        if Path::new("/.flatpak-info").is_file() {
            return Install::System;
        }
        linux_package(&exe, &|tool, args| {
            std::process::Command::new(tool)
                .args(args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
    }

    /// As the bug report form words it (.github/ISSUE_TEMPLATE/bug.yml, "Installed with").
    pub fn label(self) -> &'static str {
        match self {
            Install::Installer => "The installer (setup.exe)",
            Install::PortableZip => "The portable zip",
            Install::PlainZip => "The plain zip",
            Install::Dmg => "The .dmg",
            Install::AppImage => "The AppImage",
            Install::Deb => "The .deb",
            Install::Rpm => "The .rpm",
            Install::TarGz => "The .tar.gz",
            Install::System => "Another package manager",
            Install::Source => "Built from source",
        }
    }

    pub const ALL: [Install; 10] = [
        Install::Installer,
        Install::PortableZip,
        Install::PlainZip,
        Install::Dmg,
        Install::AppImage,
        Install::Deb,
        Install::Rpm,
        Install::TarGz,
        Install::System,
        Install::Source,
    ];

    /// The release files of `version` that replace this kind of copy on this build's processor
    /// ([`Arch::THIS`]), and Windows 7's when this is its build ([`WINDOWS_7`]), the one to take
    /// first first: see [`Install::assets_of`].
    pub fn assets(self, version: &str) -> Vec<String> {
        self.assets_of(Arch::THIS, WINDOWS_7, version)
    }

    /// [`Install::assets_of`] for a build for Windows 10 or later (or another system).
    pub fn assets_on(self, arch: Option<Arch>, version: &str) -> Vec<String> {
        self.assets_of(arch, false, version)
    }

    /// The release files of `version` that replace this kind of copy built for `arch` (the names
    /// tools/installer/build.ps1, build-linux.sh and build-macos.sh give them), the one to take
    /// first first. The x64 Windows files keep the names they had before there were others
    /// (`setup.exe`, `portable.zip`, `x64.zip`), so every copy installed before finds its update;
    /// the others name their processor (`setup-arm64.exe`, `portable-x86.zip`, `arm64.zip`).
    /// `windows_7`: a copy of Windows 7's build (docs/windows-7.md), which updates only to its own
    /// files, named `win7` and the processor (`setup-win7-x64.exe`, `portable-win7-x86.zip`,
    /// `win7-x64.zip`): never to the others, which don't start on Windows 7, and the others never
    /// to its own (none for ARM64, which Windows 7 never ran on). The
    /// Linux files are named without "-experimental" from the release after 0.2.4
    /// (build-linux.sh), and the macOS ones may lose it too: the plain name is looked for first,
    /// then the `…-experimental` one of the releases before. None for a build from source, or for
    /// a processor MDM publishes nothing for (32-bit Linux or Mac; `None`, see [`Arch::THIS`]).
    pub fn assets_of(self, arch: Option<Arch>, windows_7: bool, version: &str) -> Vec<String> {
        let Some(arch) = arch else {
            return Vec::new();
        };
        // Windows 7's own names for Windows' three kinds (the other kinds are other systems',
        // which a Windows 7 build never is).
        let windows_kind = matches!(
            self,
            Install::Installer | Install::PortableZip | Install::PlainZip
        );
        if windows_7 && windows_kind {
            let tail = match (self, arch) {
                (_, Arch::Arm64) => return Vec::new(),
                (Install::Installer, _) => format!("setup-win7-{}.exe", arch.name()),
                (Install::PortableZip, _) => format!("portable-win7-{}.zip", arch.name()),
                _ => format!("win7-{}.zip", arch.name()),
            };
            return vec![format!("MisterDownloadManager-{version}-{tail}")];
        }
        let windows = |kind: &str| match arch {
            Arch::X64 => kind.to_owned(),
            other => format!("{kind}-{}", other.name()),
        };
        let linux = matches!(
            self,
            Install::AppImage | Install::Deb | Install::Rpm | Install::TarGz
        );
        let (tail, ext) = match (self, arch) {
            (Install::System | Install::Source, _) => return Vec::new(),
            (Install::Installer, _) => (windows("setup"), ".exe"),
            (Install::PortableZip, _) => (windows("portable"), ".zip"),
            (Install::PlainZip, _) => (arch.name().to_owned(), ".zip"),
            // One app per processor (tools/installer/build-macos.sh, #25). 0.2.4 and older look
            // for the universal one, find it missing and offer the release's page instead.
            (Install::Dmg, Arch::Arm64) => ("macos-arm64".to_owned(), ".dmg"),
            (Install::Dmg, Arch::X64) => ("macos-x86_64".to_owned(), ".dmg"),
            (_, Arch::X64) if linux => ("linux-x86_64".to_owned(), self.linux_ext()),
            (_, Arch::Arm64) if linux => ("linux-arm64".to_owned(), self.linux_ext()),
            _ => return Vec::new(),
        };
        let name = |tail: &str| format!("MisterDownloadManager-{version}-{tail}{ext}");
        match (self, arch) {
            (Install::Installer | Install::PortableZip | Install::PlainZip, _) => vec![name(&tail)],
            // Linux on ARM came after "-experimental" went: it has no older name.
            (_, Arch::Arm64) if linux => vec![name(&tail)],
            _ => vec![name(&tail), name(&format!("{tail}-experimental"))],
        }
    }

    /// A Linux file's extension.
    fn linux_ext(self) -> &'static str {
        match self {
            Install::AppImage => ".AppImage",
            Install::Deb => ".deb",
            Install::Rpm => ".rpm",
            _ => ".tar.gz",
        }
    }
}

/// Whether this is Windows 7's build (Rust's `win7` targets, docs/windows-7.md): it draws with
/// OpenGL only, has no browser-like connection, and updates only to Windows 7's release files
/// ([`Install::assets_of`]).
pub const WINDOWS_7: bool = cfg!(target_vendor = "win7");

/// The processor a release file is built for, as the Windows files' names say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    /// 64-bit Intel and AMD (x86-64).
    X64,
    /// 64-bit ARM: Windows on ARM, Linux on ARM, Apple Silicon.
    Arm64,
    /// 32-bit Intel and AMD (Windows).
    X86,
}

impl Arch {
    /// This build's processor. A copy built for x64 and run emulated on an ARM PC says x64: it
    /// updates to the x64 files until the ARM build is installed. None for a processor MDM
    /// publishes nothing for (a build from source on RISC-V, ...): it never updates itself.
    pub const THIS: Option<Arch> = if cfg!(target_arch = "x86_64") {
        Some(Arch::X64)
    } else if cfg!(target_arch = "aarch64") {
        Some(Arch::Arm64)
    } else if cfg!(target_arch = "x86") {
        Some(Arch::X86)
    } else {
        None
    };

    /// `x64`, `arm64`, `x86`.
    pub fn name(self) -> &'static str {
        match self {
            Arch::X64 => "x64",
            Arch::Arm64 => "arm64",
            Arch::X86 => "x86",
        }
    }
}

/// Linux: which package manager's package `exe` is, asking each whether it owns the file
/// (`owns(program, arguments)`: it ran and said yes). The .deb's (dpkg), the .rpm's (rpm), or
/// another's (pacman; a program in /usr/bin none of them owns): those MDM leaves to the system's
/// updates. Else the plain programs (.tar.gz), which MDM replaces itself. A path that isn't
/// UTF-8 is never one of the packages'.
fn linux_package(exe: &Path, owns: &dyn Fn(&str, &[&str]) -> bool) -> Install {
    let Some(path) = exe.to_str() else {
        return Install::TarGz;
    };
    if owns("dpkg-query", &["--search", path]) {
        Install::Deb
    } else if owns("rpm", &["--query", "--file", path]) {
        Install::Rpm
    } else if owns("pacman", &["--query", "--owns", path])
        || exe.parent() == Some(Path::new("/usr/bin"))
    {
        Install::System
    } else {
        Install::TarGz
    }
}

/// The `.app` bundle a macOS program runs from (`X.app/Contents/MacOS/program`).
pub fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension().is_some_and(|e| e == "app")
        && exe.parent()?.file_name().is_some_and(|n| n == "MacOS"))
    .then(|| bundle.to_owned())
}

/// How far a download is: bytes so far, and of how many (0 while unknown).
#[derive(Default, Debug)]
pub struct Progress {
    pub got: AtomicU64,
    pub total: AtomicU64,
}

impl Progress {
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| self.got.load(Ordering::Relaxed) as f32 / total as f32)
    }
}

/// Fetch release file `name` from `assets` (name, download address) into `dir` with MDM's own
/// engine (`net`), after checking the release's SHA256SUMS.txt is signed by MDM's key, and check
/// the file against it. Returns the file.
pub async fn fetch(
    assets: &[(String, String)],
    name: &str,
    dir: &Path,
    net: &mdm_engine::Options,
    progress: &Progress,
) -> Result<PathBuf, Error> {
    let url = |file: &str| {
        assets
            .iter()
            .find(|(n, _)| n == file)
            .map(|(_, u)| u.clone())
            .ok_or_else(|| Error::Missing(file.to_owned()))
    };
    let client = crate::client(net, &url("SHA256SUMS.txt")?)?;
    let sums = crate::signed_list(
        &client,
        &url("SHA256SUMS.txt")?,
        &url("SHA256SUMS.txt.sig")?,
        signed_by_mdm,
    )
    .await?;
    let expected =
        sum_for(&sums, name).ok_or_else(|| Error::Missing(format!("checksum for {name}")))?;
    std::fs::create_dir_all(dir)?;
    let file = dir.join(name);
    // Downloaded under a name of its own, renamed once it checks out.
    let part = dir.join(format!("{name}.download"));
    crate::fetch_verified(&url(name)?, &part, expected, net, Some(progress)).await?;
    std::fs::rename(&part, &file)?;
    crate::mark_downloaded(&file, &url(name)?);
    Ok(file)
}

/// Unpack every file of `zip` into `dest`, keeping its folders (nothing can climb out of it).
pub fn unzip(zip: &Path, dest: &Path) -> Result<(), Error> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip)?)
        .map_err(|e| Error::BadRelease(e.to_string()))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| Error::BadRelease(e.to_string()))?;
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        let out = dest.join(path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::io::copy(&mut entry, &mut std::fs::File::create(&out)?)?;
    }
    Ok(())
}

/// The one folder an unpacked release holds (its files are inside it), or `dir` itself.
pub fn single_folder(dir: &Path) -> PathBuf {
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    match entries.as_slice() {
        [only] if only.is_dir() => only.clone(),
        _ => dir.to_owned(),
    }
}

/// The folder in the program's own that [`replace_files`] moves the replaced files into. Only MDM
/// makes it, so the next start ([`clear_replaced`]) can empty it without guessing whose a file is:
/// a `notes.old` or a `backup.old` folder beside the program is the person's.
const REPLACED: &str = ".mdm-replaced";

/// Where the running program `exe` belongs. On Linux a running program's path follows its file:
/// once an update has moved it into [`REPLACED`] (its window closed meanwhile, so the new one
/// wasn't started), it is there, and its place is the folder above.
pub fn program_place(exe: PathBuf) -> PathBuf {
    match (exe.parent(), exe.file_name()) {
        (Some(dir), Some(name)) if dir.ends_with(REPLACED) => dir.with_file_name(name),
        _ => exe,
    }
}

/// Put every file of folder `new` into `target` (the program's folder), keeping `keep` (a
/// portable copy's `data`). A file already there (the running programs too, which Windows lets
/// move on the same drive) is first moved into [`REPLACED`], by its path from `target`. When one
/// can't be put in place, the folder is left as it was: the program in it has to start again.
pub fn replace_files(new: &Path, target: &Path, keep: &[&str]) -> Result<(), Error> {
    let mut landed = Vec::new();
    let done = replace_in(new, target, &target.join(REPLACED), keep, &mut landed);
    if done.is_err() {
        for (to, old) in landed.into_iter().rev() {
            let undone = match old {
                Some(old) => std::fs::rename(old, &to),
                None => std::fs::remove_file(&to),
            };
            if let Err(e) = undone
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!("update: {} couldn't be put back ({e})", to.display());
            }
        }
    }
    done
}

/// `landed`: each place a new file goes to, with where the file it replaces was moved.
fn replace_in(
    new: &Path,
    target: &Path,
    replaced: &Path,
    keep: &[&str],
    landed: &mut Vec<(PathBuf, Option<PathBuf>)>,
) -> Result<(), Error> {
    for entry in std::fs::read_dir(new)?.flatten() {
        let name = entry.file_name();
        if keep.iter().any(|k| name == *k) {
            continue;
        }
        let (from, to, old) = (entry.path(), target.join(&name), replaced.join(&name));
        if from.is_dir() {
            std::fs::create_dir_all(&to)?;
            replace_in(&from, &to, &old, &[], landed)?;
            continue;
        }
        if to.exists() {
            std::fs::create_dir_all(replaced)?;
            let _ = std::fs::remove_file(&old);
            std::fs::rename(&to, &old)?;
            landed.push((to.clone(), Some(old)));
        } else {
            landed.push((to.clone(), None));
        }
        if std::fs::rename(&from, &to).is_err() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// At a start of the program in `dir`: remove the files an update replaced ([`REPLACED`]). One
/// still in use (the old program ending) waits for the next start, and one with nothing in its
/// place (the update was ended there, by a power cut) goes back to it.
pub fn clear_replaced(dir: &Path) {
    fn clear(replaced: &Path, target: &Path) {
        for entry in std::fs::read_dir(replaced).into_iter().flatten().flatten() {
            let (old, new) = (entry.path(), target.join(entry.file_name()));
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                clear(&old, &new);
            } else if std::fs::symlink_metadata(&new).is_ok() {
                let _ = std::fs::remove_file(&old);
            } else {
                let _ = std::fs::rename(&old, &new);
            }
        }
        // Only once it is empty.
        let _ = std::fs::remove_dir(replaced);
    }
    let replaced = dir.join(REPLACED);
    if std::fs::symlink_metadata(&replaced).is_ok_and(|m| m.is_dir()) {
        clear(&replaced, dir);
    }
}

/// The files an MDM package puts in the program's folder itself: the Windows zips'
/// (tools/installer/build.ps1) and the Linux tar.gz's (build-linux.sh).
const OWN_FILES: [&str; 13] = [
    "misterdownloadmanager.exe",
    "misterdownloadmanager-nmhost.exe",
    "misterdownloadmanager-cli.exe",
    "misterdownloadmanager-mcp.exe",
    "LICENSE.txt",
    "ATTRIBUTION.txt",
    "misterdownloadmanager",
    "misterdownloadmanager-nmhost",
    "misterdownloadmanager-cli",
    "misterdownloadmanager-mcp",
    "mdm-firefox.xpi",
    "LICENSE",
    "ATTRIBUTION.md",
];
/// The folders only an MDM package writes there: the browser add-on's.
const OWN_FOLDERS: [&str; 2] = ["extension", "extension-chromium"];

/// After an update made by a version before [`REPLACED`] (0.5.2, 0.6.0's previews), which renamed
/// each replaced file to `<name>.old` where it was: those of the package's own names go, each beside the file that replaced it. One still
/// in use (the browser's host) is moved into [`REPLACED`], for a later start.
pub fn remove_old_names(dir: &Path) {
    fn remove(dir: &Path, name: &Path) {
        let old = dir.join(format!("{}.old", name.display()));
        if dir.join(name).is_file() && old.is_file() && std::fs::remove_file(&old).is_err() {
            let to = dir.join(REPLACED).join(name);
            if let Some(folder) = to.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::rename(&old, &to);
        }
    }
    fn in_own_folder(dir: &Path, folder: &Path) {
        for entry in std::fs::read_dir(dir.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = folder.join(entry.file_name());
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                in_own_folder(dir, &path);
            } else if path.extension().is_some_and(|e| e == "old") {
                remove(dir, &path.with_extension(""));
            }
        }
    }
    for name in OWN_FILES {
        remove(dir, Path::new(name));
    }
    for folder in OWN_FOLDERS {
        if std::fs::symlink_metadata(dir.join(folder)).is_ok_and(|m| m.is_dir()) {
            in_own_folder(dir, Path::new(folder));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server for `files` (published name → fixture file), one answer per connection.
    fn serve(files: Vec<(&'static str, &'static str)>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&conn).read_line(&mut line).unwrap();
                let path = line
                    .split(' ')
                    .nth(1)
                    .unwrap_or("/")
                    .trim_start_matches('/');
                let body = files
                    .iter()
                    .find(|(name, _)| *name == path)
                    .and_then(|(_, f)| std::fs::read(dir.join(f)).ok());
                let mut out = &conn;
                match body {
                    Some(b) => {
                        let head = format!(
                            "HTTP/1.1 200 OK
Content-Length: {}
Connection: close

",
                            b.len()
                        );
                        let _ = out.write_all(head.as_bytes());
                        let _ = out.write_all(&b);
                    }
                    None => {
                        let _ = out.write_all(
                            b"HTTP/1.1 404 Not Found
Content-Length: 0
Connection: close

",
                        );
                    }
                }
            }
        });
        base
    }

    #[tokio::test]
    async fn a_release_file_is_taken_only_from_a_list_signed_by_mdm() {
        let zip = "MisterDownloadManager-9.9.9-x64.zip";
        let setup = "MisterDownloadManager-9.9.9-setup.exe";
        let assets = |base: &str| -> Vec<(String, String)> {
            ["SHA256SUMS.txt", "SHA256SUMS.txt.sig", zip, setup]
                .iter()
                .map(|n| (n.to_string(), format!("{base}/{n}")))
                .collect()
        };
        let base = serve(vec![
            ("SHA256SUMS.txt", "mdm-SHA256SUMS.txt"),
            ("SHA256SUMS.txt.sig", "mdm-SHA256SUMS.txt.sig"),
            (zip, zip),
            // Not what the signed list says it is.
            (setup, "mdm-SHA256SUMS.txt"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        // Through MDM's own engine, as the app fetches it.
        let net = crate::net(mdm_engine::Proxy::None);
        let progress = Progress::default();
        let file = fetch(&assets(&base), zip, dir.path(), &net, &progress)
            .await
            .unwrap();
        let len = std::fs::metadata(&file).unwrap().len();
        assert_eq!(progress.got.load(Ordering::Relaxed), len);
        assert_eq!(progress.fraction(), Some(1.0));
        let out = dir.path().join("out");
        unzip(&file, &out).unwrap();
        assert_eq!(
            std::fs::read(single_folder(&out).join("misterdownloadmanager.exe")).unwrap(),
            b"new program"
        );
        // A file that isn't the one the signed list names is refused, and not kept.
        let err = fetch(
            &assets(&base),
            setup,
            dir.path(),
            &net,
            &Progress::default(),
        )
        .await;
        assert!(matches!(err, Err(Error::BadChecksum)), "{err:?}");
        assert!(!dir.path().join(setup).exists());
        // Nothing of it is left behind (its part file, its resume state).
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(setup))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        // A list signed by another key (yt-dlp's real one) is refused.
        let base = serve(vec![
            ("SHA256SUMS.txt", "SHA2-256SUMS"),
            ("SHA256SUMS.txt.sig", "SHA2-256SUMS.sig"),
            (zip, zip),
        ]);
        let err = fetch(&assets(&base), zip, dir.path(), &net, &Progress::default()).await;
        assert!(matches!(err, Err(Error::BadSignature)), "{err:?}");
    }

    #[test]
    fn every_kind_has_its_release_file() {
        let x64 = Some(Arch::X64);
        assert_eq!(
            Install::Installer.assets_on(x64, "0.2.2"),
            ["MisterDownloadManager-0.2.2-setup.exe"]
        );
        assert_eq!(
            Install::PortableZip.assets_on(x64, "0.2.2"),
            ["MisterDownloadManager-0.2.2-portable.zip"]
        );
        assert_eq!(
            Install::PlainZip.assets_on(x64, "0.2.2"),
            ["MisterDownloadManager-0.2.2-x64.zip"]
        );
        // Linux and macOS: the plain name first, then the one up to 0.2.x.
        for (install, ext) in [
            (Install::TarGz, ".tar.gz"),
            (Install::AppImage, ".AppImage"),
            (Install::Deb, ".deb"),
            (Install::Rpm, ".rpm"),
        ] {
            assert_eq!(
                install.assets_on(x64, "1.0.0"),
                [
                    format!("MisterDownloadManager-1.0.0-linux-x86_64{ext}"),
                    format!("MisterDownloadManager-1.0.0-linux-x86_64-experimental{ext}"),
                ]
            );
        }
        // The .dmg for the Mac's own processor.
        for (arch, name) in [(Arch::Arm64, "arm64"), (Arch::X64, "x86_64")] {
            assert_eq!(
                Install::Dmg.assets_on(Some(arch), "1.0.0"),
                [
                    format!("MisterDownloadManager-1.0.0-macos-{name}.dmg"),
                    format!("MisterDownloadManager-1.0.0-macos-{name}-experimental.dmg"),
                ]
            );
        }
        assert!(Install::Source.assets_on(x64, "1.0.0").is_empty());
        let labels: std::collections::HashSet<_> = Install::ALL.iter().map(|i| i.label()).collect();
        assert_eq!(labels.len(), Install::ALL.len());
    }

    /// Windows on ARM and 32-bit Windows (and Linux on ARM) update to their own processor's
    /// files, never to x64's; what isn't published (32-bit Linux or Mac) is none.
    #[test]
    fn each_processor_updates_to_its_own_files() {
        let (arm, x86) = (Some(Arch::Arm64), Some(Arch::X86));
        assert_eq!(
            Install::Installer.assets_on(arm, "1.0.0"),
            ["MisterDownloadManager-1.0.0-setup-arm64.exe"]
        );
        assert_eq!(
            Install::PortableZip.assets_on(arm, "1.0.0"),
            ["MisterDownloadManager-1.0.0-portable-arm64.zip"]
        );
        assert_eq!(
            Install::PlainZip.assets_on(arm, "1.0.0"),
            ["MisterDownloadManager-1.0.0-arm64.zip"]
        );
        assert_eq!(
            Install::Installer.assets_on(x86, "1.0.0"),
            ["MisterDownloadManager-1.0.0-setup-x86.exe"]
        );
        assert_eq!(
            Install::PortableZip.assets_on(x86, "1.0.0"),
            ["MisterDownloadManager-1.0.0-portable-x86.zip"]
        );
        assert_eq!(
            Install::PlainZip.assets_on(x86, "1.0.0"),
            ["MisterDownloadManager-1.0.0-x86.zip"]
        );
        for (install, ext) in [
            (Install::TarGz, ".tar.gz"),
            (Install::AppImage, ".AppImage"),
            (Install::Deb, ".deb"),
            (Install::Rpm, ".rpm"),
        ] {
            // Linux on ARM came after "-experimental" went.
            assert_eq!(
                install.assets_on(arm, "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-linux-arm64{ext}")]
            );
            assert!(install.assets_on(x86, "1.0.0").is_empty());
        }
        assert!(Install::Dmg.assets_on(x86, "1.0.0").is_empty());
        // A processor MDM publishes nothing for never updates itself.
        for install in Install::ALL {
            assert!(install.assets_on(None, "1.0.0").is_empty());
        }
        // Each kind, processor and Windows (7, or 10 and later) has a name of its own: no copy
        // takes another's file, so a Windows 7 copy never updates to a file that doesn't start
        // there, nor a Windows 10 copy to Windows 7's.
        let windows = |i: Install| {
            matches!(
                i,
                Install::Installer | Install::PortableZip | Install::PlainZip
            )
        };
        let mut seen = std::collections::HashMap::new();
        for arch in [Arch::X64, Arch::Arm64, Arch::X86] {
            for install in Install::ALL {
                // Windows 7's names are for Windows' own three kinds only.
                let lines: &[bool] = if windows(install) {
                    &[false, true]
                } else {
                    &[false]
                };
                for &win7 in lines {
                    for name in install.assets_of(Some(arch), win7, "1.0.0") {
                        assert_eq!(name.contains("-win7-"), win7, "{name}");
                        if let Some(other) = seen.insert(name.clone(), (install, arch, win7)) {
                            panic!("{name}: {other:?} and {:?}", (install, arch, win7));
                        }
                    }
                }
            }
        }
        // Windows 7's build: Windows' three kinds for x64 and x86, none for ARM64; the other
        // kinds (other systems', never a Windows 7 build's) as they are.
        for install in Install::ALL {
            for arch in [Arch::X64, Arch::X86] {
                let names = install.assets_of(Some(arch), true, "1.0.0");
                if windows(install) {
                    assert_eq!(names.len(), 1, "{install:?} {arch:?}");
                } else {
                    assert_eq!(names, install.assets_on(Some(arch), "1.0.0"));
                }
            }
            if windows(install) {
                assert!(
                    install
                        .assets_of(Some(Arch::Arm64), true, "1.0.0")
                        .is_empty()
                );
            }
            assert!(install.assets_of(None, true, "1.0.0").is_empty());
        }
        // This build's own: Windows 7's files if it is Windows 7's.
        assert_eq!(
            Install::Installer.assets("1.0.0"),
            Install::Installer.assets_of(Arch::THIS, WINDOWS_7, "1.0.0")
        );
    }

    /// The Windows names are build.ps1's and mdm.iss's: x64's as before, the others with their
    /// processor.
    #[test]
    fn the_windows_names_are_build_ps1_s() {
        let script = include_str!("../../../tools/installer/build.ps1").replace("\r\n", "\n");
        assert!(script.contains(
            "\nNew-Zip \"MisterDownloadManager-$version-portable$suffix\" $true\nNew-Zip \"MisterDownloadManager-$version-$plain\" $false\n"
        ));
        assert!(script.contains(
            "$suffix = if ($Windows7) { \"-win7-$Arch\" } elseif ($Arch -eq \"x64\") { \"\" } else { \"-$Arch\" }"
        ));
        assert!(script.contains("$plain = if ($Windows7) { \"win7-$Arch\" } else { $Arch }"));
        assert!(script.contains("[ValidateSet(\"x64\", \"arm64\", \"x86\")]"));
        let iss = include_str!("../../../tools/installer/mdm.iss").replace("\r\n", "\n");
        assert!(iss.contains(
            "#ifdef Win7\nOutputBaseFilename=MisterDownloadManager-{#AppVersion}-setup-win7-{#Arch}\n#elif Arch == \"x64\"\nOutputBaseFilename=MisterDownloadManager-{#AppVersion}-setup\n#else\nOutputBaseFilename=MisterDownloadManager-{#AppVersion}-setup-{#Arch}\n#endif"
        ));
        // Windows 7's build (-Windows7), x64 and x86.
        for arch in [Arch::X64, Arch::X86] {
            let a = arch.name();
            assert_eq!(
                Install::Installer.assets_of(Some(arch), true, "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-setup-win7-{a}.exe")]
            );
            assert_eq!(
                Install::PortableZip.assets_of(Some(arch), true, "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-portable-win7-{a}.zip")]
            );
            assert_eq!(
                Install::PlainZip.assets_of(Some(arch), true, "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-win7-{a}.zip")]
            );
        }
        // The version from tools/release/version.py: the names say its display form, Windows'
        // file version its four numbers (a pre-release's below its release's).
        assert!(script.contains("\"/DAppVersion=$version\", \"/DFileVersion=$($forms.win4)\""));
        assert!(iss.contains("\nVersionInfoVersion={#FileVersion}\n"));
        for arch in [Arch::X64, Arch::Arm64, Arch::X86] {
            let (a, suffix) = match arch {
                Arch::X64 => ("x64", String::new()),
                other => (other.name(), format!("-{}", other.name())),
            };
            assert_eq!(
                Install::Installer.assets_on(Some(arch), "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-setup{suffix}.exe")]
            );
            assert_eq!(
                Install::PortableZip.assets_on(Some(arch), "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-portable{suffix}.zip")]
            );
            assert_eq!(
                Install::PlainZip.assets_on(Some(arch), "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-{a}.zip")]
            );
        }
    }

    /// The Linux names looked for first are the ones tools/installer/build-linux.sh gives its
    /// files ("$name" plus the extension), so a release and Update now agree.
    #[test]
    fn the_linux_names_are_build_linux_sh_s() {
        let script = include_str!("../../../tools/installer/build-linux.sh").replace("\r\n", "\n");
        assert!(
            script.contains("\nname=\"MisterDownloadManager-$version-linux-$arch\"\n"),
            "build-linux.sh names its files differently"
        );
        // The packages' own versions (0.6.0~pre.1: apt and dnf upgrade it to 0.6.0).
        assert!(
            script.contains("\nVersion: $version_deb\n")
                && script.contains("\nVersion: $version_rpm\n")
        );
        // Its processors, as the names say them.
        for (machine, arch) in [("x86_64", "x86_64"), ("aarch64", "arm64")] {
            assert!(
                script.contains(&format!("\n  {machine}) arch={arch} ")),
                "build-linux.sh builds no {machine}"
            );
        }
        for (install, ext) in [
            (Install::TarGz, ".tar.gz"),
            (Install::AppImage, ".AppImage"),
            (Install::Deb, ".deb"),
            (Install::Rpm, ".rpm"),
        ] {
            assert!(
                script.contains(&format!("\"$dist/$name{ext}\"")),
                "build-linux.sh makes no {ext}"
            );
            assert_eq!(
                install.assets_on(Some(Arch::X64), "1.0.0")[0],
                format!("MisterDownloadManager-1.0.0-linux-x86_64{ext}")
            );
            assert_eq!(
                install.assets_on(Some(Arch::Arm64), "1.0.0")[0],
                format!("MisterDownloadManager-1.0.0-linux-arm64{ext}")
            );
        }
    }

    /// Linux: the package manager that owns the program decides; the plain programs elsewhere.
    #[test]
    fn a_linux_copy_knows_its_package_manager() {
        let owner = |who: &'static str| {
            move |tool: &str, args: &[&str]| {
                assert_eq!(args.last(), Some(&"/usr/bin/misterdownloadmanager"));
                tool == who
            }
        };
        let exe = Path::new("/usr/bin/misterdownloadmanager");
        assert_eq!(linux_package(exe, &owner("dpkg-query")), Install::Deb);
        assert_eq!(linux_package(exe, &owner("rpm")), Install::Rpm);
        // An Arch package (pacman), or in /usr/bin with no package manager MDM knows: the
        // system's.
        assert_eq!(linux_package(exe, &owner("pacman")), Install::System);
        assert_eq!(linux_package(exe, &owner("none")), Install::System);
        // On Debian with rpm's tools installed too: still the .deb's.
        let both = |tool: &str, _: &[&str]| tool == "dpkg-query" || tool == "rpm";
        assert_eq!(linux_package(exe, &both), Install::Deb);
        // The .tar.gz unpacked in the home folder, /opt or /usr/local: MDM's own to replace.
        let nobody = |_: &str, _: &[&str]| false;
        let home = Path::new("/home/me/MisterDownloadManager/misterdownloadmanager");
        assert_eq!(linux_package(home, &nobody), Install::TarGz);
        assert_eq!(
            linux_package(Path::new("/opt/mdm/misterdownloadmanager"), &nobody),
            Install::TarGz
        );
        assert_eq!(
            linux_package(Path::new("/usr/local/bin/misterdownloadmanager"), &nobody),
            Install::TarGz
        );
        // MDM updates neither another package manager's copy nor a build of its own.
        assert!(Install::System.assets("1.0.0").is_empty());
    }

    #[test]
    fn bundles_on_a_mac() {
        let exe = Path::new(
            "/Applications/Mister Download Manager.app/Contents/MacOS/misterdownloadmanager",
        );
        assert_eq!(
            app_bundle(exe).as_deref(),
            Some(Path::new("/Applications/Mister Download Manager.app"))
        );
        assert_eq!(
            app_bundle(Path::new("/usr/bin/misterdownloadmanager")),
            None
        );
    }

    fn write(root: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    /// Every file under `root`, by its path from there, with what is in it.
    fn files(root: &Path) -> Vec<(String, String)> {
        fn walk(root: &Path, dir: &Path, found: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, found);
                } else {
                    let name = path.strip_prefix(root).unwrap().to_string_lossy();
                    let text = std::fs::read_to_string(&path).unwrap();
                    found.push((name.replace('\\', "/"), text));
                }
            }
        }
        let mut found = Vec::new();
        walk(root, root, &mut found);
        found.sort();
        found
    }

    fn expect(list: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut list: Vec<_> = list
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        list.sort();
        list
    }

    /// What a person keeps beside a portable copy, with names an update's clean-up once took.
    const THEIRS: [(&str, &str); 4] = [
        ("backup-2025.old/thesis.docx", "mine"),
        ("data/downloads.json", "mine"),
        ("notes.old", "mine"),
        ("sub/deep/config.old", "mine"),
    ];

    #[test]
    fn an_update_replaces_its_files_and_the_next_start_removes_only_those() {
        let root = tempfile::tempdir().unwrap();
        let (new, target) = (root.path().join("new"), root.path().join("app"));
        write(
            &new,
            &[
                ("mdm.exe", "new"),
                ("extension/manifest.json", "new"),
                ("data", "must not land"),
            ],
        );
        write(&target, &THEIRS);
        write(
            &target,
            &[("mdm.exe", "old"), ("extension/manifest.json", "old")],
        );
        replace_files(&new, &target, &["data"]).unwrap();
        let updated = [("extension/manifest.json", "new"), ("mdm.exe", "new")];
        let aside = [
            (".mdm-replaced/extension/manifest.json", "old"),
            (".mdm-replaced/mdm.exe", "old"),
        ];
        assert_eq!(
            files(&target),
            expect(&[&THEIRS[..], &updated, &aside].concat())
        );
        clear_replaced(&target);
        assert_eq!(files(&target), expect(&[&THEIRS[..], &updated].concat()));
        assert!(!target.join(REPLACED).exists());
        // The starts after it have nothing to remove.
        clear_replaced(&target);
        assert_eq!(files(&target), expect(&[&THEIRS[..], &updated].concat()));
    }

    /// One file that can't be put in place (an antivirus, a file in the way) and the folder is as
    /// it was, the files replaced before it too: the program in it starts again.
    #[test]
    fn an_update_that_fails_leaves_the_folder_as_it_was() {
        let root = tempfile::tempdir().unwrap();
        let (new, target) = (root.path().join("new"), root.path().join("app"));
        let names = ["a.exe", "b.exe", "c.exe", "d.exe", "extension/x.js"];
        write(&target, &THEIRS);
        for name in names {
            write(&new, &[(name, "new")]);
            write(&target, &[(name, "old")]);
        }
        write(&new, &[("added-1.txt", "new"), ("zz-added.txt", "new")]);
        // In the way of where c.exe is moved to: a folder that isn't empty.
        write(&target, &[(".mdm-replaced/c.exe/in-the-way", "x")]);
        let before = files(&target);
        replace_files(&new, &target, &[]).unwrap_err();
        assert_eq!(files(&target), before);
        // Out of the way, the same update goes through, in the same session.
        std::fs::remove_dir_all(target.join(REPLACED)).unwrap();
        for name in names {
            write(&new, &[(name, "new")]);
        }
        replace_files(&new, &target, &[]).unwrap();
        clear_replaced(&target);
        for name in names {
            assert_eq!(std::fs::read_to_string(target.join(name)).unwrap(), "new");
        }
    }

    /// An update ended between moving a file away and putting the new one in place left the
    /// only copy in the folder the next start empties: it goes back instead.
    #[test]
    fn a_replaced_file_with_nothing_in_its_place_goes_back() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path();
        write(
            target,
            &[
                ("mdm.exe", "new"),
                (".mdm-replaced/mdm.exe", "old"),
                (".mdm-replaced/mdm-nmhost.exe", "old"),
                (".mdm-replaced/extension/background.js", "old"),
            ],
        );
        std::fs::create_dir(target.join("extension")).unwrap();
        clear_replaced(target);
        assert_eq!(
            files(target),
            expect(&[
                ("extension/background.js", "old"),
                ("mdm-nmhost.exe", "old"),
                ("mdm.exe", "new"),
            ])
        );
        assert!(!target.join(REPLACED).exists());
    }

    /// Earlier versions' updates left `<name>.old` files: only the package's own go, beside what replaced
    /// them.
    #[test]
    fn after_an_older_versions_update_only_the_packages_own_names_go() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path();
        let stay = [
            ("misterdownloadmanager.exe", "new"),
            ("LICENSE.txt", "new"),
            ("extension/chromium/background.js", "new"),
            // Nothing replaced these, so no update set them aside.
            ("misterdownloadmanager-cli.exe.old", "mine"),
            ("extension/chromium/orphan.old", "mine"),
            ("misterdownloadmanager-settings.old", "mine"),
        ];
        write(target, &[&THEIRS[..], &stay].concat());
        write(
            target,
            &[
                ("misterdownloadmanager.exe.old", "old"),
                ("LICENSE.txt.old", "old"),
                ("extension/chromium/background.js.old", "old"),
            ],
        );
        remove_old_names(target);
        assert_eq!(files(target), expect(&[&THEIRS[..], &stay].concat()));
    }

    /// A program still running (Windows won't delete it, but lets it move): out of the way now,
    /// removed by a start after it ended.
    #[cfg(windows)]
    #[test]
    fn a_replaced_program_still_running_goes_at_a_later_start() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path();
        let (host, old) = (OWN_FILES[1], format!("{}.old", OWN_FILES[1]));
        write(target, &[(host, "new")]);
        // Any program that waits: run from the file, as the browser runs its host.
        let system = std::env::var_os("SystemRoot").unwrap();
        std::fs::copy(
            Path::new(&system).join("System32").join("cmd.exe"),
            target.join(&old),
        )
        .unwrap();
        let mut running = std::process::Command::new(target.join(&old))
            .arg("/k")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        remove_old_names(target);
        assert!(!target.join(&old).exists());
        assert!(target.join(REPLACED).join(host).exists());
        clear_replaced(target);
        assert!(target.join(REPLACED).join(host).exists(), "still running");
        running.kill().unwrap();
        running.wait().unwrap();
        clear_replaced(target);
        assert_eq!(files(target), expect(&[(host, "new")]));
    }

    #[test]
    fn a_program_an_update_moved_away_still_knows_its_place() {
        let place = PathBuf::from("/opt/mdm/misterdownloadmanager");
        let moved = PathBuf::from("/opt/mdm/.mdm-replaced/misterdownloadmanager");
        assert_eq!(program_place(moved), place);
        assert_eq!(program_place(place.clone()), place);
    }

    /// The package's own names are the build scripts'.
    #[test]
    fn the_packages_own_names_are_the_build_scripts() {
        let ps1 = include_str!("../../../tools/installer/build.ps1").replace("\r\n", "\n");
        let programs = ps1.split_once("$programs = ").unwrap().1;
        let programs: Vec<&str> = programs
            .split_once("\n\n")
            .unwrap()
            .0
            .split(',')
            .map(|p| p.trim().trim_matches('"'))
            .collect();
        assert_eq!(programs, OWN_FILES[..4]);
        assert!(
            ps1.contains("foreach ($exe in $programs) { Copy-Item (Join-Path $bin $exe) $stage }")
        );
        for name in ["LICENSE.txt", "ATTRIBUTION.txt", r"extension\chromium"] {
            assert!(
                ps1.contains(&format!(r#"(Join-Path $stage "{name}")"#)),
                "{name}"
            );
        }
        let sh = include_str!("../../../tools/installer/build-linux.sh").replace("\r\n", "\n");
        assert!(sh.contains(&format!("programs=({})", OWN_FILES[6..10].join(" "))));
        assert!(sh.contains(r#""$plain/extension-chromium""#));
        assert!(sh.contains(r#"mdm-firefox.xpi" "$plain/""#));
        assert!(sh.contains(r#"cp "$root/LICENSE" "$root/ATTRIBUTION.md" "$plain/""#));
    }

    #[test]
    fn a_zip_unpacks_into_its_folder_and_nothing_climbs_out() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("r.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("MisterDownloadManager-9.9.9-x64/mdm.exe", opts)
            .unwrap();
        w.write_all(b"exe").unwrap();
        w.start_file("../escape.txt", opts).unwrap();
        w.write_all(b"no").unwrap();
        w.finish().unwrap();
        let out = root.path().join("out");
        unzip(&zip_path, &out).unwrap();
        let folder = single_folder(&out);
        assert_eq!(std::fs::read(folder.join("mdm.exe")).unwrap(), b"exe");
        assert!(!root.path().join("escape.txt").exists());
    }
}
