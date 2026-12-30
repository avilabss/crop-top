import init, { Picture, Scaler, fill, read_hidden } from '../wasm/crop_top_wasm.js';
import wasmUrl from '../wasm/crop_top_wasm_bg.wasm?url';
import { containerOf } from './container';
import { FORMATS, format as about } from './formats';
import type { Cutout } from './mask';
import { Trouble, arrived, cutter, heic, jxlReader, tiff } from './parts';
import type { Answer, Hidden, Made, Mask, Opened, Order, Request } from './protocol';
import { best } from './search';
import { withFewerColours, writeAs } from './write-as';

type Source = ImageBitmap | OffscreenCanvas;

const ready = init({ module_or_path: wasmUrl });
ready.catch(() => {}); // each request that needs it reports the failure
const open = new Map<number, Source>();
/** What stays without the background, for the photos that were asked for without it. */
const cutouts = new Map<Source, Cutout>();

// One request at a time, so that there's never more than one large photo being decoded.
let last = Promise.resolve();
self.onmessage = ({ data }: MessageEvent<Request>) => {
  last = last.then(() => handle(data));
};

async function handle(data: Request) {
  if (data.do === 'close') return close(data.source);
  let answer: Answer;
  try {
    await arrived(ready);
    answer = data.do === 'open'
      ? { id: data.id, opened: await openFile(data.id, data.file, data.drawn) }
      : data.do === 'cut' ? { id: data.id, cut: await cut(open.get(data.source)!, data.mask) }
      : { id: data.id, made: await make(open.get(data.source)!, data.order) };
  } catch (error) {
    console.error(error);
    if (data.do === 'open') close(data.id); // it may have failed after decoding, for lack of memory
    answer = { id: data.id, problem: error instanceof Trouble ? error.problem : 'failed' };
  }
  self.postMessage(answer, { transfer: 'opened' in answer ? [answer.opened.preview] : 'cut' in answer ? [answer.cut] : [] });
}

/** Gives a photo's memory back now and not whenever the browser gets to it: it can be 400 MB. */
function close(id: number) {
  const source = open.get(id);
  if (source) forget(source);
  if (source instanceof ImageBitmap) source.close();
  else if (source) source.width = source.height = 0;
  open.delete(id);
}

async function openFile(id: number, file: File, drawn?: ImageBitmap): Promise<Opened> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const source = drawn ?? await decode(file, bytes);
  open.set(id, source);

  const { width, height } = source;
  return { width, height, preview: preview(source).transferToImageBitmap(), hidden: hiddenIn(bytes) };
}

function preview(source: Source): OffscreenCanvas {
  // As many pixels as the stage has on a large screen, at two for each of its units. At most 16 MB, beside
  // the 48 MB of an opened photo of 12 megapixels. A movement only changes its place, so it's drawn once.
  const scale = Math.min(1, 2048 / Math.max(source.width, source.height));
  return stretched(source, Math.max(1, Math.round(source.width * scale)), Math.max(1, Math.round(source.height * scale)));
}

function stretched(source: Source, width: number, height: number): OffscreenCanvas {
  const canvas = new OffscreenCanvas(width, height);
  const context = canvas.getContext('2d')!;
  context.imageSmoothingQuality = 'high';
  context.drawImage(source, 0, 0, width, height);
  return canvas;
}

const pixels = (canvas: OffscreenCanvas) =>
  new Uint8Array(canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height).data.buffer);

/** Keeps the mask with its photo, and gives back what the stage shows: the same without its background. */
async function cut(source: Source, { width, height, alpha }: Mask): Promise<ImageBitmap> {
  forget(source);
  const Cutout = await cutter();
  const cutout = new Cutout(pixels(stretched(source, width, height)), alpha, width, height, source.width / source.height);
  cutouts.set(source, cutout);
  const canvas = preview(source);
  const shown = new Uint8ClampedArray(cutout.apply(pixels(canvas), canvas.width, 0, 0, 1, 1, 0));
  canvas.getContext('2d')!.putImageData(new ImageData(shown, canvas.width, canvas.height), 0, 0);
  return canvas.transferToImageBitmap();
}

