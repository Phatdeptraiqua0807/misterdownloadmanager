### Fixed

- Logs: after the disk refused the log file once (full, read-only), MDM writes its log again as soon as it can, instead of not at all for the rest of the session (thanks to [@riyazalsodie](https://github.com/riyazalsodie)).
