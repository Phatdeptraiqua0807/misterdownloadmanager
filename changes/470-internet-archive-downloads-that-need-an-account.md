### Fixed

- **Internet Archive downloads that need an account:** archive.org hands its downloads to its storage servers (`ia600100.us.archive.org`, …), and MDM dropped the browser's sign-in for archive.org at that step, so a file only signed-in people may download answered *403 Forbidden*. The sign-in now goes on to Internet Archive's own servers, as the browser's does, and to nothing else ([#1298](https://github.com/anefzaoui/misterdownloadmanager/issues/1298)).
