//! Window chrome as theme data (#2787): a drawn title bar's layout and its caption buttons' faces
//! and glyphs, state by state, read from a theme file's `[chrome]` table over a built-in preset
//! (`assets/chrome/<name>.toml`, written the same way), and painted by one painter
//! (`winui::caption`).
//!
//! ```toml
//! [chrome]
//! base = "windows11"              # a preset: windows11, metro, adwaita, breeze, luna, aero, aqua
//!
//! [chrome.caption]
//! align = "centre"                # start | centre
//!
//! [chrome.buttons.close.rest]     # Close at rest on the active window
//! face = "mix(caption.close, #ffffff, 0.2)"
//! glyph = "#ffffff"
//! ```
//!
//! A colour is an expression over the theme's own colour roles, so a dark variant follows its
//! seeds: `#rrggbb` / `#rrggbbaa`, a role's key (`caption.close`), `none` (nothing drawn), or
//! `mix(a, b, t)`, `shade(a, dl)`, `chroma(a, dl, k)`, `fade(a, k)` and `or(a, b)` over them
//! (`crate::derive`). A key MDM doesn't know or a value it can't read is named in a warning and
//! the base's value kept: a theme never gets half a title bar.
//!
//! Read from data so far: every look's layout, the faces of Windows 11's and Windows 8's flat
//! buttons and of GNOME's and KDE's round ones, Windows 7's strip (its faces, edges and glyphs'
//! outline), Windows XP's tiles (their faces, edges and glyphs), its bar's rows, its frame and
//! its corners, and Mac OS X's gels (their faces, edges and glyphs, Minimize's and Maximize's
//! own) and its bar's shading. The other looks' faces are still painted by `winui::caption`'s
//! code for their base until each moves here.

use egui::Color32;
use serde_json::Value;

use crate::palette::{CaptionLook, Palette};

// ---- colour expressions ----------------------------------------------------------------------

/// The longest expression read (a theme's are a few dozen characters).
const MAX_LEN: usize = 256;
/// The deepest nesting of functions read.
const MAX_DEPTH: usize = 8;

/// A colour expression, read once and resolved against the palette when painted.
#[derive(Clone, Debug, PartialEq)]
pub enum Colour {
    /// Nothing drawn.
    None,
    Literal(Color32),
    /// A palette role, by its key (checked when read).
    Role(&'static str),
    Mix(Box<Colour>, Box<Colour>, f32),
    Shade(Box<Colour>, f32),
    Chroma(Box<Colour>, f32, f32),
    /// The colour at `k` of its strength, alpha included (`Color32::gamma_multiply`).
    Fade(Box<Colour>, f32),
    /// The first colour, or the second where the first is transparent (a role the theme leaves
    /// unset, such as `caption.button.inactive`).
    Or(Box<Colour>, Box<Colour>),
}

impl Colour {
    /// Reads an expression; an error says what in it is wrong. Never panics, whatever the input.
    pub fn parse(s: &str) -> Result<Colour, String> {
        if s.len() > MAX_LEN {
            return Err(format!("longer than {MAX_LEN} characters"));
        }
        let mut p = Parser {
            s: s.as_bytes(),
            at: 0,
        };
        let c = p.colour(0)?;
        p.space();
        if p.at != p.s.len() {
            return Err(format!("unexpected {:?} after the colour", p.rest()));
        }
        Ok(c)
    }

    /// The colour in `pal`; None for [`Colour::None`].
    pub fn resolve(&self, pal: &Palette) -> Option<Color32> {
        use crate::derive::{mix, shade, shade_chroma};
        // A part that is `none` is refused when read; transparent if it were there.
        let of = |c: &Colour| c.resolve(pal).unwrap_or(Color32::TRANSPARENT);
        Some(match self {
            Colour::None => return None,
            Colour::Literal(c) => *c,
            // The inactive bar left transparent is the active one (as the role says), so a face
            // mixed into it (Windows 7's and Windows XP's) is mixed into the bar it is on.
            Colour::Role("caption.inactive") if pal.caption_inactive.a() == 0 => pal.caption,
            Colour::Role(key) => pal.role(key).unwrap_or(Color32::TRANSPARENT),
            Colour::Mix(a, b, t) => mix(of(a), of(b), *t),
            Colour::Shade(a, dl) => shade(of(a), *dl),
            Colour::Chroma(a, dl, k) => shade_chroma(of(a), *dl, *k),
            Colour::Fade(a, k) => of(a).gamma_multiply(*k),
            Colour::Or(a, b) => match of(a) {
                c if c.a() == 0 => of(b),
                c => c,
            },
        })
    }
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn rest(&self) -> String {
        String::from_utf8_lossy(&self.s[self.at.min(self.s.len())..])
            .chars()
            .take(16)
            .collect()
    }

    fn space(&mut self) {
        while self.s.get(self.at).is_some_and(|b| b.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    /// A word: ASCII letters, digits and `._-#+`.
    fn word(&mut self) -> String {
        self.space();
        let start = self.at;
        while self
            .s
            .get(self.at)
            .is_some_and(|b| b.is_ascii_alphanumeric() || b"._-#+".contains(b))
        {
            self.at += 1;
        }
        String::from_utf8_lossy(&self.s[start..self.at]).into_owned()
    }

    fn eat(&mut self, ch: u8) -> Result<(), String> {
        self.space();
        if self.s.get(self.at) == Some(&ch) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at {:?}", ch as char, self.rest()))
        }
    }

    fn number(&mut self, what: &str, lo: f32, hi: f32) -> Result<f32, String> {
        let w = self.word();
        let n: f32 = w
            .parse()
            .map_err(|_| format!("{what}: {w:?} is not a number"))?;
        if !n.is_finite() || n < lo || n > hi {
            return Err(format!("{what}: {w} is not from {lo} to {hi}"));
        }
        Ok(n)
    }

    fn colour(&mut self, depth: usize) -> Result<Colour, String> {
        if depth > MAX_DEPTH {
            return Err(format!("nested deeper than {MAX_DEPTH}"));
        }
        let w = self.word();
        if w.is_empty() {
            return Err(format!("expected a colour at {:?}", self.rest()));
        }
        if w.starts_with('#') {
            return crate::palette::parse_hex(&w)
                .map(Colour::Literal)
                .ok_or_else(|| format!("{w}: not #rrggbb or #rrggbbaa"));
        }
        self.space();
        if self.s.get(self.at) != Some(&b'(') {
            if w == "none" {
                return if depth == 0 {
                    Ok(Colour::None)
                } else {
                    Err("none: only on its own, not inside a function".into())
                };
            }
            return match crate::palette::ROLES.iter().find(|(k, _)| *k == w) {
                Some((k, _)) => Ok(Colour::Role(k)),
                None => Err(format!(
                    "{w}: not a colour role{}",
                    suggest(&w, crate::palette::ROLES.iter().map(|(k, _)| *k))
                )),
            };
        }
        self.eat(b'(')?;
        let a = Box::new(self.colour(depth + 1)?);
        let c = match w.as_str() {
            "mix" => {
                self.eat(b',')?;
                let b = Box::new(self.colour(depth + 1)?);
                self.eat(b',')?;
                Colour::Mix(a, b, self.number("mix's amount", 0.0, 1.0)?)
            }
            "shade" => {
                self.eat(b',')?;
                Colour::Shade(a, self.number("shade's lightness", -1.0, 1.0)?)
            }
            "chroma" => {
                self.eat(b',')?;
                let dl = self.number("chroma's lightness", -1.0, 1.0)?;
                self.eat(b',')?;
                Colour::Chroma(a, dl, self.number("chroma's factor", 0.0, 4.0)?)
            }
            "fade" => {
                self.eat(b',')?;
                Colour::Fade(a, self.number("fade's amount", 0.0, 1.0)?)
            }
            "or" => {
                self.eat(b',')?;
                Colour::Or(a, Box::new(self.colour(depth + 1)?))
            }
            _ => {
                return Err(format!(
                    "{w}: not a function (mix, shade, chroma, fade, or){}",
                    suggest(&w, ["mix", "shade", "chroma", "fade", "or"].into_iter())
                ));
            }
        };
        self.eat(b')')?;
        Ok(c)
    }
}

/// "; did you mean …?" for the known word nearest to `w` (two edits at most), else nothing.
fn suggest<'a>(w: &str, known: impl Iterator<Item = &'a str>) -> String {
    known
        .map(|k| (edits(w, k), k))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| format!("; did you mean {k}?"))
        .unwrap_or_default()
}

/// Levenshtein distance (short words: keys and roles; a long one is cut at 64 characters).
fn edits(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().take(64).collect();
    let b: Vec<char> = b.chars().take(64).collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

// ---- the spec ----------------------------------------------------------------------------------

/// Where the title sits in the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// After the icon (before it, right to left).
    Start,
    /// Centred in the bar, clear of the icon and the buttons.
    Centre,
}

/// Where a button's face sits in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The whole place, the bar's height (Windows 10 and 11).
    Full,
    /// Hung from the bar's top edge, `face-height` high (Windows 7 and 8).
    Hung,
    /// Centred in the place (Windows XP, GNOME, KDE, Mac OS X).
    Centred,
}

/// A button's face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A plain rectangle (Windows 8 to 11).
    Flat,
    /// A rounded, shaded tile with an edge (Windows XP).
    Rounded,
    /// Shaded tiles joined in one strip (Windows 7).
    Strip,
    /// A circle `face-width` across (GNOME, KDE, Mac OS X).
    Circle,
}

