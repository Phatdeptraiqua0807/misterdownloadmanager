### Fixed

- **Android: deleting a finished torrent with its files deletes them** ([#2475](https://github.com/anefzaoui/misterdownloadmanager/issues/2475)): **Delete** → **Delete the file too** left a torrent's files on the phone and said MDM hadn't made them. MDM tells the files it made by a mark that Android's shared storage doesn't keep, so no torrent file ever had one. From Android 11, where the system shows an app only the files it made there, MDM tells them by their place on the storage instead. On Android 10 and older the files stay, as before.