function forget(source: Source) {
  cutouts.get(source)?.free();
  cutouts.delete(source);
}

/** The browser's own decoder first: one of ours would be no faster on the whole, and this one is already here. */
async function decode(file: File, bytes: Uint8Array<ArrayBuffer>): Promise<Source> {
  try {
    return await createImageBitmap(file);
  } catch {
    const container = containerOf(bytes);
    const broken = (error: unknown) => { console.error(error); throw new Trouble('unreadable'); };
    if (container === 'heic') return decodeHeic(bytes);
    if (container === 'tiff') return (await tiff())(bytes).catch(broken);
    if (container === 'jxl') return (await jxlReader())(bytes).catch(broken);
    throw new Trouble('unreadable');
  }
}

async function decodeHeic(bytes: Uint8Array): Promise<Source> {
  // Asked first, so that nobody downloads the part for HEIC only to read that it can't help. The
  // codec is HEVC's Main profile at level 3.1, enough for the 512 × 512 tiles of a phone's photo.
  const hevc = 'VideoDecoder' in self && await VideoDecoder.isConfigSupported({ codec: 'hvc1.1.6.L93.B0' }).catch(() => undefined);
  if (!hevc || !hevc.supported) throw new Trouble('heic');
  // Chrome on Windows says it can decode HEVC and then fails when the system's extension for it
  // isn't installed.
  const picture = await (await heic())(bytes).catch((error) => console.error(error));
  if (!picture) throw new Trouble('heic');
  return picture;
}

function hiddenIn(bytes: Uint8Array): Hidden {
  const found = read_hidden(bytes);
  const { latitude, longitude, taken, camera } = found;
  found.free();
  return {
    // Four decimals are about 10 metres: enough to recognise the place.
    place: latitude === undefined || longitude === undefined ? undefined : `${latitude.toFixed(4)}, ${longitude.toFixed(4)}`,
    taken,
    camera,
  };
}

function scale(source: Source, order: Order, width: number, height: number) {
  const { crop, cut, turns } = order;
  const scaler = new Scaler(crop.width, crop.height, width, height, !cut && !about(order.format).transparent);
  for (const rows of rowsOf(source, order)) scaler.push(rows);
  const picture = scaler.finish();
  if (!cut) return picture;
  const cutout = cutouts.get(source)!;
  cutout.wipe();
  for (const { keep, radius, points } of cut.strokes) cutout.draw(keep, radius, Float32Array.from(points));
  const [w, h] = turns % 2 ? [source.height, source.width] : [source.width, source.height];
  const behind = cut.behind === undefined ? undefined : parseInt(cut.behind, 16);
  // After scaling, so that the work goes by the size of the result and not of the photo.
  return new Picture(cutout.apply(picture.rgba(), width, crop.x / w, crop.y / h, crop.width / w, crop.height / h, turns, behind), width, height);
}

