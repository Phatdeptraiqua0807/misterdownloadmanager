### Fixed

- **Windows 7: Resume after Pause no longer asks about a torrent's own files** ([#2648](https://github.com/anefzaoui/misterdownloadmanager/issues/2648)): MDM tells the files it made for a torrent from anyone else's by the number Windows gives each file, which it asked for in a way Windows 7 doesn't know. So on Windows 7 no file was ever MDM's own, and every start of a torrent, **Resume** after **Pause** too, asked "MDM didn't create these files" about the files MDM had just made. It now asks Windows 7 for the same number in the way it knows. Windows 10 and 11 were never affected.
