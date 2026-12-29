#!/bin/bash
# Builds Ronri.app. Usage: mac/build.sh [output folder]
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-dist}"; app="$out/Ronri.app"; tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
version="$(sed -n 's/^version = "\(.*\)"/\1/p' pyproject.toml)"
rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/python/ronri/web" "$tmp/icon.iconset"
swiftc -O -target "$(uname -m)-apple-macos13.0" mac/main.swift mac/window.swift ${EXTRA_SWIFT:-} -o "$app/Contents/MacOS/Ronri" -framework Cocoa -framework WebKit
cp ronri/*.py ronri/std.ronri ronri/guide.md "$app/Contents/Resources/python/ronri/"
mkdir -p "$app/Contents/Resources/python/examples"; cp examples/*.tex examples/*.bib examples/*.pdf examples/*.py examples/*.csv "$app/Contents/Resources/python/examples/"
mkdir -p "$app/Contents/Resources/python/ronri/latex"; cp ronri/latex/*.sty "$app/Contents/Resources/python/ronri/latex/"
mkdir -p "$app/Contents/Resources/python/ronri/tutorial"; cp ronri/tutorial/* "$app/Contents/Resources/python/ronri/tutorial/"
cp ronri/web/* "$app/Contents/Resources/python/ronri/web/"
swiftc mac/icon.swift -o "$tmp/icon"; "$tmp/icon" "$tmp/icon.iconset"
iconutil -c icns "$tmp/icon.iconset" -o "$app/Contents/Resources/Ronri.icns"
cat > "$app/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Ronri</string>
<key>CFBundleDisplayName</key><string>Ronri</string>
<key>CFBundleIdentifier</key><string>local.ronri.app${ID_SUFFIX:-}</string>
<key>CFBundleExecutable</key><string>Ronri</string>
<key>CFBundleIconFile</key><string>Ronri</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict></plist>
P
codesign --force --sign - "$app"
echo "$app"
