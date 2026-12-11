### Fixed

- **A video chosen in Download video starts at once** ([#2201](https://github.com/anefzaoui/misterdownloadmanager/issues/2201)): the download now starts from the look-up the window just made, as one chosen from the browser's Download video button already did, instead of having yt-dlp read the page a second time while its row sat at 0 bytes (about 9 seconds on a phone's emulator, more on a phone).
