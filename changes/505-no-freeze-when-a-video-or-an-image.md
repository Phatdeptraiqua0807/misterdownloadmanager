### Fixed

- No freeze when a video or an image gallery finishes on a slow or busy disk: the mark that says its files came from the internet (Windows' Mark of the Web) is written by the download itself, on its own thread, before it says it's done, instead of by MDM's window, which waited for the disk (8 seconds in the report). A new name given in the progress window's **Rename** is also put on the finished file beside the window ([#1103](https://github.com/anefzaoui/misterdownloadmanager/issues/1103)).
