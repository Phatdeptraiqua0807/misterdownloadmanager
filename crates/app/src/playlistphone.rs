//! A playlist's or a channel's videos on the phone's Download video page (videophone.rs),
//! built from phonekit's parts: how far the listing is (or where it stopped and why), Select
//! all and none, Stop listing or Load more, and a switch row for each video.

use super::*;
use crate::phonekit::{self as kit, Row, Trailing, Type};

impl PlaylistView {
    /// What the listing brought since the last frame taken in, and the qualities for all the
    /// videos with the one chosen (its file type and sound-only kept as the window's list does).
    pub fn phone_take(&mut self, ctx: &egui::Context, merge: bool) -> (Vec<String>, usize) {
        self.take(ctx);
        let picks = picks(merge);
        let pick = self.pick.min(picks.len().saturating_sub(1));
        if let Some(p) = picks.get(pick) {
            self.ext = p.ext;
            self.sound = p.sound_only();
        }
        (picks.into_iter().map(|p| p.label).collect(), pick)
    }

    /// The quality `i` chosen for every video.
    pub fn phone_pick(&mut self, i: usize, merge: bool) {
        let picks = picks(merge);
        if let Some(p) = picks.get(i) {
            self.pick = i;
            self.ext = p.ext;
            self.sound = p.sound_only();
        }
    }

    /// The question before adding this many videos, when it is asked (over [`CONFIRM_ABOVE`]).
    pub fn many_question(&self) -> Option<String> {
        (self.chosen > CONFIRM_ABOVE).then(|| {
            crate::i18n::fmt(
                crate::i18n::t("Add {n} downloads to the list? Each video gets its own row."),
                &[("n", &crate::i18n::integer(self.chosen as u64))],
            )
        })
    }

    /// The list's rows, allocated where `ui` lays out next.
    pub fn phone_rows(&mut self, ui: &mut Ui, id: egui::Id) {
        let t = kit::tones();
        let n = self.entries.len();
        let status = self.status_text();
        let _ = kit::row(
            ui,
            id.with("status"),
            &Row::new(&status).trailing(if self.listing.is_some() {
                Trailing::Busy
            } else {
                Trailing::None
            }),
        );
        if let Some(e) = &self.error {
            kit::paragraph(ui, e, Type::BodyMedium.font(), t.error, 0.0, 8.0);
        } else if self.capped {
            let text = crate::i18n::fmt(
                crate::i18n::t("Only the first {n} videos are listed."),
                &[(
                    "n",
                    &crate::i18n::integer(mdm_tools::playlist::MAX_ENTRIES as u64),
                )],
            );
            kit::paragraph(
                ui,
                &text,
                Type::BodyMedium.font(),
                t.on_surface_variant,
                0.0,
                8.0,
            );
        }
        // Select all or none, and Stop listing / Load more / List the rest.
        let chosen = crate::i18n::fmt(
            crate::i18n::t("{n} of {total} chosen"),
            &[
                ("n", &crate::i18n::integer(self.chosen as u64)),
                ("total", &crate::i18n::integer(n as u64)),
            ],
        );
        let all_on = self.chosen > 0
            && self.chosen == self.entries.iter().filter(|e| !e.unavailable).count();
        let row = Row::new(crate::i18n::t("Select all"))
            .summary(&chosen)
            .trailing(Trailing::Switch(all_on))
            .enabled(n > 0);
        if kit::row(ui, id.with("all"), &row).clicked() && n > 0 {
            kit::haptic();
            let all = !all_on;
            self.chosen = 0;
            for (c, e) in self.checked.iter_mut().zip(&self.entries) {
                *c = all && !e.unavailable;
                self.chosen += usize::from(*c);
            }
        }
        if self.listing.is_some() {
            if kit::wide_button(
                ui,
                id.with("stop"),
                crate::i18n::t("Stop listing"),
                kit::Style::Outlined,
                true,
                false,
            )
            .clicked()
                && let Some(l) = self.listing.take()
            {
                l.cancel();
                self.more = self.entries.len() < mdm_tools::playlist::MAX_ENTRIES
                    && (self.paged || self.short());
            }
        } else if self.more {
            let label = if self.paged {
                crate::i18n::t("Load more")
            } else {
                crate::i18n::t("List the rest")
            };
            if kit::wide_button(
                ui,
                id.with("more"),
                label,
                kit::Style::Outlined,
                true,
                false,
            )
            .clicked()
            {
                let next = self.entries.last().map_or(1, |e| e.index + 1);
                self.list_from(next);
            }
        }
        kit::divider(ui, 0.0);
        let mut flip = None;
        for (i, (e, on)) in self.entries.iter().zip(&self.checked).enumerate() {
            let length = e
                .duration
                .filter(|d| d.is_finite() && *d >= 0.0)
                .map(|d| crate::i18n::ltr(&kit::time_text(d as u32)));
            let summary = if e.unavailable {
                // i18n: the phone's Download video page, a playlist's video that can't be downloaded (private, deleted)
                crate::i18n::t("Not available").to_owned()
            } else {
                length.unwrap_or_default()
            };
            let title = format!("{}. {}", e.index, crate::i18n::isolate(&e.title));
            let row = Row::new(&title)
                .summary(&summary)
                .trailing(Trailing::Switch(*on))
                .enabled(!e.unavailable);
            if kit::row(ui, id.with(("video", i)), &row).clicked() && !e.unavailable {
                flip = Some(i);
            }
        }
        if let Some(i) = flip {
            kit::haptic();
            self.checked[i] = !self.checked[i];
            if self.checked[i] {
                self.chosen += 1;
            } else {
                self.chosen -= 1;
            }
        }
    }
}
