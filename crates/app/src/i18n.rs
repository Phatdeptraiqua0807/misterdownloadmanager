//! The interface language (M16, D-019). craft-i18n reads MDM's catalogs (`i18n/<locale>.tsv`,
//! embedded at build time) and looks the English source text up: a missing translation is the
//! English itself. The language follows Windows' display language until the user picks one in
//! View → Language; numbers are grouped and pointed as the interface language writes them
//! (CLDR, through craft-i18n's format), or as the system region does when it is in that same
//! language (#128).
//!
//! `t("Options")` for a label, `tc("menu", "&Options")` where the same English needs different
//! translations, `tn(n, "{n} file", "{n} files")` for counts. Text that is data (file names,
//! addresses, paths) is never looked up; inside a translated sentence it is wrapped in `ltr()` so
//! it keeps its own direction in a right-to-left language.

use std::sync::{Mutex, RwLock};

pub use craft_i18n::Lang;
use craft_i18n::{Digits, Embedded, Format, I18n, Region};

/// The catalogs, each language in a brotli stream of its own, after one stream of every row's
/// context and source text (build.rs); each locale's code and the range of its stream, and the
/// range of that first stream.
static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/catalogs.br"));
static RANGES: &[(&str, usize, usize)] = include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));
static KEYS: (usize, usize) = include!(concat!(env!("OUT_DIR"), "/catalog_keys.rs"));

/// The languages unpacked so far, by code (#2445). Only the interface language is (and its
/// region's parent, `pt` for `pt-br`, which fills its gaps; English is the source text and
/// needs none): some 0.3 MB of text, where all 86 took 22 MB. A language is unpacked when it is
/// first used, in about a millisecond, and kept: lookups hand out its text for the program's
/// life.
static LOADED: Mutex<Vec<(&'static str, &'static str)>> = Mutex::new(Vec::new());

/// The catalogs as craft-i18n reads them: every locale, those not unpacked as empty catalogs
/// (still offered by code and system language). Built again each time a language is unpacked;
/// the one before is kept, as what it handed out may still be in use, and Lang values stay the
/// same from one to the next (the same locales in the same order).
static CURRENT_I18N: RwLock<Option<&'static I18n>> = RwLock::new(None);

/// The text of `code`'s catalog, as `i18n/<code>.tsv` with its comment lines blank.
fn unpack(code: &str) -> Option<String> {
    let read = |(start, end): (usize, usize)| {
        let mut text = String::new();
        std::io::Read::read_to_string(
            &mut brotli_decompressor::Decompressor::new(PACKED.get(start..end)?, 64 * 1024),
            &mut text,
        )
        .ok()?;
        Some(text)
    };
    let &(_, start, end) = RANGES.iter().find(|r| r.0 == code)?;
    let rows = read((start, end))?;
    let keys = read(KEYS)?;
    let keys: Vec<&str> = keys.split('\n').collect();
    let mut text = String::with_capacity(rows.len() * 3 / 2);
    let mut next = 0;
    for (i, line) in rows.split('\n').enumerate() {
        if i > 0 {
            text.push('\n');
        }
        let Some(row) = line.strip_prefix('\x1f') else {
            text.push_str(line);
            continue;
        };
        let (n, translation) = row.split_once('\t')?;
        let n = if n.is_empty() { next } else { n.parse().ok()? };
        text.push_str(keys.get(n)?);
        text.push('\t');
        text.push_str(translation);
        next = n + 1;
    }
    Some(text)
}

/// The language `code` falls back to: its parent without the region (`pt` for `pt-br`), as
/// craft-i18n's lookups do; a script (`sr-latn`) has none.
fn parent(code: &str) -> Option<&str> {
    let (parent, region) = code.rsplit_once('-')?;
    let region_like = (region.len() == 2 && region.bytes().all(|b| b.is_ascii_alphabetic()))
        || (region.len() == 3 && region.bytes().all(|b| b.is_ascii_digit()));
    region_like.then_some(parent)
}

/// The catalogs with `codes` unpacked as well, if they aren't: a new [`I18n`] when one is
/// unpacked here, else the current one. One thread loads at a time; the lookups ([`t`] and the
/// others, on any thread: the window's) never wait for it ([`publish`]).
fn load(codes: &[&str]) -> &'static I18n {
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    let mut added = false;
    for &code in codes {
        let Some(&(code, _, _)) = RANGES.iter().find(|r| r.0.eq_ignore_ascii_case(code)) else {
            continue;
        };
        if loaded.iter().any(|(c, _)| *c == code) {
            continue;
        }
        let started = std::time::Instant::now();
        let Some(text) = unpack(code) else {
            // Built in at compile time, so this can't happen; English then, rather than a crash.
            tracing::error!("translations: unpacking {code} failed");
            continue;
        };
        tracing::info!(
            "translations: {code} unpacked, {} KB in {} ms",
            text.len() / 1024,
            started.elapsed().as_millis()
        );
        loaded.push((code, Box::leak(text.into_boxed_str())));
        added = true;
    }
    if !added && let Some(i) = *CURRENT_I18N.read().unwrap_or_else(|e| e.into_inner()) {
        return i;
    }
    publish(&loaded)
}

