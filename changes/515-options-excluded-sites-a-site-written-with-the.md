### Fixed

- Options' excluded sites: a site written with the root's dot (`example.com.`) is the listed site (`example.com`), so MDM and the browser extension leave its downloads to the browser; before, MDM took them, and the extension had the same gap (thanks to [@riyazalsodie](https://github.com/riyazalsodie)).
