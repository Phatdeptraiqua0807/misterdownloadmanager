### Fixed

- **A download a server refuses (403) is asked again the way a browser asks for a video**: when a download that came with its page or referrer is refused, MDM asks once more with the `Sec-Fetch-*` headers a browser sends for a video on that page, and through its browser-like connection if that is refused too; a video look-up refused the same way is tried once more with them (thanks to [@yunusbayrak](https://github.com/yunusbayrak), [#2294](https://github.com/anefzaoui/misterdownloadmanager/pull/2294)).
