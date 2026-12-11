### Fixed

- **The command line's torrents stay on the chosen network adapter:** `misterdownloadmanager-cli torrent-info` and `torrent-get` now hold their torrent session to the network adapter chosen in **Options → Connection**, as the app's torrents and the command line's other downloads do, and when that adapter isn't connected they stop with *the network adapter … is not connected* instead of starting ([#2050](https://github.com/anefzaoui/misterdownloadmanager/issues/2050); thanks to [@abdul-karim-mia](https://github.com/abdul-karim-mia)).
