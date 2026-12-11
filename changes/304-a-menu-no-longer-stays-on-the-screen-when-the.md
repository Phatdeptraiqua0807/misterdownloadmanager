### Fixed

- **A menu no longer stays on the screen when the main window hides** ([#2016](https://github.com/anefzaoui/misterdownloadmanager/pull/2016); thanks to [@Ormicron](https://github.com/Ormicron) for finding it and the fix): with a menu bar's menu or a submenu open, minimizing the window (to the taskbar or to the notification area) or hiding it to the tray left the menu's window over other programs, since the hidden window drew no frame that would have closed it. The menus now close and their windows hide as the main window hides or minimizes, on Windows, Linux and macOS.
