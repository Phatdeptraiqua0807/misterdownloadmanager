//! The shared table header, one piece for every list with columns in MDM (#3000): [`Table`]
//! paints a header (its colours, shade, dividers and titles), and its borders ([`borders`])
//! give the resize cursor, a drag that resizes the column on its left and a double-click that
//! fits that column to its contents (as in Explorer). The widths each table is left at are kept
//! under its name ([`load`], [`take_changed`]: the settings' `column_widths`) for the next start.
//! The download list (list.rs) has a header of its own for what only it does (sorting, moving
//! and filtering columns) on the same borders and painters; every other table is a [`Table`]
//! (archtest.rs fails a file that paints a column header itself).
//!
//! Everything is in English pixels (the layout's): a right-to-left window mirrors the list, and
//! the pointer is read back into English with [`winui::mx`], so a border is grabbed where it is
//! drawn on either side.

use std::collections::BTreeMap;
#[cfg(not(test))]
use std::sync::Mutex;

use egui::{CursorIcon, Rect, Response, Ui, pos2};

use crate::winui;

/// The narrowest a column gets by a drag.
pub const MIN_WIDTH: f32 = 16.0;
/// The widest a column gets by a drag or a fit, and the widest a saved width is taken back as
/// (a settings file edited by hand, or broken): every width a column is given comes back at the
/// next start. From #3005 (zahef's shared header), which capped its widths the same way.
pub const MAX_WIDTH: f32 = 4000.0;
/// How far from a border a press grabs it for resizing.
pub const GRIP: f32 = 4.0;
/// Where a column title's baseline is, down from the top of a header of the download list's
/// height (24 px): the download list's titles (list.rs) and every [`Table`]'s, as each table had
/// them before they shared one header (#3005 kept each table's own).
pub const TITLE_BASELINE: f32 = 15.0;

/// A column on screen, in English: its slot (the caller's index into its widths), its left
/// edge, and the pixel column its border is drawn on.
pub type Span = (usize, f32, f32);

/// The column whose border is within [`GRIP`] of English `x`.
pub fn border_at(spans: &[Span], x: f32) -> Option<usize> {
    spans
        .iter()
        .find(|(_, _, x1)| (x - (x1 + 0.5)).abs() <= GRIP)
        .map(|s| s.0)
}

/// A border being dragged: column `col`, `width` wide when the press went down at English `x0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resize {
    pub col: usize,
    pub width: f32,
    pub x0: f32,
}

impl Resize {
    /// The column's width with the pointer at English `x`: whole pixels, from [`MIN_WIDTH`] to
    /// [`MAX_WIDTH`].
    pub fn width_at(&self, x: f32) -> f32 {
        (self.width + x - self.x0)
            .round()
            .clamp(MIN_WIDTH, MAX_WIDTH)
    }
}

/// What the borders did this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Borders {
    /// A drag started on this column's border (the header's own drag, a move, doesn't start).
    pub started: bool,
    /// This column's width follows a drag.
    pub resized: Option<usize>,
    /// A double-click fitted this column.
    pub fitted: Option<usize>,
}

impl Borders {
    /// The column whose width changed, by a drag or a fit.
    pub fn changed(&self) -> Option<usize> {
        self.fitted.or(self.resized)
    }
}

