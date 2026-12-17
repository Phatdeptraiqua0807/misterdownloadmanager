//! A torrent's files as a folder tree on the desktop, with its search: Add torrent
//! (torrentdlg.rs) and Torrent → Files... (torrentfiles.rs) draw this one list over the model
//! the phone draws too ([`FileTree`], phonefiletree.rs).
//!
//! - [`FileTreeView::search`]: "Search:", the box (text, `*.srt`, `/regex/`: filematch.rs) and
//!   what it shows ("12 files match", or that a regular expression isn't valid).
//! - [`FileTreeView::list`]: the list's frame and column titles, then the rows: folders open
//!   and close, a check on every level (a folder's mixed when only some of its files are
//!   chosen; while filtering, of the files it shows), sizes on the right, and a column of the
//!   window's own (a file's progress) when it has one. The rows are the model's, flattened
//!   only when a folder opens or closes or the search changes; only those on screen are drawn.
//! - [`FileTreeView::buttons`]: Select all / Select none, or, while filtering, Select these /
//!   Leave these out (what the search shows).
//! - Several rows picked at once (Ctrl-click, Shift-click, Shift with the arrows, Ctrl+A, as
//!   in the download list): Space ticks or unticks them all; with the Priority column on
//!   ([`FileTreeView::priorities`], #2738) the right-click menu (or the Menu key, Shift+F10)
//!   gives them Maximum, High, Normal or Skip, a folder every file in it.
//! - With renames on ([`FileTreeView::renames`], #2738): Rename... in that menu, and F2, on one
//!   file or folder; the window takes the row asked for ([`FileTreeView::take_rename`]) and
//!   asks for the new name.
//!
//! Changes to what is chosen, and to priorities, are the model's ([`FileTree::take_changed`],
//! [`FileTree::take_priorities_changed`]).

use std::collections::HashSet;

use egui::{Pos2, Rect, Ui, pos2, vec2};

use crate::chrome::{MenuEntry, MenuKind, PopupResult};
use crate::phonefiletree::{FilePriority, FileTree, Tri, priority_label};
use crate::winui::{self, ButtonKind, r, text};

const ROW: f32 = 17.0;
/// The list's column titles.
const HEAD: f32 = 20.0;

/// A column a window adds after Size: its title, English width, and a file's text (its index
/// in the torrent, whether it is chosen).
pub struct Column<'a> {
    pub title: &'a str,
    pub width: f32,
    pub cell: &'a dyn Fn(usize, bool) -> String,
}

/// The tree, its scroll and selection.
pub struct FileTreeView {
    pub tree: FileTree,
    rows: winui::RowList,
    /// The list's id (one per window).
    id: String,
    /// A double click on a file opens it (Torrent → Files... of a finished torrent); otherwise
    /// it ticks it.
    pub double_click_opens: bool,
    /// The Priority column and the right-click menu that sets it (#2738).
    pub priorities: bool,
    /// Rename... in the right-click menu, and F2 (#2738).
    pub renames: bool,
    /// The row Rename was asked for on ([`Self::take_rename`]).
    rename: Option<u32>,
    /// The picked rows (nodes), each kept while it shows; none: the focused row.
    marked: HashSet<u32>,
    /// Where a Shift-click's run starts.
    anchor: Option<u32>,
    /// The right-click menu, open at this point (on screen).
    menu: Option<Pos2>,
}

impl FileTreeView {
    pub fn new(tree: FileTree, id: impl Into<String>) -> Self {
        FileTreeView {
            tree,
            rows: Default::default(),
            id: id.into(),
            double_click_opens: false,
            priorities: false,
            renames: false,
            rename: None,
            marked: HashSet::new(),
            anchor: None,
            menu: None,
        }
    }

    /// Another tree in the same place (a layout or name changed): the search goes on.
    pub fn replace(&mut self, mut tree: FileTree) {
        tree.query = std::mem::take(&mut self.tree.query);
        tree.apply_query();
        self.tree = tree;
        self.rows = Default::default();
        self.marked.clear();
        self.anchor = None;
        self.menu = None;
    }

