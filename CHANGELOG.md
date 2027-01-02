# Changelog

Version numbers follow [Semantic Versioning](https://semver.org). What they promise is the [names and values in shared links](docs/product.md#a-link-that-carries-the-settings).

## Unreleased

Crop Top as an app of its own, with everything the website does.

- **Linux:** `.deb`, `.rpm`, Flatpak and AppImage. The AppImage can't open HEIC.
- **Android** 8 and later. HEIC opens from Android 10 on.
- **Windows** 10 (version 1809) and later: an installer, and a `.zip` that needs no installing. Windows may warn about it, as the app isn't signed yet: "More info", then "Run anyway".
- **ARM64 computers** have downloads of their own for Linux and Windows. Nobody has worked with them yet: the one for Linux passed a test run, and the one for Windows starts.
- **The Mac version comes later.** The website works there meanwhile, as it does on iPhone and iPad.
- **Never saves over the picture you opened,** also after it was renamed.
- **Asks after a crash** whether it may send a report. Without a yes it sends nothing.

## 1.0.0 (2026-12-31)

The first release, as a website for every current browser on phones and computers.

- **Crop** by hand or to a shape, move, zoom and turn, with a finger, a mouse or the keyboard.
- **Resize** in pixels, millimetres, centimetres or inches.
- **Meet a file size** in KB or MB: under a number, over one, or between two, with the best quality that fits.
- **Open** JPEG, PNG, WebP, AVIF, GIF, SVG, TIFF, JPEG XL, BMP, ICO and, where the browser or the system can, HEIC.
- **Save** as JPEG, PNG, WebP, AVIF, GIF, TIFF, JPEG XL, BMP or ICO.
- **Several pictures** at once, cut evenly around the middle.
- **See what a picture gives away,** such as where it was taken. Saved files don't carry it.
- **Share the settings** as a link, which contains no pictures.
- **Work without a connection** after the first visit. The rarer formats do once they've been used.

Pictures never leave the device. There is no account, no advertising and no analytics.

Known limits: HEIC doesn't open in Firefox on computers and Android, in Safari 16, on Linux, or on Windows without Microsoft's extension for it, and the page says what to do instead. The other limits are in [what it leaves out](docs/product.md#what-it-leaves-out).
