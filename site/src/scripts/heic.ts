import init, { read_heic } from '../wasm/crop_top_wasm_heic.js';
import wasmUrl from '../wasm/crop_top_wasm_heic_bg.wasm?url';

// The names WebCodecs gives to the numbers of ITU-T H.273. TypeScript doesn't know all of them yet.
const PRIMARIES: Record<number, string> = { 1: 'bt709', 5: 'bt470bg', 6: 'smpte170m', 9: 'bt2020', 12: 'smpte432' };
const TRANSFERS: Record<number, string> = { 1: 'bt709', 6: 'smpte170m', 8: 'linear', 13: 'iec61966-2-1', 16: 'pq', 18: 'hlg' };
const MATRICES: Record<number, string> = { 0: 'rgb', 1: 'bt709', 5: 'bt470bg', 6: 'smpte170m', 9: 'bt2020-ncl' };

/** To be called once before `decodeHeic`. Fails when the file can't be fetched. */
export const load = () => init({ module_or_path: wasmUrl });

/** Decodes an iPhone photo with the system's own video decoder, tile by tile. `undefined` when the
 *  system can't read HEVC. */
export async function decodeHeic(file: Uint8Array): Promise<OffscreenCanvas | undefined> {
  const layout = read_heic(file);
  if (!layout) return;
  const { width, height, tile_width, tile_height, tiles, codec, description, turns } = layout;
  const config: VideoDecoderConfig = {
    codec,
    description: description as Uint8Array<ArrayBuffer>,
    codedWidth: tile_width,
    codedHeight: tile_height,
    colorSpace: {
      primaries: PRIMARIES[layout.primaries],
      transfer: TRANSFERS[layout.transfer],
      matrix: MATRICES[layout.matrix],
      fullRange: layout.full_range,
    } as VideoColorSpaceInit,
  };
  if (!(await VideoDecoder.isConfigSupported(config).catch(() => undefined))?.supported) return;

  const upright = turns % 2 === 0;
  const canvas = new OffscreenCanvas(upright ? width : height, upright ? height : width);
  const context = canvas.getContext('2d')!;
  // Anticlockwise quarter turns, as HEIC counts them.
  context.setTransform(...([[1, 0, 0, 1, 0, 0], [0, -1, 1, 0, 0, width], [-1, 0, 0, -1, width, height], [0, 1, -1, 0, height, 0]][turns] as
    [number, number, number, number, number, number]));

  const columns = Math.ceil(width / tile_width);
  let failure: DOMException | undefined;
  const decoder = new VideoDecoder({
    output(frame) {
      const n = frame.timestamp;
      context.drawImage(frame, (n % columns) * tile_width, Math.floor(n / columns) * tile_height);
      frame.close();
    },
    error: (e) => (failure = e),
  });
  decoder.configure(config);
  for (let n = 0; n < tiles.length / 2; n++) {
    const [offset, length] = [tiles[n * 2], tiles[n * 2 + 1]];
    decoder.decode(new EncodedVideoChunk({ type: 'key', timestamp: n, data: file.subarray(offset, offset + length) as Uint8Array<ArrayBuffer> }));
  }
  await decoder.flush();
  decoder.close();
  if (failure) throw failure;
  return canvas;
}
