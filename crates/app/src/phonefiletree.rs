//! A torrent's files on a phone, as a folder tree (#2601): the add sheet's file choice
//! (torrentphone.rs) and the Torrent files page (torrentfiles.rs) both draw this one list.
//!
//! - [`FileTree`], the model (no egui): the torrent's paths as folders and files, each node
//!   with its files and bytes and how many of them are chosen, kept up to date as they change
//!   (a folder of 2,000 files taken or left updates that folder and the folders above it, never
//!   the whole torrent); a folder is all, some or none chosen ([`Tri`]). The open tree is
//!   flattened into the rows shown, kept until a folder opens or closes or the filter changes.
//!   A search and a kind of file (audio, video, pictures, archives, other) filter it; "Select
//!   these" and "Leave these out" act on what the filter shows. Padding files are left out.
//! - [`list`], the page's part: the search box, the kind chips, Select all / Select none /
//!   Invert, then the rows; only the rows on screen are laid out and drawn, so 10,000 files
//!   scroll as 10 do. A folder's check takes or leaves it whole, a tap on the row opens it.
//! - [`bar`], the page's footer: "312 files · 4.2 GB of 38 GB chosen".
//!
//! Where the torrent needs one file at least (one already added: Torrent files), an action
//! that would leave none keeps the first file it would have left out and says which.

use std::collections::HashMap;

use egui::{Id, Rect, Sense, Ui, pos2, vec2};

use crate::app::phone::Ico;
use crate::phonekit::{self as kit, Type, dp};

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
    /// A padding file (BEP 47): never shown.
    pub padding: bool,
}

/// No parent: a node at the top.
const TOP: u32 = u32::MAX;

