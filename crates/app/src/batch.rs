//! File → Add batch download (notes/ui-spec/scheduler-and-misc.md §3): an address with an
//! asterisk, replaced by numbers or letters over a range, previewed before it is added.

use egui::{Pos2, Ui, vec2};

use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r, text};

/// The window's width: the desktop's, or on a phone (phone.rs) the page's.
fn width(ctx: &egui::Context) -> f32 {
    crate::app::phone::layout_width(ctx, 474.0)
}

/// On a phone, a row the desktop has beside another moves under it, this much lower: Wildcard
/// size under From and To, the password under the login.
const PHONE_ROW: f32 = 30.0;

/// How much taller the window is on a phone: those two rows, the description's extra lines on
/// a narrow page (up to three), and OK and Cancel big.
fn phone_height(ctx: &egui::Context) -> f32 {
    if crate::app::phone::active(ctx) {
        2.0 * PHONE_ROW + 3.0 * 13.0 + crate::app::phone::BUTTON_H - 21.0
    } else {
        0.0
    }
}

pub struct Batch {
    address: String,
    letters: bool,
    from: String,
    to: String,
    size: String,
    auth: bool,
    login: String,
    password: String,
    /// Save to: every file of the batch there; empty, each to its category's folder.
    folder: String,
    focused: bool,
    /// The pattern's addresses (or why none), and the inputs they were made from.
    cached: Option<(PatternKey, Result<Vec<url::Url>, &'static str>)>,
    /// The keys go to To when it opens (a pattern made from a copied address, #709), else to
    /// the address.
    focus_to: bool,
    /// With one folder for every download (Options → Save to, #1973): General's folder, where
    /// an empty Save to's files go, shown in the empty box.
    one_folder: Option<String>,
    /// On a phone: the page built from phonekit's parts (batchphone.rs), its dialog.
    phone: phonepage::PhoneUi,
}

// The phone's Batch download page, built from phonekit's parts.
#[path = "batchphone.rs"]
mod phonepage;

/// What a pattern's addresses are made from: address, letters, from, to, size.
type PatternKey = (String, bool, String, String, String);

/// What OK adds: the addresses, the login if one was given, and the folder they all go to if
/// one was (else each file goes to its category's folder).
pub struct Added {
    pub urls: Vec<url::Url>,
    pub login: Option<(String, String)>,
    pub folder: Option<std::path::PathBuf>,
}

impl Batch {
    /// Empty, the range 0 to 10.
    pub fn new() -> Self {
        Batch {
            address: String::new(),
            letters: false,
            from: "0".into(),
            to: "10".into(),
            size: "1".into(),
            auth: false,
            login: String::new(),
            password: String::new(),
            folder: String::new(),
            focused: false,
            cached: None,
            focus_to: false,
            one_folder: None,
            phone: Default::default(),
        }
    }

    /// Options → Save to → one folder for every download (#1973): `general` is General's
    /// folder, which the empty Save to box names (else "Each file's category folder").
    pub fn with_one_folder(mut self, general: Option<String>) -> Self {
        self.one_folder = general;
        self
    }

    /// Add batch download from clipboard (#709): the copied address with its number as the
    /// `*`, From that number and To too, the keys in To (its number selected) for the last one.
    pub fn with_pattern(p: crate::clipbatch::Pattern) -> Self {
        Batch {
            address: p.address,
            from: p.from.to_string(),
            to: p.to.to_string(),
            size: p.width.clamp(1, 10).to_string(),
            focus_to: true,
            ..Self::new()
        }
    }

    /// The addresses the pattern stands for (empty while it isn't valid).
    #[cfg(test)]
    fn expand(&self) -> Vec<url::Url> {
        self.pattern().unwrap_or_default()
    }

    /// The folder Save to names, if it names one.
    fn save_to(&self) -> Option<std::path::PathBuf> {
        let folder = self.folder.trim();
        (!folder.is_empty()).then(|| std::path::PathBuf::from(folder))
    }