/// A header's borders, each frame, before the header is painted: `key` names the list (for
/// [`for_shot`]), `hresp` is the header's response (it senses clicks and drags), `spans` its
/// columns as they are now, `widths` the list's widths by slot, `resize` the drag kept from frame
/// to frame. `fit` gives a column's width to show its title and every cell whole, asked only on
/// a double-click.
pub fn borders(
    ui: &Ui,
    key: &str,
    hresp: &Response,
    spans: &[Span],
    widths: &mut [f32],
    resize: &mut Option<Resize>,
    fit: impl FnOnce(usize) -> f32,
) -> Borders {
    let mut out = Borders::default();
    let english = |x: f32| winui::mx(x);
    let pointer = ui.ctx().pointer_interact_pos().map(|p| english(p.x));
    if hresp
        .hover_pos()
        .is_some_and(|p| border_at(spans, english(p.x)).is_some())
    {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    // Decided where the button went down: a drag is only recognised once the pointer has
    // travelled a few pixels, by then off the border's grip.
    if hresp.drag_started() {
        let at = ui
            .input(|i| i.pointer.press_origin())
            .map(|p| english(p.x))
            .or(pointer);
        *resize = at
            .and_then(|x| border_at(spans, x).map(|col| (col, x)))
            .filter(|(col, _)| *col < widths.len())
            .map(|(col, x0)| Resize {
                col,
                width: widths[col],
                x0,
            });
        out.started = resize.is_some();
    }
    if let (Some(r), Some(x)) = (*resize, pointer) {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        widths[r.col] = r.width_at(x);
        out.resized = Some(r.col);
    }
    // Off-screen test copies: a drag or a double-click asked for by `/show` ([`for_shot`]).
    let shot = if crate::offscreen() {
        take_for_shot(key).filter(|s| s.col < widths.len())
    } else {
        None
    };
    if let Some(&Shot {
        col, dx: Some(dx), ..
    }) = shot.as_ref()
        && let Some(&(_, _, x1)) = spans.iter().find(|s| s.0 == col)
    {
        let r = Resize {
            col,
            width: widths[col],
            x0: x1 + 0.5,
        };
        widths[col] = r.width_at(r.x0 + dx);
        out.resized = Some(col);
    }
    let double = hresp
        .double_clicked()
        .then_some(pointer)
        .flatten()
        .and_then(|x| border_at(spans, x));
    if let Some(col) = double
        .or(shot.as_ref().filter(|s| s.dx.is_none()).map(|s| s.col))
        .filter(|c| *c < widths.len())
    {
        widths[col] = fit(col).ceil().clamp(MIN_WIDTH, MAX_WIDTH);
        *resize = None;
        out.fitted = Some(col);
    }
    if hresp.drag_stopped() {
        *resize = None;
    }
    out
}

/// A drag or a double-click on a border asked for by `/show` in an off-screen test copy.
#[derive(Clone, Debug, PartialEq)]
struct Shot {
    list: String,
    col: usize,
    /// How far the border moves (English pixels); None: a double-click (fit).
    dx: Option<f32>,
}

static FOR_SHOT: std::sync::Mutex<Option<Shot>> = std::sync::Mutex::new(None);

/// `<list>:<column>:<dx>` (a drag, `drag`) or `<list>:<column>` (a double-click).
fn parse_shot(spec: &str, drag: bool) -> Option<Shot> {
    let mut parts = spec.split(':');
    let list = parts.next().filter(|l| !l.is_empty())?.to_owned();
    let col = parts.next()?.parse().ok()?;
    let dx = if drag {
        Some(
            parts
                .next()?
                .parse::<f32>()
                .ok()
                .filter(|d| d.is_finite())?,
        )
    } else {
        None
    };
    parts.next().is_none().then_some(Shot { list, col, dx })
}

/// Off-screen test copies only (`/show column-drag:<list>:<column>:<dx>`, `/show
/// column-fit:<list>:<column>`): the list's next draw moves that column's border by `dx`, or
/// fits the column, exactly as a drag or a double-click on its border does (a posted click has
/// no pointer position by the time it is seen). Lists: `downloads` (the download list), and
/// every [`Table`] by its key (`sched-files`: the Scheduler's files).
pub fn for_shot(spec: &str, drag: bool) {
    if crate::offscreen() {
        *FOR_SHOT.lock().unwrap_or_else(|e| e.into_inner()) = parse_shot(spec, drag);
    }
}

fn take_for_shot(list: &str) -> Option<Shot> {
    let mut want = FOR_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    if want.as_ref().is_some_and(|s| s.list == list) {
        want.take()
    } else {
        None
    }
}

/// Widths as a list keeps them in its settings: whole layout pixels, nothing at all while every
/// column is at its default (a later default then reaches it).
pub fn to_saved(widths: &[f32], defaults: &[f32]) -> Vec<u32> {
    if widths == defaults {
        return Vec::new();
    }
    widths.iter().map(|w| w.round().max(0.0) as u32).collect()
}

/// Widths from a list's settings: each saved one that a column could have been dragged to, the
/// default for the others (a column added since, an empty list, a value out of range).
pub fn from_saved(saved: &[u32], defaults: &[f32]) -> Vec<f32> {
    let mut out = defaults.to_vec();
    for (w, s) in out.iter_mut().zip(saved) {
        if (MIN_WIDTH as u32..=MAX_WIDTH as u32).contains(s) {
            *w = *s as f32;
        }
    }
    out
}

/// The widths every table was left at, by its name, as the settings keep them; `changed` once
/// one moved since the app last took them ([`take_changed`]).
#[derive(Default)]
struct Kept {
    saved: BTreeMap<String, Vec<u32>>,
    changed: bool,
}

#[cfg(not(test))]
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

#[cfg(not(test))]
fn kept<R>(f: impl FnOnce(&mut Kept) -> R) -> R {
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    f(k.get_or_insert_with(Kept::default))
}

// Tests run in parallel, each on its own thread, and [`load`] replaces every table's widths (as
// the app does at its start and when the settings are read again): one process-wide store let
// another test's `load` wipe the widths a drag had just kept, 50 px short of the assert (the
// Scheduler's table, #3003). Each test thread gets a store of its own.
#[cfg(test)]
thread_local! {
    static KEPT: std::cell::RefCell<Kept> = const { std::cell::RefCell::new(Kept {
        saved: BTreeMap::new(),
        changed: false,
    }) };
}

#[cfg(test)]
fn kept<R>(f: impl FnOnce(&mut Kept) -> R) -> R {
    KEPT.with(|k| f(&mut k.borrow_mut()))
}

/// The tables' widths from the settings (`column_widths`), at the start and after the settings
/// are read again.
pub fn load(saved: &[(String, Vec<u32>)]) {
    kept(|k| {
        k.saved = saved.iter().cloned().collect();
        k.changed = false;
    });
}

/// The tables' widths for the settings, when one changed since the last call.
pub fn take_changed() -> Option<Vec<(String, Vec<u32>)>> {
    kept(|k| {
        std::mem::take(&mut k.changed).then(|| {
            k.saved
                .iter()
                .map(|(n, w)| (n.clone(), w.clone()))
                .collect()
        })
    })
}

/// Table `key`'s widths: as it was left, or `defaults`.
pub fn widths_of(key: &str, defaults: &[f32]) -> Vec<f32> {
    kept(|k| from_saved(k.saved.get(key).map_or(&[][..], |v| v), defaults))
}

/// Keep table `key`'s widths (none at all while they are its defaults).
pub fn keep(key: &str, widths: &[f32], defaults: &[f32]) {
    let saved = to_saved(widths, defaults);
    kept(|k| {
        let now = k.saved.get(key).cloned().unwrap_or_default();
        if now != saved {
            if saved.is_empty() {
                k.saved.remove(key);
            } else {
                k.saved.insert(key.to_owned(), saved);
            }
            k.changed = true;
        }
    });
}

/// The width that shows a column's `title` and each of its `cells` whole: a cell's text starts
/// `lead` into its column (after an icon) and the title's 6 px in, each with 4 px to spare
/// before the border.
pub fn fit_texts<'s>(
    p: &egui::Painter,
    title: &str,
    lead: f32,
    cells: impl IntoIterator<Item = &'s str>,
) -> f32 {
    cells
        .into_iter()
        .map(|c| lead + winui::text_width(p, c) + 4.0)
        .fold(6.0 + winui::text_width(p, title) + 4.0, f32::max)
}

