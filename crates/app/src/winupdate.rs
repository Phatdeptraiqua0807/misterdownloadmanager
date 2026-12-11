//! Windows 7's yt-dlp needs a Windows update (mdm_tools' `winupdate`): on a Windows 7 SP1 whose
//! kernel32 lacks `AddDllDirectory` (win32.rs), the yt-dlp built for Windows 7 can't start. Where
//! MDM offers or uses that yt-dlp (the first start's Video helpers, Helpers, Download video), it
//! says so and offers "Install the Windows update": a confirmation first, then MDM downloads
//! Microsoft's own package through its engine (its SHA-256 pinned), and runs Windows Update
//! Standalone Installer (`wusa.exe`) on it with Windows' administrator prompt, its own windows
//! shown: nothing silent, the prompt never bypassed. How it ended is said as it is (installed, a
//! restart needed, the prompt answered No, failed), and then yt-dlp is installed again.
//!
//! One update at a time for the whole app: its stage is shared by every window that shows it.

use std::sync::{Arc, Mutex};

/// How running Microsoft's installer ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Installed; nothing more to do.
    Installed,
    /// Installed, or installed before, and Windows needs a restart to finish it.
    Restart,
    /// The administrator prompt (or the installer's own question) was answered No.
    Cancelled,
    /// Windows says the update isn't for this computer.
    NotForThisWindows,
    /// It failed: why, in English (an error code or the system's words).
    Failed(String),
}

/// Where the update stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Idle,
    /// The confirmation is open.
    Asking,
    /// Microsoft's package is being downloaded: how far, when known.
    Downloading(Option<f32>),
    /// Windows' installer is running.
    Installing,
    /// It ended.
    Done(Ended),
}

static STAGE: Mutex<Stage> = Mutex::new(Stage::Idle);

/// What `wusa.exe` (or the prompt before it) answered, as said to the person: `missing`, whether
/// the functions yt-dlp needs are still missing in this run of MDM (they can't come until Windows
/// restarts, since its kernel32 is loaded already).
pub fn ended(answer: Result<u32, String>, missing: bool) -> Ended {
    /// Windows Update's "installed, restart to finish" (ERROR_SUCCESS_REBOOT_REQUIRED and
    /// WU_S_REBOOT_REQUIRED).
    const RESTART: [u32; 2] = [3010, 0x0024_0005];
    /// WU_S_ALREADY_INSTALLED.
    const ALREADY: u32 = 0x0024_0006;
    /// ERROR_CANCELLED, alone and as an HRESULT.
    const CANCELLED: [u32; 2] = [1223, 0x8007_04C7];
    /// WU_E_NOT_APPLICABLE.
    const NOT_APPLICABLE: u32 = 0x8024_0017;
    match answer {
        Err(why) if why == "cancelled" => Ended::Cancelled,
        Err(why) => Ended::Failed(why),
        Ok(0) | Ok(ALREADY) if missing => Ended::Restart,
        Ok(0) | Ok(ALREADY) => Ended::Installed,
        Ok(code) if RESTART.contains(&code) => Ended::Restart,
        Ok(code) if CANCELLED.contains(&code) => Ended::Cancelled,
        Ok(NOT_APPLICABLE) => Ended::NotForThisWindows,
        Ok(code) => Ended::Failed(format!("Windows Update Standalone Installer: 0x{code:08X}")),
    }
}

/// Whether the yt-dlp of MDM's Windows 7 build can't start on this Windows until the update is in:
/// the Windows 7 build, `AddDllDirectory` missing, and no update installed in this run that
/// brought it (one needing a restart still counts).
pub fn needed() -> bool {
    if !mdm_tools::update::WINDOWS_7 {
        return false;
    }
    static MISSING: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *MISSING.get_or_init(missing_here) && stage() != Stage::Done(Ended::Installed)
}

