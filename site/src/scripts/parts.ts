/** What few people need is a file of its own, loaded when it's first used: `offline.mjs` names them all. */

import type { Problem, Used } from './protocol';

/** Ends a request with a reason that the page has words for. */
export class Trouble extends Error {
  constructor(readonly problem: Problem) { super(problem); }
}

/** For a file of the site. There may be no connection, and this one not saved because it was never used. */
export const arrived = <T>(file: Promise<T>): Promise<T> => file.catch((error) => {
  console.error(error);
  throw new Trouble('load');
});

/** Tells the page, which has it saved for use without a connection. */
const used = (name: string) => self.postMessage({ used: name } satisfies Used);

async function part<T>(name: string, load: () => Promise<T>): Promise<T> {
  const loaded = await arrived(load());
  used(name);
  return loaded;
}

/** Only used once it has opened a picture: on Windows it may turn out that the system can't. */
export async function heic(): Promise<typeof import('./heic').decodeHeic> {
  const { decodeHeic, load } = await arrived(import('./heic'));
  await arrived(load());
  return async (file) => {
    const picture = await decodeHeic(file);
    if (picture) used('heic');
    return picture;
  };
}

export const tiff = () => part('tiff', async () => {
  const { load, readTiff } = await import('./tiff');
  await load();
  return readTiff;
});

export const jxlReader = () => part('jxl-read', async () => (await import('./jxl-read')).load());

export const jxlWriter = () => part('jxl-write', async () => (await import('./jxl-write')).load());

export const avifWriter = () => part('avif', async () => (await import('./avif')).load());

export const webpWriter = () => part('webp', async () => {
  const { load, write_webp } = await import('./webp');
  await load();
  return write_webp;
});

export const writers = () => part('write', async () => {
  const { load, ...writers } = await import('./write');
  await load();
  return writers;
});

/** The engine that finds the background belongs to the same part, see `cut-out.ts`. */
export const cutter = () => part('cut', async () => {
  const { Cutout, load } = await import('./mask');
  await load();
  return Cutout;
});
