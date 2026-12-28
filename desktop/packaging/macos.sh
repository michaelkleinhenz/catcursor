#!/bin/sh
# Builds "Cat Cursor.app" for Apple and Intel Macs. Run it on a Mac.
set -eu
cd "$(dirname "$0")/.."

export MACOSX_DEPLOYMENT_TARGET=11.0
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin
cargo run --release --locked --example icons -- target/icons

app="target/Cat Cursor.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/catcursor" \
    target/aarch64-apple-darwin/release/catcursor target/x86_64-apple-darwin/release/catcursor
iconutil -c icns -o "$app/Contents/Resources/CatCursor.icns" target/icons/CatCursor.iconset
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
sed "s/VERSION/$version/" packaging/Info.plist > "$app/Contents/Info.plist"

# Signs without an Apple account. Apple chips refuse to run unsigned programs.
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" target/CatCursor-macOS.zip
echo "Built $app and target/CatCursor-macOS.zip"
