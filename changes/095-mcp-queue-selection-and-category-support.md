### Added

- **MCP queue selection and category support:** `start_queue` and `stop_queue` in the MCP server can now target a specific download queue by name (`queue`), or default to the main queue when omitted. `add_download` also supports optional `queue` (for queuing into a specific queue) and `category` (to route downloads by category key).
