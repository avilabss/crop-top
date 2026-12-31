// Keeps the other languages in step with English, the unread ones too, which no page would show.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';

const read = (path) => JSON.parse(readFileSync(new URL(path, import.meta.url), 'utf8'));
const en = read('src/text/en.json');
// Git keeps no empty folder, so `unread/` is gone when every language has been read.
const others = readdirSync(new URL('src/text/', import.meta.url), { recursive: true })
  .filter((f) => f.endsWith('.json') && f !== 'en.json').map((f) => `src/text/${f}`);
const gaps = (words) => [...String(words).matchAll(/\{\w+\}/g)].map(String).sort();

for (const path of others) {
  test(path, () => {
    const words = read(path);
    assert.deepEqual(Object.keys(words).sort(), Object.keys(en).sort());
    for (const key in words) {
      assert.deepEqual(gaps(words[key]), gaps(en[key]), key);
      assert.equal([words[key]].flat().length, [en[key]].flat().length, key);
    }
    assert.deepEqual(Object.keys(words.taglineDoes), Object.keys(en.taglineDoes));
    for (const word of Object.values(words.taglineDoes)) assert.ok(words.tagline.includes(word), word);
  });
}
