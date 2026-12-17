//! A torrent's files as a folder tree (#2601): on a phone, the add sheet's file choice
//! (torrentphone.rs) and the Torrent files page (torrentfiles.rs) both draw this one list; on
//! the desktop, Add torrent and Torrent → Files... draw the same model (filetreeview.rs).
//!
//! - [`FileTree`], the model (no egui): the torrent's paths as folders and files, each node
//!   with its files and bytes and how many of them are chosen, kept up to date as they change
//!   (a folder of 2,000 files taken or left updates that folder and the folders above it, never
//!   the whole torrent); a folder is all, some or none chosen ([`Tri`]). The open tree is
//!   flattened into the rows shown, kept until a folder opens or closes or the filter changes.
//!   A search (text, patterns such as `*.srt`, a `/regex/`: filematch.rs, compiled once per
//!   change) and a kind of file (audio, video, pictures, archives, other) filter it: the files
//!   it shows stay in their folders, which open, and each folder counts, ticks and sizes only
//!   what it shows; "Select these" and "Leave these out" act on what the filter shows. With
//!   the filter gone, the folders are open or closed as they were. Padding files are left out.
//! - [`list`], the page's part: the search box, the kind chips, Select all / Select none /
//!   Invert, then the rows; only the rows on screen are laid out and drawn, so 10,000 files
//!   scroll as 10 do. A folder's check takes or leaves it whole (while filtering, what it shows), a tap on the
//!   row opens it.
//! - [`bar`], the page's footer: "312 files · 4.2 GB of 38 GB chosen".
//!
//! Where the torrent needs one file at least (one already added: Torrent files), an action
//! that would leave none keeps the first file it would have left out and says which.
//!
//! Each chosen file has a priority (#2738): Normal, High or Maximum; Skip is a file left out,
//! the same as its check off, and a file chosen again is Normal. A folder's is its files' when
//! they all have the same one (while filtering, the files it shows), else it is mixed; setting
//! a folder's sets every file in it ([`FileTree::set_priority`]).

use std::collections::HashMap;

use egui::{Id, Rect, Sense, Ui, pos2, vec2};

use crate::app::phone::Ico;
use crate::phonekit::{self as kit, Type, dp};
pub use mdm_torrent::FilePriority;

/// What a file holds, by its extension, for the quick filters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Video,
    Pictures,
    Archives,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Audio,
        Kind::Video,
        Kind::Pictures,
        Kind::Archives,
        Kind::Other,
    ];

    /// The kind of `name`, from the types the file icons sort (fileicons.rs): disc images go
    /// with archives, as the Compressed category has them.
    pub fn of(name: &str) -> Kind {
        match crate::fileicons::kind_name(name) {
            "audio-x-generic" => Kind::Audio,
            "video-x-generic" => Kind::Video,
            "image-x-generic" => Kind::Pictures,
            "package-x-generic" | "media-optical" => Kind::Archives,
            _ => Kind::Other,
        }
    }

    fn label(self) -> &'static str {
        match self {
            // i18n: the phone's torrent files: a filter chip that shows only sound files (songs)
            Kind::Audio => crate::i18n::t("Audio"),
            // i18n: the phone's torrent files: a filter chip that shows only video files
            Kind::Video => crate::i18n::t("Video"),
            // i18n: the phone's torrent files: a filter chip that shows only picture files (photos, covers)
            Kind::Pictures => crate::i18n::t("Pictures"),
            // i18n: the phone's torrent files: a filter chip that shows only archives (zip, rar, disc images)
            Kind::Archives => crate::i18n::t("Archives"),
            // i18n: the phone's torrent files: a filter chip that shows the files of no other kind
            Kind::Other => crate::i18n::t("Other"),
        }
    }
}

/// How much of a folder is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tri {
    None,
    Some,
    All,
}

/// One of the torrent's files, as the tree is built from it.
pub struct Entry {
    /// Its index in the torrent.
    pub index: usize,
    /// Its path inside the torrent, folders parted by `/` (or `\`).
    pub path: String,
    pub size: u64,
    pub chosen: bool,
    /// Its priority level when chosen ([`FilePriority::level`]: 0 Normal, 1 High, 2 Maximum).
    pub level: u8,
    /// A padding file (BEP 47): never shown.
    pub padding: bool,
}

/// The files a filter shows under a node, and how many of them are chosen.
#[derive(Clone, Copy, Default)]
struct Shown {
    files: u32,
    bytes: u64,
    on_files: u32,
    on_bytes: u64,
    high: u32,
    max: u32,
}

/// No parent: a node at the top.
const TOP: u32 = u32::MAX;

struct Node {
    name: String,
    /// A file's path in the torrent, `/` between its parts, for the search (empty: a folder).
    path: String,
    depth: u16,
    parent: u32,
    /// The end of its subtree in [`FileTree::nodes`]: its descendants are `id + 1..end`.
    end: u32,
    /// The file's index in the torrent; None for a folder.
    file: Option<usize>,
    kind: Kind,
    /// Its files and their bytes (a file: 1 and its size), and how many of them are chosen.
    files: u32,
    bytes: u64,
    on_files: u32,
    on_bytes: u64,
    /// How many of its chosen files are High, and how many Maximum (a file: 0 or 1; the rest
    /// of its chosen files are Normal). A file left out has neither.
    high: u32,
    max: u32,
    open: bool,
}

/// The torrent's files as folders, what is chosen, the filter and the rows shown.
pub struct FileTree {
    /// Depth first: a folder, then what is in it (folders first, then files, by name).
    nodes: Vec<Node>,
    /// Where each torrent file index is in `nodes`.
    by_file: HashMap<usize, u32>,
    /// One file stays chosen (a torrent already added).
    keep_one: bool,
    /// The search box's text, and the search and kind the filter was worked out for, the
    /// search compiled (filematch.rs).
    pub query: String,
    applied: String,
    matcher: crate::filematch::Matcher,
    kind: Option<Kind>,
    /// While filtering: the matching files under each node, their bytes and how many of them
    /// are chosen (no files: not shown). Empty: not filtering.
    shown: Vec<Shown>,
    /// While filtering: which folders are open (all, at first).
    filter_open: Vec<bool>,
    rows: Vec<u32>,
    rows_stale: bool,
    changed: bool,
    /// The files' priorities changed since [`FileTree::take_priorities_changed`].
    priorities_changed: bool,
    note: Option<String>,
    /// The kinds of file the torrent has.
    kinds: Vec<Kind>,
    /// On a phone: the node whose priority sheet is open ([`list`]).
    sheet: Option<u32>,
    /// Rename... in that sheet (Torrent → Files..., #2738), and the node it was asked for on.
    pub renames: bool,
    rename: Option<u32>,
    /// How often the rows were flattened, and how many were drawn last frame (tests).
    pub(crate) flattened: u64,
    pub(crate) drawn: usize,
}

/// A path's parts: parted by `/` or `\`, empty parts and `.` dropped.
fn parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect()
}

/// Names in the order people count: "Track 2" before "Track 10", case aside.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        it.next();
                    }
                    s
                };
                let (m, n) = (take(&mut x), take(&mut y));
                let (mt, nt) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let o = mt.len().cmp(&nt.len()).then_with(|| mt.cmp(nt));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

