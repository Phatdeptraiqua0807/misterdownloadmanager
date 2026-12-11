### Fixed

- Torrents: downloads pick up within seconds when the network comes back (Wi-Fi, sleep, VPN),
  instead of staying stalled. A drop closed every peer's connection, and each peer was tried
  again later and later while the network was gone (up to an hour apart), so a torrent with few
  peers could sit at 0 KB/s for minutes or an hour after the network was back. MDM now notices
  the network coming back (a new address, a wake from sleep, the DHT answering again), calls each
  of those peers once at once and asks the trackers and the DHT again (a tracker never sooner
  than its minimum interval); a magnet link still looking for its file list asks its peers again.
