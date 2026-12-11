### Fixed

- **Browser add-on: another extension's downloads keep their names in MDM** ([#2896](https://github.com/anefzaoui/misterdownloadmanager/issues/2896)): in Chrome, Edge and the other Chromium browsers, a file another extension downloads under a name of its own (a slide saver naming each slide, for example) was saved by MDM under the name its address gives once MDM's add-on took it. MDM now saves it under the name that extension asked for (without its folder, as for any name).
