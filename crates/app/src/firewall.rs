//! Torrents and Windows Firewall (#1663): the first time a torrent starts, MDM asks whether other
//! peers may connect to it. Windows' own alert, shown when the engine first listens, leaves block
//! rules for the program behind unless an administrator allows it there (seen in a test machine:
//! two, TCP and UDP, for the network's profile), and from then on keeps incoming peers out,
//! silently: torrents find fewer peers.
//!
//! - Allow: one administrator prompt (Windows' UAC) starts this program elevated with [`ALLOW`],
//!   which adds two inbound rules to Windows Firewall, TCP and UDP, named "Mister Download
//!   Manager", for this very program file and nothing else, and turns off the inbound rules that
//!   block it (`win32::netcheck::allow_inbound`); a portable copy's rules name its own path. No
//!   service, nothing that stays elevated.
//! - Not now: remembered (`Settings::torrent_firewall_asked`), never asked again.
//! - Torrent settings shows whether the rules are there, with Allow... or Remove.
//! - The uninstaller runs [`REMOVE`]: this program's rules go (elevated only when there is one).
//!
//! Windows only: Linux and macOS have no such per-program question for incoming connections (a
//! firewall there, when one is on, is set up by the user, by port).

use std::sync::{Arc, Mutex};

/// The switch an elevated copy starts with to add this program's inbound rules ([`allow_main`]).
#[cfg_attr(not(windows), allow(dead_code))]
pub const ALLOW: &str = "--firewall-allow";
/// The switch the uninstaller (and Torrent settings' Remove) starts it with ([`remove_main`]).
#[cfg_attr(not(windows), allow(dead_code))]
pub const REMOVE: &str = "--firewall-remove";

/// Whether Windows Firewall lets other peers connect to this program, as last read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Being read (off the window's thread), or not read yet.
    #[default]
    Checking,
    /// MDM's inbound rules are there, TCP and UDP, for this program. (Read on Windows only.)
    #[cfg_attr(not(windows), allow(dead_code))]
    Allowed,
    /// They aren't.
    Missing,
    /// Asked Windows to add or remove them; waiting for its prompt and the helper.
    Changing,
    /// Not a question here: not Windows, or Windows Firewall couldn't be read.
    Unknown,
}

/// Windows Firewall's answer, read or changed on a thread of its own: the window polls it.
#[derive(Clone, Default)]
pub struct Watch(Arc<Mutex<State>>);

