### Fixed

- MediaFire: a download taken from the browser and resumed later (after a pause, a broken connection or a night) goes on instead of failing with *the server sent a web page instead of the file*. MediaFire's download addresses last only a few hours, and an expired one leads to a MediaFire page; MDM now asks the file's MediaFire page for today's address and goes on from where it stopped. A MediaFire file page's link (`mediafire.com/file/…`) added by hand downloads the file ([#952](https://github.com/anefzaoui/misterdownloadmanager/issues/952)).
