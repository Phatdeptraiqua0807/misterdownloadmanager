### Fixed

- **Sites behind a bot check:** when a site's check (Cloudflare's) refuses one download, MDM now waits before asking that site again, for all of its downloads: 2 minutes, then 5, 15 and 30 minutes after each refusal in a row, and at once again when one of its files comes through. A queue of many files from one site (a container's parts) used to start them one after another as fast as they were refused, then retry each every 30 seconds, which kept the site refusing; the other sites' downloads go on meanwhile ([#2024](https://github.com/anefzaoui/misterdownloadmanager/issues/2024)).
