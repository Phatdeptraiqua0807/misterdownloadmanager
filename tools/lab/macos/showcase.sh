#!/bin/bash
# MDM on macOS, shown on GitHub's macOS runner (.github/workflows/macos-showcase.yml): an MDM of
# its own (its own data folder and download folder) with a list that looks used, from its own lab
# server at a neutral address; every window opened through MDM's own command line (`/show`),
# light and dark (the system's appearance, which MDM follows), the style themes, the menu bar
# item, and a short screen recording. Nothing personal is on a runner; nothing of another
# program shows but macOS's own menu bar and wallpaper.
#
#   showcase.sh <Mister Download Manager.app> <labserver program> <out folder>
#
# <out>/runner.txt says what the runner had (macOS, processor, displays, what this process may
# do); <out>/light, <out>/dark: the windows (screencapture -l: one window, at the display's own
# pixels, without its shadow; *-shadow.png with it, on transparency) and whole screens;
# <out>/themes-light, <out>/themes-dark: the main window (and the progress window) in each style
# theme; <out>/recording: the recording and what it measured.
#
# MDM_SHOWCASE_SIZE="1920 1080": the screen, in points (HiDPI when the virtual display works).
set -u
APP=$1; LABSRV=$2; OUT=$3
WORK="$HOME/Demo"
rm -rf "$WORK"; mkdir -p "$WORK" "$OUT"
MDM_EXE="$APP/Contents/MacOS/misterdownloadmanager"
. "$(dirname "$0")/lib.sh"
SHADOW=1

mactool_build || { log "mactool didn't build"; exit 1; }

# ---- What the runner has
{
  sw_vers; uname -m; sysctl -n machdep.cpu.brand_string hw.memsize hw.ncpu
  echo; mt access
  echo; mt displays
  echo; echo "macOS's wallpapers:"; ls "/System/Library/Desktop Pictures" 2>&1 | head -40
} >"$OUT/runner.txt" 2>&1

# shellcheck disable=SC2086
display_setup ${MDM_SHOWCASE_SIZE:-1920 1080} | tee -a "$OUT/runner.txt"
read -r SW SH SCALE < <(main_display)
PARK_X=$((SW - 2)); PARK_Y=$((SH / 2))
desktop_quiet
wallpaper | tee -a "$OUT/runner.txt"
lab_start "$LABSRV" || { log "no lab server"; exit 1; }

# The main window: a size that shows every column of a lived-in list, centred a little high.
WIN_W=1180; WIN_H=640
WIN_X=$(( (SW - WIN_W) / 2 )); WIN_Y=$(( (SH - WIN_H) / 2 - 40 ))
extra="\"show_complete\":false,\"show_progress\":false,\"window\":[$WIN_X,$WIN_Y,$WIN_W,$WIN_H]"
# File Name wide enough for the whole names (crates/app/src/list.rs: DEFAULT_WIDTHS, DEFAULT_ORDER).
columns='"columns":{"order":[9,0,1,2,3,4,5,12,10,11,6,8,7],"widths":[260,20,75,132,75,95,65,200,145,62,64,92,100],"visible":[true,true,true,true,true,true,true,true,true,true,true,true,true],"sort":null,"status_fits":true}'

# A list that looks used: finished files, one still coming in (rate-limited per connection: 1M
# over 8 connections is about 8 MB/s, so the progress window shows its 8 connections and the
# segment map filling for minutes).
fill_list() {
  local f name size q
  for f in big-buck-bunny-1080p.mp4:180M project-report-2026.pdf:4M holiday-photos.zip:64M \
           podcast-episode-42.mp3:38M rust-1.99.1-aarch64-apple-darwin.tar.xz:92M \
           open-data-2026.csv:12M "ubuntu-26.04-desktop-arm64.iso:6G:?rate=1M"; do
    IFS=: read -r name size q <<< "$f"
    # A demo .zip comes from /zipgen (a valid stored ZIP of that size), not /gen (random bytes): MDM tests every finished archive and would show the random one Damaged.
    route=gen; case $name in *.zip) route=zipgen ;; esac
    mdm /d "$BASE/$route/$size/$name${q:-}" /p "$WORK/Downloads" /n
    sleep 0.4
  done
}

