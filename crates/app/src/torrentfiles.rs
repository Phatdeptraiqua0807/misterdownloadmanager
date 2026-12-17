//! File list for any torrent, including ones no longer held in the torrent session.
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

use crate::{
    dialogs::{self, Outcome},
    model::{Item, Status},
    winui::{self, ButtonKind, LIGHT_BG, r},
};

type FileRow = (usize, mdm_torrent::FileEntry, bool, u64);

/// What Torrent → Files... changed, applied once a change: the files chosen (files, all of
/// them, bytes), and the files' priorities (#2738; `TorrentSpec::priorities`).
#[derive(Debug, Default, PartialEq)]
pub struct FilesChange {
    pub chosen: Option<(Vec<usize>, bool, u64)>,
    pub priorities: Option<Vec<u8>>,
    /// Rename (#2738): part `depth` of file `index`'s path becomes the name
    /// (`torrents::Act::Rename`).
    pub rename: Option<(usize, usize, String)>,
}
type FileSnapshot = (
    Vec<mdm_torrent::FileEntry>,
    Option<Vec<usize>>,
    Option<Vec<u64>>,
);

enum FileLoad {
    Loading(Receiver<Option<Vec<FileRow>>>),
    Ready,
    Unavailable,
}

impl FileLoad {
    fn status(&self) -> Option<&'static str> {
        match self {
            Self::Loading(_) => Some(crate::i18n::t("Loading torrent files...")),
            Self::Unavailable => Some(crate::i18n::t("Torrent files could not be read.")),
            Self::Ready => None,
        }
    }
}

pub struct TorrentFiles {
    pub id: u64,
    rows: Vec<FileRow>,
    load: FileLoad,
    base: PathBuf,
    complete: bool,
    pending: Option<FilesChange>,
    /// The files' priorities as saved (`TorrentSpec::priorities`), for the tree when it is made.
    levels: Vec<u8>,
    /// The torrent's name, and how many files and bytes it holds (the window's first line).
    heading: String,
    /// On a phone: the files as a folder tree (phonefiletree.rs), made once they are read.
    tree: Option<crate::phonefiletree::FileTree>,
    /// On the desktop: the same tree with its search (filetreeview.rs), made once they are read.
    view: Option<crate::filetreeview::FileTreeView>,
    /// Read the files again (a rename was done): set by the app.
    pub reload: bool,
    /// What reading them again takes.
    source: Source,
    /// The new name asked for, while Rename's box is open.
    renaming: Option<RenameBox>,
    /// `/show torrent-files:rename[:<name>]`: Rename's box on the first row once the files are
    /// read, and with a name (off the screens only), that name given at once.
    asked: Option<Option<String>>,
}

/// Where the files are read from, again after a rename.
struct Source {
    host: crate::torrents::Host,
    rt: tokio::runtime::Handle,
    hash: String,
    chosen: Option<Vec<usize>>,
}

/// Rename's box (#2738): the new name of a file or folder inside the torrent, checked as it is
/// typed against the torrent's other files (`rename_plugin::plan`).
struct RenameBox {
    index: usize,
    depth: usize,
    /// Its name now.
    old: String,
    text: String,
    error: Option<String>,
    focused: bool,
    /// OK at once (`/show torrent-files:rename:<name>`, off the screens).
    auto: bool,
}

impl TorrentFiles {
    pub fn new(
        item: &Item,
        host: &crate::torrents::Host,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) -> Option<Self> {
        let spec = item.torrent.as_ref()?;
        let root = spec.folder.clone();
        let complete = item.status == Status::Complete;
        let source = Source {
            host: host.clone(),
            rt: rt.clone(),
            hash: spec.hash.clone(),
            chosen: spec.files.clone(),
        };
        Some(Self {
            id: item.id,
            heading: item.file_name.clone(),
            rows: Vec::new(),
            load: load(&source, &root, complete, ctx),
            base: root,
            complete,
            pending: None,
            levels: spec.priorities.clone(),
            tree: None,
            view: None,
            reload: false,
            source,
            renaming: None,
            asked: None,
        })
    }

    /// `/show torrent-files:rename[:<name>]` (the screenshots, and a rename made without the
    /// keyboard off the screens): Rename's box on the list's first row once it is read.
    pub fn ask_rename(&mut self, name: Option<String>) {
        self.asked = Some(name.filter(|_| crate::offscreen()));
    }

