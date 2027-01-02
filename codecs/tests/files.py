"""Makes the files files.rs and apps.rs open: uv run --with pillow --with tifffile --with numpy python codecs/tests/files.py

Each is 24 × 16 pixels, blue with a red upper left corner of 8 × 8; grey ones have the same in dark and light.
"""
import subprocess
from pathlib import Path

import numpy as np
import tifffile
from PIL import Image, ImageCms

out = Path(__file__).parent / "files"
colour = np.full((16, 24, 3), (30, 60, 200), np.uint8)
colour[:8, :8] = (200, 30, 30)
image = Image.fromarray(colour)
grey = np.full((16, 24), 51, np.uint8)
grey[:8, :8] = 204

image.save(out / "lzw.tif", compression="tiff_lzw")
image.save(out / "deflate.tif", compression="tiff_adobe_deflate")
image.save(out / "packbits.tif", compression="packbits")
image.save(out / "jpeg.tif", compression="jpeg", quality=95)
image.quantize(4).save(out / "listed.tif", compression="tiff_lzw")
image.convert("CMYK").save(out / "cmyk.tif")
Image.fromarray(grey > 100).save(out / "fax.tif", compression="group4")
Image.fromarray(grey > 100).save(out / "two-shades.tif")
Image.fromarray(grey).save(out / "grey.tif")
# Clear outside the corner.
image.putalpha(Image.fromarray(np.where(grey > 100, 255, 0).astype(np.uint8)))
image.save(out / "clear.tif", compression="tiff_lzw")
# Lies on its side, with the note to turn it upright.
Image.fromarray(colour).transpose(Image.ROTATE_90).save(out / "turned.tif", tiffinfo={274: 6})
tifffile.imwrite(out / "deep.tif", colour.astype(np.uint16) * 257, photometric="rgb")
tifffile.imwrite(out / "point.tif", (colour / 255).astype(np.float32), photometric="rgb")
tifffile.imwrite(out / "planes.tif", np.moveaxis(colour, 2, 0), photometric="rgb", planarconfig="separate")
tifffile.imwrite(out / "deep-planes.tif", np.moveaxis(colour.astype(np.uint16) * 257, 2, 0), photometric="rgb", planarconfig="separate")
tifffile.imwrite(out / "tiles.tif", colour, photometric="rgb", tile=(16, 16), byteorder=">")
listed = (grey < 100).astype(np.uint8)
colours = np.zeros((3, 256), np.uint16)
colours[:, 0], colours[:, 1] = np.array((200, 30, 30)) * 257, np.array((30, 60, 200)) * 257
tifffile.imwrite(out / "listed-big-endian.tif", listed, photometric="palette", colormap=colours, byteorder=">")

# One that moves, for apps.rs.
subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=32x24:rate=5:duration=1",
                "-c:v", "libaom-av1", out / "moves.avif"], check=True)
