### Added

- **Queues: a torrent without peers doesn't hold up the rest** ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738)): a torrent in a queue that gets no data for 5 minutes keeps looking for peers, but no longer holds one of the queue's **files at the same time**: the next download starts meanwhile. Its event log says so, and once data comes it counts again.
