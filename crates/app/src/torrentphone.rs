//! Add torrent (a .torrent file or a magnet link) on a phone, a child of torrentdlg.rs whose
//! state it draws, built from phonekit's parts: the torrent's address (a magnet, a .torrent's
//! address or a file opened with Android's picker) with Look up / Stop; while a magnet's file
//! list comes from peers, how long it has taken; then the torrent (its name, files, size), Choose
//! files (what is chosen; it opens the files as a folder tree on a page of their own,
//! phonefiletree.rs), Save to (Android's folder picker), "Create a folder for this torrent", its
//! name (Rename), where its files go and Download in order. Download Now and Later stay at the
//! bottom; Back closes the dialog or the files' page over it first, then the page.

use super::*;
use crate::app::phone::Ico;
use crate::phonekit::{self as kit, Dialog, DialogOut, Keyboard, Row, Trailing, Type};

#[derive(Default)]
pub(super) struct PhoneUi {
    /// Rename's dialog.
    rename: Option<Dialog>,
    /// The files as a folder tree, made when first opened (again after a new look-up or a
    /// rename), and whether their page is open.
    pub(super) tree: Option<crate::phonefiletree::FileTree>,
    files_open: bool,
}

impl TorrentDialog {
    /// The page (`show` draws it in place of the window on a phone).
    pub(super) fn phone_page(
        &mut self,
        ctx: &egui::Context,
        rt: &tokio::runtime::Handle,
        allow_subfolder_choice: bool,
    ) -> Outcome<()> {
        crate::crash::window("add-torrent");
        let id = egui::Id::unique("torrent-phone-page");
        let busy = self.lookup.is_some();
        if let Some(f) = winui::picked(ctx, "torrent-file") {
            self.source = f.display().to_string();
            self.look_up(rt, ctx);
        }
        if let Some(d) = winui::picked(ctx, "torrent-folder") {
            self.folder = d.display().to_string();
            self.folder_edited = true;
        }
        let (count, _) = self.selection();
        let ready = self.meta.is_some()
            && count > 0
            && !self.folder.trim().is_empty()
            && !busy
            && (!self.can_rename() || self.rename.candidate_error().is_none());
        let modal = self.phone.rename.is_some() || self.phone.files_open;
        // In the list already with new trackers (#2738): Cancel and Add trackers.
        let offers = self.offers_trackers();
        let (left, left_on, right) = if offers {
            (
                crate::i18n::t("Cancel"),
                true,
                crate::i18n::t("Add trackers"),
            )
        } else {
            (
                crate::i18n::t("Later"),
                ready,
                crate::i18n::t("Download now"),
            )
        };
        let out = kit::page(
            ctx,
            id,
            crate::i18n::t("Add torrent"),
            busy,
            modal,
            |ui| self.phone_body(ui, id, rt, allow_subfolder_choice),
            kit::footer_pair_h(ctx, id.with("buttons")),
            |ui, foot| {
                kit::footer_pair(
                    ui,
                    foot,
                    id.with("buttons"),
                    left,
                    left_on,
                    right,
                    kit::Style::Go,
                    ready || offers,
                )
            },
        );
        self.phone_rename(ctx);
        self.phone_files(ctx, id);
        if busy {
            // The seconds it has taken go on.
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        let (later, now) = out.footer;
        if offers {
            if now {
                kit::haptic();
                self.give_duplicate_trackers();
            }
            if now || later || out.back {
                return Outcome::Closed;
            }
            return Outcome::Open;
        }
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
        allow_subfolder_choice: bool,
    ) {
        let t = kit::tones();
        let busy = self.lookup.is_some();
        ui.add_space(8.0);
        // A .torrent opened with Android's picker is a copy in the app's cache: its name shows,
        // not that path (#2481). An address or a magnet is typed in the field.
        let submitted = match opened_file_name(&self.source) {
            Some(name) => {
                let name = crate::i18n::isolate(&name);
                // i18n: the phone's Add torrent: under the name of the .torrent file opened with Android's picker
                let r = Row::new(&name)
                    .summary(crate::i18n::t("Torrent file"))
                    .icon(Ico::File);
                let _ = kit::row(ui, id.with("source-file"), &r);
                false
            }
            None => {
                kit::field(
                    ui,
                    id.with("source"),
                    crate::i18n::t("Torrent"),
                    &mut self.source,
                    Keyboard::Url,
                    false,
                    "magnet:?xt=urn:btih:…",
                    None,
                )
                .submitted
            }
        };
        let can_look = !busy && !self.source.trim().is_empty();
        let look = kit::wide_button(
            ui,
            id.with("look"),
            if busy {
                crate::i18n::t("Stop")
            } else {
                crate::i18n::t("Look up")
            },
            if busy {
                kit::Style::Outlined
            } else {
                kit::Style::Tonal
            },
            can_look || busy,
            false,
        )
        .clicked()
            || (submitted && can_look);
        if look && busy {
            if let Some(task) = self.lookup_task.take() {
                task.abort();
            }
            self.lookup = None;
            self.started = None;
        } else if look && can_look {
            kit::haptic();
            self.look_up(rt, ui.ctx());
        }
        if !busy
            && kit::wide_button(
                ui,
                id.with("open"),
                crate::i18n::t("Open torrent file"),
                kit::Style::Text,
                true,
                false,
            )
            .clicked()
        {
            let kind = crate::i18n::t("Torrent files").to_owned();
            let title = crate::i18n::t("Open torrent file").to_owned();
            winui::start_pick(ui.ctx(), "torrent-file", move || {
                crate::winui::file_dialog(&title)
                    .add_filter(kind, &["torrent"])
                    .pick_file()
            });
        }

        // What is going on: looking up (the seconds), the torrent, or what went wrong.
        let rename_err = if self.can_rename() {
            self.rename.candidate_error()
        } else {
            None
        };
        if busy {
            let secs = self.started.map_or(0, |s| s.elapsed().as_secs());
            let msg = if self.from_magnet {
                crate::i18n::fmt(
                    crate::i18n::t("Getting the file list from peers...  {n} s"),
                    &[("n", &crate::i18n::integer(secs))],
                )
            } else {
                crate::i18n::t("Reading the torrent...").to_owned()
            };
            let _ = kit::row(
                ui,
                id.with("busy"),
                &Row::new(&msg).trailing(Trailing::Busy),
            );
        }
        if let Some(e) = self.error.clone().or(rename_err) {
            // New trackers for the torrent in the list (#2738): a question, not a failure.
            let ink = if self.offers_trackers() {
                t.on_surface
            } else {
                t.error
            };
            kit::paragraph(ui, &e, Type::BodyMedium.font(), ink, 8.0, 4.0);
        }
        let Some(m) = self.meta.clone() else {
            return;
        };
        let shown = m.files.iter().filter(|f| !f.padding).count();
        let summary = format!(
            "{} · {}",
            crate::i18n::tn(shown as u64, "{n} file", "{n} files"),
            crate::dialogs::dialog_size(m.total())
        );
        let name = crate::i18n::isolate(&m.name);
        let row =
            Row::new(&name)
                .summary(&summary)
                .icon(if shown > 1 { Ico::Folder } else { Ico::File });
        let _ = kit::row(ui, id.with("torrent"), &row);

        // Its files: what is chosen, and a page with them as a folder tree.
        if shown > 1 {
            kit::section_header(ui, crate::i18n::t("Files"));
            let tree = self.phone_tree();
            let chosen = crate::phonefiletree::chosen_text(tree);
            // i18n: the phone's Add torrent: the row that opens the torrent's files, to choose which to download
            let row = Row::new(crate::i18n::t("Choose files"))
                .summary(&chosen)
                .icon(Ico::Folder)
                .trailing(Trailing::Chevron)
                .enabled(!busy);
            if kit::row(ui, id.with("files"), &row).clicked() && !busy {
                self.phone.files_open = true;
            }
            // Excluded names (#2696): the file names that start unticked, for every torrent.
            let names = if self.excluded.is_empty() {
                crate::i18n::t("None").to_owned()
            } else {
                crate::i18n::ltr(&self.excluded.join("  "))
            };
            let row = Row::new(crate::i18n::t("Excluded file names"))
                .summary(&names)
                .icon(Ico::Shield)
                .trailing(Trailing::Chevron)
                .enabled(!busy);
            if kit::row(ui, id.with("excluded"), &row).clicked() && !busy {
                self.open_excluded();
            }
        }

        // Where it goes.
        kit::section_header(ui, crate::i18n::t("Save to"));
        let folder = kit::shown_folder(&self.folder);
        let row = Row::new(crate::i18n::t("Folder"))
            .summary(&folder)
            .icon(Ico::Folder)
            .trailing(Trailing::Chevron)
            .enabled(!busy);
        if kit::row(ui, id.with("folder"), &row).clicked() {
            let from = self.folder.clone();
            winui::start_pick(ui.ctx(), "torrent-folder", move || {
                rfd::FileDialog::new().set_directory(from).pick_folder()
            });
        }
        let can_sub = self.rename.is_dir && !busy && allow_subfolder_choice;
        let why = (!allow_subfolder_choice)
            .then(|| crate::i18n::t("This option is available for direct BitTorrent downloads"));
        let row = Row::new(crate::i18n::t("Create a folder for this torrent"))
            .summary(why.unwrap_or_default())
            .trailing(Trailing::Switch(
                self.create_subfolder && self.rename.is_dir,
            ))
            .enabled(can_sub);
        if kit::row(ui, id.with("subfolder"), &row).clicked() && can_sub {
            kit::haptic();
            self.create_subfolder = !self.create_subfolder;
            self.layout_changed();
        }
        if self.can_rename() {
            let current = if self.rename.is_dir || self.rename.ext.is_empty() {
                self.rename.stem.clone()
            } else {
                format!("{}.{}", self.rename.stem, self.rename.ext)
            };
            let label = crate::torrent_rename::TorrentRenamePlugin::label();
            let label = label.trim_end_matches([':', '：']);
            let shown = crate::i18n::isolate(&current);
            let row = Row::new(label)
                .summary(&shown)
                .icon(Ico::Pencil)
                .trailing(Trailing::Chevron)
                .enabled(!busy);
            if kit::row(ui, id.with("rename"), &row).clicked() {
                self.phone.rename = Some(Dialog::text(label, label, &current, false, None));
            }
        }
        let goes = crate::torrents::dest_for(
            &m,
            &crate::dialogs::resolve_path(&self.folder),
            None,
            self.create_subfolder,
        );
        let s = crate::i18n::fmt(
            crate::i18n::t("Files go to: {folder}"),
            &[("folder", &crate::i18n::ltr(&goes.display().to_string()))],
        );
        kit::paragraph(
            ui,
            &s,
            Type::BodyMedium.font(),
            t.on_surface_variant,
            4.0,
            4.0,
        );
        let row = Row::new(crate::i18n::t("Download in order"))
            // i18n: the phone's Add torrent: what "Download in order" does
            .summary(crate::i18n::t(
                "Its files from their start, to watch a video while it downloads",
            ))
            .trailing(Trailing::Switch(self.in_order));
        if kit::row(ui, id.with("order"), &row).clicked() {
            kit::haptic();
            self.in_order = !self.in_order;
        }
    }

    /// Rename's dialog: the name typed (a file's with its extension), checked as the window's
    /// boxes are (an unsafe name says why and keeps it open).
    fn phone_rename(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.phone.rename else {
            return;
        };
        let out = kit::dialog(ctx, egui::Id::unique("torrent-phone-rename"), d);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.phone.rename = None;
            return;
        }
        match out {
            DialogOut::Open => {}
            DialogOut::Text(text) => {
                let text = text.trim().to_owned();
                let (before_stem, before_ext) = (self.rename.stem.clone(), self.rename.ext.clone());
                if self.rename.is_dir {
                    self.rename.stem = text;
                } else {
                    let (stem, ext) = crate::torrent_rename::split_file_name(&text);
                    self.rename.stem = stem;
                    self.rename.ext = ext;
                }
                if let Some(e) = self.rename.candidate_error() {
                    self.rename.stem = before_stem;
                    self.rename.ext = before_ext;
                    if let Some(d) = &mut self.phone.rename {
                        d.set_error(Some(e));
                    }
                    return;
                }
                if let Some(m) = self.meta.as_mut() {
                    self.rename.apply_to_meta(m);
                    self.phone.tree = None;
                }
                self.rebuild_files();
                self.phone.rename = None;
            }
            _ => self.phone.rename = None,
        }
    }
}

