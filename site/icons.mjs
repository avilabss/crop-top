// Draws the site's icons from the one master, icon/icon.svg, after a build.
import { readFileSync, writeFileSync } from 'node:fs';
import sharp from 'sharp';

const square = readFileSync('../icon/icon.svg', 'utf8');
// Of 32: about the corners that systems give an app's icon.
const rounded = square.replace('<rect ', '<rect rx="7" ');
// Android cuts any shape out of it and promises to keep a circle of 80 % of the width, which the
// marks would reach out of. At .85 they fit. (https://www.w3.org/TR/appmanifest/#icon-masks)
const maskable = square.replace('<path ', '<path transform="translate(16 16) scale(.85) translate(-16 -16)" ');
for (const drawing of [rounded, maskable]) if (drawing === square) throw new Error('icon/icon.svg is no longer drawn as this script expects');

// The drawing has 32 units, at 72 dots per inch one pixel each.
const png = (drawing, size) => sharp(Buffer.from(drawing), { density: (72 * size) / 32 }).resize(size).png({ palette: true }).toBuffer();
const save = (name, data) => writeFileSync(`dist/${name}`, data);

save('icon.svg', rounded);
save('icon-192.png', await png(rounded, 192));
save('icon-512.png', await png(rounded, 512));
save('icon-maskable.png', await png(maskable, 512));
// An iPhone rounds the corners itself, and would fill clear ones with black.
save('apple-touch-icon.png', await png(square, 180));

// For browsers that don't take an SVG as icon, and for whatever asks for /favicon.ico without reading
// the page. An ICO is a list of pictures: 6 bytes of header, 16 for each entry, then the PNGs.
const sizes = [16, 32, 48];
const pictures = await Promise.all(sizes.map((size) => png(rounded, size)));
const head = Buffer.alloc(6 + 16 * sizes.length);
head.writeUInt16LE(1, 2); // an icon, not a cursor
head.writeUInt16LE(sizes.length, 4);
let at = head.length;
sizes.forEach((size, i) => {
  const entry = 6 + 16 * i;
  head.set([size, size], entry);
  head.writeUInt16LE(1, entry + 4); // colour planes
  head.writeUInt16LE(32, entry + 6); // bits per pixel
  head.writeUInt32LE(pictures[i].length, entry + 8);
  head.writeUInt32LE(at, entry + 12);
  at += pictures[i].length;
});
save('favicon.ico', Buffer.concat([head, ...pictures]));
console.log('Icons: drawn from icon/icon.svg');
