#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(target/release/lz-streamer --version | awk '{print $2}')
dest=target/desktop
app="$dest/LZ Streamer.app"
mkdir -p "$app/Contents/MacOS"
swiftc -O packaging/Launcher.swift -o "$app/Contents/MacOS/Launcher"
cp target/release/lz-streamer "$app/Contents/MacOS/"
cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Launcher</string>
<key>CFBundleIdentifier</key><string>de.larszumpe.lz-streamer</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleName</key><string>LZ Streamer</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
<key>NSCameraUsageDescription</key><string>Video für den Stream aufnehmen</string>
<key>NSMicrophoneUsageDescription</key><string>Ton für den Stream aufnehmen</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app/Contents/MacOS/lz-streamer"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
"$app/Contents/MacOS/lz-streamer" --version
ditto -c -k --keepParent "$app" "$dest/lz-streamer-macos-$(uname -m).zip"

pkgbuild --component "$app" --identifier de.larszumpe.lz-streamer --version "$version" \
  --install-location /Applications "$dest/lz-streamer-$version-macos-$(uname -m).pkg"
