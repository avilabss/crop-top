/** Finds out what stays when the background goes, on a worker of its own: it takes several hundred megabytes of
 *  memory, which only the end of the worker gives back, and an old phone may not survive it. */

import * as engine from 'onnxruntime-web/wasm';
import glueUrl from 'onnxruntime-web/ort-wasm-simd-threaded.mjs?url';
import engineUrl from 'onnxruntime-web/ort-wasm-simd-threaded.wasm?url';
import fineUrl from '../../../models/fine.model?url';
import quickUrl from '../../../models/quick.model?url';
import type { Mask, Used } from './protocol';

export type Quality = 'fine' | 'quick';

export type CutRequest = { load: Quality; engineBytes: number; engineSize: number } | { picture: ImageBitmap };

export type CutAnswer =
  /** Bytes that arrived so far. */
  | { got: number }
  | { ready: true }
  | { mask: Mask }
  | { problem: 'load' | 'device' }
  | Used;

const say = (answer: CutAnswer) => self.postMessage(answer);

/** The pictures each model wants: squares, whatever the photo's shape. The first has the size of the mask. */
const MODELS = {
  fine: { url: fineUrl, sides: [1024, 640] },
  quick: { url: quickUrl, sides: [320] },
};

/** The most memory the engine may take, in pages of 64 KB: 1 GB, where the finer model needs 0.45. It would reserve
 *  addresses for 4. An iPhone 15 has room for three such reservations, and Safari gives back that of an ended worker
 *  only seconds later: after leaving the page and coming back a few times, there was no room left. */
const MOST = 16384;
const Memory = WebAssembly.Memory;
WebAssembly.Memory = class extends Memory {
  constructor(about: WebAssembly.MemoryDescriptor) { super({ ...about, maximum: MOST }); }
};

let session: engine.InferenceSession;
let quality: Quality;

self.onmessage = async ({ data }: MessageEvent<CutRequest>) => {
  if ('load' in data) {
    let got = 0;
    quality = data.load;
    // The engine arrives unpacked, but what counts for someone's connection is the packed size.
    const packed = data.engineSize / data.engineBytes;
    const code = fetched(engineUrl, 'cut', (bytes) => say({ got: got += bytes * packed }));
    const model = fetched(MODELS[quality].url, `cut-${quality}`, (bytes) => say({ got: got += bytes }));
    await tried(async () => {
      engine.env.wasm.wasmPaths = { mjs: glueUrl };
      engine.env.wasm.wasmBinary = await arrived(code);
      // Four were as fast as eight on the phones tried, whose other processors are slow ones. Without the headers
      // that `vercel.json` sets, browsers allow only one.
      engine.env.wasm.numThreads = self.crossOriginIsolated ? Math.min(4, navigator.hardwareConcurrency) : 1;
      const file = await arrived(model);
      const unpacked = new Blob([file]).stream().pipeThrough(new DecompressionStream('gzip'));
      session = await engine.InferenceSession.create(new Uint8Array(await new Response(unpacked).arrayBuffer()), { executionProviders: ['wasm'] });
      say({ ready: true });
    });
  } else {
    await tried(async () => say({ mask: await maskOf(data.picture) }));
  }
};

class NotArrived extends Error {}

const arrived = <T>(file: Promise<T>): Promise<T> => file.catch((error) => {
  console.error(error);
  throw new NotArrived();
});

async function tried(work: () => Promise<void>) {
  try {
    await work();
  } catch (error) {
    console.error(error);
    say({ problem: error instanceof NotArrived ? 'load' : 'device' });
  }
}

/** One of the site's files, counted as it arrives and saved for use without a connection. The service worker
 *  would load it a second time for that. */
async function fetched(url: string, part: string, count: (bytes: number) => void): Promise<Uint8Array<ArrayBuffer>> {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${response.status} for ${url}`);
  const pieces: Uint8Array<ArrayBuffer>[] = [];
  const reader = response.body!.getReader();
  for (let piece = await reader.read(); !piece.done; piece = await reader.read()) {
    pieces.push(piece.value);
    count(piece.value.length);
  }
  const file = new Blob(pieces);
  try {
    // The name is the service worker's, in `sw.js`.
    const saved = await caches.open(`crop-top-part-${part}`);
    const type = response.headers.get('content-type') ?? '';
    if (!(await saved.match(url))) await saved.put(url, new Response(file, { headers: { 'content-type': type } }));
    say({ used: part }); // for the rest of the part
  } catch (error) {
    console.error(error); // no room, or a private window. It works without
  }
  return new Uint8Array(await file.arrayBuffer());
}

async function maskOf(picture: ImageBitmap): Promise<Mask> {
  const { sides } = MODELS[quality];
  const feeds = Object.fromEntries(session.inputNames.map((name, i) => [name, input(picture, sides[i])]));
  picture.close();
  const found = (await session.run(feeds))[session.outputNames[0]].data as Float32Array;
  let [low, high] = [0, 1];
  // The small model's numbers mean nothing by themselves, only compared with each other.
  if (quality === 'quick') [low, high] = found.reduce(([low, high], v) => [Math.min(low, v), Math.max(high, v)], [Infinity, -Infinity]);
  const alpha = Uint8Array.from(found, (v) => Math.round(255 * Math.min(1, Math.max(0, (v - low) / (high - low || 1)))));
  return { width: sides[0], height: sides[0], alpha };
}

/** Red, green and blue one after the other, brought to the mean and spread of ImageNet's photos, which both models
 *  were trained with. */
function input(picture: ImageBitmap, side: number): engine.Tensor {
  const context = new OffscreenCanvas(side, side).getContext('2d', { willReadFrequently: true })!;
  // What's see-through already would be black otherwise, like much of what's drawn on it.
  context.fillStyle = '#fff';
  context.fillRect(0, 0, side, side);
  context.imageSmoothingQuality = 'high';
  context.drawImage(picture, 0, 0, side, side);
  const { data } = context.getImageData(0, 0, side, side);
  const values = new Float32Array(3 * side * side);
  [[0.485, 0.229], [0.456, 0.224], [0.406, 0.225]].forEach(([mean, spread], c) => {
    for (let i = 0; i < side * side; i++) values[c * side * side + i] = (data[i * 4 + c] / 255 - mean) / spread;
  });
  return new engine.Tensor('float32', values, [1, 3, side, side]);
}
