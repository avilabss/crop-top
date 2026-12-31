// Writes the notices of the libraries inside the site's scripts and WebAssembly, which their licences ask to pass on.
// cargo-about does this too, but leaves out what a library itself was made from, as in the encoder's case.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';

const { packages, resolve } = JSON.parse(execFileSync('cargo',
  ['metadata', '--format-version=1', '--locked', '--filter-platform=wasm32-unknown-unknown'],
  { cwd: '..', maxBuffer: 1e8 })); // bytes; the default of 1 MB is too few
const all = new Map(packages.map((p) => [p.id, p]));
const nodes = new Map(resolve.nodes.map((n) => [n.id, n]));
const shipped = new Set();
function ship(id) {
  // Macros run during the build and aren't in the result.
  if (shipped.has(id) || all.get(id).targets.some((t) => t.kind.includes('proc-macro'))) return;
  shipped.add(id);
  for (const { pkg, dep_kinds } of nodes.get(id).deps) if (dep_kinds.some((d) => !d.kind)) ship(pkg);
}
for (const p of packages) if (/^crop-top-wasm/.test(p.name)) ship(p.id);

// Published without a notice: its name, licence and address are all there is to pass on.
const WITHOUT = ['enough'];

const text = [...shipped].map((id) => all.get(id)).filter((p) => p.source).map((p) => {
  const folder = dirname(p.manifest_path);
  const files = readdirSync(folder).filter((f) => /^(licen[cs]e|copying|notice|third-party)/i.test(f)).sort().map((f) => `${folder}/${f}`);
  if (existsSync(`notices/${p.name}.txt`)) files.push(`notices/${p.name}.txt`);
  if (!files.length && !WITHOUT.includes(p.name)) throw new Error(`${p.name} has no notice in its package. Look at its repository`);
  return `${p.name} ${p.version}\n${p.license}\n${p.repository ?? ''}\n\n${files.map((f) => readFileSync(f, 'utf8').trim()).join('\n\n')}`;
}).sort();
// `notices/` has those that a package should have brought and didn't: of a crate, and of each library compiled
// into the encoders and decoders from jSquash, from its source at the version their Makefile names.
const crates = new Set([...shipped].map((id) => `${all.get(id).name}.txt`));
const compiled = readdirSync('notices').filter((f) => !crates.has(f)).map((f) => `${f.replace('.txt', '')}\n\n${readFileSync(`notices/${f}`, 'utf8').trim()}`);
const wrapper = readFileSync('node_modules/@jsquash/avif/LICENSE', 'utf8').trim(); // the same in @jsquash/jxl
text.push(...compiled, `jSquash: @jsquash/avif and @jsquash/jxl\nhttps://github.com/jamsinclair/jSquash\n\n${wrapper}`);
if (!text.some((t) => t.startsWith('mozjpeg-rs '))) throw new Error('The encoder is missing from the notices');
writeFileSync('dist/licences.txt', `Crop Top contains parts of these libraries.\n\n${text.join(`\n\n${'-'.repeat(72)}\n\n`)}\n`);
console.log(`Licences: ${text.length} libraries`);
