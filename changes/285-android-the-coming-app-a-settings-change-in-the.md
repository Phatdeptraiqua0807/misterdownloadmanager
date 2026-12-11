### Fixed

- **Android (the coming app): a settings change in the first instant after the app opens no longer closes it** ([#2179](https://github.com/anefzaoui/misterdownloadmanager/issues/2179)): a change Android hands the app as it starts (an overlay turned on, a SIM registering, a display change) came before the app's window existed and ended it. It had been started again in a new process, and closed instead when that happened twice within ten seconds. The app now waits for its window and goes on.
