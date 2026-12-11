### Changed

- **Android: the Downloads list as a phone's list.** Each download's name on up to two lines,
  a thin progress bar, what it is doing and a 48 dp button of its own: Pause, Resume, its folder,
  or **Retry** with the reason when it failed (failed downloads aren't counted as paused any
  more). While a download has nothing to measure yet, it says what it waits for
  ("Connecting...", "Getting the video...", "Getting torrent info...", "Merging...") with a bar
  that moves without a measure, never a size or "Downloading" before they're true. The filter
  chips scroll sideways with a fade where more are, **Add link** floats without covering a row,
  and an empty list says what to do. A torrent opens on its own page with **General**,
  **Files**, **Peers** and **Trackers** tabs (its peers and trackers weren't shown on the phone,
  [#2206](https://github.com/anefzaoui/misterdownloadmanager/issues/2206)).
