### Fixed

- Proxy auto-config: a script's answer is kept for the address it was given, not for its host, so a script that sends `/downloads/` one way and the rest another is followed; and an https address reaches the script as `https://host:port/`, with no path or query, as browsers hand it one (thanks to [@riyazalsodie](https://github.com/riyazalsodie)).
