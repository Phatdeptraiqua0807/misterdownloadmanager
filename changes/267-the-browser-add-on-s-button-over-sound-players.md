### Fixed

- **The browser add-on's button over sound players a page draws itself** ([#2324](https://github.com/anefzaoui/misterdownloadmanager/issues/2324)): a page that plays a sound from its own waveform and buttons and keeps its `<audio>` out of sight showed no button. The button now shows over that player and downloads the sound's file, as it already did over a browser's own sound player: the file the `<audio>` plays (Freesound's), or, when the page fetched the sound itself and plays it from memory (a player behind a sign-in may), the sound the tab loaded for it.