/// A new [`I18n`] from the languages `loaded`, made the current one. Built before the current
/// one is replaced, never while it is locked: a lookup on another thread goes on with the one
/// before meanwhile (a language unpacked later only adds texts). Building takes a moment (every
/// loaded catalog is read again), and with the lock held for it the window's thread waited
/// behind each language a test unpacked (over 5 s on a busy macOS runner, the access keys'
/// test going through all of them). Called with [`LOADED`] held: one builder at a time.
fn publish(loaded: &[(&'static str, &'static str)]) -> &'static I18n {
    #[cfg(test)]
    tests::building();
    let embedded: Vec<(&'static str, &'static str, &'static str)> = RANGES
        .iter()
        .map(|&(code, _, _)| {
            let text = loaded.iter().find(|(c, _)| *c == code).map_or("", |l| l.1);
            (code, "", text)
        })
        .collect();
    let embedded: &'static Embedded = Box::leak(embedded.into_boxed_slice());
    let offered: Vec<&str> = RANGES.iter().map(|r| r.0).collect();
    let (i, problems) = I18n::new(embedded, &offered);
    for p in problems {
        eprintln!("translations: {p}");
    }
    let i: &'static I18n = Box::leak(Box::new(i));
    // Numbers are written the interface language's way in this one too.
    if let Some(l) = *CURRENT.read().unwrap_or_else(|e| e.into_inner()) {
        i.set_format(number_format(i.code(l), &Region::system()));
    }
    *CURRENT_I18N.write().unwrap_or_else(|e| e.into_inner()) = Some(i);
    i
}

/// The catalogs as they are: the languages not unpacked yet are empty.
fn base() -> &'static I18n {
    if let Some(i) = *CURRENT_I18N.read().unwrap_or_else(|e| e.into_inner()) {
        return i;
    }
    load(&[])
}

/// The catalogs, the interface language's unpacked.
pub fn i18n() -> &'static I18n {
    lang();
    base()
}

/// The catalogs with `lang` unpacked (and its region's parent), for texts in a language other
/// than the interface's: a web page in its browser's language, a test. It stays unpacked.
pub fn i18n_with(lang: Lang) -> &'static I18n {
    let code = base().code(lang);
    if code == "en" {
        return base();
    }
    load(&[code, parent(code).unwrap_or(code)])
}

static CURRENT: RwLock<Option<Lang>> = RwLock::new(None);

/// The interface language: the one chosen, else Windows' display language (English when no
/// catalog matches it).
pub fn lang() -> Lang {
    if let Some(l) = *CURRENT.read().unwrap() {
        return l;
    }
    // A test asserts the texts it reads: the interface language must not depend on the machine
    // the tests run on (Windows' display language is Chinese on many contributors' PCs, where
    // every English assertion failed). Tests that want another language set one.
    #[cfg(test)]
    let l = base()
        .from_code("en")
        .unwrap_or_else(|| base().system_lang());
    #[cfg(not(test))]
    let l = base().system_lang();
    use_lang(l);
    l
}

/// Use `code` (a catalog's locale, e.g. `ar`, `pt-br`), or follow Windows again with `None`.
pub fn set_lang(code: Option<&str>) {
    let l = code
        .and_then(|c| base().from_code(c))
        .unwrap_or_else(|| base().system_lang());
    use_lang(l);
}

/// The interface language becomes `l` (unpacked first, if it isn't), and numbers (counts,
/// sizes, speeds, percentages) are written its way from now on.
fn use_lang(l: Lang) {
    let i = i18n_with(l);
    *CURRENT.write().unwrap() = Some(l);
    i.set_format(number_format(i.code(l), &Region::system()));
}

/// How numbers are written in the interface language `code` (#128): as the system region
/// writes them when it is in that language (Swiss German's `1’234.5`, a separator the user set in
/// Windows), else as CLDR writes the language: German `1.234,5`, French `1 234,5` (narrow
/// no-break space), Hindi `12,34,567`, Arabic `1,234.5` (CLDR writes Arabic without a country in
/// Latin digits; an Egyptian region, `ar-EG`, gives `١٬٢٣٤٫٥`).
pub fn number_format(code: &str, system: &Region) -> Format {
    let language = |tag: &str| {
        tag.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    if language(&system.numbers) == language(code) {
        Format::new(system, Digits::Locale)
    } else {
        Format::from_tag(code)
    }
}

/// The interface language's code (`en`, `ar`…).
pub fn code() -> &'static str {
    let l = lang();
    base().code(l)
}

/// Is the interface written right to left (Arabic, Persian, Hebrew, Urdu, Uyghur)? Then every
/// window is laid out from the right (winui's surfaces).
pub fn rtl() -> bool {
    let l = lang();
    base().rtl(l)
}

/// Is `code` a Chinese, Japanese or Korean language? Its glyphs are denser than Latin at the
/// same size, so the interface draws its smallest text larger ([`crate::theme::font_size`]).
pub fn cjk_code(code: &str) -> bool {
    matches!(code, "zh-hans" | "zh-hant" | "ja" | "ko")
}

/// Is the interface written with Chinese, Japanese or Korean characters?
pub fn cjk() -> bool {
    cjk_code(code())
}

/// Marks `source` for the catalog (tools/i18n/extract.py) where the lookup happens later, e.g.
/// a menu label chosen here and translated when the menu is drawn. Returns it unchanged.
pub const fn mark(source: &'static str) -> &'static str {
    source
}

/// The translation of `source` (English); `source` itself when there is none.
pub fn t(source: &str) -> &str {
    let l = lang();
    base().t(l, source)
}

/// The translation of `source` in `context` (the same English with different meanings).
pub fn tc<'a>(context: &str, source: &'a str) -> &'a str {
    let l = lang();
    base().tc(l, context, source)
}

/// A count: `one` / `other` templates with `{n}` (plural rules of the language).
pub fn tn(n: u64, one: &str, other: &str) -> String {
    let l = lang();
    base().trn(l, n, one, other)
}

/// Fill a translated template's `{name}` slots.
pub fn fmt(template: &str, args: &[(&str, &str)]) -> String {
    craft_i18n::fmt(template, args)
}

