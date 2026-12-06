//! Torrents' automatic upload cap (#2577): all torrents together upload at most half of what
//! the connection can send, measured, so sharing never fills the line the person browses and
//! calls on.
//!
//! The capacity is measured, never guessed from the capped traffic itself, so the estimate can't
//! ratchet down under its own cap:
//! - a **probe**: for [`PROBE_SECS`] after sharing starts with no fresh measure of this network,
//!   the torrents upload uncapped (the person's own limit still holds), and the best rate they
//!   keep for [`WINDOW_SECS`] is the connection's upload speed;
//! - the cap is then [`SHARE`] of it; while it is capped nothing is measured;
//! - a measure lasts [`FRESH_SECS`] (a day) per network; another network, or a stale measure, is
//!   probed again, and of two fresh measures of one network the higher is kept;
//! - while the torrents sit at their cap for [`SATURATED_SECS`] (peers want more than it lets
//!   through, so the measure may have been low, made while peers asked for little), another
//!   probe runs, at most once every [`REPROBE_SECS`]: the measure can only go up that way;
//! - a probe that saw less than [`MIN_MEASURE`] (hardly any peer asked) measures nothing: the
//!   cap is then [`FLOOR`] until another probe, [`RETRY_SECS`] later;
//! - a probe held back by the person's own upload limit ([`BOUND`] of it or more) measured that
//!   limit, not the connection: their limit alone applies then.
//!
//! Pure: the app feeds it the clock, what the torrents sent in all and the network's name, and
//! applies what it gives (`App::torrent_tick`).

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// The share of the measured upload speed torrents may use.
pub const SHARE: f64 = 0.5;
/// How long a probe lets the torrents upload uncapped, seconds.
pub const PROBE_SECS: f64 = 30.0;
/// The rate a probe keeps is averaged over this long, seconds (a burst isn't the line's speed).
pub const WINDOW_SECS: f64 = 5.0;
/// How long a measure stays good for its network, seconds (a day).
pub const FRESH_SECS: i64 = 24 * 3600;
/// After a probe that measured nothing, the next one waits this long, seconds.
pub const RETRY_SECS: f64 = 300.0;
/// Sitting at the cap this long, seconds, asks for another probe.
pub const SATURATED_SECS: f64 = 60.0;
/// At most one probe for a full cap in this long, seconds.
pub const REPROBE_SECS: f64 = 3600.0;
/// Below this, bytes/s, a probe measured the peers, not the connection: nothing is kept.
pub const MIN_MEASURE: u64 = 16 * 1024;
/// The cap while sharing with nothing measured (after a probe that measured nothing), bytes/s.
pub const FLOOR: u64 = 32 * 1024;
/// The least cap a measure gives, bytes/s.
pub const LEAST_CAP: u64 = 8 * 1024;
/// A probe whose best rate reached this share of the person's own limit was held back by it.
pub const BOUND: f64 = 0.9;
/// A cap is full when the rate reaches this share of it.
pub const FULL: f64 = 0.9;
/// How many networks' measures are kept.
pub const KEEP: usize = 8;

/// One network's measured upload speed, kept in the settings
/// (`Settings::torrent_upload_measured`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Measured {
    /// The network, as `crate::metered::network_key` names it (a hash, never its name).
    pub network: String,
    /// Bytes/s.
    pub bps: u64,
    /// When, Unix seconds.
    pub at: i64,
    /// Held back by the person's own upload limit: the connection is faster than this.
    pub bounded: bool,
}

impl Measured {
    /// The cap it gives, bytes/s (None: held back by the person's limit, which applies alone).
    pub fn cap(&self) -> Option<u64> {
        (!self.bounded).then(|| cap_of(self.bps))
    }
}

/// [`SHARE`] of `bps`, never under [`LEAST_CAP`].
pub fn cap_of(bps: u64) -> u64 {
    ((bps as f64 * SHARE) as u64).max(LEAST_CAP)
}

/// The upload limit for the torrent session: the lower of the person's own (Torrent settings)
/// and the automatic cap; None: no limit.
pub fn combine(own: Option<u64>, auto: Option<u64>) -> Option<u64> {
    match (own, auto) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// What one tick knows.
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    /// A steady clock, seconds.
    pub now: f64,
    /// The wall clock, Unix seconds (measures are kept across starts).
    pub unix: i64,
    /// Bytes all torrents have sent, in all (it only grows).
    pub sent: u64,
    /// A finished torrent is being shared now.
    pub sharing: bool,
    /// The network (`crate::metered::network_key`; "" when it can't be told).
    pub network: &'a str,
    /// The person's own upload limit for all torrents, bytes/s.
    pub own: Option<u64>,
}

