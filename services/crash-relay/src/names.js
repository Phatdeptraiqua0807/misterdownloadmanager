// Function names as MDM's report names them, and their hashes as CI writes them into each
// release's function index (tools/installer/symbols.py). The three must agree:
// trimFunction mirrors crates/crash/src/report.rs's trim_function, fnv1a32 symbols.py's.

/** A function name without its parameters, generic arguments and closures. */
export function trimFunction(f) {
  f = f.split('(')[0];
  f = f.replace(/^[<&]+/, '');
  let out = '';
  let depth = 0;
  for (const c of f) {
    if (c === '<') depth += 1;
    else if (c === '>') depth -= 1;
    else if (depth === 0) out += c;
  }
  out = out.split('::{{closure}}')[0];
  while (out.endsWith('::')) out = out.slice(0, -2);
  return out;
}

/** FNV-1a, 32 bits, over the name's UTF-8 bytes. */
export function fnv1a32(s) {
  let h = 0x811c9dc5;
  for (const b of new TextEncoder().encode(s)) {
    h ^= b;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h >>> 0;
}

/** A function name a report may carry: a path of plain segments, nothing that reads as text. */
export const FUNCTION = /^[A-Za-z_$][A-Za-z0-9_$.@?]*(::[A-Za-z0-9_$.@?]+){0,15}$/;
/** A module's file name. */
export const MODULE = /^[A-Za-z0-9_][A-Za-z0-9_.+-]{0,63}$/;
