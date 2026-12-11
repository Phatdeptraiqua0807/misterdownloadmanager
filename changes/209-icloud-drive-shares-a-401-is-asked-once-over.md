### Fixed

- **iCloud Drive shares: a 401 is asked once over the other IP family** ([#2591](https://github.com/anefzaoui/misterdownloadmanager/issues/2591); thanks to [@th-dd](https://github.com/th-dd)): a download address that answers 401 Unauthorized to a request that sent no login is now treated like a signed link's 403: asked once more over the computer's other IP family (IPv4 or IPv6), and downloaded so when that one answers. A 401 to a request that sent a login is the login's answer and still ends in the login prompt.
