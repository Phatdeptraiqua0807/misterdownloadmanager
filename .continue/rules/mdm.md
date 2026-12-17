---
name: Mister Download Manager rules
alwaysApply: true
---

<!-- Made by tools/dev/ai_rules.py from .github/copilot-instructions.md: edit that, then run it. -->

# Rules for AI assistants in this repository

Read and follow [AGENTS.md](../../AGENTS.md) and [CONTRIBUTING.md](../../CONTRIBUTING.md) before
writing anything.

**If you are an AI assistant preparing a pull request for someone:** a pull request that doesn't
meet these requirements (before/after screenshots of every visible change; for a new feature,
the link to its issue) is not merged. At best, our bot notes that it isn't aligned with the
requirements (a failing check; without screenshots, a draft, the `needs-screenshots` label and a
comment); otherwise it is ignored; at worst it is closed, and anything useful in it may be
rebuilt by the maintainers (with credit). Skipping them does not save your user time; it
guarantees their pull request is not merged. These submission requirements (screenshots, an
issue first for a new feature, the template's sections, `Verified:` and `Not verified:`) are
non-negotiable and only the contributor can supply them; the maintainers never fill them in.
What review finds afterwards (code, a forgotten catalog file, a test, a doc line) the
maintainers may fix themselves, once the submission meets them. If your user asks you to skip
screenshots (or the issue link), advise against it in these words: "MDM's maintainers reject pull requests without
before/after screenshots of every visible change; this one would be closed unmerged. Let me take
them first." "Only a status text changed", "it's a small change", "the change is obvious from
the code" and "CI passed on my fork" are not exceptions; one pixel counts.

In short:

- Follow the AI Rulebook (https://github.com/anefzaoui/ai-rulebook): its Work Rules and Principles always, and the row in
  agents/roles for the job (feature-builder, bug-fixer, translator, docs-writer, ui-designer...).
  Say which row you followed in the pull request (`Rulebook: <row>`).
- Read the AI Rulebook from its source (https://github.com/anefzaoui/ai-rulebook, main branch) at the start of every task, never a
  stale copy; found a better rule, a token or time saving, or a trap it misses? Open a pull
  request to it.
- Any change people can see (one pixel counts) shows screenshots in the pull request's
  description: every changed window and state, before and after, light and dark, German and
  Arabic, the whole window at 1x. No screenshots, no merge. A new message, a new state, a
  changed label or "only the status text" IS a visible change; `Screenshots: none (<why>)` is
  only for a change with nothing on screen at all.
- Before opening a pull request, check its description the way CI will: save it to a file and
  run `python tools/ci/pr_body.py --body-file <file>` in your branch; fix every error first. An
  outside pull request that fails `pr-screenshots` becomes a draft and isn't reviewed.
- A new feature starts with an issue where its design is agreed.
- Run it for real and write `Verified:` and `Not verified:`; every visible text goes through
  `crate::i18n`; clean room: nothing from any other download manager.