    /// The addresses the pattern stands for, or why there are none (English, marked).
    fn pattern(&self) -> Result<Vec<url::Url>, &'static str> {
        let Some((head, tail)) = self.address.trim().split_once('*') else {
            // i18n: why Batch download's OK is greyed
            return Err(crate::i18n::mark(
                "Put a * in the address where the numbers or letters go",
            ));
        };
        if tail.contains('*') {
            // i18n: why Batch download's OK is greyed
            return Err(crate::i18n::mark("Use one * only"));
        }
        // A number typed with its zeros (`01`, #2977) is as wide as typed, whatever the size says.
        let width: usize = [&self.from, &self.to]
            .into_iter()
            .filter_map(|n| zero_padded(n))
            .fold(self.size.parse().unwrap_or(1), usize::max)
            .clamp(1, 10);
        let parts: Vec<String> = if self.letters {
            let (Some(a), Some(b)) = (self.from.chars().next(), self.to.chars().next()) else {
                // i18n: why Batch download's OK is greyed
                return Err(crate::i18n::mark("Type a letter in From and in To"));
            };
            if !a.is_ascii_alphabetic() || !b.is_ascii_alphabetic() {
                return Err(crate::i18n::mark("Type a letter in From and in To"));
            }
            // In From's case (Z to a would run through [\]^_` between the cases).
            let b = if a.is_ascii_uppercase() {
                b.to_ascii_uppercase()
            } else {
                b.to_ascii_lowercase()
            };
            if a > b {
                // i18n: why Batch download's OK is greyed
                return Err(crate::i18n::mark("From must come before To"));
            }
            // One letter per file; the wildcard size applies to numbers.
            (a..=b).map(|c| c.to_string()).collect()
        } else {
            let (Ok(a), Ok(b)) = (self.from.parse::<u64>(), self.to.parse::<u64>()) else {
                // i18n: why Batch download's OK is greyed
                return Err(crate::i18n::mark("Type a number in From and in To"));
            };
            if a > b {
                return Err(crate::i18n::mark("From must come before To"));
            }
            if b - a > 100_000 {
                // i18n: why Batch download's OK is greyed
                return Err(crate::i18n::mark(
                    "That is more than 100,000 files: make the range smaller",
                ));
            }
            (a..=b).map(|n| format!("{n:0width$}")).collect()
        };
        let urls: Vec<url::Url> = parts
            .iter()
            .filter_map(|p| crate::model::parse_address(&format!("{head}{p}{tail}")).ok())
            .filter(mdm_engine::supported)
            .collect();
        if urls.is_empty() {
            // i18n: why Batch download's OK is greyed
            return Err(crate::i18n::mark(
                "The address must start with http://, https:// or ftp://",
            ));
        }
        Ok(urls)
    }

    /// The pattern's addresses worked out again, only when the pattern changed (up to 100,000
    /// addresses).
    fn refresh(&mut self) {
        let key = (
            self.address.clone(),
            self.letters,
            self.from.clone(),
            self.to.clone(),
            self.size.clone(),
        );
        if self.cached.as_ref().is_none_or(|(k, _)| *k != key) {
            let made = self.pattern();
            self.cached = Some((key, made));
        }
    }

    /// What the pattern adds as it stands: its addresses, the login and the folder; `None`
    /// while it makes none.
    pub fn added(&mut self) -> Option<Added> {
        self.refresh();
        match self.cached.as_ref().map(|(_, r)| r) {
            Some(Ok(urls)) if !urls.is_empty() => Some(Added {
                urls: urls.clone(),
                login: self
                    .auth
                    .then(|| (self.login.clone(), self.password.clone())),
                folder: self.save_to(),
            }),
            _ => None,
        }
    }

    /// Whether the pattern makes addresses (each frame: nothing copied).
    pub fn ready(&mut self) -> bool {
        self.refresh();
        matches!(self.cached.as_ref().map(|(_, r)| r), Some(Ok(urls)) if !urls.is_empty())
    }

