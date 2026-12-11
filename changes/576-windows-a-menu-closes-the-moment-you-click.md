### Fixed

- Windows: a menu closes the moment you click outside MDM (on the desktop, the taskbar or another program), as Windows' own menus do. It stayed on the screen for 0.4 seconds first: MDM waited that long for the focus to come back to one of its windows, which a submenu's window can take for a moment on Linux (#250), while on Windows a menu never takes it. Windows now says the window in front is another program's, and the menu closes on the frame MDM learns it ([#859](https://github.com/anefzaoui/misterdownloadmanager/issues/859)).
