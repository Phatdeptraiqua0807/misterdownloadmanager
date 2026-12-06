//! Right-click → Verify checksum… (beyond IDM, D-015): paste the published hash; a finished file
//! is checked at once, an unfinished one when its download ends (the engine verifies it before
//! the final rename). The dialog is ours; it uses the light dialog style.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use mdm_engine::verify::Hash;

use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r, text};

/// A check of the file: its digest once read, or why it couldn't be.
type Check = Arc<Mutex<Option<Result<Vec<u8>, String>>>>;

pub struct ChecksumDialog {
    pub id: u64,
    text: String,
    file: Option<PathBuf>,
    check: Option<Check>,
    focused: bool,
    /// The window closed (a check still running tells its verdict through the app).
    gone: Arc<std::sync::atomic::AtomicBool>,
}

impl ChecksumDialog {
    /// `file`: the finished file (checked now); None for a download still to finish.
    pub fn new(id: u64, known: Option<&Hash>, file: Option<PathBuf>) -> Self {
        ChecksumDialog {
            id,
            text: known.map(Hash::display).unwrap_or_default(),
            file,
            check: None,
            focused: false,
            gone: Default::default(),
        }
    }

    /// The file's own checksum when the check found it differs (shown, to copy, under the
    /// verdict).
    fn mismatch(&self) -> Option<Hash> {
        let want = Hash::parse(&self.text)?;
        let check = self.check.as_ref()?.lock().unwrap();
        match &*check {
            Some(Ok(got)) if *got != want.value => Some(Hash {
                value: got.clone(),
                ..want
            }),
            _ => None,
        }
    }

    /// The check of the finished file found it has the checksum typed (#2064: a warning about
    /// its server's checksum then goes).
    pub fn matched(&self) -> bool {
        let Some(want) = Hash::parse(&self.text) else {
            return false;
        };
        self.check
            .as_ref()
            .is_some_and(|c| matches!(&*c.lock().unwrap(), Some(Ok(got)) if *got == want.value))
    }

