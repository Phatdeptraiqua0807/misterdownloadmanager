### Fixed

- Linux: MDM pins to the taskbar or the dock. The desktop entry the AppImage, the .deb and the .rpm install now names the window class MDM's windows carry (`StartupWMClass=misterdownloadmanager`), so the taskbar matches the running window to it even when an AppImage manager renamed the entry, and a window pinned there starts MDM again. Its dialogs, menus and progress windows now carry that class too: on Wayland they had none, and the dock could show them apart from MDM ([#940](https://github.com/anefzaoui/misterdownloadmanager/issues/940)).
