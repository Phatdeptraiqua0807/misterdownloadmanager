### Fixed

- Torrents: a torrent made from a folder (`torrent-create`) lists its files by name, so the same
  files make the same torrent on every computer. The order was the file system's, which differs
  between computers, and so did the torrent and which of its files share a piece.
