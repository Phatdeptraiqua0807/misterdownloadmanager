### Fixed

- A file whose first bytes are read to see what it is (a .zip, for one), from a server without ranges that has to start over on one connection, is no longer failed as cut short (thanks to [@riyazalsodie](https://github.com/riyazalsodie)).
