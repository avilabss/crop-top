export type Container = 'heic' | 'tiff' | 'jxl';

/** What a file that the browser can't open may be, by how it starts. */
export function containerOf(bytes: Uint8Array): Container | undefined {
  const start = String.fromCharCode(...bytes.subarray(0, 32));
  // By ISO/IEC 14496-12: four bytes of length, "ftyp", the main kind of file, four bytes of version, then the
  // other kinds it counts as. 32 bytes reach the first four of those. The names are HEIC's own, and mif1,
  // which any picture in this container can have, AVIF too.
  if (start.startsWith('ftyp', 4) && /hei[cxms]|hevc|mif1/.test(start)) return 'heic';
  if (/^(II[*+]\0|MM\0[*+])/.test(start)) return 'tiff'; // + is the kind for more than 4 GB
  if (start.startsWith('\xff\x0a') || start.startsWith('JXL ', 4)) return 'jxl';
  return undefined;
}
