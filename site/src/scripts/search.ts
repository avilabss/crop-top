import type { Qualities } from './formats';

/** Writes the picture at a quality of its format. */
export type Write = (quality: number) => Promise<Uint8Array<ArrayBuffer>>;

interface Tried { quality: number; file: Uint8Array<ArrayBuffer> }

/** The best file under the maximum, or one over it when there is none. Every try costs an encode, so each
 *  goes where the sizes so far say that the limit is. */
export async function best(write: Write, qualities: Qualities | undefined, min = 0, max = Infinity, shrink = false): Promise<Tried> {
  const attempt = async (quality: number): Promise<Tried> => ({ quality, file: await write(quality) });
  if (!qualities) return attempt(0);
  const { lowest, good, usual, highest } = qualities;
  if (max === Infinity) {
    const first = await attempt(usual);
    return first.file.length >= min || usual === highest ? first : attempt(highest);
  }

  // When it may shrink, anything worse than `good` means fewer pixels, and most first tries are far too large.
  const least = shrink ? good : lowest;
  let fits = await attempt(shrink ? good : usual);
  let over: Tried | undefined;
  if (fits.file.length > max) {
    over = fits;
    if (over.quality === least) return over;
    fits = await attempt(least);
    if (fits.file.length > max) return fits;
  }
  // Within 3 percent of the limit no one sees a difference to an even better one.
  for (let tries = 1; fits.quality < highest && fits.file.length < max * 0.97; tries++) {
    const next: Tried = await attempt(over ? between(fits, over, max, tries) : fits.quality < usual ? usual : highest);
    if (next.file.length > max) over = next;
    else fits = next;
    if (over && over.quality - fits.quality <= 1) break;
  }
  return fits;
}

/** A file's size grows by about the same factor with each step of quality. */
function between(fits: Tried, over: Tried, max: number, tries: number): number {
  const [low, high] = [fits.quality + 1, over.quality - 1];
  // Halfway now and then, for a picture whose sizes don't follow that. Every third time is a choice: a format's
  // files follow it less evenly than JPEG, where the core does it every fourth.
  if (tries % 3 === 0) return (low + high) >> 1;
  // Aims at the middle of the last 3 percent, so that a small miss either way still ends the search.
  const share = Math.log((max * 0.985) / fits.file.length) / Math.log(over.file.length / fits.file.length);
  return Math.min(high, Math.max(low, Math.round(fits.quality + share * (over.quality - fits.quality))));
}