/// Data that reads left to right in every language (a path, an address, a size, a date, a
/// speed): a left-to-right isolate, inside a translated sentence or alone. A value written in
/// the interface's right-to-left words, with no left-to-right letter (a size or a speed with its
/// unit in Arabic, "38.52 غيغابايت"; a date with an Arabic month), is a first-strong isolate
/// instead ([`isolate`]): it reads right to left, its number at its start, where a left-to-right
/// one would put the number on the unit's wrong side (#2734).
pub fn ltr(value: &str) -> String {
    let (mut rtl_letter, mut ltr_letter) = (false, false);
    for c in value.chars() {
        match strong(c) {
            Some(true) => rtl_letter = true,
            Some(false) => ltr_letter = true,
            None => {}
        }
    }
    if rtl_letter && !ltr_letter {
        craft_i18n::isolate(value)
    } else {
        craft_i18n::ltr(value)
    }
}

/// Data with a direction of its own (a file name, a description) shown alone where interface
/// text goes: a first-strong isolate, so an Arabic name reads right to left in an English window
/// and a Latin one left to right in an Arabic window (interface text with a right-to-left letter
/// is laid out in the interface's direction, [`reads_rtl`]).
pub fn isolate(value: &str) -> String {
    craft_i18n::isolate(value)
}

/// A file name shown where interface text goes, alone or in a sentence (#2685), so that its
/// extension follows it as the window reads. In a left-to-right interface, a left-to-right
/// isolate: an Arabic name reads right to left inside it and `.mp4` comes after it, on the right
/// (as a first-strong isolate, [`isolate`], it was laid out right to left and `mp4.` stood ahead
/// of the name, at its left). In a right-to-left interface, craft-i18n's file name: a
/// first-strong isolate with a left-to-right mark before a short extension, so an Arabic name's
/// extension comes after it, on its left, and reads `.mp4` (not `mp4.`), and a Latin name reads
/// left to right.
pub fn file_name(name: &str) -> String {
    file_name_in(name, rtl())
}

fn file_name_in(name: &str, rtl: bool) -> String {
    if rtl {
        craft_i18n::file_name(name, craft_i18n::Direction::Rtl)
    } else {
        craft_i18n::ltr(name)
    }
}

/// Whether text `s` is laid out right to left where interface text goes (MDM's own drawing,
/// [`crate::winui`]): in a right-to-left interface, unless every letter it has outside its
/// isolates is a left-to-right one (#2731). That is text MDM doesn't translate, shown alone: a
/// site's English error, an address, a Latin name, an English text with no translation yet. It
/// reads in its own direction, as it does inside a translated sentence (where [`fmt`] isolates
/// it), so its brackets and full stop stay at its end. Text with a right-to-left letter is
/// translated text, right to left even when a Latin word starts it; text with no letter (a
/// number, a time) takes the interface's direction.
pub fn reads_rtl(s: &str) -> bool {
    reads_rtl_in(s, rtl())
}

/// [`reads_rtl`] in an interface whose direction is given (a surface's, [`crate::winui::rtl`]).
pub(crate) fn reads_rtl_in(s: &str, rtl: bool) -> bool {
    if !rtl {
        return false;
    }
    let (mut depth, mut ltr_letter) = (0usize, false);
    for c in s.chars() {
        match c {
            '\u{2066}'..='\u{2068}' => depth += 1,
            '\u{2069}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => match strong(c) {
                Some(true) => return true,
                Some(false) => ltr_letter = true,
                None => {}
            },
            _ => {}
        }
    }
    !ltr_letter
}

/// The lines a paragraph `lines` was broken into for drawing one by one, each laid out as it is
/// in its paragraph: a value isolated in it ([`ltr`], [`isolate`], [`fmt`]) that a break cuts is
/// closed at the line's end and opened again at the next line's start, in the direction it took
/// (a first-strong one's, from its first letter in the whole value); and in a right-to-left
/// interface, a line whose own letters would give it another direction than its paragraph's
/// ([`reads_rtl`]: a line of an English address in an Arabic sentence) starts with the
/// paragraph's mark (RLM or LRM, drawn as nothing).
pub fn lines_of_paragraph(lines: Vec<String>) -> Vec<String> {
    lines_of_paragraph_in(lines, rtl())
}

fn lines_of_paragraph_in(lines: Vec<String>, rtl: bool) -> Vec<String> {
    const LRI: char = '\u{2066}';
    const RLI: char = '\u{2067}';
    const FSI: char = '\u{2068}';
    const PDI: char = '\u{2069}';
    let whole: Vec<char> = lines.iter().flat_map(|l| l.chars()).collect();
    let paragraph_rtl = reads_rtl_in(&whole.iter().collect::<String>(), rtl);
    // The isolates open at each point, as the initiator that opens them again.
    let mut open: Vec<char> = Vec::new();
    let mut at = 0usize;
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let mut s: String = open.iter().collect();
        for c in line.chars() {
            at += 1;
            match c {
                LRI | RLI => open.push(c),
                FSI => open.push(match first_strong(&whole[at..]) {
                    Some(true) => RLI,
                    _ => LRI,
                }),
                PDI => {
                    open.pop();
                }
                _ => {}
            }
        }
        s.push_str(&line);
        s.extend(std::iter::repeat_n(PDI, open.len()));
        if rtl && reads_rtl_in(&s, rtl) != paragraph_rtl {
            s.insert(
                0,
                if paragraph_rtl {
                    '\u{200F}'
                } else {
                    '\u{200E}'
                },
            );
        }
        out.push(s);
    }
    out
}