/// A caption button's state, for its colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Rest,
    Hover,
    Pressed,
    /// Greyed: can't be used now (whether the window is the active one doesn't count).
    Disabled,
}

const STATES: [(&str, State); 4] = [
    ("rest", State::Rest),
    ("hover", State::Hover),
    ("pressed", State::Pressed),
    ("disabled", State::Disabled),
];

/// One state's colours; each left out comes from the next table in [`Faces::get`]'s order.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Face {
    pub face: Option<Colour>,
    pub glyph: Option<Colour>,
    /// The face's one-pixel edge, where the shape draws one (Windows 7's strip, Windows XP's tiles).
    pub edge: Option<Colour>,
    /// A one-pixel outline round the glyph (Windows 7's white glyphs, outlined in dark).
    pub outline: Option<Colour>,
}

/// Which of a state's colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Face,
    Glyph,
    Edge,
    Outline,
}

impl Face {
    /// Its colour for `part`, where it sets one.
    fn of(&self, part: Part) -> Option<&Colour> {
        match part {
            Part::Face => self.face.as_ref(),
            Part::Glyph => self.glyph.as_ref(),
            Part::Edge => self.edge.as_ref(),
            Part::Outline => self.outline.as_ref(),
        }
    }
}

/// A button with tables of its own beside Close's (`minimize.<state>`, `maximize.<state>`,
/// `tray.<state>`): Mac OS X's amber Minimize and green Maximize, and MDM's own Hide button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    Minimize,
    Maximize,
    /// Hide the window in the notification area (MDM's own button).
    Tray,
}

/// Whose colours a table holds: every button's, Close's, or one button's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whose {
    Every,
    Close,
    Own(Own),
}

/// Every state's [`Face`], for the buttons, for Close and for each button with its own tables
/// ([`Own`]), on the active window and on an inactive one.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Faces {
    table: [Face; 16],
    /// Each [`Own`] button's states, on the active window then an inactive one.
    own: [[Face; 8]; 3],
}

impl Faces {
    fn index(close: bool, inactive: bool, state: State) -> usize {
        let s = match state {
            State::Rest => 0,
            State::Hover => 1,
            State::Pressed => 2,
            State::Disabled => 3,
        };
        usize::from(close) * 8 + usize::from(inactive) * 4 + s
    }

    fn slot(&mut self, close: bool, inactive: bool, state: State) -> &mut Face {
        &mut self.table[Self::index(close, inactive, state)]
    }

    /// The table of `whose` for `state`, on an inactive window or the active one.
    fn slot_of(&mut self, whose: Whose, inactive: bool, state: State) -> &mut Face {
        match whose {
            Whose::Every => self.slot(false, inactive, state),
            Whose::Close => self.slot(true, inactive, state),
            Whose::Own(own) => &mut self.own[own as usize][Self::index(false, inactive, state)],
        }
    }

    fn part(&self, close: bool, inactive: bool, state: State, part: Part) -> Option<&Colour> {
        self.table[Self::index(close, inactive, state)].of(part)
    }

    /// The colour for `part` that the button `own`'s own tables set: on an inactive window
    /// (`<own>.inactive.<state>`), then `<own>.<state>`; a greyed button's from `<own>.disabled`
    /// only. None where they set none: then every button's ([`Self::get`]).
    pub fn own(&self, own: Own, inactive: bool, state: State, part: Part) -> Option<Colour> {
        let table = &self.own[own as usize];
        let inactive = inactive && state != State::Disabled;
        [
            inactive.then(|| table[Self::index(false, true, state)].of(part)),
            Some(table[Self::index(false, false, state)].of(part)),
        ]
        .into_iter()
        .flatten()
        .flatten()
        .next()
        .cloned()
    }

    /// A button's colour for `part`, from the most particular table that sets it: Close's own
    /// on an inactive window (`close.inactive.<state>`), Close's (`close.<state>`), every
    /// button's on an inactive window (`inactive.<state>`), every button's (`<state>`); a greyed
    /// button's from `close.disabled` and `disabled` only. Then the same for the button at rest;
    /// then nothing (a face, an edge, an outline) or the title's colour (a glyph).
    pub fn get(&self, close: bool, inactive: bool, state: State, part: Part) -> Colour {
        let chain = |state: State| {
            let inactive = inactive && state != State::Disabled;
            [
                (close && inactive).then(|| self.part(true, true, state, part)),
                close.then(|| self.part(true, false, state, part)),
                inactive.then(|| self.part(false, true, state, part)),
                Some(self.part(false, false, state, part)),
            ]
            .into_iter()
            .flatten()
            .flatten()
            .next()
            .cloned()
        };
        chain(state)
            .or_else(|| {
                (state != State::Disabled)
                    .then(|| chain(State::Rest))
                    .flatten()
            })
            .unwrap_or(match part {
                Part::Glyph => Colour::Role("caption.text"),
                Part::Face | Part::Edge | Part::Outline => Colour::None,
            })
    }

    /// Whether any state's colours are set.
    #[cfg(test)]
    fn any(&self) -> bool {
        self.table
            .iter()
            .chain(self.own.iter().flatten())
            .any(|f| f.face.is_some() || f.glyph.is_some() || f.edge.is_some())
    }
}

/// The title.
#[derive(Clone, Debug, PartialEq)]
pub struct Caption {
    pub align: Align,
    /// The window's icon at the bar's start (the system menu's place).
    pub icon: bool,
    pub bold: bool,
}

/// The caption buttons, in points at 100 %.
#[derive(Clone, Debug, PartialEq)]
pub struct Buttons {
    pub place: Place,
    pub shape: Shape,
    /// A button's place across, Close's, and the room after the last one at the window's end.
    pub width: f32,
    pub close_width: f32,
    pub end: f32,
    /// The face's size in its place; 0: the place's width, the bar's height.
    pub face_width: f32,
    pub face_height: f32,
    /// The glyph's line width, where the glyph is drawn as lines.
    pub glyph_width: f32,
    /// The glyph's size, a share of its 16 points (Mac OS X's gels read it so far; the other
    /// looks keep their own).
    pub glyph_size: f32,
    /// One button's own glyph size, where the theme sets one (0: `glyph_size`).
    pub close_glyph_size: f32,
    pub minimize_glyph_size: f32,
    pub maximize_glyph_size: f32,
    pub faces: Faces,
}

impl Buttons {
    /// The glyph's size on one button (Close, or the one with `own` tables): its own where the
    /// theme sets one, else every button's.
    pub fn glyph_size_of(&self, close: bool, own: Option<Own>) -> f32 {
        let size = match own {
            _ if close => self.close_glyph_size,
            Some(Own::Minimize) => self.minimize_glyph_size,
            Some(Own::Maximize) => self.maximize_glyph_size,
            _ => 0.0,
        };
        if size > 0.0 { size } else { self.glyph_size }
    }
}

/// The window's frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Where the system draws its one-pixel border over the window's edge (Windows 11), keep
    /// the buttons' faces inside it: right for flat tiles whose face shows at rest (Windows 8's
    /// Close lost its top row under the border), wrong for outlined, hung ones, whose top edge
    /// then shows under the border as a second line.
    pub clear_system_border: bool,
    /// How wide the frame is, in points, where MDM draws it round the window (where the system
    /// doesn't: Windows 7 without composition, a Linux desktop, theme API steps 7 and 8); 0:
    /// none of its own.
    // Read by the platforms' frame (steps 7 and 8); the tests read it until then.
    #[cfg_attr(not(test), allow(dead_code))]
    pub width: f32,
    /// Its rings from the outside in, one pixel each, the last one filling the rest of the
    /// width: on the active window, and while it isn't the active one.
    pub rings: [Vec<Colour>; 2],
}

/// The bar's shading on the active window and while it isn't the active one: each stop a place
/// in the bar's height (0 its top edge, 1 its bottom edge, in order) and its colour; none: the
/// look's own (its flat colour, or its era's shading still painted by code).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Bar {
    pub stops: [Vec<(f32, Colour)>; 2],
}

/// What a window's corners become where the system can't round them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallback {
    /// Square: nothing painted outside the window.
    Square,
    /// Rounded by MDM, the outside of each corner painted in the frame's outer ring.
    Paint,
}

/// The window's corners, in points: rounded by the system where it can (Windows 11), else as
/// `fallback` says.
#[derive(Clone, Debug, PartialEq)]
pub struct Corners {
    pub top: f32,
    // Read by the platforms' shapes (theme API steps 7 and 8); the tests read it until then.
    #[cfg_attr(not(test), allow(dead_code))]
    pub bottom: f32,
    pub fallback: Fallback,
}

/// A theme's window chrome: a preset, and what the theme changed of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Chrome {
    /// The preset it starts from; the looks whose faces aren't data yet are painted by their
    /// base's code.
    pub base: CaptionLook,
    pub caption: Caption,
    pub buttons: Buttons,
    pub frame: Frame,
    pub bar: Bar,
    pub corners: Corners,
}

/// The presets, by name, each with its look.
pub const PRESETS: [(&str, CaptionLook); 7] = [
    ("windows11", CaptionLook::System),
    ("metro", CaptionLook::Metro),
    ("adwaita", CaptionLook::Adwaita),
    ("breeze", CaptionLook::Breeze),
    ("luna", CaptionLook::Luna),
    ("aero", CaptionLook::Aero),
    ("aqua", CaptionLook::Aqua),
];