    /// The search row at English (`x`, `y`), `w` wide, 21 high, in a window whose origin is `o`.
    pub fn search(&mut self, ui: &mut Ui, o: egui::Pos2, x: f32, y: f32, w: f32, enabled: bool) {
        let p = ui.painter().clone();
        let ink = if enabled {
            winui::TEXT()
        } else {
            winui::TEXT_DISABLED()
        };
        // i18n: the label before a search box
        let label = crate::i18n::t("Search:");
        text(&p, o.x + x, o.y + y + 14.0, label, ink);
        let box_x = x + winui::text_width(&p, label) + 8.0;
        // What it shows, after the box: as wide as it needs, the box keeps 160 at least.
        let (status, color) = if self.tree.query_invalid() {
            (crate::filematch::invalid_text().to_owned(), winui::ERROR())
        } else if self.tree.filtering() {
            let n = self.tree.matching();
            (
                crate::i18n::tn(n, "{n} file matches", "{n} files match"),
                winui::MUTED(),
            )
        } else {
            (String::new(), winui::MUTED())
        };
        let room = (x + w - box_x - 160.0).max(0.0);
        let status_w = if status.is_empty() {
            0.0
        } else {
            (winui::text_width(&p, &status) + 12.0).min(room)
        };
        let field = r(o, box_x, y, x + w - box_x - status_w, 21.0);
        let before = self.tree.query.clone();
        let resp = winui::edit(ui, field, &mut self.tree.query, enabled, false);
        // Escape in a box with a search clears it (the window's Escape closes it otherwise).
        if enabled
            && !self.tree.query.is_empty()
            && (resp.has_focus() || resp.lost_focus())
            && winui::take_key(ui, egui::Key::Escape)
        {
            self.tree.query.clear();
            resp.request_focus();
        }
        if self.tree.query.is_empty() && !resp.has_focus() {
            let ef = winui::rect(field);
            winui::fit(
                ui,
                &p,
                ef.left() + 5.0,
                winui::baseline_in(ef.top(), ef.height()),
                crate::filematch::hint(),
                winui::MUTED(),
                ef.right() - 4.0,
                ("file-search-hint", &self.id),
            );
        }
        let _ = resp.on_hover_text(crate::filematch::help());
        if self.tree.query != before {
            self.tree.apply_query();
            // The rows are others now: from the top, nothing selected.
            self.rows.first = 0;
            self.rows.selected = None;
            self.marked.clear();
        }
        if !status.is_empty() {
            let (rect, cut) = winui::text_fit(
                &p,
                o.x + x + w - status_w + 8.0,
                o.y + y + 14.0,
                &status,
                color,
                o.x + x + w,
            );
            if cut {
                winui::full_on_hover(ui, rect, "file-search-status", &status);
            }
        }
    }