impl FileTree {
    /// The tree of `files` (padding files left out). `keep_one`: one file always stays chosen.
    /// Folders start closed, but for a torrent whose files are all in one folder: that one is
    /// open.
    pub fn new(files: impl IntoIterator<Item = Entry>, keep_one: bool) -> Self {
        // A trie first, then laid out depth first.
        struct T {
            name: String,
            file: Option<(usize, u64, bool, u8)>,
            path: String,
            kids: Vec<usize>,
            dirs: HashMap<String, usize>,
        }
        let mut trie = vec![T {
            name: String::new(),
            file: None,
            path: String::new(),
            kids: Vec::new(),
            dirs: HashMap::new(),
        }];
        for e in files.into_iter().filter(|e| !e.padding) {
            let ps = parts(&e.path);
            let (dirs, name) = match ps.split_last() {
                Some((name, dirs)) => (dirs.to_vec(), (*name).to_owned()),
                None => (Vec::new(), e.path.clone()),
            };
            let mut at = 0;
            for d in dirs {
                at = match trie[at].dirs.get(d) {
                    Some(&c) => c,
                    None => {
                        trie.push(T {
                            name: d.to_owned(),
                            file: None,
                            path: String::new(),
                            kids: Vec::new(),
                            dirs: HashMap::new(),
                        });
                        let c = trie.len() - 1;
                        trie[at].kids.push(c);
                        trie[at].dirs.insert(d.to_owned(), c);
                        c
                    }
                };
            }
            let path = if ps.is_empty() {
                name.clone()
            } else {
                ps.join("/")
            };
            trie.push(T {
                name,
                file: Some((e.index, e.size, e.chosen, e.level)),
                path,
                kids: Vec::new(),
                dirs: HashMap::new(),
            });
            let c = trie.len() - 1;
            trie[at].kids.push(c);
        }
        // Folders first, then files, each in counting order.
        for n in 0..trie.len() {
            let mut kids = std::mem::take(&mut trie[n].kids);
            kids.sort_by(|a, b| {
                let (x, y) = (&trie[*a], &trie[*b]);
                x.file
                    .is_some()
                    .cmp(&y.file.is_some())
                    .then_with(|| natural(&x.name, &y.name))
                    .then_with(|| x.file.map(|f| f.0).cmp(&y.file.map(|f| f.0)))
            });
            trie[n].kids = kids;
        }
        let mut nodes: Vec<Node> = Vec::with_capacity(trie.len());
        // (trie node, parent in `nodes`, depth), depth first.
        let mut stack: Vec<(usize, u32, u16)> =
            trie[0].kids.iter().rev().map(|&k| (k, TOP, 0)).collect();
        while let Some((t, parent, depth)) = stack.pop() {
            let id = nodes.len() as u32;
            let n = &trie[t];
            let (file, files, bytes, on, level) = match n.file {
                Some((i, size, on, level)) => (Some(i), 1, size, on, level),
                None => (None, 0, 0, false, 0),
            };
            nodes.push(Node {
                path: n.path.clone(),
                kind: if file.is_some() {
                    Kind::of(&n.name)
                } else {
                    Kind::Other
                },
                name: n.name.clone(),
                depth,
                parent,
                end: id + 1,
                file,
                files,
                bytes,
                on_files: if on { 1 } else { 0 },
                on_bytes: if on { bytes } else { 0 },
                high: u32::from(on && level == FilePriority::High.level()),
                max: u32::from(on && level >= FilePriority::Maximum.level()),
                open: false,
            });
            stack.extend(n.kids.iter().rev().map(|&k| (k, id, depth + 1)));
        }
        // Subtrees' ends and totals, from the leaves up (a parent comes before its children).
        for m in (0..nodes.len()).rev() {
            let p = nodes[m].parent;
            if p != TOP {
                let (end, files, bytes, on_files, on_bytes, high, max) = {
                    let n = &nodes[m];
                    (
                        n.end, n.files, n.bytes, n.on_files, n.on_bytes, n.high, n.max,
                    )
                };
                let pn = &mut nodes[p as usize];
                pn.end = pn.end.max(end);
                pn.files += files;
                pn.bytes += bytes;
                pn.on_files += on_files;
                pn.on_bytes += on_bytes;
                pn.high += high;
                pn.max += max;
            }
        }
        let tops: Vec<u32> = top_level(&nodes).collect();
        if let [only] = tops[..]
            && nodes[only as usize].file.is_none()
        {
            nodes[only as usize].open = true;
        }
        let by_file = nodes
            .iter()
            .enumerate()
            .filter_map(|(m, n)| n.file.map(|f| (f, m as u32)))
            .collect();
        let kinds = Kind::ALL
            .into_iter()
            .filter(|k| nodes.iter().any(|n| n.file.is_some() && n.kind == *k))
            .collect();
        let mut tree = FileTree {
            nodes,
            by_file,
            keep_one,
            query: String::new(),
            applied: String::new(),
            matcher: Default::default(),
            kind: None,
            shown: Vec::new(),
            filter_open: Vec::new(),
            rows: Vec::new(),
            rows_stale: true,
            changed: false,
            priorities_changed: false,
            note: None,
            kinds,
            sheet: None,
            renames: false,
            rename: None,
            flattened: 0,
            drawn: 0,
        };
        // Off-screen test copies (screenshots, nothing typed): a search typed in already.
        if crate::offscreen()
            && let Ok(q) = std::env::var("MDM_TEST_FILE_SEARCH")
        {
            tree.query = q;
            tree.apply_query();
        }
        tree
    }

