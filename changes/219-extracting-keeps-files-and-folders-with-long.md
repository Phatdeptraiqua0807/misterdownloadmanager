### Fixed

- **Extracting keeps files and folders with long names** ([#2754](https://github.com/anefzaoui/misterdownloadmanager/pull/2754); thanks to [@Sinfinal](https://github.com/Sinfinal)): after an archive was extracted, a file or folder whose name was longer than 230 characters (but still one the system allows, up to 255) was taken for an unsafe name: the check deleted it, or left it behind instead of moving it out. Names are now checked as they are on disk, with every safety rule kept (no way out of the folder, no drive or stream names, no device names, no invisible characters).