    /// Select all / Select none, or while filtering Select these / Leave these out, from English
    /// `x` at `y` in a window whose origin is `o`. Where they end (English x).
    pub fn buttons(&mut self, ui: &mut Ui, o: egui::Pos2, x: f32, y: f32, enabled: bool) -> f32 {
        let p = ui.painter().clone();
        let filtering = self.tree.filtering();
        let labels = if filtering {
            [
                // i18n: a torrent's files: a button that chooses every file the search shows
                "Select these",
                // i18n: a torrent's files: a button that leaves out every file the search shows
                "Leave these out",
            ]
        } else {
            ["Select all", "Select none"]
        };
        let enabled = enabled && (!filtering || self.tree.matching() > 0);
        let kind = if enabled {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let [a, b] = winui::buttons_from_left(
            &p,
            x,
            6.0,
            &[(labels[0], 90.0), (labels[1], 90.0)],
            160.0,
        )[..] else {
            unreachable!("two buttons")
        };
        if winui::button(ui, r(o, a.0, y, a.1, 21.0), labels[0], kind, false, None).clicked() {
            if filtering {
                self.tree.set_matching(true);
            } else {
                self.tree.select_all();
            }
        }
        if winui::button(ui, r(o, b.0, y, b.1, 21.0), labels[1], kind, false, None).clicked() {
            if filtering {
                self.tree.set_matching(false);
            } else {
                self.tree.select_none();
            }
        }
        b.0 + b.1
    }

    /// The list's frame and column titles in `list` (on screen): the shared table's header
    /// (columns.rs, #3000), Name, Size, the window's own column if it has one and Priority last
    /// when `priorities`; its borders resize, a double-click fits a column to `tree`'s rows,
    /// and the widths are kept. Returns the rect under the titles (on screen), for the rows or a
    /// window's own state (a spinner, an empty list), and each column's left edge and border
    /// (English) for [`Self::list`].
    pub fn frame(
        ui: &Ui,
        list: Rect,
        extra: Option<&Column>,
        priorities: bool,
        tree: Option<&FileTree>,
    ) -> (Rect, Vec<(f32, f32)>) {
        let p = ui.painter().clone();
        winui::solid(&p, list, winui::FIELD_EDGE());
        // Laid out in English (`list` comes on screen); each part made where it is on screen.
        let list = winui::rect(list);
        let inner = list.shrink(1.0);
        p.rect_filled(winui::rect(inner), 0.0, winui::FIELD());
        let head = Rect::from_min_size(inner.min, vec2(inner.width(), HEAD));
        let mut titles = vec![
            // Column title: file name.
            crate::i18n::t("Name"),
            // i18n: column title: file size
            crate::i18n::t("Size"),
        ];
        // Size 96 wide, Priority as wide as its widest value; the last column over the scroll
        // bar's 16 too, Name what is left.
        let mut defaults = vec![0.0, 96.0];
        if let Some(c) = extra {
            titles.push(c.title);
            defaults.push(c.width);
        }
        if priorities {
            // i18n: column title in a torrent's files: each file's download priority (Maximum, High, Normal, Skip)
            titles.push(crate::i18n::t("Priority"));
            defaults.push(priority_width(&p));
        }
        if let Some(last) = defaults.last_mut() {
            *last += 16.0;
        }
        defaults[0] = head.width() - defaults[1..].iter().sum::<f32>();
        let prio_col = 2 + usize::from(extra.is_some());
        let cols = crate::columns::Table {
            // A table with other columns keeps its widths apart.
            key: match (extra.is_some(), priorities) {
                (true, true) => "file-tree-progress-priority",
                (true, false) => "file-tree-progress",
                (false, true) => "file-tree-priority",
                (false, false) => "file-tree",
            },
            head,
            titles: &titles,
            defaults: &defaults,
        }
        .show(ui, |c| {
            let Some(tree) = tree else {
                return defaults[c];
            };
            let rows = tree.last_rows();
            let cells: Vec<(f32, String)> = rows
                .iter()
                .map(|&m| match c {
                    // After its arrow, box and icon.
                    0 => (
                        6.0 + 16.0 * f32::from(tree.depth(m)) + 35.0 + crate::fileicons::INDENT,
                        crate::i18n::isolate(tree.name(m)),
                    ),
                    1 => (8.0, crate::dialogs::dialog_size(tree.counts(m).1)),
                    c if priorities && c == prio_col => {
                        (8.0, priority_label(tree.priority(m)).to_string())
                    }
                    _ => (
                        8.0,
                        match (extra, tree.file(m)) {
                            (Some(e), Some(i)) => (e.cell)(i, tree.tri(m) == Tri::All),
                            _ => String::new(),
                        },
                    ),
                })
                .collect();
            cells
                .iter()
                .map(|(lead, t)| crate::columns::fit_texts(&p, "", *lead, [t.as_str()]))
                .fold(
                    crate::columns::fit_texts(&p, titles[c], 0.0, std::iter::empty()),
                    f32::max,
                )
        });
        let body = winui::rect(Rect::from_min_max(
            pos2(inner.left(), head.bottom()),
            inner.max,
        ));
        (body, cols)
    }

    /// The rows in `body` (on screen, from [`FileTreeView::frame`]). A file double-clicked when
    /// [`FileTreeView::double_click_opens`]: its index in the torrent.
    pub fn list(
        &mut self,
        ui: &mut Ui,
        body: Rect,
        extra: Option<&Column>,
        cols: &[(f32, f32)],
    ) -> Option<usize> {
        self.tree.rows();
        // The picked rows that still show (a folder closed: those in it go); none, the
        // focused row.
        {
            let rows = self.tree.last_rows();
            if !self.marked.is_empty() {
                let here: HashSet<u32> = rows.iter().copied().collect();
                self.marked.retain(|m| here.contains(m));
            }
            if self.marked.is_empty()
                && let Some(s) = self.rows.selected.filter(|s| *s < rows.len())
            {
                self.marked.insert(rows[s]);
            }
        }
        // Priority's column in `cols`: after Size and the window's own one.
        let prio_col = 2 + usize::from(extra.is_some());
        let show_priorities = self.priorities;
        let marked = &self.marked;
        let tree = &self.tree;
        let rows = tree.last_rows();
        // What a screen reader calls the tree (its rows carry each file's name).
        self.rows.name = crate::i18n::t("Files");
        let mut toggle = None;
        let mut flip_open = None;
        let id = self.id.as_str();
        // The shared row list over the body (its frame on the list's): a click selects, the
        // box, Space or a double-click on a file ticks, a double-click or the arrow opens a
        // folder, Right / Left open and close the selected one.
        let ev = winui::row_list(
            ui,
            ("file-tree", id),
            winui::rect(winui::rect(body).expand(1.0)),
            rows.len(),
            ROW,
            &mut self.rows,
            |ui, clip, k, row, look| {
                let m = rows[k];
                let top = row.top();
                // Painted as selected exactly when picked: Ctrl / Shift picks too, and not the
                // focused row a Ctrl-click dropped.
                let picked = marked.contains(&m);
                if picked && !look.selected {
                    clip.rect_filled(winui::rect(row), 0.0, winui::ROW_SELECTED());
                    look.ink = winui::SELECTION_TEXT();
                    look.selected = true;
                } else if look.selected && !picked {
                    clip.rect_filled(winui::rect(row), 0.0, winui::FIELD());
                    look.ink = winui::TEXT();
                    look.selected = false;
                }
                let x = row.left() + 6.0 + 16.0 * f32::from(tree.depth(m));
                let file = tree.file(m);
                let name = tree.name(m);
                if file.is_none() {
                    let arrow = Rect::from_min_size(pos2(x, top), vec2(14.0, ROW));
                    let ar = ui.interact(
                        winui::rect(arrow),
                        egui::Id::unique(("file-tree-arrow", id, m)),
                        winui::pointer_only(),
                    );
                    if ar.clicked() {
                        flip_open = Some(m);
                    }
                    winui::tree_expander(clip, pos2(x + 4.0, top + 5.0), tree.is_open(m));
                }
                let state = tree.tri(m);
                let glyph = pos2(x + 16.0, top + 2.0);
                let mut on = state == Tri::All;
                let (_, bytes, _, _) = tree.counts(m);
                let size = crate::dialogs::dialog_size(bytes);
                look.name = if show_priorities {
                    format!("{name}, {size}, {}", priority_label(tree.priority(m)))
                } else {
                    format!("{name}, {size}")
                };
                if winui::row_check(ui, clip, glyph, &mut on, name, ("file-tree-node", id, m)) {
                    toggle = Some(m);
                }
                if state == Tri::Some {
                    winui::row_check_mixed(clip, glyph);
                }
                // Each cell cut to its own column; a right-aligned one 8 px short of its border
                // (or of the scroll bar).
                let cell = |c: usize| {
                    let (x0, x1) = cols.get(c).copied().unwrap_or((row.left(), row.right()));
                    let clip = clip.with_clip_rect(
                        winui::rect(Rect::from_min_max(pos2(x0, top), pos2(x1, top + ROW)))
                            .intersect(clip.clip_rect()),
                    );
                    (clip, x1.min(row.right()) - 8.0)
                };
                if show_priorities {
                    let prio = tree.priority(m);
                    let ink = if prio == Some(FilePriority::Skip) && !look.selected {
                        winui::MUTED()
                    } else {
                        look.ink
                    };
                    let (clip, right) = cell(prio_col);
                    winui::text_right(&clip, right, top + 12.0, priority_label(prio), ink);
                }
                if let Some(c) = extra
                    && let Some(i) = file
                {
                    let s = (c.cell)(i, state == Tri::All);
                    let (clip, right) = cell(2);
                    winui::text_right(&clip, right, top + 12.0, &s, look.ink);
                }
                // The file's type icon (a folder's for a folder), then its name.
                let kind = match file {
                    None => crate::fileicons::Kind::Folder,
                    Some(_) => crate::fileicons::Kind::File(name),
                };
                crate::fileicons::paint_at(
                    ui,
                    clip,
                    kind,
                    pos2(glyph.x + 19.0, top + (ROW - 16.0) / 2.0),
                    16.0,
                );
                let left = glyph.x + 19.0 + crate::fileicons::INDENT;
                // A name keeps its own direction (cut inside its isolate), whole on hover.
                let shown = crate::i18n::isolate(name);
                let max = cols.first().map_or(row.right(), |c| c.1) - 3.0;
                winui::fit(
                    ui,
                    clip,
                    left,
                    top + 12.0,
                    &shown,
                    look.ink,
                    max,
                    ("file-tree-name", id, m),
                );
                let size_color = if file.is_none() && !look.selected {
                    winui::MUTED()
                } else {
                    look.ink
                };
                let (size_clip, right) = cell(1);
                winui::text_right(&size_clip, right, top + 12.0, &size, size_color);
            },
        );
        let rows = rows.to_vec();
        // Ctrl-click adds or drops a row, Shift-click (and Shift with the arrows) picks a run,
        // Ctrl+A picks them all, as in the download list; as the click had them, even in a slow
        // frame (#1734).
        let mods = crate::list::click_modifiers(ui);
        if let Some(k) = ev.clicked.or(ev.picked.filter(|_| ev.context.is_none())) {
            let at = rows[k];
            if mods.shift {
                let a = self
                    .anchor
                    .and_then(|a| rows.iter().position(|r| *r == a))
                    .unwrap_or(k);
                self.marked = rows[a.min(k)..=a.max(k)].iter().copied().collect();
            } else if mods.command && ev.clicked.is_some() {
                if !self.marked.remove(&at) {
                    self.marked.insert(at);
                }
                self.anchor = Some(at);
            } else {
                self.marked = [at].into();
                self.anchor = Some(at);
            }
        }
        if ev.focused && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
            self.marked = rows.iter().copied().collect();
        }
        if self.priorities {
            // A right-click on a row that isn't picked picks it alone; the menu acts on the
            // picked.
            if let Some((k, at)) = ev.context {
                if !self.marked.contains(&rows[k]) {
                    self.marked = [rows[k]].into();
                    self.anchor = Some(rows[k]);
                }
                self.menu = Some(at);
            }
            // The same menu from the keys (the Menu key, Shift+F10), under the focused row.
            if ev.focused
                && self.menu.is_none()
                && let Some(s) = self.rows.selected.filter(|s| *s < rows.len())
                && ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
                        || i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
                })
            {
                let body = winui::rect(body);
                let top = body.top() + s.saturating_sub(self.rows.first) as f32 * ROW;
                let under = winui::rect(Rect::from_min_size(
                    pos2(body.left() + 40.0, top),
                    vec2(1.0, ROW),
                ));
                self.menu = Some(if winui::rtl() {
                    under.right_bottom()
                } else {
                    under.left_bottom()
                });
            }
        }
        let picked = self.picked(&rows);
        // F2 renames the focused row, as in a file manager.
        if self.renames
            && ev.focused
            && self.menu.is_none()
            && let Some(s) = self.rows.selected.filter(|s| *s < rows.len())
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2))
        {
            self.rename = Some(rows[s]);
        }
        if let Some(at) = self.menu {
            let current = self.tree.priority_of(&picked);
            let any = !picked.is_empty();
            let mut entries: Vec<MenuEntry<Pick>> = FilePriority::ALL
                .iter()
                .map(|&p| {
                    MenuEntry::Radio(menu_label(p), Pick::Priority(p), any, current == Some(p))
                })
                .collect();
            if self.renames {
                entries.push(MenuEntry::Sep);
                entries.push(MenuEntry::Item(
                    // i18n: a torrent's files, right-click menu: rename the highlighted file or folder (on the disk too); F2
                    crate::i18n::mark("&Rename..."),
                    Pick::Rename,
                    picked.len() == 1,
                    false,
                ));
            }
            match crate::chrome::popup(
                ui.ctx(),
                MenuKind::Context,
                "file-tree-menu",
                at,
                &entries,
                &|c| (*c == Pick::Rename).then_some("F2"),
            ) {
                PopupResult::Open | PopupResult::Neighbor(_) => {}
                PopupResult::Chosen(Pick::Priority(p)) => {
                    self.tree.set_priority(&picked, p);
                    self.menu = None;
                }
                PopupResult::Chosen(Pick::Rename) => {
                    self.rename = picked.first().copied();
                    self.menu = None;
                }
                PopupResult::Dismissed => self.menu = None,
            }
        }
        let tree = &self.tree;
        let mut open_file = None;
        if let Some(k) = ev.double_clicked {
            let m = rows[k];
            match tree.file(m) {
                None => flip_open = Some(m),
                Some(i) if self.double_click_opens => open_file = Some(i),
                Some(_) => toggle = Some(m),
            }
        }
        // Space on one of several picked rows ticks (or unticks) them all.
        let space_on_picked = ev
            .space
            .is_some_and(|k| picked.len() > 1 && picked.contains(&rows[k]));
        if space_on_picked {
            self.tree.toggle_picked(&picked);
        } else if let Some(k) = ev.space {
            toggle = Some(rows[k]);
        }
        let tree = &self.tree;
        if ev.focused {
            self.rows
                .type_to(ui, &self.id, rows.len(), |k| tree.name(rows[k]).to_owned());
        }
        // Right opens the selected folder, Left closes it.
        if ev.focused
            && let Some(k) = self.rows.selected.filter(|k| *k < rows.len())
            && tree.file(rows[k]).is_none()
        {
            let m = rows[k];
            let open = tree.is_open(m);
            if (winui::take_key(ui, egui::Key::ArrowRight) && !open)
                || (winui::take_key(ui, egui::Key::ArrowLeft) && open)
            {
                flip_open = Some(m);
            }
        }
        if let Some(m) = flip_open {
            self.tree.toggle_open(m);
        }
        if let Some(m) = toggle {
            self.tree.toggle(m);
        }
        open_file
    }

    /// The row (node) Rename was asked for on, once.
    pub fn take_rename(&mut self) -> Option<u32> {
        self.rename.take()
    }

    /// The picked rows in the list's order.
    fn picked(&self, rows: &[u32]) -> Vec<u32> {
        rows.iter()
            .copied()
            .filter(|m| self.marked.contains(m))
            .collect()
    }
}

