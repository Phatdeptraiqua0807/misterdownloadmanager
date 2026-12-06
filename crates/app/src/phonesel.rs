//! Text selection on the phone (#2556): one behaviour for every text the phone's pages let a
//! person select, the editable fields (phonekit's `outlined`, which every field is drawn with,
//! and `search_bar`) and the read-only values (`info_row`), as Android's own text has it. A long
//! press selects the word under the finger (with a tick), and so does a double tap; two handles
//! drag the selection's ends; a toolbar floats over it: Cut, Copy, Paste and Select all on an
//! editable field, Copy and Select all on a read-only value. A tap elsewhere, Back, or typing
//! ends it.
//!
//! On Android the toolbar is the system's own: the floating action mode MainActivity starts over
//! the app's view (`selectionBar`, android/…/MainActivity.kt), with Android's own labels in the
//! phone's language and the apps that act on a text (Translate, a search, a dictionary: Android's
//! `ACTION_PROCESS_TEXT`); what is tapped in it comes back through `nativeSelection`
//! ([`crate::android::selection_action`]). Where there is no Android (the desktop's look at the
//! phone's layout, `MDM_PHONE`, and the tests) the kit draws the toolbar. Paste reads the
//! clipboard through [`crate::clipboard`], which on Android is the app's Java side.

use std::sync::Arc;

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Galley, Id, Pos2, Rect, Response, Sense, Ui, pos2, vec2};
use unicode_segmentation::UnicodeSegmentation;

use crate::phonekit::{Type, haptic, pressed, tones};

/// What a selection's toolbar does.
#[derive(Clone, Debug, PartialEq, Eq)]
// What only Android's toolbar sends (a text given back, its closing) is built on Android.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub enum Action {
    Cut,
    Copy,
    Paste,
    SelectAll,
    /// An app that acts on text (Android's `ACTION_PROCESS_TEXT`: a translation) gave back a
    /// text for the selection (editable fields only).
    Replace(String),
    /// The system's toolbar went by itself (Android closed it): the selection ends.
    Closed,
}

impl Action {
    /// The name the Android side uses for it (`selectionBar`'s items, `nativeSelection`).
    pub fn name(&self) -> &'static str {
        match self {
            Action::Cut => "cut",
            Action::Copy => "copy",
            Action::Paste => "paste",
            Action::SelectAll => "selectAll",
            Action::Replace(_) => "replace",
            Action::Closed => "closed",
        }
    }

    /// The action Android's side named (`nativeSelection(what, text)`).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn named(what: &str, text: Option<String>) -> Option<Action> {
        Some(match what {
            "cut" => Action::Cut,
            "copy" => Action::Copy,
            "paste" => Action::Paste,
            "selectAll" => Action::SelectAll,
            "replace" => Action::Replace(text?),
            "closed" => Action::Closed,
            _ => return None,
        })
    }

    /// Its label in the kit's toolbar.
    fn label(&self) -> &'static str {
        match self {
            // i18n: the phone's text selection toolbar: take the selected text out to the clipboard
            Action::Cut => crate::i18n::tc("text selection", "Cut"),
            Action::Copy => crate::i18n::t("Copy"),
            Action::Paste => crate::i18n::t("Paste"),
            _ => crate::i18n::t("Select all"),
        }
    }
}

/// A text that can be selected, as it is drawn this frame.
pub struct Selectable<'a> {
    /// Its key (one selection on the screen at a time: a new one ends the one before).
    pub id: Id,
    /// Its text laid out, character for character the text (a read-only value's selection is
    /// painted into it, so it is drawn after), and where it is drawn (its layer's coordinates).
    pub galley: &'a mut Arc<Galley>,
    pub origin: Pos2,
    /// What a long press or a double tap lands on (a field's whole box, a value's row).
    pub touch: &'a Response,
}

/// The selectable text itself.
pub enum Text<'a> {
    /// A read-only value: its selection kept here.
    Value(&'a str),
    /// An editable field's text: its selection is egui's text box's (`edit`, which gets the keys
    /// when it begins), and Cut and Paste change `text`. `lines`: Enter makes a new line in it.
    Field {
        text: &'a mut String,
        edit: Id,
        lines: bool,
    },
}

impl Text<'_> {
    fn str(&self) -> &str {
        match self {
            Text::Value(s) => s,
            Text::Field { text, .. } => text,
        }
    }

    fn editable(&self) -> bool {
        matches!(self, Text::Field { .. })
    }
}

/// The text whose selection shows (the one that began last).
fn owner_key() -> Id {
    Id::unique("phone-selection-owner")
}

/// Back reached the selection ([`take_back`]): it ends at the owner's next draw.
fn back_key() -> Id {
    Id::unique("phone-selection-back")
}

/// Back, when a selection shows: the selection takes it (true), and it ends where its text is
/// drawn. As Escape it reached the sheet or page around the text first, which closed with the
/// selection still on (#2556).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn take_back(ctx: &egui::Context) -> bool {
    let showing = active(ctx);
    if showing {
        ctx.data_mut(|d| d.insert_temp(back_key(), true));
        ctx.request_repaint();
    }
    showing
}

/// A read-only value's selection: its anchor's and its active end's characters.
fn value_key(id: Id) -> Id {
    id.with("phone-selection")
}

/// An editable field's selection is on: the text it had then (typing ends it), and the
/// selection, kept here too (egui's box moves its own caret under a finger held on it).
fn field_key(id: Id) -> Id {
    id.with("phone-selection-field")
}

/// A Paste asked of the clipboard for a field: the read's ask, and the characters it replaces.
fn paste_key(id: Id) -> Id {
    id.with("phone-selection-paste")
}

