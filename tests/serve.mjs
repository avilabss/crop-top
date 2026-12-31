// Serves the built site to the browsers under test, compressed as a real host would, with the test
// pictures under /test/: node serve.mjs <port> <folder of pictures> [key.pem cert.pem]
import { createServer } from 'node:http';
import { createServer as createSecure } from 'node:https';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { extname, join, normalize } from 'node:path';
import { brotliCompressSync, constants } from 'node:zlib';

const [port, pictures, key, cert] = process.argv.slice(2);
const site = new URL('../site/dist', import.meta.url).pathname;
const types = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm',
  '.svg': 'image/svg+xml', '.jpg': 'image/jpeg', '.png': 'image/png', '.webp': 'image/webp',
  '.avif': 'image/avif', '.heic': 'image/heic', '.ico': 'image/x-icon',
  '.tif': 'image/tiff', '.jxl': 'image/jxl', '.gif': 'image/gif', '.bmp': 'image/bmp', '.webmanifest': 'application/manifest+json',
};
const compressed = new Map();
const connections = new Set();
let updated = ''; // or which update

function handle(request, response) {
  try {
    const path = normalize(decodeURIComponent(new URL(request.url, 'http://x').pathname));
    // For the tests of an update: from here on the site has a newer version. "gone" has none of today's
    // files; "renamed" has the same ones under other names, as a new build does; "undone" is today's again.
    if (['gone', 'renamed', 'undone'].some((kind) => path === `/test/update/${kind}`)) {
      updated = path.split('/').pop().replace('undone', '');
      response.end('updated');
      return;
    }
    // Goes away for 30 seconds, for the test of working offline.
    if (path === '/test/away') {
      response.end('gone', () => {
        server.close();
        for (const socket of connections) socket.destroy();
        setTimeout(() => { updated = ''; server.listen(+port, '0.0.0.0'); }, 30_000);
      });
      return;
    }
    let file = path.startsWith('/test/') ? join(pictures, path.slice(6)) : join(site, path.replace('/newer-', '/'));
    if (statSync(file).isDirectory()) file = join(file, 'index.html');
    const type = types[extname(file)] ?? 'application/octet-stream';
    let body = readFileSync(file);
    if (updated && path === '/sw.js') {
      body = body.toString().replace(/const version = .*/, 'const version = "crop-top-newer";');
      if (updated === 'gone') body = body.replace(/const files = .*/, 'const files = [];');
    }
    // Read each time, because a build while this runs gives them new names.
    if (updated === 'renamed' && /html|javascript/.test(type)) body = readdirSync(join(site, '_astro')).reduce((all, name) => all.replaceAll(name, `newer-${name}`), body.toString());
    // The browsers here all take Brotli over HTTPS, and some of them only gzip over HTTP.
    const headers = {
      'content-type': type, 'cache-control': 'no-cache',
      'cross-origin-opener-policy': 'same-origin', 'cross-origin-embedder-policy': 'require-corp',
    };
    if (!type.startsWith('image/') && type !== 'application/octet-stream' && /\bbr\b/.test(request.headers['accept-encoding'] ?? '')) {
      const id = file + statSync(file).mtimeMs + updated;
      // At its strongest, the 15 MB that take a background away would hold up everyone else for half a minute.
      const params = { [constants.BROTLI_PARAM_QUALITY]: body.length > 5e6 ? 5 : 11 };
      if (!compressed.has(id)) compressed.set(id, brotliCompressSync(body, { params }));
      body = compressed.get(id);
      headers['content-encoding'] = 'br';
    }
    response.writeHead(200, headers).end(body);
  } catch {
    response.writeHead(404).end('not found');
  }
}

const server = key ? createSecure({ key: readFileSync(key), cert: readFileSync(cert) }, handle) : createServer(handle);
server.on('connection', (socket) => {
  connections.add(socket);
  socket.on('close', () => connections.delete(socket));
});
server.listen(+port, '0.0.0.0', () => console.log(`http${key ? 's' : ''}://0.0.0.0:${port}`));
