"""Makes the pictures the browser test uses: python fixtures.py <folder>. Needs pillow, pillow-heif,
pillow-jxl-plugin, numpy.

All drawn here, so the repository holds no photo of anyone.
"""
import sys
from pathlib import Path

import numpy as np
import pillow_heif
import pillow_jxl  # noqa: F401, teaches Pillow the format
from PIL import Image, ImageDraw, ImageFilter

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
pillow_heif.register_heif_opener()
grain = np.random.default_rng(7)


def camera(image, amount=5):
    """The noise and softness of a phone camera, which is what makes a photo hard to compress."""
    pixels = np.asarray(image.filter(ImageFilter.GaussianBlur(1.2)), np.float32)
    noise = grain.normal(0, amount, pixels.shape[:2] + (1,)) + grain.normal(0, amount / 2, pixels.shape)
    return Image.fromarray(np.clip(pixels + noise, 0, 255).astype(np.uint8))


def portrait(w, h):
    small = Image.new("RGB", (900, 1200), (226, 224, 216))
    d = ImageDraw.Draw(small)
    d.ellipse((230, 170, 670, 800), fill=(30, 22, 20))
    d.rounded_rectangle((120, 860, 780, 1300), 160, fill=(120, 26, 48))
    d.rectangle((385, 700, 515, 900), fill=(128, 80, 56))
    d.ellipse((285, 250, 615, 760), fill=(141, 90, 64))
    for x in (370, 530):
        d.ellipse((x - 38, 455, x + 38, 495), fill=(245, 243, 238))
        d.ellipse((x - 17, 458, x + 17, 492), fill=(38, 24, 18))
        d.arc((x - 48, 405, x + 48, 470), 200, 340, fill=(25, 18, 16), width=9)
    d.line((450, 480, 436, 580, 462, 584), fill=(108, 66, 46), width=6)
    d.arc((385, 590, 515, 670), 20, 160, fill=(120, 40, 44), width=14)
    for i in range(160):
        x = 240 + i * 2.6
        d.line((x, 330 - 150 * np.sin(i / 160 * np.pi), x + 8 * np.sin(i), 340), fill=(18 + i % 25, 14, 13), width=2)
    # Red in the top left corner, to see at once whether a photo came out turned.
    d.rectangle((0, 0, 60, 60), fill=(200, 30, 30))
    return camera(small.resize((w, h), Image.LANCZOS))


def signature(w, h):
    image = Image.new("RGB", (w, h), (214, 212, 204))
    d = ImageDraw.Draw(image)
    t = np.linspace(0, 1, 900)
    x = w * (0.12 + 0.72 * t) + w * 0.03 * np.sin(t * 60)
    y = h * 0.5 + h * 0.2 * np.sin(t * 47) * (1 - t * 0.6) + h * 0.06 * np.cos(t * 19)
    d.line(list(zip(x, y)), fill=(28, 26, 34), width=max(3, w // 200), joint="curve")
    return camera(image, 4)


def exif(orientation):
    e = Image.Exif()
    e[0x0112] = orientation
    e[0x010F], e[0x0110] = "Test", "Camera One"
    e.get_ifd(0x8769)[0x9003] = "2026:12:26 10:20:30"
    e.get_ifd(0x8825).update({1: "N", 2: (28.0, 36.0, 50.4), 3: "E", 4: (77.0, 12.0, 32.4)})
    return e


face = portrait(3000, 4000)
# As phones held upright save it: the sensor's rows sideways, and a note to turn them.
face.transpose(Image.ROTATE_90).save(out / "photo.jpg", quality=92, exif=exif(6))
signature(3000, 1300).save(out / "signature.jpg", quality=90)
face.resize((1500, 2000)).save(out / "photo.heic", quality=80)
Image.new("RGB", (90, 100), (120, 90, 70)).save(out / "tiny.png")
logo = Image.new("RGBA", (640, 480), (0, 0, 0, 0))
ImageDraw.Draw(logo).ellipse((80, 40, 560, 440), fill=(11, 107, 87, 255))
logo.save(out / "logo.png")
face.resize((1200, 1600)).save(out / "photo.webp", quality=85)
face.resize((1200, 1600)).save(out / "photo.avif", quality=70)
small = face.resize((600, 800))
# For a TIFF, Pillow only passes on the place and time it has read itself, and only without compression.
read = Image.Exif()
read.load(exif(1).tobytes())
small.save(out / "photo.tif", exif=read)
# The plugin leaves out the four bytes that the format wants before it.
small.save(out / "photo.jxl", quality=90, exif=bytes(4) + exif(1).tobytes().removeprefix(b"Exif\0\0"))
small.save(out / "photo.bmp")
# Moves, and starts with the photo.
small.save(out / "photo.gif", save_all=True, append_images=[Image.new("RGB", small.size)], duration=500)
logo.resize((64, 48)).save(out / "logo.ico", sizes=[(64, 48), (16, 12)])
# Has a shape but no size of its own.
(out / "drawing.svg").write_text("""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 30">
<rect width="20" height="15" fill="#c81e1e"/><circle cx="30" cy="22" r="6" fill="#0b6b57"/></svg>""")
(out / "wide.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg" width="800" viewBox="0 0 100 100"><rect width="100" height="100" fill="#c81e1e"/></svg>')
# Without a shape. Green at the bottom.
(out / "one-side.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg" width="100"><rect width="100" height="100" fill="#c81e1e"/><rect y="100" width="100" height="50" fill="#0b6b57"/></svg>')
(out / "broken.jpg").write_bytes(b"not a picture")
if "--large" in sys.argv:
    # What a 108-megapixel phone camera saves.
    face.resize((9000, 12000), Image.BICUBIC).save(out / "large.jpg", quality=90)
