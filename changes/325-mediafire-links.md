### Fixed

- **MediaFire links:** Link grabber and Download File Info learn a MediaFire file's name and size from MediaFire's public API (over https, even for a link pasted as `http://`) instead of loading its page, which the site's bot check watches: a package of many parts no longer loads every page before a byte comes down. A file MediaFire says doesn't exist shows as **Offline (404)**, and a MediaFire link's row carries its file's name from the start, where it showed `file` ([#2029](https://github.com/anefzaoui/misterdownloadmanager/issues/2029)).
