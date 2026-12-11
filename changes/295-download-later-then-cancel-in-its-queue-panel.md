### Fixed

- **Download later, then Cancel in its queue panel, no longer stops a download** ([#2203](https://github.com/anefzaoui/misterdownloadmanager/issues/2203)): with **Start downloading immediately while displaying "Download File Info" dialog** on, a download that had started behind the dialog was stopped as soon as **Download later** was pressed, and stayed stopped when the queue selection panel was cancelled. It now stops only once a queue is picked; **Cancel** leaves it running as it was.