/// A table's header, the one every list with columns draws (but the download list's own): its
/// background and shade, a divider after each column, each title cut with "..." to its column
/// (whole on hover), and the borders ([`borders`]) with its widths kept under `key`.
pub struct Table<'a> {
    /// The table's name: its widths are kept under it (one per kind of table, not per window).
    pub key: &'a str,
    /// The header strip, in English: from the first column's left edge to the list's right
    /// edge (columns past it are cut there).
    pub head: Rect,
    /// The titles, translated.
    pub titles: &'a [&'a str],
    /// Each column's width as it first is.
    pub defaults: &'a [f32],
}

impl Table<'_> {
    /// Paint the header and run its borders; `fit` gives a column's width to show its title and
    /// every cell whole ([`fit_texts`]), asked only on a double-click. Returns each column's
    /// left edge and border (the pixel column its divider is on), in English: the cells' places.
    pub fn show(&self, ui: &Ui, fit: impl FnOnce(usize) -> f32) -> Vec<(f32, f32)> {
        let mut widths = widths_of(self.key, self.defaults);
        let spans = |widths: &[f32]| -> Vec<Span> {
            let mut x = self.head.left();
            widths
                .iter()
                .enumerate()
                .map(|(c, w)| {
                    x += w;
                    (c, x - w, x - 1.0)
                })
                .collect()
        };
        let id = egui::Id::unique(("table-head", self.key));
        let hresp = ui.interact(winui::rect(self.head), id, winui::pointer_drag());
        let resize_key = id.with("resize");
        let mut resize = ui.data(|d| d.get_temp::<Resize>(resize_key));
        let before = spans(&widths);
        let b = borders(ui, self.key, &hresp, &before, &mut widths, &mut resize, fit);
        ui.data_mut(|d| match resize {
            Some(r) => {
                d.insert_temp(resize_key, r);
            }
            None => d.remove::<Resize>(resize_key),
        });
        if b.changed().is_some() {
            keep(self.key, &widths, self.defaults);
        }
        let cols = spans(&widths);
        // The header: the main list's colours, shade and dividers.
        let (l, t, r, bottom) = (
            self.head.left(),
            self.head.top(),
            self.head.right() - 1.0,
            self.head.bottom() - 1.0,
        );
        let p = ui
            .painter()
            .with_clip_rect(winui::rect(self.head).intersect(ui.clip_rect()));
        winui::fill_l(&p, l, t, r, bottom, winui::LIST_HEADER());
        winui::header_shade(&p, l, r, bottom, false);
        let sep = crate::theme::colors().header_sep;
        // The title's baseline: the download list's, centred in a taller or shorter header.
        let baseline = t + ((self.head.height() - 24.0) / 2.0).round() + TITLE_BASELINE;
        for (&(c, x0, x1), title) in cols.iter().zip(self.titles) {
            // Cut to its own column, as the cells are.
            let col = p.with_clip_rect(
                winui::rect(Rect::from_min_max(pos2(x0, t), pos2(x1, bottom + 1.0)))
                    .intersect(p.clip_rect()),
            );
            winui::fit(
                ui,
                &col,
                x0 + 6.0,
                baseline,
                title,
                winui::TEXT(),
                x1 - 3.0,
                ("table-title", self.key, c),
            );
            winui::header_divider(&p, x1, t, bottom, sep);
        }
        cols.iter().map(|&(_, x0, x1)| (x0, x1)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, Pos2, Rect, pos2, vec2};

    /// A header 400 wide and 24 high at the top of a window 400 wide (mirrored when `rtl`), with
    /// columns 100, 50 and 80 wide, driven by real pointer events through egui, a pass at a time.
    struct Header {
        ctx: egui::Context,
        t: f64,
        rtl: bool,
        widths: [f32; 3],
        resize: Option<Resize>,
        fits: Vec<usize>,
        /// What a double-click's fit asks for.
        fit_to: f32,
    }

    impl Header {
        fn new(rtl: bool) -> Self {
            Header {
                ctx: egui::Context::default(),
                t: 0.0,
                rtl,
                widths: [100.0, 50.0, 80.0],
                resize: None,
                fits: Vec::new(),
                fit_to: 123.4,
            }
        }

        fn pass(&mut self, events: Vec<Event>, dt: f64) -> Borders {
            self.t += dt;
            let raw = egui::RawInput {
                time: Some(self.t),
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
                events,
                ..Default::default()
            };
            let mut seen = Borders::default();
            let (widths, resize, fits) = (&mut self.widths, &mut self.resize, &mut self.fits);
            let (rtl, fit_to) = (self.rtl, self.fit_to);
            let mut out = self.ctx.run_ui(raw, |ui| {
                let _surface = winui::Surface::enter_if(rtl, 0.0, 400.0);
                let header = winui::rect(Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 24.0)));
                let hresp =
                    ui.interact(header, egui::Id::unique("t-header"), winui::pointer_drag());
                let mut x = 0.0;
                let spans: Vec<Span> = widths
                    .iter()
                    .enumerate()
                    .map(|(c, w)| {
                        x += w;
                        (c, x - w, x - 1.0)
                    })
                    .collect();
                seen = borders(ui, "t", &hresp, &spans, widths, resize, |c| {
                    fits.push(c);
                    fit_to
                });
            });
            // Nothing is painted here.
            out.textures_delta.clear();
            seen
        }

        /// The screen point of English x on the header.
        fn at(&self, x: f32) -> Pos2 {
            pos2(if self.rtl { 400.0 - x } else { x }, 12.0)
        }

        fn button(&self, x: f32, pressed: bool) -> Event {
            Event::PointerButton {
                pos: self.at(x),
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }
        }

        /// A drag from English x `from` to `to`, a few passes on the way.
        fn drag(&mut self, from: f32, to: f32) -> Vec<Borders> {
            let mut out = vec![self.pass(vec![Event::PointerMoved(self.at(from))], 0.016)];
            out.push(self.pass(vec![self.button(from, true)], 0.016));
            for k in 1..=4 {
                let x = from + (to - from) * k as f32 / 4.0;
                out.push(self.pass(vec![Event::PointerMoved(self.at(x))], 0.016));
            }
            out.push(self.pass(vec![self.button(to, false)], 0.016));
            out.push(self.pass(Vec::new(), 0.5));
            out
        }
    }

    #[test]
    fn dragging_a_border_resizes_the_column_on_its_left() {
        let mut h = Header::new(false);
        // File's border is drawn on x 99 (its middle 99.5): pressed there, let go 60 px right.
        let seen = h.drag(99.5, 159.5);
        assert!(
            seen.iter().any(|b| b.started),
            "the drag starts on the border"
        );
        assert_eq!(h.widths, [160.0, 50.0, 80.0]);
        assert_eq!(h.resize, None, "let go: the drag is over");
        // Size's border moved with it (on 209): pressed a little off the line (within its
        // grip), narrowed by 30.
        h.drag(209.5 - 2.0, 209.5 - 32.0);
        assert_eq!(h.widths, [160.0, 20.0, 80.0]);
        // Never under the least width.
        h.drag(160.0 + 19.5, 0.0);
        assert_eq!(h.widths, [160.0, MIN_WIDTH, 80.0]);
        assert!(h.fits.is_empty());
    }

    #[test]
    fn a_drag_inside_a_column_resizes_nothing() {
        let mut h = Header::new(false);
        let seen = h.drag(50.0, 120.0);
        assert!(
            !seen.iter().any(|b| b.started),
            "left to the header (a move)"
        );
        assert_eq!(h.widths, [100.0, 50.0, 80.0]);
    }

    #[test]
    fn right_to_left_the_borders_mirror_with_the_list() {
        let mut h = Header::new(true);
        // The first column is at the right; its border is on its left, at screen x 300.5.
        assert_eq!(h.at(99.5), pos2(300.5, 12.0));
        // Dragged left on the screen (further from the column's start): wider.
        let seen = h.drag(99.5, 139.5);
        assert!(seen.iter().any(|b| b.started));
        assert_eq!(h.widths, [140.0, 50.0, 80.0]);
    }

    #[test]
    fn a_double_click_on_a_border_fits_its_column() {
        for rtl in [false, true] {
            let mut h = Header::new(rtl);
            h.pass(vec![Event::PointerMoved(h.at(149.5))], 0.016);
            for _ in 0..2 {
                let (down, up) = (h.button(149.5, true), h.button(149.5, false));
                h.pass(vec![down], 0.05);
                h.pass(vec![up], 0.05);
            }
            h.pass(Vec::new(), 0.016);
            assert_eq!(h.fits, vec![1], "rtl {rtl}: the column left of that border");
            assert_eq!(h.widths, [100.0, 124.0, 80.0], "rtl {rtl}: whole pixels");
        }
    }

    #[test]
    fn a_shot_asks_for_a_drag_or_a_fit_on_one_list() {
        assert_eq!(
            parse_shot("sched-files:0:150", true),
            Some(Shot {
                list: "sched-files".into(),
                col: 0,
                dx: Some(150.0)
            })
        );
        assert_eq!(
            parse_shot("downloads:3:-20.5", true).unwrap().dx,
            Some(-20.5)
        );
        assert_eq!(
            parse_shot("sched-files:2", false),
            Some(Shot {
                list: "sched-files".into(),
                col: 2,
                dx: None
            })
        );
        for bad in [
            "",
            "sched-files",
            ":1:2",
            "sched-files:x:5",
            "sched-files:1:NaN",
            "a:1:2:3",
        ] {
            assert_eq!(parse_shot(bad, true), None, "{bad}");
        }
        assert_eq!(
            parse_shot("sched-files:1:5", false),
            None,
            "a fit has no distance"
        );
    }

    #[test]
    fn a_border_is_grabbed_within_its_grip_either_side() {
        // Three columns: 0..99, 100..149, 150..199 with their borders on 99, 149, 199.
        let spans = [(0, 0.0, 99.0), (1, 100.0, 149.0), (2, 150.0, 199.0)];
        assert_eq!(border_at(&spans, 99.5), Some(0));
        assert_eq!(border_at(&spans, 99.5 - GRIP), Some(0));
        assert_eq!(border_at(&spans, 99.5 + GRIP), Some(0));
        assert_eq!(border_at(&spans, 99.5 + GRIP + 0.5), None);
        assert_eq!(border_at(&spans, 50.0), None);
        assert_eq!(border_at(&spans, 151.0), Some(1));
        assert_eq!(border_at(&spans, 200.0), Some(2));
    }

    #[test]
    fn a_drag_resizes_by_whole_pixels_and_never_under_the_least() {
        let r = Resize {
            col: 1,
            width: 80.0,
            x0: 200.0,
        };
        assert_eq!(r.width_at(200.0), 80.0);
        assert_eq!(r.width_at(260.4), 140.0);
        assert_eq!(r.width_at(150.0), 30.0);
        assert_eq!(r.width_at(0.0), MIN_WIDTH, "dragged past its left edge");
    }

    #[test]
    fn widths_at_their_defaults_save_as_nothing() {
        let d = [191.0, 67.0, 52.0, 67.0];
        assert!(to_saved(&d, &d).is_empty());
        assert_eq!(
            to_saved(&[300.0, 67.0, 52.4, 90.6], &d),
            vec![300, 67, 52, 91]
        );
    }

    #[test]
    fn saved_widths_load_back_and_bad_ones_fall_back_to_the_default() {
        let d = [191.0, 67.0, 52.0, 67.0];
        assert_eq!(from_saved(&[], &d), d, "nothing saved");
        assert_eq!(
            from_saved(&[300, 80, 60, 70], &d),
            [300.0, 80.0, 60.0, 70.0]
        );
        // A list saved with fewer columns keeps the new ones at their defaults; extra ones are
        // dropped.
        assert_eq!(from_saved(&[300], &d), [300.0, 67.0, 52.0, 67.0]);
        assert_eq!(
            from_saved(&[300, 80, 60, 70, 99], &d),
            [300.0, 80.0, 60.0, 70.0]
        );
        // Under the least a drag leaves, or absurdly wide: the default.
        assert_eq!(
            from_saved(&[0, 5, 100_000, 70], &d),
            [191.0, 67.0, 52.0, 70.0]
        );
        // What was saved loads back as it was.
        let w = [250.0, 40.0, 120.0, 16.0];
        assert_eq!(from_saved(&to_saved(&w, &d), &d), w);
    }

    /// A table's widths kept under its name go into the settings, come back from them at the next
    /// start, and go away when the table is back at its defaults.
    #[test]
    fn a_tables_widths_are_kept_for_the_next_start() {
        let d = [100.0, 50.0];
        assert_eq!(widths_of("t-kept", &d), d, "never resized: its defaults");
        keep("t-kept", &[180.0, 50.0], &d);
        let saved = take_changed().expect("changed");
        assert!(saved.contains(&("t-kept".to_owned(), vec![180, 50])));
        // Through the settings file, as the next start reads them.
        let settings = crate::settings::Settings {
            column_widths: saved,
            ..Default::default()
        };
        let text = serde_json::to_string(&settings).unwrap();
        let read: crate::settings::Settings = serde_json::from_str(&text).unwrap();
        load(&read.column_widths);
        assert_eq!(widths_of("t-kept", &d), [180.0, 50.0]);
        // The same widths again: nothing to write.
        keep("t-kept", &[180.0, 50.0], &d);
        assert!(!take_changed().is_some_and(|w| w.iter().any(|(n, _)| n == "t-kept")));
        // Back at the defaults: no entry at all.
        keep("t-kept", &d, &d);
        let saved = take_changed().expect("changed");
        assert!(!saved.iter().any(|(n, _)| n == "t-kept"));
        // Settings from before (no such key): every table at its defaults.
        let old: crate::settings::Settings = serde_json::from_str("{}").unwrap();
        assert!(old.column_widths.is_empty());
    }

    /// The kept widths are per test thread: another test's `load` (which replaces every table's
    /// widths, as at the app's start) can't wipe what this one kept.
    #[test]
    fn another_threads_load_leaves_the_kept_widths_alone() {
        let d = [100.0, 50.0];
        keep("t-iso", &[140.0, 50.0], &d);
        std::thread::spawn(|| {
            load(&[]);
        })
        .join()
        .unwrap();
        assert_eq!(widths_of("t-iso", &d), [140.0, 50.0]);
    }

    /// The shared header, driven by real pointer events: a drag on its border resizes the column
    /// and keeps the width under the table's name; the cells' places follow.
    #[test]
    fn a_table_header_resizes_and_keeps_its_widths() {
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let titles = ["Name", "Size"];
        let defaults = [120.0, 60.0];
        let mut pass = |events: Vec<Event>| {
            t += 0.016;
            let raw = egui::RawInput {
                time: Some(t),
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
                events,
                ..Default::default()
            };
            let mut cols = Vec::new();
            let mut out = ctx.run_ui(raw, |ui| {
                cols = Table {
                    key: "t-table",
                    head: Rect::from_min_max(pos2(10.0, 20.0), pos2(300.0, 44.0)),
                    titles: &titles,
                    defaults: &defaults,
                }
                .show(ui, |_| 77.0);
            });
            out.textures_delta.clear();
            cols
        };
        let button = |x: f32, pressed| Event::PointerButton {
            pos: pos2(x, 30.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        // Name's border on 129 (10 + 120 - 1).
        assert_eq!(pass(Vec::new()), vec![(10.0, 129.0), (130.0, 189.0)]);
        pass(vec![Event::PointerMoved(pos2(129.5, 30.0))]);
        pass(vec![button(129.5, true)]);
        for x in [140.0, 160.0, 179.5] {
            pass(vec![Event::PointerMoved(pos2(x, 30.0))]);
        }
        pass(vec![button(179.5, false)]);
        assert_eq!(pass(Vec::new()), vec![(10.0, 179.0), (180.0, 239.0)]);
        assert_eq!(widths_of("t-table", &defaults), [170.0, 60.0]);
    }

    /// A width a drag or a fit gives is one the settings give back at the next start: both stop
    /// at the widest a saved width is taken back as (from #3005, which capped them too).
    #[test]
    fn a_width_given_comes_back_at_the_next_start() {
        let r = Resize {
            col: 0,
            width: 100.0,
            x0: 0.0,
        };
        assert_eq!(r.width_at(1.0e6), MAX_WIDTH, "dragged far right");
        let mut h = Header::new(false);
        h.fit_to = 1.0e6;
        h.pass(vec![Event::PointerMoved(h.at(149.5))], 0.016);
        for _ in 0..2 {
            let (down, up) = (h.button(149.5, true), h.button(149.5, false));
            h.pass(vec![down], 0.05);
            h.pass(vec![up], 0.05);
        }
        h.pass(Vec::new(), 0.016);
        assert_eq!(
            h.widths,
            [100.0, MAX_WIDTH, 80.0],
            "a fit to a very long cell"
        );
        let d = [100.0, 50.0, 80.0];
        assert_eq!(from_saved(&to_saved(&h.widths, &d), &d), h.widths);
    }

    /// A table's titles sit where the download list's do: 15 px down a 24 px header (list.rs),
    /// as each table had them before the shared header (#3005 kept each one's own baseline).
    #[test]
    fn a_tables_titles_sit_where_the_download_lists_do() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            Table {
                key: "t-baseline",
                head: Rect::from_min_max(pos2(10.0, 20.0), pos2(300.0, 44.0)),
                titles: &["Name", "Size"],
                defaults: &[120.0, 60.0],
            }
            .show(ui, |_| 77.0);
            // The download list's title, on its header 20 px down (list.rs).
            winui::text(ui.painter(), 320.0, 20.0 + 15.0, "Name", winui::TEXT());
        });
        let tops: Vec<(f32, f32)> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "Name" => Some((t.pos.x, t.pos.y)),
                _ => None,
            })
            .collect();
        // Nothing is painted here.
        out.textures_delta.clear();
        let table = tops
            .iter()
            .find(|(x, _)| *x < 300.0)
            .expect("the table's title");
        let list = tops
            .iter()
            .find(|(x, _)| *x >= 300.0)
            .expect("the list's title");
        assert_eq!(table.1, list.1, "the title's top: table vs download list");
    }

    /// The guard (#3000): no list paints a column header of its own. Only the shared header
    /// ([`Table`]), the download list's own header (list.rs: sorting, moving and filtering on
    /// the same borders) and the painters' definitions (winui.rs) may use the header's painters
    /// or its colour; any other file is a table drawn apart from the shared one, which then
    /// drifts (its columns not resizing, widths not kept, no fit), as the Scheduler's did.
    #[test]
    fn no_list_paints_its_own_column_header() {
        const ALLOWED: [&str; 3] = ["columns.rs", "list.rs", "winui.rs"];
        const PAINTERS: [&str; 4] = [
            "header_divider(",
            "header_shade(",
            "LIST_HEADER(",
            "=> header;",
        ];
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&src, &mut files);
        assert!(files.len() > 50, "the app's sources: {}", src.display());
        let mut found = Vec::new();
        for f in &files {
            let name = f
                .strip_prefix(&src)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if ALLOWED.contains(&name.as_str()) {
                continue;
            }
            let text = std::fs::read_to_string(f).unwrap();
            for (n, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if PAINTERS.iter().any(|w| code.contains(w)) {
                    found.push(format!("{name}:{}: {}", n + 1, line.trim()));
                }
            }
        }
        assert!(
            found.is_empty(),
            "a list paints its own column header; use columns::Table (the shared table) \
             instead:\n{}",
            found.join("\n")
        );
    }
}
