#!/usr/bin/env bash
# The Linux test machine: a desktop (Ubuntu 24.04 with GNOME on Xorg is the reference; Fedora and
# Arch work too) that builds and runs MDM, with the browsers for the extension and AT-SPI
# automation for the windows. Run it inside the machine as its desktop user (it asks sudo for the
# system parts); running it again only adds what's missing and updates the checkout.
#
# The distribution is read from /etc/os-release: apt on Ubuntu, Debian and Mint (exactly as before),
# dnf on Fedora, pacman on Arch (and Manjaro, EndeavourOS). Browsers differ by necessity:
#   Ubuntu  Firefox and Chromium as Snaps, Google Chrome from its .deb
#   Fedora  Firefox and Chromium from Fedora, Google Chrome from Google's .rpm
#   Arch    Firefox and Chromium from the Arch repositories; Google publishes no Arch package, so
#           Chromium is the Chromium-family browser there (no google-chrome)
# GNOME's own settings (GDM auto-login, gsettings) are applied only on a GNOME machine; on KDE and
# Xfce the display manager's auto-login is the machine's own and only the screen lock is turned off.
#
#   bash setup.sh [--no-build] [--branch <name>]
#
# From a Windows host, vm.ps1 next to this file copies it in and runs it.
set -euo pipefail

build=1
branch=main
while [ $# -gt 0 ]; do
  case "$1" in
    --no-build) build=0 ;;
    --branch) branch="$2"; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
  shift
done

# A guestcontrol session's PATH may lack /usr/local/bin (yt-dlp, gallery-dl, npm's globals).
case ":$PATH:" in *:/usr/local/bin:*) ;; *) PATH=/usr/local/bin:$PATH ;; esac
repo_url=https://github.com/anefzaoui/misterdownloadmanager.git
checkout="$HOME/mdm"
# sudo_ takes the password from MDM_SUDO_PASSWORD when set (through stdin, so never pipe into it).
sudo_() { if [ -n "${MDM_SUDO_PASSWORD:-}" ]; then echo "$MDM_SUDO_PASSWORD" | sudo -S -p '' "$@"; else sudo "$@"; fi; }
export DEBIAN_FRONTEND=noninteractive

# --- The distribution, from /etc/os-release: family is apt, dnf or pacman.
# shellcheck disable=SC1091
. /etc/os-release
case " ${ID:-} ${ID_LIKE:-} " in
  *" ubuntu "*|*" debian "*) family=apt ;;
  *" fedora "*|*" rhel "*) family=dnf ;;
  *" arch "*) family=pacman ;;
  *) echo "unsupported distribution: ${PRETTY_NAME:-unknown} (apt, dnf and pacman families only)" >&2; exit 1 ;;
esac
echo "distribution: ${PRETTY_NAME:-$ID} ($family)"
# pkg_refresh once, then pkg_install <names>: each only adds what's missing, so a second run
# changes nothing (pacman -Syu is the one that may update: Arch has no partial upgrades).
pkg_refresh() {
  case $family in
    apt) sudo_ apt-get update -q ;;
    dnf) : ;;  # dnf refreshes its metadata by itself when it has expired
    pacman) sudo_ pacman -Syu --noconfirm --needed ;;
  esac
}
pkg_install() {
  case $family in
    apt) sudo_ apt-get install -y -q "$@" ;;
    dnf) sudo_ dnf install -y --setopt=install_weak_deps=False "$@" ;;
    pacman) sudo_ pacman -S --noconfirm --needed "$@" ;;
  esac
}
is_gnome() { command -v gnome-shell >/dev/null 2>&1; }

# --- The desktop. GNOME on Xorg (VirtualBox's display stays on the splash under Wayland), signed
# in automatically, never locked or blanked, so screenshots and automation always see it.
# Other desktops (KDE Plasma, Xfce) keep the auto-login the machine was installed with.
mkdir -p "$HOME/.config"
if is_gnome; then
  case $family in apt) gdm_conf=/etc/gdm3/custom.conf ;; *) gdm_conf=/etc/gdm/custom.conf ;; esac
  tmp=$(mktemp)
  cat >"$tmp" <<EOF
