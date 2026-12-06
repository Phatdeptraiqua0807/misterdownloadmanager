//! Finding the other MDMs on the local network (#2141): DNS-SD over multicast DNS, service
//! `_mdm._tcp`. While its remote control listens on a local network address, an MDM announces
//! itself on those addresses; while Send to device's window is open, it looks for the others.
//!
//! Discovery only lists: a device found is never trusted for it. Sending still needs a pairing
//! (its code, pake.rs), and the certificate pinned then; an announcement can be made by anyone on
//! the network, so it carries nothing secret and gives nothing but a name and an address to try.
//!
//! An announcement: instance `mdm-<id>`, its addresses and port, and TXT `v=1`, `id=<id>`,
//! `n=<name>` (the name it pairs under), `ed=<edition>`. The id is random for each run of MDM:
//! nothing on the network can follow an install from one run to the next. A paired MDM is
//! recognised by its certificate, never by what it announces.
//!
//! Multicast DNS listens on every address (`0.0.0.0:5353`, as the protocol needs), which is
//! why nothing here opens a socket until the remote control listens on a local network address
//! (an announcement) or the user looks for devices, and why it is all closed again once neither
//! goes on; never for a remote control on `127.0.0.1` alone, nor in a test
//! ([`crate::loopback_only`]). Tests use [`Transport::Memory`]: the same announcements and
//! look-ups, within the process.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::edition::Edition;

/// The service type.
pub const SERVICE: &str = "_mdm._tcp.local.";
/// How long a look goes on once nobody asks for its results.
const LOOK: Duration = Duration::from_secs(60);

/// An MDM found on the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The id it announces (random for each run of it).
    pub id: String,
    pub name: String,
    pub edition: Edition,
    /// Its remote control's addresses, the most likely reached first (`addrs::rank`).
    pub urls: Vec<String>,
}

/// How announcements travel.
#[derive(Clone, Default)]
pub enum Transport {
    /// Multicast DNS on the local network.
    #[default]
    Mdns,
    /// Within this process only, through a shared list (tests): nothing is opened.
    Memory(Memory),
    /// None: nothing announced, nothing found.
    Off,
}

/// [`Transport::Memory`]'s list of announcements, by announced id.
pub type Memory = Arc<Mutex<HashMap<String, Found>>>;

type Daemon = Arc<Mutex<Option<mdns_sd::ServiceDaemon>>>;

/// The daemon (shared with the look's thread, which closes it when it ends and nothing is
/// announced), the announcement, and what the look found.
#[derive(Default)]
pub struct Discovery {
    pub transport: Transport,
    daemon: Daemon,
    /// The daemon couldn't start (the port taken without sharing, or this process listens on
    /// 127.0.0.1 only): not tried again.
    failed: bool,
    /// The full name announced (the id, in memory).
    announced: Arc<Mutex<Option<String>>>,
    found: Arc<Mutex<HashMap<String, Found>>>,
    /// When the look's results were last asked for; None: no look goes on.
    looking: Arc<Mutex<Option<Instant>>>,
}

/// A new daemon on the local network's interfaces (adapters read, sockets opened: never under
/// [`Discovery`]'s lock). None where this process may not listen on every address.
fn new_daemon() -> Option<mdns_sd::ServiceDaemon> {
    if !crate::may_bind(IpAddr::from([0, 0, 0, 0])) {
        return None;
    }
    match mdns_sd::ServiceDaemon::new() {
        Ok(d) => {
            // Only the local network's interfaces: never one the internet reaches.
            let _ = d.disable_interface(mdns_sd::IfKind::All);
            let _ = d.enable_interface(
                crate::addrs::chosen("", &mdm_engine::net::adapters())
                    .into_iter()
                    .map(mdns_sd::IfKind::Addr)
                    .collect::<Vec<_>>(),
            );
            Some(d)
        }
        Err(e) => {
            tracing::info!("send to device: no discovery on the network: {e}");
            None
        }
    }
}

/// Close `daemon` when nothing uses it: no announcement, no look.
fn close_if_idle(
    daemon: &Daemon,
    announced: &Mutex<Option<String>>,
    looking: &Mutex<Option<Instant>>,
) {
    if announced.lock().unwrap().is_none()
        && looking.lock().unwrap().is_none()
        && let Some(d) = daemon.lock().unwrap().take()
    {
        let _ = d.shutdown();
    }
}