    fn tops(&self) -> impl Iterator<Item = u32> + '_ {
        top_level(&self.nodes)
    }

    /// Files and bytes in the torrent, and how many of them are chosen.
    pub fn total(&self) -> (u64, u64) {
        self.tops().fold((0, 0), |(f, b), t| {
            let n = &self.nodes[t as usize];
            (f + u64::from(n.files), b + n.bytes)
        })
    }

    pub fn chosen(&self) -> (u64, u64) {
        self.tops().fold((0, 0), |(f, b), t| {
            let n = &self.nodes[t as usize];
            (f + u64::from(n.on_files), b + n.on_bytes)
        })
    }

    /// Whether the torrent's file `index` is chosen.
    pub fn is_chosen(&self, index: usize) -> bool {
        self.by_file
            .get(&index)
            .is_some_and(|&m| self.nodes[m as usize].on_files > 0)
    }

    /// The chosen files' indexes in the torrent, in order.
    pub fn chosen_files(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self
            .nodes
            .iter()
            .filter(|n| n.on_files > 0)
            .filter_map(|n| n.file)
            .collect();
        v.sort_unstable();
        v
    }

    /// How much of node `m` is chosen.
    /// While filtering, of the files it shows.
    pub fn tri(&self, m: u32) -> Tri {
        let (files, _, on, _) = self.counts(m);
        match on {
            0 => Tri::None,
            k if k == files => Tri::All,
            _ => Tri::Some,
        }
    }

    /// Node `m`'s files, their bytes, and how many of them (and their bytes) are chosen; while
    /// filtering, of the files it shows.
    pub fn counts(&self, m: u32) -> (u32, u64, u32, u64) {
        if let Some(s) = self.shown.get(m as usize) {
            return (s.files, s.bytes, s.on_files, s.on_bytes);
        }
        let n = &self.nodes[m as usize];
        (n.files, n.bytes, n.on_files, n.on_bytes)
    }

    /// Node `m`'s name.
    pub fn name(&self, m: u32) -> &str {
        &self.nodes[m as usize].name
    }

    /// How deep node `m` is (0: at the top).
    pub fn depth(&self, m: u32) -> u16 {
        self.nodes[m as usize].depth
    }

    /// Node `m`'s file index in the torrent; None for a folder.
    pub fn file(&self, m: u32) -> Option<usize> {
        self.nodes[m as usize].file
    }

    /// The node Rename... was asked for on (the phone's priority sheet), once.
    pub fn take_rename(&mut self) -> Option<u32> {
        self.rename.take()
    }

    /// A file at or under node `m` (a folder's first), by its index in the torrent: with
    /// [`Self::depth`], what renaming `m` names (`rename_plugin::plan`, #2738).
    pub fn a_file_in(&self, m: u32) -> Option<usize> {
        let end = self.nodes[m as usize].end as usize;
        self.nodes[m as usize..end.max(m as usize + 1)]
            .iter()
            .find_map(|n| n.file)
    }

    /// Opens every folder less than `depth` deep, closes the others (as the tree starts).
    pub fn open_to(&mut self, depth: u16) {
        for n in &mut self.nodes {
            n.open = n.file.is_none() && n.depth < depth;
        }
        self.rows_stale = true;
    }

    /// Whether what is chosen changed since the last call: the caller applies it once, however
    /// many files one action changed.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Whether the files' priorities changed since the last call ([`FileTree::priorities`]).
    pub fn take_priorities_changed(&mut self) -> bool {
        std::mem::take(&mut self.priorities_changed)
    }

    /// Node `m`'s priority: a file's, or a folder's when all its files (while filtering, those
    /// it shows) have the same one; None when they differ (mixed).
    pub fn priority(&self, m: u32) -> Option<FilePriority> {
        let (files, _, on, _) = self.counts(m);
        let (high, max) = match self.shown.get(m as usize) {
            Some(s) => (s.high, s.max),
            None => {
                let n = &self.nodes[m as usize];
                (n.high, n.max)
            }
        };
        let normal = on - high - max;
        match (on, normal, high, max) {
            (0, ..) => Some(FilePriority::Skip),
            _ if on < files => None,
            (_, _, 0, 0) => Some(FilePriority::Normal),
            (_, 0, _, 0) => Some(FilePriority::High),
            (_, 0, 0, _) => Some(FilePriority::Maximum),
            _ => None,
        }
    }

    /// The priority the picked rows `nodes` share (a folder counting as its files), None when
    /// they differ: what a menu over them marks.
    pub fn priority_of(&self, nodes: &[u32]) -> Option<FilePriority> {
        let mut all = nodes.iter().map(|&m| self.priority(m));
        let first = all.next()??;
        all.all(|p| p == Some(first)).then_some(first)
    }

    /// Gives the picked rows `nodes` priority `p`: a file, or every file in a folder (while
    /// filtering, every file it shows). Skip leaves them out (as their checks would; where one
    /// file must stay, the first of them stays and the note says so); any other chooses them.
    pub fn set_priority(&mut self, nodes: &[u32], p: FilePriority) {
        let files = self.picked_files(nodes);
        let on = p != FilePriority::Skip;
        let keep = (!on)
            .then(|| self.first_on(files.iter().copied()))
            .flatten();
        let (high, max) = (
            u32::from(p == FilePriority::High),
            u32::from(p == FilePriority::Maximum),
        );
        let mut changed = false;
        for m in files {
            let n = &mut self.nodes[m as usize];
            if (n.on_files > 0) != on {
                (n.on_files, n.on_bytes) = if on { (1, n.bytes) } else { (0, 0) };
                changed = true;
            }
            let want = if on { (high, max) } else { (0, 0) };
            if (n.high, n.max) != want {
                (n.high, n.max) = want;
                self.priorities_changed = true;
            }
        }
        self.recount();
        self.after(changed, keep);
    }

    /// The files of the picked rows `nodes`: a file, or every file in a folder (while
    /// filtering, every file it shows); each once, in the tree's order.
    fn picked_files(&self, nodes: &[u32]) -> Vec<u32> {
        let filtering = self.filtering();
        let mut files: Vec<u32> = Vec::new();
        for &m in nodes {
            let n = &self.nodes[m as usize];
            if n.file.is_some() {
                files.push(m);
            } else {
                files.extend((m + 1..n.end).filter(|&x| {
                    self.nodes[x as usize].file.is_some()
                        && (!filtering || self.shown[x as usize].files > 0)
                }));
            }
        }
        files.sort_unstable();
        files.dedup();
        files
    }

    /// Space on several picked rows: all of them chosen, unless they all are, then none (where
    /// one file must stay, the first stays). The files chosen already keep their priorities.
    pub fn toggle_picked(&mut self, nodes: &[u32]) {
        let on = nodes.iter().any(|&m| self.tri(m) != Tri::All);
        let files = self.picked_files(nodes);
        let keep = (!on)
            .then(|| self.first_on(files.iter().copied()))
            .flatten();
        let mut changed = false;
        for m in files {
            let n = &mut self.nodes[m as usize];
            if (n.on_files > 0) != on {
                (n.on_files, n.on_bytes) = if on { (1, n.bytes) } else { (0, 0) };
                changed = true;
            }
        }
        self.recount();
        self.after(changed, keep);
    }

    /// Each file's priority level by its index in the torrent ([`FilePriority::level`]; a file
    /// left out, and one past the end, is Normal), what the engine takes; trailing Normal ones
    /// dropped (empty: all Normal).
    pub fn priorities(&self) -> Vec<u8> {
        let mut levels = Vec::new();
        for n in &self.nodes {
            let Some(i) = n.file else { continue };
            let level = if n.max > 0 {
                FilePriority::Maximum.level()
            } else if n.high > 0 {
                FilePriority::High.level()
            } else {
                continue;
            };
            if levels.len() <= i {
                levels.resize(i + 1, 0);
            }
            levels[i] = level;
        }
        levels
    }

    /// What the last action had to keep, to say (one file stays chosen).
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// Choose or leave node `m` and everything under it; its folders above follow. Returns
    /// whether anything changed. Only its subtree and the folders above it are touched.
    fn set_subtree(&mut self, m: u32, on: bool) -> bool {
        let n = &self.nodes[m as usize];
        let (df, db) = if on {
            (n.files - n.on_files, n.bytes - n.on_bytes)
        } else {
            (n.on_files, n.on_bytes)
        };
        if df == 0 {
            return false;
        }
        let end = n.end as usize;
        // Left out, its files lose their priorities (chosen again, they are Normal).
        let (dh, dm) = if on { (0, 0) } else { (n.high, n.max) };
        self.priorities_changed |= dh + dm > 0;
        for x in &mut self.nodes[m as usize..end] {
            (x.on_files, x.on_bytes) = if on { (x.files, x.bytes) } else { (0, 0) };
            if !on {
                (x.high, x.max) = (0, 0);
            }
        }
        let mut p = self.nodes[m as usize].parent;
        while p != TOP {
            let x = &mut self.nodes[p as usize];
            if on {
                x.on_files += df;
                x.on_bytes += db;
            } else {
                x.on_files -= df;
                x.on_bytes -= db;
                x.high -= dh;
                x.max -= dm;
            }
            p = x.parent;
        }
        true
    }

    /// Counts every folder again from its files (after an action over the whole torrent); a
    /// file left out loses its priority.
    fn recount(&mut self) {
        for n in self.nodes.iter_mut() {
            if n.file.is_none() {
                (n.on_files, n.on_bytes, n.high, n.max) = (0, 0, 0, 0);
            } else if n.on_files == 0 && n.high + n.max > 0 {
                (n.high, n.max) = (0, 0);
                self.priorities_changed = true;
            }
        }
        for m in (0..self.nodes.len()).rev() {
            let p = self.nodes[m].parent;
            if p != TOP {
                let n = &self.nodes[m];
                let (f, b, h, x) = (n.on_files, n.on_bytes, n.high, n.max);
                let up = &mut self.nodes[p as usize];
                up.on_files += f;
                up.on_bytes += b;
                up.high += h;
                up.max += x;
            }
        }
    }

    /// The first chosen file among `nodes` (depth first), the one kept if an action would
    /// leave nothing chosen.
    fn first_on(&self, mut nodes: impl Iterator<Item = u32>) -> Option<u32> {
        nodes.find(|&m| {
            let n = &self.nodes[m as usize];
            n.file.is_some() && n.on_files > 0
        })
    }

    /// After an action: with nothing chosen where one file must stay, `keep` comes back and
    /// the note says so.
    fn after(&mut self, changed: bool, keep: Option<u32>) {
        self.note = None;
        if self.keep_one
            && self.chosen().0 == 0
            && let Some(k) = keep
        {
            self.set_subtree(k, true);
            let name = crate::i18n::isolate(&self.nodes[k as usize].name);
            self.note = Some(crate::i18n::fmt(
                // i18n: the phone's torrent files: said when an action would leave no file chosen; a torrent already added downloads one file at least; {file} is the file kept
                crate::i18n::t("One file stays chosen: {file}"),
                &[("file", &name)],
            ));
        }
        if changed {
            self.changed = true;
        }
        if self.filtering() {
            self.count_shown();
        }
    }

    /// A tap on node `m`'s check: all of it chosen, unless it already is, then none. While
    /// filtering, a folder's takes or leaves the files it shows.
    pub fn toggle(&mut self, m: u32) {
        let on = self.tri(m) != Tri::All;
        let end = self.nodes[m as usize].end;
        if self.filtering() && self.nodes[m as usize].file.is_none() {
            self.set_shown(m..end, on);
            return;
        }
        let keep = (!on).then(|| self.first_on(m..end)).flatten();
        let changed = self.set_subtree(m, on);
        self.after(changed, keep);
    }

    pub fn select_all(&mut self) {
        let tops: Vec<u32> = self.tops().collect();
        let mut changed = false;
        for t in tops {
            changed |= self.set_subtree(t, true);
        }
        self.after(changed, None);
    }

    pub fn select_none(&mut self) {
        let keep = self.first_on(0..self.nodes.len() as u32);
        let tops: Vec<u32> = self.tops().collect();
        let mut changed = false;
        for t in tops {
            changed |= self.set_subtree(t, false);
        }
        self.after(changed, keep);
    }

    /// Every file the other way round.
    pub fn invert(&mut self) {
        let keep = self.first_on(0..self.nodes.len() as u32);
        let mut changed = false;
        for n in self.nodes.iter_mut().filter(|n| n.file.is_some()) {
            let on = n.on_files == 0;
            (n.on_files, n.on_bytes) = if on { (1, n.bytes) } else { (0, 0) };
            changed = true;
        }
        self.recount();
        self.after(changed, keep);
    }

    /// Whether a search or a kind filters the list.
    pub fn filtering(&self) -> bool {
        !self.shown.is_empty()
    }

    /// The search is a regular expression that isn't valid: it filters nothing.
    pub fn query_invalid(&self) -> bool {
        self.matcher.invalid()
    }

    /// The files the filter shows.
    pub fn matching(&self) -> u64 {
        self.shown_total().0
    }

    /// The files the filter shows and their bytes.
    pub fn shown_total(&self) -> (u64, u64) {
        if !self.filtering() {
            return (0, 0);
        }
        self.tops().fold((0, 0), |(f, b), t| {
            let s = &self.shown[t as usize];
            (f + u64::from(s.files), b + s.bytes)
        })
    }

    /// "Select these" (`on`) or "Leave these out": every file the filter shows.
    pub fn set_matching(&mut self, on: bool) {
        self.set_shown(0..self.nodes.len() as u32, on);
    }

    /// Chooses (`on`) or leaves the files among `range` that the filter shows.
    fn set_shown(&mut self, range: std::ops::Range<u32>, on: bool) {
        if !self.filtering() {
            return;
        }
        let hits: Vec<u32> = range
            .filter(|&m| self.nodes[m as usize].file.is_some() && self.shown[m as usize].files > 0)
            .collect();
        let keep = (!on).then(|| self.first_on(hits.iter().copied())).flatten();
        let mut changed = false;
        for m in hits {
            let n = &mut self.nodes[m as usize];
            let was = n.on_files > 0;
            if was != on {
                (n.on_files, n.on_bytes) = if on { (1, n.bytes) } else { (0, 0) };
                changed = true;
            }
        }
        if changed {
            self.recount();
        }
        self.after(changed, keep);
    }

    /// The kinds of file the torrent has.
    pub fn kinds(&self) -> &[Kind] {
        &self.kinds
    }

    pub fn kind(&self) -> Option<Kind> {
        self.kind
    }

    /// Shows only files of `kind` (None: every kind).
    pub fn set_kind(&mut self, kind: Option<Kind>) {
        if self.kind != kind {
            self.kind = kind;
            self.refilter();
        }
    }

    /// Takes the search box's text (`query`) as the filter, if it changed (compiled then,
    /// once: filematch.rs).
    pub fn apply_query(&mut self) {
        let q = self.query.trim();
        if q != self.applied {
            self.applied = q.to_owned();
            self.matcher = crate::filematch::Matcher::new(q);
            self.refilter();
        }
    }

    /// The files the search (with the kind chosen) shows: those whose path matches it (so a
    /// folder's name finds what is in it), and the folders above them. Every folder shown
    /// starts open.
    fn refilter(&mut self) {
        self.rows_stale = true;
        if self.matcher.is_empty() && self.kind.is_none() {
            self.shown = Vec::new();
            self.filter_open = Vec::new();
            return;
        }
        let mut shown = vec![Shown::default(); self.nodes.len()];
        for (m, n) in self.nodes.iter().enumerate() {
            if n.file.is_some()
                && self.kind.is_none_or(|k| k == n.kind)
                && self.matcher.matches(&n.path)
            {
                shown[m].files = 1;
            }
        }
        self.shown = shown;
        self.count_shown();
        self.filter_open = vec![true; self.nodes.len()];
    }

    /// The shown files' bytes and what is chosen of them, every folder counted from its files.
    fn count_shown(&mut self) {
        for (s, n) in self.shown.iter_mut().zip(&self.nodes) {
            if n.file.is_some() {
                let hit = s.files > 0;
                s.bytes = if hit { n.bytes } else { 0 };
                s.on_files = if hit { n.on_files } else { 0 };
                s.on_bytes = if hit { n.on_bytes } else { 0 };
                s.high = if hit { n.high } else { 0 };
                s.max = if hit { n.max } else { 0 };
            } else {
                *s = Shown::default();
            }
        }
        for m in (0..self.nodes.len()).rev() {
            let p = self.nodes[m].parent;
            if p != TOP {
                let s = self.shown[m];
                let x = &mut self.shown[p as usize];
                x.files += s.files;
                x.bytes += s.bytes;
                x.on_files += s.on_files;
                x.on_bytes += s.on_bytes;
                x.high += s.high;
                x.max += s.max;
            }
        }
    }

    /// Opens or closes folder `m` (only while it is shown as it is now: filtered or not).
    pub fn toggle_open(&mut self, m: u32) {
        let open = if self.filtering() {
            &mut self.filter_open[m as usize]
        } else {
            &mut self.nodes[m as usize].open
        };
        *open = !*open;
        self.rows_stale = true;
    }

    pub fn is_open(&self, m: u32) -> bool {
        if self.filtering() {
            self.filter_open[m as usize]
        } else {
            self.nodes[m as usize].open
        }
    }

    /// The rows shown (nodes, depth first), flattened again only when a folder opened or
    /// closed or the filter changed.
    pub fn rows(&mut self) -> &[u32] {
        if self.rows_stale {
            self.rows_stale = false;
            self.flattened += 1;
            let filtering = self.filtering();
            let mut rows = Vec::new();
            let mut m = 0usize;
            while m < self.nodes.len() {
                let n = &self.nodes[m];
                if filtering && self.shown[m].files == 0 {
                    m = n.end as usize;
                    continue;
                }
                rows.push(m as u32);
                let open = if filtering {
                    self.filter_open[m]
                } else {
                    n.open
                };
                m = if n.file.is_none() && !open {
                    n.end as usize
                } else {
                    m + 1
                };
            }
            self.rows = rows;
        }
        &self.rows
    }

    /// The rows [`FileTree::rows`] made last (a painter holding the tree while it draws them).
    pub fn last_rows(&self) -> &[u32] {
        &self.rows
    }

    /// Node `m`'s name, depth, file index (None: a folder), files and bytes.
    fn node(&self, m: u32) -> &Node {
        &self.nodes[m as usize]
    }
}

