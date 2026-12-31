import init from '../wasm/crop_top_wasm_webp.js';
import wasmUrl from '../wasm/crop_top_wasm_webp_bg.wasm?url';

export { write_webp } from '../wasm/crop_top_wasm_webp.js';
export const load = () => init({ module_or_path: wasmUrl });
