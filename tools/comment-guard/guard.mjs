// Finds comments that try to make a reader run a program from the internet: "paste this into
// PowerShell" lures (a download piped into Invoke-Expression or a shell), encoded commands,
// Windows' own programs used as downloaders, and password-protected "fix" archives. Spam accounts
// post such comments under bug reports, dressed up as a fix for the reported problem.
//
// Used by .github/workflows/comment-guard.yml on every new or edited comment, issue and discussion
// from outside the maintainers. It must not fire on ordinary help (a winget or apt command, a path,
// a log), so every rule needs two signs together, or one that has no innocent use.
// Tests: node --test tools/comment-guard/test/

// Leave out the characters shells ignore inside a word (PowerShell's backtick, cmd's caret) and
// zero-width ones, so i`e`x and i^e^x read as iex. Lowercase, one space for any run of spaces.
export function normalize(text) {
  return String(text ?? '')
    .replace(/[\u200b-\u200d\u2060\ufeff]/g, '')
    .replace(/[`^]/g, '')
    .toLowerCase()
    .replace(/\s+/g, ' ');
}

const RUN = [
  /\biex\b/,
  /\binvoke-expression\b/,
  /\[scriptblock\]::create/,
  /\|\s*(?:ba|z|da)?sh\b/,
  /\b(?:ba|z)?sh\s+<\(/,
  /\b(?:ba|z)?sh\s+-c\s+["']?\$\(/,
];

const FETCH = [
  /\birm\b/,
  /\biwr\b/,
  /\binvoke-restmethod\b/,
  /\binvoke-webrequest\b/,
  /\bdownloadstring\b/,
  /\bdownloaddata\b/,
  /\bnet\.webclient\b/,
  /\bstart-bitstransfer\b/,
  /\bcurl\b/,
  /\bwget\b/,
];

// How far apart (in characters) the run and the download may be to count as one command.
const REACH = 160;

function near(text, a, b, reach = REACH) {
  for (const ra of a) {
    const ga = new RegExp(ra.source, 'g');
    for (let m; (m = ga.exec(text)); ) {
      const lo = Math.max(0, m.index - reach);
      const window = text.slice(lo, m.index + m[0].length + reach);
      if (onlyKnownInstallers(window)) continue;
      for (const rb of b) {
        const hit = rb.exec(window);
        if (hit) return { at: m.index, excerpt: excerptAt(text, Math.min(m.index, lo + hit.index)) };
      }
    }
  }
  return null;
}

// The official one-line installers people quote when they help each other build or set up tools.
// A command whose every address is one of these is not a lure; a lure hides its address (built
// from pieces, as in "ex{0}mple" -f "a") or names another one, so it is still caught.
const KNOWN_INSTALLERS = [
  /^get\.scoop\.sh$/,
  /^sh\.rustup\.rs$/,
  /^raw\.githubusercontent\.com\/homebrew\/install\//,
  /^astral\.sh\/uv\//,
  /^bun\.sh\/install/,
  /^deno\.land\/install/,
  /^win\.rustup\.rs/,
];

function onlyKnownInstallers(window) {
  // Addresses with or without their scheme (irm get.scoop.sh | iex).
  const urls = window.match(/(?:https?:\/\/)?(?:[a-z0-9-]+\.)+[a-z]{2,}(?:\/[^\s)>"'|;]*)?/g) || [];
  if (urls.length === 0) return false;
  return urls.every((u) => {
    const rest = u.replace(/^https?:\/\//, '');
    return KNOWN_INSTALLERS.some((k) => k.test(rest));
  });
}

function excerptAt(text, at) {
  return text.slice(Math.max(0, at - 20), at + 100).trim();
}

const RULES = [
  {
    id: 'download-and-run',
    why: 'downloads something from the internet and runs it',
    test: (t) => near(t, RUN, FETCH),
  },
  {
    id: 'encoded-command',
    why: 'runs a hidden (encoded) PowerShell command',
    test: (t) => {
      const m = /\bpowershell(?:\.exe)?\b[^\n]{0,80}?\s-e(?:nc|ncodedcommand|c)?\s+[a-z0-9+/=]{40,}/.exec(t)
        || /frombase64string[^\n]{0,200}?\b(?:iex|invoke-expression)\b|\b(?:iex|invoke-expression)\b[^\n]{0,200}?frombase64string/.exec(t);
      return m && { at: m.index, excerpt: excerptAt(t, m.index) };
    },
  },
  {
    id: 'windows-downloader',
    why: "uses one of Windows' own programs to fetch and run code",
    test: (t) => {
      const m = /\bmshta(?:\.exe)?\s+["']?(?:https?:|vbscript:|javascript:)/.exec(t)
        || /\bcertutil(?:\.exe)?\s[^\n]{0,60}-urlcache\b/.exec(t)
        || /\bbitsadmin(?:\.exe)?\s[^\n]{0,60}\/transfer\b/.exec(t)
        || /\bregsvr32(?:\.exe)?\s[^\n]{0,60}\/i:\s*https?:/.exec(t)
        || /\brundll32(?:\.exe)?\s[^\n]{0,60}javascript:/.exec(t)
        || /\bmsiexec(?:\.exe)?\s[^\n]{0,40}\/(?:i|package)\s*["']?https?:/.exec(t);
      return m && { at: m.index, excerpt: excerptAt(t, m.index) };
    },
  },
  {
    id: 'char-built-command',
    why: 'builds a hidden command from character codes',
    test: (t) => {
      const m = /(?:\[char\]\s*0?x?[0-9a-f]+\s*[+,]\s*){6,}/.exec(t);
      return m && { at: m.index, excerpt: excerptAt(t, m.index) };
    },
  },
  {
    id: 'locked-archive',
    why: 'links a password-protected archive to download and open',
    test: (t) => {
      const link = /https?:\/\/(?!(?:www\.)?github\.com\/anefzaoui\/)[^\s)>"']+\.(?:zip|rar|7z)\b/.exec(t)
        // A file on a file host (its download page, not the host's other pages).
        || /https?:\/\/(?:www\.)?(?:mediafire\.com\/(?:file|download|folder)\/|mega\.nz\/(?:file|folder|#)|gofile\.io\/d\/|pixeldrain\.com\/[ul]\/|anonfiles\.com\/\w|transfer\.sh\/\w|files\.catbox\.moe\/\w|cdn\.discordapp\.com\/attachments\/)[^\s)>"']*/.exec(t);
      if (!link) return null;
      const pass = /\b(?:pass(?:word)?|pwd|pw)\s*[:=]\s*\S+/.exec(t);
      return pass && { at: link.index, excerpt: excerptAt(t, link.index) };
    },
  },
];

// The first rule a text breaks: { rule, why, excerpt }, or null for a harmless text.
export function findLure(text) {
  const t = normalize(text);
  for (const rule of RULES) {
    const hit = rule.test(t);
    if (hit) return { rule: rule.id, why: rule.why, excerpt: hit.excerpt };
  }
  return null;
}

// Who is never checked: the maintainers and the project's own automation.
export const TRUSTED = new Set(['OWNER', 'MEMBER', 'COLLABORATOR']);

export function isTrusted(user, association) {
  if (TRUSTED.has(association)) return true;
  return !!user && (user.type === 'Bot' || /\[bot\]$/.test(user.login || ''));
}

export const MARKER = '<!-- mdm:comment-guard -->';

// The note posted where a lure was found. Kept plain: the reader may be the person the lure was
// aimed at, worried about a crash, in any language.
export function warning(kind, why) {
  const what = kind === 'comment'
    ? 'A comment here was hidden automatically'
    : 'This post was flagged automatically';
  return [
    `⚠️ **${what}: it asks you to run something that ${why}.** Please don't run it.`,
    '',
    "Mister Download Manager never needs a command like that, a downloaded \"fix\" or a password-protected archive to solve a problem. Real fixes come as a new version from https://github.com/anefzaoui/misterdownloadmanager/releases or from MDM's own update check.",
    '',
    'If you already ran it: disconnect this computer from the internet, run a full scan in Windows Security (or your antivirus), and from another device change the passwords you saved in your browser, starting with your email.',
    '',
    MARKER,
  ].join('\n');
}
