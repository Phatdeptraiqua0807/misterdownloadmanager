# Review checklist

What to check in a pull request, by what its diff touches. Check only the items a diff
triggers; most PRs trigger a few. The reviewer reads this file from `main`, never from the PR
under review. A PR that changes this file, CI workflows, tests or the verify skill
(`.claude/skills/verify`) is reviewed against `main`'s copy, and more strictly.

An item is added when the same kind of miss has shown up in two pull requests and can be seen
from a diff. Items that stop earning their place are removed.

## Every PR

- [ ] It was run the way a user runs it, as the verify skill says, and the PR says how
      (`Verified:`) and what wasn't (`Not verified:`).
- [ ] ROADMAP.md moves its item; CHANGELOG.md says what changed for users, in public-safe words.
- [ ] Every visible change has screenshots (light, dark, de, ar).
- [ ] The review and the merge are for the same commit (merge with that commit's SHA).
- **Triggered by:** a new feature or a new thing users can do.
  - [ ] It has its own issue (an existing one reused, never a duplicate), linked from the PR.
  - [ ] README.md (its feature list), the website (the feature's page or help, translated) and
        the docs under `docs/` describe it, in the same PR.

## Files and paths

- **Triggered by:** a path built from anything a server, page, file, torrent or yt-dlp sent
  (names, ids, format ids, titles), joined to a folder.
  - [ ] Only a plain file name gets through: no `/`, `\`, `..`, drive letters or device names,
        on Windows as well as Linux and macOS. Prefer matching a folder's own entries by exact
        name over building a name to open.
- **Triggered by:** removing, replacing or renaming a file.
  - [ ] It can only touch a file MDM made for this download. What if the file is the user's
        finished one, is open, or changed since?

## Translations

- **Triggered by:** a new or changed user-visible text in the app.
  - [ ] It goes through `crate::i18n`; `tools/i18n/extract.py` was run and the catalogs carry it.
- **Triggered by:** a change under `extension/` that adds or renames a text.
  - [ ] `en/messages.json`, the catalogs and every `extension/_locales/*/messages.json` agree:
        `python tools/extension/locales.py` leaves no diff.
- **Triggered by:** a diff to any non-English `i18n/*.tsv`.
  - [ ] It only adds the PR's own new rows (marked `#, machine` when machine-made), or changes
        rows the PR is about (a translation fix); it never removes or rewrites another row, and
        a new row never carries the English text as its "translation". After a merge of `main`,
        compare each catalog with `main`'s: rows `main` has must still be there.

## Windows and their sizes

- **Triggered by:** a window's or dialog's size, frame, title bar or scale code.
  - [ ] The size is measured on the real window, not only worked out: check a theme that draws
        its own title bar as well as Classic, at more than 100% display scale, and on Windows 10
        frames if the code differs by version.

## Merges and conflicts

- **Triggered by:** a merge of `main` into a branch with conflicts.
  - [ ] Only CHANGELOG.md and ROADMAP.md are resolved by keeping both sides; code conflicts are
        resolved by hand, compared with `main`, and CI compiles the result before the merge.

## Tests

- **Triggered by:** a new or changed test that waits on time, a process or the network.
  - [ ] It doesn't pass by luck: no fixed sleeps, a margin that holds on a slow CI runner, and it
        was run several times. A flaky test is fixed or removed with the reason, never retried.

## CI scope

- **Triggered by:** a diff that adds a file the website's build reads, or changes a workflow's
  `paths` / `paths-ignore`.
  - [ ] A website-only change still runs none of the app's CI (the Windows, Linux and macOS
        builds): what only the site uses lives under `tools/website/` or is in `ci.yml`'s
        `paths-ignore` and `pages.yml`'s `paths` (`tools/security/tests/test_ci_paths.py` checks
        the build's imports).
- **Triggered by:** a diff where a crate reads a new file from outside its own folder
  (`include_str!`, `include_bytes!`, `build.rs`, a test opening a file), adds a folder or a kind
  of file, or changes `tools/ci/`.
  - [ ] What CI runs is decided by `tools/ci/affected.py` (Chromium's `gn analyze` idea: changed
        files, then the crates that own or read them, then every crate depending on those; a
        file no rule knows runs everything). A new file a crate reads is mapped to that crate in
        its `RULES`, a new folder is classified, and `tools/ci/tests` passes (it checks every
        tracked file and every such read). A pull request is judged by `main`'s copy of the
        analyzer; a change to it, a workflow or a root file runs everything.

## Supply chain

- **Triggered by:** a diff that touches build or tool configs (`*.config.*`, `package.json`
  scripts), test bootstrap files (`conftest.py`), fonts, pictures or other binary assets, editor
  task files (`.vscode/`), CI workflows, or `tools/security/` (the scan, its indicators and its
  allowlist).
  - [ ] Each such file was read whole, including the ends of long lines: nothing runs on install,
        when a folder opens or from an encoded string, and an asset is the format its name says.
  - [ ] The supply-chain scan passed, and each line the PR adds to `tools/security/allowlist.txt`
        says why it is safe, and was checked to be.

## Outside contributions

- **Triggered by:** a PR from outside the maintainers that touches `.github/`, build scripts,
  `Cargo.toml`, a test's expectations, this file or the verify skill.
  - [ ] Read every line; nothing reaches the network, secrets or the release, and no check got
        looser. Its code runs only in CI or on the Linux test machine.
