#!/usr/bin/env node
// A release's name and notes for the Play Console, written beside the release's files:
//
//   release-name.txt   "0.6.0 (1234567)": versionName (versionCode), the Console's release name
//   release-notes.txt  <en-US>…</en-US>: what changed, from CHANGELOG.md, within Play's 500
//                      characters
//
//   node tools/android/release-meta.mjs --out <dir> [--version-name 0.6.0] [--version-code 1234567]
//
// The notes come from CHANGELOG.md, the same notes the desktop's GitHub releases are made of:
// the section of this version (`## [0.6.0]`; a pre-release `0.6.0-pre.1` takes 0.6.0's, then
// `## [Unreleased]`), its Android entries when it has any, else all of them, each as its bold
// title ("- An Android app"). Whole lines only, nothing cut mid-word. CHANGELOG.md is public
// already, so nothing here is more than it says.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { ROOT, gitVersionCode, workspaceVersion } from "./toolchain.mjs";

/** Play's limit for one language's release notes. */
const PLAY_LIMIT = 500;
// The Play edition refuses YouTube and its video hosts (crates/remote/src/edition.rs).
// Its bundled yt-dlp changes are omitted from the store notes as well.
const PLAY_EXCLUDED = /\b(?:youtube|youtu\.be|googlevideo\.com|(?:built[- ]in|bundled)\s+yt-dlp)\b/i;

/** The lines of CHANGELOG.md's section for `version`, and which heading it was. */
export function changelogSection(text, version) {
  const base = version.replace(/-.*$/, "");
  const lines = text.split(/\r?\n/);
  for (const name of [...new Set([version, base]), "Unreleased"]) {
    const start = lines.findIndex((l) => l.trim().toLowerCase().startsWith(`## [${name.toLowerCase()}]`));
    if (start < 0) continue;
    let end = lines.findIndex((l, i) => i > start && /^## /.test(l));
    if (end < 0) end = lines.length;
    return { heading: name, lines: lines.slice(start + 1, end) };
  }
  return null;
}

/** A changelog entry as one plain line: its bold title, or its first sentence. */
export function entryTitle(entry) {
  const plain = (s) =>
    s
      .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1") // links → their text
      .replace(/[*_`]/g, "")
      .replace(/\s*\((?:#\d+|[^()]*#\d+[^()]*)\)/g, "") // (#123), ([#1](…), [#2](…))
      .replace(/\s+/g, " ")
      .trim();
  const bold = entry.match(/^\*\*(.+?)\*\*/);
  const title = bold ? plain(bold[1]) : plain(entry).split(/(?<=[.!?])\s/)[0];
  return title.replace(/[:.]\s*$/, "");
}

/** The section's top-level entries (`- ` at the start of a line, with their wrapped lines). */
export function entries(sectionLines) {
  const out = [];
  let android = false;
  for (const line of sectionLines) {
    if (/^###\s/.test(line)) {
      android = /android/i.test(line);
      continue;
    }
    if (/^- /.test(line)) out.push({ text: line.slice(2), android });
    else if (/^\s+\S/.test(line) && out.length) out.at(-1).text += ` ${line.trim()}`;
  }
  return out;
}

/** The notes' text (bullets, at most PLAY_LIMIT characters) for `version`. */
export function releaseNotes(changelog, version) {
  const section = changelogSection(changelog, version);
  if (!section) return { heading: null, notes: "- Fixes and improvements" };
  const all = entries(section.lines);
  const androidOnes = all.filter((e) => e.android || /\bandroid\b/i.test(e.text));
  const kept = [];
  for (const { text } of androidOnes.length ? androidOnes : all) {
    if (PLAY_EXCLUDED.test(text.replace(/[*_`]/g, ""))) continue;
    const line = `- ${entryTitle(text)}`;
    if ([...kept, line].join("\n").length <= PLAY_LIMIT) kept.push(line);
  }
  return { heading: section.heading, notes: kept.length ? kept.join("\n") : "- Fixes and improvements" };
}

export function writeReleaseMeta({ out, versionName, versionCode }) {
  const changelog = fs.readFileSync(path.join(ROOT, "CHANGELOG.md"), "utf8");
  const { heading, notes } = releaseNotes(changelog, versionName);
  fs.mkdirSync(out, { recursive: true });
  const name = `${versionName} (${versionCode})`;
  fs.writeFileSync(path.join(out, "release-name.txt"), `${name}\n`);
  fs.writeFileSync(path.join(out, "release-notes.txt"), `<en-US>\n${notes}\n</en-US>\n`);
  console.log(`release-name.txt: ${name}`);
  console.log(`release-notes.txt: ${notes.length} characters, from CHANGELOG.md's ${heading ? `[${heading}]` : "(no section)"}`);
  return { name, notes };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const argv = process.argv.slice(2);
  const arg = (name) => {
    const i = argv.indexOf(name);
    return i >= 0 ? argv[i + 1] : undefined;
  };
  const out = arg("--out");
  if (!out) {
    console.error("usage: node tools/android/release-meta.mjs --out <dir> [--version-name X] [--version-code N]");
    process.exit(2);
  }
  const versionCode = Number(arg("--version-code") ?? gitVersionCode());
  if (!versionCode) {
    console.error("no versionCode: no git history, and no --version-code");
    process.exit(1);
  }
  writeReleaseMeta({ out: path.resolve(out), versionName: arg("--version-name") ?? workspaceVersion(), versionCode });
}