[daemon]
WaylandEnable=false
AutomaticLoginEnable=true
AutomaticLogin=$USER

[security]

[xdmcp]

[chooser]

[debug]
EOF
  sudo_ install -D -m 644 "$tmp" "$gdm_conf"
  rm -f "$tmp"
  echo yes > "$HOME/.config/gnome-initial-setup-done"
  if [ -S "/run/user/$(id -u)/bus" ]; then
    export DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$(id -u)/bus"
    gsettings set org.gnome.desktop.session idle-delay 0
    gsettings set org.gnome.desktop.screensaver lock-enabled false
    gsettings set org.gnome.desktop.screensaver idle-activation-enabled false
    # AT-SPI for every toolkit: agent-desktop and Orca read the windows through it.
    gsettings set org.gnome.desktop.interface toolkit-accessibility true
  fi
else
  # KDE Plasma: no screen locker. Xfce: no screensaver lock or power-manager blanking (best effort).
  for kw in kwriteconfig6 kwriteconfig5; do
    if command -v "$kw" >/dev/null 2>&1; then
      "$kw" --file kscreenlockerrc --group Daemon --key Autolock false
      "$kw" --file kscreenlockerrc --group Daemon --key LockOnResume false
      # Power management: the screen never turns off or dims (a blanked screen shoots black).
      for profile in AC Battery LowBattery; do
        "$kw" --file powerdevilrc --group "$profile" --group Display --key TurnOffDisplayIdleTimeoutSec -- -1
        "$kw" --file powerdevilrc --group "$profile" --group Display --key DimDisplayWhenIdle false
        "$kw" --file powerdevilrc --group "$profile" --group SuspendAndShutdown --key AutoSuspendAction 0
      done
      break
    fi
  done
  if command -v xfconf-query >/dev/null 2>&1 && [ -S "/run/user/$(id -u)/bus" ]; then
    export DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$(id -u)/bus"
    xfconf-query -c xfce4-power-manager -p /xfce4-power-manager/dpms-enabled -n -t bool -s false 2>/dev/null || true
    xfconf-query -c xfce4-screensaver -p /lock/enabled -n -t bool -s false 2>/dev/null || true
    xfconf-query -c xfce4-screensaver -p /saver/enabled -n -t bool -s false 2>/dev/null || true
  fi
fi
# A login keyring with an empty password (auto-login unlocks nothing): gnome-keyring keeps it
# unencrypted and unlocked, so a browser asking the Secret Service (Chrome's "Safe Storage")
# never stops a test with "Choose a password for your new keyring". Test browsers also run with
# --password-store=basic. MDM itself doesn't use the Secret Service.
keyrings="$HOME/.local/share/keyrings"
mkdir -p "$keyrings" && chmod 700 "$keyrings"
if [ ! -f "$keyrings/login.keyring" ]; then
  printf '[keyring]\ndisplay-name=Login\nctime=0\nmtime=0\nlock-on-idle=false\nlock-after=false\n' > "$keyrings/login.keyring"
  chmod 600 "$keyrings/login.keyring"
  echo login > "$keyrings/default"
  systemctl --user restart gnome-keyring-daemon.service 2>/dev/null || true
fi

