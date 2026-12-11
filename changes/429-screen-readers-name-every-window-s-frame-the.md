### Fixed

- Screen readers name every window's frame: the accessibility tree showed `[frame] ''` where a reader looks for the window's title, so the main window, every dialog, the menus, the progress window and the drop target went unnamed; each frame now carries the window's own title ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to [@Seyamalam](https://github.com/Seyamalam)).
