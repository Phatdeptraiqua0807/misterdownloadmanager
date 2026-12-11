### Fixed

- **RSS feeds**: removing a feed turned the download rules that watched only it into rules for every feed, so the next fetch of any other feed could add their torrents. Such a rule is now turned off instead, and says under its feeds that the feeds it watched were removed, until you tick another feed or turn it on again (with none ticked, for every feed). Rules for every feed, or for other feeds as well, go on as before ([#1144](https://github.com/anefzaoui/misterdownloadmanager/issues/1144), thanks to [@riyazalsodie](https://github.com/riyazalsodie)).
