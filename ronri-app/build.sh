#!/bin/bash
# Builds Ronri.app from the Rust version. Usage: ./build.sh [output folder]     (on a Mac, with Rust from rustup)
set -euo pipefail
cd "$(dirname "$0")"
out="${1:-dist}"; app="$out/Ronri.app"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
# no folder of the person who builds it ends up in the app
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME/.cargo=/cargo"$'\x1f'"--remap-path-prefix=$(cd .. && pwd -P)=/ronri"
cargo build --release --locked ${FEATURES:+--features "$FEATURES"}
rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/Ronri "$app/Contents/MacOS/Ronri"
cp icons/icon.icns "$app/Contents/Resources/Ronri.icns"; cp licences.txt "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Ronri</string>
<key>CFBundleDisplayName</key><string>Ronri</string>
<key>CFBundleIdentifier</key><string>local.ronri.desktop${ID_SUFFIX:-}</string>
<key>CFBundleExecutable</key><string>Ronri</string>
<key>CFBundleIconFile</key><string>Ronri</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
codesign --force --sign - "$app"
du -sh "$app"
