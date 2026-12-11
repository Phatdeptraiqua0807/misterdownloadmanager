### Fixed

- Torrents through a debrid service: a file already where the torrent's file goes (another site's download, an earlier attempt whose progress was lost) was taken as the torrent's, finished, whatever its size, and the torrent's own file never came down. It is now taken as finished only when it has the torrent's size; otherwise it stays as it is, untouched, and the torrent's file downloads beside it under a numbered name, as any download does ([#1143](https://github.com/anefzaoui/misterdownloadmanager/issues/1143), thanks to [@riyazalsodie](https://github.com/riyazalsodie)).
