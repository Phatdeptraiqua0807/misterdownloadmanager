### Fixed

- **Android: TikTok videos from MDM's browser** ([#2557](https://github.com/anefzaoui/misterdownloadmanager/issues/2557)): **Download video** on a TikTok page opened in MDM's own browser failed with "Video not available, status code 0". MDM asked yt-dlp to read the page as the phone's browser did, and TikTok answers a phone with its mobile page, which holds no video for yt-dlp. A phone's or a tablet's browser identity is no longer passed to yt-dlp, which reads pages as a computer; the page's address and cookies still go. A computer's browser (the add-on) is passed on as before.
