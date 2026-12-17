//! The search over a torrent's files (its file tree on the desktop and the phone): what a
//! search box's text means, compiled once when it changes, then asked of each file's path.
//!
//! - Plain text: the files whose path holds it (any case), so a folder's name finds what is in
//!   it: `season 1`.
//! - Patterns (a word with `*`, `?` or `[...]`): `*.srt`, `*.mkv *.mp4`, `subs/*`. `*` and `?`
//!   stay inside one name, `**` crosses folders, `[...]` is one of the characters (`[!...]`:
//!   none of them). A pattern matches whole names along the path: `*.srt` a file's name (or
//!   a folder's), `Season 1/*.srt` the files in a folder called Season 1, wherever it is.
//! - Several, apart by spaces or `;`: any of them. A space inside a name is kept: words without
//!   a pattern run together as one text (`season 1`), and the ones just before a pattern are
//!   part of it (`Season 1/*.srt`, `Episode 0?.mkv`); a new one starts after a pattern, at a
//!   `!` or `-`, and at a `;`. Quotes keep a text whole: `"-ep01"`.
//! - `!` or `-` before one leaves its files out: `*.mkv !*sample*`; alone, every other file.
//! - `/.../`: a regular expression over the path (any case): `/s0[12]e\d+/`. One that isn't
//!   valid filters nothing and says so ([`Matcher::invalid`]); nothing panics.
//!
//! Paths have `/` between their folders and the name.

use regex::{Regex, RegexBuilder};

/// What a search box's text matches, compiled.
#[derive(Default)]
pub struct Matcher {
    /// None: every file (nothing to look for, or only what to leave out).
    include: Option<Regex>,
    exclude: Option<Regex>,
    invalid: bool,
}

impl Matcher {
    pub fn new(query: &str) -> Matcher {
        let q = query.trim();
        if let Some(re) = regex_form(q) {
            return match compile(re) {
                Some(include) => Matcher {
                    include: Some(include),
                    ..Default::default()
                },
                None => Matcher {
                    invalid: true,
                    ..Default::default()
                },
            };
        }
        let (mut include, mut exclude) = (Vec::new(), Vec::new());
        for term in terms(q) {
            let source = if is_glob(&term.text) {
                glob(&term.text)
            } else {
                regex::escape(&term.text)
            };
            if term.exclude {
                exclude.push(source);
            } else {
                include.push(source);
            }
        }
        // Each side is one expression: a pattern with nothing special in it always compiles,
        // but a huge one may pass the size limit; then it filters nothing, as a bad regex.
        let join = |v: Vec<String>| -> Result<Option<Regex>, ()> {
            if v.is_empty() {
                return Ok(None);
            }
            let all = v
                .iter()
                .map(|s| format!("(?:{s})"))
                .collect::<Vec<_>>()
                .join("|");
            compile(&all).map(Some).ok_or(())
        };
        match (join(include), join(exclude)) {
            (Ok(include), Ok(exclude)) => Matcher {
                include,
                exclude,
                invalid: false,
            },
            _ => Matcher {
                invalid: true,
                ..Default::default()
            },
        }
    }

    /// Whether it filters nothing: an empty search, or a regular expression that isn't valid.
    pub fn is_empty(&self) -> bool {
        self.include.is_none() && self.exclude.is_none()
    }

    /// The search was a regular expression (or a pattern) that can't be used.
    pub fn invalid(&self) -> bool {
        self.invalid
    }

    /// Whether the file at `path` (folders and name apart by `/`) is one the search shows.
    pub fn matches(&self, path: &str) -> bool {
        self.include.as_ref().is_none_or(|r| r.is_match(path))
            && !self.exclude.as_ref().is_some_and(|r| r.is_match(path))
    }
}

/// Torrent settings' excluded file names (#2696, #2738): one search a line, as the box over
/// a torrent's files reads it (`*.lnk`, `*.exe`, `*sample*`); a file any line matches starts
/// unticked in Add torrent and is left out by RSS rules. A line that leaves out (`!...`) or
/// isn't valid matches nothing here: [`excluded_line_error`] refuses it where it's typed.
#[derive(Default)]
pub struct Excluded(Vec<Matcher>);

