# How the apps are built

One shared part in Rust does everything but the screen. Each system's app draws what it says, with that system's own controls.

| Part | Where | What it does |
|---|---|---|
| Core | `core/` | The same as on the website, see `architecture.md` |
| Formats | `codecs/` | Opens and writes pictures, without a browser to do it |
| Shared part | `app/` | Settings, frame, the work on a thread of its own, results as files, every word on the screens (`src/text/`), the question after a crash |
| Library | `app/library`, `app/bindings` | The shared part for Swift, Kotlin and C#, through UniFFI |
| Linux | `linux/` | GTK 4 and libadwaita, in Rust. `linux/package` has what the packages need |
| Android | `android/` | Compose and Material 3, in Kotlin |
| Apple | `apple/` | SwiftUI, one Xcode project for iPhone, iPad and Mac |
| Windows | `windows/` | WinUI 3 in C#, compiled ahead of time |
| Name, id, version | `identity.xcconfig` | For all builds, and all that people see of them |

`app/` is a workspace of its own, so that building the website needs neither GTK nor the library for crash reports.

A screen gets a `State` after each change and passes on what people do: text as they typed it, fingers and the mouse as points on the stage. It decides nothing and has no words or numbers of its own. So nearly everything is tested without a screen, on Linux.

**Another name** only takes `identity.xcconfig`, where the id can never change once an app is published. The old one would stay in the names of code that nobody sees: the Kotlin packages (`android/`, `app/uniffi.toml`), the Xcode project and its scheme, the Rust packages. The server for crash reports is in `app/src/reports.rs`, and the tests in `app/src/settings.rs` and `reports.rs` name the site and the address.

## Building and testing

For Linux and the tests, a computer with Docker.

| | |
|---|---|
| Tests of the shared part and of the app for Linux | `tools/run-linux cargo test -p crop-top-app -p crop-top` |
| Tests of the formats that the apps open and write | `tools/run cargo test -p crop-top-codecs --features apps` |
| The app for Linux, to try | `tools/run-linux cargo build -p crop-top`, then `app/target/debug/crop-top` |
| Its packages, for this computer's kind of processor | `tools/package-linux`, into `target/packages` |
| The app for Android, with JDK 21, the NDK, `nasm` and Rust's three Android targets | `cd android && ./gradlew assembleRelease`, into `android/build/outputs/apk/release`. `-Pprocessors=arm64-v8a` builds for one kind of processor |
| The app for Apple's systems, on a Mac with Xcode and Rust | `apple/CropTop.xcodeproj`; Xcode builds the core by itself |
| The download for the Mac | `apple/package-mac`, into `target/packages` |
| The app and downloads for Windows, on Windows | `tools/package-windows build`, then `tools/package-windows pack`, into `target/packages` |

A debug build sends crash reports to this computer and not to the real server.

## Linux packages

| | Runs on | HEIC |
|---|---|---|
| `.deb` | Ubuntu 24.04, Debian 13 and later | With the system's loader, which the package recommends |
| `.rpm` | Fedora, openSUSE and others with GTK 4.14, libadwaita 1.5 and glibc 2.39 | With the system's loader, if it has one |
| Flatpak | Any distribution with Flatpak, also old ones | With the runtime's |
| AppImage | Any distribution since 2024 | No |

**Built on Ubuntu 24.04**, as a program runs on no older C library than it was built with. That is the oldest one with the libadwaita the app needs. Older systems have the Flatpak.

**The AppImage leaves the C library, Wayland and the graphics to the computer.** One with all libraries inside also ran on Ubuntu 20.04, but not on Arch: the computer's graphics drivers needed a newer Wayland library than the one inside. Taking newer ones along would only put that off until the drivers move on. Taking the drivers along as well would add about 100 MB unpacked. Of its 44 MB, a third is data for Unicode that GTK's libraries bring.

**The AppImage can't open HEIC.** It would have to contain a decoder, which needs a patent licence, see `architecture.md`. The app says so; the other packages open it.

**The Flatpak is packed without `flatpak-builder`**, from the same program as the others. Flathub would build it from source, with a recipe of its own.

**No "Share" button**, as desktops on Linux have no common way to hand a file to another program. The picture can be dragged into one from its small image, or copied.

As files of their own beside the program, GTK, libadwaita and what they need can be replaced by anybody, as their licence, the LGPL, asks for.

## Windows packages

For Windows 10 version 1809 and later, x64 and ARM64: an installer that needs no administrator, and a .zip to unpack anywhere. Both contain all they need. To sign, sign the program and `croptop.dll` between `build` and `pack`, and the installers afterwards. The .pdb files are kept in a .zip of their own, to look up what a crash report names.

**HEIC** opens with Microsoft's "HEIF Image Extension" and "HEVC Video Extensions" from the Store; the app says so if they're missing. Windows gives no transparency for it.

**One window for each copy of the program.** An installed and a portable one can run side by side, each with its own folder for results.

## Android packages

For Android 8 and later: one package for each kind of processor, and one that installs everywhere and is almost three times as large. The libraries inside are compressed, which halves the download and takes about 8 MB more on the phone.

**Signing** takes the key file from `ANDROID_KEYSTORE` and its password from `ANDROID_KEYSTORE_PASSWORD`; the alias is `release`. Without them the packages are called `-trial`, and a released app can't take their place. An app can only ever be updated with the same key.

