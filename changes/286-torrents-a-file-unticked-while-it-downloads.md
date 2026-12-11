### Fixed

- **Torrents: a file unticked while it downloads gets nothing more of its own** ([#2247](https://github.com/anefzaoui/misterdownloadmanager/issues/2247)): the pieces already on their way for it when it was unticked were still written into it. They are now let go. Only the parts of the pieces it shares with a ticked file next to it still go in, as BitTorrent sends whole pieces; what it had before stays as a partial file.
