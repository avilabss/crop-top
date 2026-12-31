# Making the background white, on the device

Not in the first release. Tried on 26 December 2026 with 30 freely licensed photos, chosen for this and not the ones in `bench/corpus/photos.tsv`: 10 in front of a plain wall, 20 hard ones, 18 of them scored (street, market, dim rooms; turbans, saris, veils, dark skin, glasses, curly and windblown hair).

## Is it good enough?

- **A portrait taken in front of a plain wall: yes**, with PP-MattingV2. Ears, hair, turbans and headscarves stayed whole on all ten photos. The only visible loss was part of a white sleeve on a white wall.
- **Hair on a street, dim rooms, embroidered veils: not yet.** The small models tear holes in an embroidered veil and lose dark hair at night. The one that keeps the person whole, BiRefNet-lite, needs 22 to 33 seconds and 2.3 GB of memory on a Galaxy M30s.

Many places that ask for a portrait forbid altering it, so the page would have to say that the background was changed.

| | Download, model and runtime | First photo | Each further photo |
|---|---|---|---|
| Galaxy M30s, Chrome | 12 MB | 6 s | 1.7 s |
| iPhone 15, Safari, on the graphics chip | 22 MB | 12 s | 0.5 s |
| iPhone 15, Safari, on the processor | 12 MB | 4.4 s | 2.8 s |
| iPhone 8 | 12 MB | didn't start within 230 s | |

Without the download. The rest of Crop Top is 0.3 MB.

## Models and licences

Checked at each model's own page. This is a reading of the licences, not legal advice.

| Model | Allowed in a sold app | Size | Part of the person lost, plain wall: mean, worst | Hard photos: mean, worst |
|---|---|---|---|---|
| PP-MattingV2 | Apache-2.0. Its makers confirmed commercial use for PP-Matting; [the same question about V2](https://github.com/PaddlePaddle/PaddleSeg/issues/3955) has no answer yet | 9.2 MB, 8-bit | 0.2 %, 1.1 % | 0.9 %, 8.5 % |
| MODNet | Yes, [Apache-2.0 for code and models](https://github.com/ZHKKKe/MODNet) | 6.8 MB, 8-bit | 0.0 %, 0.3 % | 1.6 %, 14 % |
| BiRefNet-lite | Yes, [MIT, weights included](https://github.com/ZhengPeng7/BiRefNet#commercial-use-of-the-released-weights) | 62 MB, 8-bit | 0.0 %, 0.0 % | 0.0 %, 0.1 % |
| MediaPipe multiclass | Yes, Apache-2.0. Google's own card reports lower scores for the darkest skin | 16 MB | 0.1 %, 0.2 % | 0.4 %, 6.3 % |
| RMBG 1.4 to 3.0 | No, non-commercial | | | |
| RobustVideoMatting | No, GPL-3.0 | | | |
| BiRefNet-V2, BEN3, withoutBG | No, they pass on the DINOv3 licence's extra restrictions | | | |

Measured against two larger models, since no exact cut-outs exist for these photos; that shows clear failures, not small differences. What photos the models were trained on, and under which terms, is only partly known for all of them.

For the apps: Apple's Vision cuts out people by itself, without a download. Android's ML Kit does too, but sends usage figures to Google, which our rules exclude.

## If it's built

- Loaded only when someone asks for it, offered as "white background for a photo in front of a plain wall", with the result shown large before saving.
- On iPhones on the processor, with the same 12 MB as everywhere. The graphics chip is faster per photo, but needs a file twice the size that takes longer to start, and the 8-bit one hung there. Not on an iPhone 8.
- Safari has to be measured on an HTTPS address it never opened over HTTP; elsewhere the same work took 24 s (see `architecture.md`).
- More than one thread, which the M30s times rely on, needs the headers `Cross-Origin-Opener-Policy` and `Cross-Origin-Embedder-Policy`.
- First get an answer about the V2 weights, or use MODNet: rougher edges, twice the time on the M30s, 4 to 7 s per photo on an iPhone 15.
