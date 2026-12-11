### Fixed

- **Options → General: the "Customize MDM menu items" row no longer runs under its button** (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729)): its Edit... button was 103 pixels wide where the one below it is 73, and started 24 pixels before the end of its own caption, which ran under it without "...". It is now as wide as its label in each language, as the button below it, and the caption ends before it (cut with "..." when it must be, the whole text on hover).
