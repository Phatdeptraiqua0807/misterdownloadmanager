### Fixed

- **Linux: no crash report after a normal Exit** ([#2526](https://github.com/anefzaoui/misterdownloadmanager/issues/2526); thanks to [@unlikeneptunev](https://github.com/unlikeneptunev) and [@waqasinside](https://github.com/waqasinside)): on some systems (CachyOS), quitting MDM from the tray or File → Exit ended with a crash in the keyboard library (libxkbcommon) as the process cleaned up after MDM had already saved everything, and a crash report came up. MDM now ends as it does when the session ends, once its list is saved, without that clean-up.