/// What the right-click menu does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    Priority(FilePriority),
    Rename,
}

/// A priority in the right-click menu, its mnemonic marked.
fn menu_label(p: FilePriority) -> &'static str {
    match p {
        // i18n: a torrent's files, right-click menu: give the highlighted files (and folders) the highest download priority
        FilePriority::Maximum => crate::i18n::mark("Ma&ximum"),
        // i18n: a torrent's files, right-click menu: give the highlighted files (and folders) a high download priority
        FilePriority::High => crate::i18n::mark("&High"),
        // i18n: a torrent's files, right-click menu: give the highlighted files (and folders) the usual download priority
        FilePriority::Normal => crate::i18n::mark("&Normal"),
        // i18n: a torrent's files, right-click menu: don't download the highlighted files (untick them)
        FilePriority::Skip => crate::i18n::mark("&Skip"),
    }
}

/// The Priority column's width: its widest value in this language (and the title), spaced.
fn priority_width(p: &egui::Painter) -> f32 {
    let values = [
        Some(FilePriority::Maximum),
        Some(FilePriority::High),
        Some(FilePriority::Normal),
        Some(FilePriority::Skip),
        None,
    ];
    let widest = values
        .into_iter()
        .map(|v| winui::text_width(p, priority_label(v)))
        .chain([winui::text_width(p, crate::i18n::t("Priority"))])
        .fold(0.0, f32::max);
    widest + 14.0
}
