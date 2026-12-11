//! The theme API's translation layer, its platform half (docs/themes.md): what a window's system
//! can do with a drawn look's frame ([`Capabilities`]), and what MDM asks it to do
//! ([`FrameApply`]), worked out here the same way for every system from the theme's chrome
//! (`crate::chromespec`). The platforms carry it out: `win32.rs` on Windows, `unix.rs` on Linux
//! and macOS (CLAUDE.md rule 3); this module makes no system call.
//!
//! | System | csd | draws_frame | shape | shadow |
//! |---|---|---|---|---|
//! | Windows 11 | yes | yes (1 px over the client) | Preference | System |
//! | Windows 10, Windows 7 Aero | yes | yes | None (square) | System |
//! | Windows 7 Basic and Classic (no composition) | yes | no | Region | None |
//! | Linux, with a compositor | yes | no | Alpha | Painted, else None |
//! | Linux, without one | yes | no | None (the corners' fallback) | None |
//! | macOS | yes | no | Alpha | System |
//!
//! The app asks [`capabilities`] for each window it draws a title bar in, hands them to the
//! painter (`winui::caption`), and gives the platform the [`FrameApply`] made from them and the
//! theme ([`FrameApply::new`]) with [`apply`], every frame: the platform acts only when it
//! changed.

// Each system wires its half in its own step of the theme API (7 Windows, 8 Linux, 9 macOS);
// until all three are in, a part one system doesn't read yet is not a fault.
#![allow(dead_code)]

use egui::Color32;

use crate::chromespec::{Chrome, Fallback};
use crate::palette::Palette;

/// How the system shapes a window's corners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Not at all: square corners, or the theme's `corners.fallback` (painted by MDM in the
    /// frame's outer ring).
    None,
    /// A window region (GDI's `SetWindowRgn`): each pixel in or out, cut along the corners'
    /// curve (Windows 7 without composition).
    Region,
    /// The system rounds the window itself, and only takes a preference (Windows 11's
    /// `DWMWA_WINDOW_CORNER_PREFERENCE`): not rounded, rounded small, or rounded.
    Preference,
    /// A transparent window: MDM paints the corners, their outside left transparent (a Linux
    /// compositor, macOS).
    Alpha,
}

/// Who gives the window its shadow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shadow {
    /// The system (DWM, AppKit).
    System,
    /// MDM, in a margin round the window that takes no input (a Linux compositor).
    Painted,
    /// Nobody.
    None,
}

/// What a window's system can do with a drawn look's frame (docs/themes.md, "Capabilities").
/// Per window: it changes with composition (Windows 7) or the window manager (Linux).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// A drawn look may replace the system's decorations (else the system's title bar stays,
    /// whatever the theme).
    pub csd: bool,
    /// The system frames the window (DWM's border, shadow and rounding); false where the frame
    /// is MDM's: client-side decorations, Windows 7 without composition.
    pub draws_frame: bool,
    /// The edges (left, top, right, bottom) the system's one-pixel border lies over, inside the
    /// client (Windows 11's).
    pub border_over_client: [bool; 4],
    pub shape: Shape,
    pub shadow: Shadow,
    /// The system sizes the window at its edges itself (Windows' frame, AppKit's titled
    /// window); false where MDM's frame asks for it (client-side decorations: winit's
    /// `drag_resize_window`).
    pub system_resizes: bool,
    /// What a double-click on the bar does.
    pub double_click: DoubleClick,
}

/// What a double-click on a drawn title bar does, as the system's own title bars do it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoubleClick {
    Maximize,
    Minimize,
    Nothing,
}

impl Capabilities {
    /// A system that keeps its own decorations: nothing of MDM's frame (Linux and macOS until
    /// their platform halves, Android, which has no window frame).
    pub const NATIVE: Capabilities = Capabilities {
        csd: false,
        draws_frame: true,
        border_over_client: [false; 4],
        shape: Shape::None,
        shadow: Shadow::System,
        system_resizes: true,
        double_click: DoubleClick::Maximize,
    };
}

/// A window, for its platform: its native handle where it has one (Windows' HWND, X11's window
/// id; 0 when not known yet) and its egui context (viewport commands: decorations, moving,
/// resizing).
#[derive(Clone, Copy)]
pub struct Window<'a> {
    pub handle: isize,
    pub ctx: &'a egui::Context,
}

/// The painted shadow's margin in points, where MDM paints the shadow (it takes no input).
pub const SHADOW_MARGIN: f32 = 12.0;

