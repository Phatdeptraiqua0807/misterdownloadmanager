### Fixed

- Less memory during fast downloads to a disk that can't keep up: what waits in memory for the disk now stays within its 256 MB limit as allocated, not only as counted. A 4 GB download from a fast server took up to 967 MB in 0.5.2; it now takes 523 MB with the window open (235 MB of it the window's own) and 307 MB from the command line. Each piece received waits in a buffer of its own fixed size, and goes to the disk as it is, without being copied into a larger one first.
