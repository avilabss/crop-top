# How Crop Top is built

One core in Rust decides everything about a picture. The website runs it as WebAssembly; the apps will link the same code. Each platform decodes the picture and draws the screen itself.

| Part | Where | What it does |
|---|---|---|
| Core | `core/` | Scaling, JPEG at an exact file size, filling up any format, taking a background away once it's known what stays, reading hidden data, finding the parts of a HEIC. No screen, no files, no browser; tested on Linux |
| Formats | `codecs/` | Reading TIFF, writing GIF, TIFF, BMP, ICO and PNG with few colours. One Cargo feature each, so that nobody carries all of them |
| Bindings | `wasm/`, `wasm-*/` | The core and the formats for the browser. All but `wasm/` are loaded only when they're used, see "Formats as parts" |
| Site | `site/` | Astro pages, built once, no framework in the browser. `src/scripts/worker.ts` does the work off the page's thread, `workbench.ts` runs the page, `cutting.ts` what's about backgrounds and only comes when that's asked for, `frame.ts` is the frame to crop in, `motion.ts` what everything moves with, `link.ts` reads and writes a link with settings (`product.md` has its names), `formats.ts` says what each format can do |
| Icon | `icon/icon.svg` | The one drawing every icon is made from, the apps' too: a full square, since most systems cut its corners themselves. `site/icons.mjs` makes the site's sizes |
| Texts | `site/src/text/` | One file per language, every word of the site but the maker's credit at the foot of the page. A `\n` in `result` starts a new line. Those in `unread/` aren't built, see `product.md` |
| Tests | `tests/` | `journey.py` uses the site as people do in a real browser and checks each saved file against what was asked; `secure.py` does the same offline and for HEIC, `background.py` for pictures without their background |
| Models | `models/` | What finds out what stays without the background, for the site and the apps: how to get the files, which are in a release and not in Git, and how to make them again |
| Comparisons | `bench/` | Encoders, at fixed file sizes. Models for backgrounds |

## From a photo to a file

1. The page loads as plain HTML. Touching "Choose pictures" starts the worker and fetches the core.
2. The browser decodes the photo in the worker, rotated as the camera meant it.
3. The crop is read 256 rows at a time and scaled as it arrives, so a large photo is never in memory twice, unless the result has as many pixels. First a plain average by a whole number, then Lanczos.
4. The core searches for the highest JPEG quality that fits: quickly without trellis first, then refined with it, up to 4 megapixels. A larger picture gets that only when nothing fits without it. If the best quality is still under the minimum, it fills up with an empty comment.
   Every other format is written by the browser or by a part (`write-as.ts`), and the worker searches for the quality (`search.ts`).
5. Without its background, the scaled picture goes through one more step, see `background.md`.
6. The file is made from pixels alone, so nothing hidden can come along.

## Decisions

**A KB is 1000 bytes for a maximum and 1024 for a minimum.** Hardly any site says which it means, and a file inside both can't be refused by either. An MB follows the same rule.

**Encoder: mozjpeg-rs** (BSD-3-Clause, all Rust), baseline, because old upload sites may not read progressive files. Compared on 42 photos and 15 signatures at fixed file sizes, mean SSIMULACRA2:

| | libjpeg-turbo | mozjpeg in C | **mozjpeg-rs** | jpegli |
|---|---|---|---|---|
| Photo 200 × 230, 50 KB | 95.3 | 95.2 | 95.1 | 95.3 |
| Photo 200 × 230, 20 KB | 88.7 | 88.4 | 87.8 | 89.9 |
| Photo 600 × 600, 50 KB | 75.1 | 77.5 | 77.1 | 77.7 |
| Signature 600 × 200, 20 KB | 84.8 | 85.7 | 85.3 | 85.7 |

mozjpeg-rs and jpegli are the baseline versions here; mozjpeg in C is progressive. jpegli (BSD-3-Clause) is up to 2 points better, too little to see at these scores, and would bring C++ and a second toolchain into every platform's build. Worth another look if a good Rust version under a suitable licence appears; today's (zenjpeg, jpegli-rs) are AGPL. `bench/encoders/run.sh` repeats the comparison; `bench/corpus/photos.tsv` lists the photos.

