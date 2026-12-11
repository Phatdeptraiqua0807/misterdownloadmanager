### Fixed

- **`misterdownloadmanager --version` and `--help` print and end** ([#2650](https://github.com/anefzaoui/misterdownloadmanager/issues/2650)): given alone to MDM's own program (not `misterdownloadmanager-cli`), they started the app, with its window, its tray icon and the data folder it was given; on a Windows 7 PC that can't draw, a `--version` left a second "can't open its windows" message behind the first. They now print the version or the command line's help, as `misterdownloadmanager-cli` does, and start nothing. Every other command line is as before.
