### Fixed

- **Fewer threads:** MDM started one worker thread per processor core for its downloads, 16 on a 16-core computer (52 threads in all, idle). It now starts at most 4 (fewer on a computer with fewer cores), which keep ten HTTPS downloads at once and a torrent as fast as 16 did, with 12 fewer threads there ([#2447](https://github.com/anefzaoui/misterdownloadmanager/issues/2447), from [discussion #2441](https://github.com/anefzaoui/misterdownloadmanager/discussions/2441), thanks to [@abdazez01](https://github.com/abdazez01)).
