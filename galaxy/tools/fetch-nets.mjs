// Writes assets/nets/<id>.nnue for every version of versions.json: the network
// as it was at the version's git tag. Files that are already right are left alone.
// One that is too large for the page's host lies beside it in pieces as well.
//
//   node tools/fetch-nets.mjs

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { cut } from './pieces.mjs';

const REPO = fileURLToPath(new URL('../../', import.meta.url));
const NETS = fileURLToPath(new URL('../assets/nets/', import.meta.url));
const BUNDLED = 'nets/MoruMori-1.nnue';

const git = (...args) => execFileSync('git', args, { cwd: REPO, maxBuffer: 1 << 28 });

// The name git gives a file's content.
const blobId = (data) => createHash('sha1').update(`blob ${data.length}\0`).update(data).digest('hex');

const versions = JSON.parse(readFileSync(new URL('versions.json', import.meta.url), 'utf8'));
mkdirSync(NETS, { recursive: true });

for (const { id, tag } of versions) {
  const file = `${NETS}${id}.nnue`;
  const wanted = git('rev-parse', `${tag}:${BUNDLED}`).toString().trim();
  let data = existsSync(file) ? readFileSync(file) : null;
  const right = data !== null && blobId(data) === wanted;
  if (!right) {
    data = git('show', `${tag}:${BUNDLED}`);
    writeFileSync(file, data);
  }
  cut(data).forEach((piece, i) => {
    if (!right || !existsSync(`${file}.${i + 1}`)) writeFileSync(`${file}.${i + 1}`, piece);
  });
  console.log(`${id.padEnd(6)} ${String(data.length).padStart(10)} bytes  ${right ? 'already there' : 'written'}`);
}
