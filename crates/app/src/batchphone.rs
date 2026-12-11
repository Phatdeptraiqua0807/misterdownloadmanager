//! Batch download on a phone (a child of batch.rs, whose state it draws), built from phonekit's
//! parts: the address with its asterisk, what the asterisk runs through (numbers or letters,
//! From, To and the wildcard size, each typed in a dialog), a login when the server wants one,
//! the files it makes (first, second, last, how many) and Save to. Add stays at the bottom;
//! Back closes a dialog first, then the page.

use super::*;
use crate::app::phone::Ico;
use crate::phonekit::{self as kit, Dialog, DialogOut, Keyboard, Row, Trailing, Type};

/// What a dialog over the page edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edit {
    Kind,
    From,
    To,
    Size,
    Folder,
}

#[derive(Default)]
pub(super) struct PhoneUi {
    dialog: Option<(Edit, Dialog)>,
}

impl Batch {
    /// The page (`show` draws it in place of the window on a phone): Done once Add is tapped.
    pub(super) fn phone_page(
        &mut self,
        ctx: &egui::Context,
        urls: &[url::Url],
        why: Option<&'static str>,
    ) -> Outcome<()> {
        crate::crash::window("batch");
        if let Some(d) = winui::picked(ctx, "batch-folder") {
            self.folder = d.display().to_string();
        }
        let id = egui::Id::unique("batch-phone-page");
        let valid = !urls.is_empty();
        let modal = self.phone.dialog.is_some();
        let add = if valid {
            crate::i18n::tn(
                urls.len() as u64,
                // i18n: the phone's Batch download: its button that adds the files the pattern makes; {n} how many
                "Add {n} file",
                "Add {n} files",
            )
        } else {
            // i18n: the phone's Batch download: its button while the pattern makes no file
            crate::i18n::t("Add").to_owned()
        };
        let out = kit::page(
            ctx,
            id,
            crate::i18n::t("Batch download"),
            false,
            modal,
            |ui| self.phone_body(ui, id, urls, why),
            kit::footer_pair_h(ctx, id.with("buttons")),
            |ui, foot| {
                kit::footer_pair(
                    ui,
                    foot,
                    id.with("buttons"),
                    crate::i18n::t("Cancel"),
                    true,
                    &add,
                    kit::Style::Go,
                    valid,
                )
            },
        );
        self.phone_dialog(ctx);
        let (cancel, ok) = out.footer;
        if ok && valid {
            kit::haptic();
            return Outcome::Done(());
        }
        if cancel || out.back {
            return Outcome::Closed;
        }
        Outcome::Open
    }

