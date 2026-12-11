### Fixed

- macOS: a menu no longer stays floating on top of every window after one of its items opens a system file dialog (**View → Theme → Add a theme file…**, **Tasks → Open torrent file...**, and the others that open one). The item was chosen while its menu was still drawn, and on macOS the dialog takes over the app's main thread before the menu's window could close, which then stayed until MDM quit. Every Open, Save and folder dialog now waits until the menus are closed, on Windows and Linux too ([#615](https://github.com/anefzaoui/misterdownloadmanager/issues/615)).
