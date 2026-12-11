//! Right-click → Refresh download address (#1744): a small waiting window that tells the user
//! to open the page and click the download again, catches the new link from the browser add-on
//! or clipboard, verifies it is the same file (size, and validators when the site gives them),
//! replaces the old address and resumes.

use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use mdm_engine::{FreshCheck, FreshExpect, FreshMismatch, KeptAnswer};
use reqwest::header::HeaderMap;
use tokio::task::AbortHandle;
use url::Url;

use crate::winui::{self, ButtonKind, r};

const WIDTH: f32 = 480.0;
const BASE_H: f32 = 176.0;

/// Where a candidate fresh address came from.
pub enum Source {
    Browser(Box<mdm_ipc::Command>),
    Clipboard,
    /// Found by MDM itself on the page the download came from ([`RefreshDialog::look_on_page`]).
    Page,
}

/// A verified fresh address ready to replace the waiting download's address and resume.
pub struct VerifiedFresh {
    pub id: u64,
    pub url: Url,
    pub kept: Option<Box<KeptAnswer>>,
    pub source: Source,
}

/// What [`RefreshDialog::show`] asks the app to do this frame.
pub enum Action {
    /// Still open and waiting.
    Open,
    /// User cancelled (Cancel, Escape, or the window's close button).
    Cancelled,
    /// User clicked Properties... to edit the address by hand.
    Properties,
    /// Verified match: apply the new address and resume.
    Apply(Box<VerifiedFresh>),
}

enum CheckOutcome {
    Matched {
        url: Url,
        kept: Option<Box<KeptAnswer>>,
        source: Source,
    },
    Rejected(String),
}

struct Checking {
    url: Url,
    abort: AbortHandle,
    slot: Arc<Mutex<Option<CheckOutcome>>>,
}

