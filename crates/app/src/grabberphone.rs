//! Link grabber on a phone (a child of grabber.rs, whose state it draws), built from phonekit's
//! parts: where the links came from; Hide web pages and Hide images located on this web page;
//! Select all with how many are; then each package: its switch (all its links, how many and
//! their size), its settings in a sheet (Save to with Android's folder picker, the archives'
//! password, Extract when done, Delete archives after extracting), and its links, each a switch
//! row with its name, size and what looking it up found (three hundred at a time). Start and
//! Add to queue stay at the bottom; Back closes the sheet first, then the page.

use super::*;
use crate::app::phone::Ico;
use crate::phonekit::{self as kit, Keyboard, Trailing, Type};

/// Links drawn at a time, more on "Show more".
const STEP: usize = 300;

#[derive(Default)]
pub(super) struct PhoneUi {
    /// The package whose settings' sheet is open.
    settings: Option<usize>,
    /// Links drawn (more on "Show more").
    shown: usize,
    /// The address box: a page whose links are taken, or links typed (the desktop's Ctrl+V).
    address: String,
    /// Paste's read of the clipboard, until its answer comes.
    clip: crate::clipboard::Prefill,
}

impl Grabber {
    pub(super) fn phone_page(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        crate::crash::window("grabber");
        let id = egui::Id::unique("grabber-phone-page");
        if let Some(d) = winui::picked(ctx, "grabber-folder")
            && let Some(k) = self.phone.settings
            && let Some(pk) = self.packages.get_mut(k)
        {
            pk.folder = d.display().to_string();
            pk.folder_set = true;
        }
        let ticked = self.links.iter().filter(|l| l.on && self.shows(l)).count();
        let any = ticked > 0;
        let checking = self.links.iter().any(|l| l.state == LinkState::Checking);
        let modal = self.phone.settings.is_some();
        let out = kit::page(
            ctx,
            id,
            crate::i18n::t("Link grabber"),
            checking,
            modal,
            |ui| self.phone_body(ui, id),
            kit::footer_pair_h(ctx, id.with("buttons")),
            |ui, foot| {
                kit::footer_pair(
                    ui,
                    foot,
                    id.with("buttons"),
                    crate::i18n::t("Add to queue"),
                    any,
                    crate::i18n::t("Start"),
                    kit::Style::Go,
                    any,
                )
            },
        );
        self.phone_settings(ctx);
        let (later, start) = out.footer;
        if any && start {
            kit::haptic();
            return Outcome::Done(true);
        }
        if any && later {
            kit::haptic();
            return Outcome::Done(false);
        }
        if out.back {
            return Outcome::Closed;
        }
        Outcome::Open
    }

