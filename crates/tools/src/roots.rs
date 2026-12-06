//! The system's trusted root certificates in one PEM file, for a helper whose TLS library can't
//! read the system's store itself (#2330).
//!
//! yt-dlp asked to use the system's certificates (`--compat-options no-certifi`, #955) calls
//! Python's `ssl` `load_default_certs()`. On Windows that reads the Windows store, but on macOS
//! and Linux it is OpenSSL's `set_default_verify_paths()` alone: the folder yt-dlp's own OpenSSL
//! was built with (on macOS the python.org framework's, which most Macs don't have; the Keychain
//! is never read), or the file `SSL_CERT_FILE` names. A CA the system trusts (a company's, an
//! antivirus's or an HTTPS-reading proxy's, as MDM's own connections and the browsers trust it)
//! was refused there. So MDM writes the roots the system trusts (`rustls-native-certs`: on macOS
//! the Keychain's trust settings, the user's and the admin's included; on Linux the
//! distribution's bundle) to `<data dir>/system-certificates.pem` and points `SSL_CERT_FILE` at
//! it. The file is written again on its first use in each run of MDM and once it is an hour old,
//! so a CA trusted or removed since is followed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// The file's name in MDM's data folder.
pub const FILE: &str = "system-certificates.pem";

/// How long a written file is used before it is read from the system again.
const STALE: Duration = Duration::from_secs(60 * 60);

/// Does this system's TLS library in the helpers need the file? Not on Windows, where Python
/// reads the Windows store itself (and Windows fetches a root the first time a connection needs
/// it, which a copy would miss), and not on Android, whose Python gets Android's own certificate
/// checks (`mdm-android`).
pub const NEEDED: bool = cfg!(all(unix, not(target_os = "android")));

