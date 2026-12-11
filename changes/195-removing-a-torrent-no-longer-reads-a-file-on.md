### Fixed

- **Removing a torrent no longer reads a file on the window's thread** ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738)): the first torrent removed in a session read MDM's saved torrent renames before the window's next frame, which could hold it on a slow disk. They are now read in the removal's own task.