fn top_level(nodes: &[Node]) -> impl Iterator<Item = u32> + '_ {
    let mut m = 0usize;
    std::iter::from_fn(move || {
        let n = nodes.get(m)?;
        let id = m as u32;
        m = n.end as usize;
        Some(id)
    })
}

// ---- the page's parts -----------------------------------------------------------------------

/// A row's height: two lines (the name, its summary), Material's 72 dp at least.
pub fn row_h() -> f32 {
    (Type::BodyLarge.line() + Type::BodyMedium.line() + 24.0).max(dp::ROW_TWO)
}

/// What a priority is called (None: a folder whose files have different ones), in the desktop's
/// Priority column and on the phone.
pub fn priority_label(p: Option<FilePriority>) -> &'static str {
    match p {
        // i18n: a torrent file's download priority: its pieces are downloaded before all others
        Some(FilePriority::Maximum) => crate::i18n::t("Maximum"),
        // i18n: a torrent file's download priority: before the Normal ones
        Some(FilePriority::High) => crate::i18n::t("High"),
        // i18n: a torrent file's download priority: the usual one
        Some(FilePriority::Normal) => crate::i18n::t("Normal"),
        // i18n: a torrent file's download priority: not downloaded at all (as its checkbox unticked)
        Some(FilePriority::Skip) => crate::i18n::t("Skip"),
        // i18n: a torrent folder's download priority when its files have different ones
        None => crate::i18n::t("Mixed"),
    }
}

/// "312 files · 4.2 GB of 38 GB chosen".
pub fn chosen_text(tree: &FileTree) -> String {
    let (files, bytes) = tree.chosen();
    let (_, total) = tree.total();
    crate::i18n::fmt(
        &crate::i18n::tn(
            files,
            // i18n: the phone's torrent files: the bar at the bottom; {n} files and {size} of {total} bytes are chosen to download (as in: 312 files · 4.2 GB of 38 GB chosen)
            "{n} file · {size} of {total} chosen",
            "{n} files · {size} of {total} chosen",
        ),
        &[
            ("size", &crate::i18n::ltr(&crate::model::size(bytes))),
            ("total", &crate::i18n::ltr(&crate::model::size(total))),
        ],
    )
}

/// A folder's summary: "312 of 2,000 files · 4.1 GB".
fn folder_text(tree: &FileTree, m: u32) -> String {
    let (files, bytes, on, _) = tree.counts(m);
    let files = u64::from(files);
    crate::i18n::fmt(
        &crate::i18n::tn(
            files,
            // i18n: the phone's torrent files: under a folder's name; {chosen} of its {n} files are chosen and {size} is the folder's size (as in: 312 of 2000 files · 4.1 GB)
            "{chosen} of {n} file · {size}",
            "{chosen} of {n} files · {size}",
        ),
        &[
            ("chosen", &crate::i18n::integer(u64::from(on))),
            ("size", &crate::i18n::ltr(&crate::model::size(bytes))),
        ],
    )
}

/// The footer's height for [`bar`]: two lines of text, as a long language may need.
pub fn bar_h() -> f32 {
    2.0 * Type::BodyLarge.line() + 16.0
}

/// The footer: what is chosen, centred in `rect`.
pub fn bar(ui: &mut Ui, rect: Rect, tree: &FileTree) {
    let t = kit::tones();
    let text = chosen_text(tree);
    let mut job = egui::text::LayoutJob::simple(
        text.clone(),
        Type::BodyLarge.font(),
        t.on_surface,
        (rect.width() - 2.0 * dp::MARGIN).max(40.0),
    );
    job.wrap.max_rows = 2;
    job.halign = egui::Align::Center;
    let g = ui.painter().layout_job(job);
    let gh = g.size().y;
    ui.painter().galley(
        pos2(rect.center().x, rect.center().y - gh / 2.0),
        g,
        t.on_surface,
    );
    let resp = ui.interact(rect, Id::unique("file-tree-bar"), Sense::hover());
    crate::winui::expose(&resp, egui::Role::Label, &text, true, None);
}

/// Rects for items `widths` wide (40 dp tall), from the reading's start, 8 dp apart, onto a
/// new line where the next doesn't fit; allocated in `ui`.
fn flow(ui: &mut Ui, widths: &[f32], h: f32) -> Vec<Rect> {
    let w = ui.available_width();
    let room = w - 2.0 * dp::MARGIN;
    let mut at = Vec::with_capacity(widths.len());
    let (mut x, mut line) = (0.0f32, 0usize);
    for &iw in widths {
        let iw = iw.min(room);
        if x > 0.0 && x + iw > room {
            x = 0.0;
            line += 1;
        }
        at.push((x, line, iw));
        x += iw + 8.0;
    }
    let lines = at.last().map_or(0, |a| a.1 + 1);
    let total = lines as f32 * (h + 8.0) + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, total), Sense::hover());
    at.into_iter()
        .map(|(x, line, iw)| {
            kit::from_start(
                kit::start_x(rect, dp::MARGIN + x),
                rect.min.y + 8.0 + line as f32 * (h + 8.0),
                iw,
                h,
            )
        })
        .collect()
}

