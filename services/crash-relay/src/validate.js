// A report as MDM sends it (crates/crash/src/auto.rs), checked field by field. Anything unknown,
// too long or shaped like text is refused: nothing a sender writes reaches GitHub except these
// fields, reduced to the Worker's own words (osLabel, rendererLabel) and rendered by its template.

import { FUNCTION, MODULE } from './names.js';
import { VERSION } from './version.js';

export const SCHEMA = 1;
export const MAX_BODY = 16 * 1024;
export const MAX_FRAMES = 48;
export const MAX_NOTE = 1000;

/** The kinds sent today, with their title and label. More kinds come with a new entry here. */
export const KINDS = {
  crash: { title: 'Automatic Crash Report', label: 'crash report' },
  freeze: { title: 'Automatic Freeze Report', label: 'freeze report' },
  panic: { title: 'Automatic Error Report', label: 'error report' },
};

export const OS_NAMES = { Windows: 'Windows', Linux: 'Linux', macOS: 'macOS', Android: 'Android' };
const ARCHES = ['x86_64', 'aarch64', 'x86', 'arm'];
const VERDICTS = ['running', 'waiting', 'starved', 'over', 'unknown'];

export class Refused extends Error {
  constructor(why) {
    super(why);
    this.why = why;
  }
}

function refuse(why) {
  throw new Refused(why);
}

function exactKeys(o, required, optional, where) {
  if (!o || typeof o !== 'object' || Array.isArray(o)) refuse(`${where}: not an object`);
  for (const k of Object.keys(o)) {
    if (!required.includes(k) && !optional.includes(k)) refuse(`${where}: unknown field ${k}`);
  }
  for (const k of required) if (!(k in o)) refuse(`${where}: missing ${k}`);
}

function str(v, re, where, max = 200) {
  if (typeof v !== 'string' || v.length > max || !re.test(v)) refuse(`${where}: not allowed`);
  return v;
}

/** Text shaped like something personal: an address, a path, an e-mail, an IP address. */
const PERSONAL = [
  /:\/\//, // any URL
  /\\/, // a Windows path
  /(^|[^A-Za-z0-9])(Users|home|Documents and Settings)\//i,
  /~[\\/]/,
  /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/,
  /\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b/,
  /\b[0-9a-f]{1,4}(:[0-9a-f]{0,4}){4,7}\b/i, // IPv6
];

export function looksPersonal(s) {
  return PERSONAL.some((re) => re.test(s));
}

/** The signature's place, as report.rs's signature() makes it. */
const PANIC_LOCATION = /^[A-Za-z0-9_][A-Za-z0-9_.-]*(\/[A-Za-z0-9_.-]+){0,12}\.rs:\d{1,6}$/;
const MODULE_PLACE = /^([A-Za-z0-9_][A-Za-z0-9_.+-]{0,63})\+0x([0-9a-f]{1,8})$/;

/** Parse and check a report. Throws Refused. */
export function validate(raw) {
  if (typeof raw !== 'string' || raw.length > MAX_BODY) refuse('too large');
  let p;
  try {
    p = JSON.parse(raw);
  } catch {
    refuse('not JSON');
  }
  exactKeys(p, ['schema', 'id', 'kind', 'signature', 'mdm', 'os', 'frames'], ['renderer', 'freeze', 'note'], 'report');
  if (p.schema !== SCHEMA) refuse('unknown schema');
  str(p.id, /^[0-9a-f]{32}$/, 'id');
  if (!Object.hasOwn(KINDS, p.kind)) refuse('unknown kind');

  exactKeys(p.mdm, ['version', 'build'], [], 'mdm');
  str(p.mdm.version, VERSION, 'mdm.version', 24);
  str(p.mdm.build, /^[0-9a-f]{7,40}$/, 'mdm.build', 40);

  exactKeys(p.os, ['name', 'version', 'arch'], [], 'os');
  if (!Object.hasOwn(OS_NAMES, p.os.name)) refuse('os.name: unknown');
  str(p.os.version, /^[A-Za-z0-9 ._()!/+,-]{0,80}$/, 'os.version', 80);
  if (!ARCHES.includes(p.os.arch)) refuse('os.arch: unknown');

  if (p.renderer !== undefined) str(p.renderer, /^[A-Za-z0-9 ._()!/+,:;=-]{0,200}$/, 'renderer', 200);

  if (p.freeze !== undefined) {
    if (p.kind !== 'freeze') refuse('freeze: only for a freeze');
    exactKeys(p.freeze, ['seconds', 'verdict'], [], 'freeze');
    if (!Number.isInteger(p.freeze.seconds) || p.freeze.seconds < 0 || p.freeze.seconds > 86400) {
      refuse('freeze.seconds');
    }
    if (!VERDICTS.includes(p.freeze.verdict)) refuse('freeze.verdict');
  }

  if (!Array.isArray(p.frames) || p.frames.length > MAX_FRAMES) refuse('frames');
  const frames = p.frames.map((f, i) => {
    exactKeys(f, ['module', 'offset'], ['function'], `frames[${i}]`);
    str(f.module, MODULE, `frames[${i}].module`, 64);
    if (!Number.isInteger(f.offset) || f.offset < 0 || f.offset > 0xffffffff) refuse(`frames[${i}].offset`);
    if (f.function !== undefined) str(f.function, FUNCTION, `frames[${i}].function`, 200);
    return { module: f.module, offset: f.offset, function: f.function };
  });

  let note;
  if (p.note !== undefined) {
    if (typeof p.note !== 'string' || p.note.length > MAX_NOTE) refuse('note');
    // eslint-disable-next-line no-control-regex
    note = p.note.replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, '').trim() || undefined;
  }

  const sig = str(p.signature, /^[A-Za-z0-9_:$.@?/+ -]{1,200}$/, 'signature', 200);
  checkSignatureShape(p.kind, sig, frames);

  // Belt and braces: the fields that reach GitHub hold nothing personal-looking.
  const pub = [sig, p.os.version, p.renderer ?? '', ...frames.flatMap((f) => [f.module, f.function ?? ''])];
  if (pub.some(looksPersonal)) refuse('personal data');

  return {
    id: p.id,
    kind: p.kind,
    signature: sig,
    version: p.mdm.version,
    build: p.mdm.build,
    os: p.os.name,
    osVersion: p.os.version,
    arch: p.os.arch,
    renderer: p.renderer ?? '',
    freeze: p.freeze,
    frames,
    note,
  };
}

