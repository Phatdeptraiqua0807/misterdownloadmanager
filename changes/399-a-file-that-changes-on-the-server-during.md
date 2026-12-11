### Fixed

- A file that changes on the server during a download's very first requests is reported as changed ("the file changed on the server"), when the server sends a checksum of the whole file with its answers (object stores and their CDNs do). Before, if the change came before any part of the file had arrived, the download quietly went on with a single connection and "Resume capability: No", and nothing said the file had changed ([#1646](https://github.com/anefzaoui/misterdownloadmanager/issues/1646)).
