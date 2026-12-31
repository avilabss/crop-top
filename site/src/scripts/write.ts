import init from '../wasm/crop_top_wasm_write.js';
import wasmUrl from '../wasm/crop_top_wasm_write_bg.wasm?url';

export { write_bmp, write_gif, write_ico, write_png_with, write_tiff } from '../wasm/crop_top_wasm_write.js';
export const load = () => init({ module_or_path: wasmUrl });