/// What the cap is doing, for the log and Torrent settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing measured and nothing being measured: no cap.
    Idle,
    /// Measuring: uncapped for now.
    Probing,
    /// Capped at `cap`, half of `bps`.
    Capped { bps: u64, cap: u64 },
    /// The person's own limit held the probe back: theirs applies alone.
    Own,
    /// Sharing with nothing measured yet: the [`FLOOR`].
    Floor,
}

struct Probe {
    started: f64,
    peak: f64,
    own: Option<u64>,
}

/// The automatic cap's state (one per app).
pub struct UploadCap {
    measured: Vec<Measured>,
    network: Option<String>,
    samples: VecDeque<(f64, u64)>,
    probe: Option<Probe>,
    /// No probe before this (after one that measured nothing).
    retry_at: f64,
    /// When the last probe ended.
    last_probe: Option<f64>,
    saturated_since: Option<f64>,
    changed: bool,
    state: State,
}

impl UploadCap {
    /// With the measures kept from before.
    pub fn new(measured: Vec<Measured>) -> Self {
        UploadCap {
            measured,
            network: None,
            samples: VecDeque::new(),
            probe: None,
            retry_at: 0.0,
            last_probe: None,
            saturated_since: None,
            changed: false,
            state: State::Idle,
        }
    }

    /// The measures, to keep (`Settings::torrent_upload_measured`), when they changed since last
    /// asked.
    pub fn take_changed(&mut self) -> Option<Vec<Measured>> {
        std::mem::take(&mut self.changed).then(|| self.measured.clone())
    }

    #[cfg(test)]
    pub fn state(&self) -> State {
        self.state
    }

    /// The rate over about the last [`WINDOW_SECS`], bytes/s (None: not enough time seen yet).
    fn rate(&self, now: f64) -> Option<f64> {
        let &(_, last) = self.samples.back()?;
        let &(t0, s0) = self
            .samples
            .iter()
            .find(|(t, _)| now - t <= WINDOW_SECS + 0.5)?;
        let dt = now - t0;
        (dt >= WINDOW_SECS * 0.6).then(|| last.saturating_sub(s0) as f64 / dt)
    }

    fn fresh(&self, network: &str, unix: i64) -> Option<&Measured> {
        self.measured
            .iter()
            .find(|m| m.network == network && (0..FRESH_SECS).contains(&(unix - m.at)))
    }

    /// One tick: the automatic cap to apply now, bytes/s (None: none now, measuring or held
    /// back by the person's own limit).
    pub fn tick(&mut self, i: Input) -> Option<u64> {
        if self.network.as_deref() != Some(i.network) {
            // Another network: what was seen belongs to the last one.
            self.network = Some(i.network.to_owned());
            self.probe = None;
            self.samples.clear();
            self.saturated_since = None;
            self.retry_at = 0.0;
        }
        self.samples.push_back((i.now, i.sent));
        while self
            .samples
            .front()
            .is_some_and(|(t, _)| i.now - t > WINDOW_SECS * 3.0)
        {
            self.samples.pop_front();
        }
        let rate = self.rate(i.now);
        if let Some(p) = &mut self.probe {
            if !i.sharing {
                // Sharing ended (a limit, a stop) before the probe did: it measured nothing.
                self.probe = None;
            } else {
                if let Some(r) = rate {
                    p.peak = p.peak.max(r);
                }
                if i.now - p.started >= PROBE_SECS {
                    self.finish(i);
                }
            }
        }
        if self.probe.is_none() && i.sharing {
            let fresh = self.fresh(i.network, i.unix).cloned();
            let start = match &fresh {
                None => i.now >= self.retry_at,
                Some(m) => match (m.cap(), rate) {
                    (Some(cap), Some(r)) if r >= FULL * cap as f64 => {
                        let since = *self.saturated_since.get_or_insert(i.now);
                        i.now - since >= SATURATED_SECS
                            && self.last_probe.is_none_or(|l| i.now - l >= REPROBE_SECS)
                    }
                    _ => {
                        self.saturated_since = None;
                        false
                    }
                },
            };
            if start {
                tracing::info!(
                    "torrents: measuring the upload speed for {PROBE_SECS} s (uncapped meanwhile)"
                );
                self.probe = Some(Probe {
                    started: i.now,
                    peak: 0.0,
                    own: i.own,
                });
                self.saturated_since = None;
            }
        }
        let (state, cap) = if self.probe.is_some() {
            (State::Probing, None)
        } else {
            match self.fresh(i.network, i.unix) {
                Some(m) if m.bounded => (State::Own, None),
                Some(m) => {
                    let cap = cap_of(m.bps);
                    (State::Capped { bps: m.bps, cap }, Some(cap))
                }
                None if i.sharing && self.last_probe.is_some() => (State::Floor, Some(FLOOR)),
                None => (State::Idle, None),
            }
        };
        if state != self.state {
            tracing::info!("torrents: the automatic upload cap: {state:?}");
            self.state = state;
        }
        cap
    }

