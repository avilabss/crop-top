# What Crop Top is

A website, and later apps, that gets a picture to the exact size something asks for, on your own device.

## Who it's for

Anyone, anywhere, with a picture that is too large, the wrong shape or in the wrong format. The hardest case is someone on an ordinary phone, often on a slow connection, who was told "200 × 230 pixels, 20 to 50 KB, JPEG" and is refused with anything else.

It's a general tool. It knows numbers, not what they're for: no page, preset or advice for a particular document, authority, country or website. Such rules change without notice, would need someone to check them for good, and could never cover everyone.

## What it does

One tool, on the start page. Choose pictures, fill in only what's needed, save:

- **Size** in pixels, millimetres, centimetres or inches, with a resolution. One side is enough; the other follows.
- **File size** in KB or MB, under a number, over one, or between two, with the best quality that fits. With only a file size, the picture gets fewer pixels when that looks better; one of more than 8 megapixels may also get fewer to spare a phone's memory.
- **Shape** by its numbers, such as 1 × 1, 35 × 45 or 16 × 9, or drawn by hand on the frame's corners and edges.
- **Format:** see below.
- **Place and turn:** one picture gets a frame to move, zoom and turn it in. Several at once are cut evenly around the middle. A crop drawn by hand belongs to its picture and isn't part of a link.
- **Background:** taken away on the device, and transparent, white or any colour behind. See below.
- **Hidden data:** says when a picture tells where, when and with what it was taken. Saved files don't carry it.

All of it together, in one go. It works without a connection after the first visit, with a keyboard, a screen reader, large text, and in light and dark.

## Formats

| | Opens | Saves | At a width and height, under a file size |
|---|---|---|---|
| JPEG, WebP | yes | in front | Less quality |
| PNG | yes | in front | Fewer colours, 256 down to 16, and the page says so |
| AVIF, JPEG XL | yes | behind "More formats" | Less quality |
| GIF | the first picture | behind "More formats" | Fewer colours, the same way |
| TIFF | the first page | behind "More formats" | Only if it happens to fit |
| BMP | yes | behind "More formats" | Only if it happens to fit |
| ICO | the largest picture | behind "More formats" | Only if it happens to fit |
| SVG | drawn with 4096 pixels on its longest side | no, it isn't made of pixels | |
| HEIC | where the browser or the system can | no, see `architecture.md` | |

With only a file size, every format gets fewer pixels until it fits. Every one can be filled up to a minimum. What can't be met is refused with the reason and what would help.

JPEG and BMP have no transparency, so what's see-through becomes white. JPEG, PNG, TIFF and BMP say how large to print them. An ICO has at most 256 pixels on a side; without a width or height it also holds the picture at 48, 32 and 16 pixels, as browsers and Windows want it.

Not opened: camera RAW, where every maker has its own format and a picture first has to be developed, which is another kind of tool; PSD, whose layers only its own program shows right; JPEG 2000, which hardly anyone has. Of TIFF, the rare kinds with Lab colours, whole numbers over 16 bits, or a list of more than 256 colours or in a file made for over 4 GB. Of JPEG XL, hidden data that is compressed isn't shown.

## Without its background

Someone chooses "Fine" or "Quick" once. What it needs is downloaded only then, with its size said before and its progress shown, and it also works without a connection from then on.

- **Fine** is good for people, animals, things and writing, hair included. What still goes wrong: glass, spokes and nets, a subject as dark as what's behind it, and pictures where it isn't clear what the subject is.
- **Quick** is a rough version for slow connections: fine for one clear thing in front of a calm background, and it may lose half a scarf.

What's missing or left over can be brought back or taken away with a finger, in one picture at a time. A result says to look at its edges. Where a browser can't do it, the page says so.

A format that can't be transparent and a transparent background exclude each other. What was chosen last stays, the other becomes PNG or white, and the page says which.

`background.md` has how it was chosen and what it needs.

## A link that carries the settings

A club, a school or a shop can share a link that opens the tool with its numbers filled in, such as `/#unit=mm&width=35&height=45&maxkb=250`. "Copy a link with these settings" makes one, and it can be written by hand. The rules stay with those who made them: this site neither keeps nor checks them.

The settings stand after the `#`, which browsers never send, so no server learns them. **These names, their values and what a missing one means stay as they are for good**, because nobody can correct a link that's already on a poster. New names may be added.

| Name | Value | When missing |
|---|---|---|
| `unit` | `px`, `mm`, `cm` or `in`, for width and height | `px` |
| `dpi` | 1 to 2400, whole | `300` |
| `width`, `height` | A number with a dot for decimals, whole in pixels. From 1 pixel, or 0.01 of another unit, up to 20,000 pixels, for other units rounded down to two decimals | The one follows from the other, or the picture's own |
| `maxkb`, `minkb` | 1 to 50000, whole. A KB is 1000 bytes in `maxkb` and 1024 in `minkb` | No limit |
| `maxmb`, `minmb` | The same in MB, from 0.01 to 50, with a dot for decimals. An MB is 1,000,000 bytes in `maxmb` and 1,048,576 in `minmb`. Both sizes share one unit, so beside a KB name they count as unknown | No limit |
| `shape` | `1x1`, `35x45`, `4x5`, `5x7`, `3x4`, `2x3`, `9x16`, `4x3`, `3x2` or `16x9`. Without effect when both width and height are given | As it is |
| `format` | `jpeg`, `png`, `webp`, `avif`, `gif`, `tiff`, `bmp`, `ico` or `jxl` | `jpeg` |
| `background` | `transparent`, or a colour behind as six hexadecimal digits, such as `ffffff`. With `transparent`, a format that can't be becomes `png` | Kept |

Capital letters make no difference. An unknown name, or a value that's empty, unknown, impossible or not available in this browser, is left out, and the page says that part of the link couldn't be used. The rest is filled in. Of a minimum and a maximum that no file can meet together, the maximum stays.

## Languages

The site is in English and has room for any number of languages. One is served, offered and linked only once a fluent speaker has read all its texts. Until then it waits in `site/src/text/unread/`, as Hindi does.

1. Someone writes `site/src/text/unread/<code>.json` after `en.json`. `npm run check` compares it with English.
2. A fluent speaker reads it on real pages: `UNREAD=<code> tools/run sh -c "cd site && npm run build && npm run preview"` makes a site that has it.
3. The file moves to `site/src/text/`. Now every page exists in it, under `/<code>/`, and the foot of each page offers the languages.

Before a second language is offered, the links to the other languages also have to carry the settings of a link along. No language gets written before there's someone to read it. The first one written from right to left also needs its pages looked at; nothing has been tried there.

## What it leaves out

- Rules, presets or lists for particular forms, documents, countries or websites, see above.
- PDFs. Layers, filters, drawing and text on pictures, and another picture behind one.
- Accounts, uploads, analytics, advertising, and waiting that isn't work.
- Several results as one ZIP, and moving pictures: later, if people ask.
