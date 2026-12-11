### Fixed

- **Link grabber**'s **Download all links** no longer lists a page's `ftps:` or `ftpes:` link that names no server, which could only fail; and robustness fixes in reading HLS and DASH streams' pieces, a video's sizes and a .torrent file's trackers. They came out of fuzzing, which now tries the parts that read what servers, pages and downloaded files send on every change to them.
