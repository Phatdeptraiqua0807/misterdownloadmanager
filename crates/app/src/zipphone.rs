//! Zip preview on a phone (a child of zippreview.rs, whose state it draws), built from
//! phonekit's parts: while the ZIP's table is read, its skeleton; then what it holds, Select
//! all, and a switch row for each file (its path wrapped, its size and date under it), two
//! hundred at a time (a ZIP may hold 100 000); what can't be taken out alone is counted under
//! them. OK (the files ticked) stays at the bottom with Cancel; Back is Cancel.

use super::*;
use crate::phonekit::{self as kit, Row, Trailing, Type};

/// Rows drawn at a time, more on "Show more".
const STEP: usize = 200;

impl ZipPreview {
    pub(super) fn phone_page(&mut self, ctx: &egui::Context) -> Outcome<()> {
        crate::crash::window(&self.id);
        let id = egui::Id::unique(("zip-phone-page", self.id.as_str()));
        let ok = matches!(&self.rows, Some(Ok(rows)) if rows.ticks.iter().any(|t| *t));
        let reading = self.rows.is_none();
        let out = kit::page(
            ctx,
            id,
            crate::i18n::t("Zip preview"),
            reading,
            false,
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
                    ok,
                )
            },
        );
        let (cancel, done) = out.footer;
        if ok && done {
            kit::haptic();
            return Outcome::Done(());
        }
        if cancel || out.back {
            return Outcome::Closed;
        }
        Outcome::Open
    }

    fn phone_body(&mut self, ui: &mut egui::Ui, id: egui::Id) {
        let t = kit::tones();
        let shown = self.phone_shown.max(STEP);
        match &mut self.rows {
            None => {
                kit::paragraph(
                    ui,
                    crate::i18n::t("Reading the ZIP's list of files..."),
                    Type::BodyMedium.font(),
                    t.on_surface_variant,
                    12.0,
                    4.0,
                );
                for _ in 0..6 {
                    kit::skeleton_row(ui, false);
                }
            }
            Some(Err(why)) => {
                kit::paragraph(ui, why, Type::BodyMedium.font(), t.error, 12.0, 4.0);
            }
            Some(Ok(rows)) => {
                kit::paragraph(
                    ui,
                    &rows.heading,
                    Type::BodyMedium.font(),
                    t.on_surface_variant,
                    12.0,
                    4.0,
                );
                let (n, size) = rows
                    .ticks
                    .iter()
                    .zip(&rows.sizes)
                    .filter(|(t, _)| **t)
                    .fold((0u64, 0u64), |(n, s), (_, z)| (n + 1, s + z));
                let picked = crate::i18n::fmt(
                    crate::i18n::t("Ticked: {files}, {size}"),
                    &[
                        ("files", &crate::i18n::tn(n, "{n} file", "{n} files")),
                        ("size", &crate::model::size(size)),
                    ],
                );
                let all = !rows.ticks.is_empty() && rows.ticks.iter().all(|t| *t);
                let row = Row::new(crate::i18n::t("Select all"))
                    .summary(&picked)
                    .trailing(Trailing::Switch(all))
                    .enabled(!rows.ticks.is_empty());
                if kit::row(ui, id.with("all"), &row).clicked() {
                    kit::haptic();
                    rows.ticks.iter_mut().for_each(|t| *t = !all);
                }
                kit::divider(ui, 0.0);
                let mut flip = None;
                for (i, name) in rows.names.iter().enumerate().take(shown) {
                    let cells = &rows.cells[i];
                    let detail = cells
                        .iter()
                        .skip(2)
                        .filter(|c| !c.is_empty())
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let title = crate::i18n::isolate(name);
                    let row = Row::new(&title)
                        .summary(&detail)
                        .trailing(Trailing::Switch(rows.ticks[i]));
                    if kit::row(ui, id.with(("file", i)), &row).clicked() {
                        flip = Some(i);
                    }
                }
                if let Some(i) = flip {
                    kit::haptic();
                    rows.ticks[i] = !rows.ticks[i];
                }
                let more = rows.names.len().saturating_sub(shown);
                if more > 0
                    && kit::wide_button(
                        ui,
                        id.with("more"),
                        &crate::i18n::fmt(
                            // i18n: the phone's Zip preview: shows the next files of the list; {n} how many are still hidden
                            crate::i18n::t("Show more ({n})"),
                            &[("n", &crate::i18n::integer(more as u64))],
                        ),
                        kit::Style::Text,
                        true,
                        false,
                    )
                    .clicked()
                {
                    self.phone_shown = shown + STEP;
                }
                if let Some(Ok(rows)) = &self.rows
                    && rows.refused + rows.left_out > 0
                {
                    let note = crate::i18n::fmt(
                        crate::i18n::t(
                            "{n} more can't be taken out on their own (encrypted, packed another way, or links)",
                        ),
                        &[(
                            "n",
                            &crate::i18n::integer((rows.refused + rows.left_out) as u64),
                        )],
                    );
                    kit::paragraph(
                        ui,
                        &note,
                        Type::BodyMedium.font(),
                        t.on_surface_variant,
                        8.0,
                        0.0,
                    );
                }
            }
        }
    }
}
