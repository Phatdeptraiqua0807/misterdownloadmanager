### Fixed

- Linux: downloads to an NTFS drive (a Windows disk mounted with the kernel's `ntfs3` driver) no longer stand at 0% while the whole computer slows down. A large download's file is made at its full size before the first byte, and `ntfs3` filled all of it with zeros first: 30 GB of zeros for a 30 GB file, written before the download moved, while every other program waited on the disk. MDM now marks the file sparse there, as it already did on Windows, and it starts at once: a 30 GB download to an NTFS hard disk went from 0% after a minute to more than half done in 30 seconds.