/// The long press that began a selection: its release is no tap.
fn held_key(id: Id) -> Id {
    id.with("phone-selection-held")
}

/// The handles' and the kit toolbar's places last frame (screen): a tap there is theirs.
fn parts_key(id: Id) -> Id {
    id.with("phone-selection-parts")
}

/// The toolbar the frame asks for (Android's), and the pass that asked.
fn bar_key() -> Id {
    Id::unique("phone-selection-bar")
}

/// The kit toolbar's items and their places (screen), for the tests to tap.
#[cfg_attr(not(test), allow(dead_code))]
fn items_key() -> Id {
    Id::unique("phone-selection-items")
}

/// What the system's toolbar is asked to show: around `rect` (screen points), its `items`
/// (`cut`, `copy`, `paste`, `share=<label>`, `selectAll`), the selected `text` (for the apps
/// that act on text), and whether they may give text back.
#[derive(Clone, Debug, PartialEq)]
pub struct BarAsk {
    pub rect: Rect,
    pub items: Vec<String>,
    pub text: String,
    pub editable: bool,
}

/// Whether a selection shows (Back ends it, before it closes the page).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn active(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Id>(owner_key())).is_some()
}

/// The word (Unicode's word boundaries, as Android's own: `example.com` is one) at character
/// `at` of `text`, as characters; on a space, the word before it. Never empty unless `text` is.
pub fn word_at(text: &str, at: usize) -> (usize, usize) {
    let n = text.chars().count();
    if n == 0 {
        return (0, 0);
    }
    let at = at.min(n - 1);
    let mut start = 0;
    let mut before: Option<(usize, usize)> = None;
    for part in text.split_word_bounds() {
        let len = part.chars().count();
        let span = (start, start + len);
        let blank = part.chars().all(char::is_whitespace);
        if at < span.1 {
            return match (blank, before) {
                (true, Some(b)) => b,
                _ => span,
            };
        }
        if !blank {
            before = Some(span);
        }
        start = span.1;
    }
    (n - 1, n)
}

/// The byte offset of character `c` in `s` (its end past the last).
fn byte_at(s: &str, c: usize) -> usize {
    s.char_indices().nth(c).map_or(s.len(), |(i, _)| i)
}

fn chars(s: &str, lo: usize, hi: usize) -> &str {
    &s[byte_at(s, lo)..byte_at(s, hi)]
}

fn text_hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// The selection, its characters in order, if this text has one on.
fn range(ctx: &egui::Context, id: Id, text: &Text) -> Option<(usize, usize)> {
    let n = text.str().chars().count();
    let (a, b) = match text {
        Text::Value(_) => ctx.data(|d| d.get_temp::<(usize, usize)>(value_key(id)))?,
        Text::Field { .. } => {
            let (_, a, b) = ctx.data(|d| d.get_temp::<(u64, usize, usize)>(field_key(id)))?;
            (a, b)
        }
    };
    Some((a.min(b).min(n), a.max(b).min(n)))
}

/// Select `lo..hi` of this text, which becomes the one selection shown.
fn select(ctx: &egui::Context, id: Id, text: &Text, lo: usize, hi: usize) {
    ctx.data_mut(|d| d.insert_temp(owner_key(), id));
    match text {
        Text::Value(_) => {
            ctx.data_mut(|d| d.insert_temp(value_key(id), (lo, hi)));
        }
        Text::Field { text, edit, .. } => {
            let mut state = TextEditState::load(ctx, *edit).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(lo), CCursor::new(hi))));
            state.store(ctx, *edit);
            ctx.memory_mut(|m| m.request_focus(*edit));
            ctx.data_mut(|d| d.insert_temp(field_key(id), (text_hash(text), lo, hi)));
        }
    }
    ctx.request_repaint();
}

/// The selection ends: a field's caret goes to its end (`collapse`; not when typing replaced it).
fn end(ctx: &egui::Context, id: Id, text: &Text, collapse: bool) {
    let at = range(ctx, id, text).map(|r| r.1);
    ctx.data_mut(|d| {
        d.remove::<(usize, usize)>(value_key(id));
        d.remove::<(u64, usize, usize)>(field_key(id));
        d.remove::<Vec<Rect>>(parts_key(id));
        if d.get_temp::<Id>(owner_key()) == Some(id) {
            d.remove::<Id>(owner_key());
            d.remove::<bool>(back_key());
        }
    });
    if let (Text::Field { edit, .. }, Some(at), true) = (text, at, collapse)
        && let Some(mut state) = TextEditState::load(ctx, *edit)
    {
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(at))));
        state.store(ctx, *edit);
    }
    ctx.request_repaint();
}

/// `with` in place of characters `lo..hi` of a field, its caret after it.
fn replace(
    ctx: &egui::Context,
    text: &mut String,
    edit: Id,
    lines: bool,
    lo: usize,
    hi: usize,
    with: &str,
) {
    let with = if lines {
        with.replace("\r\n", "\n")
    } else {
        // A one-line field takes a pasted text's lines as one.
        with.replace("\r\n", " ").replace(['\n', '\r'], " ")
    };
    let n = text.chars().count();
    let (lo, hi) = (lo.min(n), hi.min(n));
    let (bl, bh) = (byte_at(text, lo), byte_at(text, hi));
    text.replace_range(bl..bh, &with);
    let mut state = TextEditState::load(ctx, edit).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(
            lo + with.chars().count(),
        ))));
    state.store(ctx, edit);
    ctx.request_repaint();
}

