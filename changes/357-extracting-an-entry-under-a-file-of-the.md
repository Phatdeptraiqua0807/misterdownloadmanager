### Fixed

- Extracting: an entry under a file of the same archive (a file `a`, then `a/b`) is left out and the rest of the archive extracts, instead of nothing at all; the download's log counts it with the other entries left out (thanks to [@riyazalsodie](https://github.com/riyazalsodie)).