#[cfg(windows)]
fn missing_here() -> bool {
    // Tests only (feature `test-update`): the Windows 7 build's prompt on a Windows that has the
    // functions (its screenshots off the screens).
    #[cfg(feature = "test-update")]
    if std::env::var_os("MDM_TEST_NO_DLL_DIRECTORIES").is_some() {
        return true;
    }
    crate::win32::dll_directories_missing()
}

#[cfg(unix)]
fn missing_here() -> bool {
    crate::unix::dll_directories_missing()
}

/// Where the update stands now.
pub fn stage() -> Stage {
    STAGE.lock().unwrap().clone()
}

fn set(stage: Stage, ctx: &egui::Context) {
    *STAGE.lock().unwrap() = stage;
    ctx.request_repaint();
}

/// Whether it is under way (asked, downloading, installing): its button is greyed meanwhile.
pub fn busy() -> bool {
    matches!(
        stage(),
        Stage::Asking | Stage::Downloading(_) | Stage::Installing
    )
}

/// Whether its button can be pressed: nothing under way, and not installed already waiting for
/// the restart.
pub fn offerable() -> bool {
    !busy() && stage() != Stage::Done(Ended::Restart)
}

/// The button that starts it, the same everywhere.
pub fn button_label() -> &'static str {
    // i18n: button where MDM's Windows 7 version offers yt-dlp and Windows lacks the update it needs: download Microsoft's update and install it (asks first)
    crate::i18n::mark("Install the Windows update")
}

/// What its row or line says: why yt-dlp needs it, or how it stands.
pub fn status() -> String {
    use crate::i18n::{fmt, t};
    let kb = package().kb;
    match stage() {
        Stage::Idle | Stage::Asking => fmt(
            // i18n: Windows 7: yt-dlp can't start without a Windows update this computer lacks; {kb} = its number (KB3063858)
            t(
                "yt-dlp needs a Windows update first: Microsoft's {kb}, which this Windows 7 doesn't have yet.",
            ),
            &[("kb", kb)],
        ),
        Stage::Downloading(Some(f)) => fmt(
            // i18n: Windows 7: MDM is downloading Microsoft's update; {kb} = its number, {percent} = how far, a number
            t("Downloading Microsoft's {kb}... {percent}%"),
            &[("kb", kb), ("percent", &format!("{:.0}", f * 100.0))],
        ),
        Stage::Downloading(None) => fmt(
            // i18n: Windows 7: MDM is starting to download Microsoft's update; {kb} = its number
            t("Downloading Microsoft's {kb}..."),
            &[("kb", kb)],
        ),
        Stage::Installing => fmt(
            // i18n: Windows 7: Windows' own installer is installing the update (its window and the administrator prompt are Windows'); {kb} = its number
            t("Windows is installing {kb}: follow its window."),
            &[("kb", kb)],
        ),
        Stage::Done(Ended::Installed) => fmt(
            // i18n: Windows 7: the update is installed and yt-dlp can start
            t("{kb} is installed: yt-dlp works now."),
            &[("kb", kb)],
        ),
        Stage::Done(Ended::Restart) => fmt(
            // i18n: Windows 7: the update is installed, and Windows must restart before yt-dlp can start
            t("{kb} is installed: restart the computer, then yt-dlp works."),
            &[("kb", kb)],
        ),
        Stage::Done(Ended::Cancelled) => fmt(
            // i18n: Windows 7: the person said No to Windows' administrator prompt or to the installer; nothing was installed
            t("{kb} wasn't installed: Windows' prompt was answered No."),
            &[("kb", kb)],
        ),
        Stage::Done(Ended::NotForThisWindows) => fmt(
            // i18n: Windows 7: Windows' installer says the update doesn't apply to this computer
            t("Windows says {kb} isn't for this computer, so it wasn't installed."),
            &[("kb", kb)],
        ),
        Stage::Done(Ended::Failed(why)) => fmt(
            // i18n: Windows 7: the update couldn't be downloaded or installed; {error} = why
            t("{kb} wasn't installed: {error}"),
            &[("kb", kb), ("error", &why)],
        ),
    }
}