# The menu bar item (MDM's icon where Windows has its notification area), from the right of the
# menu bar. Its panel and menu aren't taken: on the runners a click posted there (left, right, or
# System Events' "show menu") opens neither, three rounds of tries in a row.
menu_bar_item() { # <dir>
  local x y w h
  read -r x y w h < <(menu_item_bounds)
  if [ -z "${h:-}" ]; then log "no menu bar item"; mt windows >"$1/windows-all.txt"; return; fi
  log "menu bar item at $x,$y ${w}x$h"
  screen "$1/menu-bar.png" "$((SW - 560)),0,560,$((y + h + 2))"
}

for mode in light dark; do
  dir="$OUT/$mode"; mkdir -p "$dir"
  log "---- $mode"
  appearance "$mode"
  DATA="$WORK/data-$mode"; rm -rf "$DATA" "$WORK/Downloads"
  mdm_settings "$DATA" "$WORK/Downloads" follow "$extra" "$columns"
  mdm_start "$dir/mdm.log" || { mt windows >"$dir/windows.txt"; screen "$dir/screen-no-window.png"; continue; }
  fill_list
  sleep 25
  park; sleep 1
  screen "$dir/screen-main.png"
  shoot "$MAIN" "$dir/main.png"
  # (Early, while MDM has little to do: System Events asks MDM itself where its item is.)
  [ "$mode" = light ] && menu_bar_item "$dir"
  # View → Theme open (MDM's own menus: the main window and the menus, from the screen).
  mdm /show menu:3:theme; sleep 2
  read -r x y w h < <(bounds "$MAIN")
  read -r ux uy uw uh < <(menus_union "$x" "$y" "$w" "$h")
  if [ -n "${uh:-}" ]; then screen "$dir/menu-theme.png" "$ux,$uy,$uw,$uh"; else mt windows >"$dir/windows-menu.txt"; log "menu-theme: main window at '$x $y $w $h'"; fi
  mt key 53; sleep 0.5; mt key 53; sleep 1
  # The windows, by name, each closed (Escape) before the next; the progress window last, as
  # it stays for the screen with it and for the themes.
  for pair in options=options:connection add-url=addurl scheduler=scheduler safari=safari-steps \
              about=about speed-limiter=speedlimit progress=progress; do
    name=${pair%%=*}; show=${pair#*=}
    if w=$(opened mdm /show "$show"); then
      sleep 2; park; shoot "$w" "$dir/$name.png"
      [ "$name" = progress ] && PROG=$w || escape
    else
      log "$name: no window"
    fi
  done
  sleep 1; park
  screen "$dir/screen-progress.png"
  # The style themes: the main window in each, and the progress window in a few.
  tdir="$OUT/themes-$mode"; mkdir -p "$tdir"
  for t in aqua metro emerald luna aero adwaita breeze native high-contrast classic; do
    mdm /show "theme:$t"; sleep 2.5; park
    shoot "$MAIN" "$tdir/main-$t.png"
    case $t in aqua|metro|luna|aero|emerald)
      mdm /show progress; sleep 2; park
      [ -n "${PROG:-}" ] && shoot "$PROG" "$tdir/progress-$t.png" ;;
    esac
  done
  mdm /show progress; sleep 1; park
  screen "$dir/screen-end.png"
  mt windows "$PID" >"$dir/windows-end.txt"
  mdm_exit; echo "exit after /exit: $EXIT_SECONDS s ($mode, progress window open)" >>"$OUT/runner.txt"
done

