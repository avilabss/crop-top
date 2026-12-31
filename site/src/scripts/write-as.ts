import { FORMATS, type FormatName } from './formats';
import { Trouble, avifWriter, jxlWriter, webpWriter, writers } from './parts';
import type { Order } from './protocol';
import type { Write } from './search';
import { set_png_resolution } from '../wasm/crop_top_wasm.js';

type Pixels = Uint8Array<ArrayBuffer>;

/** Gets a format ready, and then a picture, to be written as often as the search for a file size needs. In two
 *  steps, so that a size the browser can't write is known before memory is taken for its pixels. JPEG isn't
 *  among them: the core writes it, and does its own search. */
export async function writeAs({ format, dpi, shrink }: Order, width: number, height: number): Promise<(rgba: Pixels) => Write> {
  const by = (encode: (...all: [Pixels, number, number, number]) => Uint8Array | null) => (rgba: Pixels): Write => async (quality) => {
    try {
      const file = encode(rgba, width, height, quality);
      if (file) return file as Uint8Array<ArrayBuffer>;
    } catch (error) {
      console.error(error);
    }
    // Out of memory, which 108 megapixels are for AVIF and JPEG XL.
    throw new Trouble('tooLarge');
  };
  switch (format) {
    case 'png': {
      const write = byCanvas('png', width, height);
      return (rgba) => async () => {
        const file = await write(rgba)(0);
        return dpi ? set_png_resolution(file, dpi) as typeof file : file;
      };
    }
    case 'webp': return await browserWritesWebp() ? byCanvas('webp', width, height) : by(await webpWriter());
    case 'avif': return by(await avifWriter());
    case 'jxl': return by(await jxlWriter());
  }
  const { write_bmp, write_gif, write_ico, write_tiff } = await writers();
  switch (format) {
    case 'gif': return by(write_gif);
    case 'tiff': return by((rgba) => write_tiff(rgba, width, height, dpi));
    case 'bmp': return by((rgba) => write_bmp(rgba, width, height, dpi));
    // One that was given a size is that size and no other.
    case 'ico': return by((rgba) => write_ico(rgba, width, height, Boolean(shrink)));
    default: throw new Error(`no way to write ${format}`);
  }
}

/** A PNG with a list of colours, for one that's too large with all of them. The quality is how many. Empty when
 *  that isn't possible, because its edges fade into transparency. */
export async function withFewerColours(rgba: Pixels, width: number, height: number, dpi?: number): Promise<Write> {
  const { write_png_with } = await writers();
  return async (colours) => {
    const file = write_png_with(rgba, width, height, colours);
    return (file && dpi ? set_png_resolution(file, dpi) : file ?? new Uint8Array()) as Uint8Array<ArrayBuffer>;
  };
}

function byCanvas(name: FormatName, width: number, height: number): (rgba: Pixels) => Write {
  const canvas = canvasOf(width, height);
  return (rgba) => {
    canvas.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer), width, height), 0, 0);
    return async (quality) => {
      const blob = await canvas.convertToBlob({ type: FORMATS[name].mime, quality: quality / 100 });
      return new Uint8Array(await blob.arrayBuffer());
    };
  };
}

/** Fails when the browser can't hold one so large. Older iPhones draw nothing in a canvas over 4096 × 4096 and tell
 *  only when the file is written. */
function canvasOf(width: number, height: number): OffscreenCanvas {
  const canvas = new OffscreenCanvas(width, height);
  const context = canvas.getContext('2d')!;
  context.fillRect(0, 0, 1, 1);
  if (!context.getImageData(0, 0, 1, 1).data[3]) throw new Trouble('tooLarge');
  return canvas;
}

let webp: Promise<boolean> | undefined;

/** Safari can't, and hands back a PNG. */
function browserWritesWebp(): Promise<boolean> {
  return webp ??= new OffscreenCanvas(1, 1).convertToBlob({ type: 'image/webp' }).then((blob) => blob.type === 'image/webp', () => false);
}
