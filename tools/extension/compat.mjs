// The oldest browsers the add-on takes (manifest.json's minimum_chrome_version, manifest.firefox.json's
// strict_min_version: Chrome and Edge 109, Firefox ESR 115, the last of each on Windows 7, and the
// forks Windows 7 users run on them, Supermium, r3dfox, Thorium) and what the add-on may use there.
// Every extension API, JavaScript built-in, CSS or HTML feature newer than those browsers is listed
// below with how a use of it must fall back; checkCompat() reads every file of extension/ and
// returns each use that doesn't (tools/extension/test.mjs fails on any). The fallback is always
// the feature's own detection, never a browser's version: the forks report versions of their own.
//
// `guard` says what a use needs:
//   never     not at all (no fallback would keep it working);
//   try       inside a try block (where the feature is missing, the call or selector throws);
//   detect    its own feature test within the lines before it (`typeof x.f`, `if (x.f)`, `x?.f`);
//   supports  CSS: inside an @supports block (or, `fallback`, with that fallback rule in the sheet);
//   enhance   CSS: ignored where unknown and nothing lost (allowed, listed for the record).
// `at`: where the guard is checked when it isn't the match itself (the call a rule object goes to).
import { readFileSync, readdirSync } from "node:fs";

export const MIN = { chrome: 109, firefox: 115 };

