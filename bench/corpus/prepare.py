"""Makes the encoder test pictures: crops of photos in common small sizes, and signatures.

uv run --with 'opencv-python-headless<5' --with numpy python prepare.py <folder of photos> <out>

photos.tsv lists the photos used, all from Wikimedia Commons, with the size they were downloaded in.
"""
import sys
from pathlib import Path

import cv2
import numpy as np

# width, height, limit in bytes. Limits use 1 KB = 1000 bytes, the stricter reading.
PHOTO = [(200, 230, 20_000), (200, 230, 50_000), (350, 450, 50_000), (600, 600, 50_000), (1200, 1600, 100_000)]
SIGNATURE = [(140, 60, 10_000), (280, 80, 20_000), (600, 200, 20_000), (1000, 400, 30_000)]


def face_crop(img, aspect, faces):
    """The largest crop of this shape around the main face, or the middle of the picture without one."""
    h, w = img.shape[:2]
    if len(faces):
        x, y, fw, fh = max(faces, key=lambda f: f[2] * f[3])
        # Twice the found face, with its middle a little above the crop's: head and shoulders.
        ch = min(h, fh * 2.0)
        cw = ch * aspect
        if cw > w:
            cw, ch = w, w / aspect
        cx, cy = x + fw / 2, y + fh * 0.55
    else:
        ch = min(h, w / aspect)
        cw = ch * aspect
        cx, cy = w / 2, h / 2
    x0 = int(np.clip(cx - cw / 2, 0, w - cw))
    y0 = int(np.clip(cy - ch / 2, 0, h - ch))
    return img[y0 : y0 + int(ch), x0 : x0 + int(cw)]


def signature(seed, w=2400, h=1000):
    """A made-up signature in ink, as a phone photographs it: uneven light, paper grain, slight blur."""
    r = np.random.default_rng(seed)
    n = r.integers(7, 14)
    xs = np.linspace(0.1, 0.9, n) * w + r.normal(0, w * 0.025, n)
    ys = h * 0.5 + r.normal(0, h * 0.17, n)
    t = np.linspace(0, n - 1, 1500)
    loops = r.uniform(0.02, 0.06) * h
    x = np.interp(t, range(n), xs) + loops * np.sin(t * r.uniform(5, 9))
    y = np.interp(t, range(n), ys) + loops * 1.6 * np.cos(t * r.uniform(5, 9))
    k = np.hanning(61) / np.hanning(61).sum()
    x, y = np.convolve(x, k, "same")[40:-40], np.convolve(y, k, "same")[40:-40]
    ink = np.zeros((h, w), np.uint8)
    for i in range(len(x) - 1):
        speed = np.hypot(x[i + 1] - x[i], y[i + 1] - y[i])
        cv2.line(ink, (int(x[i]), int(y[i])), (int(x[i + 1]), int(y[i + 1])), 255, int(np.clip(16 - speed * 0.6, 5, 14)), cv2.LINE_AA)
    a = cv2.GaussianBlur(ink, (0, 0), 1.6)[..., None] / 255
    gy, gx = np.mgrid[0:h, 0:w]
    light = 215 + 30 * np.sin(gx / w * r.uniform(1, 3) + r.uniform(0, 3)) * np.cos(gy / h * 2)
    paper = np.stack([light * c for c in (r.uniform(0.9, 1), 0.98, 1.0)], -1)
    paper += cv2.GaussianBlur(r.normal(0, 14, (h, w)), (0, 0), 1.2)[..., None]
    colour = np.array([[40, 30, 30], [130, 45, 25]][seed % 2])  # black or blue ink, in BGR
    out = paper * (1 - a) + colour * a + r.normal(0, 2.5, (h, w, 3))
    return np.clip(out, 0, 255).astype(np.uint8)


def main(photos, out):
    out.mkdir(parents=True, exist_ok=True)
    finder = cv2.CascadeClassifier(cv2.data.haarcascades + "haarcascade_frontalface_default.xml")
    for f in sorted(photos.glob("*.jpg")):
        img = cv2.imread(str(f))
        s = 800 / max(img.shape)
        small = cv2.cvtColor(cv2.resize(img, None, fx=s, fy=s, interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2GRAY)
        # Steps of 10 percent in size. 8 matches and 60 of 800 pixels leave out most things that aren't faces.
        faces = [tuple(v / s for v in b) for b in finder.detectMultiScale(small, 1.1, 8, minSize=(60, 60))]
        for w, h, limit in PHOTO:
            crop = face_crop(img, w / h, faces)
            if crop.shape[0] >= h:
                cv2.imwrite(str(out / f"{f.stem}_{w}x{h}_{limit}.png"), cv2.resize(crop, (w, h), interpolation=cv2.INTER_AREA))
    for n in range(15):
        img = signature(n)
        for w, h, limit in SIGNATURE:
            ch = min(1000, int(2400 * h / w))
            y0 = (1000 - ch) // 2
            crop = img[y0 : y0 + ch, :]
            cw = int(ch * w / h)
            crop = crop[:, (2400 - cw) // 2 : (2400 + cw) // 2]
            cv2.imwrite(str(out / f"s{n:02d}_{w}x{h}_{limit}.png"), cv2.resize(crop, (w, h), interpolation=cv2.INTER_AREA))


main(Path(sys.argv[1]), Path(sys.argv[2]))
