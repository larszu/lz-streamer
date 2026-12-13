## LZ Streamer 0.5.0

- 4K mit 25, 30, 50 oder 60 fps, auch aus HD. Bei UHD wird der zweite Stream mit 1080 × 1920 und eigener Bitratengrenze gesendet.
- HEVC und AV1 über Enhanced RTMP bei kompatiblen Encodern und Zielen. HEVC braucht eflvmux. AV1 ist experimentell und nur für den RTMP-Ausgang ohne Aufnahme und eingebettete Untertitel gedacht.
- Upload optional manuell eingeben oder per Klick am Senderechner messen (12 MB Testdaten an Cloudflare). Die Bitrate wird vor dem Start mit 25 % Reserve berechnet.
- „Key gespeichert“ mit eigenem Ändern-Button. RTMP-Quittungen und Erkennung von unterbrochenem Datenfluss. Den tatsächlichen Bildempfang weiterhin im Studio des Anbieters prüfen.
- Schnellstart mit Fortschrittsanzeige, einheitlichen Bedienelementen und Layout für kleinere Displays.

## Installation

- macOS auf Apple Silicon benötigt vorab GStreamer aus Homebrew (`brew install gstreamer`). PKG installieren und „LZ Streamer“ in Programme öffnen. App und Installer sind nicht notarisiert.
- Windows x64 benötigt [GStreamer MSVC 64 Bit](https://gstreamer.freedesktop.org/download/) mit vollständigem Plugin-Satz und dem bin-Ordner im PATH. Danach Setup ausführen.
- Ubuntu 24.04 x86_64 mit `sudo apt install ./lz-streamer-0.5.0-linux-amd64.deb` installieren.

Die Oberfläche öffnet sich im Standardbrowser. Vor dem Wechsel von einer älteren Installation laufende Aufnahmen und Streams beenden. Im Schnellstart die Quelle prüfen und zuerst „Lokaler Test“ wählen. Zugangsdaten stehen in der lokalen Konfiguration im Klartext.