/// What MDM asks the platform to do with a window's frame, in that window's pixels: made from
/// the theme's chrome and the window's [`Capabilities`] by [`FrameApply::new`], the same on
/// every system.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameApply {
    /// MDM draws the title bar (a drawn look): the system's decorations off. False: back on.
    pub drawn: bool,
    /// The user sizes the window (the main window, Link grabber); else a dialog of a fixed size.
    pub resizable: bool,
    /// The frame MDM gives the window round its client where the system doesn't
    /// (`draws_frame` false), in pixels: left, top, right, bottom. A resizable window has the
    /// theme's `frame.width` (at least one pixel) on its sides and bottom, and only its outer
    /// ring above the title bar, which reaches the window's top as on Windows 10 and 11; a
    /// dialog one pixel all round. All zero where the system frames the window.
    pub widths: [u16; 4],
    /// The frame's rings from the outside in, one pixel each, the last one filling the rest of
    /// the width: on the active window, and while it isn't the active one. Opaque (each laid
    /// over the bar's colour), never empty while `drawn`.
    pub rings: [Vec<Color32>; 2],
    /// The corners' radii (top, bottom) in points, where the system shapes them (`shape` not
    /// None); zero where it can't (the theme's fallback is then painted by MDM, or square).
    pub corners: [f32; 2],
    /// The window's pixels per point (its scale).
    pub ppp: f32,
    /// The painted shadow's margin in pixels, outside the frame (`Shadow::Painted` only).
    pub shadow_margin: u16,
}

impl FrameApply {
    /// The frame of a window with `chrome` (the theme's), its colours from `pal`, on a system
    /// with `caps`, at `ppp` pixels per point. `drawn`: the theme draws its title bar (not the
    /// System look); `resizable`: see [`FrameApply::resizable`].
    pub fn new(
        chrome: &Chrome,
        pal: &Palette,
        caps: &Capabilities,
        ppp: f32,
        drawn: bool,
        resizable: bool,
    ) -> FrameApply {
        let drawn = drawn && caps.csd;
        let ppp = ppp.max(0.1);
        let widths = if !drawn || caps.draws_frame {
            [0; 4]
        } else if resizable {
            let w = (chrome.frame.width * ppp).round().clamp(1.0, 64.0) as u16;
            [w, 1, w, w]
        } else {
            [1; 4]
        };
        let rings = [true, false].map(|active| rings(chrome, pal, active));
        let corners = match caps.shape {
            _ if !drawn => [0.0; 2],
            Shape::None => [0.0; 2],
            Shape::Region | Shape::Preference | Shape::Alpha => {
                [chrome.corners.top, chrome.corners.bottom]
            }
        };
        let shadow_margin = if drawn && caps.shadow == Shadow::Painted {
            (SHADOW_MARGIN * ppp).round() as u16
        } else {
            0
        };
        FrameApply {
            drawn,
            resizable,
            widths,
            rings,
            corners,
            ppp,
            shadow_margin,
        }
    }

    /// The corners' radii (top, bottom) in whole pixels.
    pub fn corners_px(&self) -> [u16; 2] {
        self.corners
            .map(|r| (r * self.ppp).round().clamp(0.0, 255.0) as u16)
    }

    /// The same frame on a maximized or full-screen window: no frame, corners or painted
    /// shadow (the window fills the screen's work area).
    pub fn maximized(self) -> FrameApply {
        FrameApply {
            widths: [0; 4],
            corners: [0.0; 2],
            shadow_margin: 0,
            ..self
        }
    }

    /// The frame's pixels in a window `w` × `h` pixels big, as boxes (left, top, right, bottom;
    /// right and bottom excluded) each filled with its colour, in order: the whole frame in the
    /// last ring, then each one-pixel ring outside it, outermost first, along the edges wide
    /// enough to hold it. Every system paints its frame from these (GDI on Windows 7 without
    /// composition, a canvas under client-side decorations), so they all draw the same pixels.
    pub fn strips(&self, w: i32, h: i32, active: bool) -> Vec<([i32; 4], Color32)> {
        let [l, t, r, b] = self.widths.map(i32::from);
        let rings = self.rings(active);
        let Some(last) = rings.last() else {
            return Vec::new();
        };
        if w <= 0 || h <= 0 || l + t + r + b == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut put = |bx: [i32; 4], c: Color32| {
            if bx[2] > bx[0] && bx[3] > bx[1] {
                out.push((bx, c));
            }
        };
        put([0, 0, w, t], *last);
        put([0, h - b, w, h], *last);
        put([0, t, l, h - b], *last);
        put([w - r, t, w, h - b], *last);
        for (k, c) in rings.iter().enumerate().take(rings.len() - 1) {
            let k = k as i32;
            let (x0, y0) = (k.min(l), k.min(t));
            let (x1, y1) = (w - k.min(r), h - k.min(b));
            if k < t {
                put([x0, y0, x1, y0 + 1], *c);
            }
            if k < b {
                put([x0, y1 - 1, x1, y1], *c);
            }
            if k < l {
                put([x0, y0, x0 + 1, y1], *c);
            }
            if k < r {
                put([x1 - 1, y0, x1, y1], *c);
            }
        }
        out
    }