struct Node {
    name: String,
    /// `name` in lower case, for the search.
    lower: String,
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
    /// The search box's text, and the search and kind the filter was worked out for.
    pub query: String,
    applied: String,
    kind: Option<Kind>,
    /// While filtering: the matching files under each node (0: not shown).
    matches: Vec<u32>,
    /// While filtering: which folders are open (all, at first).
    filter_open: Vec<bool>,
    rows: Vec<u32>,
    rows_stale: bool,
    changed: bool,
    note: Option<String>,
    /// The kinds of file the torrent has.
    kinds: Vec<Kind>,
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
            file: Option<(usize, u64, bool)>,
            kids: Vec<usize>,
            dirs: HashMap<String, usize>,
        }
        let mut trie = vec![T {
            name: String::new(),
            file: None,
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
            trie.push(T {
                name,
                file: Some((e.index, e.size, e.chosen)),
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
            let (file, files, bytes, on) = match n.file {
                Some((i, size, on)) => (Some(i), 1, size, on),
                None => (None, 0, 0, false),
            };
            nodes.push(Node {
                lower: n.name.to_lowercase(),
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
                open: false,
            });
            stack.extend(n.kids.iter().rev().map(|&k| (k, id, depth + 1)));
        }
        // Subtrees' ends and totals, from the leaves up (a parent comes before its children).
        for m in (0..nodes.len()).rev() {
            let p = nodes[m].parent;
            if p != TOP {
                let (end, files, bytes, on_files, on_bytes) = {
                    let n = &nodes[m];
                    (n.end, n.files, n.bytes, n.on_files, n.on_bytes)
                };
                let pn = &mut nodes[p as usize];
                pn.end = pn.end.max(end);
                pn.files += files;
                pn.bytes += bytes;
                pn.on_files += on_files;
                pn.on_bytes += on_bytes;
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
        FileTree {
            nodes,
            by_file,
            keep_one,
            query: String::new(),
            applied: String::new(),
            kind: None,
            matches: Vec::new(),
            filter_open: Vec::new(),
            rows: Vec::new(),
            rows_stale: true,
            changed: false,
            note: None,
            kinds,
            flattened: 0,
            drawn: 0,
        }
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
    pub fn tri(&self, m: u32) -> Tri {
        let n = &self.nodes[m as usize];
        match n.on_files {
            0 => Tri::None,
            k if k == n.files => Tri::All,
            _ => Tri::Some,
        }
    }

    /// Whether what is chosen changed since the last call: the caller applies it once, however
    /// many files one action changed.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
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
        for x in &mut self.nodes[m as usize..end] {
            (x.on_files, x.on_bytes) = if on { (x.files, x.bytes) } else { (0, 0) };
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
            }
            p = x.parent;
        }
        true
    }

    /// Counts every folder again from its files (after an action over the whole torrent).
    fn recount(&mut self) {
        for n in self.nodes.iter_mut().filter(|n| n.file.is_none()) {
            n.on_files = 0;
            n.on_bytes = 0;
        }
        for m in (0..self.nodes.len()).rev() {
            let p = self.nodes[m].parent;
            if p != TOP {
                let (f, b) = (self.nodes[m].on_files, self.nodes[m].on_bytes);
                let x = &mut self.nodes[p as usize];
                x.on_files += f;
                x.on_bytes += b;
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
    }

    /// A tap on node `m`'s check: all of it chosen, unless it already is, then none.
    pub fn toggle(&mut self, m: u32) {
        let on = self.tri(m) != Tri::All;
        let end = self.nodes[m as usize].end;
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
        !self.matches.is_empty()
    }

    /// The files the filter shows.
    pub fn matching(&self) -> u64 {
        if !self.filtering() {
            return 0;
        }
        self.tops()
            .map(|t| u64::from(self.matches[t as usize]))
            .sum()
    }

    /// "Select these" (`on`) or "Leave these out": every file the filter shows.
    pub fn set_matching(&mut self, on: bool) {
        if !self.filtering() {
            return;
        }
        let hits: Vec<u32> = (0..self.nodes.len() as u32)
            .filter(|&m| self.nodes[m as usize].file.is_some() && self.matches[m as usize] > 0)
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

    /// Takes the search box's text (`query`) as the filter, if it changed.
    pub fn apply_query(&mut self) {
        let q = self.query.trim().to_lowercase();
        if q != self.applied {
            self.applied = q;
            self.refilter();
        }
    }

    /// The files a search for `q` (with the kind chosen) shows: a file whose name holds it, or
    /// that is in a folder whose name does; and the folders above them. Every folder shown
    /// starts open.
    fn refilter(&mut self) {
        self.rows_stale = true;
        let q = self.applied.as_str();
        if q.is_empty() && self.kind.is_none() {
            self.matches = Vec::new();
            self.filter_open = Vec::new();
            return;
        }
        let mut matches = vec![0u32; self.nodes.len()];
        // Below a folder whose name matched, up to the end of its subtree.
        let mut named_until = 0u32;
        for (m, n) in self.nodes.iter().enumerate() {
            let hit = !q.is_empty() && n.lower.contains(q);
            if n.file.is_none() {
                if hit {
                    named_until = named_until.max(n.end);
                }
                continue;
            }
            let named = q.is_empty() || hit || (m as u32) < named_until;
            if named && self.kind.is_none_or(|k| k == n.kind) {
                matches[m] = 1;
            }
        }
        for m in (0..self.nodes.len()).rev() {
            let p = self.nodes[m].parent;
            if p != TOP {
                matches[p as usize] += matches[m];
            }
        }
        self.matches = matches;
        self.filter_open = vec![true; self.nodes.len()];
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
                if filtering && self.matches[m] == 0 {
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
fn folder_text(n: &Node) -> String {
    let files = u64::from(n.files);
    crate::i18n::fmt(
        &crate::i18n::tn(
            files,
            // i18n: the phone's torrent files: under a folder's name; {chosen} of its {n} files are chosen and {size} is the folder's size (as in: 312 of 2000 files · 4.1 GB)
            "{chosen} of {n} file · {size}",
            "{chosen} of {n} files · {size}",
        ),
        &[
            ("chosen", &crate::i18n::integer(u64::from(n.on_files))),
            ("size", &crate::i18n::ltr(&crate::model::size(n.bytes))),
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
            // i18n: the phone's torrent files: the hint in the search box over the list of files
            crate::i18n::t("Search files"),
        );
        tree.apply_query();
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
        None => folder_text(n),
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
        dp::MARGIN + 24.0 + 8.0
    } else {
        dp::MARGIN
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
        let set = tree.rows()[0];
        assert_eq!(tree.tri(set), Tri::Some);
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