// [name, chrome, firefox (null: none yet), kind, pattern, guard, extra]
export const FEATURES = [
  // ---- JavaScript built-ins ----
  ["Array.prototype.toSorted/toReversed/toSpliced", 110, 115, "js", /\.(?:toSorted|toReversed|toSpliced)\s*\(/, "never"],
  ["Array.prototype.with", 110, 115, "js", /\.with\(\s*-?\d/, "never"],
  ["Object.groupBy / Map.groupBy", 117, 119, "js", /\b(?:Object|Map)\.groupBy\b/, "never"],
  ["Promise.withResolvers", 119, 121, "js", /\bPromise\.withResolvers\b/, "never"],
  ["Promise.try", 128, 134, "js", /\bPromise\.try\b/, "never"],
  ["String.prototype.isWellFormed/toWellFormed", 111, 119, "js", /\.(?:isWellFormed|toWellFormed)\s*\(/, "never"],
  ["Set methods (union, intersection, ...)", 122, 127, "js", /\.(?:union|intersection|difference|symmetricDifference|isSubsetOf|isSupersetOf|isDisjointFrom)\s*\(/, "never"],
  ["Array.fromAsync", 121, 115, "js", /\bArray\.fromAsync\b/, "never"],
  ["Iterator helpers", 122, 131, "js", /\bIterator\.from\b|\.(?:keys|values|entries)\(\)\.(?:map|filter|take|drop|flatMap|reduce|toArray|forEach|some|every|find)\s*\(/, "never"],
  ["URL.canParse / URL.parse", 120, 115, "js", /\bURL\.(?:canParse|parse)\b/, "never"],
  ["RegExp.escape", 136, 134, "js", /\bRegExp\.escape\b/, "never"],
  ["RegExp v flag", 112, 116, "js", /(?:^|[=(,:!&|?{};]\s*)\/(?![*/])(?:\\.|\[(?:\\.|[^\]\\])*\]|[^/\n\\[])+\/[dgimsuy]*v[dgimsuy]*(?![\w$])|new RegExp\([^)]*,\s*["'`][a-z]*v[a-z]*["'`]/m, "never"],
  ["Intl.Segmenter", 87, 125, "js", /\bIntl\.Segmenter\b/, "detect", { test: /typeof Intl\.Segmenter|Intl\.Segmenter\s*\?|"Segmenter" in Intl/ }],
  ["Intl.DurationFormat", 129, 136, "js", /\bIntl\.DurationFormat\b/, "never"],
  ["AbortSignal.any", 116, 124, "js", /\bAbortSignal\.any\b/, "never"],
  ["Float16Array, Math.sumPrecise, Error.isError", 135, 129, "js", /\bFloat16Array\b|\bMath\.sumPrecise\b|\bError\.isError\b/, "never"],
  ["Uint8Array base64/hex", 140, 133, "js", /\bUint8Array\.from(?:Base64|Hex)\b|\.to(?:Base64|Hex)\(\)|\.setFrom(?:Base64|Hex)\(/, "never"],
  // ---- the page (content scripts and the popup) ----
  ["navigator.userActivation", 72, 120, "js", /\bnavigator\.userActivation\b/, "detect", { test: /navigator\.userActivation\s*&&|navigator\?\.userActivation|typeof navigator\.userActivation/ }],
  ["ARIA reflection (el.ariaLabel = ...)", 81, 119, "js", /\.aria[A-Z]\w*\s*=(?!=)/, "never"],
  ["Popover API (showPopover, hidePopover, togglePopover)", 114, 125, "js", /\.(?:showPopover|hidePopover|togglePopover)\s*\(/, "detect", { test: /typeof \w+\.(?:showPopover|hidePopover|togglePopover) !== "function"/ }],
  [":popover-open in a selector", 114, 125, "js", /["'`][^"'`]*:popover-open[^"'`]*["'`]/, "try"],
  [":has() in a selector", 105, 121, "js", /(?:matches|closest|querySelector(?:All)?)\(\s*["'`][^"'`]*:has\(/, "try"],
  ["CloseWatcher", 120, null, "js", /\bCloseWatcher\b/, "detect", { test: /typeof CloseWatcher|"CloseWatcher" in/ }],
  ["View transitions", 111, 144, "js", /\.startViewTransition\b/, "detect", { test: /\.startViewTransition\s*\?|typeof document\.startViewTransition/ }],
  ["setHTMLUnsafe / parseHTMLUnsafe / getHTML", 124, 123, "js", /\.(?:setHTMLUnsafe|getHTML)\(|Document\.parseHTMLUnsafe\b/, "never"],
  ["Element.moveBefore", 133, null, "js", /\.moveBefore\(/, "never"],
  ["caretPositionFromPoint", 128, 20, "js", /\.caretPositionFromPoint\(/, "detect", { test: /\.caretPositionFromPoint\s*\?|typeof document\.caretPositionFromPoint|caretPositionFromPoint\s*&&/ }],
  ["scheduler.yield / scheduler.postTask", 94, 142, "js", /\bscheduler\.(?:yield|postTask)\b/, "detect", { test: /globalThis\.scheduler|typeof scheduler|scheduler\?\./ }],
  ["navigator.userAgentData", 90, null, "js", /\buserAgentData\b/, "detect", { test: /\?\.userAgentData|userAgentData\s*\?\./ }],
  // ---- extension APIs ----
  ["action.setBadgeTextColor", 110, 63, "js", /\.setBadgeTextColor\(/, "detect", { test: /if \(\w+\.setBadgeTextColor\)/ }],
  ["action.openPopup", 127, 127, "js", /\.openPopup\(/, "detect", { test: /\.openPopup\s*\?|typeof \w+\.openPopup|\.openPopup\)/ }],
  ["sidePanel", 114, null, "js", /\.sidePanel\b/, "detect", { test: /\.sidePanel\s*\?|\.sidePanel\)|\.sidePanel &&/ }],
  ["offscreen", 109, null, "js", /\.offscreen\.\w+\(/, "detect", { test: /\.offscreen\s*\?|\.offscreen\)|\.offscreen &&/ }],
  ["runtime.getContexts", 116, 128, "js", /\.getContexts\(/, "detect", { test: /\.getContexts\s*\?|\.getContexts\)|\.getContexts &&/ }],
  ["storage.session.setAccessLevel", 102, null, "js", /\.setAccessLevel\(/, "detect", { test: /\.setAccessLevel\s*\?|\.setAccessLevel\)|\.setAccessLevel &&/ }],
  ["storage.*.getKeys", 130, 143, "js", /\.getKeys\(/, "detect", { test: /\.getKeys\s*\?|\.getKeys\)|\.getKeys &&/ }],
  ["userScripts", 120, 136, "js", /\.userScripts\.\w+\(/, "detect", { test: /\.userScripts\s*\?|\.userScripts\)|\.userScripts &&/ }],
  ["scripting.executeScript world: \"MAIN\" (Firefox)", 102, 128, "js", /\bworld:\s*["']MAIN["']/, "try"],
  ["scripting injectImmediately", 102, 130, "js", /\binjectImmediately\b/, "try"],
  ["cookies partitionKey (CHIPS)", 119, 94, "js", /\bpartitionKey:\s*\{/, "try"],
  ["declarativeNetRequest response header conditions", 128, 128, "js", /\bexcludedResponseHeaders\b|\bresponseHeaders:\s*\[\s*\{\s*header:/, "try", { at: /\.updateSessionRules\(/ }],
  ["permissions.addHostAccessRequest", 133, null, "js", /\.addHostAccessRequest\(/, "detect", { test: /\.addHostAccessRequest\s*\?|\.addHostAccessRequest\)|\.addHostAccessRequest &&/ }],
  // ---- CSS (popup.css, video.js's sheet) ----
  ["color-mix()", 111, 113, "css", /color-mix\(/, "supports", { block: /color-mix/ }],
  ["Relative colours (rgb(from ...))", 119, 128, "css", /\b(?:rgb|rgba|hsl|hsla|hwb|lab|lch|oklab|oklch|color)\(\s*from\b/, "supports", { block: /from/ }],
  ["lab(), lch(), oklab(), oklch()", 111, 113, "css", /\b(?:lab|lch|oklab|oklch)\(/, "supports", { block: /lab|lch/ }],
  ["light-dark()", 123, 120, "css", /light-dark\(/, "supports", { block: /light-dark/ }],
  ["CSS nesting (&)", 112, 117, "css", /&/, "never"],
  [":has() in CSS", 105, 121, "css", /:has\(/, "supports", { fallback: /@supports not selector\(:has\(/ }],
  [":popover-open in CSS", 114, 125, "css", /:popover-open/, "supports", { block: /popover-open/ }],
  [":user-valid / :user-invalid", 119, 88, "css", /:user-(?:in)?valid/, "never"],
  [":dir()", 120, 49, "css", /:dir\(/, "never"],
  ["@scope", 118, 146, "css", /@scope\b/, "never"],
  ["@property", 85, 128, "css", /@property\b/, "never"],
  ["round(), mod(), rem()", 125, 118, "css", /(?:^|[\s(,:])(?:round|mod|rem)\(/, "never"],
  ["lh / rlh units", 109, 120, "css", /\d(?:r?lh)\b/, "never"],
  ["Anchor positioning", 125, null, "css", /\banchor-name\b|\bposition-anchor\b|\banchor\(|\bposition-area\b/, "never"],
  ["View transitions in CSS", 111, 144, "css", /view-transition/, "never"],
  ["scrollbar-color / scrollbar-width", 121, 64, "css", /scrollbar-(?:color|width)\s*:/, "supports", { fallback: /@supports not \(scrollbar-color: auto\)/ }],
  ["text-wrap: balance / pretty", 114, 121, "css", /text-wrap(?:-style)?\s*:\s*(?:balance|pretty)/, "enhance"],
  ["field-sizing", 123, null, "css", /field-sizing\s*:/, "enhance"],
  ["content-visibility", 85, 125, "css", /content-visibility\s*:/, "enhance"],
  ["@starting-style", 117, 129, "css", /@starting-style\b/, "enhance"],
  ["interpolate-size / calc-size()", 129, null, "css", /interpolate-size|calc-size\(/, "never"],
  // ---- HTML ----
  ["popover attribute", 114, 125, "html", /\spopover(?:[\s=>])/, "never"],
  ["<search>", 118, 118, "html", /<search[\s>]/, "never"],
  ["dialog closedby / commandfor", 134, null, "html", /\s(?:closedby|commandfor|command)=/, "never"],
  ["hidden=\"until-found\"", 102, 139, "html", /hidden="until-found"/, "never"],
];

// A source with its comments blanked out (same length, line breaks kept), strings and regular
// expressions kept: patterns then never match a comment's words. `all`: strings, template literals
// and regular expressions blanked too (their quotes kept), for counting braces.
export function stripComments(src, all = false) {
  const out = src.split("");
  let i = 0;
  let last = "";
  const blank = (from, to) => {
    for (let k = from; k < to; k++) if (out[k] !== "\n") out[k] = " ";
  };
  while (i < src.length) {
    const c = src[i];
    const n = src[i + 1];
    if (c === "/" && n === "/") {
      const end = src.indexOf("\n", i);
      const stop = end < 0 ? src.length : end;
      blank(i, stop);
      i = stop;
      continue;
    }
    if (c === "/" && n === "*") {
      const end = src.indexOf("*/", i + 2);
      const stop = end < 0 ? src.length : end + 2;
      blank(i, stop);
      i = stop;
      continue;
    }
    if (c === '"' || c === "'" || c === "`") {
      let k = i + 1;
      while (k < src.length && src[k] !== c) k += src[k] === "\\" ? 2 : 1;
      if (all) blank(i + 1, Math.min(k, src.length));
      i = k + 1;
      last = c;
      continue;
    }
    if (c === "/" && (last === "" || /[=(,:!&|?{};+\-*%<>~^[]/.test(last) || /\b(?:return|typeof|case)\s*$/.test(src.slice(Math.max(0, i - 8), i)))) {
      // A regular expression literal.
      let k = i + 1;
      let inClass = false;
      while (k < src.length && src[k] !== "\n") {
        if (src[k] === "\\") k += 2;
        else if (src[k] === "[") (inClass = true), k++;
        else if (src[k] === "]") (inClass = false), k++;
        else if (src[k] === "/" && !inClass) break;
        else k++;
      }
      if (all) blank(i + 1, k);
      i = k + 1;
      last = "/";
      continue;
    }
    if (!/\s/.test(c)) last = c;
    i++;
  }
  return out.join("");
}

// Is `pos` inside a try { } block? `bare`: the source with its comments, strings and regular
// expressions blanked (stripComments(src, true)). A template literal's ${...} counts as text.
function insideTry(bare, pos) {
  const stack = [];
  for (let i = 0; i < pos; i++) {
    if (bare[i] === "{") stack.push(/\btry\s*$/.test(bare.slice(Math.max(0, i - 8), i)));
    else if (bare[i] === "}") stack.pop();
  }
  return stack.includes(true);
}

// Is `pos` inside an @supports block of `css` whose condition matches `cond`?
function insideSupports(css, pos, cond) {
  const stack = [];
  for (let i = 0; i < pos; i++) {
    if (css[i] === "{") {
      const head = css.slice(css.lastIndexOf("}", i - 1) + 1, i);
      const at = head.lastIndexOf(";") >= 0 ? head.slice(head.lastIndexOf(";") + 1) : head;
      stack.push(/@supports/.test(at) && cond.test(at));
    } else if (css[i] === "}") stack.pop();
  }
  return stack.includes(true);
}

const lineOf = (text, pos) => text.slice(0, pos).split("\n").length;

// Every use of a FEATURES entry in `text` (kind "js", "css" or "html") without its fallback.
export function findUnguarded(text, kind, file) {
  const problems = [];
  const bare = kind === "js" ? stripComments(text, true) : "";
  const code = kind === "js" ? stripComments(text) : kind === "css" ? text.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " ")) : text.replace(/<!--[\s\S]*?-->/g, (m) => m.replace(/[^\n]/g, " "));
  for (const [name, chrome, firefox, k, pattern, guard, extra = {}] of FEATURES) {
    if (k !== kind || guard === "enhance") continue;
    const re = new RegExp(pattern.source, pattern.flags.includes("g") ? pattern.flags : `${pattern.flags}g`);
    for (const m of code.matchAll(re)) {
      const pos = m.index + (m[0].length - m[0].trimStart().length);
      let ok = false;
      // A feature named in an @supports condition is its test, not a use.
      if (kind === "css" && /@supports[^{};]*$/.test(code.slice(0, pos))) continue;
      if (guard === "try") {
        if (extra.at) {
          const calls = [...code.matchAll(new RegExp(extra.at.source, "g"))];
          ok = calls.length > 0 && calls.every((c) => insideTry(bare, c.index));
        } else ok = insideTry(bare, pos);
      } else if (guard === "detect") {
        const from = code.lastIndexOf("\n", Math.max(0, pos - 1));
        const lines = code.slice(0, from < 0 ? 0 : from).split("\n").slice(-8).join("\n") + code.slice(from < 0 ? 0 : from, code.indexOf("\n", pos) < 0 ? code.length : code.indexOf("\n", pos));
        ok = extra.test.test(lines);
      } else if (guard === "supports") {
        ok = (extra.block && insideSupports(code, pos, extra.block)) || (extra.fallback && extra.fallback.test(code));
      }
      if (!ok) {
        const where = `${file}:${lineOf(text, pos)}`;
        const needs = { never: "can't be used", try: "needs a try block around it", detect: "needs its own feature test before it", supports: "needs @supports or its fallback rule" }[guard];
        problems.push(`${where}: ${name} (Chrome ${chrome}, Firefox ${firefox ?? "none"}; the add-on takes Chrome ${MIN.chrome}, Firefox ${MIN.firefox}) ${needs}`);
      }
    }
  }
  return problems;
}

// video.js's sheet: the CSS template literal.
export function sheetsOf(js) {
  return [...js.matchAll(/const CSS = `([\s\S]*?)`;/g)].map((m) => ({ text: m[1], offset: js.slice(0, m.index).split("\n").length - 1 }));
}

// Every file of extension/ checked: [] when each too-new feature it uses falls back.
export function checkCompat(dir = new URL("../../extension/", import.meta.url)) {
  const problems = [];
  const read = (f) => readFileSync(new URL(f, dir), "utf8").replace(/\r\n/g, "\n");
  for (const f of readdirSync(dir)) {
    if (f.endsWith(".js")) {
      const text = read(f);
      problems.push(...findUnguarded(text, "js", f));
      for (const s of sheetsOf(text)) {
        for (const p of findUnguarded(s.text, "css", f)) problems.push(p.replace(/^([^:]+):(\d+)/, (_, file, line) => `${file}:${Number(line) + s.offset}`));
      }
    } else if (f.endsWith(".css")) problems.push(...findUnguarded(read(f), "css", f));
    else if (f.endsWith(".html")) problems.push(...findUnguarded(read(f), "html", f));
  }
  return problems;
}
