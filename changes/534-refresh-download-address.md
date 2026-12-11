### Fixed

- **Refresh download address** opens the page you started the download from in the browser, where for most downloads it opened the site's home page: the browser sends only the site's address with a download (its Referer, as the page's referrer policy cuts it). The browser extension now hands MDM the page itself, kept with the download, and **File Properties** shows it as the page the file was obtained from. Downloads added before it keep opening their Referer ([#607](https://github.com/anefzaoui/misterdownloadmanager/issues/607)).
