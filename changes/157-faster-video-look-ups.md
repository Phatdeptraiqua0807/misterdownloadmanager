### Changed

- **Faster video look-ups** ([#703](https://github.com/anefzaoui/misterdownloadmanager/issues/703); thanks to [@Sami-Uysal](https://github.com/Sami-Uysal)): opening **Download video** reuses a recent lookup only when its browser request context matches; direct `.m3u8` and `.mpd` links skip the page scrape; safe HLS variants on another same-scheme CDN show their qualities sooner, with yt-dlp as the fallback.
