### Added

- **MCP `stop_queue` tool:** AI assistants using the MCP server can now stop the main download queue via `stop_queue`, matching the existing `start_queue` tool. The app's automation API also defaults `action: "start_queue"` and `"stop_queue"` to the main queue when no queue name is specified.
