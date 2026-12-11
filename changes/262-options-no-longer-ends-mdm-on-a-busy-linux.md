### Fixed

- **Options no longer ends MDM on a busy Linux computer** ([#2094](https://github.com/anefzaoui/misterdownloadmanager/issues/2094)): when the graphics driver couldn't get a new window ready at once, as happens now and then on a busy computer, opening **Options** (or any other dialog) ended MDM with *the user callback was never called*. The dialog now waits and opens a moment later.
