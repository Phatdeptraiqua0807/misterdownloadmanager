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
        let (tx, rx) = mpsc::channel();
        let (ctx, host, hash, chosen, folder) = (
            ctx.clone(),
            host.clone(),
            spec.hash.clone(),
            spec.files.clone(),
            root.clone(),
        );
        rt.spawn_blocking(move || {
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
        Some(Self {
            id: item.id,
            heading: item.file_name.clone(),
            rows: Vec::new(),
            load: FileLoad::Loading(rx),
            base: root,
            complete,
            pending: None,
            levels: spec.priorities.clone(),
            tree: None,
            view: None,
        })
    }

    fn poll_load(&mut self) {
        let FileLoad::Loading(rx) = &self.load else {
            return;
        };
        match rx.try_recv() {
            Ok(Some(rows)) => {
                let total = rows.iter().map(|row| row.1.size).sum();
                self.heading = format!(
                    "{}  ({}, {})",
                    self.heading,
                    crate::i18n::tn(rows.len() as u64, "{n} file", "{n} files"),
                    crate::model::size(total)
                );
                self.rows = rows;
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
        self.poll_load();
        // A phone: a page of rows, a switch each (phone.rs).
        if crate::app::phone::active(ctx) {
            return self.phone_show(ctx);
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
        match outcome {
            Outcome::Open => {
                self.pending = changed;
                Outcome::Open
            }
            Outcome::Closed => Outcome::Closed,
            Outcome::Done(()) => Outcome::Done(None),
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
            self.tree = Some(phone_tree(&self.rows, &self.levels));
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
        if back { Outcome::Closed } else { Outcome::Open }
    }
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
    (chosen.is_some() || priorities.is_some()).then_some(FilesChange { chosen, priorities })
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
