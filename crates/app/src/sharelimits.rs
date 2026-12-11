//! Right-click → Torrent → Share limits... (#2738): a torrent's own share limits in place of
//! Torrent settings' for all torrents (a share ratio, a time shared, a time without uploading),
//! and what happens when one is reached: sharing stops, the torrent goes from the list, or it
//! goes with its files. That last one is asked once, when it is chosen (nothing destructive on
//! one click). On a phone, a page of phonekit's rows: each limit's switch, then its value
//! opening a number dialog, as the phone's Settings → Torrents has them.

use egui::{Ui, pos2};

use crate::dialogs::{Outcome, window};
use crate::phonekit::{self as kit, Dialog, DialogOut, Row, Trailing, Type};
use crate::torrents::{OwnShare, ShareEnd};
use crate::winui::{self, ButtonKind, r};

/// The three choices of "When a limit is reached", in the list's order.
const ENDS: [ShareEnd; 3] = [ShareEnd::Stop, ShareEnd::Remove, ShareEnd::RemoveWithFiles];

/// [`ENDS`]' labels, translated.
fn end_labels() -> [&'static str; 3] {
    [
        // i18n: Share limits, what happens once a limit is reached: the torrent stops being shared and stays in the list
        crate::i18n::t("Stop sharing"),
        // i18n: Share limits, what happens once a limit is reached: the torrent goes from the download list; its files stay
        crate::i18n::t("Remove it from the list"),
        // i18n: Share limits, what happens once a limit is reached: the torrent goes from the list and the files MDM made for it are deleted
        crate::i18n::t("Remove it and its files"),
    ]
}

fn ratio_error() -> &'static str {
    // i18n: Share limits: the share ratio box holds no number above 0
    crate::i18n::t("Enter a share ratio above 0, such as 1.50")
}

fn minutes_error() -> &'static str {
    // i18n: Share limits: a minutes box holds no whole number above 0
    crate::i18n::t("Enter a number of minutes above 0")
}

/// What the phone's dialog over the page sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Field {
    Ratio,
    Minutes,
    Idle,
    Then,
}

pub struct ShareLimits {
    /// The download it is for.
    pub id: u64,
    name: String,
    /// Its own limits (true) or Torrent settings' (false).
    own: bool,
    ratio_on: bool,
    ratio: String,
    minutes_on: bool,
    minutes: String,
    idle_on: bool,
    idle: String,
    then: ShareEnd,
    /// What it had when the window opened: a removal with its files already chosen isn't asked
    /// about again.
    was: Option<OwnShare>,
    /// "Remove with its files" chosen: the question before it is kept.
    asking: Option<crate::dialogs::Confirm>,
    error: Option<String>,
    /// The phone's dialog open over its page: what it sets, and the dialog.
    phone_dialog: Option<(Field, Dialog)>,
}

impl ShareLimits {
    /// For download `id` (`name`), with its own limits `share` (None: Torrent settings'), the
    /// boxes filled from `global` when it has none yet.
    pub fn new(
        id: u64,
        name: &str,
        share: Option<OwnShare>,
        global: crate::torrents::SharingLimits,
    ) -> Self {
        let s = share.unwrap_or_default();
        let ratio = s
            .ratio
            .map(|r| f64::from(r.max(1)) / 100.0)
            .or(global.ratio)
            .unwrap_or(1.0);
        let minutes = s
            .minutes
            .map(u64::from)
            .or(global.secs.map(|s| s / 60))
            .unwrap_or(60);
        ShareLimits {
            id,
            name: name.to_owned(),
            own: share.is_some(),
            ratio_on: s.ratio.is_some(),
            ratio: format!("{ratio:.2}"),
            minutes_on: s.minutes.is_some(),
            minutes: minutes.max(1).to_string(),
            idle_on: s.idle_minutes.is_some(),
            idle: s.idle_minutes.unwrap_or(30).max(1).to_string(),
            then: s.then,
            was: share,
            asking: None,
            error: None,
            phone_dialog: None,
        }
    }