fn preset_text(look: CaptionLook) -> &'static str {
    match look {
        CaptionLook::System => include_str!("../assets/chrome/windows11.toml"),
        CaptionLook::Metro => include_str!("../assets/chrome/metro.toml"),
        CaptionLook::Adwaita => include_str!("../assets/chrome/adwaita.toml"),
        CaptionLook::Breeze => include_str!("../assets/chrome/breeze.toml"),
        CaptionLook::Luna => include_str!("../assets/chrome/luna.toml"),
        CaptionLook::Aero => include_str!("../assets/chrome/aero.toml"),
        CaptionLook::Aqua => include_str!("../assets/chrome/aqua.toml"),
    }
}

/// Whether `look`'s button faces are read from data (else painted by its code).
fn faces_are_data(look: CaptionLook) -> bool {
    matches!(
        look,
        CaptionLook::System
            | CaptionLook::Metro
            | CaptionLook::Adwaita
            | CaptionLook::Breeze
            | CaptionLook::Aero
            | CaptionLook::Luna
            | CaptionLook::Aqua
    )
}

/// The presets whose button faces are read from data, by name, for a warning.
fn data_presets() -> String {
    let names: Vec<String> = PRESETS
        .iter()
        .filter(|(_, look)| faces_are_data(*look))
        .map(|(name, _)| format!("{name}'s"))
        .collect();
    names.join(", ")
}

impl Chrome {
    /// What a preset is read over (a test checks each preset sets every key).
    fn blank(base: CaptionLook) -> Chrome {
        Chrome {
            base,
            caption: Caption {
                align: Align::Start,
                icon: true,
                bold: false,
            },
            buttons: Buttons {
                place: Place::Full,
                shape: Shape::Flat,
                width: 46.0,
                close_width: 46.0,
                end: 0.0,
                face_width: 0.0,
                face_height: 0.0,
                glyph_width: 1.0,
                glyph_size: 1.0,
                close_glyph_size: 0.0,
                minimize_glyph_size: 0.0,
                maximize_glyph_size: 0.0,
                faces: Faces::default(),
            },
            frame: Frame {
                clear_system_border: false,
                width: 0.0,
                rings: Default::default(),
            },
            bar: Bar::default(),
            corners: Corners {
                top: 0.0,
                bottom: 0.0,
                fallback: Fallback::Square,
            },
        }
    }

    /// A preset, with its warnings and the keys it set.
    fn read_preset(look: CaptionLook) -> (Chrome, Vec<String>, Vec<String>) {
        let mut c = Chrome::blank(look);
        let mut warnings = Vec::new();
        let mut seen = Vec::new();
        match toml::from_str::<Value>(preset_text(look)) {
            Ok(v) => c.read(&v, "", &mut warnings, &mut seen),
            Err(e) => warnings.push(e.to_string()),
        }
        (c, warnings, seen)
    }

    /// The built-in preset of `look`.
    pub fn preset(look: CaptionLook) -> &'static Chrome {
        use std::sync::LazyLock;
        static ALL: LazyLock<Vec<Chrome>> = LazyLock::new(|| {
            PRESETS
                .iter()
                .map(|(_, look)| {
                    let (c, warnings, _) = Chrome::read_preset(*look);
                    debug_assert!(warnings.is_empty(), "{look:?}: {warnings:?}");
                    c
                })
                .collect()
        });
        let i = PRESETS.iter().position(|(_, l)| *l == look).unwrap_or(0);
        &ALL[i]
    }

    /// A theme file's `[chrome]` table over `inherited` (the theme it inherits's chrome, or the
    /// preset its `[controls] caption` names); its warnings start with `chrome.`.
    pub fn from_table(v: &Value, inherited: &Chrome, warnings: &mut Vec<String>) -> Chrome {
        let Some(t) = v.as_object() else {
            warnings.push("chrome: not a table".into());
            return inherited.clone();
        };
        let mut c = match t.get("base") {
            None => inherited.clone(),
            Some(b) => match PRESETS.iter().find(|(n, _)| Some(*n) == b.as_str()) {
                Some((_, look)) => Chrome::preset(*look).clone(),
                None => {
                    let names: Vec<&str> = PRESETS.iter().map(|(n, _)| *n).collect();
                    warnings.push(format!(
                        "chrome.base: {b} is not one of {}",
                        names.join(", ")
                    ));
                    inherited.clone()
                }
            },
        };
        let before = c.buttons.faces.clone();
        let mut seen = Vec::new();
        c.read(v, "chrome.", warnings, &mut seen);
        if c.buttons.faces != before && !faces_are_data(c.base) {
            warnings.push(format!(
                "chrome.buttons: the {:?} look's button colours aren't read from themes yet; \
                 only {} are",
                c.base,
                data_presets()
            ));
        }
        c
    }

    /// The keys of `v` into `self`, `prefix` before each key a warning names.
    fn read(
        &mut self,
        v: &Value,
        prefix: &str,
        warnings: &mut Vec<String>,
        seen: &mut Vec<String>,
    ) {
        let Some(t) = v.as_object() else {
            warnings.push(format!("{prefix}: not a table"));
            return;
        };
        for (k, v) in t {
            let path = format!("{prefix}{k}");
            match k.as_str() {
                "base" if !prefix.is_empty() => {}
                "caption" => {
                    let c = &mut self.caption;
                    table(
                        v,
                        &path,
                        warnings,
                        seen,
                        &["align", "icon", "bold"],
                        |k, v, w| match k {
                            "align" => one_of(
                                v,
                                w,
                                &[
                                    ("start", Align::Start),
                                    ("centre", Align::Centre),
                                    ("center", Align::Centre),
                                ],
                                &mut c.align,
                            ),
                            "icon" => boolean(v, w, &mut c.icon),
                            _ => boolean(v, w, &mut c.bold),
                        },
                    )
                }
                "buttons" => self.read_buttons(v, &path, warnings, seen),
                "frame" => {
                    let f = &mut self.frame;
                    table(
                        v,
                        &path,
                        warnings,
                        seen,
                        &["clear-system-border", "width", "rings"],
                        |k, v, w| match k {
                            "clear-system-border" => boolean(v, w, &mut f.clear_system_border),
                            "width" => size(v, w, 0.0, 16.0, &mut f.width),
                            _ => Err(pair(v, w, &mut f.rings, |v, w, slot| {
                                colours(v, w, 8, slot)
                            })),
                        },
                    )
                }
                "bar" => {
                    let b = &mut self.bar;
                    table(
                        v,
                        &path,
                        warnings,
                        seen,
                        &["active", "inactive"],
                        |k, v, w| Err(stops(v, w, &mut b.stops[usize::from(k == "inactive")])),
                    )
                }
                "corners" => {
                    let c = &mut self.corners;
                    table(
                        v,
                        &path,
                        warnings,
                        seen,
                        &["top", "bottom", "fallback"],
                        |k, v, w| match k {
                            "top" => size(v, w, 0.0, 16.0, &mut c.top),
                            "bottom" => size(v, w, 0.0, 16.0, &mut c.bottom),
                            _ => one_of(
                                v,
                                w,
                                &[("square", Fallback::Square), ("paint", Fallback::Paint)],
                                &mut c.fallback,
                            ),
                        },
                    )
                }
                _ => warnings.push(format!(
                    "{path}: not a key{}",
                    suggest(
                        k,
                        ["base", "caption", "buttons", "frame", "bar", "corners"].into_iter()
                    )
                )),
            }
        }
    }

    fn read_buttons(
        &mut self,
        v: &Value,
        path: &str,
        warnings: &mut Vec<String>,
        seen: &mut Vec<String>,
    ) {
        const KEYS: [&str; 21] = [
            "place",
            "shape",
            "width",
            "close-width",
            "end",
            "face-width",
            "face-height",
            "glyph-width",
            "glyph-size",
            "close-glyph-size",
            "minimize-glyph-size",
            "maximize-glyph-size",
            "rest",
            "hover",
            "pressed",
            "disabled",
            "inactive",
            "close",
            "minimize",
            "maximize",
            "tray",
        ];
        let b = &mut self.buttons;
        table(v, path, warnings, seen, &KEYS, |k, v, w| match k {
            "place" => one_of(
                v,
                w,
                &[
                    ("full", Place::Full),
                    ("hung", Place::Hung),
                    ("centred", Place::Centred),
                    ("centered", Place::Centred),
                ],
                &mut b.place,
            ),
            "shape" => one_of(
                v,
                w,
                &[
                    ("flat", Shape::Flat),
                    ("rounded", Shape::Rounded),
                    ("strip", Shape::Strip),
                    ("circle", Shape::Circle),
                ],
                &mut b.shape,
            ),
            "width" => size(v, w, 8.0, 96.0, &mut b.width),
            "close-width" => size(v, w, 8.0, 96.0, &mut b.close_width),
            "end" => size(v, w, 0.0, 32.0, &mut b.end),
            "face-width" => size(v, w, 0.0, 96.0, &mut b.face_width),
            "face-height" => size(v, w, 0.0, 64.0, &mut b.face_height),
            "glyph-width" => size(v, w, 0.5, 4.0, &mut b.glyph_width),
            "glyph-size" => size(v, w, 0.25, 2.0, &mut b.glyph_size),
            "close-glyph-size" => size(v, w, 0.25, 2.0, &mut b.close_glyph_size),
            "minimize-glyph-size" => size(v, w, 0.25, 2.0, &mut b.minimize_glyph_size),
            "maximize-glyph-size" => size(v, w, 0.25, 2.0, &mut b.maximize_glyph_size),
            "inactive" => Err(states(v, w, &mut b.faces, Whose::Every)),
            "close" => Err(own(v, w, &mut b.faces, Whose::Close)),
            "minimize" => Err(own(v, w, &mut b.faces, Whose::Own(Own::Minimize))),
            "maximize" => Err(own(v, w, &mut b.faces, Whose::Own(Own::Maximize))),
            "tray" => Err(own(v, w, &mut b.faces, Whose::Own(Own::Tray))),
            state => Err(face(v, w, b.faces.slot(false, false, state_of(state)))),
        });
    }

    /// A button's colour for `part` in `state`, resolved against `pal` (None: nothing drawn).
    pub fn colour(
        &self,
        pal: &Palette,
        close: bool,
        inactive: bool,
        state: State,
        part: Part,
    ) -> Option<Color32> {
        self.buttons
            .faces
            .get(close, inactive, state, part)
            .resolve(pal)
    }

    /// [`Self::colour`] for a button with tables of its own (`own`: Minimize, Maximize, Hide):
    /// their colour where they set one ([`Faces::own`]), else every button's (or Close's).
    pub fn colour_of(
        &self,
        pal: &Palette,
        own: Option<Own>,
        close: bool,
        inactive: bool,
        state: State,
        part: Part,
    ) -> Option<Color32> {
        match own.and_then(|o| self.buttons.faces.own(o, inactive, state, part)) {
            Some(c) => c.resolve(pal),
            None => self.colour(pal, close, inactive, state, part),
        }
    }

    /// The bar's shading on the active window or an inactive one, resolved against `pal`;
    /// None where the theme leaves it to its look ([`Bar`]).
    pub fn bar(&self, pal: &Palette, active: bool) -> Option<Vec<(f32, Color32)>> {
        let stops = &self.bar.stops[usize::from(!active)];
        (!stops.is_empty()).then(|| {
            stops
                .iter()
                .map(|(t, c)| (*t, c.resolve(pal).unwrap_or(Color32::TRANSPARENT)))
                .collect()
        })
    }

    /// The frame's rings from the outside in on the active window or an inactive one, resolved
    /// against `pal`.
    pub fn rings(&self, pal: &Palette, active: bool) -> Vec<Color32> {
        self.frame.rings[usize::from(!active)]
            .iter()
            .map(|c| c.resolve(pal).unwrap_or(Color32::TRANSPARENT))
            .collect()
    }
}