impl Excluded {
    pub fn new(lines: &[String]) -> Excluded {
        Excluded(
            lines
                .iter()
                .filter(|l| excluded_line_error(l).is_none())
                .map(|l| Matcher::new(l))
                .filter(|m| !m.is_empty())
                .collect(),
        )
    }

    /// Whether the file at `path` (inside the torrent, its folders apart by `/` or `\`) is one
    /// the list names.
    pub fn excludes(&self, path: &std::path::Path) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let p = path.to_string_lossy().replace('\\', "/");
        self.0.iter().any(|m| m.matches(&p))
    }

    /// The files a torrent starts with: every one but padding files and the ones it names.
    pub fn chosen(&self, files: &[mdm_torrent::FileEntry]) -> Vec<bool> {
        files
            .iter()
            .map(|f| !f.padding && !self.excludes(&f.path))
            .collect()
    }
}

/// Why a line can't be one of the excluded file names: one that only leaves out (it would name
/// every other file) or a regular expression that isn't valid. None: it can.
pub fn excluded_line_error(line: &str) -> Option<String> {
    let l = line.trim();
    if l.is_empty() {
        return None;
    }
    if l.starts_with(['!', '-']) {
        return Some(crate::i18n::fmt(
            // i18n: Excluded file names: a line starting with ! or - (which would name every other file); {line} is the line
            crate::i18n::t("Name the files to leave out, without ! or -: {line}"),
            &[("line", &crate::i18n::ltr(l))],
        ));
    }
    Matcher::new(l).invalid().then(|| {
        crate::i18n::fmt(
            // i18n: Excluded file names: a line between slashes that isn't a valid regular expression; {line} is the line
            crate::i18n::t("Not a valid regular expression: {line}"),
            &[("line", &crate::i18n::ltr(l))],
        )
    })
}

/// What an empty search box says, on the desktop and the phone.
pub fn hint() -> &'static str {
    // i18n: the hint in the search box over a torrent's files: type part of a name, a pattern such as *.srt, or a regular expression between slashes; keep "*.srt" and "/regex/" as they are
    crate::i18n::t("Name, *.srt or /regex/")
}

/// The search box's help (its tooltip on the desktop).
pub fn help() -> &'static str {
    // i18n: tooltip of the search box over a torrent's files; keep the examples (*.srt, *.mkv *.mp4, Season 1/*.srt, !*sample*, /e0[1-5]/) exactly as they are
    crate::i18n::t(
        "Part of a name or folder; patterns: *.srt, *.mkv *.mp4 (any of them), Season 1/*.srt (in that folder); !*sample* leaves out; /e0[1-5]/ is a regular expression.",
    )
}

/// What the list says while the search is a regular expression that can't be used.
pub fn invalid_text() -> &'static str {
    // i18n: under the search box over a torrent's files: what was typed between slashes is not a valid regular expression, so the list shows every file
    crate::i18n::t("Not a valid regular expression: every file is shown")
}

/// `/.../` with something between: the expression inside.
fn regex_form(q: &str) -> Option<&str> {
    let inner = q.strip_prefix('/')?.strip_suffix('/')?;
    (!inner.is_empty()).then_some(inner)
}

fn compile(source: &str) -> Option<Regex> {
    RegexBuilder::new(source)
        .case_insensitive(true)
        .size_limit(1 << 22)
        .dfa_size_limit(1 << 22)
        .build()
        .ok()
}