/// The text `s`'s selection behaviour for this frame (see the module): its gestures, its
/// handles, its toolbar and what was chosen there. A read-only value's selection is painted into
/// `s.galley` (draw it after this); a field's own text box paints its own. Whether a field's text
/// changed (Cut, Paste, a text given back).
pub fn selectable(ui: &mut Ui, s: Selectable<'_>, mut text: Text<'_>) -> bool {
    let ctx = ui.ctx().clone();
    let id = s.id;
    let to_global = ctx
        .layer_transform_to_global(ui.layer_id())
        .unwrap_or(egui::emath::TSTransform::IDENTITY);
    let mut changed = false;
    // Android's toolbar is asked for at the end of the frame, from what the frame showed.
    if !ctx.data(|d| {
        d.get_temp::<bool>(Id::unique("phone-selection-hooked"))
            .is_some()
    }) {
        ctx.data_mut(|d| d.insert_temp(Id::unique("phone-selection-hooked"), true));
        ctx.on_end_pass(
            "phone text selection",
            Arc::new(|ui: &mut Ui| end_pass(ui.ctx())),
        );
    }

    // A Paste's text, when the clipboard's read answers.
    if let Text::Field {
        text: t,
        edit,
        lines,
    } = &mut text
        && let Some((ask, lo, hi)) =
            ctx.data(|d| d.get_temp::<(crate::clipboard::Ask, usize, usize)>(paste_key(id)))
        && let Some(got) = clipboard_answer(ask)
    {
        ctx.data_mut(|d| d.remove::<(crate::clipboard::Ask, usize, usize)>(paste_key(id)));
        if let Some(got) = got {
            replace(&ctx, t, *edit, *lines, lo, hi, &got);
            changed = true;
        }
    }

    // Another text's selection began, or this field lost the keys or was typed in: it ends.
    let owner = ctx.data(|d| d.get_temp::<Id>(owner_key()));
    let mut on = range(&ctx, id, &text);
    if on.is_some() && owner != Some(id) {
        end(&ctx, id, &text, true);
        on = None;
    }
    if let (Some(_), Text::Field { text: t, edit, .. }) = (on, &text) {
        let typed = ctx
            .data(|d| d.get_temp::<(u64, usize, usize)>(field_key(id)))
            .map(|k| k.0)
            != Some(text_hash(t));
        // A finger on the handles or the kit's toolbar takes the keys from the box (egui gives
        // them up at a press elsewhere): they go back to it.
        let parts = ctx
            .data(|d| d.get_temp::<Vec<Rect>>(parts_key(id)))
            .unwrap_or_default();
        let on_parts = ui
            .input(|i| i.pointer.press_origin().or(i.pointer.interact_pos()))
            .is_some_and(|p| parts.iter().any(|r| r.contains(p)));
        let focused = ctx.memory(|m| m.has_focus(*edit));
        if !typed && !focused && on_parts {
            ctx.memory_mut(|m| m.request_focus(*edit));
        } else if typed || !focused {
            end(&ctx, id, &text, false);
            on = None;
        }
    }

    // The screenshots' selection, off-screen only (`/show select-text:<part>[@<from>-<to>]`):
    // a window there gets no real touch.
    if let Some((lo, hi)) = crate::winui::take_select_for_shot(text.str()) {
        select(&ctx, id, &text, lo, hi);
        on = Some((lo, hi));
    }

    // A long press, or a double tap: the word under the finger.
    let long = crate::app::phone::held_long(ui, s.touch);
    let held = ctx.data(|d| d.get_temp::<bool>(held_key(id)).is_some());
    let after_hold = held && s.touch.clicked();
    if held && !s.touch.is_pointer_button_down_on() {
        ctx.data_mut(|d| d.remove::<bool>(held_key(id)));
    }
    let at = if long {
        ui.input(|i| i.pointer.press_origin())
            .map(|p| to_global.inverse() * p)
    } else if s.touch.double_clicked() {
        s.touch.interact_pointer_pos()
    } else {
        None
    };
    if let Some(p) = at {
        let c = s.galley.cursor_from_pos(p - s.origin).index.0;
        let (lo, hi) = word_at(text.str(), c);
        select(&ctx, id, &text, lo, hi);
        on = Some((lo, hi));
        if long {
            haptic();
            ctx.data_mut(|d| d.insert_temp(held_key(id), true));
        }
    } else if on.is_some() && s.touch.clicked() && !after_hold {
        // A tap on the text: the selection ends (a field's caret stays where it ended).
        end(&ctx, id, &text, true);
        on = None;
    }

    let Some((lo, hi)) = on else {
        return changed;
    };
    // A field's box shows this selection, whatever its own pointer handling did with it.
    if let Text::Field { edit, .. } = &text
        && let Some(mut state) = TextEditState::load(&ctx, *edit)
    {
        let want = CCursorRange::two(CCursor::new(lo), CCursor::new(hi));
        if state.cursor.char_range() != Some(want) {
            state.cursor.set_char_range(Some(want));
            state.store(&ctx, *edit);
            ctx.request_repaint();
        }
    }

    // A tap anywhere else (not a scroll), or Back: it ends.
    let parts = ctx
        .data(|d| d.get_temp::<Vec<Rect>>(parts_key(id)))
        .unwrap_or_default();
    let touch_r = to_global * s.touch.rect;
    let tapped_away = ui.input(|i| {
        i.pointer.any_click()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !touch_r.contains(p) && !parts.iter().any(|r| r.contains(p)))
    });
    let back = ctx
        .data_mut(|d| d.remove_temp::<bool>(back_key()))
        .unwrap_or(false)
        || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if tapped_away || back {
        end(&ctx, id, &text, true);
        return changed;
    }

    // The selection on a read-only value is painted with the text (a field's box paints its own).
    if let Text::Value(_) = text
        && lo < hi
    {
        egui::text_selection::visuals::paint_text_selection(
            s.galley,
            ui.visuals(),
            &CCursorRange::two(CCursor::new(lo), CCursor::new(hi)),
            None,
        );
    }

    // The handles at its ends, dragged to move them.
    let mut now_parts = Vec::new();
    let caret = |c: usize| {
        s.galley
            .pos_from_cursor(CCursor::new(c))
            .translate(s.origin.to_vec2())
    };
    let clip = ui.clip_rect();
    let (lo_r, hi_r) = (caret(lo), caret(hi));
    let mut moved = None;
    if lo < hi {
        let left_first = lo_r.min.x <= hi_r.min.x || lo_r.min.y < hi_r.min.y;
        for (k, r) in [(0usize, lo_r), (1, hi_r)] {
            // A handle whose end is scrolled out of sight isn't shown.
            if !clip.contains(r.center()) {
                continue;
            }
            let points_left = (k == 0) == left_first;
            let foot = to_global * pos2(r.min.x, r.max.y);
            let (rect, drag) = handle(&ctx, id.with(("handle", k)), foot, points_left);
            now_parts.push(rect);
            if let Some(p) = drag {
                // The finger holds the handle under the line: the end goes to the line above it.
                let local = to_global.inverse() * (p - vec2(0.0, HANDLE / 2.0 + r.height() / 2.0));
                moved = Some((k, s.galley.cursor_from_pos(local - s.origin).index.0));
            }
        }
    }
    if let Some((k, c)) = moved {
        let (a, b) = if k == 0 {
            (c.min(hi.saturating_sub(1)), hi)
        } else {
            (lo, c.max(lo + 1))
        };
        if (a, b) != (lo, hi) {
            select(&ctx, id, &text, a, b);
        }
    }

    // The toolbar over it: Android's own, else the kit's.
    let n = text.str().chars().count();
    let mut items = Vec::new();
    if text.editable() && lo < hi {
        items.push(Action::Cut);
    }
    if lo < hi {
        items.push(Action::Copy);
    }
    if text.editable() {
        items.push(Action::Paste);
    }
    if (lo, hi) != (0, n) {
        items.push(Action::SelectAll);
    }
    let around = to_global * selection_rect(s.galley, s.origin, lo_r, hi_r);
    let selected = crate::winui::without_isolates(chars(text.str(), lo, hi));
    let mut chosen = None;
    if system_bar() {
        // Worked out before the context's lock (asking it inside would deadlock).
        let ask = (
            ctx.cumulative_pass_nr(),
            BarAsk {
                rect: around,
                items: bar_items(&items),
                text: selected.clone(),
                editable: text.editable(),
            },
        );
        ctx.data_mut(|d| d.insert_temp(bar_key(), ask));
        chosen = taken_action();
    } else if !items.is_empty() {
        let (got, rect) = kit_bar(ui, id, around, &items);
        now_parts.push(rect);
        chosen = got;
    }
    ctx.data_mut(|d| d.insert_temp(parts_key(id), now_parts));

    if let Some(a) = chosen {
        changed |= act(&ctx, id, &mut text, a, (lo, hi), &selected);
    }
    changed
}

