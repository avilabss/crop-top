import start, { type JXLModule } from '@jsquash/jxl/codec/enc/jxl_enc.js';
import { defaultOptions } from '@jsquash/jxl/meta.js';

let module: JXLModule | undefined;

/** libjxl at effort 3, which scored within 3 points of its usual 7 on SSIMULACRA2 in a sixth of the time. */
export async function load() {
  const { encode } = module ??= await start({ noInitialRun: true });
  return (rgba: Uint8Array<ArrayBuffer>, width: number, height: number, quality: number) => {
    try {
      return encode(rgba, width, height, { ...defaultOptions, quality, effort: 3 });
    } catch (error) {
      module = undefined; // out of memory, after which this one can't be used any more
      throw error;
    }
  };
}