# MDM in front (activated, not clicked: a click would hand the keys back), then Cmd+N must open
# a window of MDM's own (Add URL): it goes to the main window's first responder (Cmd+N is no
# key equivalent of MDM's menu bar). Then that window is closed, for the next check.
# <when, for the line>
keys_check() {
  local before count opened new nx ny nw nh
  mt activate "$PID" >/dev/null; sleep 1; park
  before=$(mine | sort)
  count=$(echo "$before" | grep -c .)
  mt key 45 cmd
  # Up to 15 s for the new window (the Intel runner can take several seconds to open one).
  for _ in $(seq 30); do
    opened=$(mine | wc -l | tr -d ' ')
    [ "$opened" -gt "$count" ] && break
    sleep 0.5
  done
  if [ "$opened" -gt "$count" ]; then
    echo "PASS keys: $1, Cmd+N opened a window ($count, then $opened windows)" >>"$OUT/runner.txt"
  else
    echo "FAIL keys: $1, Cmd+N opened no window ($count, then $opened windows)" >>"$OUT/runner.txt"
  fi
  # That window closed for the next check: a click on its own title bar (AppKit's: the dialogs
  # keep it) and Escape; else its close button. The main window isn't clicked.
  new=$(comm -13 <(echo "$before") <(mine | sort) | head -1)
  if [ -n "$new" ]; then
    read -r nx ny nw nh < <(bounds "$new")
    mt click "$((nx + nw / 2))" "$((ny + 12))"; sleep 0.5
    mt key 53
    for _ in $(seq 10); do [ -z "$(bounds "$new")" ] && break; sleep 0.5; done
    if [ -n "$(bounds "$new")" ]; then
      mt click "$((nx + 14))" "$((ny + 14))"
      for _ in $(seq 10); do [ -z "$(bounds "$new")" ] && break; sleep 0.5; done
    fi
    [ -n "$(bounds "$new")" ] && echo "FAIL keys: $1, the window Cmd+N opened didn't close" >>"$OUT/runner.txt"
  fi
}

# ---- The title bars MDM draws (the style themes) in a long language (German) and a right-to-left
# one (Arabic: the buttons at the bar's left), light. Then, in Emerald (Windows 11's buttons, 46
# points each from the window's end: Close, Maximize, Minimize), MDM's own Maximize must zoom the
# main window and restore it, and its Minimize take it off the screen: the bar MDM draws gets the
# clicks, not AppKit's.
for lang in de ar; do
  dir="$OUT/lang-$lang"; mkdir -p "$dir"
  appearance light
  DATA="$WORK/data-$lang"; rm -rf "$DATA" "$WORK/Downloads"
  mdm_settings "$DATA" "$WORK/Downloads" light "$extra,\"language\":\"$lang\"" "$columns"
  mdm_start "$dir/mdm.log" || { log "$lang: no window"; continue; }
  sleep 8; park
  # The keys' probe (below) before any switch: Cmd+N must open MDM's Add URL window here already.
  [ "$lang" = de ] && keys_check "before any switch (Classic)"
  for t in luna aero aqua adwaita metro emerald classic; do
    mdm /show "theme:$t"; sleep 2.5; park
    shoot "$MAIN" "$dir/main-$t.png"
  done
  if [ "$lang" = de ]; then
    # The keys right after a switch, with no click in between: AppKit can leave a window with a
    # new style mask without a first responder, and the keys then go nowhere. In Luna, switched
    # to from Classic (where the loop ended), then in Classic again.
    for t in luna classic; do
      mdm /show "theme:$t"; sleep 2.5
      keys_check "right after the switch to $t"
    done
    # Emerald, MDM in front.
    mdm /show "theme:emerald"; sleep 2.5; mt activate "$PID" >/dev/null; sleep 1; park
    read -r x y w h < <(bounds "$MAIN")
    if [ -n "${h:-}" ]; then
      # Maximize (zoom): the window grows; again: back to its size.
      mt click "$((x + w - 69))" "$((y + 16))"; sleep 2.5
      read -r x2 y2 w2 h2 < <(bounds "$MAIN")
      shoot "$MAIN" "$dir/main-emerald-zoomed.png"
      if [ "${w2:-0}" -gt "$w" ]; then
        echo "PASS title bar: MDM's Maximize zoomed the main window ($w x $h -> $w2 x $h2)" >>"$OUT/runner.txt"
        mt click "$((x2 + w2 - 69))" "$((y2 + 16))"; sleep 2.5
        read -r x y w h < <(bounds "$MAIN")
      else
        echo "FAIL title bar: MDM's Maximize left the main window at $w x $h (now ${w2:-?} x ${h2:-?})" >>"$OUT/runner.txt"
      fi
      mt click "$((x + w - 115))" "$((y + 16))"; sleep 2
      if [ -n "$(bounds "$MAIN")" ]; then
        echo "FAIL title bar: MDM's Minimize left the main window on the screen" >>"$OUT/runner.txt"
      else
        echo "PASS title bar: MDM's Minimize took the main window off the screen" >>"$OUT/runner.txt"
      fi
    else
      echo "FAIL title bar: no main window to click" >>"$OUT/runner.txt"
    fi
  fi
  mdm_exit