/// A row of buttons (outlined), from the reading's start, wrapping; which was tapped.
fn buttons(ui: &mut Ui, id: Id, labels: &[&str], enabled: bool) -> Option<usize> {
    let widths: Vec<f32> = labels.iter().map(|l| kit::button_width(ui, l)).collect();
    let rects = flow(ui, &widths, 40.0);
    let mut hit = None;
    for (k, (r, l)) in rects.into_iter().zip(labels).enumerate() {
        if kit::button(ui, r, id.with(k), l, kit::Style::Outlined, enabled, false).clicked() {
            hit = Some(k);
        }
    }
    hit
}

/// From how many files the list has its search box and kind chips.
const SEARCH_FROM: u64 = 10;

/// The list: the search box, the kind chips (when the torrent has more than one kind), Select
/// all / Select none / Invert, what the filter shows with Select these / Leave these out, the
/// note of a file kept, then the rows, of which only those on screen are laid out and drawn.
/// `summary` says a file's line under its name (its index in the torrent, whether chosen).
/// Changes are the tree's ([`FileTree::take_changed`]).
pub fn list(
    ui: &mut Ui,
    id: Id,
    tree: &mut FileTree,
    summary: &dyn Fn(usize, bool) -> String,
    enabled: bool,
) {
    let t = kit::tones();
    // The search box and the kinds, for a torrent of more than a few files.
    let many = tree.total().0 >= SEARCH_FROM;
    if many {
        let w = ui.available_width();
        let (sr, _) = ui.allocate_exact_size(vec2(w, dp::ROW_ONE + 16.0), Sense::hover());
        let _ = kit::search_bar(
            ui,
            sr.shrink2(vec2(dp::MARGIN, 8.0)),
            id.with("search"),
            &mut tree.query,
            crate::filematch::hint(),
        );
        tree.apply_query();
        if tree.query_invalid() {
            kit::paragraph(
                ui,
                crate::filematch::invalid_text(),
                Type::BodyMedium.font(),
                t.error,
                8.0,
                0.0,
            );
        }
    }
    if many && tree.kinds().len() > 1 {
        let kinds = tree.kinds().to_vec();
        let chosen = tree.kind();
        let widths: Vec<f32> = kinds
            .iter()
            .map(|k| kit::chip_width(ui, k.label(), chosen == Some(*k)))
            .collect();
        let rects = flow(ui, &widths, 32.0);
        for (r, k) in rects.into_iter().zip(kinds) {
            let on = chosen == Some(k);
            if kit::chip(ui, r, id.with(("kind", k as u8)), k.label(), on).clicked() {
                kit::haptic();
                tree.set_kind((!on).then_some(k));
            }
        }
    }
    let all_labels = [
        crate::i18n::t("Select all"),
        crate::i18n::t("Select none"),
        // i18n: the phone's torrent files: a button that chooses the files not chosen and leaves out the chosen ones
        crate::i18n::t("Invert"),
    ];
    match buttons(ui, id.with("all"), &all_labels, enabled) {
        Some(0) => tree.select_all(),
        Some(1) => tree.select_none(),
        Some(2) => tree.invert(),
        _ => {}
    }
    if tree.filtering() {
        let n = tree.matching();
        let says = crate::i18n::tn(
            n,
            // i18n: the phone's torrent files: how many files the search and the kind filter show
            "{n} file matches",
            "{n} files match",
        );
        kit::paragraph(
            ui,
            &says,
            Type::BodyMedium.font(),
            t.on_surface_variant,
            8.0,
            0.0,
        );
        let these = [
            // i18n: the phone's torrent files: a button that chooses every file the search and the kind filter show
            crate::i18n::t("Select these"),
            // i18n: the phone's torrent files: a button that leaves out every file the search and the kind filter show
            crate::i18n::t("Leave these out"),
        ];
        match buttons(ui, id.with("these"), &these, enabled && n > 0) {
            Some(0) => tree.set_matching(true),
            Some(1) => tree.set_matching(false),
            _ => {}
        }
    }
    if let Some(note) = tree.note() {
        let note = note.to_owned();
        kit::paragraph(
            ui,
            &note,
            Type::BodyMedium.font(),
            t.on_surface_variant,
            8.0,
            0.0,
        );
    }
    ui.add_space(8.0);
    kit::divider(ui, 0.0);
    rows(ui, id, tree, summary, enabled);
    priority_sheet(ui.ctx(), id, tree);
}

/// The sheet a row's priority button opens (#2738): Maximum, High, Normal, Skip, the one it has
/// marked; a folder's sets every file in it (while filtering, those it shows). A tap sets it and
/// closes the sheet.
fn priority_sheet(ctx: &egui::Context, id: Id, tree: &mut FileTree) {
    let Some(m) = tree.sheet.filter(|m| (*m as usize) < tree.nodes.len()) else {
        tree.sheet = None;
        return;
    };
    let title = crate::i18n::isolate(&tree.nodes[m as usize].name);
    let now = tree.priority(m);
    let mut picked = None;
    let mut rename = false;
    let renames = tree.renames;
    let (_, closed) = kit::sheet(ctx, id.with("priority-sheet"), Some(&title), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for p in FilePriority::ALL {
            let row = kit::Row::new(priority_label(Some(p)))
                .trailing(kit::Trailing::Radio(now == Some(p)));
            if kit::row(ui, id.with(("priority-option", p as u8)), &row).clicked() {
                picked = Some(p);
            }
        }
        // Rename, under the priorities (#2738).
        if renames {
            kit::divider(ui, 0.0);
            let row = kit::Row::new(crate::i18n::t("Rename")).icon(crate::app::phone::Ico::Pencil);
            if kit::row(ui, id.with("rename-option"), &row).clicked() {
                rename = true;
            }
        }
    });
    if rename {
        tree.rename = Some(m);
        tree.sheet = None;
    } else if let Some(p) = picked {
        kit::haptic();
        tree.set_priority(&[m], p);
        tree.sheet = None;
    } else if closed {
        tree.sheet = None;
    }
}

/// The rows: the whole list's height is allocated, and only the rows inside the scrolled
/// view are laid out, drawn and given their touch areas.
fn rows(
    ui: &mut Ui,
    id: Id,
    tree: &mut FileTree,
    summary: &dyn Fn(usize, bool) -> String,
    enabled: bool,
) {
    let t = kit::tones();
    let h = row_h();
    let count = tree.rows().len();
    if count == 0 {
        // i18n: the phone's torrent files: the search and the kind filter show no file
        let s = crate::i18n::t("No files match");
        kit::paragraph(
            ui,
            s,
            Type::BodyLarge.font(),
            t.on_surface_variant,
            24.0,
            8.0,
        );
        tree.drawn = 0;
        return;
    }
    let w = ui.available_width();
    let (all, _) = ui.allocate_exact_size(vec2(w, h * count as f32), Sense::hover());
    let view = ui.clip_rect();
    let first = (((view.top() - all.top()) / h).floor().max(0.0) as usize).min(count);
    let last = (((view.bottom() - all.top()) / h).ceil().max(0.0) as usize).min(count);
    tree.drawn = last.saturating_sub(first);
    let mut toggle = None;
    let mut open = None;
    for k in first..last {
        let m = tree.rows()[k];
        let r = Rect::from_min_size(pos2(all.min.x, all.min.y + h * k as f32), vec2(w, h));
        match row(ui, id, tree, m, r, summary, enabled) {
            RowTap::Check => toggle = Some(m),
            RowTap::Open => open = Some(m),
            RowTap::Priority => tree.sheet = Some(m),
            RowTap::None => {}
        }
    }
    if let Some(m) = toggle {
        kit::haptic();
        tree.toggle(m);
    }
    if let Some(m) = open {
        tree.toggle_open(m);
    }
}

enum RowTap {
    None,
    Check,
    Open,
    /// Its priority button: the sheet that sets it.
    Priority,
}