fn is_glob(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

#[derive(Debug, PartialEq)]
struct Term {
    text: String,
    exclude: bool,
}

/// A word as typed: its text; whether it starts with a quote (then a `!` or `-` in it is
/// text); whether it had quotes (then it is a term of its own, never joined to the others).
struct Word {
    text: String,
    quoted: bool,
    whole: bool,
}

/// The words of `chunk`, apart by white space; `"..."` keeps its spaces, quotes dropped.
fn words(chunk: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut cur = String::new();
    // A word under way (even an empty `""`), whether it started with a quote, had one, and
    // whether we are inside quotes.
    let (mut started, mut quoted, mut whole, mut inside) = (false, false, false, false);
    for c in chunk.chars() {
        if c == '"' {
            if !started {
                quoted = true;
            }
            started = true;
            whole = true;
            inside = !inside;
        } else if c.is_whitespace() && !inside {
            if started {
                out.push(Word {
                    text: std::mem::take(&mut cur),
                    quoted,
                    whole,
                });
            }
            (started, quoted, whole) = (false, false, false);
        } else {
            started = true;
            cur.push(c);
        }
    }
    if started {
        out.push(Word {
            text: cur,
            quoted,
            whole,
        });
    }
    out
}

/// The search's terms: words run together until a pattern ends a term (`Season 1/*.srt`,
/// `Episode 0?.mkv`); a `!` or `-` starts a new one that leaves out (`!season 0[12]*`), a quoted
/// text is one of its own.
fn terms(q: &str) -> Vec<Term> {
    let mut out: Vec<Term> = Vec::new();
    for chunk in q.split(';') {
        // The words of the term under way, and whether it leaves out.
        let mut plain: Vec<String> = Vec::new();
        let mut exclude = false;
        let flush = |plain: &mut Vec<String>, exclude: &mut bool, out: &mut Vec<Term>| {
            if !plain.is_empty() {
                out.push(Term {
                    text: plain.join(" "),
                    exclude: *exclude,
                });
                plain.clear();
            }
            *exclude = false;
        };
        for w in words(chunk) {
            let mut text = w.text;
            if !w.quoted
                && let Some(rest) = text.strip_prefix(['!', '-'])
            {
                text = rest.to_owned();
                flush(&mut plain, &mut exclude, &mut out);
                exclude = true;
            }
            if text.is_empty() {
                continue;
            }
            if w.whole {
                let leave = exclude && plain.is_empty();
                flush(&mut plain, &mut exclude, &mut out);
                out.push(Term {
                    text,
                    exclude: leave,
                });
            } else if is_glob(&text) {
                plain.push(text);
                flush(&mut plain, &mut exclude, &mut out);
            } else {
                plain.push(text);
            }
        }
        flush(&mut plain, &mut exclude, &mut out);
    }
    out
}

/// A pattern as a regular expression matching whole names along a path: `*` and `?` inside one
/// name, `**` across folders, `[...]` a class; anchored at a `/` (or the start) and ending at
/// one (or the end). A leading `/` anchors it at the start of the path.
fn glob(pattern: &str) -> String {
    let (start, pattern) = match pattern.strip_prefix('/') {
        Some(rest) => ("^", rest),
        None => ("(?:^|/)", pattern),
    };
    let pattern = pattern.strip_suffix('/').unwrap_or(pattern);
    let cs: Vec<char> = pattern.chars().collect();
    let mut out = String::from(start);
    let mut i = 0;
    while i < cs.len() {
        match cs[i] {
            '*' if cs.get(i + 1) == Some(&'*') => {
                out.push_str(".*");
                i += 2;
                continue;
            }
            '*' => out.push_str("[^/]*"),
            '?' => out.push_str("[^/]"),
            '[' => {
                if let Some((class, next)) = class(&cs, i) {
                    out.push_str(&class);
                    i = next;
                    continue;
                }
                out.push_str(r"\[");
            }
            c => out.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
        }
        i += 1;
    }
    out.push_str("(?:/|$)");
    out
}

/// The class starting at `cs[at]` (`[`) as a regular expression's, and where it ends; None for
/// a `[` without its `]` (a plain bracket then).
fn class(cs: &[char], at: usize) -> Option<(String, usize)> {
    let mut i = at + 1;
    let negate = matches!(cs.get(i), Some('!' | '^'));
    if negate {
        i += 1;
    }
    let first = i;
    // A `]` first is one of the characters.
    let close = (first..cs.len()).find(|&k| cs[k] == ']' && k > first)?;
    let mut out = String::from(if negate { "[[^/]&&[^" } else { "[" });
    for (k, &c) in cs[first..close].iter().enumerate() {
        let edge = k == 0 || first + k + 1 == close;
        if c == '-' && !edge {
            out.push('-');
        } else {
            out.push_str(&regex::escape(c.encode_utf8(&mut [0; 4])));
        }
    }
    out.push_str(if negate { "]]" } else { "]" });
    Some((out, close + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &[&str] = &[
        "Show/Season 1/Episode 01.mkv",
        "Show/Season 1/Episode 01.srt",
        "Show/Season 1/Subs/Episode 01.ar.srt",
        "Show/Season 2/Episode 01.mkv",
        "Show/Season 2/Episode 01.srt",
        "Show/Season 2/Sample/sample-ep01.mkv",
        "Show/Extras/Making of.mp4",
        "Show/readme.txt",
        "Show/cover [hi].jpg",
    ];

    fn shown(q: &str) -> Vec<&'static str> {
        let m = Matcher::new(q);
        FILES.iter().copied().filter(|p| m.matches(p)).collect()
    }

    #[test]
    fn plain_text_is_any_case_and_finds_folders_too() {
        assert_eq!(shown("README"), ["Show/readme.txt"]);
        assert_eq!(shown("season 2").len(), 3);
        // Words without a pattern run together as one text.
        assert_eq!(shown("making of"), ["Show/Extras/Making of.mp4"]);
        assert_eq!(shown("  "), FILES);
        assert!(Matcher::new("").is_empty());
        // Regex characters in plain text are plain.
        assert_eq!(shown("(.)").len(), 0);
    }

    #[test]
    fn globs_match_whole_names_anywhere_on_the_path() {
        assert_eq!(
            shown("*.srt"),
            [
                "Show/Season 1/Episode 01.srt",
                "Show/Season 1/Subs/Episode 01.ar.srt",
                "Show/Season 2/Episode 01.srt",
            ]
        );
        assert_eq!(shown("*.SRT").len(), 3);
        assert_eq!(shown("*.mkv *.mp4").len(), 4);
        assert_eq!(shown("*.mkv;*.mp4").len(), 4);
        assert_eq!(shown("*.mkv ; *.mp4").len(), 4);
        // `?` is one character, `*` stays in a name.
        assert_eq!(shown("Episode 0?.mkv").len(), 2);
        assert_eq!(shown("Show/*.srt").len(), 0);
        assert_eq!(shown("Show/**.srt").len(), 3);
        // `[...]` classes, `[!...]` the others; an unclosed `[` is a bracket.
        assert_eq!(shown("Season [1]/*.mkv"), ["Show/Season 1/Episode 01.mkv"]);
        assert_eq!(shown("Season [!1]/*.mkv"), ["Show/Season 2/Episode 01.mkv"]);
        assert_eq!(shown("Season [0-1]/*.mkv").len(), 1);
        assert_eq!(shown("cover [hi*"), ["Show/cover [hi].jpg"]);
        assert_eq!(shown("cover ?hi?.jpg"), ["Show/cover [hi].jpg"]);
    }

    #[test]
    fn path_patterns_keep_the_words_before_them() {
        // The space in "Season 1" is part of the pattern, not a second one.
        assert_eq!(shown("Season 1/*.srt"), ["Show/Season 1/Episode 01.srt"]);
        // `subs/*`: what is in a folder Subs, wherever it is.
        assert_eq!(shown("subs/*"), ["Show/Season 1/Subs/Episode 01.ar.srt"]);
        assert_eq!(
            shown("\"Season 1/*.srt\""),
            ["Show/Season 1/Episode 01.srt"]
        );
        // A leading `/` starts at the top.
        assert_eq!(shown("/Show/*.txt"), ["Show/readme.txt"]);
        assert_eq!(shown("/Season 1/*"), Vec::<&str>::new());
        // A folder pattern takes what is under it.
        assert_eq!(shown("sample").len(), 1);
        assert_eq!(shown("Extras/").len(), 1);
    }

    #[test]
    fn excludes_leave_files_out() {
        assert_eq!(shown("*.mkv !*sample*").len(), 2);
        assert_eq!(shown("*.mkv -sample").len(), 2);
        // A folder's name counts: Sample/ is left out whole.
        assert_eq!(shown("*.mkv !Sample").len(), 2);
        // Only what to leave out: every other file.
        assert_eq!(shown("!*.srt").len(), FILES.len() - 3);
        assert!(!Matcher::new("!*.srt").is_empty());
        // A lone `!` or `-` is nothing.
        assert_eq!(shown("! -").len(), FILES.len());
        // Quoted, it is text.
        assert_eq!(shown("\"-ep01\""), ["Show/Season 2/Sample/sample-ep01.mkv"]);
        let term = |text: &str, exclude: bool| Term {
            text: text.into(),
            exclude,
        };
        assert_eq!(
            terms("season 1 -sample;*.mkv"),
            [
                term("season 1", false),
                term("sample", true),
                term("*.mkv", false)
            ]
        );
        // An exclusion runs on as any term does, up to its pattern.
        assert_eq!(
            terms("*.mkv !season 0[12]* -sample"),
            [
                term("*.mkv", false),
                term("season 0[12]*", true),
                term("sample", true)
            ]
        );
        assert_eq!(shown("*.mkv !season 2/*"), ["Show/Season 1/Episode 01.mkv"]);
        // Quotes: a term of its own, left out with a `!` before them.
        assert_eq!(
            terms("foo !\"My Show\" bar \"-x\""),
            [
                term("foo", false),
                term("My Show", true),
                term("bar", false),
                term("-x", false)
            ]
        );
    }

    #[test]
    fn regular_expressions_between_slashes() {
        assert_eq!(shown(r"/season [12]/episode \d+\.srt/").len(), 2);
        assert_eq!(shown(r"/\.(mkv|mp4)$/").len(), 4);
        // Any case.
        assert_eq!(shown("/README/"), ["Show/readme.txt"]);
        // `//` and `/` alone are text.
        assert!(!Matcher::new("/").invalid());
        assert!(!Matcher::new("//").invalid());
    }

    #[test]
    fn a_bad_regex_filters_nothing_and_says_so() {
        for bad in ["/(unclosed/", "/[z-a]/", "/a{99999999}/", r"/\p{Nope}/"] {
            let m = Matcher::new(bad);
            assert!(m.invalid(), "{bad}");
            assert!(m.is_empty(), "{bad}");
            assert_eq!(FILES.iter().filter(|p| m.matches(p)).count(), FILES.len());
        }
        // A huge pattern is refused the same way, without a panic.
        assert!(Matcher::new(r"/(?:\w{1000}){1000}/").invalid());
    }

    #[test]
    fn excluded_names_untick_their_files() {
        let lines: Vec<String> = ["*.lnk", " *.EXE ", "*sample*", "", "!*.mkv", "/(/"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let ex = Excluded::new(&lines);
        let file = |p: &str, padding: bool| mdm_torrent::FileEntry {
            path: std::path::PathBuf::from(p),
            size: 1,
            padding,
        };
        let files = [
            file("Movie.2026.mkv", false),
            file("Movie.2026.mkv.lnk", false),
            file("Setup/PLAYER.exe", false),
            file("Sample/movie-sample.mkv", false),
            file("Subs\\en.srt", false),
            file(".pad/0", true),
        ];
        assert_eq!(ex.chosen(&files), [true, false, false, false, true, false]);
        // A folder's pattern, whichever separator the path has.
        let ex = Excluded::new(&["Subs/*".to_string()]);
        assert!(ex.excludes(std::path::Path::new("Subs\\en.srt")));
        assert!(!ex.excludes(std::path::Path::new("en.srt")));
        // Nothing listed: every file but padding.
        assert_eq!(
            Excluded::default().chosen(&files),
            [true; 5].iter().copied().chain([false]).collect::<Vec<_>>()
        );
        assert!(Excluded::new(&["!*.mkv".to_string()]).0.is_empty());
        assert!(excluded_line_error("!*.mkv").is_some());
        assert!(excluded_line_error("-sample").is_some());
        assert!(excluded_line_error("/(/").is_some());
        assert!(excluded_line_error("*.lnk").is_none());
        assert!(excluded_line_error("  ").is_none());
    }

    #[test]
    fn unicode_names_arabic_and_cjk() {
        let files = [
            "مسلسل/الموسم 1/الحلقة 01.mkv",
            "مسلسل/الموسم 1/ترجمة/الحلقة 01.srt",
            "番組/第1話.mkv",
            "番組/字幕/第1話.ja.srt",
            "Ünïcode/ÉTÉ.TXT",
        ];
        let hits = |q: &str| {
            let m = Matcher::new(q);
            files.iter().filter(|p| m.matches(p)).count()
        };
        assert_eq!(hits("الموسم 1/*.mkv"), 1);
        assert_eq!(hits("ترجمة/*"), 1);
        assert_eq!(hits("*.srt"), 2);
        // `?` is one character, however many bytes it takes.
        assert_eq!(hits("第?話.mkv"), 1);
        assert_eq!(hits("字幕"), 1);
        assert_eq!(hits("/第\\d話/"), 2);
        // Case folds beyond ASCII.
        assert_eq!(hits("été.txt"), 1);
        assert_eq!(hits("ünïcode/*"), 1);
        assert_eq!(hits("!番組"), 3);
    }
}
