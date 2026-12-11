### Fixed

- A save cut short by a crash or a power cut no longer leaves its temporary file in MDM's data folder for good (a hidden `.downloads.json.….craft_tmp` and the like, beside the list): MDM removes those that are at least an hour old when it starts. The saved files were never damaged by it, only the leftover stayed. A file MDM saves over also keeps more of the original: on Windows its hidden and system marks and its creation date, on macOS its extended attributes, on Linux and macOS its group.