# --- Packages: the build's libraries (the same as ci.yml and release.yml), the packaging tools,
# the helpers MDM drives (ffmpeg, 7-Zip, gallery-dl), the AppImage runtime (FUSE 2), and the
# automation and screen-reader tools.
# The same roles under each distribution's names (checked on the lab machines; see the PR that
# added them for the table). Fedora has no gallery-dl package and only ffmpeg-free (no RPM
# Fusion): the helper is MDM's to find and the free build does what the tests need.
pkg_refresh
case $family in
  apt)
    pkg_install \
      build-essential pkg-config git curl ca-certificates python3 python3-pip python3-pil \
      libgtk-3-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev \
      libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev cmake libclang-dev \
      rpm zsync libfuse2t64 \
      ffmpeg p7zip-full gallery-dl \
      at-spi2-core python3-pyatspi orca xdotool wmctrl x11-utils mesa-utils imagemagick \
      gnome-shell-extension-appindicator ;;
  dnf)
    pkg_install \
      gcc gcc-c++ make pkgconf-pkg-config git curl ca-certificates python3 python3-pip python3-pillow \
      gtk3-devel libxkbcommon-devel wayland-devel mesa-libGL-devel libxcb-devel cmake clang-devel \
      rpm-build zsync fuse-libs \
      ffmpeg-free 7zip \
      at-spi2-core python3-pyatspi orca xdotool wmctrl xdpyinfo xprop xwininfo glx-utils ImageMagick ;;
  pacman)
    pkg_install \
      base-devel git curl ca-certificates python python-pip python-pillow \
      gtk3 libxkbcommon wayland mesa libglvnd libxcb cmake clang \
      rpm-tools zsync fuse2 \
      ffmpeg 7zip gallery-dl \
      at-spi2-core python-atspi orca xdotool wmctrl xorg-xprop xorg-xwininfo xorg-xdpyinfo mesa-utils imagemagick ;;
esac
# gallery-dl where the distribution has none (Fedora): from PyPI into /usr/local (its releases
# carry no standalone binary any more).
if ! command -v gallery-dl >/dev/null; then
  sudo_ python3 -m pip install --prefix /usr/local gallery-dl
fi

# yt-dlp: the distribution's copy falls behind the sites, so the project's own build.
if ! command -v yt-dlp >/dev/null || [ "$(readlink -f "$(command -v yt-dlp)")" != /usr/local/bin/yt-dlp ]; then
  sudo_ curl -fsSL -o /usr/local/bin/yt-dlp https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp
  sudo_ chmod 755 /usr/local/bin/yt-dlp
fi

# --- Browsers, each with its own native messaging folder. Ubuntu: Firefox as it ships (Snap),
# Chromium (Snap) and Google Chrome (.deb). Fedora: Firefox and Chromium from Fedora, Google
# Chrome from Google's .rpm. Arch: Firefox and Chromium from the repositories; Google has no
# Arch package, so Chromium is the only Chromium-family browser there.
case $family in
  apt)
    # The Snap store's downloads sometimes stall ("download too slow"): a few tries each.
    snap_install() {
      snap list "$1" >/dev/null 2>&1 && return 0
      for _ in 1 2 3; do sudo_ snap install "$1" && return 0; sleep 10; done
      echo "warning: snap $1 not installed; run setup again later" >&2
    }
    snap_install firefox
    snap_install chromium
    if ! command -v google-chrome >/dev/null; then
      tmp=$(mktemp -d)
      curl -fsSL -o "$tmp/chrome.deb" https://dl.google.com/linux/direct/google-chrome-stable_current_amd64.deb
      sudo_ apt-get install -y -q "$tmp/chrome.deb"
      rm -rf "$tmp"
    fi ;;
  dnf)
    pkg_install firefox chromium
    if ! command -v google-chrome >/dev/null; then
      tmp=$(mktemp -d)
      curl -fsSL -o "$tmp/chrome.rpm" https://dl.google.com/linux/direct/google-chrome-stable_current_x86_64.rpm
      curl -fsSL -o "$tmp/chrome.key" https://dl.google.com/linux/linux_signing_key.pub
      sudo_ rpm --import "$tmp/chrome.key"
      pkg_install "$tmp/chrome.rpm"
      rm -rf "$tmp"
    fi ;;
  pacman)
    pkg_install firefox chromium ;;
esac

