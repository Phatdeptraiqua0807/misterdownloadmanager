### Fixed

- **A failed download says why in MDM's log too** (`mdm.log`), not only in its progress window: the site's name and the reason, such as yt-dlp's for a video (*HTTP Error 414: URI Too Long*). Addresses in the reason keep no query (`?…`), as those often carry a sign-in token, so the log can be attached to a report as it is ([#1262](https://github.com/anefzaoui/misterdownloadmanager/issues/1262)).