    /// What OK keeps: None for Torrent settings' limits, else its own (or why a box is wrong).
    fn choice(&self) -> Result<Option<OwnShare>, String> {
        if !self.own {
            return Ok(None);
        }
        let ratio = if self.ratio_on {
            Some(
                crate::torrentdlg::ratio_hundredths(&self.ratio)
                    .ok_or_else(|| ratio_error().to_owned())?,
            )
        } else {
            None
        };
        let minutes = |on: bool, s: &str| -> Result<Option<u32>, String> {
            if !on {
                return Ok(None);
            }
            match s.trim().parse::<u32>() {
                Ok(m) if m > 0 => Ok(Some(m)),
                _ => Err(minutes_error().to_owned()),
            }
        };
        Ok(Some(OwnShare {
            ratio,
            minutes: minutes(self.minutes_on, &self.minutes)?,
            idle_minutes: minutes(self.idle_on, &self.idle)?,
            then: self.then,
        }))
    }

    /// Whether OK asks first: the torrent's files would go with it, newly chosen.
    fn asks(&self, share: Option<OwnShare>) -> bool {
        share.is_some_and(|s| s.then == ShareEnd::RemoveWithFiles)
            && self.was.map(|w| w.then) != Some(ShareEnd::RemoveWithFiles)
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Option<OwnShare>> {
        if let Some(q) = &mut self.asking {
            match q.show(ctx) {
                Outcome::Open => return Outcome::Open,
                Outcome::Closed => self.asking = None,
                Outcome::Done(()) => {
                    self.asking = None;
                    if let Ok(share) = self.choice() {
                        return Outcome::Done(share);
                    }
                }
            }
        }
        let modal = self.asking.is_some();
        let out = if crate::app::phone::active(ctx) {
            self.phone_page(ctx, modal)
        } else {
            self.desktop(ctx, modal)
        };
        match out {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => Outcome::Closed,
            Outcome::Done(()) => match self.choice() {
                Err(e) => {
                    self.error = Some(e);
                    Outcome::Open
                }
                Ok(share) if self.asks(share) => {
                    self.error = None;
                    self.asking = Some(crate::dialogs::Confirm::new(
                        // i18n: the question's window title before a torrent is set to be deleted with its files once it reaches a share limit
                        crate::i18n::mark("Remove it and its files"),
                        crate::i18n::fmt(
                            // i18n: asked once, when "Remove it and its files" is chosen in Share limits; {name} is the torrent's name
                            crate::i18n::t(
                                "When {name} reaches a share limit, it will be taken off the list and the files MDM made for it deleted from the disk. Files that were already there stay. Do that?",
                            ),
                            &[("name", &crate::i18n::isolate(&self.name))],
                        ),
                    ));
                    ctx.request_repaint();
                    Outcome::Open
                }
                Ok(share) => Outcome::Done(share),
            },
        }
    }

    /// The desktop's window; Done is OK.
    fn desktop(&mut self, ctx: &egui::Context, modal: bool) -> Outcome<()> {
        window(
            ctx,
            "share-limits",
            // i18n: Share limits window title (a torrent's own limits for sharing it once finished)
            "Share limits",
            [
                440.0,
                268.0 + crate::app::phone::phone_buttons_extra(ctx, 2),
            ],
            false,
            winui::BG(),
            |ui, o| {
                if modal {
                    ui.disable();
                }
                let p = ui.painter().clone();
                winui::fit(
                    ui,
                    &p,
                    o.x + 14.0,
                    o.y + 24.0,
                    &crate::i18n::fmt(
                        // i18n: Share limits: the first line; {name} is the torrent's name
                        crate::i18n::t("When {name} stops being shared once finished:"),
                        &[("name", &crate::i18n::isolate(&self.name))],
                    ),
                    winui::TEXT(),
                    o.x + 426.0,
                    ("share-limits", 1),
                );
                if winui::radio_light(
                    ui,
                    pos2(o.x + 14.0, o.y + 36.0),
                    !self.own,
                    // i18n: Share limits: a choice: the limits of Torrent settings, for all torrents
                    "Use the limits in Torrent settings",
                    true,
                )
                .clicked()
                {
                    self.own = false;
                }
                if winui::radio_light(
                    ui,
                    pos2(o.x + 14.0, o.y + 58.0),
                    self.own,
                    // i18n: Share limits: a choice: this torrent's own limits, set below
                    "Its own limits:",
                    true,
                )
                .clicked()
                {
                    self.own = true;
                }
                let own = self.own;
                let unit = |ui: &mut Ui, y: f32, on: bool, n: usize| {
                    let p = ui.painter().clone();
                    winui::fit(
                        ui,
                        &p,
                        o.x + 378.0,
                        o.y + y,
                        crate::i18n::t("minutes"),
                        if on { winui::TEXT() } else { winui::MUTED() },
                        o.x + 436.0,
                        ("share-limits", n),
                    );
                };
                winui::checkbox_until(
                    ui,
                    pos2(o.x + 32.0, o.y + 82.0),
                    &mut self.ratio_on,
                    // i18n: Share limits: stop once its share ratio (sent ÷ what it has) reaches the number in the box after it
                    "Stop at a share ratio of",
                    own,
                    Some(306.0),
                );
                winui::edit_right(
                    ui,
                    r(o, 310.0, 79.0, 60.0, 22.0),
                    &mut self.ratio,
                    own && self.ratio_on,
                );
                self.ratio
                    .retain(|c| c.is_ascii_digit() || c == '.' || c == ',');
                self.ratio.truncate(6);
                winui::checkbox_until(
                    ui,
                    pos2(o.x + 32.0, o.y + 108.0),
                    &mut self.minutes_on,
                    // i18n: Share limits: stop after sharing it for the number of minutes in the box after it
                    "Stop after sharing for",
                    own,
                    Some(306.0),
                );
                winui::edit_right(
                    ui,
                    r(o, 310.0, 105.0, 60.0, 22.0),
                    &mut self.minutes,
                    own && self.minutes_on,
                );
                self.minutes.retain(|c| c.is_ascii_digit());
                self.minutes.truncate(6);
                unit(ui, 120.0, own && self.minutes_on, 2);
                winui::checkbox_until(
                    ui,
                    pos2(o.x + 32.0, o.y + 134.0),
                    &mut self.idle_on,
                    // i18n: Share limits: stop once nothing was sent to anyone for the number of minutes in the box after it
                    "Stop after sending nothing for",
                    own,
                    Some(306.0),
                );
                winui::edit_right(
                    ui,
                    r(o, 310.0, 131.0, 60.0, 22.0),
                    &mut self.idle,
                    own && self.idle_on,
                );
                self.idle.retain(|c| c.is_ascii_digit());
                self.idle.truncate(6);
                unit(ui, 146.0, own && self.idle_on, 3);
                winui::fit(
                    ui,
                    &p,
                    o.x + 32.0,
                    o.y + 176.0,
                    // i18n: Share limits: before the list of what happens once a limit is reached
                    crate::i18n::t("When a limit is reached:"),
                    if own { winui::TEXT() } else { winui::MUTED() },
                    o.x + 210.0,
                    ("share-limits", 4),
                );
                let ends = end_labels();
                let at = ENDS.iter().position(|e| *e == self.then).unwrap_or(0);
                if let Some(k) = winui::combo_light(
                    ui,
                    r(o, 212.0, 162.0, 214.0, 22.0),
                    &ends,
                    at,
                    own,
                    "share-limits-then",
                ) {
                    self.then = ENDS[k];
                }
                if let Some(e) = &self.error {
                    let x = winui::note_mark(
                        ui,
                        &p,
                        o.x + 14.0,
                        o.y + 212.0,
                        Some(crate::icons::Mark::Fail),
                    );
                    winui::fit(
                        ui,
                        &p,
                        x,
                        o.y + 212.0,
                        e,
                        winui::ERROR(),
                        o.x + 426.0,
                        ("share-limits", 5),
                    );
                }
                let [ok_at, cancel_at] = winui::buttons_to_right(
                    &p,
                    426.0,
                    6.0,
                    &[("OK", 80.0), ("Cancel", 80.0)],
                    160.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                let ok = winui::button(
                    ui,
                    r(o, ok_at.0, 234.0, ok_at.1, 22.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked()
                    || (!modal && winui::enter_pressed(ui));
                let cancel = winui::button(
                    ui,
                    r(o, cancel_at.0, 234.0, cancel_at.1, 22.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if cancel || (!modal && winui::escape_pressed(ui)) {
                    return Outcome::Closed;
                }
                if ok {
                    return Outcome::Done(());
                }
                Outcome::Open
            },
        )
    }

    /// The phone's page (#2738): the same choices as the window, from phonekit's parts; Done is
    /// OK.
    fn phone_page(&mut self, ctx: &egui::Context, modal: bool) -> Outcome<()> {
        crate::crash::window("share-limits");
        let id = egui::Id::unique("share-limits-phone");
        let modal = modal || self.phone_dialog.is_some();
        let out = kit::page(
            ctx,
            id,
            crate::i18n::t("Share limits"),
            false,
            modal,
            |ui| self.phone_body(ui, id),
            kit::footer_pair_h(ctx, id.with("buttons")),
            |ui, foot| {
                kit::footer_pair(
                    ui,
                    foot,
                    id.with("buttons"),
                    crate::i18n::t("Cancel"),
                    true,
                    crate::i18n::t("OK"),
                    kit::Style::Primary,
                    true,
                )
            },
        );
        self.phone_dialog(ctx);
        let (cancel, ok) = out.footer;
        if modal {
            return Outcome::Open;
        }
        if ok {
            kit::haptic();
            return Outcome::Done(());
        }
        if cancel || out.back {
            return Outcome::Closed;
        }
        Outcome::Open
    }

    fn phone_body(&mut self, ui: &mut Ui, id: egui::Id) {
        let t = kit::tones();
        let font = Type::BodyMedium.font();
        kit::paragraph(
            ui,
            &crate::i18n::fmt(
                crate::i18n::t("When {name} stops being shared once finished:"),
                &[("name", &crate::i18n::isolate(&self.name))],
            ),
            font.clone(),
            t.on_surface_variant,
            16.0,
            8.0,
        );
        let global = Row::new(crate::i18n::t("Use the limits in Torrent settings"))
            .trailing(Trailing::Radio(!self.own));
        if kit::row(ui, id.with("global"), &global).clicked() {
            self.own = false;
        }
        let own_label = crate::i18n::t("Its own limits:").trim_end_matches([':', '：', ' ']);
        let own_row = Row::new(own_label).trailing(Trailing::Radio(self.own));
        if kit::row(ui, id.with("own"), &own_row).clicked() {
            self.own = true;
        }
        kit::divider(ui, kit::dp::MARGIN);
        let own = self.own;
        // Each limit: its switch, then its value by its noun, opening its dialog while it's on.
        let ratio = self.ratio.replace(',', ".");
        let r = Row::new(crate::i18n::t("Stop at a share ratio"))
            .trailing(Trailing::Switch(self.ratio_on))
            .enabled(own);
        if kit::row(ui, id.with("ratio-on"), &r).clicked() {
            self.ratio_on = !self.ratio_on;
        }
        let r = Row::new(crate::i18n::t("Share ratio"))
            .trailing(Trailing::Value(&ratio))
            .enabled(own && self.ratio_on);
        if kit::row(ui, id.with("ratio"), &r).clicked() {
            let d = Dialog::text(
                crate::i18n::t("Share ratio"),
                // i18n: the phone's Settings → Torrents → Share ratio's dialog: what it takes (uploaded / downloaded, 2 = twice the torrent's size)
                crate::i18n::t("Uploaded ÷ downloaded, more than 0 (2: twice its size)"),
                &ratio,
                true,
                None,
            );
            self.phone_dialog = Some((Field::Ratio, d));
        }
        let time = |s: &str| {
            crate::app::phonesettings::sharing_time(s.trim().parse::<u32>().unwrap_or(1).max(1))
        };
        let shared = time(&self.minutes);
        let r = Row::new(crate::i18n::t("Stop after a sharing time"))
            .trailing(Trailing::Switch(self.minutes_on))
            .enabled(own);
        if kit::row(ui, id.with("minutes-on"), &r).clicked() {
            self.minutes_on = !self.minutes_on;
        }
        let r = Row::new(crate::i18n::t("Sharing time"))
            .trailing(Trailing::Value(&shared))
            .enabled(own && self.minutes_on);
        if kit::row(ui, id.with("minutes"), &r).clicked() {
            self.phone_dialog = Some((
                Field::Minutes,
                Dialog::text(
                    crate::i18n::t("Sharing time"),
                    &crate::app::phonesettings::range_text(1, 1_000_000),
                    &self.minutes,
                    true,
                    Some(crate::i18n::t("minutes")),
                ),
            ));
        }
        let idle = time(&self.idle);
        let r = Row::new(
            // i18n: the phone's Share limits page: a switch; the time without uploading is under it
            crate::i18n::t("Stop after a time without uploading"),
        )
        .trailing(Trailing::Switch(self.idle_on))
        .enabled(own);
        if kit::row(ui, id.with("idle-on"), &r).clicked() {
            self.idle_on = !self.idle_on;
        }
        // i18n: the phone's Share limits page: how long a finished torrent may share without sending anything to anyone
        let idle_title = crate::i18n::t("Time without uploading");
        let r = Row::new(idle_title)
            .trailing(Trailing::Value(&idle))
            .enabled(own && self.idle_on);
        if kit::row(ui, id.with("idle"), &r).clicked() {
            self.phone_dialog = Some((
                Field::Idle,
                Dialog::text(
                    idle_title,
                    &crate::app::phonesettings::range_text(1, 1_000_000),
                    &self.idle,
                    true,
                    Some(crate::i18n::t("minutes")),
                ),
            ));
        }
        kit::divider(ui, kit::dp::MARGIN);
        let ends = end_labels();
        let at = ENDS.iter().position(|e| *e == self.then).unwrap_or(0);
        let then_title =
            crate::i18n::t("When a limit is reached:").trim_end_matches([':', '：', ' ']);
        let r = Row::new(then_title).summary(ends[at]).enabled(own);
        if kit::row(ui, id.with("then"), &r).clicked() {
            self.phone_dialog = Some((
                Field::Then,
                Dialog::choice(
                    then_title,
                    ends.iter().map(|e| (*e).to_owned()).collect(),
                    Some(at),
                ),
            ));
        }
        if let Some(e) = &self.error {
            kit::paragraph(ui, e, font, t.error, 8.0, 0.0);
        }
    }

    /// The phone's dialog over the page: a number checked as the window's boxes are (wrong, it
    /// stays open and says why), or what happens once a limit is reached.
    fn phone_dialog(&mut self, ctx: &egui::Context) {
        let Some((field, d)) = &mut self.phone_dialog else {
            return;
        };
        let field = *field;
        let out = kit::dialog(
            ctx,
            egui::Id::unique(("share-limits-phone-dialog", field)),
            d,
        );
        let error = match out {
            DialogOut::Open => return,
            DialogOut::Cancelled | DialogOut::Confirmed => None,
            DialogOut::Chose(k) => {
                self.then = ENDS[k.min(ENDS.len() - 1)];
                None
            }
            DialogOut::Text(text) => match field {
                Field::Ratio if crate::torrentdlg::ratio_hundredths(&text).is_some() => {
                    self.ratio = text.trim().to_owned();
                    None
                }
                Field::Ratio => Some(ratio_error()),
                Field::Minutes | Field::Idle => match text.trim().parse::<u32>() {
                    Ok(m) if m > 0 => {
                        let to = if field == Field::Minutes {
                            &mut self.minutes
                        } else {
                            &mut self.idle
                        };
                        *to = m.to_string();
                        None
                    }
                    _ => Some(minutes_error()),
                },
                Field::Then => None,
            },
        };
        match error {
            Some(e) => {
                if let Some((_, d)) = &mut self.phone_dialog {
                    d.set_error(Some(e.to_owned()));
                }
            }
            None => self.phone_dialog = None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialog(share: Option<OwnShare>) -> ShareLimits {
        ShareLimits::new(
            1,
            "Set",
            share,
            crate::torrents::SharingLimits {
                ratio: Some(1.0),
                ..Default::default()
            },
        )
    }

    #[test]
    fn global_limits_keep_no_own_ones() {
        assert_eq!(dialog(None).choice(), Ok(None));
    }

    #[test]
    fn own_limits_are_read_from_the_boxes() {
        let mut d = dialog(None);
        d.own = true;
        d.ratio_on = true;
        d.ratio = "1,5".into();
        d.idle_on = true;
        d.idle = "45".into();
        d.then = ShareEnd::Remove;
        assert_eq!(
            d.choice(),
            Ok(Some(OwnShare {
                ratio: Some(150),
                minutes: None,
                idle_minutes: Some(45),
                then: ShareEnd::Remove,
            }))
        );
        d.minutes_on = true;
        d.minutes = "0".into();
        assert!(d.choice().is_err(), "0 minutes is no limit");
    }

    /// Nothing destructive on one click: removing the files is asked about when chosen, once.
    #[test]
    fn removing_with_files_is_asked_once() {
        let with_files = OwnShare {
            then: ShareEnd::RemoveWithFiles,
            ..Default::default()
        };
        assert!(dialog(None).asks(Some(with_files)));
        assert!(!dialog(Some(with_files)).asks(Some(with_files)));
        assert!(!dialog(None).asks(Some(OwnShare::default())));
        assert!(!dialog(None).asks(None));
    }
}
