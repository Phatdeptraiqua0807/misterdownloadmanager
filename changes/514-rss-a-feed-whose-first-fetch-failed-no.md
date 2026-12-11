### Fixed

- RSS: a feed whose first fetch failed no longer feeds its whole backlog to the rules on the next good one; a fetch that comes back, even empty (a search feed before its episode), counts as the feed's first, so the article it waited for is news (thanks to [@riyazalsodie](https://github.com/riyazalsodie)).
