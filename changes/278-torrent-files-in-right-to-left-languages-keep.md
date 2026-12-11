### Fixed

- **Torrent files in right-to-left languages keep file names in left-to-right order** ([#2197](https://github.com/anefzaoui/misterdownloadmanager/issues/2197)): in Arabic and other right-to-left interface languages, a file name starting or ending with punctuation (such as `_CON.txt`) was reordered visually as `CON.txt_` in **Torrent files**, the progress window's **Files** tab and **Zip preview**. File names and paths in those tables are now isolated as left-to-right runs only when drawn, leaving file icons, screen-reader labels and copied text untouched.