/// One row at `r`: the check (a folder's three states), the folder or file icon, the name and
/// its summary, and a folder's open / closed sign at the end. A file's row is its check; a
/// folder's check is its own target, the rest of the row opens it.
fn row(
    ui: &mut Ui,
    id: Id,
    tree: &FileTree,
    m: u32,
    r: Rect,
    summary: &dyn Fn(usize, bool) -> String,
    enabled: bool,
) -> RowTap {
    let t = kit::tones();
    let n = tree.node(m);
    let is_dir = n.file.is_none();
    let state = tree.tri(m);
    // Deeper levels step in 16 dp each, up to five.
    let indent = 4.0 + 16.0 * f32::from(n.depth.min(5));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let check_hit = kit::from_start(kit::start_x(r, indent), r.min.y, dp::TOUCH, r.height());
    let check_c = check_hit.center();
    let name = crate::i18n::isolate(&n.name);
    let sub = match n.file {
        Some(i) => summary(i, state == Tri::All),
        None => folder_text(tree, m),
    };
    // Its priority after the rest when it isn't the usual one (#2738): High, Maximum, or a
    // folder's Mixed.
    let sub = match tree.priority(m) {
        p @ (Some(FilePriority::High | FilePriority::Maximum) | None) => {
            format!("{sub} · {}", priority_label(p))
        }
        Some(_) => sub,
    };
    let mut tap = RowTap::None;
    if is_dir {
        let rest = if crate::i18n::rtl() {
            Rect::from_min_max(r.min, pos2(check_hit.min.x, r.max.y))
        } else {
            Rect::from_min_max(pos2(check_hit.max.x, r.min.y), r.max)
        };
        let row_resp = ui.interact(rest, id.with(("open", m)), sense);
        if enabled {
            kit::pressed(ui, rest, &row_resp, 0.0, t.on_surface);
        }
        let open = tree.is_open(m);
        let speech = format!("{name}, {sub}");
        crate::winui::expose(&row_resp, egui::Role::Button, &speech, enabled, None);
        let check = ui.interact(check_hit, id.with(("check", m)), sense);
        if enabled {
            let ring = Rect::from_center_size(check_c, vec2(40.0, 40.0));
            kit::pressed(ui, ring, &check, 20.0, t.on_surface);
        }
        crate::winui::expose(
            &check,
            egui::Role::CheckBox,
            &name,
            enabled,
            (state != Tri::Some).then_some(state == Tri::All),
        );
        if check.clicked() {
            tap = RowTap::Check;
        } else if row_resp.clicked() {
            tap = RowTap::Open;
        }
        // Material's expand sign: down while closed, up while open.
        let c = pos2(kit::end_x(r, dp::MARGIN + 12.0), r.center().y);
        let dy = if open { -3.0 } else { 3.0 };
        let ink = if enabled {
            t.on_surface_variant
        } else {
            kit::disabled(t.on_surface_variant)
        };
        ui.painter().line(
            vec![
                pos2(c.x - 6.0, c.y - dy),
                pos2(c.x, c.y + dy),
                pos2(c.x + 6.0, c.y - dy),
            ],
            egui::Stroke::new(1.8, ink),
        );
    } else {
        let resp = ui.interact(r, id.with(("file", m)), sense);
        if enabled {
            kit::pressed(ui, r, &resp, 0.0, t.on_surface);
        }
        let speech = format!("{name}, {sub}");
        crate::winui::expose(
            &resp,
            egui::Role::CheckBox,
            &speech,
            enabled,
            Some(state == Tri::All),
        );
        if resp.clicked() {
            tap = RowTap::Check;
        }
    }
    // The priority button at the end (before a folder's open sign): over the row, so a tap on
    // it isn't the row's.
    let more_c = pos2(
        kit::end_x(
            r,
            if is_dir {
                dp::MARGIN + 24.0 + 4.0 + dp::TOUCH / 2.0
            } else {
                4.0 + dp::TOUCH / 2.0
            },
        ),
        r.center().y,
    );
    if enabled {
        // Named after its row (each row has one): a screen reader moving button to button
        // tells which file's priority this is.
        let label = crate::i18n::fmt(
            // i18n: the phone's torrent files: what a screen reader says for the button that sets a file's (or folder's) download priority; {file} is the file's or folder's name, {priority} its priority now
            crate::i18n::t("Priority of {file}: {priority}"),
            &[
                ("file", name.as_str()),
                ("priority", priority_label(tree.priority(m))),
            ],
        );
        let more = kit::icon_button(
            ui,
            more_c,
            id.with(("priority", m)),
            Ico::More,
            &label,
            t.on_surface_variant,
        );
        if more.clicked() {
            tap = RowTap::Priority;
        }
    }
    kit::check_box(ui, check_c, state == Tri::All, state == Tri::Some, enabled);
    let icon_x = indent + dp::TOUCH + 12.0;
    crate::app::phone::icon(
        ui.painter(),
        pos2(kit::start_x(r, icon_x), r.center().y),
        dp::ICON,
        if is_dir { Ico::Folder } else { Ico::File },
        if enabled {
            t.on_surface_variant
        } else {
            kit::disabled(t.on_surface_variant)
        },
        1.8,
    );
    let text_x = icon_x + 12.0 + dp::MARGIN;
    let end_room = if is_dir {
        dp::MARGIN + 24.0 + 4.0 + dp::TOUCH
    } else {
        4.0 + dp::TOUCH
    };
    let tw = (r.width() - text_x - end_room).max(40.0);
    let ink = |c: egui::Color32| if enabled { c } else { kit::disabled(c) };
    let title = kit::layout(ui, &name, Type::BodyLarge.font(), ink(t.on_surface), tw, 1);
    let line = kit::layout(
        ui,
        &sub,
        Type::BodyMedium.font(),
        ink(t.on_surface_variant),
        tw,
        1,
    );
    let th = title.size().y + line.size().y;
    let y = r.center().y - th / 2.0;
    let x = kit::start_x(r, text_x);
    let title_h = title.size().y;
    kit::draw_from_start(ui, title, x, y);
    kit::draw_from_start(ui, line, x, y + title_h);
    tap
}

