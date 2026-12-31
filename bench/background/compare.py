# /// script
# requires-python = ">=3.12,<3.14"
# dependencies = ["onnxruntime==1.23.*", "numpy<2.4", "pillow"]
# ///
"""Compares models that find what stays without a background: uv run compare.py <folder of the photos>

photos.tsv lists the photos, all from Wikimedia Commons, scaled to at most 1920 pixels across. Save them there
under their names, as p1.jpg and so on. `node models/fetch.mjs` gets our two models. The others are downloaded
beside the photos, about 1.6 GB. No exact masks exist for these photos, so the judges are two models far too
large for a phone. A pixel on which they disagree isn't counted, nor is a photo of which they disagree over a
quarter. That shows clear failures and not small differences.
"""
import csv
import gzip
import sys
import urllib.request
from pathlib import Path

import numpy as np
import onnxruntime
from PIL import Image

folder = Path(sys.argv[1])
here = Path(__file__).parent
FACES = "https://huggingface.co"
REMBG = "https://github.com/danielgatis/rembg/releases/download/v0.0.0"
IMAGENET = ((0.485, 0.456, 0.406), (0.229, 0.224, 0.225))
# Where it is, the side of its input, what its colours are brought to, and how its numbers become shares.
MODELS = {
    "fine": (here / "../../models/fine.model", 1024, IMAGENET, "shares"),
    "quick": (here / "../../models/quick.model", 320, IMAGENET, "stretched"),
    "BiRefNet-lite, 1024": (f"{FACES}/alspinu/clearcut-birefnet-lite-mobile/resolve/main/birefnet_lite_mobile.onnx", 1024, IMAGENET, "shares"),
    "BiRefNet-lite, 512": (f"{FACES}/studioludens/birefnet-lite-512/resolve/main/onnx/model.onnx", 512, IMAGENET, "logits"),
    "IS-Net": (f"{REMBG}/isnet-general-use.onnx", 1024, ((0.5,) * 3, (1,) * 3), "stretched"),
    "ormbg": (f"{FACES}/d30social/ormbg-ortweb/resolve/main/onnx/model.onnx", 1024, ((0,) * 3, (1,) * 3), "stretched"),
    "PP-MattingV2": (f"{FACES}/t04glovern/ppmattingv2-human-onnx/resolve/main/model.onnx", None, ((0.5,) * 3, (0.5,) * 3), "shares"),
    "BEN2": (f"{FACES}/onnx-community/BEN2-ONNX/resolve/main/onnx/model_fp16.onnx", 1024, IMAGENET, "shares"),
}
if not all(MODELS[name][0].exists() for name in ("fine", "quick")):
    sys.exit("Get our two models first: node models/fetch.mjs")
JUDGES = {
    "BiRefNet": (f"{FACES}/onnx-community/BiRefNet-ONNX/resolve/main/onnx/model_fp16.onnx", 1024, IMAGENET, "logits"),
    "Lucida": (f"{FACES}/tomohisa/lucida-web/resolve/main/lucida-web-1024-fp16.onnx", 1024, IMAGENET, "shares"),
}


def session(where):
    if isinstance(where, Path):
        return onnxruntime.InferenceSession(gzip.decompress(where.read_bytes()))
    file = folder / where.removeprefix("https://").replace("/", "_")
    if not file.exists():
        urllib.request.urlretrieve(where, file)
    return onnxruntime.InferenceSession(file)


def masks(model, photos):
    where, side, (mean, spread), kind = model
    engine = session(where)
    for photo in photos:
        inputs = {}
        for i, wanted in enumerate(engine.get_inputs()):
            # The second input of "fine" is a smaller copy. Only PP-MattingV2 takes other shapes than squares.
            w = h = 640 if i else side
            if not side:
                # As its makers do: the shorter side 512, both a multiple of 32.
                w, h = (max(32, round(v * 512 / min(photo.size) / 32) * 32) for v in photo.size)
            x = (np.asarray(photo.resize((w, h), Image.BILINEAR), np.float32) / 255 - mean) / spread
            inputs[wanted.name] = x.transpose(2, 0, 1)[None].astype(np.float16 if "float16" in wanted.type else np.float32)
        found = np.squeeze(engine.run(None, inputs)[0]).astype(np.float32)
        if kind == "logits":
            found = 1 / (1 + np.exp(-np.clip(found, -50, 50)))
        if kind == "stretched":
            found = (found - found.min()) / max(np.ptp(found), 1e-6)
        yield np.asarray(Image.fromarray(np.uint8(np.clip(found, 0, 1) * 255 + 0.5)).resize(photo.size, Image.BICUBIC), np.float32) / 255


names = [row["photo"] for row in csv.DictReader(open(here / "photos.tsv"), delimiter="\t")]
photos = [Image.open(folder / f"{name}.jpg").convert("RGB") for name in names]
judged = []
for one, other in zip(*(masks(judge, photos) for judge in JUDGES.values())):
    # By eye: up to 0.3 apart, the two draw the same edge with another softness. What's within 0.05 of all or
    # nothing is sure, and the rest is edge.
    disagree = np.abs(one - other) > 0.3
    subject = (one > 0.95) & (other > 0.95)
    background = (one < 0.05) & (other < 0.05)
    judged.append((subject, background, ~(subject | background | disagree), (one + other) / 2, disagree.sum() < subject.sum() / 4))

print("not counted:", *(name for name, (*_, counts) in zip(names, judged) if not counts))
print("model", "subject lost, %", "background left, % of the subject", "error along the edges, of 255", sep="\t")
for name, model in MODELS.items():
    scores = []
    for mask, (subject, background, edge, middle, counts) in zip(masks(model, photos), judged):
        if counts:
            area = subject.sum()
            lost, left = (subject & (mask < 0.5)).sum() / area, (background & (mask > 0.5)).sum() / area
            # At most all of the subject's area, or one photo with a small subject would decide the mean.
            scores.append((100 * lost, 100 * min(left, 1), 255 * np.abs(mask - middle)[edge].mean()))
    print(name, *(f"{v:.1f}" for v in np.mean(scores, 0)), sep="\t", flush=True)