    /// The rings on the active window or an inactive one.
    pub fn rings(&self, active: bool) -> &[Color32] {
        &self.rings[usize::from(!active)]
    }
}

/// The theme's frame rings on the active window or an inactive one, each laid over the bar's
/// colour so it is opaque; a theme without rings gets one, its bar's colour a shade darker (never
/// the system's window frame colour, black in Windows' Classic theme).
fn rings(chrome: &Chrome, pal: &Palette, active: bool) -> Vec<Color32> {
    let bar = if !active && pal.caption_inactive.a() > 0 {
        pal.caption_inactive
    } else {
        pal.caption
    };
    let bar = Color32::from_rgb(bar.r(), bar.g(), bar.b());
    let rings: Vec<Color32> = chrome
        .rings(pal, active)
        .into_iter()
        .map(|c| crate::pixels::over(bar, c))
        .collect();
    if rings.is_empty() {
        vec![crate::derive::shade(bar, -0.25)]
    } else {
        rings
    }
}

/// Whether the bar paints the window's top corners itself: only where the system can't shape
/// them and the theme's fallback says `paint` (their outside in the frame's outer ring).
/// Elsewhere the window's outline is cut (a region, or a transparent window's outline clipped
/// round its frame and bar alike), the system rounds it (a preference), or it stays square.
pub fn bar_paints_corners(caps: &Capabilities, chrome: &Chrome) -> bool {
    chrome.corners.top > 0.0
        && match caps.shape {
            Shape::None => chrome.corners.fallback == Fallback::Paint,
            Shape::Region | Shape::Preference | Shape::Alpha => false,
        }
}

/// What `window`'s system can do with a drawn look's frame.
#[cfg(windows)]
pub fn capabilities(window: Window) -> Capabilities {
    crate::win32::frame_capabilities(window)
}

/// Give `window` the frame `f` asks for (cheap when nothing changed: call it every frame).
#[cfg(windows)]
pub fn apply(window: Window, f: &FrameApply) {
    crate::win32::frame_apply(window, f);
}

/// What `window`'s system can do with a drawn look's frame.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn capabilities(window: Window) -> Capabilities {
    crate::unix::frame_capabilities(window)
}

/// Give `window` the frame `f` asks for (cheap when nothing changed: call it every frame).
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn apply(window: Window, f: &FrameApply) {
    crate::unix::frame_apply(window, f);
}

/// Android's windows have no frame: the system's always.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn capabilities(_window: Window) -> Capabilities {
    Capabilities::NATIVE
}