/// Android's toolbar's items: the actions' names, with Share (Android's sheet, labelled in the
/// app's language: Android has no public word for it) after Paste where something is selected.
fn bar_items(items: &[Action]) -> Vec<String> {
    let mut out = Vec::new();
    for a in items {
        if *a == Action::SelectAll && items.contains(&Action::Copy) {
            out.push(format!("share={}", crate::i18n::t("Share")));
        }
        out.push(a.name().to_owned());
    }
    if items.contains(&Action::Copy) && !items.contains(&Action::SelectAll) {
        out.push(format!("share={}", crate::i18n::t("Share")));
    }
    out
}

/// A one-line phone text box at `rect` that selects as every phone field does (a search box's:
/// its own taps place the caret): `build` styles egui's box for `text`. The box's response,
/// marked changed when the toolbar changed its text.
pub fn text_edit(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    build: impl for<'t> FnOnce(egui::TextEdit<'t>) -> egui::TextEdit<'t>,
) -> Response {
    let mut drawn = None;
    let mut resp = ui.put(rect, |ui: &mut Ui| {
        let out = build(egui::TextEdit::singleline(text)).show(ui);
        drawn = Some((out.galley, out.galley_pos));
        out.response.response
    });
    if let Some((mut galley, origin)) = drawn {
        let touch = resp.clone();
        if selectable(
            ui,
            Selectable {
                id: resp.id,
                galley: &mut galley,
                origin,
                touch: &touch,
            },
            Text::Field {
                text,
                edit: resp.id,
                lines: false,
            },
        ) {
            resp.mark_changed();
        }
    }
    resp
}

/// What the toolbar's `a` does to the selection `lo..hi` (its text `selected`).
fn act(
    ctx: &egui::Context,
    id: Id,
    text: &mut Text,
    a: Action,
    (lo, hi): (usize, usize),
    selected: &str,
) -> bool {
    match a {
        Action::Copy => {
            crate::copy_text(ctx, selected.to_owned());
            end(ctx, id, text, true);
            false
        }
        Action::Cut => {
            let Text::Field {
                text: t,
                edit,
                lines,
            } = text
            else {
                return false;
            };
            crate::copy_text(ctx, selected.to_owned());
            let (edit, lines) = (*edit, *lines);
            replace(ctx, t, edit, lines, lo, hi, "");
            end(ctx, id, text, false);
            true
        }
        Action::Paste => {
            if text.editable() {
                let ask = clipboard_ask();
                ctx.data_mut(|d| d.insert_temp(paste_key(id), (ask, lo, hi)));
                end(ctx, id, text, false);
            }
            false
        }
        Action::SelectAll => {
            let n = text.str().chars().count();
            select(ctx, id, text, 0, n);
            false
        }
        Action::Replace(with) => {
            let Text::Field {
                text: t,
                edit,
                lines,
            } = text
            else {
                return false;
            };
            let (edit, lines) = (*edit, *lines);
            replace(ctx, t, edit, lines, lo, hi, &with);
            end(ctx, id, text, false);
            true
        }
        Action::Closed => {
            end(ctx, id, text, true);
            false
        }
    }
}