    /// The probe's end: its best rate kept as this network's measure, unless it saw too little.
    fn finish(&mut self, i: Input) {
        let Some(p) = self.probe.take() else {
            return;
        };
        self.last_probe = Some(i.now);
        let bps = p.peak as u64;
        if bps < MIN_MEASURE {
            tracing::info!(
                "torrents: the upload speed measured {} KB/s, too little to tell (peers asked \
                 for little): {} KB/s for now, measured again in {RETRY_SECS} s",
                bps / 1024,
                FLOOR / 1024
            );
            self.retry_at = i.now + RETRY_SECS;
            return;
        }
        let bounded = p.own.is_some_and(|own| bps as f64 >= BOUND * own as f64);
        let new = Measured {
            network: i.network.to_owned(),
            bps,
            at: i.unix,
            bounded,
        };
        match self.measured.iter_mut().find(|m| m.network == new.network) {
            // A fresh one of this network that is higher stays (the measure only goes up).
            Some(old) if (0..FRESH_SECS).contains(&(i.unix - old.at)) && old.bps >= new.bps => {}
            Some(old) => *old = new.clone(),
            None => self.measured.push(new.clone()),
        }
        self.measured.sort_by_key(|m| std::cmp::Reverse(m.at));
        self.measured.truncate(KEEP);
        self.changed = true;
        let kept = self
            .fresh(i.network, i.unix)
            .cloned()
            .unwrap_or(new.clone());
        if kept.bounded {
            tracing::info!(
                "torrents: the upload speed measured {} KB/s, held back by the upload limit in \
                 Torrent settings: that limit applies",
                bps / 1024
            );
        } else {
            tracing::info!(
                "torrents: the upload speed measured {} KB/s (kept: {} KB/s); torrents upload at \
                 most {} KB/s on this network",
                bps / 1024,
                kept.bps / 1024,
                cap_of(kept.bps) / 1024
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KB: u64 = 1024;

    /// Runs `secs` of ticks every 2 s at `rate` bytes/s (or capped at what the cap gives, if
    /// lower: what the session would let through), from `cap`'s state; the last cap given.
    struct Run {
        cap: UploadCap,
        now: f64,
        sent: u64,
        last: Option<u64>,
        /// The lowest cap given so far.
        least: Option<u64>,
    }

    impl Run {
        fn new() -> Self {
            Run {
                cap: UploadCap::new(Vec::new()),
                now: 0.0,
                sent: 0,
                last: None,
                least: None,
            }
        }

        /// Peers want `want` bytes/s; the session lets through what the last cap (and `own`)
        /// allow.
        fn go(&mut self, secs: f64, want: u64, net: &str, own: Option<u64>) -> Option<u64> {
            let end = self.now + secs;
            while self.now < end {
                let through = combine(own, self.last).map_or(want, |l| l.min(want));
                self.now += 2.0;
                self.sent += through * 2;
                self.last = self.cap.tick(Input {
                    now: self.now,
                    unix: 1_000_000 + self.now as i64,
                    sent: self.sent,
                    sharing: true,
                    network: net,
                    own,
                });
                if let Some(c) = self.last {
                    self.least = Some(self.least.map_or(c, |l| l.min(c)));
                }
            }
            self.last
        }
    }

    #[test]
    fn a_probe_measures_uncapped_then_caps_at_half() {
        let mut r = Run::new();
        // The probe: uncapped while it runs.
        assert_eq!(r.go(10.0, 1000 * KB, "home", None), None);
        assert_eq!(r.cap.state(), State::Probing);
        // Done after 30 s: half of the 1000 KB/s it saw.
        assert_eq!(r.go(22.0, 1000 * KB, "home", None), Some(500 * KB));
        assert_eq!(
            r.cap.state(),
            State::Capped {
                bps: 1000 * KB,
                cap: 500 * KB
            }
        );
        let kept = r.cap.take_changed().unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].bps, 1000 * KB);
        assert!(r.cap.take_changed().is_none(), "said once");
    }

    #[test]
    fn the_cap_never_ratchets_down_under_itself() {
        let mut r = Run::new();
        r.go(32.0, 1000 * KB, "home", None);
        // Capped at 500, peers want more: the rate sits at the cap for hours. Never lower:
        // what passes under the cap is never taken as the line's speed.
        r.go(3000.0, 5000 * KB, "home", None);
        assert_eq!(r.least, Some(500 * KB));
        // Full for a minute, an hour after the last probe: another probe found the line
        // faster, and the cap goes up (never down).
        let after = r.go(1200.0, 5000 * KB, "home", None);
        assert_eq!(after, Some(2500 * KB));
        assert_eq!(r.least, Some(500 * KB));
    }

    #[test]
    fn a_lower_fresh_measure_keeps_the_higher() {
        let mut cap = UploadCap::new(vec![Measured {
            network: "home".into(),
            bps: 2000 * KB,
            at: 1_000_000,
            bounded: false,
        }]);
        // Fresh: capped at once, no probe.
        let i = |now: f64, sent: u64| Input {
            now,
            unix: 1_000_100,
            sent,
            sharing: true,
            network: "home",
            own: None,
        };
        assert_eq!(cap.tick(i(0.0, 0)), Some(1000 * KB));
        cap.probe = Some(Probe {
            started: 0.0,
            peak: 300.0 * KB as f64,
            own: None,
        });
        cap.finish(i(30.0, 0));
        assert_eq!(cap.tick(i(32.0, 0)), Some(1000 * KB), "the higher stays");
    }

    #[test]
    fn stale_or_another_network_is_probed_again() {
        let mut cap = UploadCap::new(vec![Measured {
            network: "home".into(),
            bps: 2000 * KB,
            at: 0,
            bounded: false,
        }]);
        let i = |unix: i64, network| Input {
            now: 1.0,
            unix,
            sent: 0,
            sharing: true,
            network,
            own: None,
        };
        assert_eq!(
            cap.tick(i(FRESH_SECS + 1, "home")),
            None,
            "a day old: probed"
        );
        assert_eq!(cap.state(), State::Probing);
        let mut cap = UploadCap::new(cap.measured.clone());
        assert_eq!(cap.tick(i(10, "cafe")), None, "another network: probed");
        assert_eq!(cap.state(), State::Probing);
    }

    #[test]
    fn the_persons_own_lower_limit_wins() {
        assert_eq!(combine(Some(100 * KB), Some(500 * KB)), Some(100 * KB));
        assert_eq!(combine(Some(900 * KB), Some(500 * KB)), Some(500 * KB));
        assert_eq!(combine(None, Some(500 * KB)), Some(500 * KB));
        assert_eq!(combine(Some(100 * KB), None), Some(100 * KB));
        assert_eq!(combine(None, None), None);
        // A probe held back by the person's limit measured the limit: theirs applies alone,
        // never half of it.
        let mut r = Run::new();
        assert_eq!(r.go(32.0, 5000 * KB, "home", Some(200 * KB)), None);
        assert_eq!(r.cap.state(), State::Own);
        assert!(r.cap.take_changed().unwrap()[0].bounded);
    }

    #[test]
    fn a_probe_that_saw_too_little_measures_nothing() {
        let mut r = Run::new();
        assert_eq!(r.go(32.0, 4 * KB, "home", None), Some(FLOOR));
        assert_eq!(r.cap.state(), State::Floor);
        assert!(r.cap.take_changed().is_none(), "nothing kept");
        // Probed again after RETRY_SECS, with peers asking more now.
        let later = r.go(RETRY_SECS + 40.0, 800 * KB, "home", None);
        assert_eq!(later, Some(400 * KB));
    }

    #[test]
    fn no_sharing_no_probe() {
        let mut cap = UploadCap::new(Vec::new());
        let got = cap.tick(Input {
            now: 0.0,
            unix: 0,
            sent: 0,
            sharing: false,
            network: "home",
            own: None,
        });
        assert_eq!(got, None);
        assert_eq!(cap.state(), State::Idle);
    }

    #[test]
    fn sharing_ending_mid_probe_measures_nothing() {
        let mut r = Run::new();
        r.go(10.0, 1000 * KB, "home", None);
        let got = r.cap.tick(Input {
            now: 12.0,
            unix: 1_000_012,
            sent: r.sent,
            sharing: false,
            network: "home",
            own: None,
        });
        assert_eq!(got, None);
        assert!(r.cap.take_changed().is_none());
    }
}
