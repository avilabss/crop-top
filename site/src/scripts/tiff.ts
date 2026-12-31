import init, { read_tiff } from '../wasm/crop_top_wasm_tiff.js';
import wasmUrl from '../wasm/crop_top_wasm_tiff_bg.wasm?url';

export const load = () => init({ module_or_path: wasmUrl });

/** Pixels. About 1 GB while it opens, a quarter of what a page's WebAssembly can have at all. */
const MOST = 120e6;

export async function readTiff(file: Uint8Array): Promise<ImageBitmap> {
  const opened = read_tiff(file, MOST);
  const pixels = new ImageData(new Uint8ClampedArray(opened.rgba as Uint8Array<ArrayBuffer>), opened.width, opened.height);
  opened.free();
  return createImageBitmap(pixels);
}
