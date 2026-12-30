import type { CutAnswer, CutRequest, Quality } from './cut-out';
import type { Mask, Used } from './protocol';

/** Bytes to download: `packed` as they come over the line, `engine` also unpacked, which is how they're counted. */
export interface Sizes { fine: number; quick: number; engine: { packed: number; unpacked: number } }

/** `stopped`: nobody waits for it any more. */
export type CutProblem = 'load' | 'device' | 'stopped';

/** Milliseconds to wait for a mask or for a model to start before giving up. The slowest phone it works on needs
 *  20 seconds for the one and 5 for the other. */
const PATIENCE = 90_000;

/** Milliseconds after a picture before the memory is given back, when nobody said that it was the last one. The
 *  next of several comes after this one is saved, for which the slowest phone takes up to 14 seconds. */
const IDLE = 20_000;

/** Not on iPhones and iPads with iOS 16. On an iPhone 8, which can't have a newer one, the engine never finishes and
 *  the page stops answering, so there's nothing to try out. An iPad says it's a Mac, but no Mac has a touch screen.
 *  Safari has `canParse` since 17. */
export const POSSIBLE = !navigator.vendor.startsWith('Apple') || !navigator.maxTouchPoints || 'canParse' in URL;

/** Runs `cut-out.ts`, one picture after the other. */
export class Background {
  quality?: Quality;
  private worker?: Worker;
  private settle?: (answer: Mask | CutProblem) => void;
  private queue: Promise<unknown> = Promise.resolve();
  /** Goes up with every stop, so that what was asked for before it isn't begun. */
  private stops = 0;
  private timer = 0;

  /** `progress` says how many bytes have arrived, or nothing once it's looking at the picture. */
  constructor(private sizes: Sizes, private progress: (got?: number) => void, private used: (part: Used) => void) {}

  /** All that has to be downloaded for a quality, in bytes. */
  size(quality: Quality) { return this.sizes[quality] + this.sizes.engine.packed; }

  /** Takes the best one that's saved on this device already. Nothing is downloaded before someone chose. */
  async recall() {
    if (!('caches' in window)) return;
    try {
      for (const quality of ['fine', 'quick'] as const) {
        const name = `crop-top-part-cut-${quality}`;
        // Where there was no room for the file, an empty one is left.
        if (await caches.has(name) && (await (await caches.open(name)).keys()).length) return void (this.quality ??= quality);
      }
    } catch (error) {
      console.error(error); // the browser is set to save nothing, so nothing is saved
    }
  }

  /** What stays of a picture, which is copied. */
  async mask(picture: ImageBitmap | HTMLCanvasElement): Promise<Mask | CutProblem> {
    const [copy, stops] = [createImageBitmap(picture), this.stops];
    const mine = this.queue.then(async () => {
      const own = await copy;
      const mask = stops === this.stops ? await this.work(own) : 'stopped';
      own.close(); // unless it went to the worker
      return mask;
    }).catch((error) => {
      console.error(error); // no memory for the copy
      return 'device' as const;
    });
    this.queue = mine;
    return mine;
  }

  /** Ends the work and gives its memory back. */
  stop(why: CutProblem = 'stopped') {
    this.stops++;
    clearTimeout(this.timer);
    this.worker?.terminate();
    this.worker = undefined;
    this.settle?.(why);
  }

  private work(picture: ImageBitmap): Promise<Mask | CutProblem> {
    return new Promise<Mask | CutProblem>((settle) => {
      this.settle = settle;
      clearTimeout(this.timer);
      const waited = () => {
        clearTimeout(this.timer);
        this.timer = window.setTimeout(() => this.stop('device'), PATIENCE);
      };
      const ask = (request: CutRequest, transfer: Transferable[] = []) => this.worker!.postMessage(request, transfer);
      const look = () => {
        this.progress();
        waited();
        ask({ picture }, [picture]);
      };
      const fresh = !this.worker;
      this.worker ??= new Worker(new URL('./cut-out.ts', import.meta.url), { type: 'module' });
      this.worker.onerror = () => this.stop('load');
      this.worker.onmessage = ({ data }: MessageEvent<CutAnswer>) => {
        if ('got' in data) {
          this.progress(data.got);
          // Everything is here, so from now on it's the device that takes its time.
          if (data.got > this.size(this.quality!) - 1) waited();
        } else if ('used' in data) this.used(data);
        else if ('ready' in data) look();
        else if ('mask' in data) settle(data.mask);
        else this.stop(data.problem);
      };
      if (!fresh) return look();
      this.progress(0);
      ask({ load: this.quality!, engineBytes: this.sizes.engine.unpacked, engineSize: this.sizes.engine.packed });
    }).finally(() => {
      clearTimeout(this.timer);
      this.settle = undefined;
      if (this.worker) this.timer = window.setTimeout(() => this.stop(), IDLE);
    });
  }
}
