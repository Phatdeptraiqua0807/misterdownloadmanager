# Themes

[← Back to docs index](README.md)

A theme changes how MDM looks and keeps everything where it was: the same windows, menus and
buttons in the same places, drawn in other colours, shapes and icons. Each theme has a light and
a dark side.

## Pick one

Open **View → Theme** and click a theme: the whole window changes at once, nothing to restart.
**View → Dark Mode support** and **View → Always dark** then choose its light or dark side, as
for the classic look ([Dark mode](getting-started.md#dark-mode)).

The built-in themes are **Classic** (MDM's own look, the default), **Native** (your system's
accent colour and contrast), **High contrast**, and the style themes **Metro**, **Adwaita**,
**Breeze**, **Luna**, **Aero**, **Aqua** and **Emerald**, each with its own control shapes and
icons, and on Windows its own title bar. [Getting started](getting-started.md#themes) describes
each one; the website's [Themes page](https://misterdownloadmanager.com/themes.html) shows them
all, light and dark.

## Where theme files go

Theme files you make or download go in MDM's themes folder. **View → Theme → Open themes folder**
opens it (and makes it the first time). It is in MDM's data folder:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\misterdownloadmanager\themes` |
| Linux | `~/.local/share/misterdownloadmanager/themes` |
| macOS | `~/Library/Application Support/misterdownloadmanager/themes` |
| [Portable copy](portable.md) | `data\themes` beside the program |

Within two seconds a new file shows in **View → Theme**, under the built-in themes, by the `name`
it gives itself. After you edit a file, pick it again in **View → Theme** to see the change.

A theme can be one file (`harbour.toml`) or a folder of its own (`harbour/theme.toml`) when it
brings icons.

**View → Theme → Add a theme file…** does it for you: pick a file anywhere, and MDM copies it into
the themes folder and uses it at once. A file that isn't a theme stays out, and MDM says why.

## Base16 and pywal colour schemes

Colour schemes made for other programs are themes too, with nothing to convert:

- **A Base16 scheme**, the `.yaml` file the
  [Base16 and Base24 schemes](https://github.com/tinted-theming/schemes) come in: both the
  classic layout (`scheme:` and `base00` to `base0F` at the top) and the newer one (`name:` and a
  `palette:` block). A Base24 scheme reads as its first 16 colours.
- **pywal's `colors.json`**, or any program's file in pywal's shape (wallust's pywal template).

Add it with **View → Theme → Add a theme file…**, or put it in the themes folder yourself. It
shows in **View → Theme** under the scheme's name (`name:` or `scheme:`; pywal's is named after
the wallpaper).

**pywal itself:** once `wal` has run, **View → Theme** lists **pywal**, read straight from where
pywal writes its colours: `~/.cache/wal/colors.json` (on Windows
`%USERPROFILE%\.cache\wal\colors.json`, where winwal and pywal write it; `$PYWAL_CACHE_DIR` or
`$XDG_CACHE_HOME/wal` when you set them). Pick it and MDM follows your wallpaper: each time `wal`
writes new colours, MDM takes them within two seconds. It looks only at the file's date and size,
every two seconds, and only while pywal is the theme. A copy added with **Add a theme file…**
keeps the colours it had.

A scheme changes colours only, on the classic look: every window, button and menu stays where it
was. A dark scheme makes MDM dark and a light one light, whatever **View → Always dark** says. The
scheme's colours go where they mean the same:

| MDM | Base16 | pywal |
|---|---|---|
| The download list, text boxes and menus | `base00` (the background) | `special.background` |
| Windows, dialogs, the toolbar, the menu bar and column headers | `base01` (the lighter background) | the background a step toward the foreground |
| Text | `base05` (the foreground) | `special.foreground` |
| Secondary text (sizes, notes) | `base04` | `color8` |
| Focus, default buttons, check boxes, links, the selection and the progress bar | `base0D` (blue) | `color4` |
| Errors | `base08` (red) | `color1` |
| Warnings | `base0A` (yellow) | `color3` |
| Success, the meters and a torrent's pieces | `base0B` (green) | `color2` |

Borders and the hover and pressed shades are mixed from these, as for a theme file's `[seeds]`.
Text stays readable: text and secondary text at 4.5:1 or more against every background they sit
on (WCAG AA), the accent at 3:1. A scheme short of that has those colours moved a little darker
(lighter on a dark scheme) until they pass; MDM's log says which.

To change more than colours, make a theme file that inherits the scheme by its file name and adds
what you like:

```toml
name = "Gruvbox, my way"
inherits = "gruvbox-dark-medium"   # gruvbox-dark-medium.yaml, beside it
icons = "accent"

[sizes]
radius = 6
```

`inherits = "pywal"` works the same way, and follows `wal` too.

## The file

A theme is one small text file in [TOML](https://toml.io/) (or JSON, `.json`; or a
[colour scheme](#base16-and-pywal-colour-schemes), `.yaml`). It names only what it changes;
everything else comes from the theme it `inherits`:

```toml
name = "Harbour"
inherits = "classic"
icons = "color"

[seeds.light]
background = "#eef3f6"
surface = "#ffffff"
text = "#11202b"
accent = "#0f6c8c"

[seeds.dark]
background = "#14212a"
surface = "#0e171d"
text = "#e8f0f4"
accent = "#5cc3e6"

[sizes]
radius = 6

[controls]
focus = "ring"
```

- **`name`** — what **View → Theme** lists; the file's name when there is none.
- **`inherits`** — the theme yours starts from: `classic` (the default when it's left out), a
  built-in theme's id (`metro`, `adwaita`, `breeze`, `luna`, `aero`, `aqua`, `high-contrast`), or
  another theme file in the same folder, by its file name without `.toml`. A file that inherits
  another can be inherited in turn; a theme can't inherit itself.
- **`[seeds]`** — a handful of colours (`background`, `surface`, `header`, `text`, `accent`,
  `selection`, `error`, `warning`, `success`) that MDM spreads over every control.
  `[seeds.light]` and `[seeds.dark]` give each side its own.
- **`[colors]`** — single colour roles (such as `window`, `accent` or `"segments.done"`) on both
  sides; **`[light]`** and **`[dark]`** on one side only. A colour is `#rrggbb`, or `#rrggbbaa`
  with transparency. The roles a file sets win over its seeds.
- **`[sizes]`** — corner radii, border widths, font sizes and row heights, in pixels.
- **`[controls]`** — the shape of text boxes, check boxes, buttons, progress bars, scroll bars,
  column headers, the focus mark and the title bar, and the menus' font.
- **`[chrome]`** — the title bar MDM draws: its buttons' sizes, places and colours, the title's
  place ([below](#the-title-bar)).
- **`icons`** — `color`, `mono` (one colour) or `accent`.
- **`contrast = "high"`** — strengthens every edge and text colour on top of the rest.

Every colour role, size and control style, with what it sets, is listed on the website's
[Themes page](https://misterdownloadmanager.com/themes.html#make-your-own) (read from MDM's own
code, so it never drifts). The built-in themes are written the same way:
[read them on GitHub](https://github.com/anefzaoui/misterdownloadmanager/tree/main/crates/app/assets/themes).

A key MDM doesn't know, or a value it can't read, is skipped and written to MDM's log (the `logs`
folder beside the themes folder), so a file made for a newer MDM still loads. A file that isn't
valid TOML or JSON doesn't load, and the log says why. A file named like a built-in theme
(`metro.toml`) is passed over: give yours a name of its own.

### The title bar

A theme whose `[controls]` names a drawn title bar (`caption = "metro"`, `"luna"`, …) can change
it in `[chrome]`. It starts from a preset: the one its `caption` names, or `base`
(`windows11`, `metro`, `adwaita`, `breeze`, `luna`, `aero`, `aqua`). The presets are written the
same way: [read them on GitHub](https://github.com/anefzaoui/misterdownloadmanager/tree/main/crates/app/assets/chrome).

```toml
[chrome]
base = "windows11"

[chrome.caption]
align = "centre"              # start | centre; icon = true | false; bold = true | false

[chrome.buttons]
width = 46                    # each button's place, Close's (close-width), the room after them (end)

[chrome.buttons.close.rest]   # Close at rest on the active window
face = "mix(caption.close, #ffffff, 0.2)"
glyph = "#ffffff"

[chrome.buttons.close.inactive.rest]   # …and while the window isn't the active one
face = "none"
```

- **`[chrome.caption]`** — `align`, `icon`, `bold`.
- **`[chrome.buttons]`** — `place` (`full`, `hung` from the bar's top, `centred`), `shape`, `width`,
  `close-width`, `end`, `face-width` and `face-height` (0: the place's), `glyph-width`; in points.
  `glyph-size`: the glyph's size, a share of its 16 points (read by the `aqua` gels so far);
  `close-glyph-size`, `minimize-glyph-size` and `maximize-glyph-size` set one button's own.
- **Each state's colours** — `[chrome.buttons.<state>]` with `face` and `glyph` (and, for the
  `aero` strip, the `luna` tiles and the `aqua` gels, `edge`, the face's one-pixel edge; for the
  `aero` strip, `outline`, round the glyph), where the state is
  `rest`, `hover`, `pressed` or `disabled`; `inactive.<state>` while the window isn't the active
  one; `close.<state>` and `close.inactive.<state>` for Close alone. A colour left out comes from
  the next of these (Close's own first), then from the button at rest.
- **One button's own colours** — `minimize.<state>`, `maximize.<state>` and `tray.<state>` (MDM's
  Hide button), each with its `inactive.<state>`, as Close's: a colour they set comes first, one
  they leave out from every button's (above). `aqua` gives Minimize amber and Maximize green.
- **A colour** is `#rrggbb` or `#rrggbbaa`, a colour role (`caption`, `caption.close`, …), `none`
  (nothing drawn), or `mix(a, b, 0.5)`, `shade(a, 0.1)` (lighter; negative: darker),
  `chroma(a, 0.1, 1.2)` (lighter and more vivid), `fade(a, 0.9)` and `or(a, b)` (`a`, or `b`
  where `a` is transparent: a colour role the theme leaves unset) over them, so the dark side
  follows its own colours.
- **`[chrome.bar]`** — the bar's shading, `active` and `inactive` (while the window isn't the
  active one): a list of stops, each `[place, colour]`, the place from 0 (the bar's top edge) to 1
  (its bottom edge), in order. Between two stops the colour changes evenly, one colour per row of
  pixels; left out, the bar is its look's (`luna` has Windows XP's rows, `aqua` Mac OS X's light
  grey falling to the bar's colour).
- **`[chrome.frame]`** — `clear-system-border`: keeps the buttons inside the one-pixel border
  Windows 11 draws over the window's edge (for flat buttons that show at rest). `width`, in
  points, and `[chrome.frame.rings]`, `active` and `inactive`: the frame MDM draws round the window
  where the system leaves it a frame of its own to draw (Windows 7 with its Basic or Classic
  theme), its rings from the outside in (one pixel each, the last one filling the rest). The main
  window gets the whole width on its sides and bottom, and the outer ring alone above its title
  bar; a dialog gets the outer ring alone, all round. A theme without rings gets one pixel of its
  bar's colour a shade darker (never Windows' own window frame colour, black in Classic). Windows
  10 and 11 draw their own frame, so there only the outer ring is used, by `corners.fallback =
  "paint"`.
- **`[chrome.corners]`** — `top` and `bottom`, in points: the window's corners. Windows 11 rounds
  the window as `top` says: 0 square, up to 4 slightly, 5 and more fully (its own two sizes). On
  Windows 7 with its Basic or Classic theme, MDM cuts the corners out of the window along the
  curve its title bar is painted with. Where the system can't round them (Windows 10, Windows 7
  with Aero), `fallback` says what they become: `square` (nothing painted outside the window) or
  `paint` (rounded by MDM, the outside of each top corner in the frame's outer ring).

What each system can do with a theme's frame (the same description everywhere, each system doing
what it can with it):

| System | Frame | Corners | Shadow |
|---|---|---|---|
| Windows 11 | the system's one-pixel border | rounded by Windows, as `top` says | Windows' |
| Windows 10, Windows 7 with Aero | the system's | `fallback` | Windows' |
| Windows 7 Basic and Classic | the theme's rings, drawn by MDM | cut by MDM | none |
| Linux (the main window) | the theme's rings, drawn by MDM | the top ones rounded by MDM where a compositor runs, else `fallback` | MDM's, on X11 with a compositor |
| macOS (the main window) | the theme's, drawn by MDM | rounded by macOS (about 10 points): a theme's can be rounder, not squarer | macOS's |

**On Linux** the main window gets the theme's title bar and frame too, drawn by MDM inside an
undecorated window (client-side decorations, on X11 and on Wayland), with any desktop: what MDM
does depends on what the session offers, never on the desktop's or the distribution's name.

- The desktop still moves and sizes the window: drag the bar to move it (its snapping and tiling
  work as for its own windows), drag an edge or a corner to size it, double-click the bar to
  maximize or restore it. A right-click on the bar opens the desktop's own window menu where it
  has one for such windows (on X11: GNOME, KDE and XFCE, for example), else MDM's (Restore,
  Minimize, Maximize, Close).
- The frame is MDM's: `width` and `[chrome.frame.rings]` round the window's sides and bottom, the
  outer ring above the bar (a theme without rings gets its bar's colour a shade darker).
- Where a compositor runs (always on Wayland; on X11 the one most desktops start), the window is
  transparent around its corners: the top `corners` are rounded as the theme says, and on X11 the
  window casts a soft shadow that takes no clicks but along the window's edges, where a drag just
  outside the frame sizes the window, as GTK's windows do (MDM's own Wayland windows have none:
  winit doesn't let MDM leave a margin out of the window's input there). Without one (some X11 window
  managers, or with compositing turned off) the corners follow `corners.fallback`, and nothing is
  painted outside the window. Compositing can start or stop while MDM runs. The bottom corners
  stay square: the list and the status bar reach them.
- Maximized or full screen, the window has the bar alone.
- The System look keeps the desktop's own title bar and frame. So does a session without a window
  manager, and a run with `MDM_TEST_NATIVE_FRAME=1`.
- Dialogs keep the desktop's title bar for now.
- Switching between the System look and a drawn one, or compositing starting or stopping, leaves
  the window where it was and as big as it looked: on X11 MDM measures its outline before the
  change and puts it back once the window manager has settled it, since window managers differ in
  what they keep when a frame or a shadow's margin comes or goes.

**On macOS**, the main window gets the theme's title bar and
frame the same way, in place of macOS's own: macOS's title and its three coloured buttons are
hidden, and MDM draws the theme's bar, buttons and frame across the whole window. The window still
moves by its bar and resizes from its edges as any Mac window does, and keeps macOS's shadow; a
double-click on the bar does what System Settings → Desktop & Dock says for title bars (zoom,
minimize or nothing), and a right-click opens MDM's window menu. macOS rounds every window's
corners itself (about 10 points), so a theme's corners can be rounder there but not squarer: a
square corner, such as Metro's red Close tile, shows macOS's rounding. The dialogs keep macOS's
title bar for now, and Classic, Native and High contrast keep it everywhere.

For now the colours are read for the `windows11`, `metro`, `adwaita`, `breeze`, `aero`, `luna` and
`aqua` buttons; the other looks' colours are still MDM's own, and the log says so if a theme sets them.
On a round button (`shape = "circle"`, `adwaita` and `breeze`) the face is the circle: `face =
"none"` at rest shows only the glyph until the pointer is over it, as KDE's. In `aero`, a face
is shaded toward the theme's `gloss` in two halves, as Windows 7's buttons are; in `luna`, from
its top, as Windows XP's are; in `aqua`, as Mac OS X's gel buttons are: a bright top, a darker
middle, light coming back at the bottom.

**The same pixels on every computer.** MDM composes the `windows11`, `metro`, `adwaita`,
`breeze`, `aero`, `luna` and `aqua` title bars itself before the graphics card sees them: every edge on a
whole pixel, every gradient one colour per row of pixels, every rounded corner and the title's glow
a fixed share of each pixel, every glyph and the window's icon put in pixel for pixel, the round
buttons' edges shaded by MDM, and every colour, a translucent one such as `#ffffff10` too, laid
over the bar by MDM. Direct3D, OpenGL and Mesa's software renderer each blend and anti-alias in their own
way, so they could draw such a bar a shade apart; now they draw the same picture (the theme
matrix checks it: `tools/shots/README.md`). The other looks follow.

### Icons

A theme in a folder of its own (`harbour/theme.toml`) can bring its icons in `icons/16` and
`icons/24` (and, for PNG pictures, `icons/32` and `icons/48`, used on a screen scaled to 150 % and
more), each named for what it shows (`tb-add-url.svg`, `cat-music.png`…). SVG and PNG files keep
their colours; `-symbolic.svg` and `-symbolic.png` ones, as GNOME and KDE name them, take the
theme's text colour. An icon the set lacks is drawn as the classic look draws it. The full list of
names is in [themeicons.rs](https://github.com/anefzaoui/misterdownloadmanager/blob/main/crates/app/src/themeicons.rs) (`NEEDS`).

## Make one

1. **View → Theme → Open themes folder**, and make a new `.toml` file there (any text editor).
2. Start from the example above: change the seeds' colours, then add roles and sizes as you go.
3. Pick it in **View → Theme**, and look at both sides: **View → Always dark** on and off. Check
   that text is readable and the focus mark visible in both.

The website's [Themes page](https://misterdownloadmanager.com/themes.html#ai-prompt) has a prompt
you can give an AI assistant, with the format, every key and the rules, to write a theme for you
from a description.

## Share it

Made something others would like? Open a
[pull request](https://github.com/anefzaoui/misterdownloadmanager/pulls) that adds it to
`crates/app/assets/themes`, with:

- the `.toml` file, and its folder of icons if it has one;
- screenshots of the main window in its light and its dark side;
- a `SOURCES.txt` beside any icons, saying who drew them and under which licence. Icons must be
  your own or under a licence that lets MDM share them (GPL-3.0), never copied from another
  program.

Not sure yet? Show it in the
[discussions](https://github.com/anefzaoui/misterdownloadmanager/discussions) first.
[CONTRIBUTING.md](../CONTRIBUTING.md) explains how pull requests work here.

## Next steps

- [Getting started →](getting-started.md)
- [Options →](options.md)