/// The active theme's chrome.
pub fn current() -> &'static Chrome {
    let t = crate::theme::current();
    match &t.chrome {
        Some(c) => c,
        None => Chrome::preset(t.controls.caption),
    }
}

fn state_of(key: &str) -> State {
    STATES
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(State::Rest, |(_, s)| *s)
}

/// Reads each key of the table `v` (named `path`) with `each`, whose `Err` holds the key's
/// warnings, one a line (empty: none).
fn table(
    v: &Value,
    path: &str,
    warnings: &mut Vec<String>,
    seen: &mut Vec<String>,
    keys: &[&str],
    mut each: impl FnMut(&str, &Value, &str) -> Result<(), String>,
) {
    let Some(t) = v.as_object() else {
        warnings.push(format!("{path}: not a table"));
        return;
    };
    for (k, v) in t {
        let at = format!("{path}.{k}");
        if !keys.contains(&k.as_str()) {
            warnings.push(format!(
                "{at}: not a key{}",
                suggest(k, keys.iter().copied())
            ));
            continue;
        }
        seen.push(at.trim_start_matches("chrome.").to_owned());
        if let Err(e) = each(k, v, &at) {
            warnings.extend(e.lines().filter(|l| !l.is_empty()).map(str::to_owned));
        }
    }
}

fn boolean(v: &Value, path: &str, slot: &mut bool) -> Result<(), String> {
    match v.as_bool() {
        Some(b) => {
            *slot = b;
            Ok(())
        }
        None => Err(format!("{path}: true or false")),
    }
}

fn size(v: &Value, path: &str, lo: f32, hi: f32, slot: &mut f32) -> Result<(), String> {
    match v.as_f64().map(|n| n as f32) {
        Some(n) if n.is_finite() && (lo..=hi).contains(&n) => {
            *slot = n;
            Ok(())
        }
        _ => Err(format!("{path}: {v} is not a size from {lo} to {hi}")),
    }
}

fn one_of<T: Copy>(v: &Value, path: &str, names: &[(&str, T)], slot: &mut T) -> Result<(), String> {
    match names.iter().find(|(n, _)| Some(*n) == v.as_str()) {
        Some((_, x)) => {
            *slot = *x;
            Ok(())
        }
        None => {
            let all: Vec<&str> = names.iter().map(|(n, _)| *n).collect();
            Err(format!("{path}: {v} is not one of {}", all.join(", ")))
        }
    }
}

/// One colour that can't be `none` (a stop's, a ring's): its warning, if any.
fn solid(v: &Value, path: &str) -> Result<Colour, String> {
    match v.as_str().map(Colour::parse) {
        Some(Ok(Colour::None)) => Err(format!("{path}: none is not a colour here")),
        Some(Ok(c)) => Ok(c),
        Some(Err(e)) => Err(format!("{path}: {e}")),
        None => Err(format!("{path}: {v} is not a colour")),
    }
}

/// A list of at most `most` colours (a frame's rings), kept only when every one reads; its
/// warnings, one a line.
fn colours(v: &Value, path: &str, most: usize, slot: &mut Vec<Colour>) -> String {
    let Some(list) = v.as_array() else {
        return format!("{path}: not a list of colours");
    };
    if list.len() > most {
        return format!("{path}: more than {most} colours");
    }
    let (read, out): (Vec<_>, Vec<_>) = list
        .iter()
        .enumerate()
        .map(|(i, c)| solid(c, &format!("{path}[{i}]")))
        .partition(Result::is_ok);
    if out.is_empty() {
        *slot = read.into_iter().flatten().collect();
    }
    let out: Vec<String> = out.into_iter().filter_map(Result::err).collect();
    out.join("\n")
}

/// A gradient (`bar.active`): at most 32 `[place, colour]` stops, each place from 0 (the top
/// edge) to 1 (the bottom edge) and none before the one above it; kept only when every stop
/// reads. Its warnings, one a line.
fn stops(v: &Value, path: &str, slot: &mut Vec<(f32, Colour)>) -> String {
    const MOST: usize = 32;
    let Some(list) = v.as_array() else {
        return format!("{path}: not a list of [place, colour] stops");
    };
    if list.len() > MOST {
        return format!("{path}: more than {MOST} stops");
    }
    let mut out = Vec::new();
    let mut read = Vec::new();
    let mut last = 0.0;
    for (i, s) in list.iter().enumerate() {
        let at = format!("{path}[{i}]");
        let (Some(t), c) = (match s.as_array().map(Vec::as_slice) {
            Some([t, c]) => (t.as_f64().map(|t| t as f32), c),
            _ => (None, s),
        }) else {
            out.push(format!("{at}: {s} is not [place, colour]"));
            continue;
        };
        if !(last..=1.0).contains(&t) {
            out.push(format!("{at}: {t} is not a place from {last} to 1"));
            continue;
        }
        last = t;
        match solid(c, &at) {
            Ok(c) => read.push((t, c)),
            Err(e) => out.push(e),
        }
    }
    if out.is_empty() {
        *slot = read;
    }
    out.join("\n")
}

/// A table of two (`active`, `inactive`), each read by `each`; its warnings, one a line.
fn pair<T>(
    v: &Value,
    path: &str,
    slots: &mut [T; 2],
    each: impl Fn(&Value, &str, &mut T) -> String,
) -> String {
    let Some(t) = v.as_object() else {
        return format!("{path}: not a table (active, inactive)");
    };
    let mut out = Vec::new();
    for (k, v) in t {
        let at = format!("{path}.{k}");
        match k.as_str() {
            "active" => out.push(each(v, &at, &mut slots[0])),
            "inactive" => out.push(each(v, &at, &mut slots[1])),
            _ => out.push(format!(
                "{at}: not a key{}",
                suggest(k, ["active", "inactive"].into_iter())
            )),
        }
    }
    out.join("\n")
}

/// A state's table (`face`, `glyph`, `edge`, `outline`); its warnings, one a line.
fn face(v: &Value, path: &str, slot: &mut Face) -> String {
    const KEYS: [&str; 4] = ["face", "glyph", "edge", "outline"];
    let Some(t) = v.as_object() else {
        return format!("{path}: not a table ({})", KEYS.join(", "));
    };
    let mut out = Vec::new();
    for (k, v) in t {
        let target = match k.as_str() {
            "face" => &mut slot.face,
            "glyph" => &mut slot.glyph,
            "edge" => &mut slot.edge,
            "outline" => &mut slot.outline,
            _ => {
                out.push(format!(
                    "{path}.{k}: not a key{}",
                    suggest(k, KEYS.into_iter())
                ));
                continue;
            }
        };
        match v.as_str().map(Colour::parse) {
            Some(Ok(c)) => *target = Some(c),
            Some(Err(e)) => out.push(format!("{path}.{k}: {e}")),
            None => out.push(format!("{path}.{k}: {v} is not a colour")),
        }
    }
    out.join("\n")
}