/// Where the selection `lo..hi` is (its carets `lo_r`, `hi_r`, drawn at `origin`): from one to
/// the other on one line, the lines' whole width across several.
fn selection_rect(galley: &Galley, origin: Pos2, lo_r: Rect, hi_r: Rect) -> Rect {
    if (lo_r.center().y - hi_r.center().y).abs() < lo_r.height() / 2.0 {
        Rect::from_min_max(
            pos2(lo_r.min.x.min(hi_r.min.x), lo_r.min.y.min(hi_r.min.y)),
            pos2(lo_r.max.x.max(hi_r.max.x), lo_r.max.y.max(hi_r.max.y)),
        )
    } else {
        let g = galley.rect.translate(origin.to_vec2());
        Rect::from_min_max(pos2(g.min.x, lo_r.min.y), pos2(g.max.x, hi_r.max.y))
    }
}

/// A handle's drawn size (Android's: a drop, 22 dp).
const HANDLE: f32 = 22.0;

/// A selection handle hanging from `foot` (screen: the bottom of its end's caret), its point up
/// at the caret, on the side `points_left` says (the start's hangs left of its end): its place
/// (screen), and where the finger is while it is dragged.
fn handle(ctx: &egui::Context, id: Id, foot: Pos2, points_left: bool) -> (Rect, Option<Pos2>) {
    let t = tones();
    // Its drop: a circle with the corner at the caret square.
    let circle = if points_left {
        pos2(foot.x - HANDLE / 2.0, foot.y + HANDLE / 2.0)
    } else {
        pos2(foot.x + HANDLE / 2.0, foot.y + HANDLE / 2.0)
    };
    // A finger's room around it (48 dp, Android's touch target).
    let touch = Rect::from_center_size(circle, vec2(40.0, 40.0));
    let mut drag = None;
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(touch.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(touch.size(), Sense::drag());
            let c = r.center();
            let p = ui.painter();
            p.circle_filled(c, HANDLE / 2.0, t.primary);
            let corner = if points_left {
                Rect::from_min_max(pos2(c.x, c.y - HANDLE / 2.0), pos2(c.x + HANDLE / 2.0, c.y))
            } else {
                Rect::from_min_max(pos2(c.x - HANDLE / 2.0, c.y - HANDLE / 2.0), pos2(c.x, c.y))
            };
            p.rect_filled(corner, 0.0, t.primary);
            if resp.dragged() {
                drag = ui.input(|i| i.pointer.interact_pos());
            }
        });
    (touch, drag)
}

/// The kit's toolbar over `around` (screen), as Android's floating one looks: a card of text
/// buttons above the selection (under it, past its handles, where the top has no room). What was
/// tapped, and its place (screen).
fn kit_bar(ui: &Ui, id: Id, around: Rect, items: &[Action]) -> (Option<Action>, Rect) {
    let t = tones();
    let ctx = ui.ctx();
    let font = Type::LabelLarge.font();
    let galleys: Vec<_> = items
        .iter()
        .map(|a| {
            ui.painter()
                .layout_no_wrap(a.label().to_owned(), font.clone(), t.on_surface)
        })
        .collect();
    let h = 48.0;
    let w: f32 = galleys.iter().map(|g| g.size().x + 32.0).sum();
    let room = ctx.content_rect();
    let above = around.min.y - 8.0 - h;
    let y = if above >= room.min.y + 4.0 {
        above
    } else {
        around.max.y + HANDLE + 8.0
    };
    let x = (around.center().x - w / 2.0)
        .min(room.max.x - 8.0 - w)
        .max(room.min.x + 8.0);
    let bar = Rect::from_min_size(pos2(x, y), vec2(w, h));
    let mut chosen = None;
    let mut placed = Vec::new();
    egui::Area::new(id.with("phone-selection-toolbar"))
        .order(egui::Order::Foreground)
        .fixed_pos(bar.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(bar.size(), Sense::hover());
            let shadow = egui::epaint::Shadow {
                offset: [0, 2],
                blur: 8,
                spread: 0,
                color: egui::Color32::from_black_alpha(60),
            };
            ui.painter().add(shadow.as_shape(r, 8.0));
            ui.painter().rect_filled(r, 8.0, t.container_high);
            // In a right-to-left language the first item is on the right, as Android's is.
            let mut x = if crate::i18n::rtl() { r.max.x } else { r.min.x };
            for (k, (a, g)) in items.iter().zip(galleys).enumerate() {
                let iw = g.size().x + 32.0;
                let ir = if crate::i18n::rtl() {
                    x -= iw;
                    Rect::from_min_size(pos2(x, r.min.y), vec2(iw, h))
                } else {
                    let ir = Rect::from_min_size(pos2(x, r.min.y), vec2(iw, h));
                    x += iw;
                    ir
                };
                let resp = ui.interact(ir, id.with(("phone-selection-item", k)), Sense::click());
                pressed(ui, ir.shrink(2.0), &resp, 6.0, t.on_surface);
                let gs = g.size();
                ui.painter().galley(ir.center() - gs / 2.0, g, t.on_surface);
                crate::winui::expose(&resp, egui::Role::Button, a.label(), true, None);
                if resp.clicked() {
                    chosen = Some(a.clone());
                }
                placed.push((a.clone(), ir));
            }
        });
    ctx.data_mut(|d| d.insert_temp(items_key(), placed));
    (chosen, bar)
}

