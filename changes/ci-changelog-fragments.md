### Changed

- **Building MDM: each change's changelog entry is a file of its own:** a pull request no longer writes its line at the top of this changelog, where any two of them collided; it adds a small file in the repository's `changes/` folder, and `tools/release/changelog.py` puts them together here where the changelog is read (the Android app's Play notes too) and moves them into the version's section at the release. CI checks each one. Nothing changes in the app.
