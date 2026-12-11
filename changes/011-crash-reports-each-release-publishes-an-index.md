### Added

- **Crash reports: each release publishes an index of its functions** ([#2707](https://github.com/anefzaoui/misterdownloadmanager/issues/2707)): beside its symbols, each release now has a small `MisterDownloadManager-<version>-functions-<platform>.json`, the first step towards automatic crash reports: the relay that will file them on GitHub checks every stack it is sent against it, so only stacks from real MDM releases are filed. Nothing changes in the app yet.
