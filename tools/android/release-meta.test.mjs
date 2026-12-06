import assert from "node:assert/strict";
import { test } from "node:test";
import { releaseNotes } from "./release-meta.mjs";

test("Play notes omit unsupported video references, including wrapped descriptions", () => {
  const changelog = `## [Unreleased]
### Android
- **Improved download notifications**
- **Updated the built-in \`yt-dlp\`** for a supported site
- **Improved video downloads**
  This change applies to YouTube.
- **Updated video link handling** for youtu.be links
- **Updated video streaming** from googlevideo.com
- **Fixed queue ordering**
`;
  assert.deepEqual(releaseNotes(changelog, "0.6.0-pre.1"), {
    heading: "Unreleased",
    notes: "- Improved download notifications\n- Fixed queue ordering",
  });
});

test("Play notes retain complete entries and skip ones that exceed the limit", () => {
  const first = "An Android change with a detailed title. ".repeat(7).trimEnd();
  const tooLong = "An Android change with more explanation. ".repeat(7).trimEnd();
  const changelog = `## [0.6.0]
### Android
- **${first}**
- **${tooLong}**
- **Fixed queue ordering**
`;
  assert.equal(
    releaseNotes(changelog, "0.6.0").notes,
    `- ${first.replace(/\.$/, "")}\n- Fixed queue ordering`,
  );
});

test("Play notes fall back to a generic line when Android changes are all ineligible", () => {
  const changelog = `## [Unreleased]
### Added
- **Desktop tray menu**
### Android
- **Bundled yt-dlp update**
`;
  assert.equal(releaseNotes(changelog, "0.6.0").notes, "- Fixes and improvements");
});
