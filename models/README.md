# Models for taking a background away

| | Based on | Licence | Packed | Unpacked, SHA-256 |
|---|---|---|---|---|
| `fine.model` | [Lumen Cutout](https://huggingface.co/subhashhhhhh/lumen-cutout), a retrained [BiRefNet-lite](https://github.com/ZhengPeng7/BiRefNet) | MIT, weights included | 29.2 MB | 45.5 MB, `ed32f2d077358a4142fb7938da6041d8323a7dab77b374b1019ef8bc2f2b5af8` |
| `quick.model` | [U²-Net's small version](https://github.com/xuebinqin/U-2-Net) | Apache-2.0 | 2.1 MB | 2.3 MB, `7282e3d257b12fec56fdd7cc959c6e76f2115db45f18c0ed6a7f0c8a4bb24b91` |

Both are ONNX, compressed with gzip. The ending is our own, because some servers unpack a `.gz` by themselves. ONNX Runtime 1.23 or newer runs them on the processor. The notices to pass on are `site/notices/model-fine.txt` and `model-quick.txt`.

Both are files of the release [`models-1`](https://github.com/avilabss/crop-top/releases/tag/models-1) and not in this repository, whose every copy would carry their 31 MB for good. `fetch.mjs` gets them and checks them against its SHA-256 sums; the site's build runs it. A new version gets a release of its own, `models-2`, so that older states of the site can still be built.

`build.sh` makes both again from where they were published, and prints the sums above, which are of the unpacked files. It changes only how the numbers are stored: `pack.py` says how. For a new model, `fetch.mjs` needs the sum of the packed file: `sha256sum models/fine.model`.

## Using them

Every input is the whole upright picture as it's shown, stretched to a square, red, green and blue one after the other: `[1, 3, side, side]`, 32-bit floats. Each value from 0 to 1 has ImageNet's mean taken off (0.485, 0.456, 0.406) and is divided by its spread (0.229, 0.224, 0.225).

| | Inputs | Output | Then |
|---|---|---|---|
| `fine.model` | `image`, side 1024, and `small`, the same picture with side 640 | `mask`, 1024 × 1024 | Is already a share from 0 to 1 |
| `quick.model` | One, side 320 | The first of seven, 320 × 320 | Stretch it so that the lowest value is 0 and the highest 1 |

That times 255 is the `Mask` that `core/src/background.rs` takes, with the same picture at the mask's size.
