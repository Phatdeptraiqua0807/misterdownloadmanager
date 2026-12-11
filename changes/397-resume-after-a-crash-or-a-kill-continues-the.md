### Fixed

- **Resume after a crash or a kill continues the download.** When MDM was killed while a download ran (a crash, Task Manager's End task, a power cut) within the first half-minute or so of it, **Resume** after the restart started the download over as `name (1)` and left the part already downloaded behind in the folder. It now continues the download from its part file, under its name. MDM also saves its list as soon as a download's file is named, not at the next periodic save.
