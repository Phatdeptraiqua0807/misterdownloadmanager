//! Download a gallery on a phone (a child of gallerydlg.rs, whose state it draws), built from
//! phonekit's parts: the gallery's address, what gallery-dl says of it (or that it is missing,
//! with Install), Save to (Android's folder picker), how many files at most (a number dialog),
//! Helpers (the full edition; the Play edition says which gallery-dl it has built in). Download
//! Now and Later stay at the bottom; Back closes the dialog first, then the page.

use super::*;
use crate::app::phone::Ico;
use crate::phonekit::{self as kit, Dialog, DialogOut, Keyboard, Row, Trailing, Type};

impl GalleryDialog {
    pub(super) fn phone_page(
        &mut self,
        ctx: &egui::Context,
        rt: &tokio::runtime::Handle,
    ) -> Outcome<()> {
        crate::crash::window("gallery-page");
        if let Some(d) = winui::picked(ctx, "gallery-folder") {
            self.folder = d.display().to_string();
        }
        let id = egui::Id::unique("gallery-phone-page");
        let tool = self.tool.clone().flatten();
        let page = self.page.trim().to_owned();
        let page_ok = url::Url::parse(&page).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
        // The address checked as soon as gallery-dl is there, and again when it changes.
        if let Some(t) = &tool
            && page_ok
            && self.check.is_none()
            && self.checked.as_ref().is_none_or(|(p, _)| *p != page)
        {
            let slot: Slot<bool> = Arc::new(Mutex::new(None));
            let (out, tool, url, ctx2) = (slot.clone(), t.clone(), page.clone(), ctx.clone());
            std::thread::spawn(move || {
                let res = mdm_tools::gallery::handles(&tool, &url).map_err(|e| e.to_string());
                *out.lock().unwrap() = Some(res);
                ctx2.request_repaint();
            });
            self.check = Some(slot);
            self.error = None;
        }
        let readable = self
            .checked
            .as_ref()
            .is_some_and(|(p, ok)| *p == page && *ok);
        let ready = readable && self.install.is_none() && self.check.is_none();
        let modal = self.phone_limit.is_some() || self.helpers.is_some();
        let busy = self.install.is_some() || self.check.is_some();
        let out = kit::page(
            ctx,
            id,
            crate::i18n::t("Download a gallery"),
            busy,
            modal,
            |ui| self.phone_body(ui, id, rt, &tool, &page),
            kit::footer_pair_h(ctx, id.with("buttons")),
            |ui, foot| {
                kit::footer_pair(
                    ui,
                    foot,
                    id.with("buttons"),
                    crate::i18n::t("Later"),
                    ready,
                    crate::i18n::t("Download now"),
                    kit::Style::Go,
                    ready,
                )
            },
        );
        if let Some(d) = &mut self.phone_limit {
            let o = kit::dialog(ctx, id.with("limit"), d);
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.phone_limit = None;
            } else {
                match o {
                    DialogOut::Open => {}
                    DialogOut::Text(t) => {
                        self.limit = t.chars().filter(char::is_ascii_digit).collect();
                        self.phone_limit = None;
                    }
                    _ => self.phone_limit = None,
                }
            }
        }
        let (later, now) = out.footer;
        if ready && (now || later) {
            kit::haptic();
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        if out.back {
            return Outcome::Closed;
        }
        Outcome::Open
    }

