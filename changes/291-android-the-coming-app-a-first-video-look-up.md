### Fixed

- **Android (the coming app): a first video look-up starts sooner** ([#2201](https://github.com/anefzaoui/misterdownloadmanager/issues/2201)): a moment after the app starts, it runs the video tool once in the background, so the first look-up doesn't also pay for its start (Python and yt-dlp read from the phone's storage for the first time).
