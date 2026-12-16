## LZ Streamer 0.8.1

- Jedes Paket enthält LICENSE und THIRD_PARTY_NOTICES.txt mit allen mitgelieferten Fremdbestandteilen und ihren Lizenztexten. Die Weboberfläche zeigt die Liste unter Verwaltung → Benutzer → „Lizenzen von Drittanbietern“.
- [Bedienungsanleitung](https://github.com/larszu/lz-streamer/blob/v0.8.1/docs/handbuch/README.md) auf Deutsch und Englisch mit Systemanforderungen.

## Aus 0.8.0

**Vor dem Update die Konfiguration geschützt sichern.** Beim Öffnen werden lokale Einstellungen verschlüsselt. Ältere Versionen können sie anschließend nicht lesen. Die Datei .lz-master-key mit sichern und vor fremdem Zugriff schützen. Alternativ vor dem ersten Start LZS_KEY_FILE auf eine separate Datei mit 32 Schlüsselbytes setzen.

- Drei Latenzprofile mit adaptiven Warteschlangen, Signalstatus und Messwerten für Verzögerung, verworfene Bilder und Wiederverbindungen.
- YouTube mit manuellem Key, zusätzlichem Backup-Sender, HLS-Upload und optionaler Kontoverbindung für Termine, Streamstatus, Chat und Statistik. Die Kontoverbindung benötigt eine eigene Google-Desktop-Clientdatei über LZS_YOUTUBE_CLIENT. Die Abnahme bei YouTube steht aus.
- Fernabhören mit Solo, Untertitelseite per QR-Code und englische Texte im Schnellstart.
- Neu in 0.8.0: Profilprüfung für YouTube vor dem Start (Auflösung, Bildrate, HDR, Keyframe), Sperre kritischer Einstellungen während des Livestreams, Überwachung von Upload, Warteschlange und Wiederverbindung, SRT-zu-Multicast-Gateway mit Verbindungslog und Tests der YouTube-Funktionen gegen aufgezeichnete Antworten.
- [Teststand und offene Punkte](https://github.com/larszu/lz-streamer/blob/v0.8.0/docs/issues-0.7.md)

## Installation

- macOS auf Apple Silicon benötigt vorab GStreamer aus Homebrew (`brew install gstreamer`). PKG installieren und „LZ Streamer“ in Programme öffnen. Ohne Apple-Zertifikate im Build bleibt das Paket unnotarisiert.
- Windows x64 benötigt [GStreamer MSVC 64 Bit](https://gstreamer.freedesktop.org/download/) mit vollständigem Plugin-Satz und dem bin-Ordner im PATH. Danach Setup ausführen.
- Ubuntu 24.04 x86_64 mit `sudo apt install ./lz-streamer-0.8.1-linux-amd64.deb` installieren.

Die Oberfläche öffnet sich im Standardbrowser. Vor dem Wechsel von einer älteren Installation laufende Aufnahmen und Streams beenden. Im Schnellstart die Quelle prüfen und zuerst „Lokaler Test“ wählen.
