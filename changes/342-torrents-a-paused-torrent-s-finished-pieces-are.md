### Fixed

- Torrents: a paused torrent's finished pieces are saved before MDM quits. The pause saved them
  in the background, so quitting right after a pause (and quitting MDM, which pauses every
  torrent) could lose the pieces finished since the last save, and they were downloaded again.
