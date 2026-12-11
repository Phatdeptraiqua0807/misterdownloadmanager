### Fixed

- **Videos from HLS streams with MP4 pieces seek cleanly** ([#2775](https://github.com/anefzaoui/misterdownloadmanager/issues/2775); thanks to [@jvaidya10](https://github.com/jvaidya10)): a video whose stream comes in fMP4 pieces (`#EXT-X-MAP`) was saved as the pieces joined, a fragmented MP4 with no index, so it played but every jump in VLC and other players glitched for a moment. Once it is downloaded, MDM now copies its streams into a regular MP4 with its index in front, with ffmpeg (no re-encoding, no quality lost); if that fails, the file stays as it came.