/// Whether the toolbar is Android's own (the app runs on Android, its Java side there).
fn system_bar() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android::selection_bar_supported()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// What was tapped in Android's toolbar since the last frame.
fn taken_action() -> Option<Action> {
    #[cfg(target_os = "android")]
    {
        crate::android::take_selection_action()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// The frame's end: Android's toolbar shows what the frame's selection asked for, or goes (no
/// selection drawn this frame: its page closed). Told only when that changes.
fn end_pass(ctx: &egui::Context) {
    let pass = ctx.cumulative_pass_nr();
    let ask = ctx
        .data(|d| d.get_temp::<(u64, BarAsk)>(bar_key()))
        .filter(|(p, _)| *p == pass)
        .map(|(_, a)| a);
    if ask.is_none() && system_bar() {
        // Its text isn't drawn any more: its selection ends with it.
        ctx.data_mut(|d| d.remove::<Id>(owner_key()));
    }
    #[cfg(target_os = "android")]
    {
        // Taps that came after their selection ended are for no selection.
        if ask.is_none() {
            while crate::android::take_selection_action().is_some() {}
        }
        crate::android::selection_bar(ask.as_ref(), ctx.pixels_per_point());
    }
    #[cfg(not(target_os = "android"))]
    let _ = ask;
}

/// Ask the clipboard for its text (a Paste).
#[cfg(not(test))]
fn clipboard_ask() -> crate::clipboard::Ask {
    crate::clipboard::ask()
}

#[cfg(not(test))]
fn clipboard_answer(ask: crate::clipboard::Ask) -> Option<Option<String>> {
    crate::clipboard::answer(ask)
}

/// The tests' clipboard: never the system's.
#[cfg(test)]
static TEST_CLIP: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg(test)]
fn test_reader() -> &'static crate::clipboard::Reader {
    static READER: std::sync::OnceLock<crate::clipboard::Reader> = std::sync::OnceLock::new();
    READER.get_or_init(|| {
        crate::clipboard::Reader::new(
            || match TEST_CLIP.lock().unwrap().clone() {
                Some(t) => crate::clipboard::Read::Text(t),
                None => crate::clipboard::Read::NoText,
            },
            || {},
        )
    })
}

#[cfg(test)]
fn clipboard_ask() -> crate::clipboard::Ask {
    test_reader().ask()
}

