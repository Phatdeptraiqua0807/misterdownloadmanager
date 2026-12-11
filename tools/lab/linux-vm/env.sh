# The desktop session's display, bus and runtime folder, for scripts started from outside it
# (VBoxManage guestcontrol): GUI programs open on the lab's screen, gsettings and D-Bus reach it.
export DISPLAY=:0 XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
# The X authority file: GDM's (GNOME), else the home folder's (LightDM, Xfce), else SDDM's (KDE).
for xauth in /run/user/$(id -u)/gdm/Xauthority "$HOME/.Xauthority" /run/user/$(id -u)/xauth_*; do
  [ -f "$xauth" ] && { export XAUTHORITY=$xauth; break; }
done
[ -f ~/.cargo/env ] && . ~/.cargo/env
