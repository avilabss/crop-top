// Keeps the site working without a connection. offline.mjs fills in the four values.
const version = "VERSION";
const pages = ["PAGES"];
const files = ["FILES"];
// What opens a HEIC or writes an AVIF is larger than the whole site without it, and most people never need it.
// So each such part is saved when the page says that it was used, in a store of its own that outlives a version.
const parts = {"PARTS":[]};
const PART = 'crop-top-part-';
const savedParts = async () => (await caches.keys()).filter((name) => name.startsWith(PART)).map((name) => name.slice(PART.length));

self.addEventListener('install', (event) => {
  event.waitUntil((async () => {
    const cache = await caches.open(version);
    // File names carry a hash of their content, so one from an earlier version is still right.
    await Promise.all(files.map(async (file) => {
      const have = await caches.match(file);
      return have ? cache.put(file, have) : cache.add(file);
    }));
    for (const part of await savedParts()) await save(part);
    await cache.addAll(pages.map((page) => new Request(page, { cache: 'reload' })));
    // It takes over once every page opened with the version before is closed. Until then those may
    // still need the old files, which activating deletes.
  })());
});

self.addEventListener('activate', (event) => {
  event.waitUntil((async () => {
    for (const name of await caches.keys()) {
      if (name.startsWith('crop-top-') && name !== version && !name.startsWith(PART)) await caches.delete(name);
    }
    for (const part of await savedParts()) {
      const cache = await caches.open(PART + part);
      for (const key of await cache.keys()) if (!parts[part]?.includes(new URL(key.url).pathname)) await cache.delete(key);
      // Once more, in case the connection was gone when the page asked. Not waited for: pages wait
      // for activation, and on a slow line they would show nothing until then.
      save(part).catch(() => {});
    }
    await self.clients.claim();
  })());
});

self.addEventListener('message', (event) => {
  if (event.data.used) event.waitUntil(save(event.data.used));
});

/** A version that no longer has a part has nothing to save for it. */
async function save(part) {
  const cache = await caches.open(PART + part);
  for (const file of parts[part] ?? []) if (!(await cache.match(file))) await cache.add(file);
}

// Everything comes from the saved copy first: it's there at once and works without a connection. The
// browser looks for a newer version by itself with each visit, and that one is there on the next.
self.addEventListener('fetch', (event) => {
  const { request } = event;
  if (request.method !== 'GET' || new URL(request.url).origin !== location.origin) return;
  event.respondWith(saved(request).then((copy) => copy ?? fetch(request)));
});

/** Only from this version: one that waits to take over has a page of its own at the same address. */
async function saved(request) {
  const copy = await caches.match(request, { cacheName: version, ignoreSearch: true });
  const part = Object.keys(parts).find((name) => parts[name].includes(new URL(request.url).pathname));
  return copy ?? (part && caches.match(request, { cacheName: PART + part }));
}
