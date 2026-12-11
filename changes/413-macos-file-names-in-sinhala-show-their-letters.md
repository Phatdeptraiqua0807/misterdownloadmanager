### Fixed

- macOS: file names in Sinhala show their letters instead of boxes on every Mac. On a Mac with one of macOS's downloadable fonts that has a newer Sinhala letter (November India), the system named that font for the script, MDM couldn't find it among the installed ones, and no font was left for Sinhala. MDM now uses the Sinhala font that comes with macOS (Sinhala Sangam MN) by name, as it does for Khmer and Lao ([#1592](https://github.com/anefzaoui/misterdownloadmanager/issues/1592)).
