#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
v=$(target/release/lz-streamer --version | awk '{print $2}')
pkg=$(mktemp -d)
trap 'rm -rf "$pkg"' EXIT
mkdir -p target/desktop "$pkg/DEBIAN" "$pkg/usr/share/applications" "$pkg/usr/bin" "$pkg/usr/lib/lz-streamer/plugins" "$pkg/usr/share/doc/lz-streamer"
install -m 644 LICENSE THIRD_PARTY_NOTICES.txt "$pkg/usr/share/doc/lz-streamer/"
install -m 755 target/release/lz-streamer "$pkg/usr/lib/lz-streamer/"
install -m 755 target/release/avm{enc,dec} "$pkg/usr/lib/lz-streamer/"
install -m 644 target/release/AVM-{LICENSE,PATENTS}.txt "$pkg/usr/lib/lz-streamer/"
for plugin in fallbackswitch rsaudiofx; do
  install -m 644 "target/plugins/libgst$plugin.so" "$pkg/usr/lib/lz-streamer/plugins/"
done
cat >"$pkg/usr/bin/lz-streamer" <<'LAUNCH'
#!/bin/sh
export GST_PLUGIN_PATH="/usr/lib/lz-streamer/plugins${GST_PLUGIN_PATH:+:$GST_PLUGIN_PATH}"
exec /usr/lib/lz-streamer/lz-streamer "$@"
LAUNCH
chmod 755 "$pkg/usr/bin/lz-streamer"
cat >"$pkg/usr/share/applications/lz-streamer.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=LZ Streamer
Exec=/usr/bin/lz-streamer
Icon=video-display
Categories=AudioVideo;Video;
Terminal=true
DESKTOP
cat >"$pkg/DEBIAN/control" <<CONTROL
Package: lz-streamer
Version: $v
Section: video
Priority: optional
Architecture: amd64
Maintainer: Lars Zumpe <larszu@users.noreply.github.com>
Depends: libc6 (>= 2.39), libstdc++6, libgstreamer1.0-0 (>= 1.24), libgstreamer-plugins-bad1.0-0, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-plugins-bad, gstreamer1.0-plugins-ugly, gstreamer1.0-libav, xdg-utils
Description: LZ Streamer video encoder and decoder with browser interface
CONTROL
chmod 755 "$pkg" "$pkg/DEBIAN"
dpkg-deb --root-owner-group --build "$pkg" "target/desktop/lz-streamer-$v-linux-amd64.deb"
