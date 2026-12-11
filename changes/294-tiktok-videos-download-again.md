### Fixed

- **TikTok videos download again** ([#2204](https://github.com/anefzaoui/misterdownloadmanager/issues/2204)): they failed at 0 bytes with "server answered 403 Forbidden". yt-dlp hands MDM a video's cookies with some values in quotes, as Python writes them, and MDM sent those quotes to the site's video servers, which refused them. The cookies now go as the site set them.