    fn phone_body(
        &mut self,
        ui: &mut Ui,
        id: egui::Id,
        rt: &tokio::runtime::Handle,
        tool: &Option<mdm_tools::Installed>,
        page: &str,
    ) {
        let t = kit::tones();
        ui.add_space(8.0);
        kit::field(
            ui,
            id.with("page"),
            crate::i18n::t("Page address"),
            &mut self.page,
            Keyboard::Url,
            false,
            "https://",
            None,
        );
        // What gallery-dl says, or that it is missing or installing.
        let can_install = mdm_tools::gallery::asset().is_some() && !mdm_tools::helpers_frozen();
        if self.install.is_some() {
            let msg = crate::i18n::t("Downloading and verifying gallery-dl...");
            let _ = kit::row(
                ui,
                id.with("installing"),
                &Row::new(msg).trailing(Trailing::Busy),
            );
        } else if self.tool.is_none() {
            // The helpers are being looked for (helperstatus.rs): not said to be missing yet.
            let _ = kit::row(
                ui,
                id.with("checking"),
                &Row::new(crate::i18n::t("Checking helpers...")).trailing(Trailing::Busy),
            );
        } else if tool.is_none() {
            let msg = if can_install {
                crate::i18n::t(
                    "Galleries use gallery-dl (about 23 MB, checked against its signature).",
                )
            } else if cfg!(target_os = "android") {
                // i18n: the phone's Download a gallery: gallery-dl has no copy for Android that MDM can install
                crate::i18n::t(
                    "Galleries need gallery-dl, which MDM can't install on a phone yet. Add the pictures as files instead (Add link).",
                )
            } else {
                crate::i18n::t(
                    "Galleries use gallery-dl: install it with your system's packages (Homebrew, pip), then choose it in Helpers.",
                )
            };
            kit::paragraph(
                ui,
                msg,
                Type::BodyMedium.font(),
                t.on_surface_variant,
                8.0,
                0.0,
            );
            if can_install
                && kit::wide_button(
                    ui,
                    id.with("install"),
                    crate::i18n::t("Install gallery-dl"),
                    kit::Style::Tonal,
                    true,
                    false,
                )
                .clicked()
                && let Some(dir) = mdm_tools::tools_dir()
            {
                let slot: Slot<mdm_tools::Installed> = Arc::new(Mutex::new(None));
                let (out, ctx) = (slot.clone(), ui.ctx().clone());
                let net = crate::settings::own_net();
                rt.spawn(async move {
                    let res = mdm_tools::gallery::install_latest(&dir, &net, None).await;
                    *out.lock().unwrap() =
                        Some(res.map_err(|e| crate::errors::tools_and_advice(&e, "gallery-dl")));
                    ctx.request_repaint();
                });
                self.install = Some(slot);
                self.error = None;
            }
        } else if self.check.is_some() {
            let msg = crate::i18n::t("Checking the address with gallery-dl...");
            let _ = kit::row(
                ui,
                id.with("checking"),
                &Row::new(msg).trailing(Trailing::Busy),
            );
        } else if let Some((_, ok)) = self.checked.as_ref().filter(|(p, _)| p == page) {
            let (msg, color) = if *ok {
                (
                    crate::i18n::t("gallery-dl can download this gallery's files."),
                    t.on_surface_variant,
                )
            } else {
                (
                    crate::i18n::t(
                        "gallery-dl can't read this address. Add it as a file instead (Add URL).",
                    ),
                    t.error,
                )
            };
            kit::paragraph(ui, msg, Type::BodyMedium.font(), color, 8.0, 0.0);
        }
        if let Some(e) = &self.error {
            kit::paragraph(ui, e, Type::BodyMedium.font(), t.error, 8.0, 0.0);
        }
        kit::section_header(ui, crate::i18n::t("Save to"));
        let folder = kit::shown_folder(&self.folder);
        let row = Row::new(crate::i18n::t("Folder"))
            .summary(&folder)
            .icon(Ico::Folder)
            .trailing(Trailing::Chevron);
        if kit::row(ui, id.with("folder"), &row).clicked() {
            let from = self.folder.clone();
            winui::start_pick(ui.ctx(), "gallery-folder", move || {
                rfd::FileDialog::new().set_directory(from).pick_folder()
            });
        }
        let limit = if self.limit.trim().is_empty() {
            // i18n: the phone's Download a gallery: no limit on how many files
            crate::i18n::t("All of them").to_owned()
        } else {
            crate::i18n::integer(self.limit.trim().parse().unwrap_or(0))
        };
        let row = Row::new(crate::i18n::t("Files at most"))
            .summary(crate::i18n::t("On most sites the newest come first."))
            .trailing(Trailing::Value(&limit));
        if kit::row(ui, id.with("limit"), &row).clicked() {
            let mut d = Dialog::text(
                crate::i18n::t("Files at most"),
                crate::i18n::t("Files at most"),
                &self.limit,
                true,
                None,
            );
            d.set_error(None);
            self.phone_limit = Some(d);
        }
        kit::section_header(ui, crate::i18n::t("Video tools"));
        if mdm_tools::helpers_frozen() {
            let line = match tool {
                Some(g) => crate::i18n::fmt(
                    // i18n: the phone's Download a gallery (Google Play edition): which gallery-dl it uses; {version} its version
                    crate::i18n::t("gallery-dl {version}, built into the app"),
                    &[("version", &crate::i18n::ltr(&g.version))],
                ),
                None => String::new(),
            };
            let row = Row::new(crate::i18n::t("Video tools"))
                .summary(&line)
                .icon(Ico::Info);
            let _ = kit::row(ui, id.with("tools-info"), &row);
        } else {
            let version = tool
                .as_ref()
                .map(|g| format!("gallery-dl {}", g.version))
                .unwrap_or_default();
            let row = Row::new(crate::i18n::t("Helpers"))
                .summary(&version)
                .icon(Ico::Gear)
                .trailing(Trailing::Chevron);
            if kit::row(ui, id.with("helpers"), &row).clicked() && self.helpers.is_none() {
                self.helpers = Some(crate::helpers::Programs::new());
            }
        }
    }
}