async function make(source: Source, order: Order): Promise<Made> {
  const { format, min, max, dpi } = order;
  // Shares are of the picture's sides. When only the file size was asked for, the result will have
  // fewer pixels anyway, and working on all 48 megapixels of a photo takes more memory than an
  // iPhone 8 has. Photos that look good took a byte for 11 to 13 pixels, so this leaves some to spare.
  // 8 megapixels are more than nearly every screen has. A plain drawing could have kept more of them
  // in the same file size, which nobody can tell without trying them all.
  const enough = order.shrink && max ? Math.max(8e6, max * 20) : Infinity;
  let share = Math.min(1, Math.sqrt(enough / (order.width * order.height)));
  const sides = () => [order.width, order.height].map((side) => Math.max(1, Math.round(side * share)));
  if (format === 'jpeg') {
    const [width, height] = sides();
    const picture = scale(source, order, width, height);
    const jpeg = order.shrink ? picture.jpeg_to_fit(min, max, dpi) : picture.jpeg_within(min, max, dpi);
    const made = {
      blob: new Blob([jpeg.bytes as Uint8Array<ArrayBuffer>], { type: FORMATS.jpeg.mime }),
      width: jpeg.width, height: jpeg.height, padding: jpeg.padding, smallest: jpeg.smallest, noisy: noisy(),
    };
    jpeg.free();
    return made;
  }
  // When only the file size was asked for, the picture gets fewer pixels until it's under the maximum, as
  // the core does it for JPEG (`encode_to_fit` explains the 0.95 and the 16). Below the minimum it goes
  // back up, step by step, and halfway each time once something was too large. What's still missing when
  // it has all its pixels gets filled up.
  const [least, most] = [min ?? 0, max ?? Infinity];
  const smallest = Math.min(1, 16 / Math.max(order.width, order.height));
  let over = 0; // the smallest share that was too large
  let under = 0; // the largest that was too small, and what came of it
  let tooFew: Written | undefined;
  for (let left = 12; ; left--) { // halving 12 times gets within a pixel for sides up to 4000
    const [width, height] = sides();
    const last = !left || share <= smallest;
    // More pixels than the browser's canvas or memory can hold count as too large as well. But a width
    // or height, or a wish for no more than another format, isn't quietly answered with fewer pixels.
    const written = await write(source, order, width, height).catch((error) => {
      if (error.problem === 'load' || !order.shrink || !(min || max) || (last && !tooFew)) throw error;
      return undefined;
    });
    const size = written?.file.length ?? Infinity;
    if (size > most || !written) over = share;
    else if (size >= least) return finished(written, order);
    else [under, tooFew] = [share, written];
    if (!order.shrink || under === 1 || last) {
      if (tooFew) return finished(tooFew, order);
      return { blob: new Blob(), width, height, padding: 0, noisy: noisy(), smallest: size };
    }
    if (under && over) share = (under + over) / 2;
    else if (!written) share *= Math.SQRT1_2; // half the pixels
    // Upwards at most twice the pixels at a time, so as not to ask for far more memory than needed.
    else share = Math.min(1, share * Math.SQRT2, share * Math.sqrt(most / size) * (over ? 0.95 : 1));
    share = Math.max(smallest, share);
  }
}

/** A file, and its pixels when the browser can't show it. */
interface Written { file: Pixels; rgba?: Pixels; width: number; height: number; colours?: number }

type Pixels = Uint8Array<ArrayBuffer>;

/** The best file at this size, or one over the maximum when there is none. Together with the pixels when the page
 *  needs them to show it, and with how many colours it has left when that's fewer than the picture had. */
async function write(source: Source, order: Order, width: number, height: number): Promise<Written> {
  const { format, min, max, dpi, shrink } = order;
  const ready = await writeAs(order, width, height);
  const rgba = scale(source, order, width, height).rgba() as Pixels;
  const { file, quality } = await best(ready(rgba), about(format).qualities, min, max, shrink);
  const written: Written = { file, rgba: await canShow(about(format).mime) ? undefined : rgba, width, height };
  if (format === 'gif' && quality < FORMATS.gif.qualities.highest) return { ...written, colours: quality };
  if (format !== 'png' || shrink || !max || file.length <= max) return written;
  // At a size that was asked for, a PNG can only get smaller by having fewer colours, as a GIF has.
  const fewer = await best(await withFewerColours(rgba, width, height, dpi), FORMATS.gif.qualities, min, max);
  // None at all when the edges are soft: then the one that's too large says how small it gets.
  return fewer.file.length ? { ...written, file: fewer.file, colours: fewer.quality } : written;
}

async function finished({ file, rgba, width, height, colours }: Written, { format, min = 0 }: Order): Promise<Made> {
  const { mime } = about(format);
  const filled = file.length < min ? fill(file, min) as Pixels : file;
  const blob = new Blob([filled], { type: mime });
  const shown = rgba && await drawn(rgba, width, height);
  return { blob, width, height, padding: filled.length - file.length, colours, shown, noisy: noisy() };
}

