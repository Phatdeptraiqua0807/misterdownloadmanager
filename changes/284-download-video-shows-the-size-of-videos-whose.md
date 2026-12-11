### Fixed

- **Download video shows the size of videos whose site doesn't say it** ([#2199](https://github.com/anefzaoui/misterdownloadmanager/issues/2199)): Instagram's videos, and other plain video files a site lists without a size, showed "size unknown". MDM now asks their servers, with the headers the video tool would send, as it already did for a plain file, so each quality shows its size on the phone and on the desktop.