    /// `Done(hash)`: keep it with the download. Close and the window's × both keep a hash that
    /// was checked.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Hash> {
        // A phone: a sheet with the field and one button (phone.rs).
        if crate::app::phone::active(ctx) {
            let out = self.phone_show(ctx);
            return self.after(out);
        }
        let id = format!("checksum-{}", self.id);
        let got = self.mismatch();
        let extra = if got.is_some() { 30.0 } else { 0.0 };
        let out = window(
            ctx,
            &id,
            "Verify checksum",
            [
                430.0,
                118.0 + extra + crate::app::phone::phone_buttons_extra(ctx, 1),
            ],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                text(
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    crate::i18n::t("Expected checksum (MD5, SHA-1, SHA-256, SHA-512 or CRC32):"),
                    LIGHT_TEXT(),
                );
                let edit = winui::edit_light(
                    ui,
                    r(o, 11.0, 31.0, 408.0, 23.0),
                    &mut self.text,
                    true,
                    false,
                );
                // Not on a phone: the keyboard it opens would cover the page (phone.rs).
                if !self.focused && !crate::app::phone::active(ui.ctx()) {
                    edit.request_focus();
                    self.focused = true;
                }
                let hash = Hash::parse(&self.text);
                if edit.changed() {
                    self.check = None;
                }
                let (line, color) = match (&hash, &self.check) {
                    (None, _) if !self.text.trim().is_empty() => (
                        crate::i18n::t("Not a checksum this can read").to_owned(),
                        winui::ERROR(),
                    ),
                    (None, _) => (String::new(), LIGHT_TEXT()),
                    (Some(h), Some(c)) => match &*c.lock().unwrap() {
                        None => (
                            crate::i18n::t("Checking...").to_owned(),
                            winui::LIGHT_DISABLED(),
                        ),
                        Some(Ok(v)) if *v == h.value => (
                            crate::i18n::fmt(
                                crate::i18n::t("The file matches ({algorithm})"),
                                &[("algorithm", h.algo.name())],
                            ),
                            winui::SUCCESS(),
                        ),
                        Some(Ok(_)) => (
                            crate::i18n::fmt(
                                crate::i18n::t("The file does NOT match ({algorithm})"),
                                &[("algorithm", h.algo.name())],
                            ),
                            winui::ERROR(),
                        ),
                        Some(Err(e)) => (
                            crate::i18n::fmt(
                                crate::i18n::t("Cannot read the file: {error}"),
                                &[("error", &e.to_string())],
                            ),
                            winui::ERROR(),
                        ),
                    },
                    (Some(h), None) if self.file.is_none() => (
                        crate::i18n::fmt(
                            crate::i18n::t("{algorithm}: checked when the download finishes"),
                            &[("algorithm", h.algo.name())],
                        ),
                        LIGHT_TEXT(),
                    ),
                    (Some(h), None) => (
                        crate::i18n::fmt(
                            crate::i18n::t("{algorithm} checksum"),
                            &[("algorithm", h.algo.name())],
                        ),
                        LIGHT_TEXT(),
                    ),
                };
                // A result's mark before it: matches, does not match, can't be read (#2008).
                let x = winui::note_mark(
                    ui,
                    &p,
                    o.x + 11.0,
                    o.y + 72.0,
                    crate::icons::Mark::of_ink(color),
                );
                winui::select_fit(
                    ui,
                    x,
                    o.y + 72.0,
                    &line,
                    color,
                    o.x + 419.0,
                    false,
                    "checksum-status",
                );
                if let Some(got) = &got {
                    winui::readonly_field(
                        ui,
                        r(o, 11.0, 80.0, 408.0, 23.0),
                        &got.display(),
                        LIGHT_BG(),
                        true,
                        "checksum-got",
                    )
                    .on_hover_text(crate::i18n::t(
                        // i18n: tooltip of the box showing the checksum the file really has
                        "The file's own checksum",
                    ));
                }
                let o = o + egui::vec2(0.0, extra);
                // Verify waits while a check runs.
                let checking = self
                    .check
                    .as_ref()
                    .is_some_and(|c| c.lock().unwrap().is_none());
                let valid = hash.is_some() && !checking;
                let kind = if valid {
                    ButtonKind::Default
                } else {
                    ButtonKind::Disabled
                };
                let (primary, secondary) = if self.file.is_some() {
                    // i18n: both verbs: Verify = check the file now; Close = close the window
                    (crate::i18n::mark("Verify"), crate::i18n::mark("Close"))
                } else {
                    (crate::i18n::mark("OK"), crate::i18n::mark("Cancel"))
                };
                // As wide as their labels in this language (#192).
                let [go_at, close_at] = winui::buttons_to_right(
                    &p,
                    419.0,
                    8.0,
                    &[(primary, 73.0), (secondary, 73.0)],
                    160.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                // A phone: the two big across the page.
                let (go_r, close_r) = if crate::app::phone::active(ui.ctx()) {
                    let (b, _) = crate::app::phone::button_rects(o, 87.0, 430.0, 2, false);
                    (b[0], b[1])
                } else {
                    (
                        r(o, go_at.0, 87.0, go_at.1, 21.0),
                        r(o, close_at.0, 87.0, close_at.1, 21.0),
                    )
                };
                let go = winui::button_light(ui, go_r, primary, kind, false);
                let go = winui::why_disabled(
                    go,
                    !valid,
                    if checking {
                        // i18n: why Verify is greyed: the file is being checked
                        "Checking the file..."
                    } else {
                        // i18n: why Verify / OK is greyed in Verify checksum
                        "Paste the checksum the download's page gives"
                    },
                )
                .clicked();
                let close = winui::button_light(ui, close_r, secondary, ButtonKind::Normal, false)
                    .clicked();
                let enter = winui::enter_pressed(ui);
                if close || winui::escape_pressed(ui) {
                    // A checked file keeps its hash with the download.
                    match (hash, &self.check) {
                        (Some(h), Some(_)) => Outcome::Done(h),
                        _ => Outcome::Closed,
                    }
                } else if let (Some(h), true) = (hash, go || (enter && valid)) {
                    match &self.file {
                        None => Outcome::Done(h),
                        Some(_) => {
                            self.start_check(ui.ctx(), h);
                            Outcome::Open
                        }
                    }
                } else {
                    Outcome::Open
                }
            },
        );
        self.after(out)
    }

    /// The finished file's check against `h`, on a thread of its own; its verdict comes in
    /// `check` (or, the window closed meanwhile, as a message).
    fn start_check(&mut self, ctx: &egui::Context, h: Hash) {
        let Some(file) = &self.file else { return };
        let slot: Check = Arc::new(Mutex::new(None));
        let (out, file, ctx) = (slot.clone(), file.clone(), ctx.clone());
        let gone = self.gone.clone();
        std::thread::spawn(move || {
            let r = mdm_engine::verify::digest(&file, h.algo).map_err(|e| e.to_string());
            // Closed while it checked: the verdict comes anyway (a large file's was lost).
            if gone.load(std::sync::atomic::Ordering::Relaxed) {
                let name =
                    crate::i18n::isolate(&file.file_name().unwrap_or_default().to_string_lossy());
                let said = match &r {
                    Ok(v) if *v == h.value => {
                        crate::i18n::t("{file}: the file matches its checksum ({algorithm})")
                    }
                    Ok(_) => {
                        crate::i18n::t("{file}: the file does NOT match its checksum ({algorithm})")
                    }
                    Err(_) => crate::i18n::t("{file} could not be read to check it"),
                };
                crate::dialogs::tell(
                    crate::i18n::mark("Verify checksum"),
                    crate::i18n::fmt(said, &[("file", &name), ("algorithm", h.algo.name())]),
                );
            }
            *out.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
        self.check = Some(slot);
    }

    /// The phone's Verify checksum: a sheet with the checksum's field (full width, its label
    /// above), the verdict under it (and the file's own checksum when it differs), and Verify (OK
    /// for a download still to finish) at its bottom, busy while the file is read. Back, or a tap
    /// above it, closes it.
    fn phone_show(&mut self, ctx: &egui::Context) -> Outcome<Hash> {
        use crate::phonekit::{self as kit, Keyboard, Style};
        let key = format!("checksum-{}", self.id);
        crate::crash::window(&key);
        let id = egui::Id::unique(("phone-checksum", self.id));
        let t = kit::tones();
        let got = self.mismatch();
        let hash = Hash::parse(&self.text);
        let (line, ink) = match (&hash, &self.check) {
            (None, _) if !self.text.trim().is_empty() => (
                crate::i18n::t("Not a checksum this can read").to_owned(),
                t.error,
            ),
            (None, _) => (String::new(), t.on_surface_variant),
            (Some(h), Some(c)) => match &*c.lock().unwrap() {
                None => (
                    crate::i18n::t("Checking...").to_owned(),
                    t.on_surface_variant,
                ),
                Some(Ok(v)) if *v == h.value => (
                    crate::i18n::fmt(
                        crate::i18n::t("The file matches ({algorithm})"),
                        &[("algorithm", h.algo.name())],
                    ),
                    t.go,
                ),
                Some(Ok(_)) => (
                    crate::i18n::fmt(
                        crate::i18n::t("The file does NOT match ({algorithm})"),
                        &[("algorithm", h.algo.name())],
                    ),
                    t.error,
                ),
                Some(Err(e)) => (
                    crate::i18n::fmt(
                        crate::i18n::t("Cannot read the file: {error}"),
                        &[("error", &e.to_string())],
                    ),
                    t.error,
                ),
            },
            (Some(h), None) if self.file.is_none() => (
                crate::i18n::fmt(
                    crate::i18n::t("{algorithm}: checked when the download finishes"),
                    &[("algorithm", h.algo.name())],
                ),
                t.on_surface_variant,
            ),
            (Some(h), None) => (
                crate::i18n::fmt(
                    crate::i18n::t("{algorithm} checksum"),
                    &[("algorithm", h.algo.name())],
                ),
                t.on_surface_variant,
            ),
        };
        let checking = self
            .check
            .as_ref()
            .is_some_and(|c| c.lock().unwrap().is_none());
        let valid = hash.is_some() && !checking;
        let primary = if self.file.is_some() {
            crate::i18n::t("Verify")
        } else {
            crate::i18n::t("OK")
        };
        let mut submitted = false;
        let text = &mut self.text;
        let check = &mut self.check;
        let (_, go, closed) = kit::sheet_with_footer(
            ctx,
            id,
            Some(crate::i18n::t("Verify checksum")),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let error = (hash.is_none() && !text.trim().is_empty()).then_some(line.as_str());
                let out = kit::field(
                    ui,
                    id.with("field"),
                    crate::i18n::t("Expected checksum (MD5, SHA-1, SHA-256, SHA-512 or CRC32):"),
                    text,
                    Keyboard::Text,
                    false,
                    "",
                    error,
                );
                if out.changed {
                    *check = None;
                }
                submitted = out.submitted;
                if error.is_none() && !line.is_empty() {
                    // A match: a green check before it (the text stays in the page's ink, which
                    // reads on both themes).
                    let matched = ink == t.go;
                    let lead = if matched { 28.0 } else { 0.0 };
                    let w = ui.available_width();
                    let g = kit::layout(
                        ui,
                        &line,
                        kit::Type::BodyMedium.font(),
                        if matched { t.on_surface } else { ink },
                        w - 2.0 * kit::dp::MARGIN - lead,
                        0,
                    );
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(w, g.size().y.max(24.0) + 16.0),
                        egui::Sense::hover(),
                    );
                    if matched {
                        let c = egui::pos2(kit::start_x(r, kit::dp::MARGIN + 10.0), r.center().y);
                        crate::app::phone::icon(
                            ui.painter(),
                            c,
                            20.0,
                            crate::app::phone::Ico::Check,
                            t.go,
                            2.2,
                        );
                    }
                    let x = kit::start_x(r, kit::dp::MARGIN + lead);
                    let gy = r.center().y - g.size().y / 2.0;
                    kit::draw_from_start(ui, g, x, gy);
                }
                if let Some(got) = &got {
                    kit::info_row(
                        ui,
                        crate::i18n::t("The file's own checksum"),
                        &got.display(),
                        None,
                    );
                }
            },
            16.0 + 48.0 + 16.0,
            |ui, foot| {
                let b = egui::Rect::from_min_size(
                    egui::pos2(foot.min.x + kit::dp::MARGIN, foot.min.y + 16.0),
                    egui::vec2(foot.width() - 2.0 * kit::dp::MARGIN, 48.0),
                );
                kit::button(
                    ui,
                    b,
                    id.with("go"),
                    primary,
                    Style::Primary,
                    valid,
                    checking,
                )
                .clicked()
            },
        );
        if closed {
            return Outcome::Closed;
        }
        match (hash, go || (submitted && valid)) {
            (Some(h), true) if valid => {
                kit::haptic();
                if self.file.is_some() {
                    self.start_check(ctx, h);
                    Outcome::Open
                } else {
                    Outcome::Done(h)
                }
            }
            _ => Outcome::Open,
        }
    }

    /// What the window's answer becomes once it is drawn: a check still running when it closed
    /// tells its verdict itself; its × (Back) keeps a checked hash, as Close does.
    fn after(&mut self, out: Outcome<Hash>) -> Outcome<Hash> {
        // Closed while a check runs: its thread tells the verdict when it comes.
        if !matches!(out, Outcome::Open)
            && self
                .check
                .as_ref()
                .is_some_and(|c| c.lock().unwrap().is_none())
        {
            self.gone.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        // The window's ×: as Close.
        match (out, Hash::parse(&self.text), &self.check) {
            (Outcome::Closed, Some(h), Some(_)) => Outcome::Done(h),
            (out, ..) => out,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2064: only a finished check that found the typed checksum clears a server's warning.
    #[test]
    fn matched_only_when_the_check_found_the_typed_checksum() {
        let md5 = "9e107d9d372bb6826bd81d3542a419d6";
        let typed = Hash::parse(md5).unwrap();
        let mut d = ChecksumDialog::new(1, Some(&typed), Some(PathBuf::from("fox.txt")));
        assert!(!d.matched(), "not checked yet");
        let check: Check = Arc::new(Mutex::new(None));
        d.check = Some(check.clone());
        assert!(!d.matched(), "still checking");
        *check.lock().unwrap() = Some(Ok(vec![0; 16]));
        assert!(!d.matched(), "another checksum");
        *check.lock().unwrap() = Some(Ok(typed.value.clone()));
        assert!(d.matched());
        *check.lock().unwrap() = Some(Err("gone".into()));
        assert!(!d.matched(), "unreadable");
        d.text = "not a hash".into();
        assert!(!d.matched());
    }
}
