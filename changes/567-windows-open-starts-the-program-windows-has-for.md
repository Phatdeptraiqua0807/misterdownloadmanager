### Fixed

- Windows: **Open** starts the program Windows has for the file's type, as a double-click in Explorer does: a `.zip` opens in 7-Zip when 7-Zip opens `.zip` files there. It handed the file to `explorer.exe`, which failed ("Launcher "explorer.exe" ... failed with ExitStatus(1)") and showed the file's folder instead ([#811](https://github.com/anefzaoui/misterdownloadmanager/issues/811); thanks to [@arifrhm](https://github.com/arifrhm) for the fix, [#854](https://github.com/anefzaoui/misterdownloadmanager/pull/854)).