impl TorrentDialog {
    /// The files' tree, made from the torrent and what is chosen when first needed.
    fn phone_tree(&mut self) -> &mut crate::phonefiletree::FileTree {
        let (meta, chosen, levels) = (&self.meta, &self.chosen, &self.levels);
        self.phone.tree.get_or_insert_with(|| {
            let files = meta
                .as_ref()
                .map(|m| m.files.as_slice())
                .unwrap_or_default();
            crate::phonefiletree::FileTree::new(
                files
                    .iter()
                    .enumerate()
                    .map(|(i, f)| crate::phonefiletree::Entry {
                        index: i,
                        path: f.path.to_string_lossy().into_owned(),
                        size: f.size,
                        chosen: chosen.get(i).copied().unwrap_or(false),
                        level: levels.get(i).copied().unwrap_or(0),
                        padding: f.padding,
                    }),
                false,
            )
        })
    }

    /// The files' page over the sheet, while open: a change is the sheet's choice at once.
    fn phone_files(&mut self, ctx: &egui::Context, id: egui::Id) {
        if !self.phone.files_open || self.meta.is_none() {
            self.phone.files_open = false;
            return;
        }
        self.phone_tree();
        let Some(tree) = self.phone.tree.as_mut() else {
            return;
        };
        let back = {
            let summary = |i: usize, _: bool| {
                let size = self
                    .meta
                    .as_ref()
                    .and_then(|m| m.files.get(i))
                    .map_or(0, |f| f.size);
                crate::i18n::ltr(&crate::dialogs::dialog_size(size))
            };
            crate::phonefiletree::page(ctx, id.with("files-page"), tree, &summary)
        };
        if tree.take_changed() {
            for (i, c) in self.chosen.iter_mut().enumerate() {
                *c = tree.is_chosen(i);
            }
        }
        if tree.take_priorities_changed() {
            self.levels = tree.priorities();
        }
        if back {
            self.phone.files_open = false;
        }
    }
}

/// The name of the file `source` is when it is a file's path (a .torrent opened with Android's
/// picker, copied into the app's cache), not an address or a magnet link.
fn opened_file_name(source: &str) -> Option<String> {
    let source = source.trim();
    if source.contains("://") || source.starts_with("magnet:") {
        return None;
    }
    let path = std::path::Path::new(source);
    if !path.is_absolute() {
        return None;
    }
    path.file_name().map(|n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod opened_file_tests {
    use super::*;

    /// #2481: a picked .torrent shows by its name, never the app's cache path; an address or a
    /// magnet stays in the field.
    #[test]
    fn a_picked_torrent_shows_by_its_name() {
        let picked = std::env::temp_dir().join("picked").join("Some set.torrent");
        assert_eq!(
            opened_file_name(&picked.display().to_string()).as_deref(),
            Some("Some set.torrent")
        );
        assert_eq!(opened_file_name("https://site.example/a.torrent"), None);
        assert_eq!(opened_file_name("magnet:?xt=urn:btih:abc"), None);
        assert_eq!(opened_file_name("a.torrent"), None);
        assert_eq!(opened_file_name(""), None);
    }
}
