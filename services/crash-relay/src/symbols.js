// Stacks checked against the release they claim to come from. CI publishes, beside each release's
// symbols, a small index of its programs' functions (tools/installer/symbols.py):
//
//   MisterDownloadManager-<version>-functions-<platform>.json
//   { "schema": 1, "version", "platform",
//     "modules": { "<file name>": { "ranges": base64(u32 LE start,end pairs, sorted),
//                                   "names": base64(u32 LE FNV-1a hashes of trimmed names, sorted) } } }
//
// A frame in one of MDM's own programs must fall inside one of its functions, and the function
// it names must be one of the release's. Frames in other modules (the system's) keep only their
// module and offset. A version without an index isn't a release: its reports are held, not posted.

import { fnv1a32 } from './names.js';
import { checkSignatureShape, Refused } from './validate.js';

const memory = new Map();

/** The symbol zips' platform names (release.yml). */
export function platformOf(os, arch) {
  const table = {
    Windows: { x86_64: 'windows-x64', aarch64: 'windows-arm64', x86: 'windows-x86' },
    Linux: { x86_64: 'linux-x86_64', aarch64: 'linux-arm64' },
    macOS: { x86_64: 'macos-x86_64', aarch64: 'macos-arm64' },
  };
  return table[os]?.[arch] ?? null;
}

export function indexUrl(repo, version, platform) {
  return `https://github.com/${repo}/releases/download/v${version}/MisterDownloadManager-${version}-functions-${platform}.json`;
}

function u32s(b64) {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return new Uint32Array(bytes.buffer, 0, Math.floor(bytes.length / 4));
}

/** An index made ready to search. */
export function parseIndex(json) {
  if (json?.schema !== 1 || typeof json.modules !== 'object') throw new Error('bad index');
  const modules = new Map();
  for (const [name, m] of Object.entries(json.modules)) {
    modules.set(name, { ranges: u32s(m.ranges), names: u32s(m.names) });
  }
  return { version: json.version, platform: json.platform, modules };
}

/**
 * The release's index, from memory, KV (`INDEX`), or the release itself. null: no such release.
 * A miss is remembered in memory only: a flood of made-up versions writes nothing.
 */
export async function loadIndex(env, version, platform, fetchImpl = fetch) {
  const key = `index:${version}:${platform}`;
  if (memory.has(key)) return memory.get(key);
  let text = await env.INDEX.get(key);
  if (text === null) {
    const r = await fetchImpl(indexUrl(env.REPO, version, platform), { redirect: 'follow' });
    if (r.status === 404) {
      if (memory.size > 500) memory.clear();
      memory.set(key, null);
      return null;
    }
    if (!r.ok) throw new Error(`index: HTTP ${r.status}`);
    text = await r.text();
    // Once per release and platform.
    await env.INDEX.put(key, text, { expirationTtl: 30 * 86400 });
  }
  const index = parseIndex(JSON.parse(text));
  memory.set(key, index);
  return index;
}

export function clearMemory() {
  memory.clear();
}

function inRanges(ranges, off) {
  // ranges: start0, end0, start1, end1… sorted by start; a return address may sit at the end.
  let lo = 0;
  let hi = ranges.length / 2 - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const s = ranges[mid * 2];
    const e = ranges[mid * 2 + 1];
    if (off < s) hi = mid - 1;
    else if (off > e) lo = mid + 1;
    else return true;
  }
  return false;
}

function hasName(names, h) {
  let lo = 0;
  let hi = names.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (names[mid] === h) return true;
    if (names[mid] < h) lo = mid + 1;
    else hi = mid - 1;
  }
  return false;
}

/** Check a validated report's frames against the index; returns its frames as they'll be shown. */
export function checkFrames(index, report) {
  const frames = report.frames.map((f, i) => {
    const m = index.modules.get(f.module);
    if (!m) return { module: f.module, offset: f.offset };
    if (!inRanges(m.ranges, f.offset)) throw new Refused(`frames[${i}]: not in a function of ${f.module}`);
    if (f.function !== undefined && !hasName(m.names, fnv1a32(f.function))) {
      throw new Refused(`frames[${i}]: not a function of this release`);
    }
    return { ...f, own: true };
  });
  checkSignatureShape(report.kind, report.signature, frames);
  return frames;
}
