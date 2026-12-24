// Writes assets/nets/<id>.nnue for every version of versions.json: the network
// as it was at the version's git tag, or today's bundled one where there is no
// tag. Files that are already right are left alone.
//
//   node tools/fetch-nets.mjs

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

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
  const source = tag ? null : readFileSync(REPO + BUNDLED);
  const wanted = tag ? git('rev-parse', `${tag}:${BUNDLED}`).toString().trim() : blobId(source);
  let data = existsSync(file) ? readFileSync(file) : null;
  const right = data !== null && blobId(data) === wanted;
  if (!right) {
    data = source ?? git('show', `${tag}:${BUNDLED}`);
    writeFileSync(file, data);
  }
  console.log(`${id.padEnd(6)} ${String(data.length).padStart(10)} bytes  ${right ? 'already there' : 'written'}`);
}
