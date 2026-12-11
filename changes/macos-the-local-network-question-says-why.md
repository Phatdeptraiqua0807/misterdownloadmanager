### Fixed

- **macOS: the local network question says why** ([#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735)): the first torrent (or a download from an address on your network, or Send to device) makes macOS ask whether MDM may find devices on local networks. It asked with macOS's generic text; it now says what MDM uses the local network for (downloads from computers and devices on it, torrent peers nearby, Send to device and the remote control) and that downloads from the internet work without it. **Don't Allow** still only turns those off.