/**
 * The signature is one report.rs makes: "<kind> in <a function on the stack>", "<kind> in
 * <module>+0x<offset>" of its first frame, a panic's "panic in <file>.rs:<line>", or one of the
 * fixed freeze names. That it names a real function of the release is checked against the
 * release's index (symbols.js).
 */
export function checkSignatureShape(kind, sig, frames) {
  if (kind === 'freeze' && (sig === 'freeze over before the snapshot' || sig === 'freeze while the computer was busy')) {
    return { fixed: true };
  }
  const prefix = `${kind} in `;
  if (!sig.startsWith(prefix)) refuse('signature: wrong kind');
  const place = sig.slice(prefix.length);
  if (place === 'unknown') return { fixed: true };
  if (frames.some((f) => f.function === place)) return { function: place };
  const m = MODULE_PLACE.exec(place);
  if (m && frames[0] && frames[0].module === m[1] && frames[0].offset === parseInt(m[2], 16)) {
    return { module: m[1] };
  }
  if (kind === 'panic' && PANIC_LOCATION.test(place) && !place.includes('..')) return { location: place };
  refuse('signature: not from this stack');
}

/** The system in the Worker's own words: "Windows 11 (26100)", "Ubuntu 24.04", "macOS 15.1". */
export function osLabel(name, version, arch) {
  const v = version || '';
  let label;
  if (name === 'Windows') {
    const fam = /Windows (Server \d{4}|\d{1,2}(?:\.\d)?)/.exec(v);
    const build = /\((?:build )?(\d{4,6})\)/.exec(v);
    label = `Windows${fam ? ` ${fam[1]}` : ''}${build ? ` (${build[1]})` : ''}`;
  } else if (name === 'macOS' || name === 'Android') {
    const n = /(\d{1,2}(?:\.\d{1,2}){0,2})/.exec(v);
    label = `${name}${n ? ` ${n[1]}` : ''}`;
  } else {
    const lower = v.toLowerCase();
    const distro = DISTROS.find((d) => lower.startsWith(d.toLowerCase()));
    const n = /(\d{1,4}(?:\.\d{1,2}){0,2})/.exec(distro ? v.slice(distro.length) : '');
    label = distro ? `${distro}${n ? ` ${n[1]}` : ''}` : 'Linux';
  }
  return `${label} ${arch}`;
}

const DISTROS = [
  'Ubuntu', 'Debian GNU/Linux', 'Debian', 'Fedora Linux', 'Fedora', 'Linux Mint', 'Arch Linux', 'Manjaro Linux',
  'Manjaro', 'openSUSE Tumbleweed', 'openSUSE Leap', 'openSUSE', 'Pop!_OS', 'elementary OS', 'Zorin OS',
  'Kali GNU/Linux', 'EndeavourOS', 'CentOS Stream', 'Rocky Linux', 'AlmaLinux', 'Red Hat Enterprise Linux',
  'NixOS', 'Gentoo', 'Void Linux', 'Alpine Linux', 'Solus', 'KDE neon', 'MX', 'Garuda Linux', 'CachyOS',
  'Bazzite', 'SteamOS', 'Nobara Linux', 'Kubuntu', 'Xubuntu', 'Lubuntu', 'Deepin', 'Linux Lite', 'ChromeOS',
];

/** What draws, in the Worker's own words: "Direct3D 12 on NVIDIA". */
export function rendererLabel(r) {
  if (!r) return '';
  const backends = [
    ['Direct3D 12', /Direct3D ?12|DX12/i],
    ['Direct3D 11', /Direct3D ?11|DX11/i],
    ['Vulkan', /Vulkan/i],
    ['Metal', /Metal/i],
    ['OpenGL ES', /OpenGL ES|GLES/i],
    ['OpenGL', /OpenGL|\bGL\b/i],
  ];
  const vendors = [
    ['NVIDIA', /NVIDIA|GeForce|Quadro/i],
    ['AMD', /\bAMD\b|Radeon|ATI/i],
    ['Intel', /Intel/i],
    ['Apple', /Apple/i],
    ['Qualcomm', /Qualcomm|Adreno/i],
    ['Arm Mali', /Mali/i],
    ['software (llvmpipe)', /llvmpipe/i],
    ['software (WARP)', /Microsoft Basic Render|WARP/i],
    ['a virtual machine', /VMware|SVGA|VirtualBox|Parallels|virgl|QXL/i],
  ];
  // The first sentence only: what draws now, not what failed before.
  const head = r.split(/ [—-] /)[0];
  const b = backends.find(([, re]) => re.test(head));
  const v = vendors.find(([, re]) => re.test(head));
  if (!b) return v ? v[0] : 'other';
  return v ? `${b[0]} on ${v[0]}` : b[0];
}
