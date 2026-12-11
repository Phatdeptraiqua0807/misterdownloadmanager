### Fixed

- **Torrents: every entry of an IP blocklist is kept** ([#2753](https://github.com/anefzaoui/misterdownloadmanager/pull/2753); thanks to [@Sinfinal](https://github.com/Sinfinal)): a P2P-format line whose description held colons or hyphens (`Bogon: RFC 1918: Private:10.0.0.0-10.255.255.255`) was skipped, or for IPv6 read with a wrong start address, and a `.gz` list made of several gzip parts stopped after the first. Each line's range is now read from its end, and every part of a list is read.