    fn phone_body(&mut self, ui: &mut Ui, id: egui::Id) {
        let t = kit::tones();
        // Links come in as the desktop's Ctrl+V brings them: a page's address (read for its
        // links once it is found to be a page, #705), links typed, or the clipboard's.
        if let Some(text) = self.phone.clip.take() {
            let found = crate::transfer::import(&text);
            self.add(found, crate::i18n::t("Pasted").to_owned(), |_| false);
        }
        ui.add_space(8.0);
        let out = kit::field(
            ui,
            id.with("address"),
            // i18n: the phone's Link grabber: the box for a page's address (its links are taken) or links
            crate::i18n::t("Page or link address"),
            &mut self.phone.address,
            Keyboard::Url,
            false,
            "https://",
            None,
        );
        let typed = crate::transfer::import(&self.phone.address);
        let add = kit::wide_button(
            ui,
            id.with("add"),
            // i18n: the phone's Link grabber: takes the page or links typed in the box above
            crate::i18n::t("Take its links"),
            kit::Style::Tonal,
            !typed.is_empty(),
            false,
        )
        .clicked()
            || (out.submitted && !typed.is_empty());
        if add {
            kit::haptic();
            let source = std::mem::take(&mut self.phone.address);
            self.add(typed, source.trim().to_owned(), |_| false);
        }
        if kit::wide_button(
            ui,
            id.with("paste"),
            // i18n: the phone's Link grabber: takes the links copied to the clipboard
            crate::i18n::t("Paste links"),
            kit::Style::Text,
            true,
            false,
        )
        .clicked()
        {
            self.phone.clip = crate::clipboard::Prefill::ask();
            ui.ctx().request_repaint();
        }
        if self.links.is_empty() {
            return;
        }
        let line = crate::i18n::fmt(
            crate::i18n::t("Source: {source}"),
            &[("source", &self.source)],
        );
        kit::paragraph(
            ui,
            &line,
            Type::BodyMedium.font(),
            t.on_surface_variant,
            12.0,
            4.0,
        );
        let row = kit::Row::new(crate::i18n::t("Hide web pages"))
            .trailing(Trailing::Switch(self.hide_pages));
        if kit::row(ui, id.with("hide-pages"), &row).clicked() {
            kit::haptic();
            self.hide_pages = !self.hide_pages;
        }
        let row = kit::Row::new(crate::i18n::t("Hide images located on this web page"))
            .trailing(Trailing::Switch(self.hide_images));
        if kit::row(ui, id.with("hide-images"), &row).clicked() {
            kit::haptic();
            self.hide_images = !self.hide_images;
        }
        let (ticked, shown) = self
            .links
            .iter()
            .filter(|l| self.shows(l))
            .fold((0, 0), |(on, n), l| (on + usize::from(l.on), n + 1));
        let count = crate::i18n::fmt(
            crate::i18n::t("{n} of {total} selected"),
            &[
                ("n", &crate::i18n::integer(ticked as u64)),
                ("total", &crate::i18n::integer(shown as u64)),
            ],
        );
        let all = shown > 0 && ticked == shown;
        let row = kit::Row::new(crate::i18n::t("Select all"))
            .summary(&count)
            .trailing(Trailing::Switch(all))
            .enabled(shown > 0);
        if kit::row(ui, id.with("all"), &row).clicked() {
            kit::haptic();
            let (pages, images) = (self.hide_pages, self.hide_images);
            for l in &mut self.links {
                l.on = !all && !l.hidden(pages, images);
            }
        }
        // The packages and their links.
        let view = self.view();
        let limit = self.phone.shown.max(STEP);
        let mut drawn = 0;
        let mut tick_pkg = None;
        let mut flip = None;
        let mut settings = None;
        for r in &view.rows {
            match r {
                Row::Pkg(k) => {
                    let k = *k;
                    let p = &self.packages[k];
                    let s = view.packages[k];
                    kit::section_header(ui, &crate::i18n::isolate(&p.name));
                    let size = s.size.map(crate::dialogs::dialog_size);
                    let mut summary = crate::i18n::fmt(
                        crate::i18n::t("{n} of {total} selected"),
                        &[
                            ("n", &crate::i18n::integer(s.on as u64)),
                            ("total", &crate::i18n::integer(s.links as u64)),
                        ],
                    );
                    if let Some(size) = size {
                        summary = format!("{summary} · {size}");
                    }
                    let folder = if p.folder.trim().is_empty() {
                        crate::i18n::t("Each file's category folder").to_owned()
                    } else {
                        p.folder.clone()
                    };
                    // i18n: the phone's Link grabber: a package's row that ticks all its links
                    let row = kit::Row::new(crate::i18n::t("All of this package"))
                        .summary(&summary)
                        .trailing(Trailing::Switch(s.on == s.links && s.links > 0));
                    if kit::row(ui, id.with(("pkg", k)), &row).clicked() {
                        tick_pkg = Some(k);
                    }
                    let folder = crate::i18n::ltr(&folder);
                    let row = kit::Row::new(crate::i18n::t("Package"))
                        .summary(&folder)
                        .icon(Ico::Folder)
                        .trailing(Trailing::Chevron);
                    if kit::row(ui, id.with(("pkg-settings", k)), &row).clicked() {
                        settings = Some(k);
                    }
                }
                Row::Link(i) => {
                    drawn += 1;
                    if drawn > limit {
                        continue;
                    }
                    let l = &self.links[*i];
                    let mut parts = Vec::new();
                    if let Some(size) = l.size {
                        parts.push(crate::dialogs::dialog_size(size));
                    }
                    let state = state_text(&l.state);
                    if !state.is_empty() {
                        parts.push(state);
                    }
                    let name = crate::i18n::isolate(&l.shown_name());
                    let summary = parts.join(" · ");
                    let row = kit::Row::new(&name)
                        .summary(&summary)
                        .trailing(Trailing::Switch(l.on));
                    if kit::row(ui, id.with(("link", *i)), &row).clicked() {
                        flip = Some(*i);
                    }
                }
            }
        }
        if drawn > limit
            && kit::wide_button(
                ui,
                id.with("more"),
                &crate::i18n::fmt(
                    crate::i18n::t("Show more ({n})"),
                    &[("n", &crate::i18n::integer((drawn - limit) as u64))],
                ),
                kit::Style::Text,
                true,
                false,
            )
            .clicked()
        {
            self.phone.shown = limit + STEP;
        }
        if let Some(k) = tick_pkg {
            kit::haptic();
            self.tick_package(k);
        }
        if let Some(i) = flip {
            kit::haptic();
            self.links[i].on = !self.links[i].on;
        }
        if let Some(k) = settings {
            self.current = k;
            self.phone.settings = Some(k);
        }
    }