/// [`status`] for a one-line place (Helpers' row): why, in short; how it stands, as in
/// [`status`].
pub fn status_short() -> String {
    match stage() {
        Stage::Idle | Stage::Asking => crate::i18n::fmt(
            // i18n: Helpers, yt-dlp's row on Windows 7 (one line): yt-dlp can't start without a Windows update this computer lacks; {kb} = its number (KB3063858)
            crate::i18n::t("Needs Microsoft's update {kb} first"),
            &[("kb", package().kb)],
        ),
        _ => status(),
    }
}

/// Whether its line is a failure (said in the error colour).
pub fn failed() -> bool {
    matches!(
        stage(),
        Stage::Done(Ended::Cancelled | Ended::NotForThisWindows | Ended::Failed(_))
    )
}

/// Microsoft's package for this Windows (64-bit or 32-bit Windows, whatever MDM's build).
fn package() -> &'static mdm_tools::winupdate::Package {
    #[cfg(windows)]
    let os_64_bit = crate::win32::windows_is_64_bit();
    #[cfg(unix)]
    let os_64_bit = cfg!(target_pointer_width = "64");
    mdm_tools::winupdate::package(os_64_bit)
}

/// "Install the Windows update" pressed: asks first, then downloads, installs and says how it
/// ended, then installs yt-dlp again (`after`, with MDM's tools folder). Does nothing while one is
/// under way.
pub fn start(rt: &tokio::runtime::Handle, ctx: &egui::Context) {
    {
        let mut stage = STAGE.lock().unwrap();
        if matches!(
            *stage,
            Stage::Asking | Stage::Downloading(_) | Stage::Installing
        ) {
            return;
        }
        *stage = Stage::Asking;
    }
    let ctx = ctx.clone();
    rt.spawn(async move {
        let package = package();
        let text = crate::i18n::fmt(
            // i18n: the confirmation before MDM installs Microsoft's update on Windows 7; {kb} = its number (KB3063858)
            crate::i18n::t(
                "yt-dlp needs Microsoft's update {kb} for Windows 7. MDM downloads it from Microsoft, checks it, and opens Windows' own installer for it. Windows asks for administrator rights, and may need to restart the computer afterwards.\n\nInstall it?",
            ),
            &[("kb", package.kb)],
        );
        // i18n: the title of the confirmation before MDM installs Microsoft's update on Windows 7
        let title = crate::i18n::mark("Install a Windows update");
        if !crate::dialogs::confirm(title, text).await {
            set(Stage::Idle, &ctx);
            return;
        }
        let Some(dir) = mdm_tools::tools_dir() else {
            set(Stage::Done(Ended::Failed("no tools folder".into())), &ctx);
            return;
        };
        set(Stage::Downloading(None), &ctx);
        let progress = Arc::new(mdm_tools::update::Progress::default());
        let watch = {
            let (progress, ctx) = (progress.clone(), ctx.clone());
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    let mut stage = STAGE.lock().unwrap();
                    if !matches!(*stage, Stage::Downloading(_)) {
                        break;
                    }
                    *stage = Stage::Downloading(progress.fraction());
                    drop(stage);
                    ctx.request_repaint();
                }
            })
        };
        let net = crate::settings::own_net();
        let got = mdm_tools::winupdate::fetch(&dir, package, &net, Some(&progress)).await;
        watch.abort();
        // Held open from its check until Windows' installer ends: nobody can change or replace
        // the file in between (others may only read it, as the installer does).
        let held = got.and_then(|msu| {
            let mut file = open_held(&msu)?;
            mdm_tools::winupdate::check(&mut file, package)?;
            Ok((msu, file))
        });
        let (msu, held) = match held {
            Ok(got) => got,
            Err(e) => {
                tracing::warn!("{}: not downloaded or not the pinned file: {e}", package.kb);
                set(Stage::Done(Ended::Failed(crate::errors::tools(&e))), &ctx);
                return;
            }
        };
        set(Stage::Installing, &ctx);
        let answer = tokio::task::spawn_blocking(move || {
            let answer = install(&msu);
            drop(held);
            answer
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        tracing::info!("{}: Windows Update Standalone Installer: {answer:?}", package.kb);
        let end = ended(answer, needed_still());
        let retry = matches!(end, Ended::Installed | Ended::Restart);
        set(Stage::Done(end), &ctx);
        // yt-dlp again: installed now (it runs at once, or after the restart).
        if retry && mdm_tools::installed(&dir).is_none() {
            let now = mdm_tools::autoupdate::unix_now();
            if let Err(e) =
                mdm_tools::autoupdate::install_own(&dir, mdm_tools::autoupdate::Tool::YtDlp, &net, now)
                    .await
            {
                tracing::warn!("yt-dlp after the Windows update: {e}");
            }
            ctx.request_repaint();
        }
    });
}