# --- Node LTS and agent-desktop (UI automation through the accessibility tree). Ubuntu's own
# nodejs is old, so NodeSource's LTS; Fedora's and Arch's own packages are current (Fedora falls
# back to NodeSource's rpm if its nodejs is older than 20).
node_ok() { command -v node >/dev/null && [ "$(node -p 'process.versions.node.split(".")[0]')" -ge 20 ]; }
if ! node_ok; then
  case $family in
    apt)
      curl -fsSL -o /tmp/nodesource.sh https://deb.nodesource.com/setup_lts.x
      sudo_ bash /tmp/nodesource.sh
      rm -f /tmp/nodesource.sh
      pkg_install nodejs ;;
    dnf)
      pkg_install nodejs npm
      if ! node_ok; then
        curl -fsSL -o /tmp/nodesource.sh https://rpm.nodesource.com/setup_lts.x
        sudo_ bash /tmp/nodesource.sh
        rm -f /tmp/nodesource.sh
        sudo_ dnf install -y nodejs
      fi ;;
    pacman) pkg_install nodejs npm ;;
  esac
fi
command -v agent-desktop >/dev/null || sudo_ npm install -g agent-desktop

# --- Rust (stable; rust-toolchain.toml picks the components).
# rustup-init itself at a fixed version, checked against its SHA-256 before it runs. To move it
# on: the version from https://static.rust-lang.org/rustup/release-stable.toml, the hashes from
# https://static.rust-lang.org/rustup/archive/<version>/<target>/rustup-init.sha256.
# A rustup the distribution installed (Arch's pacman package) is used as it is: a second one in
# ~/.cargo would shadow it.
if [ ! -x "$HOME/.cargo/bin/rustup" ] && ! command -v rustup >/dev/null 2>&1; then
  rustup_version=1.29.3
  case "$(uname -m)" in
    x86_64) rustup_target=x86_64-unknown-linux-gnu
      rustup_sha256=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55 ;;
    aarch64) rustup_target=aarch64-unknown-linux-gnu
      rustup_sha256=9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282 ;;
    *) echo "no pinned rustup-init for $(uname -m)" >&2; exit 1 ;;
  esac
  tmp=$(mktemp -d)
  curl -fsSL -o "$tmp/rustup-init"     "https://static.rust-lang.org/rustup/archive/$rustup_version/$rustup_target/rustup-init"
  echo "$rustup_sha256  $tmp/rustup-init" | sha256sum -c --quiet -
  chmod +x "$tmp/rustup-init"
  "$tmp/rustup-init" -y --profile minimal --default-toolchain stable
  rm -rf "$tmp"
fi
# shellcheck disable=SC1091
if [ -f "$HOME/.cargo/env" ]; then . "$HOME/.cargo/env"; fi
rustup update stable
# The lab's own profile for functional checks (build.sh): release without the shipping build's
# fat LTO, incremental, so switching branches recompiles only what changed. This machine only.
if ! grep -q 'profile.vmtest' "$HOME/.cargo/config.toml" 2>/dev/null; then
  cat >> "$HOME/.cargo/config.toml" <<'EOF'

[profile.vmtest]
inherits = "release"
lto = false
codegen-units = 256
incremental = true
debug = false
opt-level = 2

[profile.vmtest.package."*"]
opt-level = 3
EOF
fi

# --- The checkout and the build (its target folder stays in the machine).
if [ ! -d "$checkout/.git" ]; then
  git clone "$repo_url" "$checkout"
fi
git -C "$checkout" fetch -q origin
git -C "$checkout" checkout -q "$branch"
git -C "$checkout" pull -q --ff-only || true
if [ "$build" = 1 ]; then
  bash "$(dirname "$0")/build.sh" "$branch"
fi

echo "lab ready: ${PRETTY_NAME:-$ID}, $(rustc --version), node $(node --version), $(agent-desktop --version 2>/dev/null || echo 'agent-desktop ?')"