impl Discovery {
    /// Whether a daemon must be made first (by the caller, with the lock released).
    fn needs_daemon(&self) -> bool {
        matches!(self.transport, Transport::Mdns)
            && !self.failed
            && self.daemon.lock().unwrap().is_none()
    }

    /// Keep `made` (a daemon made unlocked), unless one came meanwhile.
    fn keep(&mut self, made: Option<mdns_sd::ServiceDaemon>) {
        let mut slot = self.daemon.lock().unwrap();
        match made {
            Some(d) if slot.is_none() => *slot = Some(d),
            Some(d) => {
                let _ = d.shutdown();
            }
            None if slot.is_none() => self.failed = true,
            None => {}
        }
    }

    /// Announce this MDM, `id`, as `name` at `addrs` (its remote control's) on `port`: on the
    /// network, its local network addresses only (nothing for 127.0.0.1); within the process,
    /// any. The daemon, when one is needed, is made with the lock released.
    pub fn announce(
        this: &Mutex<Discovery>,
        id: &str,
        name: &str,
        edition: Edition,
        addrs: &[IpAddr],
        port: u16,
    ) {
        let (addrs, needs) = {
            let mut d = this.lock().unwrap();
            d.withdraw();
            let memory = !matches!(d.transport, Transport::Mdns);
            let addrs: Vec<IpAddr> = addrs
                .iter()
                .copied()
                .filter(|ip| crate::client::allowed(*ip) && (memory || !ip.is_loopback()))
                .collect();
            let needs = !addrs.is_empty() && d.needs_daemon();
            (addrs, needs)
        };
        if addrs.is_empty() {
            return;
        }
        let made = if needs { new_daemon() } else { None };
        let mut d = this.lock().unwrap();
        if needs {
            d.keep(made);
        }
        match &d.transport {
            Transport::Off => {}
            Transport::Memory(list) => {
                let mut ips = addrs.clone();
                ips.sort_by_key(|ip| crate::addrs::rank(*ip));
                list.lock().unwrap().insert(
                    id.to_owned(),
                    Found {
                        id: id.to_owned(),
                        name: crate::devices::clean_name(name),
                        edition,
                        urls: ips.iter().map(|ip| crate::addrs::url(*ip, port)).collect(),
                    },
                );
                *d.announced.lock().unwrap() = Some(id.to_owned());
            }
            Transport::Mdns => {
                let edition = match edition {
                    Edition::Play => "play",
                    _ => "full",
                };
                let instance = format!("mdm-{id}");
                let host = format!("{instance}.local.");
                let txt = [("v", "1"), ("id", id), ("n", name), ("ed", edition)];
                let daemon = d.daemon.lock().unwrap().clone();
                let Some(daemon) = daemon else { return };
                match mdns_sd::ServiceInfo::new(
                    SERVICE,
                    &instance,
                    &host,
                    &addrs[..],
                    port,
                    &txt[..],
                ) {
                    Ok(info) => {
                        let full = info.get_fullname().to_owned();
                        if daemon.register(info).is_ok() {
                            *d.announced.lock().unwrap() = Some(full);
                        }
                    }
                    Err(e) => tracing::info!("send to device: not announced: {e}"),
                }
            }
        }
    }

    /// Stop announcing (the daemon closed when no look goes on either).
    pub fn withdraw(&mut self) {
        let Some(full) = self.announced.lock().unwrap().take() else {
            return;
        };
        match &self.transport {
            Transport::Memory(list) => {
                list.lock().unwrap().remove(&full);
            }
            Transport::Mdns => {
                if let Some(d) = self.daemon.lock().unwrap().as_ref() {
                    let _ = d.unregister(&full);
                }
                close_if_idle(&self.daemon, &self.announced, &self.looking);
            }
            Transport::Off => {}
        }
    }

