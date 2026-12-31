/** What the site writes. The short names are in links and stay for good: `docs/product.md`. */

/** How far a file may go to meet a size, in the format's own numbers, which don't compare with those of
 *  another one. */
export interface Qualities {
  /** Below it, faces break up and someone may not be recognised. */
  lowest: number;
  /** Where fewer pixels start to look better than less quality. */
  good: number;
  /** Without a file size to meet: hard to tell from the original. */
  usual: number;
  highest: number;
}

export interface Format {
  label: string;
  mime: string;
  ending: string;
  /** Always in sight. The others are behind "More formats". */
  front: boolean;
  /** Without it, what's see-through becomes white. */
  transparent: boolean;
  /** Notes how large to print the picture. */
  resolution: boolean;
  /** The most pixels a side can have. PNG, TIFF, BMP, AVIF and JPEG XL hold as many as JPEG or more, and the page
   *  itself doesn't enlarge to over 20,000. */
  longest: number;
  /** None for a format that keeps every pixel and so has one size only. JPEG's are in the core. */
  qualities?: Qualities;
}

// On SSIMULACRA2, over 3 photos of 1200 × 900, JPEG scores 73 at quality 75 and 84 at 90. The others' `good` and
// `usual` are where they score the same. Their `lowest` scores 40 to 45, where photos are still easy to recognise.
export const FORMATS = {
  jpeg: { label: 'JPEG', mime: 'image/jpeg', ending: 'jpg', front: true, transparent: false, resolution: true, longest: 65_535 },
  png: { label: 'PNG', mime: 'image/png', ending: 'png', front: true, transparent: true, resolution: true, longest: 65_535 },
  webp: {
    label: 'WebP', mime: 'image/webp', ending: 'webp', front: true, transparent: true, resolution: false, longest: 16_383,
    // 100 would be a different, lossless kind of file in Chrome.
    qualities: { lowest: 20, good: 80, usual: 90, highest: 99 },
  },
  avif: {
    label: 'AVIF', mime: 'image/avif', ending: 'avif', front: false, transparent: true, resolution: false, longest: 65_535,
    qualities: { lowest: 40, good: 70, usual: 85, highest: 100 },
  },
  gif: {
    label: 'GIF', mime: 'image/gif', ending: 'gif', front: false, transparent: true, resolution: false, longest: 65_535,
    // Colours. Fewer than all 256 look worse than fewer pixels do, and under 16 a photo is hard to recognise.
    qualities: { lowest: 16, good: 256, usual: 256, highest: 256 },
  },
  tiff: { label: 'TIFF', mime: 'image/tiff', ending: 'tif', front: false, transparent: true, resolution: true, longest: 65_535 },
  bmp: { label: 'BMP', mime: 'image/bmp', ending: 'bmp', front: false, transparent: false, resolution: true, longest: 65_535 },
  ico: { label: 'ICO', mime: 'image/x-icon', ending: 'ico', front: false, transparent: true, resolution: false, longest: 256 },
  jxl: {
    label: 'JPEG XL', mime: 'image/jxl', ending: 'jxl', front: false, transparent: true, resolution: false, longest: 65_535,
    qualities: { lowest: 20, good: 78, usual: 90, highest: 99 }, // 100 is lossless and three times as large
  },
} satisfies Record<string, Format>;

export type FormatName = keyof typeof FORMATS;

export const format = (name: FormatName): Format => FORMATS[name];
