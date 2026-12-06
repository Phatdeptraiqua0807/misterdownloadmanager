//! A download's sheets on the phone that the desktop asks of its own dialogs: Move/Rename (a
//! name and a folder; Android's picker gives only a folder, so the name is typed here).

use super::*;
use crate::app::phone::Ico;
use crate::phonekit::{self as kit, Keyboard, Row, Style, Trailing};

/// Move/Rename on a phone: the downloads it moves, the name typed (one download), the folder.
pub(crate) struct MoveSheet {
    ids: Vec<u64>,
    name: Option<String>,
    dir: PathBuf,
    error: Option<String>,
}

impl MoveSheet {
    pub(crate) fn new(ids: Vec<u64>, name: Option<String>, dir: PathBuf) -> Self {
        MoveSheet {
            ids,
            name,
            dir,
            error: None,
        }
    }
}

/// A file name typed on a phone (Move/Rename, Add a link's Rename): one a folder can hold, or
/// why not.
pub(crate) fn name_ok(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.contains(['/', '\\', '\0']) {
        // i18n: Move/Rename on a phone: a file name typed with a slash in it
        return Err(crate::i18n::t("A file name can't hold / or \\").to_owned());
    }
    // Nothing, dots only, or a control character: no name a folder can hold.
    if !mdm_engine::folder::plain_name(name) {
        // i18n: Move/Rename on a phone: the file name field is empty
        return Err(crate::i18n::t("Type the file's name").to_owned());
    }
    Ok(name.to_owned())
}

impl App {
    /// The phone's Move/Rename sheet while it is open: the name (one download) full width, the
    /// folder as a row that opens Android's folder picker, and Move at its bottom. Back, or a
    /// tap above it, closes it.
    pub(super) fn phone_move_sheet(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.phone_move.take() else {
            return;
        };
        crate::crash::window("phone-move");
        if let Some(dir) = winui::picked(ctx, "phone-move-folder") {
            m.dir = dir;
        }
        let id = egui::Id::unique("phone-move");
        let mut submitted = false;
        let mut pick = false;
        let (_, go, closed) = kit::sheet_with_footer(
            ctx,
            id,
            Some(crate::i18n::t("Move/Rename")),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if let Some(name) = &mut m.name {
                    let out = kit::field(
                        ui,
                        id.with("name"),
                        // i18n: Move/Rename on a phone: the label over the file's new name
                        crate::i18n::t("File name"),
                        name,
                        Keyboard::Text,
                        false,
                        "",
                        m.error.as_deref(),
                    );
                    if out.changed {
                        m.error = None;
                    }
                    submitted = out.submitted;
                }
                let dir = crate::i18n::ltr(&m.dir.display().to_string());
                // i18n: Move/Rename on a phone: the row of the folder the file goes to (a tap picks another)
                let r = Row::new(crate::i18n::t("Folder"))
                    .summary(&dir)
                    .icon(Ico::Folder)
                    .trailing(Trailing::Chevron);
                if kit::row(ui, id.with("folder"), &r).clicked() {
                    pick = true;
                }
            },
            16.0 + 48.0 + 16.0,
            |ui, foot| {
                let b = egui::Rect::from_min_size(
                    pos2(foot.min.x + kit::dp::MARGIN, foot.min.y + 16.0),
                    egui::vec2(foot.width() - 2.0 * kit::dp::MARGIN, 48.0),
                );
                // i18n: verb: move the file to another folder
                kit::button(
                    ui,
                    b,
                    id.with("go"),
                    crate::i18n::t("Move"),
                    Style::Primary,
                    true,
                    false,
                )
                .clicked()
            },
        );
        if closed {
            return;
        }
        if pick {
            let from = m.dir.clone();
            let title = crate::i18n::t("Move/Rename").to_owned();
            winui::start_pick(ctx, "phone-move-folder", move || {
                crate::winui::file_dialog(&title)
                    .set_directory(from)
                    .pick_folder()
            });
        }
        if go || submitted {
            match &m.name {
                Some(name) => match name_ok(name) {
                    Ok(name) => {
                        kit::haptic();
                        if let Some(&id) = m.ids.first() {
                            self.start_move(id, m.dir.join(name));
                            self.dirty = true;
                        }
                        return;
                    }
                    Err(why) => m.error = Some(why),
                },
                None => {
                    kit::haptic();
                    let ids = std::mem::take(&mut m.ids);
                    self.move_many_to(ids, m.dir.clone());
                    return;
                }
            }
        }
        self.phone_move = Some(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_name_is_one_a_folder_can_hold() {
        assert_eq!(name_ok("  a b.zip ").unwrap(), "a b.zip");
        assert!(name_ok("").is_err());
        assert!(name_ok("..").is_err());
        assert!(name_ok("a/b.zip").is_err());
        assert!(name_ok("a\\b.zip").is_err());
        assert!(name_ok("...").is_err());
        assert!(name_ok("a\u{7}b.zip").is_err());
    }
}