impl Drop for Checking {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

pub struct RefreshDialog {
    pub id: u64,
    file_name: String,
    size: Option<u64>,
    old_url: Url,
    page: Option<String>,
    checking: Option<Checking>,
    error: Option<String>,
    clip_ask: Option<crate::clipboard::Prefill>,
    pending_clipboard_url: Option<Url>,
    pending_open_page: Option<String>,
    gone: Arc<AtomicBool>,
}

impl RefreshDialog {
    pub fn new(item: &crate::model::Item, page: Option<String>) -> Self {
        RefreshDialog {
            id: item.id,
            file_name: item.file_name.clone(),
            size: item.size,
            old_url: item.url.clone(),
            page,
            checking: None,
            error: None,
            clip_ask: None,
            pending_clipboard_url: None,
            pending_open_page: None,
            gone: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn viewport_id(id: u64) -> String {
        format!("refresh-address-{id}")
    }

    pub fn mark_gone(&self) {
        self.gone.store(true, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub fn is_checking(&self) -> bool {
        self.checking.is_some()
    }

    #[cfg(test)]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// A clipboard URL waiting for the app to start checking it with the download's request
    /// settings.
    pub fn take_clipboard_url(&mut self) -> Option<Url> {
        self.pending_clipboard_url.take()
    }

    /// The source page URL if the user clicked Open page.
    pub fn take_open_page(&mut self) -> Option<String> {
        self.pending_open_page.take()
    }

    /// Reject a candidate URL with a translated reason before starting a network check (e.g. the
    /// exact same expired URL copied to the clipboard).
    pub fn note_error(&mut self, message: String) {
        self.checking = None;
        self.error = Some(message);
    }

    /// Start checking `url` in the background against `state_file` (when present) and `size` /
    /// `file_name` before replacing the download's address.
    #[allow(clippy::too_many_arguments)]
    pub fn start_check(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        url: Url,
        source: Source,
        headers: HeaderMap,
        opts: mdm_engine::Options,
        state_file: Option<PathBuf>,
        expected_type: Option<String>,
    ) {
        if matches!(source, Source::Clipboard) && url == self.old_url {
            self.note_error(
                // i18n: error in the Refresh download address window when the copied link is the expired one
                crate::i18n::t("That is the same address. Get a fresh link from the page.")
                    .to_owned(),
            );
            return;
        }
        self.error = None;
        let slot: Arc<Mutex<Option<CheckOutcome>>> = Arc::new(Mutex::new(None));
        let expect = FreshExpect {
            state_file,
            size: self.size,
            file_name: self.file_name.clone(),
            expected_type,
        };
        let (out, task_url, ui_ctx, gone) =
            (slot.clone(), url.clone(), ctx.clone(), self.gone.clone());
        let handle = rt.spawn(async move {
            let outcome =
                match mdm_engine::check_fresh_address(task_url.clone(), headers, &opts, expect)
                    .await
                {
                    Ok(FreshCheck::Match { kept, .. }) => CheckOutcome::Matched {
                        url: task_url,
                        kept,
                        source,
                    },
                    Ok(FreshCheck::Mismatch(m)) => CheckOutcome::Rejected(describe_mismatch(m)),
                    Err(mdm_engine::Error::Cancelled) => return,
                    Err(e) => CheckOutcome::Rejected(crate::i18n::fmt(
                        // i18n: error in the Refresh download address window when checking a candidate link failed; {error} = the reason
                        crate::i18n::t("Could not check that address: {error}"),
                        &[("error", &crate::errors::describe(&e))],
                    )),
                };
            if gone.load(Ordering::Relaxed) {
                return;
            }
            *out.lock().unwrap() = Some(outcome);
            ui_ctx.request_repaint();
            ui_ctx.request_ui_pass(egui::ViewportId::ROOT);
        });
        self.checking = Some(Checking {
            url,
            abort: handle.abort_handle(),
            slot,
        });
    }

    /// Look on `page`, the page a video was picked on, for its stream's new address (the old one
    /// under a new key, the first link `same` confirms: another video's stream listed before it
    /// is passed over), and take it as soon as it is found; else say so, and the window waits for
    /// the browser or a copied link as before.
    pub fn look_on_page(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        page: Url,
        headers: HeaderMap,
        opts: mdm_engine::Options,
        same: impl Fn(&Url) -> bool + Send + 'static,
    ) {
        self.error = None;
        let slot: Arc<Mutex<Option<CheckOutcome>>> = Arc::new(Mutex::new(None));
        let (out, old, at, ui_ctx, gone) = (
            slot.clone(),
            self.old_url.clone(),
            page.clone(),
            ctx.clone(),
            self.gone.clone(),
        );
        let handle = rt.spawn(async move {
            let found = mdm_engine::fresh_link_on_page(at, &old, headers, &opts, same).await;
            let outcome = match found {
                Ok(Some(url)) => CheckOutcome::Matched {
                    url,
                    kept: None,
                    source: Source::Page,
                },
                Ok(_) => CheckOutcome::Rejected(
                    crate::i18n::t(
                        // i18n: in the Refresh download address window, after MDM looked on the video's page for its new address by itself and found none
                        "Its page has no new link for it. Open the page and pick it again, or copy the new link.",
                    )
                    .to_owned(),
                ),
                Err(mdm_engine::Error::Cancelled) => return,
                Err(e) => CheckOutcome::Rejected(crate::i18n::fmt(
                    // i18n: in the Refresh download address window, when MDM couldn't read the video's page to look for its new address; {error} = the reason
                    crate::i18n::t("Could not read its page: {error}"),
                    &[("error", &crate::errors::describe(&e))],
                )),
            };
            if gone.load(Ordering::Relaxed) {
                return;
            }
            *out.lock().unwrap() = Some(outcome);
            ui_ctx.request_repaint();
            ui_ctx.request_ui_pass(egui::ViewportId::ROOT);
        });
        self.checking = Some(Checking {
            url: page,
            abort: handle.abort_handle(),
            slot,
        });
    }

    fn take_pasted_text(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.note_error(
                // i18n: error in the Refresh download address window when the clipboard is empty
                crate::i18n::t("The clipboard holds no text.").to_owned(),
            );
            return;
        }
        match parse_candidate_url(trimmed) {
            Some(url) if url == self.old_url => self.note_error(
                crate::i18n::t("That is the same address. Get a fresh link from the page.")
                    .to_owned(),
            ),
            Some(url) => {
                self.error = None;
                self.pending_clipboard_url = Some(url);
            }
            None => self.note_error(
                // i18n: error in the Refresh download address window when the clipboard holds no supported download link
                crate::i18n::t("The clipboard does not hold a valid download link.").to_owned(),
            ),
        }
    }

    /// Pull any completed background check or clipboard prefill into state; returns
    /// `Some(VerifiedFresh)` once a link is verified and ready to apply.
    pub fn poll_ready(&mut self) -> Option<VerifiedFresh> {
        if let Some(ask) = &mut self.clip_ask
            && let Some(got) = ask.answer()
        {
            self.clip_ask = None;
            match got {
                Some(text) => self.take_pasted_text(&text),
                None => self.note_error(crate::i18n::t("The clipboard holds no text.").to_owned()),
            }
        }
        let taken = self
            .checking
            .as_ref()
            .and_then(|c| c.slot.lock().unwrap().take());
        if let Some(res) = taken {
            self.checking = None;
            match res {
                CheckOutcome::Matched { url, kept, source } => {
                    self.mark_gone();
                    return Some(VerifiedFresh {
                        id: self.id,
                        url,
                        kept,
                        source,
                    });
                }
                CheckOutcome::Rejected(msg) => {
                    self.error = Some(msg);
                }
            }
        }
        None
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Action {
        if let Some(verified) = self.poll_ready() {
            return Action::Apply(Box::new(verified));
        }

        let id = Self::viewport_id(self.id);
        let extra = crate::dialogs::grow_extra(ctx, &id);
        let mut open_props = false;
        let outcome = crate::dialogs::window(
            ctx,
            &id,
            "Refresh download address",
            [WIDTH, BASE_H + extra],
            false,
            winui::BG(),
            |ui, o| {
                // Ctrl+V anywhere in the window checks the pasted link immediately.
                let mut pasted_event = None;
                let mut paste_shortcut = false;
                ui.input(|i| {
                    for ev in &i.events {
                        if let egui::Event::Paste(text) = ev {
                            pasted_event = Some(text.clone());
                        }
                    }
                    if i.modifiers.command && i.key_pressed(egui::Key::V) {
                        paste_shortcut = true;
                    }
                });
                if let Some(text) = pasted_event {
                    self.take_pasted_text(&text);
                } else if paste_shortcut && self.clip_ask.is_none() {
                    self.clip_ask = Some(crate::clipboard::Prefill::ask());
                }

                let p = ui.painter().clone();
                let (left, right) = (o.x + 11.0, o.x + WIDTH - 11.0);
                crate::fileicons::paint_at(
                    ui,
                    &p,
                    crate::fileicons::Kind::File(&self.file_name),
                    egui::pos2(left, o.y + 13.0),
                    16.0,
                );
                let title_line = match self.size {
                    Some(s) => format!(
                        "{} ({})",
                        crate::i18n::isolate(&self.file_name),
                        crate::dialogs::dialog_size(s)
                    ),
                    None => crate::i18n::isolate(&self.file_name),
                };
                winui::fit(
                    ui,
                    &p,
                    left + crate::fileicons::INDENT,
                    o.y + 25.0,
                    &title_line,
                    winui::TEXT(),
                    right,
                    ("refresh-file", self.id),
                );
                winui::etched_h(&p, left, o.y + 40.0, WIDTH - 22.0);

                let mut y = o.y + 58.0;
                let instr = crate::i18n::t(
                    // i18n: instruction in the Refresh download address window while waiting for a fresh link
                    "Open the page you downloaded it from and click the download again, or copy the new link.",
                );
                let instr_lines = winui::paragraph(&p, left, y, instr, winui::TEXT(), right, 16.0);
                y += instr_lines as f32 * 16.0 + 10.0;

                let (status_text, status_color) = if let Some(c) = &self.checking {
                    let host = crate::i18n::ltr(c.url.host_str().unwrap_or("?"));
                    (
                        crate::i18n::fmt(
                            // i18n: status in the Refresh download address window while checking a caught link; {host} = the server name
                            crate::i18n::t("Checking the new address ({host})..."),
                            &[("host", &host)],
                        ),
                        winui::TEXT(),
                    )
                } else if let Some(err) = &self.error {
                    (err.clone(), winui::ERROR())
                } else {
                    (
                        crate::i18n::t(
                            // i18n: status in the Refresh download address window while listening for a link
                            "Waiting for a new address from the browser or clipboard...",
                        )
                        .to_owned(),
                        winui::MUTED(),
                    )
                };
                let status_lines =
                    winui::paragraph(&p, left, y, &status_text, status_color, right, 15.0);
                y += status_lines as f32 * 15.0 + 12.0;

                let btn_y = (y - o.y).max(BASE_H - 32.0);
                crate::dialogs::grow_px(ui.ctx(), &id, (btn_y + 32.0) - BASE_H);

                // Left buttons: Open page (when known) and Properties... (manual fallback).
                if self.page.is_some() {
                    let pos = winui::buttons_from_left(
                        &p,
                        11.0,
                        8.0,
                        &[("Open page", 76.0), ("Properties...", 86.0)],
                        150.0,
                    );
                    if winui::button(
                        ui,
                        r(o, pos[0].0, btn_y, pos[0].1, 21.0),
                        // i18n: verb: open the download's web page in the browser
                        "Open page",
                        ButtonKind::Normal,
                        false,
                        None,
                    )
                    .clicked()
                        && let Some(page) = &self.page
                    {
                        self.pending_open_page = Some(page.clone());
                    }
                    if winui::button(
                        ui,
                        r(o, pos[1].0, btn_y, pos[1].1, 21.0),
                        // i18n: verb: open the download's File Properties window to enter the address by hand
                        "Properties...",
                        ButtonKind::Normal,
                        false,
                        None,
                    )
                    .clicked()
                    {
                        open_props = true;
                    }
                } else {
                    let w = winui::button_fit_width(&p, "Properties...", 86.0, 150.0);
                    if winui::button(
                        ui,
                        r(o, 11.0, btn_y, w, 21.0),
                        "Properties...",
                        ButtonKind::Normal,
                        false,
                        None,
                    )
                    .clicked()
                    {
                        open_props = true;
                    }
                }

                // Right buttons: Paste link and Cancel.
                let right_pos = winui::buttons_to_right(
                    &p,
                    WIDTH - 11.0,
                    8.0,
                    &[("Paste link", 78.0), ("Cancel", 73.0)],
                    150.0,
                );
                if winui::button(
                    ui,
                    r(o, right_pos[0].0, btn_y, right_pos[0].1, 21.0),
                    // i18n: verb: check the download link currently on the clipboard
                    "Paste link",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked()
                {
                    self.clip_ask = Some(crate::clipboard::Prefill::ask());
                }
                let cancel = winui::button(
                    ui,
                    r(o, right_pos[1].0, btn_y, right_pos[1].1, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();

                if open_props || cancel || winui::escape_pressed(ui) {
                    crate::dialogs::Outcome::Closed
                } else {
                    crate::dialogs::Outcome::Open
                }
            },
        );
        match outcome {
            crate::dialogs::Outcome::Open => Action::Open,
            crate::dialogs::Outcome::Closed | crate::dialogs::Outcome::Done(()) => {
                self.mark_gone();
                if open_props {
                    Action::Properties
                } else {
                    Action::Cancelled
                }
            }
        }
    }
}

/// Parse a candidate download link from clipboard text (including `thunder://`, `flashget://`,
/// and `qqdl://` wrapped links).
pub fn parse_candidate_url(text: &str) -> Option<Url> {
    let text = text.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    let (_, url) = crate::app::copied_address(text.to_owned())?;
    mdm_engine::supported(&url).then_some(url)
}

fn describe_mismatch(m: FreshMismatch) -> String {
    match m {
        FreshMismatch::WebPage => crate::i18n::t(
            // i18n: error in the Refresh download address window when the new link leads to an HTML page
            "That link leads to a web page, not the file.",
        )
        .to_owned(),
        FreshMismatch::Size { expected, got } => crate::i18n::fmt(
            // i18n: error in the Refresh download address window when the new link's file size differs; {got} = the new link's size, {expected} = this download's size
            crate::i18n::t("Different file: size is {got}, expected {expected}."),
            &[
                ("got", &crate::dialogs::dialog_size(got)),
                ("expected", &crate::dialogs::dialog_size(expected)),
            ],
        ),
        FreshMismatch::Validators => crate::i18n::t(
            // i18n: error in the Refresh download address window when the file on the server changed (different ETag, date, or digest)
            "The file at that address has changed on the server.",
        )
        .to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Category, Item};
    use base64::Engine as _;

    fn sample_item() -> Item {
        let mut item = Item::new(
            7,
            Url::parse("https://dl.example.com/old/pack.zip?sig=expired").unwrap(),
            PathBuf::from("pack.zip"),
            Category::Compressed,
        );
        item.size = Some(10 * 1024 * 1024);
        item
    }

    #[test]
    fn parse_candidate_url_handles_plain_and_wrapped_links() {
        let plain = "https://cdn.example.com/fresh/pack.zip?sig=new";
        assert_eq!(
            parse_candidate_url(&format!("  {plain}\n"))
                .as_ref()
                .map(Url::as_str),
            Some(plain)
        );
        let thunder = format!(
            "thunder://{}",
            base64::engine::general_purpose::STANDARD.encode(format!("AA{plain}ZZ"))
        );
        assert_eq!(
            parse_candidate_url(&thunder).as_ref().map(Url::as_str),
            Some(plain)
        );
        for bad in [
            "",
            "   ",
            "not a url",
            "https://a.example/1.zip\nhttps://a.example/2.zip",
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
            "file:///C:/temp/pack.zip",
        ] {
            assert_eq!(parse_candidate_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn take_pasted_text_validates_and_queues_candidate() {
        let item = sample_item();
        let mut dlg = RefreshDialog::new(&item, Some("https://example.com/dl".into()));

        dlg.take_pasted_text("   ");
        assert!(dlg.error().is_some());
        assert!(dlg.take_clipboard_url().is_none());

        dlg.take_pasted_text("not a link");
        assert!(dlg.error().is_some());
        assert!(dlg.take_clipboard_url().is_none());

        dlg.take_pasted_text(item.url.as_str());
        assert!(dlg.error().is_some());
        assert!(dlg.take_clipboard_url().is_none());

        let fresh = "https://cdn.example.com/new/pack.zip?sig=fresh";
        dlg.take_pasted_text(fresh);
        assert!(dlg.error().is_none());
        assert_eq!(
            dlg.take_clipboard_url().as_ref().map(Url::as_str),
            Some(fresh)
        );
    }

    #[test]
    fn show_renders_and_cancels_on_escape() {
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let input = egui::RawInput {
                viewport_id: viewport.ids.this,
                viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                    .collect(),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(WIDTH, BASE_H),
                )),
                ..Default::default()
            };
            let mut ui_cb = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
            out.textures_delta.clear();
        });
        let item = sample_item();
        let mut dlg = RefreshDialog::new(&item, Some("https://example.com/dl".into()));
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        let mut action = Action::Open;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            action = dlg.show(ui.ctx());
        });
        out.textures_delta.clear();
        assert!(matches!(action, Action::Open));

        dlg.note_error("Different file".to_owned());
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            action = dlg.show(ui.ctx());
        });
        out.textures_delta.clear();
        assert!(matches!(action, Action::Open));

        // Escape inside the dialog's viewport cancels it.
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let input = egui::RawInput {
                viewport_id: viewport.ids.this,
                viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                    .collect(),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(WIDTH, BASE_H),
                )),
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            };
            let mut ui_cb = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
            out.textures_delta.clear();
        });
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            action = dlg.show(ui.ctx());
        });
        out.textures_delta.clear();
        assert!(matches!(action, Action::Cancelled));
    }
}