/// `certs` (DER) as PEM text, each once, in the order given.
pub fn pem<C: AsRef<[u8]>>(certs: &[C]) -> String {
    use base64::Engine as _;
    let mut seen = std::collections::HashSet::new();
    let mut out = String::new();
    for der in certs.iter().map(AsRef::as_ref) {
        if der.is_empty() || !seen.insert(der) {
            continue;
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(der);
        out.push_str("-----BEGIN CERTIFICATE-----\n");
        for line in b64.as_bytes().chunks(64) {
            // Base64 is ASCII, so every chunk is valid text.
            out.push_str(std::str::from_utf8(line).unwrap_or_default());
            out.push('\n');
        }
        out.push_str("-----END CERTIFICATE-----\n");
    }
    out
}

/// Is a file written at `written` (None: never in this run, or it is gone) to be written again
/// at `now`? A clock set back counts as stale.
fn stale(written: Option<SystemTime>, now: SystemTime) -> bool {
    written.is_none_or(|at| now.duration_since(at).map_or(true, |age| age >= STALE))
}

/// Write the system's roots to `path` (atomically): how many, or why not. None written (an
/// empty or unreadable store) leaves an older file as it was.
pub fn write_system_roots(path: &Path) -> Result<usize, String> {
    let found = rustls_native_certs::load_native_certs();
    for e in &found.errors {
        tracing::info!("the system's certificates: {e}");
    }
    if found.certs.is_empty() {
        return Err("the system's store gave no certificate".into());
    }
    let text = pem(&found.certs);
    craft_atomic::atomic_write(path, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(found.certs.len())
}

/// When this run of MDM last wrote the file.
static WRITTEN: Mutex<Option<SystemTime>> = Mutex::new(None);

/// The file of the system's roots in `dir`, written or refreshed when [`stale`]; None when it
/// can't be written (the helper then uses what it finds itself, as before).
pub fn system_roots_in(dir: &Path) -> Option<PathBuf> {
    let path = dir.join(FILE);
    let mut written = WRITTEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = SystemTime::now();
    if !stale(*written, now) && path.is_file() {
        return Some(path);
    }
    match write_system_roots(&path) {
        Ok(n) => {
            tracing::info!("the system's {n} root certificates written for yt-dlp");
            *written = Some(now);
            Some(path)
        }
        Err(e) => {
            tracing::warn!("couldn't write the system's certificates for yt-dlp: {e}");
            path.is_file().then_some(path)
        }
    }
}

/// Point `cmd`'s TLS library (OpenSSL, as Python's `ssl` uses it) at the system's roots, where
/// it can't read them itself ([`NEEDED`]). `SSL_CERT_FILE` is what `set_default_verify_paths()`
/// reads first; ffmpeg, run by yt-dlp, inherits it.
pub fn give_system_roots(cmd: &mut Command) {
    if let Some(dir) = mdm_ipc::data_dir() {
        give_system_roots_in(cmd, &dir);
    }
}

/// [`give_system_roots`] with the file in `dir`.
fn give_system_roots_in(cmd: &mut Command, dir: &Path) {
    if !NEEDED {
        return;
    }
    if let Some(path) = system_roots_in(dir) {
        cmd.env("SSL_CERT_FILE", path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    /// The DER blocks of PEM `text`.
    fn blocks(text: &str) -> Vec<Vec<u8>> {
        text.split("-----BEGIN CERTIFICATE-----\n")
            .skip(1)
            .map(|b| {
                let body = b.split("-----END CERTIFICATE-----").next().unwrap();
                assert!(body.lines().all(|l| l.len() <= 64), "{body}");
                base64::engine::general_purpose::STANDARD
                    .decode(body.replace('\n', ""))
                    .unwrap()
            })
            .collect()
    }

    #[test]
    fn pem_carries_each_certificate_once_in_order() {
        let long = vec![7u8; 200];
        let text = pem(&[vec![1u8, 2, 3], long.clone(), vec![1, 2, 3], Vec::new()]);
        assert_eq!(blocks(&text), vec![vec![1, 2, 3], long]);
        assert!(text.ends_with("-----END CERTIFICATE-----\n"));
        assert_eq!(pem::<Vec<u8>>(&[]), "");
    }

    #[test]
    fn written_again_on_first_use_and_when_an_hour_old() {
        let now = SystemTime::now();
        assert!(stale(None, now));
        assert!(!stale(Some(now - Duration::from_secs(59 * 60)), now));
        assert!(stale(Some(now - STALE), now));
        // A clock set back.
        assert!(stale(Some(now + Duration::from_secs(60)), now));
    }

    /// yt-dlp's command gets `SSL_CERT_FILE` naming the file, written, where its Python can't
    /// read the system's store (macOS, Linux), and nothing on Windows.
    #[test]
    fn the_helper_is_pointed_at_the_file_where_it_needs_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut cmd = Command::new("yt-dlp");
        give_system_roots_in(&mut cmd, dir.path());
        let given: Vec<_> = cmd.get_envs().collect();
        if NEEDED {
            let file = dir.path().join(FILE);
            assert_eq!(
                given,
                [(
                    std::ffi::OsStr::new("SSL_CERT_FILE"),
                    Some(file.as_os_str())
                )]
            );
            assert!(
                std::fs::read_to_string(&file)
                    .unwrap()
                    .starts_with("-----BEGIN CERTIFICATE-----\n")
            );
        } else {
            assert!(given.is_empty(), "{given:?}");
            assert!(!dir.path().join(FILE).exists());
        }
    }

    /// The real system store, written as the helpers get it: every block is a certificate the
    /// store gave (on CI's macOS runner, the Keychain's).
    #[test]
    fn the_system_store_is_written_as_pem() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let n = write_system_roots(&path).expect("the system's store");
        let written = blocks(&std::fs::read_to_string(&path).unwrap());
        assert!(n > 0 && !written.is_empty() && written.len() <= n);
        let system: Vec<Vec<u8>> = rustls_native_certs::load_native_certs()
            .certs
            .iter()
            .map(|c| c.to_vec())
            .collect();
        assert!(written.iter().all(|c| system.contains(c)));
    }
}
