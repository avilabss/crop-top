# Taking a background away

What stays is found by a model that runs on the device. The core makes clean edges from it and mixes in what a hand has drawn and the colour behind.

| Step | Where |
|---|---|
| Find what stays: a mask of 1024 × 1024 or 320 × 320 | On the site `cut-out.ts`, with ONNX Runtime and a model from `models/`. In an app, whatever the system has |
| Edges, colours, strokes by hand | `core/src/background.rs`, the same everywhere |
| Brush on the stage | `brush.ts`: draws the same strokes at once, without asking the core |

The mask has far fewer pixels than a photo. So the core moves its edges to where the picture has them, and takes the old background's colour out of hair and edges. It does so on the picture in its final size, after scaling.

## Which model

Compared on 30 December 2026 on 27 freely licensed photos (`bench/background/photos.tsv`): people, animals, things, plants, logos and handwriting. The judges are two models of about 0.5 GB, since no exact masks exist, so the numbers show clear failures and not small differences. On 4 of the photos the two disagree too much to judge by, which leaves 23. `bench/background/compare.py` does it again.

| | Download | Subject lost | Background left | Error along edges, of 255 | Galaxy M30s | Galaxy S22 Ultra | iPhone 15 |
|---|---|---|---|---|---|---|---|
| **Fine**: `fine.model` | 33 MB | 0.6 % | 0.6 % | 39 | 19 | 5.5 | 2.4 |
| **Quick**: `quick.model` | 6 MB | 2.9 % | 6.8 % | 63 | 4 | 1.1 | 0.5 |
| BiRefNet-lite, at 1024 pixels | 84 MB | 0.1 % | 0.0 % | 24 | 72 | 21 | 10 |
| BiRefNet-lite, at 512 pixels | 66 MB | 0.2 % | 1.0 % | 42 | 22 to 33 | | |
| IS-Net | 48 MB | 1.8 % | 2.3 % | 44 | 27 | 8.7 | 3.9 |
| ormbg | 48 MB | 3.6 % | 1.2 % | 42 | 27 | 8.9 | 4.0 |
| PP-MattingV2 | 13 MB | 7.3 % | 5.9 % | 57 | 2 | 0.8 | 0.3 |
| BEN2 | 223 MB | 0.1 % | 0.2 % | 45 | | | |

Downloads include the engine's 4 MB. The last three are seconds for each picture in Chrome or Safari, with four threads. The first picture takes 1 to 5 s more to start the engine. "Background left" is measured against the subject's area. All but the two in use were tried in a browser with their weights in 8 bits.

On the page, from choosing Fine to a finished picture of 12 megapixels, download over a local network included: 30 s on the M30s, 10 on the S22 Ultra, 6 on an iPhone 15 and an iPad Pro, 4 to 13 on computers. After a change of the colour behind it's under a second, since what stays is known by then.

- **Fine** is BiRefNet-lite, retrained by someone else without the kind of layer that no engine for phones does fast. It's nearly as good, four times as fast, needs half the memory and is less than half of the download.
- **Quick** makes sense only for its download: 6 MB with the engine in place of 33.
- PP-MattingV2, the earlier choice, knows people only. IS-Net and ormbg are slower than Fine and lose more. BEN2 is too large for a phone.

Memory, all of Chrome together, while it works with Fine: 960 MB on the M30s, 300 of them for the browser itself; 1.3 GB on the S22 Ultra. The engine alone takes 430 MB. It ends as soon as every chosen picture has its mask.

**On the processor and not on the graphics chip.** On the iPhone 15 the chip takes 1.3 s in place of 2.4, but 1.3 s more to start, so one picture is no faster; on the S22 Ultra it needs 900 MB more; on a desktop with Windows it was slower; and the engine for it is 3 MB larger.

## Where it doesn't work

- **iPhones and iPads with iOS 16.** On an iPhone 8, which can't have a newer one, the engine never finishes, with one thread or four and with either model, and the page stops answering. Nothing else with iOS 16 was tried, but a frozen page is worse than a missing feature. So the page doesn't try there, downloads nothing and says that this device can't.
- Without the two headers in `site/vercel.json` it has one thread and takes two to four times as long.

## Licences

Read at each model's own page. This isn't legal advice.

| Model | Allowed in a sold app |
|---|---|
| Lumen Cutout, BiRefNet and its small versions | Yes, [MIT, weights included](https://github.com/ZhengPeng7/BiRefNet#commercial-use-of-the-released-weights) |
| U²-Net, IS-Net | Yes, Apache-2.0 |
| ormbg, PP-MattingV2, MODNet | Yes, Apache-2.0. For PP-MattingV2's weights [the question](https://github.com/PaddlePaddle/PaddleSeg/issues/3955) has no answer |
| BEN2 | Yes, MIT |
| ONNX Runtime | Yes, MIT |
| RMBG 1.4 to 3.0 | No, non-commercial |
| RobustVideoMatting | No, GPL-3.0 |
| BiRefNet-V2, BEN3, withoutBG | No, they pass on the DINOv3 licence's extra restrictions |

What photos a model was trained on, and under which terms, is only partly known for all of them. Lumen Cutout names photos of its maker's own, DUTS, DIS5K, Supervisely and AISegment, and for earlier rounds COCO 2017.

For the apps: Apple's Vision finds the subject by itself, without a download. Android's ML Kit does too, but sends usage figures to Google, which our rules exclude, so Android, Windows and Linux use the models here.

## What it costs to host

Someone who chooses Fine for the first time downloads 33 MB, and 6 MB for Quick. After that it's saved on the device. Vercel's free plan includes 100 GB a month for all of an account's sites together, which is about 3,000 first times with Fine or 17,000 with Quick. Beyond that the site may stop for the rest of 30 days. The paid plan has 1 TB, and any other host for files would do as well.
