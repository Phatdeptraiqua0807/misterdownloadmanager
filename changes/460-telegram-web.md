### Fixed

- **Telegram Web:** a file downloaded from web.telegram.org stays with the browser instead of going to MDM, where it sat at 0 % with *the server answered 302 Found*. Telegram Web makes its downloads in the page itself (its service worker puts the file together from Telegram's encrypted pieces), under an address that is nothing outside the browser ([#1345](https://github.com/anefzaoui/misterdownloadmanager/issues/1345)).
