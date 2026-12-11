### Changed

- **Building MDM: Windows 7's change to windows-link comes from a fork:** the Windows 7 build's one change to the windows-link crate (a few COM functions taken from `ole32.dll`, which Windows 7 has, instead of Windows 8's `combase.dll`) now comes from [anefzaoui/windows-link](https://github.com/anefzaoui/windows-link), pinned by commit, instead of a copy kept in this repository. CI checks that the pinned commit holds the published crate with that one change and nothing else. Nothing changes in the app.
