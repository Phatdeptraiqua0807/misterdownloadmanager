### Fixed

- A download that gets a web page where a file was expected (a server's "The requested URL was rejected", a sign-in page) now stops with "the server sent a web page instead of the file" instead of saving that page under the file's name and calling it complete. MDM knows a file was expected from the type the browser had for it, or from a file's name (.doc, .pdf, .zip, .mp4...); a page the browser saved as one, a `.html` link, and a server's own name for what it sends are downloaded as before (part of [#533](https://github.com/anefzaoui/misterdownloadmanager/issues/533)).
