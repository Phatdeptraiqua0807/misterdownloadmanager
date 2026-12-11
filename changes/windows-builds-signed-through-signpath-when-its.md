### Added

- Windows builds signed through SignPath when its token is set: the release workflow sends SignPath (code signing for open source) the programs and uninstallers of every processor, Windows 7's build included, in one signing request, builds the installers and the zips from the signed files, sends the installers in a second request, and publishes only once both are signed and checked; the checksums (SHA256SUMS.txt) are made from the signed files. Each request is sent in a job of its own, which SignPath fetches from GitHub itself. Without the token, Windows builds are made as before.