impl Watch {
    pub fn now(&self) -> State {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A watch that says `s` without reading Windows Firewall (`/show torrent-firewall`, the
    /// screenshots of the question and of Torrent settings' line).
    pub fn showing(s: State) -> Watch {
        let w = Watch::default();
        w.set(s);
        w
    }

    fn set(&self, s: State) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = s;
    }

    /// Reads whether the rules are there, off the window's thread; `ctx` repaints with the answer.
    pub fn check(&self, ctx: &egui::Context) {
        self.set(State::Checking);
        let (me, ctx) = (self.clone(), ctx.clone());
        let _ = std::thread::Builder::new()
            .name("firewall-check".into())
            .spawn(move || {
                me.set(read());
                ctx.request_repaint();
            });
    }

    /// Allow (`add`) or Remove: this program started elevated (one administrator prompt), then
    /// Windows Firewall read again: the state says what is there, not what the helper said.
    #[cfg_attr(not(windows), allow(unused_variables))]
    pub fn change(&self, add: bool, ctx: &egui::Context) {
        // A copy off the screens (a test's) never changes this computer's firewall.
        if crate::offscreen() {
            tracing::info!("firewall: off the screens: Windows Firewall left as it is");
            return;
        }
        self.set(State::Changing);
        let (me, ctx) = (self.clone(), ctx.clone());
        let _ = std::thread::Builder::new()
            .name("firewall-change".into())
            .spawn(move || {
                #[cfg(windows)]
                match std::env::current_exe() {
                    Ok(exe) => {
                        let arg = if add { ALLOW } else { REMOVE };
                        match crate::win32::run_elevated(&exe, arg, false) {
                            Ok(code) => tracing::info!("firewall: {arg} ended with {code}"),
                            Err(e) => tracing::info!("firewall: {arg} didn't run: {e}"),
                        }
                    }
                    Err(e) => tracing::warn!("firewall: no program path: {e}"),
                }
                me.set(read());
                ctx.request_repaint();
            });
    }
}

/// What Windows Firewall says about this program now (a worker thread: COM and the rules).
fn read() -> State {
    #[cfg(windows)]
    {
        let Ok(exe) = std::env::current_exe() else {
            return State::Unknown;
        };
        match crate::win32::netcheck::inbound_allowed(&exe) {
            Ok(true) => State::Allowed,
            Ok(false) => State::Missing,
            Err(e) => {
                tracing::info!("firewall: Windows Firewall's rules: {e}");
                State::Unknown
            }
        }
    }
    // Linux and macOS: no per-program question to answer (see the module's note).
    #[cfg(not(windows))]
    State::Unknown
}

/// `--firewall-allow`, started elevated by Allow (Windows' admin prompt): adds this program's
/// two inbound rules (TCP, UDP), named "Mister Download Manager". It takes no path or rule from
/// its command line: what it adds is decided here, from its own program file, so no caller can
/// make it open another program. Exit code 0 when done, 2 when Windows refused. Touches no data.
#[cfg(windows)]
pub fn allow_main() -> std::process::ExitCode {
    let Ok(exe) = std::env::current_exe() else {
        return std::process::ExitCode::from(2);
    };
    match crate::win32::netcheck::allow_inbound(&exe) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::from(2),
    }
}

/// `--firewall-remove`, from the uninstaller or Torrent settings' Remove: this program's own
/// inbound rules go (those named "Mister Download Manager" for this very program file; another
/// copy's stay). None there: nothing to do, no prompt. Not elevated and Windows refuses: it
/// starts itself elevated once (Windows' admin prompt). Exit code 0 when none is left, 2 if some
/// stay. Touches no data.
#[cfg(windows)]
pub fn remove_main() -> std::process::ExitCode {
    let Ok(exe) = std::env::current_exe() else {
        return std::process::ExitCode::from(2);
    };
    let done = match crate::win32::netcheck::remove_inbound(&exe) {
        Ok(_) => true,
        Err(e) if !crate::win32::elevated() => {
            tracing::info!("firewall: removing the rules needs elevation: {e}");
            crate::win32::run_elevated(&exe, REMOVE, false).is_ok_and(|code| code == 0)
        }
        Err(_) => false,
    };
    if done {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::from(2)
    }
}

#[cfg(all(test, windows))]
mod tests {
    /// #1663, run by hand only, in a test machine, elevated: it changes Windows Firewall
    /// (`cargo test -p mdm-app --lib this_programs_inbound_rules -- --ignored`). This test
    /// program's two rules are added, found, added again (replaced, not doubled), left alone by
    /// another program's removal, then removed.
    #[test]
    #[ignore]
    fn adds_and_removes_this_programs_inbound_rules_only() {
        use crate::win32::netcheck::{allow_inbound, inbound_allowed, remove_inbound};
        let exe = std::env::current_exe().unwrap();
        let other = exe.with_file_name("another-copy.exe");
        assert_eq!(inbound_allowed(&exe), Ok(false), "a rule from before");
        allow_inbound(&exe).unwrap();
        assert_eq!(inbound_allowed(&exe), Ok(true));
        assert_eq!(
            inbound_allowed(&other),
            Ok(false),
            "another program let through"
        );
        allow_inbound(&exe).unwrap();
        assert_eq!(
            remove_inbound(&other),
            Ok(0),
            "another program's removal took ours"
        );
        assert_eq!(remove_inbound(&exe), Ok(2), "TCP and UDP, once each");
        assert_eq!(inbound_allowed(&exe), Ok(false));
        assert_eq!(remove_inbound(&exe), Ok(0));
    }
}
