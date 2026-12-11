### Fixed

- **Lab: screenshots of a theme wait for it** ([#2916](https://github.com/anefzaoui/misterdownloadmanager/issues/2916)): `tools/lab/docs-shots.ps1` no longer takes a fixed 1.5 s after switching the theme; an off-screen test copy tells which theme is drawn, and the script waits for it, or stops with an error.
