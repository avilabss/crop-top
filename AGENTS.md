# Working on Crop Top

Resize, crop, convert and clean up pictures, right in your browser. Pictures never leave your device.

**Platforms:** a website first, for every current browser on phones and computers. Native apps for iPhone, iPad, Mac, Android, Windows and Linux follow from the same core. Every feature is planned for all of them; one left out has its reason in the docs.

**Built with:** a core in Rust, compiled to WebAssembly for the website, whose pages stay light and mostly static. The apps get each system's own screens: SwiftUI on Apple devices, Compose on Android, WinUI 3 in C# on Windows, GTK 4 with libadwaita on Linux.

## What must stay true

- Pictures never leave the device. No account, no upload, no analytics, no ads, and no made-up waiting.
- Never overwrite someone's original.
- A size asked for is a size met: "under 50 KB, 200 × 230 pixels" is exactly that, with the best quality that fits.
- Hidden data in a picture, such as where it was taken, is shown, and a saved result says whether it still has it.
- Fast, native and useful come first. Each part uses the technology that does its job best with the smallest footprint, never at the cost of features. A look is colour, type and how progress shows; it may not cost speed, memory or battery.
- Supporting an old browser, system version or device may not cost people on current ones. Small difference: keep it. Large: drop it, and tell the owner, who may still decide to keep it. The table "Oldest versions" in `docs/architecture.md` has what was measured and decided.

## Rules

- General only: nothing for a particular form, document, authority, country or website, not as a page, a preset or advice.
- Logic must be testable without a screen, on Linux. Keep screens thin.
- Prefer the platform's own way and maintained libraries over code of our own.
- The code is under MIT. Dependencies must allow that and an app on the App Store: MIT, BSD, Apache-2.0, MPL-2.0 or similar. No GPL, LGPL or AGPL code from others. The one exception is GTK and the system's libraries that come with it, for the app on Linux: they're under the LGPL and stay files of their own, which anybody can replace.
- The name and logo stay Avi Labs' own whatever the code's licence says.
- Don't copy code or design from other sites or apps, whatever their licence.
- No secrets, real addresses, private data or screenshots of real systems in the repository: it's made for the public, with its history.
- Keep this file short and current. How the parts fit together goes in `docs/architecture.md`, what the product is in `docs/product.md`.