done

# ---- Starting in a drawn look: Luna saved, MDM started three times. Each start's main window
# is pictured as soon as it shows, its log says the bar is MDM's, and its size and place stay
# what the last run saved (a drawn bar must not grow or shrink the window at each start).
dir="$OUT/restart"; mkdir -p "$dir"
appearance light
DATA="$WORK/data-restart"; rm -rf "$DATA" "$WORK/Downloads"
mdm_settings "$DATA" "$WORK/Downloads" light "$extra,\"theme\":\"luna\"" "$columns"
: >"$dir/sizes.txt"
for n in 1 2 3; do
  mdm_start "$dir/mdm-$n.log" || { echo "FAIL restart $n in Luna: no main window" >>"$OUT/runner.txt"; continue; }
  shoot "$MAIN" "$dir/main-$n.png"
  read -r x y w h < <(bounds "$MAIN")
  echo "${w:-?} x ${h:-?} at ${x:-?},${y:-?}" >>"$dir/sizes.txt"
  if [ "$(grep -c "macOS: the title bar is MDM's" "$DATA/logs/mdm.log" 2>/dev/null)" -ge "$n" ]; then
    echo "PASS restart $n in Luna: the bar is MDM's from the start (${w:-?} x ${h:-?})" >>"$OUT/runner.txt"
  else
    echo "FAIL restart $n in Luna: the log doesn't say the bar is MDM's" >>"$OUT/runner.txt"
  fi
  mdm_exit
done
sizes=$(paste -sd ';' "$dir/sizes.txt")
if [ "$(wc -l <"$dir/sizes.txt")" -eq 3 ] && [ "$(sort -u "$dir/sizes.txt" | wc -l)" -eq 1 ]; then
  echo "PASS restart in Luna: the main window kept its size and place over three starts ($sizes)" >>"$OUT/runner.txt"
else
  echo "FAIL restart in Luna: the main window moved or changed size over three starts ($sizes)" >>"$OUT/runner.txt"
fi

# ---- The recording (screencapture -v, macOS's own, frames as the screen changes, up to 60 a
# second): the list as it is, the style themes switched, the progress window opening on the
# running download, then Options.
rdir="$OUT/recording"; mkdir -p "$rdir"
appearance light
DATA="$WORK/data-rec"; rm -rf "$DATA" "$WORK/Downloads"
mdm_settings "$DATA" "$WORK/Downloads" follow "$extra" "$columns"
if mdm_start "$rdir/mdm.log"; then
  fill_list; sleep 20; park
  log "recording"
  screencapture -x -v -V 26 "$rdir/screencapture.mov" >"$rdir/screencapture.log" 2>&1 &
  rec=$!
  sleep 2.5
  for t in aqua metro emerald classic; do mdm /show "theme:$t"; sleep 2.8; done
  mdm /show progress; sleep 7
  mdm /show options:connection; sleep 4
  for _ in $(seq 40); do kill -0 "$rec" 2>/dev/null || break; sleep 1; done
  sleep 2
  for f in "$rdir"/*.mov; do
    [ -f "$f" ] && log "$(basename "$f"): $(stat -f %z "$f") bytes"
  done
  mdm_exit
fi

lab_stop
appearance light
display_restore
rm -rf "$WORK/Downloads"
log "pictures in $OUT"

# A FAIL line above turns the run red; the pictures are still uploaded (the workflow uploads them
# whatever the result).
if grep -q '^FAIL' "$OUT/runner.txt"; then
  log "FAIL lines in runner.txt:"; grep '^FAIL' "$OUT/runner.txt"
  exit 1
fi
