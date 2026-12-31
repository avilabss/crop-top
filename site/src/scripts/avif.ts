import start, { type AVIFModule } from '@jsquash/avif/codec/enc/avif_enc.js';
import { defaultOptions } from '@jsquash/avif/meta.js';

let module: AVIFModule | undefined;

/** libaom at its fastest, which scored within 2 points of speed 6 on SSIMULACRA2 in a ninth of the time. */
export async function load() {
  const { encode } = module ??= await start({ noInitialRun: true });
  return (rgba: Uint8Array<ArrayBuffer>, width: number, height: number, quality: number) => {
    try {
      return encode(rgba, width, height, { ...defaultOptions, quality, speed: 10 });
    } catch (error) {
      module = undefined; // out of memory, after which this one can't be used any more
      throw error;
    }
  };
}
