### Fixed

- A gallery whose files are mostly already in its folder (as they are when MDM's engine downloaded them) no longer seems to hang for minutes, or hours with tens of thousands of files: each file gallery-dl reports is now told from those already listed at once, where it was searched for among them all, and the same goes for the gallery's files at its end ([#1142](https://github.com/anefzaoui/misterdownloadmanager/issues/1142), thanks to [@riyazalsodie](https://github.com/riyazalsodie)).
