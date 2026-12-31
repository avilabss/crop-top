/** An SVG has no pixels of its own, so it gets as many as the largest picture an iPhone's canvas holds with
 *  equal sides. Sharp at any size someone is likely to ask for. */
const LONGEST = 4096;

/** CSS pixels in each unit an SVG can give its size in. */
const UNITS: Record<string, number> = { '': 1, px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 9.6 / 2.54 };

/** Draws an SVG. By the page and not the worker, since browsers do it only as part of a document. As an image
 *  it can't run scripts or load anything. */
export async function drawSvg(file: File): Promise<ImageBitmap> {
  const svg = new DOMParser().parseFromString(await file.text(), 'image/svg+xml').documentElement;
  if (svg.localName !== 'svg') throw new Error('not an SVG');
  const own = (side: string) => {
    const [, number, unit] = /^\s*([\d.]+)\s*([a-z]*)\s*$/.exec(svg.getAttribute(side) ?? '') ?? [];
    return +number * UNITS[unit] || undefined; // not in percent or by the letter's size, which mean nothing here
  };
  const [, , across, down] = (svg.getAttribute('viewBox') ?? '').trim().split(/[\s,]+/).map(Number);
  // One side alone gives the other by the drawing's own shape, if it has one. 300 × 150 is what browsers take for
  // what a file doesn't say.
  const [w, h, shape] = [own('width'), own('height'), across > 0 && down > 0 ? across / down : undefined];
  const width = w ?? (shape ? (h ? h * shape : across) : 300);
  const height = h ?? (shape ? width / shape : 150);
  if (!shape) svg.setAttribute('viewBox', `0 0 ${width} ${height}`);
  const scale = LONGEST / Math.max(width, height);
  const canvas = new OffscreenCanvas(Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale)));
  svg.setAttribute('width', String(canvas.width));
  svg.setAttribute('height', String(canvas.height));

  const url = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(svg)], { type: 'image/svg+xml' }));
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    const context = canvas.getContext('2d')!;
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    // Fails now, and with a word to the user, where a browser guards a drawing with HTML inside from being read.
    context.getImageData(0, 0, 1, 1);
    return canvas.transferToImageBitmap();
  } finally {
    URL.revokeObjectURL(url);
  }
}
