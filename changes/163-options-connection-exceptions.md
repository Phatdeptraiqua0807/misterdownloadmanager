### Changed

- **Options → Connection → Exceptions**: `*` now stands for any text anywhere in a server's name, and `*.example.com` names example.com's subdomains, not example.com itself; a scheme in front (`https://example.com`) keeps one to that scheme; when several exceptions name a server, the first one in the list counts, as before ([#1778](https://github.com/anefzaoui/misterdownloadmanager/issues/1778)).
