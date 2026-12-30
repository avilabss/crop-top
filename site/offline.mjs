// Fills in the service worker after a build: every file the site needs, and a version made from them.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';

const all = readdirSync('dist', { recursive: true, withFileTypes: true })
  .filter((f) => f.isFile() && f.name !== 'sw.js')
  .map((f) => `${f.parentPath}/${f.name}`.slice('dist'.length))
  .sort();
const pages = all.filter((f) => f.endsWith('/index.html')).map((f) => f.slice(0, -'index.html'.length));
// What few people need isn't saved with the first visit, but when it's first used: mostly a script and its wasm, by
// how their names start, or start and end. The names of the parts are those in `parts.ts`.
const PARTS = {
  heic: ['heic-', 'crop_top_wasm_heic_'],
  tiff: ['tiff-', 'crop_top_wasm_tiff_'],
  webp: ['webp-', 'crop_top_wasm_webp_'],
  write: ['write-', 'crop_top_wasm_write_'],
  avif: ['avif-', 'avif_enc-'],
  'jxl-read': ['jxl-read-', 'jxl_dec-'],
  'jxl-write': ['jxl-write-', 'jxl_enc-'],
  cut: ['cutting.', 'cut-out-', 'mask-', 'crop_top_wasm_cut_', 'ort-wasm-simd-threaded-*.mjs', 'ort-wasm-simd-threaded-*.wasm'],
  'cut-fine': ['fine-'],
  'cut-quick': ['quick-'],
};
const code = all.filter((f) => /\.(m?js|wasm|svg|model)$/.test(f));
const parts = Object.fromEntries(Object.entries(PARTS).map(([name, starts]) => [name, starts.map((file) => {
  const [start, end = ''] = file.split('*');
  const found = code.filter((f) => f.startsWith(`/_astro/${start}`) && f.endsWith(end));
  // Without this, renaming a part would quietly put it into everybody's first visit.
  if (found.length !== 1) throw new Error(`The part "${name}" should have one file "${file}", found: ${found}`);
  return found[0];
})]));
const files = code.filter((f) => !Object.values(parts).flat().includes(f));
const hash = createHash('sha256');
for (const f of all) hash.update(f).update(readFileSync(`dist${f}`));

const worker = readFileSync('dist/sw.js', 'utf8')
  .replace('"VERSION"', JSON.stringify(`crop-top-${hash.digest('hex').slice(0, 12)}`))
  .replace('["PAGES"]', JSON.stringify(pages))
  .replace('["FILES"]', JSON.stringify(files))
  .replace('{"PARTS":[]}', JSON.stringify(parts));
writeFileSync('dist/sw.js', worker);
console.log(`Offline: ${pages.length} pages and ${files.length} files, and ${Object.keys(parts).length} parts when they are used`);
