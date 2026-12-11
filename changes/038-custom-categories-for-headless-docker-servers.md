### Added

- **Custom categories for headless / Docker servers:** set `MDM_CATEGORIES` (or `--categories`) to a comma-separated list of custom categories (`Name`, `Name:EXT1 EXT2`, `Name::/dir`, or `Name:EXT1:/dir`). Existing custom categories are updated rather than duplicated, built-in names are skipped, and categories removed from the list stay in the saved settings.
