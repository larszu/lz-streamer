## LZ Streamer 0.4.0

- Vorschau des Videoeingangs vor dem Sendestart und lokaler Test ohne Upload
- Schnellstart für YouTube, Twitch, Facebook, Vimeo und eigene RTMP(S)-Ziele mit getrennten Feldern für URL und Key
- Optionaler zweiter 9:16-Stream mit Bewegungsverfolgung und Vorschau des Bildausschnitts
- Bessere Startfehler und automatischer Wechsel auf Software-Encoding bei abgelehntem Hardware-Format

## Installation

- macOS auf Apple Silicon benötigt vorab GStreamer aus Homebrew (`brew install gstreamer`). PKG installieren und „LZ Streamer“ in Programme öffnen. App und Installer sind nicht notarisiert.
- Windows x64 benötigt [GStreamer MSVC 64 Bit](https://gstreamer.freedesktop.org/download/) mit vollständigem Plugin-Satz und dem bin-Ordner im PATH. Danach Setup ausführen.
- Ubuntu 24.04 x86_64 mit `sudo apt install ./lz-streamer-0.4.0-linux-amd64.deb` installieren.

Die Oberfläche öffnet sich im Standardbrowser. Vor dem Wechsel von einer älteren Installation laufende Aufnahmen und Streams beenden. Im Schnellstart die Quelle prüfen und zuerst „Lokaler Test“ wählen. Zugangsdaten stehen in der lokalen Konfiguration im Klartext.