#[cfg(test)]
fn clipboard_answer(ask: crate::clipboard::Ask) -> Option<Option<String>> {
    test_reader().answer(ask)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phonekit::{Keyboard, field, info_row};

    #[test]
    fn a_word_is_what_android_calls_one() {
        let url = "https://example.com/files/archive.zip"; // data
        let at = |s: &str, c: usize| {
            let (a, b) = word_at(s, c);
            s.chars().skip(a).take(b - a).collect::<String>()
        };
        assert_eq!(at(url, 0), "https");
        assert_eq!(at(url, 10), "example.com");
        assert_eq!(at(url, 28), "archive.zip");
        assert_eq!(at(url, 5), ":");
        assert_eq!(at("two words", 3), "two", "a space: the word before it");
        assert_eq!(at("تنزيل الملف الآن", 8), "الملف");
        assert_eq!(at("ملف report.pdf جاهز", 6), "report.pdf");
        assert!(!at("下载文件", 1).is_empty());
        assert_eq!(word_at("", 3), (0, 0));
        assert_eq!(word_at("end", 99), (0, 3));
        assert_eq!(
            Action::named("replace", Some("x".into())),
            Some(Action::Replace("x".into()))
        );
        assert_eq!(Action::named("replace", None), None);
        assert_eq!(Action::named("selectAll", None), Some(Action::SelectAll));
    }

    /// A page of selectable texts, frames run by hand: what each frame copied (egui's output,
    /// never the system's clipboard).
    struct Page {
        ctx: egui::Context,
        t: f64,
    }

    impl Page {
        fn new() -> Self {
            Page {
                ctx: egui::Context::default(),
                t: 0.0,
            }
        }

        fn frame(
            &mut self,
            events: Vec<egui::Event>,
            dt: f64,
            body: &mut dyn FnMut(&mut Ui),
        ) -> Vec<String> {
            self.t += dt;
            let input = egui::RawInput {
                time: Some(self.t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(360.0, 640.0))),
                events,
                ..Default::default()
            };
            let mut out = self.ctx.run_ui(input, |ui| body(ui));
            out.textures_delta.clear();
            out.platform_output
                .commands
                .into_iter()
                .filter_map(|c| match c {
                    egui::OutputCommand::CopyText(t) => Some(t),
                    _ => None,
                })
                .collect()
        }

        fn button(at: Pos2, pressed: bool) -> egui::Event {
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }
        }

        /// A finger held still at `at` for a second, then lifted.
        fn hold(&mut self, at: Pos2, body: &mut dyn FnMut(&mut Ui)) -> Vec<String> {
            let mut copied = self.frame(
                vec![egui::Event::PointerMoved(at), Self::button(at, true)],
                0.05,
                body,
            );
            for _ in 0..16 {
                copied.extend(self.frame(Vec::new(), 0.06, body));
            }
            copied.extend(self.frame(vec![Self::button(at, false)], 0.05, body));
            copied.extend(self.frame(Vec::new(), 0.05, body));
            copied
        }

        fn tap(&mut self, at: Pos2, body: &mut dyn FnMut(&mut Ui)) -> Vec<String> {
            let mut copied = self.frame(
                vec![egui::Event::PointerMoved(at), Self::button(at, true)],
                0.05,
                body,
            );
            copied.extend(self.frame(vec![Self::button(at, false)], 0.05, body));
            copied.extend(self.frame(Vec::new(), 0.05, body));
            copied
        }

        fn double_tap(&mut self, at: Pos2, body: &mut dyn FnMut(&mut Ui)) -> Vec<String> {
            let mut copied = self.frame(Vec::new(), 1.0, body);
            for _ in 0..2 {
                copied.extend(self.frame(
                    vec![egui::Event::PointerMoved(at), Self::button(at, true)],
                    0.04,
                    body,
                ));
                copied.extend(self.frame(vec![Self::button(at, false)], 0.04, body));
            }
            copied.extend(self.frame(Vec::new(), 0.05, body));
            copied
        }

        /// The kit toolbar's items as shown.
        fn items(&self) -> Vec<Action> {
            self.placed().into_iter().map(|(a, _)| a).collect()
        }

        fn placed(&self) -> Vec<(Action, Rect)> {
            if !active(&self.ctx) {
                return Vec::new();
            }
            self.ctx
                .data(|d| d.get_temp::<Vec<(Action, Rect)>>(items_key()))
                .unwrap_or_default()
        }

        fn item(&self, a: Action) -> Pos2 {
            self.placed()
                .into_iter()
                .find(|(b, _)| *b == a)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("no {a:?} in {:?}", self.items()))
        }

        fn owner(&self) -> Option<Id> {
            self.ctx.data(|d| d.get_temp::<Id>(owner_key()))
        }

        /// The read-only selection shown, as text.
        fn selected(&self, value: &str) -> Option<String> {
            let id = self.owner()?;
            let (a, b) = self
                .ctx
                .data(|d| d.get_temp::<(usize, usize)>(value_key(id)))?;
            Some(chars(value, a.min(b), a.max(b)).to_owned())
        }
    }

    /// The value row's value line, as `info_row` lays it out at the page's top.
    const VALUE_LINE: f32 = 47.0;

    /// #2556: a held value selects the word under the finger, the kit's toolbar over it has
    /// Copy and Select all (no Cut, no Paste: it can't be changed); Copy copies the word, Select
    /// all then Copy the whole value without the marks that keep it left to right; a tap ends it.
    #[test]
    fn a_held_value_selects_a_word_and_copies() {
        let mut page = Page::new();
        let value = crate::i18n::ltr("https://example.com/files/archive.zip"); // data
        let mut body = |ui: &mut Ui| info_row(ui, "Address", &value, None);
        page.frame(Vec::new(), 0.1, &mut body);
        // A tap selects nothing.
        assert!(page.tap(pos2(24.0, VALUE_LINE), &mut body).is_empty());
        assert!(!active(&page.ctx));
        // Held: its first word, and the toolbar.
        assert!(page.hold(pos2(24.0, VALUE_LINE), &mut body).is_empty());
        assert_eq!(page.selected(&value).as_deref(), Some("https"));
        assert_eq!(page.items(), [Action::Copy, Action::SelectAll]);
        let copy = page.item(Action::Copy);
        assert_eq!(page.tap(copy, &mut body), ["https"]);
        assert!(!active(&page.ctx), "Copy ends the selection");
        // Select all, then Copy: the whole value, plain.
        page.hold(pos2(24.0, VALUE_LINE), &mut body);
        let all = page.item(Action::SelectAll);
        page.tap(all, &mut body);
        assert_eq!(
            page.selected(&value)
                .map(|s| crate::winui::without_isolates(&s)),
            Some("https://example.com/files/archive.zip".to_owned())
        );
        assert_eq!(page.items(), [Action::Copy], "all selected: no Select all");
        let copy = page.item(Action::Copy);
        assert_eq!(
            page.tap(copy, &mut body),
            ["https://example.com/files/archive.zip"]
        );
        // A tap away ends it; Back too.
        page.hold(pos2(24.0, VALUE_LINE), &mut body);
        assert!(active(&page.ctx));
        page.tap(pos2(200.0, 400.0), &mut body);
        assert!(!active(&page.ctx));
        page.hold(pos2(24.0, VALUE_LINE), &mut body);
        let back = |pressed| egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        page.frame(vec![back(true), back(false)], 0.05, &mut body);
        assert!(!active(&page.ctx));
    }

    /// Android's Back ends a selection before the sheet around it sees it: the sheet, drawn
    /// first, closes on Escape, and Back used to reach it as one (#2556).
    #[test]
    fn back_ends_the_selection_before_the_sheet() {
        let mut page = Page::new();
        let value = "https://example.com/files/archive.zip"; // data
        let closed = std::cell::Cell::new(false);
        let mut body = |ui: &mut Ui| {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                closed.set(true);
            }
            info_row(ui, "Address", value, None);
        };
        page.frame(Vec::new(), 0.1, &mut body);
        assert!(
            !take_back(&page.ctx),
            "no selection: Back goes on to the sheet"
        );
        page.hold(pos2(24.0, VALUE_LINE), &mut body);
        assert!(active(&page.ctx));
        assert!(take_back(&page.ctx), "the selection takes Back");
        page.frame(Vec::new(), 0.05, &mut body);
        assert!(!active(&page.ctx), "Back ended the selection");
        assert!(!closed.get(), "and the sheet stayed open");
        // The next Back is the sheet's.
        assert!(!take_back(&page.ctx));
    }

    /// The end's handle dragged along the line takes the selection with it; the start's can't
    /// pass the end. A double tap selects a word too.
    #[test]
    fn the_handles_move_the_selection() {
        let mut page = Page::new();
        let value = "https://example.com/files/archive.zip"; // data
        let mut body = |ui: &mut Ui| info_row(ui, "Address", value, None);
        page.frame(Vec::new(), 0.1, &mut body);
        page.double_tap(pos2(24.0, VALUE_LINE), &mut body);
        assert_eq!(page.selected(value).as_deref(), Some("https"));
        let id = page.owner().unwrap();
        let parts = page
            .ctx
            .data(|d| d.get_temp::<Vec<Rect>>(parts_key(id)))
            .unwrap();
        let end = parts[1].center();
        let to = pos2(end.x + 90.0, end.y);
        page.frame(
            vec![egui::Event::PointerMoved(end), Page::button(end, true)],
            0.05,
            &mut body,
        );
        for k in 1..=6 {
            let p = end + (to - end) * (k as f32 / 6.0);
            page.frame(vec![egui::Event::PointerMoved(p)], 0.05, &mut body);
        }
        page.frame(vec![Page::button(to, false)], 0.05, &mut body);
        page.frame(Vec::new(), 0.05, &mut body);
        let grown = page.selected(value).unwrap();
        assert!(
            grown.starts_with("https://") && grown.len() > "https://".len(),
            "{grown}"
        );
        // The start's handle dragged past the end stops a character before it.
        let parts = page
            .ctx
            .data(|d| d.get_temp::<Vec<Rect>>(parts_key(id)))
            .unwrap();
        let start = parts[0].center();
        let far = pos2(340.0, start.y);
        page.frame(
            vec![egui::Event::PointerMoved(start), Page::button(start, true)],
            0.05,
            &mut body,
        );
        for k in 1..=6 {
            let p = start + (far - start) * (k as f32 / 6.0);
            page.frame(vec![egui::Event::PointerMoved(p)], 0.05, &mut body);
        }
        page.frame(vec![Page::button(far, false)], 0.05, &mut body);
        assert_eq!(page.selected(value).map(|s| s.chars().count()), Some(1));
    }

    /// One selection on the screen: a second value's ends the first's.
    #[test]
    fn one_selection_at_a_time() {
        let mut page = Page::new();
        // The second row well under the first one's toolbar.
        let mut body = |ui: &mut Ui| {
            info_row(ui, "Address", "https://example.com/a.zip", None);
            let below = Rect::from_min_size(pos2(0.0, 300.0), vec2(360.0, 100.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(below), |ui| {
                info_row(ui, "Saved to", "Download/a.zip", None);
            });
        };
        page.frame(Vec::new(), 0.1, &mut body);
        page.hold(pos2(24.0, VALUE_LINE), &mut body);
        let first = page.owner().unwrap();
        page.hold(pos2(24.0, VALUE_LINE + 300.0), &mut body);
        let second = page.owner().unwrap();
        assert_ne!(first, second);
        page.frame(Vec::new(), 0.05, &mut body);
        assert!(
            page.ctx
                .data(|d| d.get_temp::<(usize, usize)>(value_key(first)))
                .is_none()
        );
        assert_eq!(page.selected("Download/a.zip").as_deref(), Some("Download"));
    }

    /// An editable field (every phone field is drawn by `outlined`): a long press gives it the
    /// keys and selects the word; its toolbar has Cut, Copy, Paste, Select all; Cut takes the
    /// word out to the clipboard, Paste puts the clipboard's text in place of the selection.
    #[test]
    fn a_field_cuts_copies_and_pastes() {
        let mut page = Page::new();
        let mut text = "https://example.com/a.zip".to_owned(); // data
        let id = Id::unique("page address");
        let edit = id.with("kit-field");
        let mut body = |ui: &mut Ui| {
            field(
                ui,
                id,
                "Page address",
                &mut text,
                Keyboard::Url,
                false,
                "",
                None,
            );
        };
        page.frame(Vec::new(), 0.1, &mut body);
        // The box's text starts 16 dp into the box, which is 16 dp into the page.
        let at = pos2(36.0, 40.0);
        page.hold(at, &mut body);
        assert!(page.ctx.memory(|m| m.has_focus(edit)), "the keys go to it");
        assert_eq!(
            page.items(),
            [Action::Cut, Action::Copy, Action::Paste, Action::SelectAll]
        );
        let cut = page.item(Action::Cut);
        assert_eq!(page.tap(cut, &mut body), ["https"]);
        drop(body);
        assert_eq!(text, "://example.com/a.zip");

        // Paste, from the tests' own clipboard.
        *TEST_CLIP.lock().unwrap() = Some("ftp".into());
        let mut body = |ui: &mut Ui| {
            field(
                ui,
                id,
                "Page address",
                &mut text,
                Keyboard::Url,
                false,
                "",
                None,
            );
        };
        page.double_tap(pos2(36.0, 40.0), &mut body);
        let paste = page.item(Action::Paste);
        page.tap(paste, &mut body);
        for _ in 0..100 {
            page.frame(Vec::new(), 0.02, &mut body);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        drop(body);
        assert_eq!(text, "ftp//example.com/a.zip");
        let caret = TextEditState::load(&page.ctx, edit)
            .and_then(|s| s.cursor.char_range())
            .map(|r| (r.primary.index.0, r.secondary.index.0));
        assert_eq!(caret, Some((3, 3)), "the caret after what was pasted");
    }
}
