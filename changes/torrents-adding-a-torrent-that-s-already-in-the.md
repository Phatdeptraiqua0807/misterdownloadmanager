### Added

- **Torrents: adding a torrent that's already in the list offers its new trackers** ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738)): when a `.torrent` file or magnet link brings trackers the list's copy lacks, **Add torrent** says "This torrent is already in the download list. Add its 2 new trackers to it?" and **Add trackers** adds them. A magnet link of a torrent in the list is recognised at once, without asking peers, and a finished torrent in the list counts too.
