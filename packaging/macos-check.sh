#!/bin/bash
# Prüft eine fertige LZ Streamer.app wie auf einem frischen Mac: PATH ohne Homebrew, keine
# DYLD-Variablen, jede Bibliothek aus dem Bündel oder dem System, GStreamer lädt die eigenen Plugins.
set -euo pipefail
app=${1:?App}
exe="$app/Contents/MacOS/lz-streamer"
bad=0
while IFS= read -r -d '' f; do
  file "$f" | grep -q 'Mach-O' || continue
  while read -r dep; do
    case "$dep" in
      /usr/lib/*|/System/*|@rpath/*|@executable_path/*|@loader_path/*) ;;
      *) echo "$(basename "$f"): $dep liegt außerhalb von Bündel und System" >&2; bad=1 ;;
    esac
  done < <(otool -L "$f" | tail -n +2 | awk '{print $1}')
  if otool -l "$f" | awk '/LC_RPATH/ {getline; getline; print $2}' | grep -Ev '^(@(executable|loader)_path|/usr/lib/)'; then
    echo "$(basename "$f"): absoluter rpath im Bündel" >&2; bad=1
  fi
done < <(find "$app/Contents" -type f -print0)
[[ $bad == 0 ]] || exit 1
home=$(mktemp -d)
run() { env -i HOME="$home" PATH=/usr/bin:/bin:/usr/sbin:/sbin TMPDIR="${TMPDIR:-/tmp}" "$@"; }
run "$exe" --version
out=$(run "$exe" info 2>&1) || { echo "$out" >&2; exit 1; }
echo "$out" | grep -E '"factory"|Fehlt' | head -30 || true
# Pflichtbausteine aus dem Bündel: Rückfall-Umschalter (gst-plugins-rs) und ein H.264-Encoder
for need in vtenc_h264_hw; do
  echo "$out" | grep -q "\"$need\"" || { echo "$need fehlt im Bündel" >&2; exit 1; }
done
if echo "$out" | grep -q '^Fehlt:'; then echo "Bausteine fehlen im Bündel" >&2; exit 1; fi
if grep -rl '/opt/homebrew' "$home" 2>/dev/null; then echo "Homebrew-Pfad in der Registry" >&2; exit 1; fi
reg=$(find "$home" -name 'gst-registry-*.bin')
LC_ALL=C grep -a -q 'Frameworks/GStreamer/lib/gst-plugins' $reg || { echo "Registry zeigt nicht ins Bündel" >&2; exit 1; }
echo "Saubere Umgebung: ok"
rm -rf "$home"