    fn poll_load(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.reload) && matches!(self.load, FileLoad::Ready) {
            self.load = load(&self.source, &self.base, self.complete, ctx);
        }
        let FileLoad::Loading(rx) = &self.load else {
            return;
        };
        match rx.try_recv() {
            Ok(Some(rows)) => {
                // Read again: the same tree at the new names, its search and the chosen kept.
                let again = !self.rows.is_empty();
                if !again {
                    let total = rows.iter().map(|row| row.1.size).sum();
                    self.heading = format!(
                        "{}  ({}, {})",
                        self.heading,
                        crate::i18n::tn(rows.len() as u64, "{n} file", "{n} files"),
                        crate::model::size(total)
                    );
                }
                if again {
                    for row in &mut self.rows {
                        if let Some(r) = rows.iter().find(|r| r.0 == row.0) {
                            row.1 = r.1.clone();
                        }
                    }
                    if let Some(view) = &mut self.view {
                        let levels = view.tree.priorities();
                        let mut tree = phone_tree(&self.rows, &levels);
                        tree.open_to(2);
                        view.replace(tree);
                    }
                    if let Some(tree) = &mut self.tree {
                        let levels = tree.priorities();
                        *tree = phone_tree(&self.rows, &levels);
                        tree.renames = self.rows.len() > 1;
                    }
                } else {
                    self.rows = rows;
                }
                self.load = FileLoad::Ready;
            }
            Ok(None) | Err(TryRecvError::Disconnected) => self.load = FileLoad::Unavailable,
            Err(TryRecvError::Empty) => {}
        }
    }

    pub fn take_selection(&mut self) -> Option<FilesChange> {
        self.pending.take()
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Option<FilesChange>> {
        self.poll_load(ctx);
        let renamed = self.show_rename(ctx);
        // A phone: a page of rows, a switch each (phone.rs).
        if crate::app::phone::active(ctx) {
            let out = self.phone_show(ctx);
            if let Some(rename) = renamed {
                self.pending.get_or_insert_with(FilesChange::default).rename = Some(rename);
            }
            return out;
        }
        let mut changed = None;
        let outcome = dialogs::window(
            ctx,
            &format!("torrent-files-{}", self.id),
            // i18n: title of the separate window listing a torrent's files
            "Torrent files",
            [
                548.0,
                430.0 + crate::app::phone::phone_buttons_extra(ctx, 2),
            ],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                winui::select_fit(
                    ui,
                    o.x + 18.0,
                    o.y + 24.0,
                    &self.heading,
                    winui::TEXT(),
                    o.x + 528.0,
                    false,
                    "torrent-files-heading",
                );
                if let Some(status) = self.load.status() {
                    winui::text_fit(
                        &p,
                        o.x + 18.0,
                        o.y + 62.0,
                        status,
                        winui::TEXT(),
                        o.x + 528.0,
                    );
                    let close_at = r(o, 458.0, 407.0, 72.0, 22.0);
                    let close =
                        winui::button(ui, close_at, "Close", ButtonKind::Normal, false, None)
                            .clicked();
                    return if close || winui::escape_pressed(ui) {
                        Outcome::Closed
                    } else {
                        Outcome::Open
                    };
                }
                // The files as a tree (filetreeview.rs): the search over it, the tree with each
                // file's progress, Select all / none (or these, while searching).
                let id = self.id;
                let view = self.view.get_or_insert_with(|| {
                    let mut view = crate::filetreeview::FileTreeView::new(
                        phone_tree(&self.rows, &self.levels),
                        format!("torrent-files-{id}"),
                    );
                    view.tree.open_to(2);
                    view.priorities = true;
                    // A torrent of one file keeps its name (Move/Rename says why).
                    view.renames = self.rows.len() > 1;
                    view
                });
                view.double_click_opens = self.complete;
                view.search(ui, o, 18.0, 40.0, 510.0, self.rows.len() > 1);
                let rows = &self.rows;
                let cell = |i: usize, on: bool| file_state(rows, i, on);
                let done = crate::filetreeview::Column {
                    // i18n: column title in a torrent's files: how much of each file is downloaded
                    title: crate::i18n::t("Done"),
                    width: 80.0,
                    cell: &cell,
                };
                let list = r(o, 18.0, 67.0, 510.0, 293.0);
                let (body, cols) = crate::filetreeview::FileTreeView::frame(
                    ui,
                    list,
                    Some(&done),
                    true,
                    Some(&view.tree),
                );
                let opened = view.list(ui, body, Some(&done), &cols);
                let end = view.buttons(ui, o, 18.0, 368.0, true);
                // What an action had to keep (one file stays chosen).
                if let Some(note) = view.tree.note() {
                    let (rect, cut) = winui::text_fit(
                        &p,
                        o.x + end + 12.0,
                        o.y + 382.0,
                        note,
                        winui::MUTED(),
                        o.x + 528.0,
                    );
                    if cut {
                        winui::full_on_hover(ui, rect, "torrent-files-note", note);
                    }
                }
                if let Some(i) = opened
                    && let Ok(k) = rows.binary_search_by_key(&i, |r| r.0)
                {
                    dialogs::open_file(&self.base.join(&rows[k].1.path));
                }
                changed = phone_update(&mut view.tree, &mut self.rows);
                if let Some(name) = self.asked.take()
                    && let Some(&m) = view.tree.rows().first()
                    && let Some(index) = view.tree.a_file_in(m)
                {
                    let mut b =
                        RenameBox::new(index, usize::from(view.tree.depth(m)), view.tree.name(m));
                    if let Some(name) = name {
                        b.text = name;
                        b.auto = true;
                    }
                    self.renaming = Some(b);
                }
                if let Some(m) = view.take_rename()
                    && let Some(index) = view.tree.a_file_in(m)
                {
                    self.renaming = Some(RenameBox::new(
                        index,
                        usize::from(view.tree.depth(m)),
                        view.tree.name(m),
                    ));
                }
                // A phone: big buttons across the page (drawn to fit, as the table is).
                let (open_r, folder_r, close_r) = if crate::app::phone::active(ui.ctx()) {
                    let (b, _) = crate::app::phone::button_rects(o, 407.0, 548.0, 3, false);
                    (b[0], b[1], b[2])
                } else {
                    let (open_at, folder_at, close_at) = (18.0, 380.0, 458.0);
                    (
                        r(o, open_at, 407.0, 75.0, 22.0),
                        r(o, folder_at, 407.0, 75.0, 22.0),
                        r(o, close_at, 407.0, 72.0, 22.0),
                    )
                };
                let open = winui::button(
                    ui,
                    open_r,
                    "Open",
                    // Nothing says which of several files: those open by a double click.
                    if self.complete && self.rows.len() == 1 {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                    None,
                )
                .clicked();
                if open
                    && self.complete
                    && self.rows.len() == 1
                    && let Some((_, f, _, _)) = self.rows.first()
                {
                    dialogs::open_file(&self.base.join(&f.path));
                }
                if winui::button(
                    ui,
                    folder_r,
                    // i18n: button that opens the torrent's containing folder in the file manager
                    "Open folder",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked()
                {
                    dialogs::show_in_folder(&self.base);
                }
                let close = winui::button(
                    ui,
                    close_r,
                    // i18n: button that closes the torrent file list window
                    "Close",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if winui::escape_pressed(ui) || close {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        if let Some(rename) = renamed {
            changed.get_or_insert_with(FilesChange::default).rename = Some(rename);
        }
        match outcome {
            Outcome::Open => {
                self.pending = changed;
                Outcome::Open
            }
            Outcome::Closed => Outcome::Closed,
            Outcome::Done(()) => Outcome::Done(None),
        }
    }

    /// Rename's box over the window, while it is open (#2738): the name, OK and Cancel. OK
    /// gives the rename (index, depth, new name) once the name is one the torrent can take;
    /// the same name closes it.
    fn show_rename(&mut self, ctx: &egui::Context) -> Option<(usize, usize, String)> {
        let rows = &self.rows;
        let b = self.renaming.as_mut()?;
        let out = if crate::app::phone::active(ctx) {
            phone_rename(ctx, self.id, b, rows)
        } else {
            let w = 420.0;
            dialogs::window(
                ctx,
                &format!("torrent-rename-{}", self.id),
                // i18n: title of the box that renames a file or folder inside a torrent (Torrent → Files..., right-click → Rename...)
                "Rename",
                [w, 150.0],
                false,
                winui::BG(),
                |ui, o| {
                    let p = ui.painter().clone();
                    let prompt = crate::i18n::fmt(
                        // i18n: Rename inside a torrent: above the box; {name} the file's or folder's name now. On the disk too, while it downloads or shares
                        crate::i18n::t("New name for {name}:"),
                        &[("name", &crate::i18n::isolate(&b.old))],
                    );
                    winui::fit(
                        ui,
                        &p,
                        o.x + 14.0,
                        o.y + 24.0,
                        &prompt,
                        winui::TEXT(),
                        o.x + w - 14.0,
                        "torrent-rename-prompt",
                    );
                    let before = b.text.clone();
                    let field = winui::edit(
                        ui,
                        r(o, 14.0, 34.0, w - 28.0, 23.0),
                        &mut b.text,
                        true,
                        false,
                    );
                    if !std::mem::replace(&mut b.focused, true) {
                        field.request_focus();
                    }
                    if b.text != before {
                        b.error = None;
                    }
                    let (line, color) = match &b.error {
                        Some(e) => (e.clone(), winui::ERROR()),
                        None => (
                            // i18n: Rename inside a torrent: under the box
                            crate::i18n::t("Renamed on the disk too; the torrent goes on sharing it under the new name.").to_owned(),
                            winui::MUTED(),
                        ),
                    };
                    let mark = crate::icons::Mark::of_ink(color);
                    let x = winui::note_mark(ui, &p, o.x + 14.0, o.y + 78.0, mark);
                    winui::paragraph(&p, x, o.y + 78.0, &line, color, o.x + w - 14.0, 14.0);
                    let ok = winui::button(
                        ui,
                        r(o, w - 174.0, 116.0, 77.0, 21.0),
                        "OK",
                        ButtonKind::Default,
                        false,
                        None,
                    )
                    .clicked()
                        || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    let ok = ok || std::mem::take(&mut b.auto);
                    let cancel = winui::button(
                        ui,
                        r(o, w - 91.0, 116.0, 77.0, 21.0),
                        "Cancel",
                        ButtonKind::Normal,
                        false,
                        None,
                    )
                    .clicked();
                    if cancel || winui::escape_pressed(ui) {
                        Outcome::Closed
                    } else if ok {
                        match b.check(rows) {
                            Ok(true) => {
                                Outcome::Done(Some((b.index, b.depth, b.text.trim().to_owned())))
                            }
                            Ok(false) => Outcome::Done(None),
                            Err(e) => {
                                b.error = Some(e);
                                Outcome::Open
                            }
                        }
                    } else {
                        Outcome::Open
                    }
                },
            )
        };
        match out {
            Outcome::Open => None,
            Outcome::Closed => {
                self.renaming = None;
                None
            }
            Outcome::Done(rename) => {
                self.renaming = None;
                rename
            }
        }
    }

    /// The phone's Torrent files: a page with the torrent's name and size, Open folder (and Open
    /// for a finished one-file torrent), then its files as a folder tree (phonefiletree.rs:
    /// a search, kinds, Select all / none / Invert, a check per folder and file, a file's size
    /// and how far it is, or Skipped, and each one's priority), what is chosen in a bar at the
    /// bottom. A change applies at once, one update an action (one file always stays). Back
    /// closes it.
    fn phone_show(&mut self, ctx: &egui::Context) -> Outcome<Option<FilesChange>> {
        use crate::app::phone::Ico;
        use crate::phonefiletree as files;
        use crate::phonekit::{self as kit, Row};
        let key = format!("torrent-files-{}", self.id);
        crate::crash::window(&key);
        let rid = |s: &str| egui::Id::unique(("phone-torrent-files", self.id, s));
        if self.tree.is_none() && matches!(self.load, FileLoad::Ready) {
            let mut tree = phone_tree(&self.rows, &self.levels);
            // A torrent of one file keeps its name.
            tree.renames = self.rows.len() > 1;
            self.tree = Some(tree);
        }
        let (rows, base, complete) = (&self.rows, &self.base, self.complete);
        let summary = |i: usize, on: bool| file_summary(rows, i, on);
        let bar_h = if self.tree.is_some() {
            files::bar_h()
        } else {
            0.0
        };
        let tree = std::cell::RefCell::new(self.tree.as_mut());
        let (_, _, back) = kit::page_plain_footer(
            ctx,
            egui::Id::unique(("phone-torrent-files-page", self.id)),
            crate::i18n::t("Torrent files"),
            false,
            |ui| {
                kit::info_row(ui, crate::i18n::t("Torrent files"), &self.heading, None);
                if let Some(status) = self.load.status() {
                    kit::info_row(ui, crate::i18n::t("Status"), status, None);
                    return;
                }
                if complete && rows.len() == 1 {
                    let r = Row::new(crate::i18n::t("Open")).icon(Ico::File);
                    if kit::row(ui, rid("open"), &r).clicked()
                        && let Some((_, f, _, _)) = rows.first()
                    {
                        dialogs::open_file(&base.join(&f.path));
                    }
                }
                let r = Row::new(crate::i18n::t("Open folder")).icon(Ico::Folder);
                if kit::row(ui, rid("folder"), &r).clicked() {
                    dialogs::show_in_folder(base);
                }
                kit::divider(ui, 0.0);
                if let Some(tree) = tree.borrow_mut().as_deref_mut() {
                    files::list(ui, rid("tree"), tree, &summary, true);
                }
            },
            bar_h,
            |ui, r| {
                if let Some(tree) = tree.borrow().as_deref() {
                    files::bar(ui, r, tree);
                }
            },
        );
        if let Some(tree) = self.tree.as_mut()
            && let Some(update) = phone_update(tree, &mut self.rows)
        {
            self.pending = Some(update);
        }
        if let Some(tree) = self.tree.as_mut()
            && let Some(m) = tree.take_rename()
            && let Some(index) = tree.a_file_in(m)
        {
            self.renaming = Some(RenameBox::new(
                index,
                usize::from(tree.depth(m)),
                tree.name(m),
            ));
        }
        if back { Outcome::Closed } else { Outcome::Open }
    }
}

/// Read the torrent's files off the window's thread: the session's last reading, or its saved
/// .torrent and piece map.
fn load(src: &Source, folder: &Path, complete: bool, ctx: &egui::Context) -> FileLoad {
    let (tx, rx) = mpsc::channel();
    let (ctx, host, hash, chosen, folder) = (
        ctx.clone(),
        src.host.clone(),
        src.hash.clone(),
        src.chosen.clone(),
        folder.to_owned(),
    );
    src.rt.spawn_blocking(move || {
        // Files renamed inside it are listed at their new paths (#2738).
        crate::torrent_rename::ensure_loaded();
        // Read only the session snapshot, and fall back to disk off the window thread.
        let snapshot = host
            .get()
            .and_then(|t| {
                let (files, chosen, _) = t.seen_files(&hash)?;
                let done = t
                    .seen(&hash)
                    .map(|stats| stats.file_done)
                    .unwrap_or_default();
                Some((files, chosen, Some(done)))
            })
            .or_else(|| {
                let torrent = crate::torrents::torrent_file(&hash)?;
                let map = crate::torrents::state_dir()
                    .map(|d| mdm_torrent::piece_map_file(&d.join("session"), &hash));
                read_snapshot(&torrent, map.as_deref(), chosen)
            });
        let rows = snapshot.map(|snapshot| file_rows(snapshot, &folder, complete));
        if tx.send(rows).is_ok() {
            ctx.request_repaint();
        }
    });
    FileLoad::Loading(rx)
}

impl RenameBox {
    fn new(index: usize, depth: usize, old: &str) -> Self {
        RenameBox {
            index,
            depth,
            old: old.to_owned(),
            text: old.to_owned(),
            error: None,
            focused: false,
            auto: false,
        }
    }

    /// Why the name typed can't be taken, or None (the same name: nothing to do, but fine).
    fn check(&self, rows: &[FileRow]) -> Result<bool, String> {
        let files = entries(rows);
        mdm_torrent::rename_plugin::plan(&files, self.index, self.depth, &self.text)
            .map(|p| !p.moved.is_empty())
            .map_err(|e| crate::torrents::plan_error(&e))
    }
}

/// Rename on a phone: a sheet with the name, as other names are asked for there.
fn phone_rename(
    ctx: &egui::Context,
    id: u64,
    b: &mut RenameBox,
    rows: &[FileRow],
) -> Outcome<Option<(usize, usize, String)>> {
    use crate::phonekit::{self as kit, Form, FormField, FormOut, Keyboard};
    let key = egui::Id::unique(("phone-torrent-rename", id));
    let mut form = ctx
        .data_mut(|d| d.get_temp::<Form>(key.with("form")))
        .unwrap_or_else(|| {
            Form::new(
                kit::no_colon(&crate::i18n::fmt(
                    crate::i18n::t("New name for {name}:"),
                    &[("name", &crate::i18n::isolate(&b.old))],
                )),
                vec![FormField::new(
                    crate::i18n::t("Name"),
                    &b.old,
                    Keyboard::Text,
                )],
                crate::i18n::t("Rename"),
            )
            .note(crate::i18n::t(
                "Renamed on the disk too; the torrent goes on sharing it under the new name.",
            ))
        });
    let out = match kit::form_sheet(ctx, key, &mut form) {
        FormOut::Open | FormOut::Delete => Outcome::Open,
        FormOut::Cancelled => Outcome::Closed,
        FormOut::Done(v) => {
            b.text = v.concat();
            match b.check(rows) {
                Ok(true) => Outcome::Done(Some((b.index, b.depth, b.text.trim().to_owned()))),
                Ok(false) => Outcome::Done(None),
                Err(e) => {
                    form.set_error(0, e);
                    Outcome::Open
                }
            }
        }
    };
    if matches!(out, Outcome::Open) {
        ctx.data_mut(|d| d.insert_temp(key.with("form"), form));
    } else {
        ctx.data_mut(|d| d.remove::<Form>(key.with("form")));
    }
    out
}

/// A torrent's progress window, its Files tab (#2677): the tree Torrent → Files... and Add
/// torrent draw (filetreeview.rs), with the same selection (Ctrl, Shift, Ctrl+A), Space on
/// several rows and the Priority menu, over the rows the window's details give each frame.
/// What is chosen and the priorities come from what the torrent keeps (`TorrentSpec`), so a
/// change made in Torrent → Files... shows here at once, and this tab's in that window.
#[derive(Default)]
pub struct FilesTab {
    view: Option<crate::filetreeview::FileTreeView>,
    /// What the tree shows: each file's index, whether it is chosen, and its level.
    seen: Vec<(usize, bool, u8)>,
}

impl FilesTab {
    /// The tab's list in `list` (on screen) for download `id`, its files `rows` and its saved
    /// `spec`; what the user changed, as Torrent → Files... reports it.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        list: egui::Rect,
        id: u64,
        rows: &[FileRow],
        spec: &crate::torrents::TorrentSpec,
    ) -> Option<FilesChange> {
        let mut rows: Vec<FileRow> = rows.to_vec();
        let wanted = saved_state(&rows, spec.files.as_deref(), &spec.priorities);
        for (row, w) in rows.iter_mut().zip(&wanted) {
            row.2 = w.1;
        }
        if self.view.is_none() || self.seen != wanted {
            let mut tree = phone_tree(&rows, &spec.priorities);
            tree.open_to(2);
            match &mut self.view {
                Some(view) => view.replace(tree),
                None => {
                    let mut view = crate::filetreeview::FileTreeView::new(
                        tree,
                        format!("progress-files-{id}"),
                    );
                    view.priorities = true;
                    self.view = Some(view);
                }
            }
            self.seen = wanted;
        }
        let view = self.view.as_mut()?;
        {
            let cell = |i: usize, on: bool| file_state(&rows, i, on);
            let done = crate::filetreeview::Column {
                // i18n: column title in a torrent's files: how much of each file is downloaded
                title: crate::i18n::t("Done"),
                width: 80.0,
                cell: &cell,
            };
            let (body, cols) = crate::filetreeview::FileTreeView::frame(
                ui,
                list,
                Some(&done),
                true,
                Some(&view.tree),
            );
            view.list(ui, body, Some(&done), &cols);
        }
        let change = phone_update(&mut view.tree, &mut rows)?;
        // The app keeps it now (`App::apply_files_change`), so the next frame's spec says the
        // same and the tree (its picked rows) stays.
        let chosen: Vec<usize> = rows.iter().filter(|r| r.2).map(|r| r.0).collect();
        self.seen = saved_state(&rows, Some(&chosen), &view.tree.priorities());
        Some(change)
    }
}

/// Each row's index, whether `chosen` has it (None: every file) and its level in `levels`
/// (none for a file left out): what a tree over `rows` shows.
fn saved_state(
    rows: &[FileRow],
    chosen: Option<&[usize]>,
    levels: &[u8],
) -> Vec<(usize, bool, u8)> {
    let chosen: Option<std::collections::HashSet<usize>> =
        chosen.map(|c| c.iter().copied().collect());
    rows.iter()
        .map(|r| {
            let on = chosen.as_ref().is_none_or(|c| c.contains(&r.0));
            // As the tree reads it: an unknown level is Maximum.
            let level = if on {
                levels
                    .get(r.0)
                    .map_or(0, |&l| mdm_torrent::FilePriority::of_level(l).level())
            } else {
                0
            };
            (r.0, on, level)
        })
        .collect()
}

/// The torrent's files by their index (padding files and any left out stand as padding), for
/// `rename_plugin::plan`.
fn entries(rows: &[FileRow]) -> Vec<mdm_torrent::FileEntry> {
    let n = rows.iter().map(|r| r.0 + 1).max().unwrap_or(0);
    let mut files = vec![
        mdm_torrent::FileEntry {
            path: PathBuf::new(),
            size: 0,
            padding: true,
        };
        n
    ];
    for (i, f, _, _) in rows {
        files[*i] = f.clone();
    }
    files
}

/// The tree of `rows`, the phone's and the desktop's (padding files are left out when the rows
/// are read), each chosen file with its priority level from `levels`; one file always stays
/// chosen.
fn phone_tree(rows: &[FileRow], levels: &[u8]) -> crate::phonefiletree::FileTree {
    crate::phonefiletree::FileTree::new(
        rows.iter()
            .map(|(i, f, on, _)| crate::phonefiletree::Entry {
                index: *i,
                path: f.path.to_string_lossy().into_owned(),
                size: f.size,
                chosen: *on,
                level: levels.get(*i).copied().unwrap_or(0),
                padding: f.padding,
            }),
        true,
    )
}

/// A file's line under its name on the phone: its size, then how far it is, or Skipped.
fn file_summary(rows: &[FileRow], index: usize, on: bool) -> String {
    let Ok(k) = rows.binary_search_by_key(&index, |r| r.0) else {
        return String::new();
    };
    format!(
        "{} · {}",
        crate::i18n::ltr(&crate::model::size(rows[k].1.size)),
        file_state(rows, index, on)
    )
}

/// How far a file is (its Done column on the desktop), or Skipped.
fn file_state(rows: &[FileRow], index: usize, on: bool) -> String {
    let Ok(k) = rows.binary_search_by_key(&index, |r| r.0) else {
        return String::new();
    };
    let (_, f, _, done) = &rows[k];
    if !on {
        // i18n: status of a torrent file the user chose not to download
        crate::i18n::t("Skipped").to_owned()
    } else {
        crate::i18n::percent(
            if f.size == 0 {
                1.0
            } else {
                *done as f64 / f.size as f64
            },
            1,
        )
    }
}

/// What the tree's last action changed, as the one update it sends: what is chosen (files,
/// all of them, bytes), with `rows` following it, and the priorities; None when nothing
/// changed. A folder of 2,000 files left out (or given a priority) is one update, not 2,000.
fn phone_update(
    tree: &mut crate::phonefiletree::FileTree,
    rows: &mut [FileRow],
) -> Option<FilesChange> {
    let chosen = tree.take_changed().then(|| {
        for row in rows.iter_mut() {
            row.2 = tree.is_chosen(row.0);
        }
        let files = tree.chosen_files();
        let all = files.len() == rows.len();
        let size = tree.chosen().1;
        (files, all, size)
    });
    let priorities = tree.take_priorities_changed().then(|| tree.priorities());
    (chosen.is_some() || priorities.is_some()).then_some(FilesChange {
        chosen,
        priorities,
        rename: None,
    })
}

fn read_snapshot(
    torrent: &Path,
    map: Option<&Path>,
    chosen: Option<Vec<usize>>,
) -> Option<FileSnapshot> {
    let bytes = mdm_torrent::read_file(torrent).ok()?;
    let files = mdm_torrent::files_from_bytes(&bytes).ok()?;
    Some((files, chosen, map_done(&bytes, map)))
}

fn file_rows(
    (files, chosen, known_done): FileSnapshot,
    root: &Path,
    complete: bool,
) -> Vec<FileRow> {
    files
        .into_iter()
        .enumerate()
        .filter(|(_, file)| !file.padding)
        .map(|(i, file)| {
            let selected = chosen.as_ref().is_none_or(|indices| indices.contains(&i));
            // A finished torrent has its ticked files whole (#2800: not the unticked ones).
            let done = if complete && selected {
                file.size
            } else if let Some(file_done) = &known_done {
                file_done.get(i).copied().unwrap_or(0).min(file.size)
            } else {
                // Without a piece map, fall back to the current file length.
                std::fs::metadata(root.join(&file.path))
                    .map(|m| m.len().min(file.size))
                    .unwrap_or(0)
            };
            (i, file, selected, done)
        })
        .collect()
}

/// What each file has, from the torrent's saved piece map at `map` (`mdm_torrent::piece_map_file`):
/// None without a map, or with one that isn't this torrent's.
fn map_done(torrent: &[u8], map: Option<&std::path::Path>) -> Option<Vec<u64>> {
    mdm_torrent::file_done_from_map(torrent, &std::fs::read(map?).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec_of(files: Option<Vec<usize>>, priorities: Vec<u8>) -> crate::torrents::TorrentSpec {
        crate::torrents::TorrentSpec {
            ownership: None,
            hash: "0".repeat(40),
            files,
            folder: PathBuf::new(),
            create_subfolder: false,
            uploaded: 0,
            seeded_secs: 0,
            peers: 0,
            up_speed: 0.0,
            upload_limit: None,
            in_order: false,
            ends_first: true,
            public_list: 0,
            share: None,
            idle_secs: 0,
            other_seeds: 0,
            priorities,
        }
    }

    /// #2677: the progress window's Files tab is the Files... window's tree. A click and a
    /// Ctrl-click pick two files, Space leaves both out (one update), Space again takes them
    /// back with the rows still picked, and a priority set reaches the priorities; a change
    /// made elsewhere (Torrent → Files...) shows in the tab.
    #[test]
    fn the_files_tab_picks_rows_and_space_toggles_them_all() {
        use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
        let rows: Vec<FileRow> = (0..6)
            .map(|i| {
                let file = mdm_torrent::FileEntry {
                    path: PathBuf::from(format!("Set/file {i}.bin")),
                    size: 1000,
                    padding: false,
                };
                (i, file, true, 0)
            })
            .collect();
        let ctx = egui::Context::default();
        let mut tab = FilesTab::default();
        let mut spec = spec_of(None, Vec::new());
        let list = Rect::from_min_size(pos2(20.0, 20.0), vec2(513.0, 128.0));
        let frame = |tab: &mut FilesTab,
                     spec: &crate::torrents::TorrentSpec,
                     mut events: Vec<Event>,
                     mods: Modifiers| {
            let mut got = None;
            events.insert(0, Event::ModifiersChanged(mods));
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 200.0))),
                    events,
                    ..Default::default()
                },
                |ui| got = tab.show(ui, list, 7, &rows, spec),
            );
            out.textures_delta.clear();
            got
        };
        // Row k of the files (the folder "Set" is row 0, open), on its name.
        let row = |k: usize| pos2(300.0, 20.0 + 1.0 + 20.0 + 17.0 * (k as f32 + 1.0) + 8.0);
        let click = |at: Pos2, button, mods: Modifiers| {
            vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button,
                    pressed: true,
                    modifiers: mods,
                },
                Event::PointerButton {
                    pos: at,
                    button,
                    pressed: false,
                    modifiers: mods,
                },
            ]
        };
        let space = vec![Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }];
        // The app applies each change to the spec, as `App::apply_files_change` does.
        let apply = |spec: &mut crate::torrents::TorrentSpec, change: FilesChange| {
            if let Some(levels) = change.priorities {
                spec.priorities = levels;
            }
            if let Some((files, all, _)) = change.chosen {
                spec.files = (!all).then_some(files);
            }
        };
        assert_eq!(frame(&mut tab, &spec, Vec::new(), Modifiers::NONE), None);
        assert_eq!(
            frame(
                &mut tab,
                &spec,
                click(row(1), PointerButton::Primary, Modifiers::NONE),
                Modifiers::NONE
            ),
            None
        );
        assert_eq!(
            frame(
                &mut tab,
                &spec,
                click(row(3), PointerButton::Primary, Modifiers::COMMAND),
                Modifiers::COMMAND
            ),
            None
        );
        let change =
            frame(&mut tab, &spec, space.clone(), Modifiers::NONE).expect("Space leaves both out");
        assert_eq!(
            change.chosen.as_ref().map(|c| c.0.clone()),
            Some(vec![0, 2, 4, 5])
        );
        apply(&mut spec, change);
        assert_eq!(frame(&mut tab, &spec, Vec::new(), Modifiers::NONE), None);
        // The rows are still picked: Space takes both back.
        let change = frame(&mut tab, &spec, space, Modifiers::NONE).expect("Space takes both back");
        assert_eq!(change.chosen.as_ref().map(|c| c.1), Some(true));
        apply(&mut spec, change);
        assert_eq!(spec.files, None);
        // A change made in Torrent → Files...: the tab follows it, and sends nothing back.
        spec.files = Some(vec![0, 1]);
        assert_eq!(frame(&mut tab, &spec, Vec::new(), Modifiers::NONE), None);
        assert_eq!(
            tab.view.as_ref().map(|v| v.tree.chosen_files()),
            Some(vec![0, 1])
        );
        spec.files = None;
        assert_eq!(frame(&mut tab, &spec, Vec::new(), Modifiers::NONE), None);
        // A priority set on a row (what the right-click menu's High does, filetreeview.rs)
        // reaches the priorities.
        let view = tab.view.as_mut().unwrap();
        let m = view.tree.last_rows()[2];
        view.tree
            .set_priority(&[m], mdm_torrent::FilePriority::High);
        let change = frame(&mut tab, &spec, Vec::new(), Modifiers::NONE).expect("High reported");
        assert_eq!(change.priorities, Some(vec![0, 1]));
    }

    /// A .torrent of `files` (name, length) in pieces of `piece` bytes, bencoded by hand.
    fn torrent_of(files: &[(&str, u64)], piece: u64) -> Vec<u8> {
        let total: u64 = files.iter().map(|f| f.1).sum();
        let mut list = Vec::new();
        for (name, len) in files {
            list.extend(format!("d6:lengthi{len}e4:pathl{}:{name}ee", name.len()).bytes());
        }
        let mut out = b"d4:infod5:filesl".to_vec();
        out.extend(list);
        out.extend(format!("e4:name3:set12:piece lengthi{piece}e6:pieces").bytes());
        let hashes = total.div_ceil(piece) * 20;
        out.extend(format!("{hashes}:").bytes());
        out.extend(std::iter::repeat_n(0u8, hashes as usize));
        out.extend(b"ee");
        out
    }

    /// #1624: a file ticked later is made at its full length at once; out of the session, its
    /// pieces say what came, not its length.
    #[test]
    fn a_torrent_file_made_at_full_length_shows_only_its_pieces() {
        let piece = 16 * 1024;
        let torrent = torrent_of(&[("a.bin", 64 * 1024), ("b.bin", 1024 * 1024)], piece);
        let tmp = tempfile::tempdir().unwrap();
        // The sparse b.bin at its full length, as the engine makes it.
        let b = std::fs::File::create(tmp.path().join("b.bin")).unwrap();
        b.set_len(1024 * 1024).unwrap();
        assert_eq!(
            std::fs::metadata(tmp.path().join("b.bin")).unwrap().len(),
            1024 * 1024
        );
        // 68 pieces: a's four (0-3) and one of b's (34).
        let mut bits = vec![0u8; 9];
        bits[0] = 0xf0;
        bits[4] = 0x20;
        let map = tmp.path().join("hash.bitv");
        std::fs::write(&map, &bits).unwrap();
        assert_eq!(map_done(&torrent, Some(&map)), Some(vec![64 * 1024, piece]));
    }

    #[test]
    fn saved_torrent_rows_keep_selection_and_piece_progress() {
        let tmp = tempfile::tempdir().unwrap();
        let torrent = tmp.path().join("set.torrent");
        let map = tmp.path().join("set.bitv");
        std::fs::write(
            &torrent,
            torrent_of(&[("a.bin", 16_384), ("b.bin", 16_384)], 16_384),
        )
        .unwrap();
        std::fs::write(&map, [0x80]).unwrap();

        let snapshot = read_snapshot(&torrent, Some(&map), Some(vec![1])).unwrap();
        let rows = file_rows(snapshot, tmp.path(), false);
        let selection_and_progress: Vec<_> = rows
            .into_iter()
            .map(|(i, _, selected, done)| (i, selected, done))
            .collect();
        assert_eq!(selection_and_progress, [(0, false, 16_384), (1, true, 0)]);
    }

    /// #2601: on the phone, leaving out a folder of 2,000 songs is one selection update with
    /// what stays, and nothing more until the next action; one file always stays chosen.
    #[test]
    fn a_folder_left_out_on_the_phone_is_one_update() {
        let mut rows: Vec<FileRow> = (0..10_000)
            .map(|i| {
                let file = mdm_torrent::FileEntry {
                    path: PathBuf::from(format!("Album {:02}/Track {:04}.mp3", i / 2_000, i)),
                    size: 1_000,
                    padding: false,
                };
                (i, file, true, 0)
            })
            .collect();
        let mut tree = phone_tree(&rows, &[]);
        assert_eq!(phone_update(&mut tree, &mut rows), None);
        // Album 00: the first of five folders of 2,000.
        let album = tree.rows()[0];
        tree.toggle(album);
        let change = phone_update(&mut tree, &mut rows).unwrap();
        assert_eq!(change.priorities, None);
        let (files, all, size) = change.chosen.unwrap();
        assert_eq!(files.len(), 8_000);
        assert_eq!(files[0], 2_000);
        assert!(!all);
        assert_eq!(size, 8_000_000);
        assert!(rows[..2_000].iter().all(|r| !r.2) && rows[2_000..].iter().all(|r| r.2));
        assert_eq!(phone_update(&mut tree, &mut rows), None);
        assert_eq!(
            file_summary(&rows, 5, false),
            format!("{} · Skipped", crate::i18n::ltr(&crate::model::size(1_000)))
        );
        // Select none: one update, and the first file it would have left out stays.
        tree.select_none();
        let (files, _, _) = phone_update(&mut tree, &mut rows).unwrap().chosen.unwrap();
        assert_eq!(files, [2_000]);
        assert!(tree.note().is_some());
        // #2738: a folder of 2,000 given a priority is one update of the priorities alone.
        tree.select_all();
        let _ = phone_update(&mut tree, &mut rows);
        let album = tree.rows()[1];
        tree.set_priority(&[album], crate::phonefiletree::FilePriority::High);
        let change = phone_update(&mut tree, &mut rows).unwrap();
        assert_eq!(change.chosen, None);
        let levels = change.priorities.unwrap();
        assert_eq!(levels.len(), 4_000);
        assert!(levels[2_000..].iter().all(|l| *l == 1) && levels[..2_000].iter().all(|l| *l == 0));
        assert_eq!(phone_update(&mut tree, &mut rows), None);
        // Saved priorities come back with the tree.
        let again = phone_tree(&rows, &levels);
        assert_eq!(again.priorities(), levels);
    }

    /// No map (or one not of this torrent): nothing from it; the window falls back to what is on
    /// the disk.
    #[test]
    fn a_torrent_without_its_piece_map_says_nothing() {
        let torrent = torrent_of(&[("a.bin", 64 * 1024)], 16 * 1024);
        let tmp = tempfile::tempdir().unwrap();
        let map = tmp.path().join("hash.bitv");
        assert_eq!(map_done(&torrent, Some(&map)), None);
        assert_eq!(map_done(&torrent, None), None);
        std::fs::write(&map, []).unwrap();
        assert_eq!(map_done(&torrent, Some(&map)), None);
    }
}
