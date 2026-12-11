### Fixed

- **Ticking a torrent's file while it downloads no longer fetches pieces it already had.** Ticking a file (or **Add trackers**, or moving a torrent's folder) takes the torrent out of the session and adds it again, and it went back to the pieces of its last saved progress, which is saved only every 16 MB: what came since was downloaded a second time, and the progress went back (from 18.60 % to 13.13 % in one case). It now keeps every piece it has at that moment. Nothing on disk was lost ([#1623](https://github.com/anefzaoui/misterdownloadmanager/issues/1623)).
