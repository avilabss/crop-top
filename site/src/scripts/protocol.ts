/** What the page and the worker say to each other. */
import type { FormatName } from './formats';

export interface Crop { x: number; y: number; width: number; height: number }

export interface Hidden { place?: string; taken?: string; camera?: string }

export interface Opened {
  /** After the camera's own rotation is applied. */
  width: number;
  height: number;
  /** Small enough to draw at every move of a finger. */
  preview: ImageBitmap;
  hidden: Hidden;
}

/** How much of each pixel stays, from 0 to 255, for the whole upright photo stretched to these sides. */
export interface Mask { width: number; height: number; alpha: Uint8Array<ArrayBuffer> }

/** Drawn by hand, to bring something back or take it away. In shares of the upright photo: the points of its
 *  width and height in turn, the radius of its longer side. */
export interface Stroke { keep: boolean; radius: number; points: number[] }

export interface Order {
  /** Quarter turns clockwise. The crop counts from the corner of the turned picture. */
  turns: number;
  crop: Crop;
  width: number;
  height: number;
  format: FormatName;
  /** Takes the background away. A colour `behind` is six hexadecimal digits, and without one it's transparent. */
  cut?: { behind?: string; strokes: Stroke[] };
  /** Of the file, in bytes. */
  min?: number;
  max?: number;
  dpi?: number;
  /** Whether the picture may get smaller than asked for, to meet the file size. */
  shrink?: boolean;
}

export interface Made {
  blob: Blob;
  width: number;
  height: number;
  /** Empty bytes added to reach the minimum. */
  padding: number;
  /** How many colours are left, when it took fewer to meet the size. */
  colours?: number;
  /** What to show instead, when the browser can't show the format. */
  shown?: Blob;
  /** Set when it can't meet the size. The blob is empty then, and the rest means nothing. */
  smallest?: number;
  /** The browser changes pixels on purpose, against fingerprinting. */
  noisy: boolean;
}

/** `load`: something of the site didn't arrive, for example without a connection on a first visit. */
/** `tooLarge`: a picture with fewer pixels may work. */
export type Problem = 'unreadable' | 'heic' | 'load' | 'tooLarge' | 'failed';

/** A decoded photo stays in the worker, under the id of the request that opened it, until the page
 *  closes it. Requests are done strictly one after the other. */
export type Request =
  /** `drawn`: what the page made of a file that browsers only draw in a document. */
  | { id: number; do: 'open'; file: File; drawn?: ImageBitmap }
  | { id: number; do: 'cut'; source: number; mask: Mask }
  | { id: number; do: 'make'; source: number; order: Order }
  | { id: number; do: 'close'; source: number };

export type Answer = { id: number; opened: Opened } | { id: number; cut: ImageBitmap } | { id: number; made: Made } | { id: number; problem: Problem };

/** Not an answer to anything: a part was loaded that isn't saved with the page, see `parts.ts`. */
export interface Used { used: string }
