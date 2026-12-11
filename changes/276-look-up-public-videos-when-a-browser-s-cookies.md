### Fixed

- **Look up public videos when a browser's cookies are unreadable** (part of [#2254](https://github.com/anefzaoui/misterdownloadmanager/issues/2254); thanks to [@zhangkom](https://github.com/zhangkom)): when the browser chosen in **Options → Sites Logins** cannot provide its cookies, **Download video** retries the page once without them. If that also fails, the first error still explains what happened.
