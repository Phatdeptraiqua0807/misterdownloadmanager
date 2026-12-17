"""Write the short rules every AI coding agent reads, each in the file its tool looks for, from
one text (.github/copilot-instructions.md is the source; AGENTS.md is the full version).

    python tools/dev/ai_rules.py          # write them
    python tools/dev/ai_rules.py --check  # exit 1 if one differs (CI, before a commit)
"""
import pathlib, sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
SOURCE = ROOT / ".github" / "copilot-instructions.md"
# (file, the tool that reads it, front matter or None)
TARGETS = [
    ("GEMINI.md", "Gemini CLI", None),
    ("QWEN.md", "Qwen Code", None),
    ("CONVENTIONS.md", "Aider (with .aider.conf.yml)", None),
    (".cursorrules", "Cursor (older)", None),
    (".cursor/rules/mdm.mdc", "Cursor; Grok Build reads it too",
     "---\ndescription: Mister Download Manager rules for AI assistants\nalwaysApply: true\n---\n\n"),
    (".grok/rules/mdm.md", "Grok Build", None),
    (".windsurfrules", "Windsurf (older)", None),
    (".windsurf/rules/mdm.md", "Windsurf", "---\ntrigger: always_on\n---\n\n"),
    (".clinerules", "Cline", None),
    (".roo/rules/mdm.md", "Roo Code", None),
    (".continue/rules/mdm.md", "Continue", "---\nname: Mister Download Manager rules\nalwaysApply: true\n---\n\n"),
    (".junie/guidelines.md", "JetBrains Junie", None),
    (".amazonq/rules/mdm.md", "Amazon Q Developer", None),
    (".kiro/steering/mdm.md", "Kiro", "---\ninclusion: always\n---\n\n"),
    (".rules", "Zed", None),
    (".augment-guidelines", "Augment", None),
    (".trae/rules/project_rules.md", "Trae", None),
    (".openhands/microagents/repo.md", "OpenHands", None),
]
# AGENTS.md (Codex, Copilot, Jules, Devin, Amp, Factory, opencode, Grok Build, Cursor and most
# others) and CLAUDE.md (Claude Code, Grok Build) are written by hand: the full rules.


def text_for(path: str, front: str | None) -> str:
    body = SOURCE.read_text(encoding="utf-8")
    depth = path.count("/")
    # The source sits one folder down (.github/): its links start "../".
    up = "../" * depth
    body = body.replace("](../", "](" + up)
    note = f"<!-- Made by tools/dev/ai_rules.py from .github/copilot-instructions.md: edit that, then run it. -->\n\n"
    return (front or "") + note + body


def main() -> int:
    check = "--check" in sys.argv
    bad = []
    for path, _tool, front in TARGETS:
        f = ROOT / path
        want = text_for(path, front)
        if check:
            if not f.is_file() or f.read_text(encoding="utf-8") != want:
                bad.append(path)
            continue
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text(want, encoding="utf-8", newline="\n")
    if not check:
        aider = ROOT / ".aider.conf.yml"
        aider.write_text("# Aider reads the project's rules for AI assistants (tools/dev/ai_rules.py).\nread: [AGENTS.md, CONVENTIONS.md]\n", encoding="utf-8", newline="\n")
    if bad:
        print("out of date (run python tools/dev/ai_rules.py):", ", ".join(bad))
        return 1
    print(("checked " if check else "wrote ") + str(len(TARGETS)) + " files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
