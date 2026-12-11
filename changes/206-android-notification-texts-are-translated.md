### Fixed

- **Android: notification texts are translated** ([#2516](https://github.com/anefzaoui/misterdownloadmanager/issues/2516)): the texts only Android's notifications use ("Damaged download", "Tap to open it and try again") were never collected for translation, as the collector skipped the app's sub-folders, so they always showed in English. It now reads every folder, and the catalogs carry them.
