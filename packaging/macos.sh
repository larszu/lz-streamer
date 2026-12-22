#!/bin/bash
# macOS-App mit eigener GStreamer-Laufzeit als DMG (App in „Programme“ ziehen).
# Vorher: packaging/gstreamer-macos.sh sdk und cargo build --release mit dessen PKG_CONFIG_PATH.
# Ohne Signier-Secrets wird ad hoc signiert (siehe mac-signing.sh), mit ihnen signiert und notarisiert.
set -euo pipefail
cd "$(dirname "$0")/.."
arch=$(uname -m)                                   # arm64 | x86_64
label=$([[ $arch == arm64 ]] && echo arm64 || echo x64)
bin=target/release/lz-streamer
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
dest=target/desktop
app="$dest/LZ Streamer.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
swiftc -O -target "$arch-apple-macos13.0" packaging/Launcher.swift -o "$app/Contents/MacOS/Launcher"
cp "$bin" "$app/Contents/MacOS/"
for tool in avmenc avmdec; do cp "target/release/$tool" "$app/Contents/MacOS/"; done
cp target/release/AVM-{LICENSE,PATENTS}.txt LICENSE THIRD_PARTY_NOTICES.txt "$app/Contents/Resources/"

# App-Symbol aus packaging/icon (lz-icons)
iconset=$(mktemp -d)/lz-streamer.iconset
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
  sips -z $s $s packaging/icon/lz-streamer-1024.png --out "$iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) packaging/icon/lz-streamer-1024.png --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/lz-streamer.icns"

cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Launcher</string>
<key>CFBundleIdentifier</key><string>de.larszumpe.lz-streamer</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleName</key><string>LZ Streamer</string>
<key>CFBundleDisplayName</key><string>LZ Streamer</string>
<key>CFBundleIconFile</key><string>lz-streamer</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>LSUIElement</key><true/>
<key>NSCameraUsageDescription</key><string>Video für den Stream aufnehmen</string>
<key>NSMicrophoneUsageDescription</key><string>Ton für den Stream aufnehmen</string>
<key>NSLocalNetworkUsageDescription</key><string>Streams an Geräte im lokalen Netz senden und empfangen (SRT, NDI)</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"

# GStreamer ins Bündel (ohne GPL-Teile) und das Programm darauf verweisen
packaging/gstreamer-macos.sh bundle "$app" "$arch"
gst_rpath=@executable_path/../Frameworks/GStreamer/lib
for exe in "$app/Contents/MacOS/lz-streamer"; do
  # Bau-Pfade (SDK, Homebrew) entfernen, nur der Bündelpfad bleibt
  while read -r rp; do install_name_tool -delete_rpath "$rp" "$exe"; done < <(otool -l "$exe" | awk '/LC_RPATH/ {getline; getline; print $2}')
  install_name_tool -add_rpath "$gst_rpath" "$exe"
done

# Signieren: von innen nach außen
source packaging/mac-signing.sh
while IFS= read -r -d '' f; do
  codesign --force "${sign_app[@]}" "$f"
done < <(find "$app/Contents/Frameworks/GStreamer" -type f \( -name '*.dylib' -o -name '*.so' \) -print0)
codesign --force "${sign_worker[@]}" "$app/Contents/Frameworks/GStreamer/libexec/gst/gst-plugin-scanner"
for tool in avmenc avmdec; do codesign --force "${sign_app[@]}" "$app/Contents/MacOS/$tool"; done
codesign --force "${sign_worker[@]}" "$app/Contents/MacOS/lz-streamer"
codesign --force "${sign_app[@]}" "$app"
codesign --verify --deep --strict "$app"

# Prüfung in sauberer Umgebung: kein Homebrew im PATH, keine DYLD-Variablen
packaging/macos-check.sh "$app"

if [[ -n "${signing_dir:-}" ]]; then
  ditto -c -k --keepParent "$app" "$dest/notarize.zip"
  notarize "$dest/notarize.zip" "$app"
  rm -f "$dest/notarize.zip"
  spctl --assess --type execute --verbose "$app"
fi

# DMG: App + Verknüpfung auf /Applications + Hinweis zum ersten Öffnen
dmg="$dest/lz-streamer-$version-macos-$label.dmg"
stage=$(mktemp -d)/stage
mkdir -p "$stage"
ditto "$app" "$stage/LZ Streamer.app"
ln -s /Applications "$stage/Programme"
cp packaging/MAC-LIESMICH.txt "$stage/LIESMICH.txt"
rm -f "$dmg"
hdiutil create -volname "LZ Streamer $version" -srcfolder "$stage" -fs HFS+ -format UDZO -imagekey zlib-level=9 -ov "$dmg"
if [[ -n "${signing_dir:-}" ]]; then
  codesign --force "${sign_app[@]}" "$dmg"
  notarize "$dmg" "$dmg"
fi
echo "→ $dmg ($(du -h "$dmg" | cut -f1))"
