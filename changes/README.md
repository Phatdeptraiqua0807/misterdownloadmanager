# Changes for the next release

Each file here is one change users will see in the next release, written exactly as its line in
[CHANGELOG.md](../CHANGELOG.md) will read, under its section's heading:

```markdown
### Fixed

- **A short title** ([#123](https://github.com/anefzaoui/misterdownloadmanager/issues/123)): what
  changed, for users.
```

One change per file, named after the pull request's branch (`fix-video-names.md`). The sections
are Added, Changed, Deprecated, Removed, Fixed and Security; within one, entries follow their
files' names. A release moves them into its section of CHANGELOG.md and deletes them.

How to add one: [CONTRIBUTING.md](../CONTRIBUTING.md#changelog-entries). The tool:
`python tools/release/changelog.py` (`new`, `check`, `show`, `release`).
