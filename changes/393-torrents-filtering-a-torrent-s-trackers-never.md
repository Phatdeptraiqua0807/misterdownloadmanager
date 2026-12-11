### Fixed

- **Torrents: filtering a torrent's trackers never adds one it didn't list.** A .torrent that repeats its `announce-list` or `announce` (which a torrent may not do) is read with the first, and its filtered copy, as the torrent engine gets it, now keeps only that one too; before, the copy could name a tracker of a second list that MDM never showed as the torrent's. The torrent's contents and hash are untouched ([#1805](https://github.com/anefzaoui/misterdownloadmanager/issues/1805)).
