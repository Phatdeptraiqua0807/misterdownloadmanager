### Fixed

- **macOS: a window brought forward again comes up alone** ([#1825](https://github.com/anefzaoui/misterdownloadmanager/issues/1825); thanks to [@NabilNewaz](https://github.com/NabilNewaz)). The browser sending an address whose Download File Info is open already (and a progress window or an update notice brought to the front) activated all of MDM, so the main window came up in front of the browser too. Such a window now comes forward the way a new Download File Info does, by itself.
