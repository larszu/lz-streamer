## LZ Streamer 0.6.1

- Korrigiert zu hohe Datenraten beim AV1-Softwareencoder in 0.6.0. Der neue Test prüft die tatsächliche Datenmenge. Im Schnellstart erscheint eine Warnung, wenn die Bildrate anhaltend unter der Vorgabe liegt.

- AV1 über Enhanced RTMP mit synchronisierter Paketfolge, wiederholten Sequenzköpfen für Schlüsselbilder und geprüfter 4K-Kachelung. Für UHD sind AV1-Encoder mit expliziter Kachelsteuerung erforderlich. Zuerst Bildrate und Ton lokal testen.
- AV2 als lokaler IVF-Videoexport mit dem AOMedia-Referenzencoder und anschließender Dekodierprüfung. In der Verwaltung unter Aufnahmen bei gestopptem Hauptkanal verfügbar. Die Probe enthält eine Sekunde Video bei 320 × 180, 8 fps und keinen Ton. Weitere Größen über die Kommandozeile.
- YouTube führt H.264, HEVC und AV1 als Live-Codecs. AV2 steht unabhängig davon für lokale Dateien zur Verfügung.

## Installation

- macOS auf Apple Silicon benötigt vorab GStreamer aus Homebrew (`brew install gstreamer`). PKG installieren und „LZ Streamer“ in Programme öffnen. App und Installer sind nicht notarisiert.
- Windows x64 benötigt [GStreamer MSVC 64 Bit](https://gstreamer.freedesktop.org/download/) mit vollständigem Plugin-Satz und dem bin-Ordner im PATH. Danach Setup ausführen.
- Ubuntu 24.04 x86_64 mit `sudo apt install ./lz-streamer-0.6.1-linux-amd64.deb` installieren.

Die Oberfläche öffnet sich im Standardbrowser. Vor dem Wechsel von einer älteren Installation laufende Aufnahmen und Streams beenden. Im Schnellstart die Quelle prüfen und zuerst „Lokaler Test“ wählen. Zugangsdaten stehen in der lokalen Konfiguration im Klartext.
