import init, { Cutout } from '../wasm/crop_top_wasm_cut.js';
import wasmUrl from '../wasm/crop_top_wasm_cut_bg.wasm?url';

export { Cutout };

export const load = () => init({ module_or_path: wasmUrl });
