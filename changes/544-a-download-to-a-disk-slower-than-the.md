### Fixed

- A download to a disk slower than the network no longer stands still for a second or more just after it starts: its progress was saved (the part file flushed) a second time right after the first, which, with all that came during the first one still to write, held every write for seconds. MDM judged that second save by the time since the first rather than by the bytes it had to write; it now goes by the bytes, and waits until a save fits in what memory can hold meanwhile ([#782](https://github.com/anefzaoui/misterdownloadmanager/issues/782)).
