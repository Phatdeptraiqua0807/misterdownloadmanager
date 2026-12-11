### Fixed

- Torrents: **File Properties** closes with **OK** again. It said "The address must be an http(s) or ftp(s) address" for a torrent that wasn't finished or running, as OK checked its magnet link (or .torrent) as a web address it could be given in its place. A torrent's address is now shown read only there, as a video's is, and OK only checks an address that can be changed ([#904](https://github.com/anefzaoui/misterdownloadmanager/issues/904)).