    fn phone_body(
        &mut self,
        ui: &mut Ui,
        id: egui::Id,
        urls: &[url::Url],
        why: Option<&'static str>,
    ) {
        let t = kit::tones();
        kit::paragraph(
            ui,
            // i18n: the phone's Batch download: what it does, over its address
            crate::i18n::t(
                "Add a numbered series of files at once (img001.jpg, img002.jpg… img100.jpg): put an asterisk (*) where the number goes.",
            ),
            Type::BodyMedium.font(),
            t.on_surface_variant,
            12.0,
            4.0,
        );
        let error = (!self.address.trim().is_empty())
            .then_some(why)
            .flatten()
            .map(crate::i18n::t);
        kit::field(
            ui,
            id.with("address"),
            crate::i18n::t("Address"),
            &mut self.address,
            Keyboard::Url,
            false,
            "http://www.example.com/pictures/img*.jpg",
            error,
        );
        // i18n: the phone's Batch download: the heading over what the * in the address becomes
        kit::section_header(ui, crate::i18n::t("What the * becomes"));
        let kinds = [crate::i18n::t("Numbers"), crate::i18n::t("Letters")];
        // i18n: the phone's Batch download: the row choosing what the asterisk runs through (numbers or letters)
        let row = Row::new(crate::i18n::t("Runs through"))
            .summary(kinds[usize::from(self.letters)])
            .trailing(Trailing::Chevron);
        if kit::row(ui, id.with("kind"), &row).clicked() {
            self.phone.dialog = Some((
                Edit::Kind,
                Dialog::choice(
                    crate::i18n::t("What the * becomes"),
                    kinds.iter().map(|s| (*s).to_owned()).collect(),
                    Some(usize::from(self.letters)),
                ),
            ));
        }
        let from = crate::i18n::ltr(&self.from);
        let to = crate::i18n::ltr(&self.to);
        let size = crate::i18n::ltr(&self.size);
        let from_t = crate::i18n::t("From:")
            .trim_end_matches([':', '：'])
            .to_owned();
        let to_t = crate::i18n::t("To:")
            .trim_end_matches([':', '：'])
            .to_owned();
        // i18n: the phone's Batch download: how many digits each number has, zeros in front (001 has 3)
        let size_t = crate::i18n::t("Digits (001 has 3)");
        let mut rows: Vec<(Edit, &str, &str)> = vec![
            (Edit::From, from_t.as_str(), from.as_str()),
            (Edit::To, to_t.as_str(), to.as_str()),
        ];
        if !self.letters {
            rows.push((Edit::Size, size_t, size.as_str()));
        }
        for (edit, title, value) in rows {
            let row = Row::new(title).trailing(Trailing::Value(value));
            if kit::row(ui, id.with(("range", edit as u8)), &row).clicked() {
                let text = match edit {
                    Edit::From => self.from.clone(),
                    Edit::To => self.to.clone(),
                    _ => self.size.clone(),
                };
                let number = !self.letters;
                self.phone.dialog = Some((edit, Dialog::text(title, title, &text, number, None)));
            }
        }
        // A login for the server.
        let row =
            Row::new(crate::i18n::t("Use authorization")).trailing(Trailing::Switch(self.auth));
        if kit::row(ui, id.with("auth"), &row).clicked() {
            kit::haptic();
            self.auth = !self.auth;
        }
        if self.auth {
            kit::field(
                ui,
                id.with("login"),
                crate::i18n::t("Login"),
                &mut self.login,
                Keyboard::Text,
                false,
                "",
                None,
            );
            kit::field(
                ui,
                id.with("password"),
                crate::i18n::t("Password"),
                &mut self.password,
                Keyboard::Text,
                true,
                "",
                None,
            );
        }
        // The files it makes.
        if let (Some(first), Some(last)) = (urls.first(), urls.last()) {
            // i18n: the phone's Batch download: the heading over the files the pattern makes
            kit::section_header(ui, crate::i18n::t("Files"));
            let name = |u: &url::Url| crate::i18n::ltr(u.as_str());
            let first_t = crate::i18n::t("First file:")
                .trim_end_matches([':', '：'])
                .to_owned();
            let second_t = crate::i18n::t("Second file:")
                .trim_end_matches([':', '：'])
                .to_owned();
            let last_t = crate::i18n::t("Last file:")
                .trim_end_matches([':', '：'])
                .to_owned();
            let mut list: Vec<(String, String)> = vec![(first_t, name(first))];
            if let Some(second) = urls.get(1) {
                list.push((second_t, name(second)));
            }
            if urls.len() > 2 {
                list.push((last_t, name(last)));
            }
            for (k, (title, value)) in list.iter().enumerate() {
                let _ = kit::row(ui, id.with(("file", k)), &Row::new(title).summary(value));
            }
            let count = crate::i18n::tn(urls.len() as u64, "{n} file", "{n} files");
            kit::paragraph(
                ui,
                &count,
                Type::BodyMedium.font(),
                t.on_surface_variant,
                4.0,
                4.0,
            );
        }
        kit::section_header(ui, crate::i18n::t("Save to"));
        let folder = if self.folder.trim().is_empty() {
            match &self.one_folder {
                Some(general) => general.clone(),
                None => crate::i18n::t("Each file's category folder").to_owned(),
            }
        } else {
            kit::shown_folder(&self.folder)
        };
        let row = Row::new(crate::i18n::t("Folder"))
            .summary(&folder)
            .icon(Ico::Folder)
            .trailing(Trailing::Chevron);
        if kit::row(ui, id.with("folder"), &row).clicked() {
            let first = match &self.one_folder {
                Some(general) => general.clone(),
                None => crate::i18n::t("Each file's category folder").to_owned(),
            };
            self.phone.dialog = Some((
                Edit::Folder,
                Dialog::choice(
                    crate::i18n::t("Save to"),
                    vec![first, crate::i18n::t("Another folder...").to_owned()],
                    Some(usize::from(!self.folder.trim().is_empty())),
                ),
            ));
        }
    }

    fn phone_dialog(&mut self, ctx: &egui::Context) {
        let Some((edit, d)) = &mut self.phone.dialog else {
            return;
        };
        let edit = *edit;
        let out = kit::dialog(ctx, egui::Id::unique(("batch-phone-dialog", edit as u8)), d);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.phone.dialog = None;
            return;
        }
        match out {
            DialogOut::Open => {}
            DialogOut::Chose(i) if edit == Edit::Folder => {
                self.phone.dialog = None;
                if i == 0 {
                    self.folder.clear();
                } else {
                    // Android's folder picker.
                    let from = self.folder.clone();
                    winui::start_pick(ctx, "batch-folder", move || {
                        rfd::FileDialog::new().set_directory(from).pick_folder()
                    });
                }
            }
            DialogOut::Chose(i) => {
                self.phone.dialog = None;
                let letters = i == 1;
                if letters != self.letters {
                    self.letters = letters;
                    if letters {
                        self.from = "a".into();
                        self.to = "z".into();
                    } else {
                        self.from = "0".into();
                        self.to = "10".into();
                    }
                }
            }
            DialogOut::Text(text) => {
                self.phone_typed(edit, &text);
                self.phone.dialog = None;
            }
            _ => self.phone.dialog = None,
        }
    }

    /// What a text dialog over the page gave, into its field (its own step, so a test can take
    /// the phone's path).
    pub(super) fn phone_typed(&mut self, edit: Edit, text: &str) {
        let text = text.trim().to_owned();
        match edit {
            // #2977: a number typed with its zeros sets Wildcard size, as the desktop's.
            Edit::From => {
                self.keep_zeros(&text);
                self.from = text;
            }
            Edit::To => {
                self.keep_zeros(&text);
                self.to = text;
            }
            Edit::Size => self.size = text,
            Edit::Folder => self.folder = text,
            Edit::Kind => {}
        }
    }
}