/// Text MDM hands to the system to draw (#919): a window's title (the taskbar, its preview and
/// tip, Alt+Tab), the notification-area icon's tip, a file dialog's title. MDM's own drawing
/// keeps a file name or a number apart from the sentence around it with Unicode's isolates
/// (FSI, LRI, RLI … PDI: [`isolate`], [`ltr`], [`fmt`]), which Unicode added in 2013 and
/// Windows 10's shell draws as boxes. They go:
///
/// - in text that reads left to right throughout (no right-to-left letter, a left-to-right
///   interface), without a trace: there is no order to keep;
/// - elsewhere each isolate becomes the older controls that keep the same order, which Windows
///   has drawn as nothing since Windows 2000 (its text boxes offer them under "Insert Unicode
///   control character"): an embedding (LRE U+202A or RLE U+202B … PDF U+202C) in the value's
///   own direction, so a Hebrew name with a Latin ".txt" reads as it does in MDM, and the
///   surrounding text's mark (LRM U+200E, RLM U+200F) on each side of it, so a number or a
///   bracket next to it stays on its own side ("71%" before an English name in an Arabic
///   title). The text outside every isolate takes the interface's direction, which the first
///   mark also tells a shell that finds a line's direction from its first letter.
///
/// What it gives has no isolate, so it gives that back as it is.
pub fn os_text(text: &str) -> String {
    os_text_in(text, rtl())
}

/// [`os_text`] for an interface written right to left (`rtl`) or not.
fn os_text_in(text: &str, rtl: bool) -> String {
    const LRI: char = '\u{2066}';
    const RLI: char = '\u{2067}';
    const FSI: char = '\u{2068}';
    const PDI: char = '\u{2069}';
    const PDF: char = '\u{202C}';
    let isolate_mark = |c: char| matches!(c, LRI | RLI | FSI | PDI);
    if !text.chars().any(isolate_mark) {
        return text.to_owned();
    }
    if !rtl && !text.chars().any(|c| strong(c) == Some(true)) {
        return text.chars().filter(|c| !isolate_mark(*c)).collect();
    }
    let mark = |rtl: bool| if rtl { '\u{200F}' } else { '\u{200E}' };
    let embedding = |rtl: bool| if rtl { '\u{202B}' } else { '\u{202A}' };
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 12);
    // Each line starts in the interface's direction, whatever its first letter.
    out.push(mark(rtl));
    // The direction of each open isolate, the paragraph's first.
    let mut open = vec![rtl];
    for (i, &c) in chars.iter().enumerate() {
        // The direction of the text this character is in.
        let here = *open.last().unwrap_or(&rtl);
        match c {
            LRI | RLI | FSI => {
                let inner = match c {
                    LRI => false,
                    RLI => true,
                    _ => first_strong(&chars[i + 1..]).unwrap_or(here),
                };
                out.push(mark(here));
                out.push(embedding(inner));
                open.push(inner);
            }
            // A PDI with no isolate open closes nothing.
            PDI if open.len() > 1 => {
                open.pop();
                out.push(PDF);
                out.push(mark(*open.last().unwrap_or(&rtl)));
            }
            PDI => {}
            '\n' => {
                out.push(c);
                out.push(mark(rtl));
            }
            _ => out.push(c),
        }
    }
    // One left open ends with the text.
    while open.len() > 1 {
        open.pop();
        out.push(PDF);
        out.push(mark(*open.last().unwrap_or(&rtl)));
    }
    out
}

/// A letter's direction: right to left (Hebrew, Arabic, Syriac, Thaana…) `Some(true)`, left to
/// right `Some(false)`; digits, spaces and punctuation have none.
fn strong(c: char) -> Option<bool> {
    use unicode_bidi::{BidiClass, bidi_class};
    match bidi_class(c) {
        BidiClass::R | BidiClass::AL => Some(true),
        BidiClass::L => Some(false),
        _ => None,
    }
}

/// The direction of a first-strong isolate's first letter, `rest` starting right after its FSI:
/// isolates inside it are skipped, its PDI ends the search.
fn first_strong(rest: &[char]) -> Option<bool> {
    let mut depth = 0usize;
    for &c in rest {
        match c {
            '\u{2066}' | '\u{2067}' | '\u{2068}' => depth += 1,
            '\u{2069}' if depth == 0 => return None,
            '\u{2069}' => depth -= 1,
            _ if depth == 0 => {
                if let Some(rtl) = strong(c) {
                    return Some(rtl);
                }
            }
            _ => {}
        }
    }
    None
}

/// `s` as a sentence of its own: its first letter a capital. A failure's reason starts in lower
/// case to follow "Error: "; alone in a paragraph it starts as a sentence does (#701). Turkish and
/// Azerbaijani write i's capital İ; a script without capitals stays as it is.
pub fn sentence_start(s: &str) -> String {
    sentence_start_in(s, code())
}

fn sentence_start_in(s: &str, language: &str) -> String {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = if first == 'i' && matches!(language, "tr" | "az") {
        "İ".to_owned()
    } else {
        first.to_uppercase().collect()
    };
    out.push_str(chars.as_str());
    out
}

/// A whole number as the interface language writes it (English: plain digits, as IDM):
/// `10200`, `10.200`, `10 200`.
pub fn integer(n: u64) -> String {
    if code() == "en" {
        n.to_string()
    } else {
        i18n().format().integer(n)
    }
}

/// `v` with `decimals` digits after the decimal mark, as the interface language writes it
/// (English: `1234.50`, as IDM; German `1.234,50`).
pub fn decimal(v: f64, decimals: usize) -> String {
    if code() == "en" {
        format!("{v:.decimals$}")
    } else {
        i18n().format().number(v, decimals)
    }
}

/// `ratio` as a percentage with `decimals` digits, as the interface language writes it (English:
/// `13.38%`, as IDM; German `13,38 %`, Turkish `%13,38`).
pub fn percent(ratio: f64, decimals: usize) -> String {
    if code() == "en" {
        format!("{:.decimals$}%", 100.0 * ratio)
    } else {
        i18n().format().percent(ratio, decimals)
    }
}