/** One grey pixel in each format that some browsers can't show, saved with Pillow and pillow-jxl-plugin. */
const SAMPLES: Record<string, string> = {
  'image/tiff': 'SUkqAAgAAAAJAAABBAABAAAAAQAAAAEBBAABAAAAAQAAAAIBAwABAAAACAAAAAMBAwABAAAAAQAAAAYBAwABAAAAAQAAABEBBAABAAAAegAAABYBBAABAAAAAQAAABcBBAABAAAAAQAAABwBAwABAAAAAQAAAAAAAACA',
  'image/jxl': '/woAkAEAE4gCAKwAUchJAQAAVKiMMm7wcq7nyw8dFtM2rjO01baFJYyJZxwsJJQTezPFEKESAA==',
};
const shows = new Map<string, Promise<boolean>>();

function canShow(mime: string): Promise<boolean> {
  const sample = SAMPLES[mime];
  if (!sample) return Promise.resolve(true);
  const answer = shows.get(mime) ?? createImageBitmap(new Blob([Uint8Array.from(atob(sample), (c) => c.charCodeAt(0))]))
    .then((image) => { image.close(); return true; }, () => false);
  shows.set(mime, answer);
  return answer;
}

/** The pixels as a PNG, no larger than a large screen. */
async function drawn(rgba: Pixels, width: number, height: number): Promise<Blob> {
  const scale = Math.min(1, 2048 / Math.max(width, height));
  const [resizeWidth, resizeHeight] = [width, height].map((side) => Math.max(1, Math.round(side * scale)));
  const small = await createImageBitmap(new ImageData(new Uint8ClampedArray(rgba.buffer), width, height), { resizeWidth, resizeHeight, resizeQuality: 'medium' });
  const canvas = new OffscreenCanvas(resizeWidth, resizeHeight);
  canvas.getContext('2d')!.drawImage(small, 0, 0);
  small.close();
  return canvas.convertToBlob();
}

/** The pixels of the crop, a few rows at a time: a canvas for the whole of a large photo would be
 *  over the size iPhones allow, and take as much memory again as the photo. */
function* rowsOf(source: Source, { crop, turns }: Order): Generator<Uint8Array> {
  const { width: w, height: h } = source;
  const atOnce = 256; // 1 MB per 1000 pixels of width; more wasn't faster on any phone tried
  const canvas = new OffscreenCanvas(crop.width, Math.min(atOnce, crop.height));
  const context = canvas.getContext('2d', { willReadFrequently: true })!;
  context.imageSmoothingEnabled = false;
  // Replaces what's there and doesn't blend with it: half the time in Chrome on a slow phone.
  context.globalCompositeOperation = 'copy';
  const [a, b, c, d, e, f] = [[1, 0, 0, 1, 0, 0], [0, 1, -1, 0, h, 0], [-1, 0, 0, -1, w, h], [0, -1, 1, 0, 0, w]][turns & 3];
  for (let y = 0; y < crop.height; y += atOnce) {
    const rows = Math.min(atOnce, crop.height - y);
    context.setTransform(a, b, c, d, e - crop.x, f - crop.y - y);
    context.drawImage(source, 0, 0);
    yield new Uint8Array(context.getImageData(0, 0, crop.width, rows).data.buffer);
  }
}

let noise: boolean | undefined;

/** Some browsers (Brave, Tor, Firefox when set to resist fingerprinting) hand out altered pixels. */
function noisy(): boolean {
  if (noise === undefined) {
    const context = new OffscreenCanvas(16, 16).getContext('2d', { willReadFrequently: true })!;
    context.fillStyle = 'rgb(90 140 200)';
    context.fillRect(0, 0, 16, 16);
    const { data } = context.getImageData(0, 0, 16, 16);
    // A step or two is invisible, and rounding can cause it.
    noise = data.some((v, i) => Math.abs(v - [90, 140, 200, 255][i % 4]) > 4);
  }
  return noise;
}
