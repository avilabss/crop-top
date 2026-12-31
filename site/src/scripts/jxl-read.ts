import start, { type JXLModule } from '@jsquash/jxl/codec/dec/jxl_dec.js';

let module: JXLModule | undefined;

export async function load() {
  const { decode } = module ??= await start({ noInitialRun: true });
  return async (file: Uint8Array<ArrayBuffer>) => {
    try {
      const pixels = decode(file);
      if (!pixels) throw new Error('not a JPEG XL that can be opened');
      return createImageBitmap(pixels);
    } catch (error) {
      module = undefined; // it may have run out of memory, after which this one can't be used any more
      throw error;
    }
  };
}