**The browser decodes, not we.** On a desktop our best candidate (zune-jpeg) is no faster on the whole: 78 to 84 ms against 64 to 69 ms in Chrome for 12 megapixels, 78 to 81 ms against 94 to 98 ms in Firefox. It would add 130 KB to the 152 KB (gzip) a chosen photo loads, and rotation, colour profiles and every other format would be ours to do.

**HEIC without a decoder of our own.** HEVC is covered by patents whose pools ask a licence of products that decode it. That is the obstacle, not the code: libheif's decoder is LGPL, but `rusty_h265`, all Rust, is Apache-2.0. Safari opens HEIC by itself from version 17. Elsewhere we unpack the file and hand its tiles to the system's own HEVC decoder through WebCodecs, which needs HTTPS. Where the system has none (Linux, Windows without Microsoft's HEVC extension) or the browser doesn't hand it over (Firefox, Safari 16), the page says what to do instead. Apple leaves two colour fields in the video open, which Android's decoder misreads, so the core fills them in first. An iPhone turns the photo into a JPEG by itself when a page asks for pictures without naming HEIC, so on phones the page doesn't.

**Formats as parts.** A first visit and the usual job load nothing for the rarer formats. Each is a script and a WebAssembly file of its own, loaded when it's first used, and only then saved for use without a connection. The browser comes first where it can do it. To add one: a function in `parts.ts`, its two files in `offline.mjs`, and its row in `formats.ts`.

| Part | Loaded when | Library | Brotli |
|---|---|---|---|
| `heic` | A HEIC where the browser can't open it | ours, `mp4-atom` | 108 KB |
| `tiff` | A TIFF, except on Apple's systems | `tiff`, `moxcms` | 232 KB |
| `jxl-read` | A JPEG XL where the browser can't open it | libjxl, compiled by jSquash | 238 KB |
| `webp` | Saving WebP in Safari | `webp-lossy` | 61 KB |
| `write` | Saving GIF, TIFF, BMP or ICO, or a PNG with fewer colours | `gif`, `quantette`, `tiff`, `image`, `png` | 102 KB |
| `avif` | Saving AVIF | libaom and libavif, compiled by jSquash | 849 KB |
| `jxl-write` | Saving JPEG XL | libjxl, compiled by jSquash | 396 KB |
| `cut` | Taking a background away, see `background.md` | ours, `onnxruntime-web` | 2.5 MB |
| `cut-fine`, `cut-quick` | The model for it that someone chose | `models/` | 29 MB, 2.1 MB |

Compared for writing, one thread, in Node on a desktop: seconds for 12 megapixels at quality 80, and mean SSIMULACRA2 of 3 photos of 1200 × 900 at 50 and 120 KB:

| | Gzip | Seconds | 50 KB | 120 KB |
|---|---|---|---|---|
| **WebP: `webp-lossy`, method 2** | 68 KB | 2.1 | 52.0 | 74.5 |
| libwebp, compiled by jSquash | 128 KB | 1.5 | 50.0 | 73.6 |
| **AVIF: libaom, speed 10** | 1128 KB | 1.8 | 54.2 | 75.6 |
| ravif, speed 10 | 338 KB | 8.8 | 52.3 | 74.5 |
| **JPEG XL: libjxl, effort 3** | 517 KB | 2.6 | 57.5 | 79.4 |
| jixel | 2303 KB | 3.9 | 65.7 | 82.0 |

libaom is larger but five times as fast, and a search for a file size writes the picture several times. jixel looks better and would suit an app, where 2 MB don't matter.

**Static pages, almost no script, code when it's needed.** Held up, see below. No framework: the page's script is 10 KB, without what's about backgrounds.

**One frame, and one movement for all of it.** The crop's four sides, the picture and the dimmed part around are eight numbers, each with how far off it still is from where it belongs. All of them come closer in the same step, like a spring that doesn't swing, and a new wish only adds to what's still missing. So a change on the way there goes on from what's seen. Before, the frame and the picture each had CSS transitions of width, height and `transform`, which ran apart from each other, began anew with every click and were off for some changes: corners jumped by up to 468 pixels in one frame. `journey.py` follows the corners through every kind of change and fails on a jump. All that's seen of the frame moves by `transform` alone. On the Galaxy M30s that is 60 frames a second, also while the result of a 12-megapixel photo is being made; the longest single frame took 60 ms.

**Movement answers someone or shows progress.** The one exception is the frame on the empty page, which tries a few shapes until someone uses the page, for a minute at most. No work and no button waits for a movement, only the numbers of a new result take 0.45 s to run to theirs. Nothing moves while the page rests, and with the system's setting for less movement everything is simply where it belongs.

**One tool instead of one per task.** Someone who was given a size, a file size and a format has to get all three in one go. Separate tools for cropping, resizing, file size and converting couldn't, and shared nearly all their code. The start page is the tool; the only other page is "About and privacy".

**Offline by a small service worker of our own.** Workbox does more than is needed and can't also prepare every page at build time the way `offline.mjs` does. Everything comes from the saved copy first, so a later visit starts at once whatever the connection. The browser looks for a newer version by itself, and it takes over when the last page of the old one is closed. Parts are saved when they're first used.

## Targets and measurements

Download, compressed with Brotli at its strongest, and as Vercel sent it on 30 December 2026. The start page's figure there is calculated, with Brotli's level 3, which gave exactly the bytes Vercel sent for the version before it could take a background away (19 KB):

| | Target | Strongest | Vercel |
|---|---|---|---|
| Start page with its script | 20 KB | 18 KB | 21 KB |
| Added when a photo is chosen | 150 KB | 128 KB | 155 KB |
| Added for a HEIC, where the browser can't open it | 120 KB | 108 KB | 137 KB |
| Saved for offline use during the first visit | 400 KB | 147 KB, 8 files | 179 KB |

Vercel compresses less than it could, which puts three of them above their target there. All are loaded once and saved. The other parts are in the table above.

The main job, from picking a 12-megapixel photo to the finished file, in seconds:

| | Target | Galaxy M30s, Chrome | iPhone 8, Safari | Desktop, Linux, Chrome |
|---|---|---|---|---|
| Page shown | 1 | 0.2 to 0.3 | 0.1 to 0.2 | 0.1 |
| 200 × 230 pixels in 20 to 50 KB, first | 3 | 1.0 to 1.4 | 0.6 to 0.8 | 0.3 |
| The same, moved in the frame | 2 | 0.3 to 0.6 | 0.3 to 0.4 | 0.2 to 0.4 |
| 630 × 810 pixels under 250 KB, first | 3 | 1.8 to 1.9 | 1.2 to 1.7 | 0.4 to 0.5 |
| The same, moved in the frame | 2 | 0.6 | 0.6 to 1.0 | 0.3 to 0.5 |
| 108 megapixels to 200 × 230 | 10 | 2.7 | can't open it | 1.3 |

"Moved" includes the 0.2 s the page waits for the finger to stop. The iPhone 8 was measured after three minutes of rest; in the middle of a day of tests it took up to five times as long.

**Test Safari's speed only over HTTPS, in a fresh session.** Safari 27 handles sites opened over plain HTTP in a stricter mode ([WebKit calls it Enhanced Security](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/EnhancedSecurityTracking.cpp)) and remembers it for the site. There our core needs 3.2 s for 630 × 810 pixels, and 0.11 s on an HTTPS page of the same Mac, as fast as in Chrome. An iPad Pro needs 0.3 s over HTTPS from the photo to the file. An iPhone 15 needs 0.4 s in some sessions and 3 s in others at the same HTTPS address; in a slow one, plain JavaScript was 30 times slower on every site tried, not only ours. We suspect the test session, which starts on a plain HTTP page, but haven't shown it. So time a loop of plain JavaScript beside any measurement on an iPhone. So the site must never answer over plain HTTP with anything but a redirect.

Memory in Chrome on the M30s, all its processes together: 290 MB with the page open, at most 790 MB while making twelve pictures of 630 × 810 in a row from 12 megapixels, and 940 MB from 108 megapixels. A page that is left ends its worker, which gives back the opened photo and the core's memory; the results and the preview in the frame stay for a return. Before, Chrome on an iPhone 8 lost the page after about ten visits.

The other formats, a whole photo of 12 megapixels, in seconds, first and then after a change:

| | Galaxy M30s, Chrome | Desktop, Linux, Chrome |
|---|---|---|
| JPEG under 1.5 MB | 5.7, 5.1 | 2.1, 1.7 |
| WebP | 11.2, 9.1 | 7.9, 5.8 |
| AVIF | 10.4, 7.7 | 3.5, 2.4 |
| JPEG XL | 13.9, 11.6 | 8.7, 6.7 |
| GIF | 4.5, 2.9 | 3.0 |
| AVIF, 600 × 800 pixels under 100 KB | 3.4, 2.4 | |
| WebP, 96 to 100 KB | 10.5, 33.7 | 3.1, 11.7 |
| PNG, 96 to 100 KB | 10.4, 9.7 | 3.4, 2.7 |

The last two are the worst case: all but JPEG have to be scaled again for every attempt with fewer pixels, and few sizes fall into such a narrow gap. 108 megapixels fit into every format on the desktop but AVIF and JPEG XL, whose encoders run out of memory; the page then says how many pixels were too many.

An iPhone 8 opens 48 megapixels and not 108; the page then says it can't open the photo. From 48 it makes 2000 × 1500 pixels in 1.7 s and a JPEG under 200 KB in 4.6 s. Saving all 48 as JPEG is more than its memory holds: the core needs 590 MB for that, two thirds of it in the encoder, and the page stops. An iPhone 15 and an iPad Pro open 200.

## Oldest versions

| | Oldest | What needs it |
|---|---|---|
| Safari, and every browser on iPhones and iPads | 16.4 | Drawing off the page's thread |
| Chrome, Edge | 102 | `inert`, which locks results that no longer belong to what's asked for |
| Firefox | 114 | Workers made of modules |

Taking a background away needs iOS 17 on iPhones and iPads, see `background.md`. The page says so where it can't. These come from each browser's published support; the oldest one tested is Safari 16.7 on the iPhone 8. No code exists for old versions only, so they cost current ones nothing in download, speed or battery, and there is nothing large to report. Android 11 on the Galaxy M30s runs the current Chrome. Going below Safari 16.4 would mean doing the work on the page's own thread as well, a second way to maintain for good, so it's out.

## Checking

- `tools/run cargo test`: the core.
- `npm run check` in `site/`, after a build: types, and the other languages against English.
- `tests/journey.py` in every browser we can get, on real phones too; `tests/secure.py` for what needs HTTPS and `tests/background.py` for taking a background away. All say at the top how to run them.

## Publishing

The site is a folder of files, `site/dist`, that any host can serve. Ours is Vercel, with `site/vercel.json`. After a build, from `site/`: `npx vercel deploy --prod`. Vercel only gets the finished files, as its build machines have no Rust.

The pages carry their own Content-Security-Policy, which allows connections to the site alone. The worker, where the pictures are, doesn't inherit it, so the host sends one with every script.

Two more headers, `Cross-Origin-Opener-Policy` and `Cross-Origin-Embedder-Policy`, allow more than one thread, without which taking a background away takes two to four times as long. They forbid the page to load anything from elsewhere, which it doesn't.

A host has to redirect plain HTTP to HTTPS, and addresses without their last slash to those with it. Files under `/_astro/` have a hash of their content in their name, so browsers may keep them for a year. Vercel's own addresses ask search engines to stay away, so that only the real one is found. `robots.txt` leads them to the sitemap, which the build makes from the pages.

`licences.mjs` writes the notices of the libraries inside to `/licences.txt`, which has to be published along.
