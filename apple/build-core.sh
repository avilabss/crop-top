#!/bin/sh
# Builds the core and its Swift side for what Xcode is building. Xcode runs this before it compiles the app.
set -e
cd "$SRCROOT/../app"
# Xcode starts with none of the shell's settings, and with its own compilers first. Those in /usr/bin know where the SDK is.
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:/usr/bin:$PATH"
# Parts of the build run on the Mac itself, also when the app is for an iPhone. Each finds its own SDK without this.
unset SDKROOT

case "$PLATFORM_NAME" in
    iphoneos) target=aarch64-apple-ios ;;
    iphonesimulator) target=aarch64-apple-ios-sim ;;
    macosx) target=aarch64-apple-darwin ;;
esac
# Otherwise the app carries the paths of this computer's folders, for messages nobody sees.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$(cd .. && pwd -P)=."
# As it is shipped, also while the app is debugged: pictures take 20 times longer without optimising. So the core can't tell by
# itself that nothing of a debugged app should reach the real server.
[ "$CONFIGURATION" = Debug ] && export REPORTS_SERVER="${REPORTS_SERVER:-http://127.0.0.1:8090}"
cargo build --release --locked --package library --target "$target"

out=target/xcode
mkdir -p "$out/$PLATFORM_NAME"
cp "target/$target/release/libcroptop.a" "$out/$PLATFORM_NAME/"
# For the Mac itself, so without the deployment target that belongs to the app.
unset IPHONEOS_DEPLOYMENT_TARGET RUSTFLAGS
cargo run --quiet --locked --package bindings --bin swift-bindings -- \
    --swift-sources --headers "$out/$PLATFORM_NAME/libcroptop.a" "$out"
cargo run --quiet --locked --package bindings --bin say-so-files -- apple "$out"
# The Swift side of each part looks for its C side in a module of that name.
for part in crop_top_appFFI say_soFFI; do
    echo "module $part { header \"$part.h\" export * }"
done > "$out/module.modulemap"
../tools/licences "$target" library "$out/licences.txt"