    /// Why the pattern makes no addresses (English, marked), if it makes none.
    pub fn why(&mut self) -> Option<&'static str> {
        self.refresh();
        match self.cached.as_ref().map(|(_, r)| r) {
            Some(Err(e)) => Some(*e),
            _ => None,
        }
    }

    /// The address as typed, with its `*`: the name of the package its addresses make in Link
    /// grabber's list.
    pub fn pattern_text(&self) -> String {
        self.address.trim().to_owned()
    }

    /// Options → Save to → one folder for every download (#1973), as it is when the window
    /// opens: General's folder, which the empty Save to box names.
    pub fn set_one_folder(&mut self, general: Option<String>) {
        self.one_folder = general;
    }

    /// Batch download as Link grabber's tab (#2676), in `w` points from `o`: the same fields,
    /// with Add to list instead of OK and Cancel (the window's own buttons add or close).
    /// `true` when Add to list was clicked with a pattern that makes addresses.
    pub fn tab(&mut self, ui: &mut Ui, o: Pos2, w: f32) -> bool {
        self.refresh();
        let cached = self.cached.take();
        let (urls, why): (&[url::Url], Option<&'static str>) = match cached.as_ref().map(|(_, r)| r)
        {
            Some(Ok(u)) => (u, None),
            Some(Err(e)) => (&[], Some(*e)),
            None => (&[], None),
        };
        let out = self.body(ui, o, w, urls, why, true);
        self.cached = cached;
        matches!(out, Outcome::Done(()))
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Added> {
        self.refresh();
        // Lent to the body (not copied each frame), put back after.
        let cached = self.cached.take();
        let (urls, why): (&[url::Url], Option<&'static str>) = match cached.as_ref().map(|(_, r)| r)
        {
            Some(Ok(u)) => (u, None),
            Some(Err(e)) => (&[], Some(*e)),
            None => (&[], None),
        };
        let outcome = if crate::app::phone::active(ctx) {
            self.phone_page(ctx, urls, why)
        } else {
            window(
                ctx,
                "batch",
                "Batch download",
                [width(ctx), 420.0 + phone_height(ctx)],
                false,
                LIGHT_BG(),
                |ui, o| self.body(ui, o, width(ui.ctx()), urls, why, false),
            )
        };
        let out = match outcome {
            Outcome::Done(()) => Outcome::Done(Added {
                urls: urls.to_vec(),
                login: self
                    .auth
                    .then(|| (self.login.clone(), self.password.clone())),
                folder: self.save_to(),
            }),
            Outcome::Closed => Outcome::Closed,
            Outcome::Open => Outcome::Open,
        };
        self.cached = cached;
        out
    }

    /// `w` points wide; `why`: why the pattern makes no addresses (OK's tooltip). In Link
    /// grabber (`tab`, #2676): Add to list in place of OK and Cancel, `Done` when it is clicked.
    fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        w: f32,
        urls: &[url::Url],
        why: Option<&'static str>,
        tab: bool,
    ) -> Outcome<()> {
        let p = ui.painter().clone();
        let phone = crate::app::phone::active(ui.ctx());
        let lines = winui::paragraph(
            &p,
            o.x + 11.0,
            o.y + 17.0,
            crate::i18n::t(
                "It's possible to add a group of sequential file names like img001.jpg, img002.jpg, etc.,\nimg100.jpg to MDM download queue. Use the asterisk wildcard for the file name pattern.",
            ),
            LIGHT_TEXT(),
            o.x + w - 4.0,
            13.0,
        );
        text(
            &p,
            o.x + 11.0,
            o.y + 17.0 + 13.0 * lines as f32,
            &crate::i18n::fmt(
                // i18n: {address} = an example web address with a * in the file name
                crate::i18n::t("For example:  {address}"),
                &[(
                    "address",
                    &crate::i18n::ltr("http://www.example.com/pictures/img*.jpg"),
                )],
            ),
            LIGHT_TEXT(),
        );
        // A narrower page wraps the paragraph on more lines: what follows moves down with it.
        let o = o + vec2(0.0, (13.0 * (lines as f32 - 2.0)).max(0.0));
        // i18n: noun: the web address (URL) pattern
        text(
            &p,
            o.x + 11.0,
            o.y + 85.0,
            crate::i18n::t("Address"),
            LIGHT_TEXT(),
        );
        let edit = winui::edit_light(
            ui,
            r(o, 59.0, 72.0, w - 69.0, 21.0),
            &mut self.address,
            true,
            false,
        );
        // Not on a phone: the keyboard it opens would cover the page (phone.rs).
        let focus_address = !self.focused && !self.focus_to && !crate::app::phone::active(ui.ctx());
        if focus_address {
            edit.request_focus();
        }

        // Replace asterisk to: Numbers / Letters, From, To, Wildcard size.
        // i18n: group box title: what the * in the address is replaced with (numbers or letters)
        let caption = crate::i18n::t("Replace asterisk to");
        let cw = winui::text_width(&p, caption);
        winui::group_box(
            &p,
            r(
                o,
                11.0,
                110.0,
                w - 21.0,
                82.0 + if phone { PHONE_ROW } else { 0.0 },
            ),
            Some((o.x + 18.0, o.x + 22.0 + cw)),
        );
        text(&p, o.x + 20.0, o.y + 114.0, caption, LIGHT_TEXT());
        // i18n: the * in the address runs through numbers
        let numbers = winui::radio_light(ui, o + vec2(23.0, 129.0), !self.letters, "Numbers", true);
        // i18n: the * in the address runs through letters
        let letters = winui::radio_light(ui, o + vec2(138.0, 129.0), self.letters, "Letters", true);
        let key = winui::radio_keys(ui, &[numbers.clone(), letters.clone()]);
        if (numbers.clicked() || key == Some(0)) && self.letters {
            self.letters = false;
            self.from = "0".into();
            self.to = "10".into();
        }
        if (letters.clicked() || key == Some(1)) && !self.letters {
            self.letters = true;
            self.from = "a".into();
            self.to = "z".into();
        }
        // i18n: label before the first value of the range (an input box follows)
        text(
            &p,
            o.x + 17.0,
            o.y + 173.0,
            crate::i18n::t("From:"),
            LIGHT_TEXT(),
        );
        self.spin(ui, o, 80.0, 115.0, "from");
        // i18n: label before the last value of the range (an input box follows)
        text(
            &p,
            o.x + 161.0,
            o.y + 173.0,
            crate::i18n::t("To:"),
            LIGHT_TEXT(),
        );
        let to = self.spin(ui, o, 204.0, 239.0, "to");
        if !self.focused {
            if self.focus_to {
                to.request_focus();
            }
            self.focused = true;
        }
        // Its number selected once the window has the keys (a window shown a few frames after
        // it opens, on Linux, put the caret after it, and "12" typed made "112").
        if self.focus_to && to.has_focus() && ui.ctx().input(|i| i.viewport().focused == Some(true))
        {
            winui::select_all_text(ui.ctx(), to.id, &self.to);
            self.focus_to = false;
        }
        // A longer translation starts earlier instead of running into the box (down to just
        // after the To box), cut with "..." past that, whole on hover.
        let size_label = crate::i18n::t("Wildcard size");
        // On a phone, on a row of its own under From and To.
        let (size_y, size_x): (f32, f32) = if phone {
            (173.0 + PHONE_ROW, 80.0)
        } else {
            (173.0, 402.0)
        };
        let (rect, cut) = if phone {
            let rect = winui::text(&p, o.x + 17.0, o.y + size_y, size_label, LIGHT_TEXT());
            (rect, false)
        } else {
            winui::label_into(
                &p,
                o.x + 334.0,
                o.y + size_y,
                size_label,
                LIGHT_TEXT(),
                o.x + 402.0,
                o.x + 270.0,
            )
        };
        if cut {
            winui::full_on_hover(ui, rect, "batch-size", size_label);
        }
        let size_x = if phone {
            size_x.max(17.0 + winui::text_width(&p, size_label) + 8.0)
        } else {
            size_x
        };
        self.spin_at(ui, o, size_x, size_x + 27.0, size_y - 19.0, "size");
        // What follows moves down past the phone's extra row.
        let o = o + vec2(0.0, if phone { PHONE_ROW } else { 0.0 });

        // Use authorization (the group's title is the checkbox).
        winui::group_box(
            &p,
            r(
                o,
                11.0,
                211.0,
                w - 21.0,
                40.0 + if phone { PHONE_ROW } else { 0.0 },
            ),
            Some(winui::caption_gap(
                &p,
                o.x + 20.0,
                o.x + 124.0,
                "Use authorization",
                true,
            )),
        );
        winui::checkbox_light(
            ui,
            o + vec2(20.0, 205.0),
            &mut self.auth,
            "Use authorization",
            true,
        );
        let on = self.auth;
        // On a phone the password under the login, both as wide as the box lets them be.
        let (login_x, field_x, login_w) = if phone {
            (30.0, 116.0, w - 21.0 - 9.0 - 116.0)
        } else {
            (85.0, 116.0, 117.0)
        };
        // i18n: noun: the user name for the server (an input box follows)
        winui::label(&p, o.x + login_x, o.y + 236.0, crate::i18n::t("Login"), on);
        winui::edit_light(
            ui,
            r(o, field_x, 221.0, login_w, 23.0),
            &mut self.login,
            on,
            false,
        );
        let (pw_label_x, pw_x, pw_y, pw_w) = if phone {
            (30.0, field_x, 221.0 + PHONE_ROW, login_w)
        } else {
            (290.0, 342.0, 221.0, 113.0)
        };
        winui::label(
            &p,
            o.x + pw_label_x,
            o.y + pw_y + 15.0,
            crate::i18n::t("Password"),
            on,
        );
        winui::password_light(ui, r(o, pw_x, pw_y, pw_w, 23.0), &mut self.password, on);
        let o = o + vec2(0.0, if phone { PHONE_ROW } else { 0.0 });

        // Preview: first, second and last file.
        let name = |i: Option<&url::Url>| {
            i.map(|u| mdm_engine::naming::file_name(None, u))
                .unwrap_or_default()
        };
        let rows = [
            // i18n: the first file name the pattern gives (its name follows)
            (
                crate::i18n::t("First file:"),
                280.0,
                268.0,
                name(urls.first()),
            ),
            (
                crate::i18n::t("Second file:"),
                301.0,
                289.0,
                name(urls.get(1)),
            ),
            (
                crate::i18n::t("Last file:"),
                337.0,
                323.0,
                if urls.len() > 1 {
                    name(urls.last())
                } else {
                    String::new()
                },
            ),
        ];
        for (label, _, y, value) in rows {
            let rc = r(o, 102.0, y, w - 112.0, 18.0);
            // The caption on the field's text line.
            let base = winui::baseline_in(o.y + y, 18.0);
            text(&p, o.x + 11.0, base, label, LIGHT_TEXT());
            // The shared read-only field (it was a hand-drawn Windows 7 sunken box): the address
            // can be selected and copied, and screen readers read it.
            winui::readonly_file(ui, rc, &value, ("batch-preview", y as i32));
        }
        text(&p, o.x + 23.0, o.y + 317.0, "...", LIGHT_TEXT());
        if urls.len() > 2 {
            // i18n: how many files the pattern gives in all
            let more = crate::i18n::tn(urls.len() as u64, "{n} file", "{n} files");
            text(&p, o.x + 102.0, o.y + 317.0, &more, LIGHT_TEXT());
        }

        // Save to: one folder for every file, or (empty) each to its category's folder, as Link
        // grabber's packages.
        // i18n: Batch download: the folder every file goes to (a label before its box)
        let folder_label = crate::i18n::t("Save to:");
        winui::fit(
            ui,
            &p,
            o.x + 11.0,
            winui::baseline_in(o.y + 354.0, 21.0),
            folder_label,
            LIGHT_TEXT(),
            o.x + 98.0,
            "batch-folder-label",
        );
        winui::folder_box(
            ui,
            r(o, 102.0, 354.0, w - 112.0, 21.0),
            &mut self.folder,
            "batch-folder",
            Some(match &self.one_folder {
                Some(general) => general.as_str(),
                None => crate::i18n::t("Each file's category folder"),
            }),
        );

        let valid = !urls.is_empty();
        if tab {
            // i18n: Link grabber's Batch download tab, a button: the addresses the pattern makes go to the Links tab's list (a package of their own), to be looked up and ticked there before they are added
            let label = crate::i18n::mark("Add to list");
            let bw = winui::button_width(&p, label, 73.0);
            let add = winui::button_light(
                ui,
                r(o, w - 11.0 - bw, 387.0, bw, 21.0),
                label,
                if valid {
                    ButtonKind::Normal
                } else {
                    ButtonKind::Disabled
                },
                false,
            );
            let add = winui::why_disabled(add, !valid, why.unwrap_or("")).clicked();
            return if valid && add {
                Outcome::Done(())
            } else {
                Outcome::Open
            };
        }
        // A phone: OK and Cancel big, side by side across the page.
        let (ok_at, cancel_at) = if phone {
            let (b, _) = crate::app::phone::button_rects(o, 387.0, w, 2, false);
            (b[0], b[1])
        } else {
            (
                r(o, 274.0, 387.0, 73.0, 21.0),
                r(o, 372.0, 387.0, 73.0, 21.0),
            )
        };
        let ok = winui::button_light(
            ui,
            ok_at,
            "OK",
            if valid {
                ButtonKind::Default
            } else {
                ButtonKind::Disabled
            },
            false,
        );
        let ok = winui::why_disabled(ok, !valid, why.unwrap_or("")).clicked();
        let cancel =
            winui::button_light(ui, cancel_at, "Cancel", ButtonKind::Normal, false).clicked();
        if cancel || winui::escape_pressed(ui) {
            Outcome::Closed
        } else if valid && (ok || winui::enter_pressed(ui)) {
            Outcome::Done(())
        } else {
            Outcome::Open
        }
    }

    /// An edit with its up-down buddy (`x` edit, `spin_x` buddy), 26 px tall.
    fn spin(&mut self, ui: &mut Ui, o: Pos2, x: f32, spin_x: f32, which: &str) -> egui::Response {
        self.spin_at(ui, o, x, spin_x, 154.0, which)
    }

    /// #2977: a number typed with its zeros (`01`) gives Wildcard size its width when that is
    /// larger, so the window shows the width the addresses use (`pattern`): the desktop's box
    /// once it writes the number without them, the phone's dialog as it keeps it. Never lowered.
    fn keep_zeros(&mut self, typed: &str) {
        if let Some(w) = zero_padded(typed)
            && self.size.parse::<usize>().unwrap_or(1) < w
        {
            self.size = w.min(10).to_string();
        }
    }

    /// [`Self::spin`] with its top at `top` (a phone's Wildcard size has a row of its own).
    fn spin_at(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        x: f32,
        spin_x: f32,
        top: f32,
        which: &str,
    ) -> egui::Response {
        let letters = self.letters && which != "size";
        let value = match which {
            "from" => &mut self.from,
            "to" => &mut self.to,
            _ => &mut self.size,
        };
        // One box, its arrows inside (they were a separate up-down beside it).
        let rc = r(o, x, top, spin_x + 18.0 - x, 26.0);
        let id = format!("batch-{which}");
        // The wildcard size runs 1 to 10 (what expand() makes); from and to, any number.
        let (min, max) = if which == "size" {
            (1, 10)
        } else {
            (0, 999_999_999)
        };
        if !letters {
            let typed = value.clone();
            let resp = winui::spin_box(ui, rc, value, min, max, true, &id);
            // #2977: this frame took the zeros away (left, the box writes `01` as `1`; Up/Down,
            // Page Up/Down and the arrows step it): they go to Wildcard size. Not when the
            // user typed them away (`01` replaced by `5`): that width is no longer wanted.
            if which != "size" && zero_padded(value).is_none() && !resp.changed() {
                self.keep_zeros(&typed);
            }
            return resp;
        }
        let (resp, step) = winui::spin_frame(ui, rc, true, &id, |ui, text| {
            winui::field_text(ui, text, value, true)
        });
        value.retain(|c| c.is_ascii_alphabetic());
        value.truncate(1);
        if step != 0 {
            *value = {
                let c = value.chars().next().unwrap_or('a');
                // Within the letter's own case.
                let (lo, hi) = if c.is_ascii_uppercase() {
                    (b'A', b'Z')
                } else {
                    (b'a', b'z')
                };
                let n = (c as u8 as i32 + step).clamp(lo as i32, hi as i32) as u8;
                (n as char).to_string()
            };
        }
        resp
    }
}

/// The width a number was typed with when it starts with a zero (`01`, `007`): its zeros are
/// part of the file names it stands for (#2977). None for a number without one (`1`, `10`, `0`).
fn zero_padded(n: &str) -> Option<usize> {
    let n = n.trim();
    (n.len() > 1 && n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit())).then_some(n.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2977: From typed as `01` keeps its zero in every address, Wildcard size left at 1; a
    /// wider size still wins, and a plain number or a lone 0 pads nothing.
    #[test]
    fn a_number_typed_with_its_zeros_keeps_them() {
        let mut b = batch("http://x/ep*.mp4");
        b.from = "01".into();
        b.to = "12".into();
        let urls = b.expand();
        assert_eq!(urls.len(), 12);
        assert_eq!(urls[0].as_str(), "http://x/ep01.mp4");
        assert_eq!(urls[11].as_str(), "http://x/ep12.mp4");
        b.size = "3".into();
        assert_eq!(b.expand()[0].as_str(), "http://x/ep001.mp4");
        b.size = "1".into();
        b.from = "0".into();
        b.to = "2".into();
        assert_eq!(b.expand()[0].as_str(), "http://x/ep0.mp4");
        // Wildcard size takes a typed number's width (the desktop box once it drops the zeros,
        // the phone's dialog as typed), never lowered.
        b.keep_zeros("01");
        assert_eq!(b.size, "2");
        b.size = "3".into();
        b.keep_zeros("01");
        assert_eq!(b.size, "3");
        b.keep_zeros("12");
        assert_eq!(b.size, "3");
        assert_eq!(zero_padded("007"), Some(3));
        assert_eq!(zero_padded("10"), None);
        assert_eq!(zero_padded("0"), None);
        assert_eq!(zero_padded("0a"), None);
    }

    /// One frame of From's box (left 10, top 10, 88 wide, its arrows in its last 19 px) with
    /// `events`; the box's response.
    fn from_box_frame(
        ctx: &egui::Context,
        b: &mut Batch,
        t: f64,
        events: Vec<egui::Event>,
    ) -> egui::Response {
        let input = egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            events,
            ..Default::default()
        };
        let mut resp = None;
        let mut out = ctx.run_ui(input, |ui| {
            resp = Some(b.spin_at(ui, Pos2::ZERO, 10.0, 80.0, 10.0, "from"));
        });
        out.textures_delta.clear();
        resp.unwrap()
    }

    /// A click at `p`, from frame time `t`: the pointer moved there in one frame (egui finds the
    /// widget under it from the frame before), pressed in the next, let go in the one after.
    fn click_from_box(ctx: &egui::Context, b: &mut Batch, t: f64, p: Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        from_box_frame(ctx, b, t, vec![egui::Event::PointerMoved(p)]);
        from_box_frame(ctx, b, t + 0.02, vec![button(true)]);
        from_box_frame(ctx, b, t + 0.05, vec![button(false)]);
    }

    fn key(k: egui::Key) -> egui::Event {
        egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// From's box given the keys: `01` in it, a click into it, a quiet frame.
    fn focused_from(b: &mut Batch) -> egui::Context {
        let ctx = egui::Context::default();
        b.from = "01".into();
        from_box_frame(&ctx, b, 0.0, vec![]);
        click_from_box(&ctx, b, 0.1, egui::pos2(30.0, 23.0));
        let focused = from_box_frame(&ctx, b, 0.2, vec![]);
        assert!(
            focused.has_focus(),
            "the click focuses the box (focused: {:?})",
            ctx.memory(|m| m.focused())
        );
        assert_eq!((b.from.as_str(), b.size.as_str()), ("01", "1"));
        ctx
    }

    /// #2977 review: `01` stepped in its box before it is left (Up / Down, Page Up, the box's
    /// arrow) is written without its zero, as leaving it does: each raises Wildcard size to the
    /// typed width, so the addresses keep it (`ep02`, not `ep2`).
    #[test]
    fn stepping_a_number_typed_with_its_zeros_keeps_the_width() {
        for (k, want) in [
            (egui::Key::ArrowUp, "2"),
            (egui::Key::ArrowDown, "0"),
            (egui::Key::PageUp, "11"),
        ] {
            let mut b = batch("http://x/ep*.mp4");
            b.to = "12".into();
            let ctx = focused_from(&mut b);
            from_box_frame(&ctx, &mut b, 0.3, vec![key(k)]);
            assert_eq!(b.from, want, "{k:?} steps the number");
            assert_eq!(b.size, "2", "{k:?} keeps the typed width");
            let first = b.expand()[0].to_string();
            assert_eq!(first, format!("http://x/ep{want:0>2}.mp4"), "{k:?}");
        }
        // The box's up arrow, without the box ever having the keys.
        let ctx = egui::Context::default();
        let mut b = batch("http://x/ep*.mp4");
        b.from = "001".into();
        from_box_frame(&ctx, &mut b, 0.0, vec![]);
        click_from_box(&ctx, &mut b, 0.1, egui::pos2(88.0, 15.0));
        assert_eq!((b.from.as_str(), b.size.as_str()), ("2", "3"), "the arrow");
        // Left (a click elsewhere): the size takes the width.
        let mut b = batch("http://x/ep*.mp4");
        let ctx = focused_from(&mut b);
        click_from_box(&ctx, &mut b, 0.3, egui::pos2(300.0, 250.0));
        from_box_frame(&ctx, &mut b, 0.5, vec![]);
        assert_eq!((b.from.as_str(), b.size.as_str()), ("1", "2"), "left");
        // A larger size the user chose stays.
        let mut b = batch("http://x/ep*.mp4");
        b.size = "4".into();
        b.from = "01".into();
        let ctx = egui::Context::default();
        from_box_frame(&ctx, &mut b, 0.0, vec![]);
        click_from_box(&ctx, &mut b, 0.1, egui::pos2(30.0, 23.0));
        from_box_frame(&ctx, &mut b, 0.2, vec![]);
        from_box_frame(&ctx, &mut b, 0.3, vec![key(egui::Key::ArrowUp)]);
        assert_eq!(
            (b.from.as_str(), b.size.as_str()),
            ("2", "4"),
            "larger size"
        );
        // The zeros typed away (`01` erased, `5` typed): no width is kept for them.
        let mut b = batch("http://x/ep*.mp4");
        let ctx = focused_from(&mut b);
        let typed = vec![
            key(egui::Key::End),
            key(egui::Key::Backspace),
            key(egui::Key::Backspace),
            egui::Event::Text("5".into()),
        ];
        from_box_frame(&ctx, &mut b, 0.3, typed);
        assert_eq!((b.from.as_str(), b.size.as_str()), ("5", "1"), "typed away");
    }

    /// #2977 review: the phone page's From / To (typed in a dialog, kept as typed) raise
    /// Wildcard size the same way as the desktop's boxes; plain numbers don't.
    #[test]
    fn the_phone_page_raises_the_size_too() {
        use phonepage::Edit;
        let mut b = batch("http://x/ep*.mp4");
        b.phone_typed(Edit::From, " 01 ");
        assert_eq!((b.from.as_str(), b.size.as_str()), ("01", "2"));
        b.phone_typed(Edit::To, "0012");
        assert_eq!((b.to.as_str(), b.size.as_str()), ("0012", "4"));
        b.phone_typed(Edit::From, "007");
        assert_eq!(b.size, "4", "a larger size stays");
        assert_eq!(b.expand()[0].as_str(), "http://x/ep0007.mp4");
        let mut plain = batch("http://x/ep*.mp4");
        plain.phone_typed(Edit::From, "5");
        plain.phone_typed(Edit::To, "0");
        assert_eq!(plain.size, "1", "plain numbers");
    }

    fn batch(address: &str) -> Batch {
        Batch {
            address: address.into(),
            ..Batch::new()
        }
    }

    /// #709: a numbered address copied (Add batch download from clipboard): the window opens
    /// with its pattern, the copied address first, To ready for the last number.
    #[test]
    fn a_copied_numbered_address_fills_the_pattern() {
        let p = crate::clipbatch::numbered("https://media.example.org/show/ep01.mp4").unwrap();
        let mut b = Batch::with_pattern(p);
        assert!(b.focus_to);
        assert_eq!(
            (
                b.address.as_str(),
                b.from.as_str(),
                b.to.as_str(),
                b.size.as_str()
            ),
            ("https://media.example.org/show/ep*.mp4", "1", "1", "2")
        );
        assert_eq!(
            b.expand().iter().map(|u| u.as_str()).collect::<Vec<_>>(),
            ["https://media.example.org/show/ep01.mp4"]
        );
        b.to = "12".into();
        let urls = b.expand();
        assert_eq!(urls.len(), 12);
        assert_eq!(urls[11].as_str(), "https://media.example.org/show/ep12.mp4");
        assert!(
            !Batch::new().focus_to,
            "File → Add batch download: the address"
        );
    }

    /// #1403: Save to empty (or blank) gives no folder, each file going to its category's;
    /// a folder typed or chosen is given whole, without the spaces around it.
    #[test]
    fn save_to_gives_the_batch_its_folder() {
        let mut b = batch("http://x/img*.jpg");
        assert_eq!(b.save_to(), None);
        b.folder = "   ".into();
        assert_eq!(b.save_to(), None);
        let folder = std::env::temp_dir().join("Batch pictures");
        b.folder = format!("  {}  ", folder.display());
        assert_eq!(b.save_to(), Some(folder));
    }

    #[test]
    fn numbers_with_a_wildcard_size() {
        let mut b = batch("http://x/img*.jpg");
        b.from = "1".into();
        b.to = "100".into();
        b.size = "3".into();
        let urls = b.expand();
        assert_eq!(urls.len(), 100);
        assert_eq!(urls[0].as_str(), "http://x/img001.jpg");
        assert_eq!(urls[99].as_str(), "http://x/img100.jpg");
    }

    #[test]
    fn letters_and_invalid_patterns() {
        let mut b = batch("http://x/part-*.rar");
        b.letters = true;
        b.from = "a".into();
        b.to = "c".into();
        let urls: Vec<String> = b.expand().iter().map(|u| u.to_string()).collect();
        assert_eq!(
            urls,
            [
                "http://x/part-a.rar",
                "http://x/part-b.rar",
                "http://x/part-c.rar"
            ]
        );
        // Mixed case: the range keeps From's case, never the signs between the cases.
        b.from = "y".into();
        b.to = "Z".into();
        let urls: Vec<String> = b.expand().iter().map(|u| u.to_string()).collect();
        assert_eq!(urls, ["http://x/part-y.rar", "http://x/part-z.rar"]);
        b.from = "Y".into();
        b.to = "a".into();
        assert!(b.expand().is_empty(), "Y to A: nothing between the cases");
        assert!(batch("http://x/no-asterisk.jpg").expand().is_empty());
        assert!(
            batch("http://x/*/*.jpg").expand().is_empty(),
            "one asterisk only"
        );
        assert_eq!(
            batch("ftp://x/*.jpg").expand().len(),
            11,
            "ftp addresses too"
        );
    }
}