**To look up a crash**, keep `libcroptop.so` of each processor from `app/target/<target>/release` and `mapping.txt` from `android/build/outputs/mapping/release`.

**Saving never writes into a file that is there.** From Android 10 results go into Pictures, and kinds that the phone doesn't know as pictures into Downloads. Android 8 and 9 ask where to. There is no way to put a whole file in the place of another one there, so one that has something in it is refused.

**HEIC** opens with the system's decoder, from Android 10. **The place where a photo was taken** is removed by Android 10 and later before the app gets the photo.

**Memory:** the largest photo may take a sixth of the device's memory, and half with writing. Neither a phone with 4 GB nor one with 12 GB ended the app at that limit.

**Links with settings** open the app from Android 12 only if the site serves `/.well-known/assetlinks.json` with the fingerprint of the release key.

## iPhone, iPad and Mac

For iOS and iPadOS 16 and macOS 13, on Apple silicon only.

**The Mac download** is signed with a "Developer ID Application" certificate and checked by Apple. `apple/package-mac` takes the certificate from the keychain, and the key for Apple's check from the keychain or the environment. Until Apple has checked it, the file is called "unchecked" and the script ends with an error.

**HEIC and camera files** open with the system's own decoder.

**One window, also on the Mac and the iPad**, as only one large photo is in memory at a time.

**On iPhone and iPad, people choose a folder to save to.** The system's dialog for a single file writes it by itself, and replaced an original when the names were the same. The core writes into the folder instead, beside what is there.

**On the Mac, the sandbox allows nothing beside a chosen file.** To replace one, the app uses the system's folder for replacements.

**From other apps**, pictures come through "Open in". Photos doesn't offer that. A share extension would have too little memory for large photos.

## Releases

`.github/workflows/release.yml` makes every download from a tag that is called after the version, such as `v1.2.3`, and puts them into a draft that somebody then publishes, with the files that a crash report is looked up with beside them (`.debug`, `symbols`, `dSYM`). The text of the release is what `CHANGELOG.md` says about that version. Started by hand, it only builds, without the Mac and with Android's packages for trying out: anybody can download what a run makes, so nothing but a release gets signed.

1. Set `APP_VERSION` in `identity.xcconfig`, and raise `APP_BUILD`.
2. In `CHANGELOG.md`, turn "Unreleased" into the version with its date, such as `## 1.2.3 (2027-01-31)`.
3. Push the tag.
4. Try the files from the draft, then publish it.

**The Mac can come later.** Without its certificate, or when Apple's check fails, that part ends with an error, and the draft has the downloads for all other systems. "Re-run failed jobs", which GitHub offers for 30 days, then builds only the Mac's part and adds it to the same release, also after somebody published it, unless the repository makes releases immutable. The other files stay as they are. What `README.md` and the text of the release say about the Mac is corrected by hand.

It needs these secrets:

| | |
|---|---|
| `ANDROID_KEYSTORE`, `ANDROID_KEYSTORE_PASSWORD` | The key file for Android in base64, and its password |
| `MAC_CERTIFICATE`, `MAC_CERTIFICATE_PASSWORD` | The "Developer ID Application" certificate with its key, a .p12 file in base64, and its password |
| `NOTARY_KEY`, `NOTARY_KEY_ID`, `NOTARY_ISSUER` | A key of App Store Connect for Apple's check: the text of its .p8 file, its ID and the ID of the issuer |

## Originals and results

**No original is written over**, wherever it lies by now. The shared part knows the pictures that were opened since the start in three ways: by the system's number for the file, so also one that was renamed or changed; by their place, for one that another program saved anew; and by what is in them, for one that a sandbox shows under another path.

**A file is saved whole or not at all.** It's written beside its place first and then put there in one step, so a full disk or an app that ends leaves what was there. Some sandboxes allow nothing beside the file that was chosen. A new file is written there directly, but one that is there already is never written into: the app then has to use its system's own way to replace a file, as on the Mac, or say that it wasn't saved.

**Only what the screen showed can be saved.** Each result has a number, and "Save all" passes on the numbers it was pressed for. If other pictures arrive while somebody chooses a folder, nothing is saved, and the app says why.

**A file that was handed to another app stays for a day**, also after the app ends, as nobody says when they're done reading it. No other picture ever gets the same path: the leave to read it could outlive the picture.

## Broken and hostile files

Browsers open pictures in a process of their own; the apps do it in theirs. So the size of a picture is looked at before any memory is taken for it, also of one inside a drawing, a packed drawing is only unpacked up to 64 MB, and drawings may lie inside each other two deep. Writing takes memory too, for AVIF up to 32 bytes for each pixel: a format that needs more than the device has is refused with a word about it, as the system would end the app without one. Opening a picture and looking at a finished one take up to 12 bytes for each pixel, and wait while something else needs the memory. A file larger than the largest photo in memory, such as a film, isn't read at all. A decoder that fails on the way is caught, and the picture reported as damaged. Only a helping thread of the AVIF decoder can't be caught, as the others would wait for it forever: there the app ends and asks about a report at its next start.

## Drawings

An SVG has no pixels, so its longer side gets 4096, as on the website. Pictures it refers to are only shown if they're inside the file: nothing else on the device is opened for it. If a font isn't installed, another one takes its place.