/// Every language offered, English first, each by its own name, for View → Language.
pub fn languages() -> Vec<(Lang, &'static str, &'static str)> {
    let i = i18n();
    i.languages()
        .into_iter()
        .map(|l| {
            (
                l,
                i.code(l),
                info(i.code(l)).map_or(i.name(l), |x| x.native),
            )
        })
        .collect()
}

/// A row of `i18n/languages.tsv`: the code, the English name, the language's own name and its
/// flag (lipis/flag-icons, SVG).
pub struct Info {
    pub code: &'static str,
    pub english: &'static str,
    pub native: &'static str,
    pub flag: &'static [u8],
}

type Row = (&'static str, &'static str, &'static str, &'static [u8]);
static TABLE: &[Row] = include!(concat!(env!("OUT_DIR"), "/languages.rs"));

/// The table's row for language `base` (`zh`, `pt`; #1961: a video's sound): its own row,
/// else its first with a region or script (`zh-hans`).
pub fn info_of_language(base: &str) -> Option<Info> {
    info(base).or_else(|| {
        let prefix = format!("{}-", base.to_ascii_lowercase());
        TABLE
            .iter()
            .find(|r| r.0.to_ascii_lowercase().starts_with(&prefix))
            .and_then(|r| info(r.0))
    })
}

/// The table's row for `code` (a catalog's locale, any case).
pub fn info(code: &str) -> Option<Info> {
    TABLE
        .iter()
        .find(|r| r.0.eq_ignore_ascii_case(code))
        .map(|&(code, english, native, flag)| Info {
            code,
            english,
            native,
            flag,
        })
}