    /// What was found so far, other than `own` (this run's announced id); and whether a look
    /// must start ([`Discovery::start_look`]: none goes on). Nothing is opened here: it is
    /// cheap, and called from the window's thread.
    pub fn found(&mut self, own: &str) -> (Vec<Found>, bool) {
        let source = match &self.transport {
            Transport::Mdns => None,
            Transport::Memory(list) => Some(list.clone()),
            Transport::Off => return (Vec::new(), false),
        };
        let start = match &source {
            Some(_) => false,
            None => {
                let mut l = self.looking.lock().unwrap();
                let start = l.is_none() && !self.failed;
                *l = Some(Instant::now());
                start
            }
        };
        let list = source.unwrap_or_else(|| self.found.clone());
        let mut list: Vec<Found> = list
            .lock()
            .unwrap()
            .values()
            .filter(|f| f.id != own)
            .cloned()
            .collect();
        list.sort_by_key(|f| (f.name.to_lowercase(), f.id.clone()));
        list.dedup_by(|a, b| a.id == b.id);
        (list, start)
    }

    /// Start looking, off the window's thread: the daemon is made (adapters read, sockets
    /// opened) with the lock released.
    pub fn start_look(this: &Mutex<Discovery>) {
        let needs = this.lock().unwrap().needs_daemon();
        let made = if needs { new_daemon() } else { None };
        let mut d = this.lock().unwrap();
        if needs {
            d.keep(made);
        }
        let (daemon, announced, found, looking) = (
            d.daemon.clone(),
            d.announced.clone(),
            d.found.clone(),
            d.looking.clone(),
        );
        let handle = daemon.lock().unwrap().clone();
        let Some((handle, Ok(rx))) = handle.map(|h| {
            let rx = h.browse(SERVICE);
            (h, rx)
        }) else {
            *looking.lock().unwrap() = None;
            return;
        };
        let started = std::thread::Builder::new()
            .name("mdm-discovery".into())
            .spawn(move || look(&handle, &rx, &found, &looking, &daemon, &announced));
        if started.is_err() {
            *d.looking.lock().unwrap() = None;
        }
    }
}

/// Read what the look finds, until nobody asked for it for [`LOOK`]; then close the daemon if
/// nothing is announced.
fn look(
    d: &mdns_sd::ServiceDaemon,
    rx: &mdns_sd::Receiver<mdns_sd::ServiceEvent>,
    found: &Mutex<HashMap<String, Found>>,
    looking: &Mutex<Option<Instant>>,
    daemon: &Daemon,
    announced: &Mutex<Option<String>>,
) {
    loop {
        let idle = looking.lock().unwrap().is_none_or(|t| t.elapsed() > LOOK);
        if idle {
            break;
        }
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(mdns_sd::ServiceEvent::ServiceResolved(s)) => {
                if let Some(f) = read(&s) {
                    found.lock().unwrap().insert(s.fullname.clone(), f);
                }
            }
            Ok(mdns_sd::ServiceEvent::ServiceRemoved(_, full)) => {
                found.lock().unwrap().remove(&full);
            }
            Ok(_) => {}
            Err(mdns_sd::RecvTimeoutError::Timeout) => {}
            Err(mdns_sd::RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = d.stop_browse(SERVICE);
    found.lock().unwrap().clear();
    *looking.lock().unwrap() = None;
    close_if_idle(daemon, announced, looking);
}

/// An announcement as a [`Found`]: its local network addresses only (never a loopback one,
/// which another machine can't mean).
fn read(s: &mdns_sd::ResolvedService) -> Option<Found> {
    let id = s.get_property_val_str("id")?.trim();
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let name = crate::devices::clean_name(s.get_property_val_str("n").unwrap_or_default());
    let edition = match s.get_property_val_str("ed") {
        Some("full") | None => Edition::Full,
        Some("play") => Edition::Play,
        Some(_) => Edition::Unknown,
    };
    let mut ips: Vec<IpAddr> = s
        .get_addresses()
        .iter()
        .map(|a| a.to_ip_addr())
        .filter(|ip| crate::addrs::is_local_network(*ip))
        .collect();
    ips.sort_by_key(|ip| crate::addrs::rank(*ip));
    ips.dedup();
    if ips.is_empty() || s.port == 0 {
        return None;
    }
    Some(Found {
        id: id.to_owned(),
        name: if name.is_empty() { id.to_owned() } else { name },
        edition,
        urls: ips
            .iter()
            .map(|ip| crate::addrs::url(*ip, s.port))
            .collect(),
    })
}
