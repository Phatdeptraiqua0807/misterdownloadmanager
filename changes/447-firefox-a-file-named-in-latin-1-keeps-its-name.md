### Fixed

- **Firefox: a file named in Latin-1 keeps its name.** A server that names a file in its answer's extended form in ISO-8859-1 (`filename*=ISO-8859-1'fr'caf%E9.pdf`) beside a plain `filename="fallback.pdf"` gave MDM `fallback.pdf` when the Firefox add-on took the download; it now gives `café.pdf`, as the download itself names it. A character set the add-on can't read, or a name that isn't encoded as it says, still falls back to the plain name ([#2295](https://github.com/anefzaoui/misterdownloadmanager/issues/2295); thanks to [@zhiwuyazhe-fjr](https://github.com/zhiwuyazhe-fjr)).