/// The code of Windows' display language as MDM offers it (English when none fits).
pub fn system_code() -> &'static str {
    base().code(base().system_lang())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A catalog built ([`publish`]) on a thread that [`GATED`] waits here while a test holds
    /// this; the other tests' builds never do.
    static BUILD_GATE: Mutex<()> = Mutex::new(());
    /// Whether the gated build has reached [`BUILD_GATE`].
    static AT_GATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    thread_local! {
        static GATED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub(super) fn building() {
        if GATED.with(std::cell::Cell::get) {
            AT_GATE.store(true, std::sync::atomic::Ordering::SeqCst);
            drop(BUILD_GATE.lock().unwrap_or_else(|e| e.into_inner()));
        }
    }

    /// A lookup never waits for a language being unpacked on another thread (the access keys'
    /// test unpacks all of them; the window's `t` waited behind each build on macOS's runner,
    /// failing a test of the window's start that allows it 5 s): with a build held half-way,
    /// a lookup on a third thread answers.
    #[test]
    fn a_lookup_never_waits_for_a_language_being_unpacked() {
        let _ = t("Started");
        let gate = BUILD_GATE.lock().unwrap_or_else(|e| e.into_inner());
        AT_GATE.store(false, std::sync::atomic::Ordering::SeqCst);
        let builder = std::thread::spawn(|| {
            GATED.with(|g| g.set(true));
            let loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
            publish(&loaded);
        });
        while !AT_GATE.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let lookup = std::thread::spawn(move || {
            let _ = tx.send((
                t("Started").to_owned(),
                i18n().t(lang(), "Started").to_owned(),
            ));
        });
        // Only a lookup that waits for the build (held until the gate opens) takes this long.
        let answered = rx.recv_timeout(std::time::Duration::from_secs(10));
        drop(gate);
        builder.join().unwrap();
        lookup.join().unwrap();
        assert!(answered.is_ok(), "the lookup waited for the build");
    }

    const LRI: char = '\u{2066}';
    const FSI: char = '\u{2068}';
    const PDI: char = '\u{2069}';

    #[test]
    fn a_reason_alone_starts_as_a_sentence() {
        assert_eq!(
            sentence_start_in("the site sent a web page", "en"),
            "The site sent a web page"
        );
        assert_eq!(sentence_start_in("сайт отправил", "ru"), "Сайт отправил");
        assert_eq!(sentence_start_in("indirme", "tr"), "İndirme");
        assert_eq!(sentence_start_in("أرسل الموقع", "ar"), "أرسل الموقع");
        assert_eq!(sentence_start_in("", "en"), "");
    }

    /// Every catalog unpacked, as one [`I18n`] of its own (MDM unpacks one language).
    fn every_catalog() -> I18n {
        let codes: Vec<&str> = RANGES.iter().map(|r| r.0).collect();
        let catalogs = RANGES.iter().map(|&(code, _, _)| {
            (
                code.to_owned(),
                String::new(),
                unpack(code).expect("a catalog"),
            )
        });
        I18n::from_owned(catalogs, &codes).0
    }

    /// #2445: each language unpacks to its catalog file as it is, its comment lines blank (so a
    /// problem's line number is the file's).
    #[test]
    fn each_language_unpacks_to_its_catalog() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../i18n");
        assert!(RANGES.len() > 80, "{} catalogs", RANGES.len());
        for &(code, _, _) in RANGES {
            let file = std::fs::read_to_string(root.join(format!("{code}.tsv"))).expect(code);
            let blanked: Vec<&str> = file
                .split('\n')
                .map(|l| if l.starts_with('#') { "" } else { l })
                .collect();
            assert!(unpack(code).expect(code) == blanked.join("\n"), "{code}");
        }
        assert_eq!(unpack("xx"), None);
    }

    /// #2445: using a language unpacks it and its region's parent.
    #[test]
    fn only_the_languages_used_are_unpacked() {
        let pt_br = base().from_code("pt-br").expect("pt-br");
        let i = i18n_with(pt_br);
        assert_eq!(i.t(pt_br, "Options"), every_catalog().t(pt_br, "Options"));
        assert_ne!(i.t(pt_br, "Options"), "Options");
        // The tests share one process, some of them looking up every language: which others
        // are unpacked depends on them (a real start unpacks one, its log says so).
        let loaded: Vec<&str> = LOADED.lock().unwrap().iter().map(|l| l.0).collect();
        assert!(
            loaded.contains(&"pt-br") && loaded.contains(&"pt"),
            "{loaded:?}"
        );
        assert_eq!(parent("pt-br"), Some("pt"));
        assert_eq!(parent("es-mx"), Some("es"));
        assert_eq!(parent("sr-latn"), None);
        assert_eq!(parent("ca-es-valencia"), None);
        assert_eq!(parent("de"), None);
    }

    /// Every embedded catalog parses with no problem (craft-i18n's own checks: placeholders,
    /// plural forms, the trailing ellipsis…), and every language of i18n/languages.tsv has one.
    #[test]
    fn every_catalog_is_clean_and_offered() {
        let problems = every_catalog().check_all();
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        for row in TABLE.iter().filter(|r| r.0 != "en") {
            assert!(
                i18n().from_code(row.0).is_some(),
                "no catalog for {}",
                row.0
            );
        }
    }

    #[test]
    fn data_goes_in_as_isolates() {
        // A path or an address reads left to right; a file name takes its own direction.
        assert_eq!(ltr(r"C:\dl\a.zip"), format!(r"{LRI}C:\dl\a.zip{PDI}"));
        assert_eq!(isolate("ملف.zip"), format!("{FSI}ملف.zip{PDI}"));
        // In a right-to-left sentence the values stay isolated (one isolate is kept, not
        // doubled), so a Latin name stays where the translator put it.
        let s = fmt("حذف \"{name}\"؟", &[("name", &isolate("report.zip"))]);
        assert_eq!(s, format!("حذف \"{FSI}report.zip{PDI}\"؟"));
        // English text with English values gets no marks; an Arabic name in an English
        // sentence is isolated, so it can't reorder the sentence.
        assert_eq!(
            fmt("Delete \"{name}\"?", &[("name", "a.zip")]),
            "Delete \"a.zip\"?"
        );
        assert_eq!(
            fmt("Delete \"{name}\"?", &[("name", "ملف.zip")]),
            format!("Delete \"{FSI}ملف.zip{PDI}\"?")
        );
    }

    /// #2734: a size in Arabic has its unit in Arabic ("38.52 غيغابايت"). Given as data that reads
    /// left to right, its number went to the unit's left, the wrong side ("Free:" line of
    /// Download File Info); it reads right to left, the number at the unit's right.
    #[test]
    fn a_size_in_right_to_left_words_keeps_its_number_at_its_start() {
        let ar = i18n().from_code("ar").unwrap();
        let catalog = i18n_with(ar);
        let size = catalog.measure(ar, 38.52, 2, "{n} GB");
        assert!(size.chars().any(|c| strong(c) == Some(true)), "{size}");
        let line = fmt(catalog.t(ar, "Free: {size}"), &[("size", &ltr(&size))]);
        // As the screen shows it, from its left: the unit, the number, then the label (read from
        // the right: the label, the number, the unit).
        let seen = shown(&line, Some(true));
        let number = seen.find("38.52").expect("the number");
        let label = seen.find(':').expect("the label's colon");
        let unit = seen.find(|c| strong(c) == Some(true)).expect("a letter");
        assert!(
            unit < number && number < label,
            "{seen:?}: the unit at the number's left, the label at its right"
        );
        // Data that has a left-to-right letter still reads left to right whole: a path whose
        // folders are Arabic, an address, a size with a Latin unit (Urdu's "GB").
        let path = r"C:\تنزيلات\فيديو\a.mp4";
        assert_eq!(ltr(path), format!("{LRI}{path}{PDI}"));
        assert_eq!(ltr("38.52 GB"), format!("{LRI}38.52 GB{PDI}"));
        assert_eq!(ltr("12:30"), format!("{LRI}12:30{PDI}"));
    }

    /// #2731: text MDM doesn't translate, drawn alone where interface text goes (a site's English
    /// error, an address, a Latin name), reads in its own direction in a right-to-left
    /// interface: its brackets and its full stop stay at its end. Interface text with a
    /// right-to-left word keeps the interface's direction, even when it starts with a Latin one.
    #[test]
    fn text_that_is_not_translated_reads_in_its_own_direction() {
        let error = "HTTP Error 404: Not Found (caused by <HTTPError 404: Not Found>)";
        assert!(!reads_rtl_in(error, true));
        assert_eq!(shown(error, Some(reads_rtl_in(error, true))), error);
        assert!(!reads_rtl_in("https://example.com/a?b=1.", true));
        // An English sentence with an Arabic value (a missing translation): left to right.
        let fallback = format!("Free: {FSI}38.52 غيغابايت{PDI}");
        assert!(!reads_rtl_in(&fallback, true));
        // Translated text: right to left, whatever comes first.
        assert!(reads_rtl_in("yt-dlp لم يتمكن من قراءة الصفحة.", true));
        assert!(reads_rtl_in("المساحة المتوفرة: 38.52 GB", true));
        // Nothing with a direction of its own (a number, a time) keeps the interface's.
        assert!(reads_rtl_in("38.52", true));
        assert!(reads_rtl_in("", true));
        // A left-to-right interface is left to right throughout, as before.
        assert!(!reads_rtl_in("حذف", false));
        assert!(!reads_rtl_in(error, false));
    }

    /// #2731: a paragraph's lines, drawn one by one, read as the paragraph does: a value cut by
    /// a break is isolated again on the next line in the direction it took, and a line of Latin
    /// letters in an Arabic sentence stays right to left (its full stop at its left).
    #[test]
    fn a_paragraph_s_lines_keep_its_direction_and_its_values() {
        const RLI: char = '\u{2067}';
        let lines = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // A first-strong value that starts with Latin letters stays left to right on its second
        // line, though that line's own first letter is Arabic.
        let out = lines_of_paragraph_in(
            lines(&[
                &format!("حذف {FSI}report"),
                &format!("ملف.zip{PDI} نهائيا؟"),
            ]),
            true,
        );
        assert_eq!(out[0], format!("حذف {FSI}report{PDI}"));
        assert_eq!(out[1], format!("{LRI}ملف.zip{PDI} نهائيا؟"));
        // An Arabic value starting a line: right to left.
        let out = lines_of_paragraph_in(
            lines(&[&format!("Delete {FSI}ملف"), &format!("report.zip{PDI}?")]),
            true,
        );
        assert_eq!(out[1], format!("\u{200E}{RLI}report.zip{PDI}?"));
        // A line with only Latin letters in an Arabic paragraph: the paragraph's mark first.
        let out = lines_of_paragraph_in(lines(&["تعذر الوصول إلى", "example.com."]), true);
        assert_eq!(out[1], "\u{200F}example.com.");
        assert!(reads_rtl_in(&out[1], true));
        // An English paragraph in an Arabic window, and any paragraph in an English one: as they
        // were.
        let english = lines(&[
            "HTTP Error 404: Not Found (caused by",
            "<HTTPError 404: Not Found>)",
        ]);
        assert_eq!(lines_of_paragraph_in(english.clone(), true), english);
        let arabic = lines(&["تعذر الوصول إلى", "example.com."]);
        assert_eq!(lines_of_paragraph_in(arabic.clone(), false), arabic);
    }

    /// The order a shell shows `text` in, without the invisible marks: the Unicode Bidi
    /// Algorithm's, the paragraph's direction `rtl`, or found from its first letter (`None`).
    fn shown(text: &str, rtl: Option<bool>) -> String {
        use unicode_bidi::{BidiInfo, Level};
        let level = rtl.map(|r| if r { Level::rtl() } else { Level::ltr() });
        let info = BidiInfo::new(text, level);
        let para = &info.paragraphs[0];
        info.reorder_line(para, para.range.clone())
            .chars()
            .filter(|c| {
                !matches!(*c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
            })
            .collect()
    }

    /// #2685: a file name in a sentence (a playlist's "First file: {name}") keeps its extension
    /// after it as the window reads: in a left-to-right window on its right, in a right-to-left
    /// one on its left and read as `.mp4`; a Latin name reads left to right in both.
    #[test]
    fn a_file_name_keeps_its_extension_after_it() {
        let arabic = "\u{633}\u{648}\u{631}\u{629} (1).mp4"; // data
        let letters: String = "\u{633}\u{648}\u{631}\u{629}".chars().rev().collect();
        // As a first-strong isolate in English (what the preview line did): `mp4.` ahead of it.
        let before = shown(
            &fmt("First file: {name}", &[("name", &isolate(arabic))]),
            Some(false),
        );
        assert!(before.starts_with("First file: mp4."), "{before:?}");
        let ltr_shown = shown(
            &fmt(
                "First file: {name}",
                &[("name", &file_name_in(arabic, false))],
            ),
            Some(false),
        );
        assert!(ltr_shown.ends_with(".mp4"), "{ltr_shown:?}");
        assert!(ltr_shown.contains(&letters), "{ltr_shown:?}");
        let rtl_shown = shown(&file_name_in(arabic, true), Some(true));
        assert!(rtl_shown.starts_with(".mp4"), "{rtl_shown:?}");
        assert!(rtl_shown.ends_with(&letters), "{rtl_shown:?}");
        for rtl in [false, true] {
            let latin = shown(&file_name_in("video (1).mp4", rtl), Some(rtl));
            assert_eq!(latin, "video (1).mp4", "rtl {rtl}");
        }
    }

    /// #919: what goes to the system has no isolate (Windows 10's taskbar drew them as boxes),
    /// and reads in the same order as MDM's own drawing of it.
    #[test]
    fn text_for_the_system_has_no_isolates_and_keeps_its_order() {
        let name = |n: &str| isolate(n);
        // The report's title: English, a Latin name. Only the isolates go.
        let title = format!("71% {}", name("TeraLace_1.2.3_universal.apk"));
        assert_eq!(
            os_text_in(&title, false),
            "71% TeraLace_1.2.3_universal.apk"
        );
        // No isolate: untouched, in any direction.
        for rtl in [false, true] {
            assert_eq!(
                os_text_in("Mister Download Manager", rtl),
                "Mister Download Manager"
            );
            assert_eq!(os_text_in("مدير التنزيل", rtl), "مدير التنزيل");
        }
        let cases: &[(String, bool)] = &[
            // A Hebrew name in an English title: it can't pull "71%" over to its side.
            (format!("71% {}", name("שלום (1).txt")), false),
            (format!("{} 71%", name("שלום")), false),
            // An English name in an Arabic title and sentence: its bracket stays its own, the
            // percentage and the Arabic words keep their places.
            (format!("71% {}", name("Report (final).zip")), true),
            (format!("{} 71%", name("Report (final)")), true),
            (
                fmt(
                    "تم تنزيل {file} إلى {folder}.",
                    &[("file", "video (2).mp4"), ("folder", &ltr(r"C:\dl\new"))],
                ),
                true,
            ),
            // Counts in an Arabic tip, one per line (the notification area's icon).
            (
                format!(
                    "Mister Download Manager\n{}",
                    fmt(
                        "{n} تنزيلات، {speed}",
                        &[("n", &ltr("3")), ("speed", &ltr("1.2 MB/s"))]
                    )
                ),
                true,
            ),
            // An Arabic name in an Arabic title, a name with its own isolate inside.
            (format!("45% {}", name("ملف 1.zip")), true),
            (format!("x {}", name(&format!("a {} b", ltr("1 2")))), true),
        ];
        for (text, rtl) in cases {
            let os = os_text_in(text, *rtl);
            assert!(
                !os.chars().any(|c| ('\u{2066}'..='\u{2069}').contains(&c)),
                "{os:?}"
            );
            for line in text.split('\n').zip(os.split('\n')) {
                let mdm = shown(line.0, Some(*rtl));
                assert_eq!(shown(line.1, Some(*rtl)), mdm, "{text:?} as {os:?}");
                // A shell that finds the direction itself, from the first letter, too.
                if line.1.chars().any(|c| matches!(c, '\u{200E}' | '\u{200F}')) {
                    assert_eq!(shown(line.1, None), mdm, "{text:?} as {os:?}, by itself");
                }
            }
            // Given its own result, it gives it back.
            assert_eq!(os_text_in(&os, *rtl), os);
        }
        // An isolate left open, a PDI that closes nothing.
        let odd = format!("{FSI}abc {PDI}{PDI}d {LRI}e");
        for rtl in [false, true] {
            let os = os_text_in(&odd, rtl);
            assert!(!os.chars().any(|c| ('\u{2066}'..='\u{2069}').contains(&c)));
        }
        assert_eq!(os_text_in(&odd, false), "abc d e");
    }

    #[test]
    fn right_to_left_languages() {
        let i = i18n();
        for code in ["ar", "fa", "he", "ur", "ug"] {
            if let Some(l) = i.from_code(code) {
                assert!(i.rtl(l), "{code}");
            }
        }
        assert!(!i.rtl(Lang::EN));
    }

    /// #837: the languages whose glyphs the interface draws a size larger.
    #[test]
    fn cjk_languages() {
        for code in ["zh-hans", "zh-hant", "ja", "ko"] {
            assert!(cjk_code(code), "{code}");
        }
        for code in ["en", "de", "fr", "ru", "ar", "th", "hi", "vi"] {
            assert!(!cjk_code(code), "{code}");
        }
    }

    const NNBSP: char = '\u{202f}';

    /// #128: numbers are grouped and pointed as the interface language writes them, whatever the
    /// system's region (here the United States'), and as the region does when it is in the same
    /// language.
    #[test]
    fn numbers_follow_the_interface_language() {
        let us = Region::from_tag("en-US");
        for (code, n, count, size) in [
            ("en", 10_200, "10,200".to_owned(), "1,234.50".to_owned()),
            ("de", 10_200, "10.200".to_owned(), "1.234,50".to_owned()),
            (
                "fr",
                10_200,
                format!("10{NNBSP}200"),
                format!("1{NNBSP}234,50"),
            ),
            // CLDR writes Arabic without a country in Latin digits, grouped the English way.
            ("ar", 10_200, "10,200".to_owned(), "1,234.50".to_owned()),
            // Hindi groups by lakh and crore.
            (
                "hi",
                10_010_200,
                "1,00,10,200".to_owned(),
                "1,234.50".to_owned(),
            ),
        ] {
            let f = number_format(code, &us);
            assert_eq!(f.integer(n), count, "{code}");
            assert_eq!(f.number(1234.5, 2), size, "{code}");
        }
        // A region in the interface's language keeps its own way, and a separator the user set.
        let swiss = Region::from_tag("de-CH");
        assert_eq!(
            number_format("de", &swiss).integer(10_200),
            Format::from_tag("de-CH").integer(10_200)
        );
        assert_ne!(number_format("de", &swiss).integer(10_200), "10.200");
        let egypt = Region::from_tag("ar-EG");
        assert_eq!(number_format("ar", &egypt).integer(10_200), "١٠٬٢٠٠");
        assert_eq!(number_format("de", &egypt).integer(10_200), "10.200");
        let mut own = Region::from_tag("de-DE");
        own.grouping = Some(Some('\''));
        assert_eq!(number_format("de", &own).integer(10_200), "10'200");
        // Catalog codes with a country or a script are read too.
        assert_eq!(number_format("pt-br", &us).integer(10_200), "10.200");
        assert_eq!(number_format("zh-hans", &us).integer(10_200), "10,200");
    }

    /// Counts, sizes and speeds take their numbers from that format, beside the catalogs' units
    /// (the way the list, the progress window and the playlist dialog write them).
    #[test]
    fn counts_sizes_and_speeds_in_the_interface_language() {
        let us = Region::from_tag("en-US");
        let i = every_catalog();
        let fr_count = format!("10{NNBSP}200");
        for (code, count, size, speed) in [
            ("de", "10.200", "1,50", "512,000"),
            ("fr", fr_count.as_str(), "1,50", "512,000"),
            ("ar", "10,200", "1.50", "512.000"),
            ("hi", "10,200", "1.50", "512.000"),
        ] {
            let l = i.from_code(code).expect(code);
            i.set_format(number_format(code, &us));
            let videos = craft_i18n::strip_isolates(&i.trn(l, 10_200, "{n} video", "{n} videos"));
            assert!(videos.contains(count), "{code}: {videos}");
            let mb = craft_i18n::strip_isolates(&i.measure(l, 1.5, 2, "{n} MB"));
            assert!(mb.contains(size), "{code}: {mb}");
            let rate = craft_i18n::strip_isolates(&i.measure(l, 512.0, 3, "{n} KB/sec"));
            assert!(rate.contains(speed), "{code}: {rate}");
        }
    }
}
