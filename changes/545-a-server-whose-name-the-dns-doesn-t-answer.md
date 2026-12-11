### Fixed

- A server whose name the DNS doesn't answer in time is now reported as not found (**could not be found: no connection, or a network that blocks it**), not as a server that **did not answer in time**: the server was never asked. The name lookup now ends before the 30 s a connection gets to open, which counts the lookup too; the system's DNS could take longer than that to give up.