/// Android's windows have no frame: nothing to apply.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn apply(_window: Window, _f: &FrameApply) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::CaptionLook;

    fn caps(draws_frame: bool, shape: Shape, shadow: Shadow) -> Capabilities {
        Capabilities {
            csd: true,
            draws_frame,
            border_over_client: [false; 4],
            shape,
            shadow,
            system_resizes: true,
            double_click: DoubleClick::Maximize,
        }
    }

    /// Where the system frames the window MDM's frame has no width; where it doesn't, the
    /// theme's on the sides and bottom (at least a pixel), one pixel above the bar, a dialog a
    /// pixel all round.
    #[test]
    fn the_frame_is_mdms_only_where_the_system_draws_none() {
        let pal = &crate::palette::CLASSIC.light;
        let luna = Chrome::preset(CaptionLook::Luna);
        let dwm = caps(true, Shape::Preference, Shadow::System);
        let plain = caps(false, Shape::Region, Shadow::None);
        assert_eq!(
            FrameApply::new(luna, pal, &dwm, 1.0, true, true).widths,
            [0; 4]
        );
        assert_eq!(
            FrameApply::new(luna, pal, &plain, 1.0, true, true).widths,
            [4, 1, 4, 4]
        );
        assert_eq!(
            FrameApply::new(luna, pal, &plain, 1.25, true, true).widths,
            [5, 1, 5, 5]
        );
        assert_eq!(
            FrameApply::new(luna, pal, &plain, 1.0, true, false).widths,
            [1; 4]
        );
        // The System look: the system's frame.
        let f = FrameApply::new(luna, pal, &plain, 1.0, false, true);
        assert_eq!((f.drawn, f.widths, f.corners), (false, [0; 4], [0.0; 2]));
        // A system that keeps its decorations.
        let f = FrameApply::new(luna, pal, &Capabilities::NATIVE, 1.0, true, true);
        assert!(!f.drawn);
    }

    /// Every ring is opaque, and a theme without rings gets its bar's colour a shade darker,
    /// never black from the system's frame colour.
    #[test]
    fn rings_are_opaque_and_never_missing() {
        for (name, look) in crate::chromespec::PRESETS {
            for pal in [
                &crate::palette::CLASSIC.light,
                &crate::palette::CLASSIC.dark,
            ] {
                let plain = caps(false, Shape::Region, Shadow::None);
                let f = FrameApply::new(Chrome::preset(look), pal, &plain, 1.0, true, true);
                for active in [true, false] {
                    assert!(!f.rings(active).is_empty(), "{name}");
                    assert!(f.rings(active).iter().all(|c| c.a() == 255), "{name}");
                }
            }
        }
    }

    /// Corners go to the system only where it shapes them (a transparent window's outline is
    /// cut by MDM round the frame and bar alike); the bar paints them only where they can't be
    /// shaped and the theme says `paint`.
    #[test]
    fn corners_go_where_the_system_can_shape_them() {
        let pal = &crate::palette::CLASSIC.light;
        let luna = Chrome::preset(CaptionLook::Luna);
        for (shape, sent, painted) in [
            (Shape::Preference, true, false),
            (Shape::Region, true, false),
            (Shape::Alpha, true, false),
            (Shape::None, false, false),
        ] {
            let c = caps(false, shape, Shadow::None);
            let f = FrameApply::new(luna, pal, &c, 1.25, true, true);
            assert_eq!(f.corners[0] > 0.0, sent, "{shape:?}");
            assert_eq!(bar_paints_corners(&c, luna), painted, "{shape:?}");
        }
        let f = FrameApply::new(
            luna,
            pal,
            &caps(false, Shape::Region, Shadow::None),
            1.25,
            true,
            true,
        );
        assert_eq!(f.corners_px(), [10, 0]);
        let mut paint = luna.clone();
        paint.corners.fallback = Fallback::Paint;
        assert!(bar_paints_corners(
            &caps(false, Shape::None, Shadow::None),
            &paint
        ));
    }

    /// The strips fill exactly the frame, each pixel in its ring: Windows XP's frame (4 px: a
    /// dark line, then the bar's blue) on a window 20 × 12 px, every pixel checked.
    #[test]
    fn strips_paint_each_ring_where_it_lies() {
        let (o, i) = (Color32::from_rgb(1, 2, 3), Color32::from_rgb(40, 50, 60));
        let f = FrameApply {
            drawn: true,
            resizable: true,
            widths: [4, 1, 4, 4],
            rings: [vec![o, i], vec![o]],
            corners: [0.0; 2],
            ppp: 1.0,
            shadow_margin: 0,
        };
        let (w, h) = (20, 12);
        let mut px = vec![None; (w * h) as usize];
        for ([x0, y0, x1, y1], c) in f.strips(w, h, true) {
            for y in y0..y1 {
                for x in x0..x1 {
                    px[(y * w + x) as usize] = Some(c);
                }
            }
        }
        for y in 0..h {
            for x in 0..w {
                let edge = x.min(w - 1 - x).min(y.min(h - 1 - y));
                let in_frame = x < 4 || x >= w - 4 || y < 1 || y >= h - 4;
                let want = match (in_frame, edge) {
                    (false, _) => None,
                    (true, 0) => Some(o),
                    (true, _) => Some(i),
                };
                assert_eq!(px[(y * w + x) as usize], want, "({x}, {y})");
            }
        }
        // One ring alone fills the frame; no frame, no strips.
        assert!(f.strips(w, h, false).iter().all(|(_, c)| *c == o));
        let none = f.clone().maximized();
        assert!(none.strips(w, h, true).is_empty());
        assert_eq!((none.corners, none.shadow_margin), ([0.0; 2], 0));
    }

    /// The painted shadow's margin only where MDM paints the shadow.
    #[test]
    fn the_shadow_margin_is_only_for_a_painted_shadow() {
        let pal = &crate::palette::CLASSIC.light;
        let luna = Chrome::preset(CaptionLook::Luna);
        for (shadow, margin) in [
            (Shadow::Painted, 15),
            (Shadow::System, 0),
            (Shadow::None, 0),
        ] {
            let c = caps(false, Shape::Alpha, shadow);
            let f = FrameApply::new(luna, pal, &c, 1.25, true, true);
            assert_eq!(f.shadow_margin, margin, "{shadow:?}");
        }
    }
}
