### Fixed

- Torrents: with some files unticked, the download list showed the torrent's whole size as both downloaded and total once the ticked files were done, when the unticked files were small enough to sit inside pieces shared with ticked ones ([#2080](https://github.com/anefzaoui/misterdownloadmanager/issues/2080); thanks to abdul-karim-mia (#2100, since removed from GitHub) for the fix). The list, the progress window and the command line now count the ticked files only, as **Properties** does; a check in progress still shows how far the check is.