/// Whether the functions are still missing in this run (always, once missing: kernel32 is loaded).
fn needed_still() -> bool {
    missing_here()
}

/// `path` opened to be checked and held until the installer ends (win32.rs `open_held`).
fn open_held(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    #[cfg(windows)]
    return crate::win32::open_held(path);
    #[cfg(unix)]
    return crate::unix::open_held(path);
}

/// Windows Update Standalone Installer on `msu`, with the administrator prompt, its windows shown:
/// System32's, as Windows names its folder (win32.rs `system_folder`, mdm_tools' `wusa`, which
/// says why not Sysnative's for a 32-bit MDM).
#[cfg(windows)]
fn install(msu: &std::path::Path) -> Result<u32, String> {
    let system =
        crate::win32::system_folder().ok_or("Windows' System32 folder couldn't be found")?;
    let wusa = mdm_tools::winupdate::wusa(&system);
    tracing::info!("Windows Update Standalone Installer: {}", wusa.display());
    crate::win32::run_elevated(&wusa, &format!("\"{}\"", msu.display()), true)
}

#[cfg(unix)]
fn install(_msu: &std::path::Path) -> Result<u32, String> {
    Err("Windows only".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_answer_is_said_as_it_is() {
        // Installed, and this run can see the functions (never for kernel32, but said right).
        assert_eq!(ended(Ok(0), false), Ended::Installed);
        // Installed, the functions only after a restart.
        assert_eq!(ended(Ok(0), true), Ended::Restart);
        assert_eq!(ended(Ok(3010), true), Ended::Restart);
        assert_eq!(ended(Ok(3010), false), Ended::Restart);
        assert_eq!(ended(Ok(0x0024_0005), true), Ended::Restart);
        // Installed before, waiting for its restart.
        assert_eq!(ended(Ok(0x0024_0006), true), Ended::Restart);
        assert_eq!(ended(Ok(0x0024_0006), false), Ended::Installed);
        // The administrator prompt answered No, or the installer's own question.
        assert_eq!(ended(Err("cancelled".into()), true), Ended::Cancelled);
        assert_eq!(ended(Ok(1223), true), Ended::Cancelled);
        assert_eq!(ended(Ok(0x8007_04C7), true), Ended::Cancelled);
        assert_eq!(ended(Ok(0x8024_0017), true), Ended::NotForThisWindows);
        // Anything else is a failure, with its code.
        assert_eq!(
            ended(Ok(0x8024_200B), true),
            Ended::Failed("Windows Update Standalone Installer: 0x8024200B".into())
        );
        assert_eq!(
            ended(
                Err("The system cannot find the file specified.".into()),
                true
            ),
            Ended::Failed("The system cannot find the file specified.".into())
        );
    }

    #[test]
    fn only_windows_7_s_build_asks() {
        // This build (not Windows 7's) never needs it, whatever its Windows.
        if !mdm_tools::update::WINDOWS_7 {
            assert!(!needed());
        }
    }
}
