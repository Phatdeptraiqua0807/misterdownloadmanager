### Fixed

- **A video opened inside a shared Google Drive folder downloads.** The **Download video** button over a video played in a shared folder (`/drive/folders/…`) handed MDM the folder's address, since Drive plays it in a frame of its own while the address bar stays on the folder, and the download failed. The button now reads the file's ID from the player's stream or its preview, and MDM downloads that file as it does from the file's own page ([#758](https://github.com/anefzaoui/misterdownloadmanager/issues/758)).
