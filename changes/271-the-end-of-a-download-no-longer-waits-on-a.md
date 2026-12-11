### Fixed

- **The end of a download no longer waits on a quiet connection** ([#2334](https://github.com/anefzaoui/misterdownloadmanager/issues/2334)): one that went quiet without dropping (a Wi-Fi hiccup, a busy route, a server slow to answer) held the last part for up to 30 seconds. It now opens again after about 2 seconds, and a connection that has finished its own part takes over the rest. A connection waiting for a busy disk isn't quiet: it is never reopened for that.
