# Crop Top

**[croptop.avilabs.net](https://croptop.avilabs.net)**

Crop, resize and shrink pictures, right in your browser. Need 200 × 230 pixels, 20 to 50 KB, as a JPEG? Type it in and save. Pictures never leave your device.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/dark.webp">
  <img alt="Crop Top with a photo of a lighthouse in its frame, and beside it the shape, size, file size and format to save it in" src="docs/pictures/light.webp">
</picture>

- **Crop** to a shape or by hand, move, zoom and turn.
- **Resize** in pixels, millimetres, centimetres or inches.
- **Meet a file size,** in KB or MB, under a number, over one, or between two, with the best quality that fits.
- **Convert** between JPEG, PNG, WebP, AVIF, GIF, TIFF, JPEG XL, BMP and ICO, and from SVG and iPhone photos (HEIC).
- **Take the background away,** or put a colour behind, also on your own device.
- **See what a photo gives away,** such as where it was taken. The saved file doesn't.
- **Several pictures** at once, and without a connection after the first visit.

No account, no upload, no advertising, no analytics. The page may only connect to its own address, which the browser enforces.

## Share the settings

A club, a shop or a school can link to the tool with its numbers filled in:

```
https://croptop.avilabs.net/#unit=mm&width=35&height=45&maxkb=250
```

"Copy a link with these settings" makes one. [All the names and values](docs/product.md#a-link-that-carries-the-settings) stay as they are for good.

## Build it

With Docker, on Linux:

```sh
tools/run sh -c "cd site && npm ci && npm run build && npm run preview"
```

The first time takes some minutes and says nothing while it gets the tools. Then open `http://localhost:4321`. `tools/run cargo test` tests the core.

It's a core in Rust, compiled to WebAssembly, and static pages with a few KB of script. The start page is about 21 KB, and a photo of 12 megapixels takes about a second on a phone from 2019.

- [What it is, and what it leaves out](docs/product.md)
- [How it's built, and what was measured](docs/architecture.md)

## Licence

[MIT](LICENSE). The name and the logo aren't part of it: please give a changed version its own. The libraries inside keep [their own licences](https://croptop.avilabs.net/licences.txt).

The photo in the pictures is [Belle Tout Lighthouse](https://commons.wikimedia.org/wiki/File:Belle_Tout_Lighthouse,_June_2020_01.jpg), in the public domain (CC0).

with ♥ by [avilabs](https://avilabs.net)