/// The page over the add sheet (torrentphone.rs) that holds the list, its bar at the bottom.
/// True once it went back.
pub fn page(
    ctx: &egui::Context,
    id: Id,
    tree: &mut FileTree,
    summary: &dyn Fn(usize, bool) -> String,
) -> bool {
    // The bar reads the tree as the list left it this frame.
    let tree = std::cell::RefCell::new(tree);
    let (_, _, back) = kit::page_plain_footer(
        ctx,
        id,
        crate::i18n::t("Files"),
        false,
        |ui| list(ui, id.with("list"), &mut tree.borrow_mut(), summary, true),
        bar_h(),
        |ui, r| bar(ui, r, &tree.borrow()),
    );
    back
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(index: usize, path: &str, size: u64) -> Entry {
        Entry {
            index,
            path: path.into(),
            size,
            chosen: true,
            level: 0,
            padding: false,
        }
    }

    fn names(tree: &mut FileTree) -> Vec<String> {
        let rows = tree.rows().to_vec();
        rows.iter()
            .map(|&m| {
                let n = tree.node(m);
                format!("{}{}", "  ".repeat(n.depth as usize), n.name)
            })
            .collect()
    }

    /// 10,000 files in 200 folders of 50 under one top folder: "Set/Album NNN/Track NN.mp3", and
    /// a cover in each folder.
    fn big() -> FileTree {
        let mut files = Vec::new();
        for a in 0..200 {
            for k in 0..49 {
                files.push(entry(
                    files.len(),
                    &format!("Set/Album {a:03}/Track {k:02}.mp3"),
                    4_000_000,
                ));
            }
            files.push(entry(
                files.len(),
                &format!("Set/Album {a:03}/cover.jpg"),
                100_000,
            ));
        }
        assert_eq!(files.len(), 10_000);
        FileTree::new(files, true)
    }

    #[test]
    fn nested_paths_make_folders_first_in_counting_order() {
        let mut tree = FileTree::new(
            vec![
                entry(0, "b.txt", 1),
                entry(1, "Album 10/Track 1.mp3", 2),
                entry(2, "Album 2/Track 10.mp3", 3),
                entry(3, "Album 2/Track 9.mp3", 4),
                entry(4, "Album 2/Disc 1/Intro.mp3", 5),
                entry(5, "a.txt", 6),
            ],
            false,
        );
        // Two folders at the top: none opens by itself.
        assert_eq!(names(&mut tree), ["Album 2", "Album 10", "a.txt", "b.txt"]);
        let album2 = tree.rows()[0];
        tree.toggle_open(album2);
        assert_eq!(
            names(&mut tree),
            [
                "Album 2",
                "  Disc 1",
                "  Track 9.mp3",
                "  Track 10.mp3",
                "Album 10",
                "a.txt",
                "b.txt"
            ]
        );
        assert_eq!(tree.total(), (6, 21));
        let n = tree.node(album2);
        assert_eq!((n.files, n.bytes), (3, 12));
    }

    #[test]
    fn one_top_folder_starts_open_and_flat_and_single_files_are_rows() {
        let mut one = FileTree::new(
            vec![entry(0, "Set/x.mp3", 1), entry(1, "Set/Sub/y.mp3", 1)],
            false,
        );
        assert_eq!(names(&mut one), ["Set", "  Sub", "  x.mp3"]);
        let mut flat = FileTree::new(vec![entry(0, "a", 1), entry(1, "b", 1)], false);
        assert_eq!(names(&mut flat), ["a", "b"]);
        let mut single = FileTree::new(vec![entry(0, "film.mkv", 9)], true);
        assert_eq!(names(&mut single), ["film.mkv"]);
        assert_eq!(single.total(), (1, 9));
    }

    #[test]
    fn odd_separators_and_padding_files() {
        let mut tree = FileTree::new(
            vec![
                entry(0, "Set\\Disc 1\\a.flac", 1),
                entry(1, "Set//Disc 1/./b.flac", 1),
                entry(2, "/Set/Disc 1/c.flac/", 1),
                Entry {
                    padding: true,
                    ..entry(3, ".pad/16384", 16384)
                },
            ],
            false,
        );
        let set = tree.rows()[0];
        assert!(tree.is_open(set));
        let disc = tree.rows()[1];
        tree.toggle_open(disc);
        assert_eq!(
            names(&mut tree),
            ["Set", "  Disc 1", "    a.flac", "    b.flac", "    c.flac"]
        );
        assert_eq!(tree.total(), (3, 3));
        assert!(!tree.is_chosen(3));
    }

    #[test]
    fn a_folders_check_has_three_states_and_counts_follow() {
        let mut tree = big();
        let album = tree.rows()[1];
        assert_eq!(tree.node(album).name, "Album 000");
        assert_eq!(tree.tri(album), Tri::All);
        assert_eq!(tree.chosen(), (10_000, 200 * (49 * 4_000_000 + 100_000)));
        // Leave the whole folder out: one tap.
        tree.toggle(album);
        assert_eq!(tree.tri(album), Tri::None);
        let set = tree.rows()[0];
        assert_eq!(tree.tri(set), Tri::Some);
        assert_eq!(tree.chosen().0, 9_950);
        assert_eq!(tree.node(set).on_files, 9_950);
        assert_eq!(tree.node(set).on_bytes, 199 * (49 * 4_000_000 + 100_000));
        // One file back: the folder is "some".
        tree.toggle_open(album);
        let first_file = tree.rows()[2];
        tree.toggle(first_file);
        assert_eq!(tree.tri(album), Tri::Some);
        assert_eq!(tree.node(album).on_files, 1);
        assert_eq!(tree.chosen().0, 9_951);
        // A "some" folder's check takes it whole.
        tree.toggle(album);
        assert_eq!(tree.tri(album), Tri::All);
        assert_eq!(tree.tri(set), Tri::All);
        // Everything the other way round: none, but the first file (Album 000's cover).
        tree.invert();
        assert_eq!(tree.chosen(), (1, 100_000));
        assert!(tree.note().is_some());
    }

    #[test]
    fn search_and_kind_filters_keep_their_folders() {
        let mut tree = big();
        tree.query = "track 07".into();
        tree.apply_query();
        assert!(tree.filtering());
        assert_eq!(tree.matching(), 200);
        let rows = names(&mut tree);
        assert_eq!(rows[0], "Set");
        assert_eq!(rows[1], "  Album 000");
        assert_eq!(rows[2], "    Track 07.mp3");
        assert_eq!(rows.len(), 1 + 200 * 2);
        // A folder's name matches: everything in it.
        tree.query = "album 004".into();
        tree.apply_query();
        assert_eq!(tree.matching(), 50);
        // Pictures only, then that folder's picture only.
        tree.set_kind(Some(Kind::Pictures));
        assert_eq!(tree.matching(), 1);
        tree.query.clear();
        tree.apply_query();
        assert_eq!(tree.matching(), 200);
        assert_eq!(tree.kinds(), [Kind::Audio, Kind::Pictures]);
        // Leave the covers out, then bring them back.
        tree.set_matching(false);
        assert_eq!(tree.chosen().0, 9_800);
        // While filtering, a folder's check is of the files it shows (all covers out); the
        // whole folder is partly chosen.
        let set = tree.rows()[0];
        assert_eq!(tree.tri(set), Tri::None);
        assert_eq!(tree.node(set).on_files, 9_800);
        tree.set_matching(true);
        assert_eq!(tree.chosen().0, 10_000);
        // No filter: the tree as it was (one top folder open, albums closed).
        tree.set_kind(None);
        assert!(!tree.filtering());
        assert_eq!(tree.rows().len(), 201);
        tree.query = "nothing like it".into();
        tree.apply_query();
        assert!(tree.filtering());
        assert_eq!(tree.matching(), 0);
        assert!(tree.rows().is_empty());
        assert_eq!(Kind::of("a.MKV"), Kind::Video);
        assert_eq!(Kind::of("a.7z"), Kind::Archives);
        assert_eq!(Kind::of("a.iso"), Kind::Archives);
        assert_eq!(Kind::of("a.flac"), Kind::Audio);
        assert_eq!(Kind::of("readme"), Kind::Other);
        assert_eq!(Kind::of("a.nfo"), Kind::Other);
    }

    /// A show: two seasons with videos, subtitles beside them and in Subs folders, samples.
    fn show() -> FileTree {
        let paths = [
            ("Show/Season 1/E01.mkv", 700),
            ("Show/Season 1/E01.srt", 1),
            ("Show/Season 1/Subs/E01.ar.srt", 2),
            ("Show/Season 1/Sample/e01-sample.mkv", 30),
            ("Show/Season 2/E01.mkv", 800),
            ("Show/Season 2/E01.srt", 3),
            ("Show/Season 2/Subs/E01.ar.srt", 4),
            ("Show/Extras/Making of.mp4", 500),
            ("Show/readme.txt", 5),
        ];
        let files = paths.iter().enumerate().map(|(i, (p, s))| entry(i, p, *s));
        FileTree::new(files, false)
    }

    fn search(tree: &mut FileTree, q: &str) -> Vec<String> {
        tree.query = q.into();
        tree.apply_query();
        names(tree)
    }

    #[test]
    fn a_pattern_shows_its_files_in_their_folders() {
        let mut tree = show();
        // As it starts: the one top folder open, the seasons closed.
        assert_eq!(tree.rows().len(), 5);
        let rows = search(&mut tree, "*.srt");
        assert_eq!(
            rows,
            [
                "Show",
                "  Season 1",
                "    Subs",
                "      E01.ar.srt",
                "    E01.srt",
                "  Season 2",
                "    Subs",
                "      E01.ar.srt",
                "    E01.srt",
            ]
        );
        assert_eq!(tree.shown_total(), (4, 10));
        let show = tree.rows()[0];
        let season1 = tree.rows()[1];
        // A folder counts what it shows: 2 files, 3 bytes, all chosen.
        assert_eq!(tree.counts(season1), (2, 3, 2, 3));
        // Its check leaves out the subtitles it shows, and nothing else.
        tree.toggle(season1);
        assert!(tree.take_changed());
        assert_eq!(tree.counts(season1), (2, 3, 0, 0));
        assert_eq!(tree.tri(season1), Tri::None);
        assert_eq!(tree.tri(show), Tri::Some);
        assert!(tree.is_chosen(0) && !tree.is_chosen(1) && !tree.is_chosen(2));
        assert_eq!(tree.chosen(), (7, 2_042));
        // Leave these out / Select these: every file shown.
        tree.set_matching(false);
        assert_eq!(tree.chosen(), (5, 2_035));
        assert_eq!(tree.tri(show), Tri::None);
        tree.set_matching(true);
        assert_eq!(tree.chosen(), (9, 2_045));
        // Paths, excludes and a regular expression.
        assert_eq!(
            search(&mut tree, "Season 1/*.srt"),
            ["Show", "  Season 1", "    E01.srt"]
        );
        assert_eq!(search(&mut tree, "*.mkv !*sample*").len(), 5);
        assert_eq!(
            search(&mut tree, r"/season 2/.*\.srt$/"),
            [
                "Show",
                "  Season 2",
                "    Subs",
                "      E01.ar.srt",
                "    E01.srt",
            ]
        );
        // A closed folder while filtering hides its rows; the tree's own stay as they were.
        let season2 = tree.rows()[1];
        tree.toggle_open(season2);
        assert_eq!(tree.rows().len(), 2);
        // A bad expression filters nothing and says so.
        assert_eq!(search(&mut tree, "/(oops/").len(), 5);
        assert!(tree.query_invalid() && !tree.filtering());
        // Cleared: the tree as it was.
        assert_eq!(search(&mut tree, "").len(), 5);
        assert!(!tree.query_invalid());
        assert!(tree.is_open(show) && !tree.is_open(season1));
    }

    #[test]
    fn select_none_keeps_one_file_and_says_which() {
        let mut tree = big();
        // The first file in the list stays: Album 000's cover (index 49).
        tree.select_none();
        assert_eq!(tree.chosen(), (1, 100_000));
        assert_eq!(tree.chosen_files(), [49]);
        let note = tree.note().unwrap().to_owned();
        assert!(note.contains("cover.jpg"), "{note}");
        // The next action clears it.
        tree.select_all();
        assert!(tree.note().is_none());
        assert_eq!(tree.chosen().0, 10_000);
        // Leaving out the last chosen folder keeps its first file.
        let mut two = FileTree::new(vec![entry(0, "A/x", 1), entry(1, "B/y", 1)], true);
        let (a, b) = (two.rows()[0], two.rows()[1]);
        two.toggle(a);
        assert!(two.note().is_none());
        two.toggle(b);
        assert_eq!(two.chosen_files(), [1]);
        assert!(two.note().is_some());
        // Where none may be chosen (the add sheet), none is.
        let mut free = FileTree::new(vec![entry(0, "A/x", 1), entry(1, "B/y", 1)], false);
        free.select_none();
        assert_eq!(free.chosen(), (0, 0));
        assert!(free.note().is_none());
        free.invert();
        assert_eq!(free.chosen(), (2, 2));
    }

    #[test]
    fn one_action_is_one_change_however_many_files() {
        let mut tree = big();
        assert!(!tree.take_changed());
        let album = tree.rows()[1];
        tree.toggle(album);
        assert!(tree.take_changed());
        assert!(!tree.take_changed());
        // Opening a folder or searching changes nothing chosen.
        tree.toggle_open(album);
        tree.query = "cover".into();
        tree.apply_query();
        assert!(!tree.take_changed());
        // Select all when all are already chosen: nothing to send.
        let mut full = FileTree::new(vec![entry(0, "a", 1)], true);
        full.select_all();
        assert!(!full.take_changed());
    }

    /// #2738: priorities per file and per folder; Skip is the check off, and a file chosen
    /// again is Normal; a folder shows its files' one or none (mixed); what the engine gets.
    #[test]
    fn priorities_per_file_and_folder() {
        let mut tree = show();
        let named = |tree: &FileTree, name: &str| {
            tree.nodes.iter().position(|n| n.name == name).unwrap() as u32
        };
        let show_dir = named(&tree, "Show");
        let season1 = named(&tree, "Season 1");
        let season2 = named(&tree, "Season 2");
        assert_eq!(tree.priority(show_dir), Some(FilePriority::Normal));
        assert!(tree.priorities().is_empty());
        assert!(!tree.take_priorities_changed());
        // A whole folder Maximum: every file in it, and the folder above is mixed.
        tree.set_priority(&[season2], FilePriority::Maximum);
        assert!(tree.take_priorities_changed());
        assert!(!tree.take_changed(), "nothing chosen or left out");
        assert_eq!(tree.priority(season2), Some(FilePriority::Maximum));
        assert_eq!(tree.priority(show_dir), None);
        assert_eq!(tree.priorities(), [0, 0, 0, 0, 2, 2, 2]);
        // One file of it High, another file elsewhere High: several picked rows at once.
        let e01 = tree.by_file[&4];
        tree.set_priority(&[e01, tree.by_file[&8]], FilePriority::High);
        assert_eq!(tree.priority(season2), None);
        assert_eq!(
            tree.priority_of(&[e01, tree.by_file[&8]]),
            Some(FilePriority::High)
        );
        assert_eq!(tree.priority_of(&[e01, season2]), None);
        assert_eq!(tree.priorities(), [0, 0, 0, 0, 1, 2, 2, 0, 1]);
        // Skip is the check off: left out, its priority gone; chosen again it is Normal.
        tree.set_priority(&[season1], FilePriority::Skip);
        assert!(tree.take_changed());
        assert_eq!(tree.tri(season1), Tri::None);
        assert_eq!(tree.priority(season1), Some(FilePriority::Skip));
        assert_eq!(tree.chosen_files(), [4, 5, 6, 7, 8]);
        tree.toggle(season2);
        assert_eq!(tree.priority(season2), Some(FilePriority::Skip));
        assert!(tree.take_priorities_changed());
        assert_eq!(tree.priorities(), [0, 0, 0, 0, 0, 0, 0, 0, 1]);
        tree.toggle(season2);
        assert_eq!(tree.priority(season2), Some(FilePriority::Normal));
        // A priority chooses what it is given.
        tree.set_priority(&[season1], FilePriority::High);
        assert!(tree.take_changed());
        assert_eq!(tree.tri(season1), Tri::All);
        assert_eq!(tree.priorities(), [1, 1, 1, 1, 0, 0, 0, 0, 1]);
        // Invert and Select none drop the priorities of what they leave out.
        tree.invert();
        assert!(tree.priorities().is_empty());
        tree.select_all();
        assert_eq!(tree.priority(show_dir), Some(FilePriority::Normal));
        // While filtering, a folder's priority is of the files it shows, and setting it sets
        // only those.
        tree.query = "*.srt".into();
        tree.apply_query();
        tree.set_priority(&[season1], FilePriority::Maximum);
        assert_eq!(tree.priority(season1), Some(FilePriority::Maximum));
        assert_eq!(tree.priorities(), [0, 2, 2]);
        tree.query.clear();
        tree.apply_query();
        assert_eq!(tree.priority(season1), None);
        // Saved levels come back as the tree is made; a file left out has none.
        let entries = [(0, "a", true, 2), (1, "b", true, 1), (2, "c", false, 2)];
        let again = FileTree::new(
            entries.iter().map(|&(index, path, chosen, level)| Entry {
                index,
                path: path.into(),
                size: 1,
                chosen,
                level,
                padding: false,
            }),
            true,
        );
        assert_eq!(again.priorities(), [2, 1]);
        // Skip on everything where one file must stay: the first stays, Normal.
        let mut keep = FileTree::new(vec![entry(0, "A/x", 1), entry(1, "B/y", 1)], true);
        let (a, b) = (keep.rows()[0], keep.rows()[1]);
        keep.set_priority(&[a, b], FilePriority::Maximum);
        keep.set_priority(&[a, b], FilePriority::Skip);
        assert_eq!(keep.chosen_files(), [0]);
        assert!(keep.note().is_some());
        assert!(keep.priorities().is_empty());
        assert_eq!(keep.priority(a), Some(FilePriority::Normal));
    }

    /// #2738: each row's priority button names its file or folder, so a screen reader moving
    /// from button to button tells which one it sets; and says the priority it has now.
    #[test]
    fn each_priority_button_names_its_row() {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        crate::winui::install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        ctx.enable_accesskit();
        let mut tree = FileTree::new(
            vec![
                entry(0, "Clip one.mkv", 1),
                entry(1, "Clip two.srt", 1),
                entry(2, "Extras/notes.txt", 1),
            ],
            true,
        );
        let two = tree.by_file[&1];
        tree.set_priority(&[two], FilePriority::High);
        let summary = |_: usize, _: bool| -> String { "1 B".to_owned() };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 780.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            list(
                ui,
                Id::unique("t-priority-names"),
                &mut tree,
                &summary,
                true,
            );
        });
        out.textures_delta.clear();
        let update = out
            .platform_output
            .accesskit_update
            .expect("AccessKit is on");
        let mut said: Vec<String> = update
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == egui::accesskit::Role::Button)
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .filter(|l| l.starts_with("Priority"))
            .collect();
        said.sort();
        let named = |name: &str, p: &str| {
            crate::i18n::fmt(
                "Priority of {file}: {priority}",
                &[("file", &crate::i18n::isolate(name)), ("priority", p)],
            )
        };
        assert_eq!(
            said,
            [
                named("Clip one.mkv", "Normal"),
                named("Clip two.srt", "High"),
                named("Extras", "Normal"),
            ]
        );
    }

    /// A frame of the list over 10,000 files in 200 open folders, in a phone-sized scrolled
    /// page: only the rows on screen are drawn, the rows are flattened once for many frames,
    /// and a folder's check doesn't flatten them again.
    #[test]
    fn ten_thousand_files_draw_only_the_rows_on_screen() {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        crate::winui::install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        let mut tree = big();
        // Every album open: 10,201 rows.
        let albums: Vec<u32> = tree.rows()[1..].to_vec();
        for a in albums {
            tree.toggle_open(a);
        }
        assert_eq!(tree.rows().len(), 10_201);
        let flattened = tree.flattened;
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 780.0));
        let bound = (780.0 / row_h()).ceil() as usize + 1;
        let summary = |_: usize, on: bool| -> String {
            if on { "3.8 MB · 0%" } else { "Skipped" }.to_owned()
        };
        let frame = |tree: &mut FileTree, offset: f32| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let started = std::time::Instant::now();
            let mut out = ctx.run_ui(input, |ui| {
                egui::ScrollArea::vertical()
                    .vertical_scroll_offset(offset)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        list(ui, Id::unique("t-tree"), tree, &summary, true);
                    });
            });
            let took = started.elapsed();
            out.textures_delta.clear();
            took
        };
        let mut times = Vec::new();
        for k in 0..60 {
            let offset = k as f32 * 7_000.0;
            times.push(frame(&mut tree, offset));
            assert!(tree.drawn > 0, "frame {k}");
            assert!(tree.drawn <= bound, "frame {k}: {} rows drawn", tree.drawn);
        }
        assert_eq!(tree.flattened, flattened);
        // A folder's check: counts change, the rows stay.
        let album = tree.rows()[1];
        tree.toggle(album);
        frame(&mut tree, 0.0);
        assert_eq!(tree.flattened, flattened);
        times.sort();
        eprintln!(
            "10,201 rows: {} drawn a frame (bound {bound}); frame time median {:?}, max {:?}",
            tree.drawn,
            times[times.len() / 2],
            times[times.len() - 1]
        );
    }
}
