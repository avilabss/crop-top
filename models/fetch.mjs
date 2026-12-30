// Gets the models from this repository's releases, unless they're here already: node models/fetch.mjs
// The site's build runs it. The sums are of the packed files, as they lie there.
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, renameSync, writeFileSync } from 'node:fs';

const FROM = 'https://github.com/avilabss/crop-top/releases/download/models-1/';
const FILES = {
  'fine.model': 'a066c69e14a1135fb14a8640d5dc9459b62867363e17ffc1c3f60be00090ab34',
  'quick.model': 'b3cc8297a6120c55f3ffea9b958caa427c56a80539cc3ba2101bee6f64c5e656',
};

const sum = (file) => createHash('sha256').update(file).digest('hex');

for (const [name, expected] of Object.entries(FILES)) {
  const place = new URL(name, import.meta.url);
  if (existsSync(place)) {
    if (sum(readFileSync(place)) === expected) continue;
    // It may be one that somebody has just made with build.sh, which takes long.
    throw new Error(`models/${name} isn't the one that belongs here. Delete it to get that, or write its own sum into models/fetch.mjs`);
  }
  console.log(`Getting models/${name}`);
  const response = await fetch(FROM + name);
  if (!response.ok) throw new Error(`${response.status} for ${response.url}`);
  const file = Buffer.from(await response.arrayBuffer());
  if (sum(file) !== expected) throw new Error(`${response.url} isn't the file expected`);
  // In one step, so that a build that's stopped here doesn't leave half a file.
  const part = new URL(`${name}.part`, import.meta.url);
  writeFileSync(part, file);
  renameSync(part, place);
}
