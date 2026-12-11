### Fixed

- **Videos in pieces behind a site's bot check:** the pieces of an HLS or DASH stream (and its playlist) that a site's bot check (Cloudflare's) refused with *HTTP Error 403* are asked again the way your browser connects, as a file's download is, and the stream's other pieces go that way from the start, several at once as before. A piece whose address expired is still asked of yt-dlp again ([#1289](https://github.com/anefzaoui/misterdownloadmanager/issues/1289), [#668](https://github.com/anefzaoui/misterdownloadmanager/issues/668)).
