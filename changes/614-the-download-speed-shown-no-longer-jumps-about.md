### Fixed

- The download speed shown no longer jumps about: it is an average of the last few seconds, the same whatever the window's frame rate, and its figure changes twice a second, on the same beat in the list's **Transfer rate**, the progress window, the status bar's total and the tray icon's tip; **Time left** follows it. It was measured about every half second and smoothed by a weight that meant more or less depending on how often the window was drawn, so the figure and the time left changed unevenly ([#1176](https://github.com/anefzaoui/misterdownloadmanager/issues/1176)).