/// A table of states on an inactive window (`inactive`, `close.inactive`, `minimize.inactive`, ...).
fn states(v: &Value, path: &str, faces: &mut Faces, whose: Whose) -> String {
    let Some(t) = v.as_object() else {
        return format!("{path}: not a table of states");
    };
    let mut out = Vec::new();
    for (k, v) in t {
        let at = format!("{path}.{k}");
        if STATES.iter().any(|(s, _)| s == k) {
            out.push(face(v, &at, faces.slot_of(whose, true, state_of(k))));
        } else {
            out.push(format!(
                "{at}: not a state{}",
                suggest(k, STATES.iter().map(|(s, _)| *s))
            ));
        }
    }
    out.join("\n")
}

/// One button's own table (Close's, Minimize's, Maximize's, Hide's): its states, and `inactive`.
fn own(v: &Value, path: &str, faces: &mut Faces, whose: Whose) -> String {
    let Some(t) = v.as_object() else {
        return format!("{path}: not a table of states");
    };
    let mut out = Vec::new();
    for (k, v) in t {
        let at = format!("{path}.{k}");
        if k == "inactive" {
            out.push(states(v, &at, faces, whose));
        } else if STATES.iter().any(|(s, _)| s == k) {
            out.push(face(v, &at, faces.slot_of(whose, false, state_of(k))));
        } else {
            out.push(format!(
                "{at}: not a state{}",
                suggest(k, STATES.iter().map(|(s, _)| *s).chain(["inactive"]))
            ));
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every preset reads without a warning and sets every key, so a theme's base is whole; the
    /// looks whose faces are data set them too.
    #[test]
    fn presets_are_whole() {
        const ALL: [&str; 12] = [
            "caption.align",
            "caption.icon",
            "caption.bold",
            "buttons.place",
            "buttons.shape",
            "buttons.width",
            "buttons.close-width",
            "buttons.end",
            "buttons.face-width",
            "buttons.face-height",
            "buttons.glyph-width",
            "frame.clear-system-border",
        ];
        for (name, look) in PRESETS {
            let (c, warnings, seen) = Chrome::read_preset(look);
            assert!(warnings.is_empty(), "{name}: {warnings:?}");
            for k in ALL {
                assert!(seen.iter().any(|s| s == k), "{name} lacks {k}");
            }
            assert_eq!(c.buttons.faces.any(), faces_are_data(look), "{name}");
        }
    }

    /// #2787: only flat tiles keep clear of Windows 11's border (an outlined, hung button's top
    /// edge under it showed as a second line).
    #[test]
    fn only_flat_tiles_clear_the_system_border() {
        for (name, look) in PRESETS {
            let c = Chrome::preset(look);
            assert_eq!(
                c.frame.clear_system_border,
                look == CaptionLook::Metro,
                "{name}"
            );
        }
    }

    #[test]
    fn colours_read_and_resolve() {
        let pal = &crate::palette::CLASSIC.light;
        let c = Colour::parse("mix(caption.close, #ffffff, 0.5)").unwrap();
        assert_eq!(
            c.resolve(pal),
            Some(crate::derive::mix(pal.caption_close, Color32::WHITE, 0.5))
        );
        assert_eq!(Colour::parse(" none ").unwrap().resolve(pal), None);
        assert_eq!(
            Colour::parse("fade( caption.close ,0.9 )")
                .unwrap()
                .resolve(pal),
            Some(pal.caption_close.gamma_multiply(0.9))
        );
        assert_eq!(
            Colour::parse("#11223380").unwrap(),
            Colour::Literal(Color32::from_rgba_unmultiplied(0x11, 0x22, 0x33, 0x80))
        );
        // Each error says what is wrong.
        let e = |s: &str| Colour::parse(s).unwrap_err();
        assert!(e("caption.clse").contains("did you mean caption.close?"));
        assert!(e("mx(caption, caption, 0.1)").contains("did you mean mix?"));
        assert!(e("mix(caption, caption, 2)").contains("from 0 to 1"));
        assert!(e("shade(caption, NaN)").contains("not from"));
        assert!(e("shade(caption, 1e40)").contains("not from"));
        assert!(e("shade(caption, x)").contains("not a number"));
        assert!(e("mix(none, caption, 0.5)").contains("only on its own"));
        assert!(e("#12345").contains("not #rrggbb"));
        assert!(e("caption)").contains("unexpected"));
        assert!(e("").contains("expected a colour"));
    }

    /// The expression reader never panics and never runs away, whatever it is given: random
    /// characters and pieces of expressions, deep nesting, huge and odd numbers; and whatever it
    /// accepts resolves.
    #[test]
    fn colour_reader_never_panics() {
        let pal = &crate::palette::CLASSIC.dark;
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        const PIECES: [&str; 24] = [
            "mix(",
            "shade(",
            "chroma(",
            "fade(",
            ")",
            ",",
            " ",
            "caption",
            "caption.close",
            "#ffffff",
            "#12",
            "none",
            "0.5",
            "-0.1",
            "1e309",
            "NaN",
            "inf",
            "-inf",
            "1e-45",
            "999999999999999999999",
            "é",
            "\u{0}",
            "((",
            "#ffffffff",
        ];
        let mut read = 0;
        for _ in 0..50_000 {
            let n = (next() % 24) as usize;
            let s: String = (0..n)
                .map(|_| {
                    if next() % 5 == 0 {
                        char::from_u32((next() % 0x11_0000) as u32)
                            .unwrap_or('?')
                            .to_string()
                    } else {
                        PIECES[(next() % PIECES.len() as u64) as usize].to_owned()
                    }
                })
                .collect();
            if let Ok(c) = Colour::parse(&s) {
                let _ = c.resolve(pal);
                read += 1;
            }
        }
        // Some random input is a colour (the pieces make whole ones too).
        assert!(read > 0);
        for depth in [MAX_DEPTH, MAX_DEPTH + 1, 10_000] {
            let s = format!("{}caption{}", "fade(".repeat(depth), ", 0.5)".repeat(depth));
            assert_eq!(Colour::parse(&s).is_ok(), depth <= MAX_DEPTH, "{depth}");
        }
        let deep = format!("{}caption", "fade(".repeat(MAX_DEPTH + 2));
        assert!(Colour::parse(&deep).unwrap_err().contains("nested deeper"));
        assert!(Colour::parse(&"(".repeat(100_000)).is_err());
        assert!(Colour::parse(&"#".repeat(200)).is_err());
        assert!(Colour::parse("mix(caption, caption, 0.5").is_err());
    }

    /// A theme's table over its base: its keys win, a bad key or value is named and the base's
    /// kept, and the colours fall back as [`Faces::get`] says.
    #[test]
    fn a_theme_table_overrides_its_base() {
        let base = Chrome::preset(CaptionLook::System);
        let v: Value = toml::from_str(
            r##"
            [caption]
            align = "centre"
            bold = "yes"
            [buttons]
            width = 500
            hovr = 1
            [buttons.close.rest]
            face = "#ff0000"
            [buttons.close.inactive.rest]
            face = "none"
            [buttons.inactive.hover]
            glyph = "shade(caption.text, 0.1"
            "##,
        )
        .unwrap();
        let mut w = Vec::new();
        let c = Chrome::from_table(&v, base, &mut w);
        assert_eq!(c.caption.align, Align::Centre);
        assert!(!c.caption.bold);
        assert_eq!(c.buttons.width, base.buttons.width);
        assert_eq!(w.len(), 4, "{w:?}");
        let has = |s: &str| w.iter().any(|w| w.contains(s));
        assert!(has("chrome.caption.bold: true or false"), "{w:?}");
        assert!(has("chrome.buttons.width: 500 is not a size"), "{w:?}");
        assert!(
            has("chrome.buttons.hovr: not a key; did you mean hover?"),
            "{w:?}"
        );
        assert!(
            has("chrome.buttons.inactive.hover.glyph: expected ')'"),
            "{w:?}"
        );
        let pal = &crate::palette::CLASSIC.light;
        let red = Some(Color32::from_rgb(0xff, 0, 0));
        assert_eq!(c.colour(pal, true, false, State::Rest, Part::Face), red);
        assert_eq!(c.colour(pal, true, true, State::Rest, Part::Face), None);
        // Close under the pointer: the base's, not its own colour at rest.
        assert_eq!(
            c.colour(pal, true, false, State::Hover, Part::Face),
            Some(pal.caption_close)
        );
        // A bad base is named, the inherited one kept.
        let mut w = Vec::new();
        let v: Value = toml::from_str("base = \"luan\"").unwrap();
        assert_eq!(&Chrome::from_table(&v, base, &mut w), base);
        assert_eq!(w.len(), 1, "{w:?}");
        // Every look's colours are data now (Mac OS X's were the last still code): read, with
        // no warning.
        let mut w = Vec::new();
        let v: Value =
            toml::from_str("base = \"aqua\"\n[buttons.rest]\nface = \"#000000\"").unwrap();
        let c = Chrome::from_table(&v, base, &mut w);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(
            c.colour(pal, false, false, State::Rest, Part::Face),
            Some(Color32::BLACK)
        );
        // Anything else in the table: named, nothing taken from it.
        for junk in [
            "chrome = 3",
            "[chrome]\ncaption = 1",
            "[chrome.buttons]\nrest = 1",
        ] {
            let v: Value = toml::from_str(junk).unwrap();
            let mut w = Vec::new();
            let got = Chrome::from_table(&v["chrome"], base, &mut w);
            assert_eq!(&got, base, "{junk}");
            assert_eq!(w.len(), 1, "{junk}: {w:?}");
        }
    }

    /// Windows 11's and Windows 8's colours, state by state, as their code painted them: the
    /// hover and pressed tints, Close red under the pointer, Windows 8's Close red at rest on the
    /// active window only, the inactive and greyed glyphs.
    #[test]
    fn flat_faces_match_the_painted_ones() {
        use State::*;
        for pal in [
            &crate::palette::CLASSIC.light,
            &crate::palette::CLASSIC.dark,
        ] {
            for (look, metro) in [(CaptionLook::System, false), (CaptionLook::Metro, true)] {
                let c = Chrome::preset(look);
                for close in [false, true] {
                    for active in [true, false] {
                        for state in [Rest, Hover, Pressed, Disabled] {
                            let enabled = state != Disabled;
                            let (hover, pressed) = (state == Hover, state == Pressed);
                            let red = metro && close && enabled && active;
                            let rgb = Color32::from_rgb;
                            let want_face = match (pressed, hover, close) {
                                _ if !enabled => None,
                                (true, _, true) if red => Some(rgb(0x99, 0x3d, 0x3d)),
                                (false, true, true) if red => Some(rgb(0xe0, 0x43, 0x43)),
                                (false, false, true) if red => Some(rgb(0xc7, 0x50, 0x50)),
                                (true, _, true) => Some(pal.caption_close.gamma_multiply(0.9)),
                                (false, true, true) => Some(pal.caption_close),
                                (true, _, false) => Some(pal.caption_pressed),
                                (false, true, false) => Some(pal.caption_hot),
                                _ => None,
                            };
                            let want_glyph = if red {
                                Color32::WHITE
                            } else if close && pressed {
                                pal.caption_close_text.gamma_multiply(0.7)
                            } else if close && hover {
                                pal.caption_close_text
                            } else if !enabled || !active {
                                pal.caption_text_inactive
                            } else {
                                pal.caption_text
                            };
                            let at = format!("{look:?} close {close} active {active} {state:?}");
                            let face = c.colour(pal, close, !active, state, Part::Face);
                            let glyph = c.colour(pal, close, !active, state, Part::Glyph);
                            assert_eq!(face, want_face, "{at}");
                            assert_eq!(glyph, Some(want_glyph), "{at}");
                        }
                    }
                }
            }
        }
    }

    /// Windows XP's tiles, state by state, as their code painted them before their colours were
    /// data (#45, #1612): the face (Close red-orange, the others the theme's button colour)
    /// lighter toward the gloss under the pointer and darker pressed; greyed, faded into the bar;
    /// while the window isn't the active one, the theme's own inactive face, edge and glyph
    /// (Luna sets them), else the face faded into the bar, the edge as on the active window and
    /// the glyph faded. The edge is the gloss, the glyph the close text's colour. Luna's own
    /// palettes and the classic one (which sets no inactive colours), light and dark. A greyed
    /// button is checked on the active window, and the classic palette's inactive hover and
    /// pressed are left out: there the hover's tint now comes after the fade (the old code
    /// faded the tinted face), the same colours a shade apart.
    #[test]
    fn luna_faces_match_the_painted_ones() {
        use crate::derive::{mix, shade};
        use State::*;
        let theme = crate::themefile::builtin("luna", include_str!("../assets/themes/luna.toml"));
        let c = Chrome::preset(CaptionLook::Luna);
        let mut checked = 0;
        for pal in [
            &theme.light,
            &theme.dark,
            &crate::palette::CLASSIC.light,
            &crate::palette::CLASSIC.dark,
        ] {
            for close in [false, true] {
                for active in [true, false] {
                    for state in [Rest, Hover, Pressed, Disabled] {
                        let enabled = state != Disabled;
                        if !enabled && !active {
                            continue;
                        }
                        let bar = if !active && pal.caption_inactive.a() > 0 {
                            pal.caption_inactive
                        } else {
                            pal.caption
                        };
                        let inactive = enabled && !active;
                        let own = if close {
                            pal.caption_close_inactive
                        } else {
                            pal.caption_button_inactive
                        };
                        let own = (inactive && own.a() > 0).then_some(own);
                        if inactive && own.is_none() && state != Rest {
                            continue;
                        }
                        let base = own.unwrap_or(if close {
                            pal.caption_close
                        } else {
                            pal.caption_button
                        });
                        let base = match state {
                            Pressed => shade(base, -0.1),
                            Hover => mix(base, pal.gloss, 0.3),
                            _ => base,
                        };
                        let want_face = if (enabled && active) || own.is_some() {
                            base
                        } else {
                            mix(base, bar, 0.55)
                        };
                        let want_edge = if !active && pal.caption_edge_inactive.a() > 0 {
                            pal.caption_edge_inactive
                        } else {
                            pal.gloss
                        };
                        let glyph = pal.caption_glyph_inactive;
                        let want_glyph = if enabled && active {
                            pal.caption_close_text
                        } else if inactive && glyph.a() > 0 {
                            glyph
                        } else {
                            pal.caption_close_text.gamma_multiply(0.7)
                        };
                        let at = format!("{} close {close} active {active} {state:?}", pal.dark);
                        let get = |part| c.colour(pal, close, !active, state, part);
                        assert_eq!(get(Part::Face), Some(want_face), "{at}");
                        assert_eq!(get(Part::Edge), Some(want_edge), "{at}");
                        assert_eq!(get(Part::Glyph), Some(want_glyph), "{at}");
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 2 * 2 * 7 + 2 * 2 * 5);
    }

    /// Windows XP's bar, row by row, as its code shaded it (#1612): the active bar's stops each
    /// on a row's centre of the 32-point bar, from the bar's own colour; the inactive one's from
    /// the inactive colour, or the active one where a theme leaves it transparent.
    #[test]
    fn luna_bar_is_its_painted_rows() {
        use crate::derive::{shade, shade_chroma};
        let theme = crate::themefile::builtin("luna", include_str!("../assets/themes/luna.toml"));
        let c = Chrome::preset(CaptionLook::Luna);
        for pal in [
            &theme.light,
            &theme.dark,
            &crate::palette::CLASSIC.light,
            &crate::palette::CLASSIC.dark,
        ] {
            let bar = pal.caption;
            let top = |row: f32| (row + 0.5) / 32.0;
            let end = |row: f32| 1.0 - (row + 0.5) / 32.0;
            let v = |dl: f32, k: f32| shade_chroma(bar, dl, k);
            let active = vec![
                (top(1.0), v(0.204, 1.11)),
                (top(2.0), v(0.204, 1.24)),
                (top(3.0), v(0.12, 1.23)),
                (top(4.0), v(0.031, 1.04)),
                (top(5.0), v(0.014, 1.02)),
                (top(7.0), bar),
                (end(18.0), bar),
                (end(12.0), v(0.017, 1.04)),
                (end(8.0), v(0.041, 1.07)),
                (end(6.0), v(0.084, 1.17)),
                (end(4.0), v(0.084, 1.17)),
                (end(3.0), v(0.069, 1.14)),
                (end(2.0), v(0.043, 1.08)),
                (end(1.0), v(-0.015, 1.04)),
                (end(0.0), v(-0.057, 0.99)),
            ];
            assert_eq!(c.bar(pal, true), Some(active), "{}", pal.dark);
            let bar = if pal.caption_inactive.a() > 0 {
                pal.caption_inactive
            } else {
                pal.caption
            };
            let inactive = vec![
                (0.0, shade(bar, 0.1)),
                (0.06, shade(bar, 0.13)),
                (0.12, shade(bar, 0.05)),
                (0.2, bar),
                (0.55, bar),
                (0.88, shade(bar, 0.05)),
                (0.94, shade(bar, 0.02)),
                (1.0, shade(bar, -0.1)),
            ];
            assert_eq!(c.bar(pal, false), Some(inactive), "{}", pal.dark);
        }
    }

    /// Windows XP's and Mac OS X's presets have a bar of their own so far (the others are as
    /// their code paints them: a flat bar or their era's). Frames and corners (theme API step 7):
    /// XP's blue frame, Windows 7 Basic's pale one, Windows 8's one ring in the bar's colour; each
    /// look's corners as its system rounds them, Windows 8 square.
    #[test]
    fn luna_has_its_bar_frame_and_corners() {
        for (name, look) in PRESETS {
            let c = Chrome::preset(look);
            let luna = look == CaptionLook::Luna;
            // Mac OS X's preset has a bar of its own too.
            let bar = luna || look == CaptionLook::Aqua;
            assert_eq!(!c.bar.stops[0].is_empty(), bar, "{name}");
            assert_eq!(!c.bar.stops[1].is_empty(), bar, "{name}");
            let (width, rings, top, bottom) = match look {
                CaptionLook::Luna => (4.0, 2, 8.0, 0.0),
                CaptionLook::Aero => (4.0, 4, 6.0, 0.0),
                CaptionLook::Metro => (1.0, 1, 0.0, 0.0),
                CaptionLook::System | CaptionLook::Adwaita => (0.0, 0, 8.0, 8.0),
                CaptionLook::Breeze => (0.0, 0, 3.0, 0.0),
                CaptionLook::Aqua => (0.0, 0, 5.0, 0.0),
            };
            assert_eq!(c.frame.width, width, "{name}");
            assert!(c.frame.rings.iter().all(|r| r.len() == rings), "{name}");
            assert_eq!((c.corners.top, c.corners.bottom), (top, bottom), "{name}");
            assert_eq!(c.corners.fallback, Fallback::Square, "{name}");
        }
        let pal = &crate::palette::CLASSIC.light;
        let rings = Chrome::preset(CaptionLook::Luna).rings(pal, true);
        assert_eq!(
            rings,
            [crate::derive::shade(pal.caption, -0.3), pal.caption]
        );
    }

    /// `or(a, b)`: `a`, or `b` where `a` is transparent.
    #[test]
    fn or_takes_the_second_where_the_first_is_transparent() {
        let pal = &crate::palette::CLASSIC.light;
        assert_eq!(pal.caption_button_inactive.a(), 0);
        let c = Colour::parse("or(caption.button.inactive, #102030)").unwrap();
        assert_eq!(c.resolve(pal), Some(Color32::from_rgb(0x10, 0x20, 0x30)));
        let c = Colour::parse("or(caption, #102030)").unwrap();
        assert_eq!(c.resolve(pal), Some(pal.caption));
        assert!(Colour::parse("or(caption)").is_err());
        assert!(Colour::parse("or(none, caption)").is_err());
    }

    /// A theme's bar, frame and corners over its base: read when whole, else named and the
    /// base's kept.
    #[test]
    fn a_theme_sets_its_bar_frame_and_corners() {
        let base = Chrome::preset(CaptionLook::System);
        let v: Value = toml::from_str(
            r##"
            [bar]
            active = [[0.0, "#ffffff"], [1.0, "caption"]]
            inactive = [[0.5, "#ffffff"], [0.2, "caption"]]
            [frame]
            width = 3
            [frame.rings]
            active = ["#000000", "caption"]
            inactive = ["none"]
            [corners]
            top = 6
            fallback = "paint"
            "##,
        )
        .unwrap();
        let mut w = Vec::new();
        let c = Chrome::from_table(&v, base, &mut w);
        let pal = &crate::palette::CLASSIC.light;
        assert_eq!(
            c.bar(pal, true),
            Some(vec![(0.0, Color32::WHITE), (1.0, pal.caption)])
        );
        // Out of order: the base's (none) kept.
        assert_eq!(c.bar(pal, false), None);
        assert_eq!(c.frame.width, 3.0);
        assert_eq!(c.rings(pal, true), [Color32::BLACK, pal.caption]);
        assert!(c.rings(pal, false).is_empty());
        assert_eq!((c.corners.top, c.corners.fallback), (6.0, Fallback::Paint));
        assert_eq!(w.len(), 2, "{w:?}");
        let has = |s: &str| w.iter().any(|w| w.contains(s));
        assert!(
            has("chrome.bar.inactive[1]: 0.2 is not a place from 0.5 to 1"),
            "{w:?}"
        );
        assert!(
            has("chrome.frame.rings.inactive[0]: none is not a colour here"),
            "{w:?}"
        );
        for junk in [
            "[chrome.bar]\nactive = 1",
            "[chrome.bar]\nactive = [[0.5]]",
            "[chrome.bar]\nactiv = []",
            "[chrome.frame]\nrings = [\"#000000\"]",
            "[chrome.corners]\nfallback = \"round\"",
        ] {
            let v: Value = toml::from_str(junk).unwrap();
            let mut w = Vec::new();
            let got = Chrome::from_table(&v["chrome"], base, &mut w);
            assert_eq!(&got, base, "{junk}");
            assert_eq!(w.len(), 1, "{junk}: {w:?}");
        }
    }

    /// Windows 7's strip, state by state, as its code painted it before its colours were data
    /// (#45): the face (Close red, the others the theme's button colour) lighter toward the
    /// gloss under the pointer and darker pressed, faded into the bar while the window isn't the
    /// active one; its edge darker than the bar; the glyph white, faded where the face is; the
    /// glyph's dark outline in every state. A greyed button is checked on the active window: its
    /// colours don't follow the window (`Faces::get`), so it fades into the active bar.
    #[test]
    fn aero_faces_match_the_painted_ones() {
        use crate::derive::{mix, shade};
        use State::*;
        let theme = crate::themefile::builtin("aero", include_str!("../assets/themes/aero.toml"));
        let c = Chrome::preset(CaptionLook::Aero);
        let mut checked = 0;
        for pal in [&theme.light, &theme.dark] {
            for close in [false, true] {
                for active in [true, false] {
                    for state in [Rest, Hover, Pressed, Disabled] {
                        let enabled = state != Disabled;
                        if !enabled && !active {
                            continue;
                        }
                        let bar = if !active && pal.caption_inactive.a() > 0 {
                            pal.caption_inactive
                        } else {
                            pal.caption
                        };
                        let base = if close {
                            pal.caption_close
                        } else {
                            pal.caption_button
                        };
                        let base = match state {
                            Pressed => shade(base, -0.1),
                            Hover => mix(base, pal.gloss, 0.3),
                            _ => base,
                        };
                        let want_face = if enabled && active {
                            base
                        } else {
                            mix(base, bar, 0.55)
                        };
                        let want_glyph = if enabled && active {
                            pal.caption_close_text
                        } else {
                            pal.caption_close_text.gamma_multiply(0.7)
                        };
                        let at = format!("close {close} active {active} {state:?}");
                        let get = |part| c.colour(pal, close, !active, state, part);
                        assert_eq!(get(Part::Face), Some(want_face), "{at}");
                        assert_eq!(get(Part::Glyph), Some(want_glyph), "{at}");
                        assert_eq!(get(Part::Edge), Some(shade(bar, -0.35)), "{at}");
                        assert_eq!(
                            get(Part::Outline),
                            Some(Color32::from_black_alpha(120)),
                            "{at}"
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 28);
    }

    /// The inactive bar a theme leaves transparent is the active one in an expression (as the
    /// role says), not black.
    #[test]
    fn a_transparent_inactive_bar_is_the_active_one() {
        let pal = &crate::palette::CLASSIC.light;
        assert_eq!(pal.caption_inactive.a(), 0);
        let c = Colour::parse("mix(caption.button, caption.inactive, 0.55)").unwrap();
        let want = crate::derive::mix(pal.caption_button, pal.caption, 0.55);
        assert_eq!(c.resolve(pal), Some(want));
    }

    /// Mac OS X's gels, state by state, as their code painted them before their colours were data
    /// (#45): on the active window Close red, Minimize amber and Maximize green, lighter toward
    /// the gloss under the pointer and darker pressed; while the window isn't the active one, the
    /// theme's own inactive face where it has one, else the button colour (graphite) faded into
    /// the bar, Close red again under the pointer; greyed, graphite faded into the bar. The edge is
    /// the face a little darker (the theme's inactive edge where it has one), and the glyph shows
    /// only under the pointer and pressed. Aqua's own palettes and the classic one, light and dark.
    /// A greyed button is checked on the active window, and an inactive window's hover and pressed
    /// only where the theme sets its own inactive colours: without them the hover's tint now comes
    /// after the fade (the old code faded the tinted face), as for Luna (#2997).
    #[test]
    fn aqua_faces_match_the_painted_ones() {
        use crate::derive::{mix, shade};
        use State::*;
        let theme = crate::themefile::builtin("aqua", include_str!("../assets/themes/aqua.toml"));
        let c = Chrome::preset(CaptionLook::Aqua);
        let mut checked = 0;
        for pal in [
            &theme.light,
            &theme.dark,
            &crate::palette::CLASSIC.light,
            &crate::palette::CLASSIC.dark,
        ] {
            // None: Close.
            for own in [None, Some(Own::Minimize), Some(Own::Maximize)] {
                let close = own.is_none();
                for active in [true, false] {
                    for state in [Rest, Hover, Pressed, Disabled] {
                        let enabled = state != Disabled;
                        if !enabled && !active {
                            continue;
                        }
                        let (hover, pressed) = (state == Hover, state == Pressed);
                        let bar = if !active && pal.caption_inactive.a() > 0 {
                            pal.caption_inactive
                        } else {
                            pal.caption
                        };
                        let inactive = enabled && !active;
                        let theirs = if close {
                            pal.caption_close_inactive
                        } else {
                            pal.caption_button_inactive
                        };
                        let theirs = (inactive && theirs.a() > 0).then_some(theirs);
                        if inactive && theirs.is_none() && state != Rest {
                            continue;
                        }
                        let base = if let Some(theirs) = theirs {
                            theirs
                        } else if enabled && active {
                            match own {
                                Some(Own::Minimize) => Color32::from_rgb(0xf0, 0xa8, 0x30),
                                Some(Own::Maximize) => Color32::from_rgb(0x74, 0xc0, 0x48),
                                _ => pal.caption_close,
                            }
                        } else if close && (hover || pressed) {
                            pal.caption_close
                        } else {
                            pal.caption_button
                        };
                        let base = if pressed {
                            shade(base, -0.1)
                        } else if hover {
                            mix(base, pal.gloss, 0.3)
                        } else {
                            base
                        };
                        let want_face = if (enabled && active) || theirs.is_some() {
                            base
                        } else {
                            mix(base, bar, 0.55)
                        };
                        let want_edge = if !active && pal.caption_edge_inactive.a() > 0 {
                            pal.caption_edge_inactive
                        } else {
                            shade(want_face, -0.2)
                        };
                        let want_glyph = (hover || pressed).then_some(pal.caption_text);
                        let at = format!("{} {own:?} active {active} {state:?}", pal.dark);
                        let get = |part| c.colour_of(pal, own, close, !active, state, part);
                        assert_eq!(get(Part::Face), Some(want_face), "{at}");
                        assert_eq!(get(Part::Edge), Some(want_edge), "{at}");
                        assert_eq!(get(Part::Glyph), want_glyph, "{at}");
                        checked += 1;
                    }
                }
            }
        }
        // Four palettes, three buttons: four states on the active window, rest on an inactive
        // one (none of the four sets its own inactive colours).
        assert_eq!(checked, 4 * 3 * 5);
    }

    /// Mac OS X's Hide button (MDM's own), as its code painted it: no face at rest, the bar's
    /// hover and pressed tints under the pointer; its glyph the title's colour on the active
    /// window, the inactive title's while the window isn't the active one or the button is greyed.
    #[test]
    fn aqua_tray_matches_the_painted_one() {
        use State::*;
        let theme = crate::themefile::builtin("aqua", include_str!("../assets/themes/aqua.toml"));
        let c = Chrome::preset(CaptionLook::Aqua);
        for pal in [
            &theme.light,
            &theme.dark,
            &crate::palette::CLASSIC.light,
            &crate::palette::CLASSIC.dark,
        ] {
            for active in [true, false] {
                for state in [Rest, Hover, Pressed, Disabled] {
                    let want_face = match state {
                        Hover => Some(pal.caption_hot),
                        Pressed => Some(pal.caption_pressed),
                        _ => None,
                    };
                    let want_glyph = if state != Disabled && active {
                        pal.caption_text
                    } else {
                        pal.caption_text_inactive
                    };
                    let at = format!("{} active {active} {state:?}", pal.dark);
                    let get = |part| c.colour_of(pal, Some(Own::Tray), false, !active, state, part);
                    assert_eq!(get(Part::Face), want_face, "{at}");
                    assert_eq!(get(Part::Glyph), Some(want_glyph), "{at}");
                }
            }
        }
    }

    /// Mac OS X's bar, as its code shaded it: a light grey at its top edge (the bar's colour
    /// toward the gloss) falling evenly to the bar's colour; while the window isn't the active
    /// one, from the inactive colour, or the active one where a theme leaves it transparent.
    #[test]
    fn aqua_bar_is_its_painted_shading() {
        use crate::derive::mix;
        let theme = crate::themefile::builtin("aqua", include_str!("../assets/themes/aqua.toml"));
        let c = Chrome::preset(CaptionLook::Aqua);
        for pal in [
            &theme.light,
            &theme.dark,
            &crate::palette::CLASSIC.light,
            &crate::palette::CLASSIC.dark,
        ] {
            for active in [true, false] {
                let bar = if !active && pal.caption_inactive.a() > 0 {
                    pal.caption_inactive
                } else {
                    pal.caption
                };
                let want = vec![(0.0, mix(bar, pal.gloss, 0.6)), (1.0, bar)];
                assert_eq!(c.bar(pal, active), Some(want), "{} {active}", pal.dark);
            }
        }
    }

    /// Only Mac OS X's preset has buttons with tables of their own so far (its bar:
    /// `luna_has_its_bar_frame_and_corners`): the others are as their code paints them.
    #[test]
    fn only_aqua_has_buttons_of_their_own() {
        for (name, look) in PRESETS {
            let c = Chrome::preset(look);
            let aqua = look == CaptionLook::Aqua;
            let mut own = c.buttons.faces.own.iter().flatten();
            assert_eq!(own.any(|f| *f != Face::default()), aqua, "{name}");
            if aqua {
                // Each of the three has its own.
                assert!(
                    c.buttons
                        .faces
                        .own
                        .iter()
                        .all(|t| t.iter().any(|f| f.face.is_some()))
                );
            }
        }
    }

    /// One button's glyph size is read over every button's; the others keep every button's,
    /// Hide included (it has no key of its own). Aqua's Maximize has its own.
    #[test]
    fn a_theme_sets_a_button_s_own_glyph_size() {
        let base = Chrome::preset(CaptionLook::System);
        let v: Value = toml::from_str(
            r##"
            [buttons]
            glyph-size = 0.7
            maximize-glyph-size = 0.5
            close-glyph-size = 3
            "##,
        )
        .unwrap();
        let mut w = Vec::new();
        let c = Chrome::from_table(&v, base, &mut w);
        // Too large: named, and nothing taken.
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("close-glyph-size"), "{w:?}");
        let b = &c.buttons;
        assert_eq!(b.glyph_size_of(false, Some(Own::Maximize)), 0.5);
        assert_eq!(b.glyph_size_of(false, Some(Own::Minimize)), 0.7);
        assert_eq!(b.glyph_size_of(true, None), 0.7);
        assert_eq!(b.glyph_size_of(false, Some(Own::Tray)), 0.7);
        let aqua = &Chrome::preset(CaptionLook::Aqua).buttons;
        assert_eq!(aqua.glyph_size_of(true, None), 0.6);
        assert_eq!(aqua.glyph_size_of(false, Some(Own::Minimize)), 0.6);
        assert_eq!(aqua.glyph_size_of(false, Some(Own::Maximize)), 0.48);
    }

    /// A theme's own colours for one button (`minimize.<state>`, `tray.inactive.<state>`, ...):
    /// read over every button's, each part it leaves out from every button's; a state that isn't
    /// one is named and nothing taken from it.
    #[test]
    fn a_theme_sets_a_button_s_own_colours() {
        use State::*;
        let base = Chrome::preset(CaptionLook::System);
        let v: Value = toml::from_str(
            r##"
            [buttons.minimize.hover]
            face = "#00ff00"
            [buttons.minimize.inactive.rest]
            glyph = "#0000ff"
            [buttons.tray.rest]
            face = "#ff0000"
            [buttons.maximize.hovr]
            face = "#000000"
            "##,
        )
        .unwrap();
        let mut w = Vec::new();
        let c = Chrome::from_table(&v, base, &mut w);
        let pal = &crate::palette::CLASSIC.light;
        let rgb = Color32::from_rgb;
        let min = Some(Own::Minimize);
        let every = |inactive, state, part| c.colour(pal, false, inactive, state, part);
        assert_eq!(
            c.colour_of(pal, min, false, false, Hover, Part::Face),
            Some(rgb(0, 255, 0))
        );
        // What it leaves out: every button's.
        assert_eq!(
            c.colour_of(pal, min, false, false, Hover, Part::Glyph),
            every(false, Hover, Part::Glyph)
        );
        assert_eq!(
            c.colour_of(pal, min, false, false, Rest, Part::Face),
            every(false, Rest, Part::Face)
        );
        assert_eq!(
            c.colour_of(pal, min, false, true, Rest, Part::Glyph),
            Some(rgb(0, 0, 255))
        );
        assert_eq!(
            c.colour_of(pal, min, false, false, Rest, Part::Glyph),
            every(false, Rest, Part::Glyph)
        );
        // Greyed: its own `disabled` only, then every button's.
        assert_eq!(
            c.colour_of(pal, min, false, true, Disabled, Part::Glyph),
            every(true, Disabled, Part::Glyph)
        );
        assert_eq!(
            c.colour_of(pal, Some(Own::Tray), false, false, Rest, Part::Face),
            Some(rgb(255, 0, 0))
        );
        // Maximize's misspelt state: named, nothing taken.
        assert_eq!(
            c.colour_of(pal, Some(Own::Maximize), false, false, Hover, Part::Face),
            every(false, Hover, Part::Face)
        );
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(
            w[0].contains("chrome.buttons.maximize.hovr: not a state"),
            "{w:?}"
        );
        // Without its own tables, a button is every button's, and Close is Close's.
        assert_eq!(
            base.colour_of(pal, None, true, false, Hover, Part::Face),
            base.colour(pal, true, false, Hover, Part::Face)
        );
    }

    /// #2729, step 5: GNOME's and KDE's round buttons, state by state, as their code painted
    /// them: GNOME's tinted at rest (none while greyed), KDE's shown only under the pointer with
    /// the glyph in the bar's colour; Close's colours under the pointer and pressed, the inactive
    /// and greyed glyphs. Each look's own theme and the classic one, light and dark.
    #[test]
    fn round_faces_match_the_painted_ones() {
        use State::*;
        let themes = crate::palette::builtins();
        for look in [CaptionLook::Adwaita, CaptionLook::Breeze] {
            let own = themes
                .iter()
                .find(|t| t.controls.caption == look)
                .expect("a built-in theme of the look");
            let c = Chrome::preset(look);
            let invert = look == CaptionLook::Breeze;
            for pal in [
                &own.light,
                &own.dark,
                &crate::palette::CLASSIC.light,
                &crate::palette::CLASSIC.dark,
            ] {
                for close in [false, true] {
                    for active in [true, false] {
                        for state in [Rest, Hover, Pressed, Disabled] {
                            let enabled = state != Disabled;
                            let (hover, pressed) = (state == Hover, state == Pressed);
                            let want_face = match (pressed, hover, close) {
                                (true, _, true) => Some(pal.caption_close.gamma_multiply(0.9)),
                                (false, true, true) => Some(pal.caption_close),
                                (true, _, false) => Some(pal.caption_pressed),
                                (false, true, false) => Some(pal.caption_hot),
                                _ if !invert && enabled => Some(pal.caption_button),
                                _ => None,
                            };
                            let want_glyph = if invert && (hover || pressed) {
                                pal.caption
                            } else if close && pressed {
                                pal.caption_close_text.gamma_multiply(0.7)
                            } else if close && hover {
                                pal.caption_close_text
                            } else if !enabled || !active {
                                pal.caption_text_inactive
                            } else {
                                pal.caption_text
                            };
                            let at = format!("{look:?} close {close} active {active} {state:?}");
                            let face = c.colour(pal, close, !active, state, Part::Face);
                            let glyph = c.colour(pal, close, !active, state, Part::Glyph);
                            assert_eq!(face, want_face, "{at}");
                            assert_eq!(glyph, Some(want_glyph), "{at}");
                        }
                    }
                }
            }
        }
    }
}