    /// A package's settings in a sheet: Save to, the archives' password, Extract when done and
    /// Delete archives after extracting.
    fn phone_settings(&mut self, ctx: &egui::Context) {
        let Some(k) = self.phone.settings else {
            return;
        };
        let Some(pk) = self.packages.get_mut(k) else {
            self.phone.settings = None;
            return;
        };
        let id = egui::Id::unique(("grabber-phone-package", k));
        let title = crate::i18n::isolate(&pk.name);
        let mut pick = false;
        let (_, closed) = kit::sheet(ctx, id, Some(&title), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let folder = if pk.folder.trim().is_empty() {
                crate::i18n::t("Each file's category folder").to_owned()
            } else {
                pk.folder.clone()
            };
            let folder = kit::shown_folder(&folder);
            let row = kit::Row::new(crate::i18n::t("Save to"))
                .summary(&folder)
                .icon(Ico::Folder)
                .trailing(Trailing::Chevron);
            if kit::row(ui, id.with("folder"), &row).clicked() {
                pick = true;
            }
            kit::field(
                ui,
                id.with("password"),
                crate::i18n::t("Archive password"),
                &mut pk.password,
                Keyboard::Text,
                true,
                "",
                None,
            );
            let was = pk.extract;
            let row = kit::Row::new(crate::i18n::t("Extract when done"))
                .trailing(Trailing::Switch(pk.extract));
            if kit::row(ui, id.with("extract"), &row).clicked() {
                kit::haptic();
                pk.extract = !pk.extract;
            }
            pk.extract_set |= was != pk.extract;
            let row = kit::Row::new(crate::i18n::t("Delete archives after extracting"))
                .trailing(Trailing::Switch(pk.delete && pk.extract))
                .enabled(pk.extract);
            if kit::row(ui, id.with("delete"), &row).clicked() && pk.extract {
                kit::haptic();
                pk.delete = !pk.delete;
            }
        });
        if pick {
            let from = pk.folder.clone();
            winui::start_pick(ctx, "grabber-folder", move || {
                rfd::FileDialog::new().set_directory(from).pick_folder()
            });
        }
        if closed {
            self.phone.settings = None;
        }
    }
}
