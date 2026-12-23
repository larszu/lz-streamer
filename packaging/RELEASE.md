## LZ Streamer 0.8.4

- Die Mac-App ist mit Developer ID signiert und von Apple notarisiert. Sie öffnet mit normalem Doppelklick, der Umweg über Rechtsklick → „Öffnen“ entfällt.

## Aus 0.8.3

- **Installer ohne Vorarbeit:** macOS als DMG für Apple-Chip, Windows-Setup ohne Administratorrechte. GStreamer ist in beiden enthalten, Homebrew oder eine GStreamer-Installation sind nicht mehr nötig.
- Windows startet ohne Konsolenfenster und zeigt ein Symbol im Infobereich (Oberfläche öffnen, Streamer beenden). Startmenü- und Desktop-Verknüpfung, saubere Deinstallation.
- Ein zweiter Start öffnet nur die Oberfläche der laufenden Instanz.
- Mitgeliefert wird nur LGPL- und freizügig lizenzierter GStreamer-Code. Software-H.264 kommt auf macOS und Windows von OpenH264 bzw. Media Foundation statt x264; Hardware-Encoder haben weiter Vorrang. Halbbilder und H.264 mit 10 bit/4:2:2 brauchen x264 und gibt es deshalb nur unter Linux. Details: [docs/installer.md](https://github.com/larszu/lz-streamer/blob/v0.8.3/docs/installer.md)
- Linux-Paket ohne Terminalfenster; x264 (gst-plugins-ugly) nur noch empfohlen statt vorausgesetzt.

## Aus 0.8.1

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

- **macOS:** `lz-streamer-0.8.4-macos-arm64.dmg` (Apple-Chip) öffnen und „LZ Streamer“ auf „Programme“ ziehen. Die App ist signiert und von Apple notarisiert.
- **Windows 10/11 x64:** `lz-streamer-0.8.4-windows-x64-setup.exe` doppelklicken. Ist das Setup unsigniert, bei SmartScreen „Weitere Informationen“ → „Trotzdem ausführen“.
- **Ubuntu 24.04:** `lz-streamer-0.8.4-linux-amd64.deb` doppelklicken (App-Zentrum) oder `sudo apt install ./lz-streamer-0.8.4-linux-amd64.deb`.

Die Oberfläche öffnet sich im Standardbrowser. Vor dem Wechsel von einer älteren Installation laufende Aufnahmen und Streams beenden. Auf dem Mac die alte Version aus „Programme“ ersetzen; eine per PKG installierte 0.8.1 wird dabei überschrieben.
