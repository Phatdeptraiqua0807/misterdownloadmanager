### Fixed

- **A file name shortened to fit its folder stays in that folder, and never becomes a Windows device name** ([#2933](https://github.com/anefzaoui/misterdownloadmanager/pull/2933); thanks to [@m4madturk](https://github.com/m4madturk)): a name that shortening would leave empty (one starting with a long run of dots) is saved as `download`, its extension kept, instead of pointing at the folder itself, and a name cut down to a device name such as `CON` or `COM1` gets a `_` in front, as such names already did before shortening.
