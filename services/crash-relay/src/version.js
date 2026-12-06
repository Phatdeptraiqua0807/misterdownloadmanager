// MDM's version numbers: 0.6.0, 0.6.0-pre.2.

export const VERSION = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})(?:-([a-z]{1,8})\.(\d{1,3}))?$/;

/** < 0, 0 or > 0, as semver orders them (a pre-release before its release). */
export function compareVersions(a, b) {
  const pa = VERSION.exec(a);
  const pb = VERSION.exec(b);
  if (!pa || !pb) throw new Error(`not a version: ${!pa ? a : b}`);
  for (let i = 1; i <= 3; i++) {
    const d = Number(pa[i]) - Number(pb[i]);
    if (d) return d;
  }
  if (!pa[4] && !pb[4]) return 0;
  if (!pa[4]) return 1;
  if (!pb[4]) return -1;
  if (pa[4] !== pb[4]) return pa[4] < pb[4] ? -1 : 1;
  return Number(pa[5]) - Number(pb[5]);
}
