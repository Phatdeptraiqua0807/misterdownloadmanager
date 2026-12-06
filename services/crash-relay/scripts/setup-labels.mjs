// Creates the labels the crash relay puts on its issues, once, with the maintainer's own `gh`
// login. Labels that already exist (bug, freeze report, Linux, macOS, Android) are left as they
// are.
//
//   node scripts/setup-labels.mjs [owner/repo]

import { spawnSync } from 'node:child_process';

const repo = process.argv[2] ?? 'anefzaoui/misterdownloadmanager';
const labels = [
  ['automatic report', 'c5def5', 'Filed by the crash reporter, with the user’s consent'],
  ['crash report', 'b60205', 'MDM crashed'],
  ['freeze report', 'fbca04', 'MDM’s window stopped responding'],
  ['error report', 'd93f0b', 'MDM hit an internal error'],
  ['bug', 'd73a4a', 'Something isn’t working'],
  ['Windows', '0078d4', 'Windows'],
  ['Linux', 'f9d0c4', 'Linux'],
  ['macOS', 'bfdadc', 'macOS'],
  ['Android', '3ddc84', 'Android'],
];

const list = spawnSync('gh', ['label', 'list', '-R', repo, '-L', '500', '--json', 'name', '-q', '.[].name'], {
  encoding: 'utf8',
});
if (list.status !== 0) {
  console.error(list.stderr);
  process.exit(1);
}
const have = new Set(list.stdout.split('\n').map((s) => s.trim().toLowerCase()));
for (const [name, color, description] of labels) {
  if (have.has(name.toLowerCase())) {
    console.log(`kept    ${name}`);
    continue;
  }
  const r = spawnSync('gh', ['label', 'create', name, '-R', repo, '--color', color, '--description', description], {
    encoding: 'utf8',
  });
  if (r.status !== 0) {
    console.error(`failed  ${name}: ${r.stderr.trim()}`);
    process.exit(1);
  }
  console.log(`created ${name}`);
}
