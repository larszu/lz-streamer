- SRT-zu-Multicast-Gateway ohne Neukodierung: Netzeingang auf Durchreichen stellen, einen UDP-Ausgang mit Multicast-Adresse und Netzwerkkarte anlegen. Das Verbindungslog (Reconnect-Zähler, RTT, Bitrate, Zustandswechsel) steht im Kanalstatus unter `connlog`, die TR-101-290-Prüfung (Priorität 1 und 2) im selben Status.
# LZ Streamer | Livestream-Software und SRT-Encoder für Mac, Windows und Linux

[Produktseite](https://streamer.zumpelars.de/) · [English](README.md) · [Download](#download-und-installation) · [YouTube einrichten](#wie-starte-ich-einen-youtube-livestream) · [Latenz](#wie-gering-ist-die-latenz) · [Preis und Kontakt](#was-kostet-lz-streamer)

**LZ Streamer** ist eine Streaming-Software von [Lars Zumpe Medienproduktion](https://zumpelars.de/). Sie nimmt das Bild einer Kamera oder eines Bildmischers entgegen, zeigt es vor Sendebeginn im Browser und überträgt es an eine Streaming-Plattform oder einen zweiten Standort. Der Rechner vor Ort übernimmt die Kodierung. Als SRT-Decoder kann LZ Streamer das Signal am Ziel wiedergeben.

[Interesse anmelden](https://streamer.zumpelars.de/#kontakt) · [Beta-Status](https://streamer.zumpelars.de/#product-status) · [Version 0.7.0 vom 14. Dezember 2026](https://github.com/larszu/lz-streamer/releases/tag/v0.7.0)

## Für welche Produktionen eignet sich LZ Streamer?

| Einsatz | So funktioniert es |
| --- | --- |
| Veranstaltung oder Konferenz | Das Programmbild vom Mischer in 16:9 senden und für Smartphones einen eigenen 9:16-Ausschnitt wählen. |
| Gottesdienst an mehreren Standorten | Die Übertragung am Empfangsort puffern, zeitversetzt abspielen und über gesetzte Marken im Puffer springen. |
| Live-Zuspielung ins Studio | Ein SRT-Signal senden, am zweiten Rechner dekodieren und Paketverluste sowie erneute Übertragungen beobachten. |
| Mehrsprachige Veranstaltung | Live-Text eingeben oder Sprache lokal mit Whisper erkennen. Das Publikum kann die Untertitelseite per QR-Code aufrufen, wenn das Gerät den Server erreicht und die nötigen Zugriffsrechte hat. |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/betrieb-dark.png">
  <img src="docs/screenshots/betrieb.png" alt="LZ Streamer im Browser mit Videovorschau, Encoderstatus und SRT-Kanal" width="100%">
</picture>

## Download und Installation

| System | Installer | Installation |
| --- | --- | --- |
| macOS mit Apple-Chip | [DMG laden](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/lz-streamer-0.8.3-macos-arm64.dmg) | DMG öffnen, „LZ Streamer“ auf „Programme“ ziehen. |
| macOS mit Intel-Prozessor | [DMG laden](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/lz-streamer-0.8.3-macos-x64.dmg) | wie oben |
| Windows 10/11 x64 | [Setup laden](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/lz-streamer-0.8.3-windows-x64-setup.exe) | Doppelklick, ohne Administratorrechte. Legt Startmenü- und Desktop-Verknüpfung an. |
| Ubuntu 24.04 amd64 | [Debian-Paket laden](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/lz-streamer-0.8.3-linux-amd64.deb) | Doppelklick öffnet das App-Zentrum, oder `sudo apt install ./lz-streamer-0.8.3-linux-amd64.deb`. |

GStreamer ist in den Installern für macOS und Windows enthalten, vorher muss nichts installiert werden. Unter Linux holt das Paket GStreamer aus Ubuntu.

**Erster Start auf dem Mac:** Solange die App nicht von Apple notarisiert ist, meldet macOS, dass der Entwickler nicht überprüft werden kann. In „Programme“ mit der rechten Maustaste auf LZ Streamer klicken und „Öffnen“ wählen, unter macOS 15 und neuer Systemeinstellungen → Datenschutz & Sicherheit → „Trotzdem öffnen“. **Unter Windows** zeigt SmartScreen beim unsignierten Setup „Der Computer wurde durch Windows geschützt“: „Weitere Informationen“ → „Trotzdem ausführen“. Beides ist nur einmal nötig.

[Bedienungsanleitung mit Bildern](docs/handbuch/README.md) · [SHA-256-Prüfsummen](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/SHA256SUMS) · [Änderungen in 0.8.3](packaging/RELEASE.md) · [Was im Installer steckt](docs/installer.md) · [Technisches Handbuch auf Englisch](README.md#overview)

**Vor einem Update** laufende Übertragungen und Aufnahmen beenden und die Konfiguration geschützt sichern. Version 0.7.0 verschlüsselt ältere Einstellungen beim Öffnen. Ältere Versionen können diese Dateien anschließend nicht mehr lesen. Die zugehörige Datei `.lz-master-key` geschützt mitsichern. Wer auf Konfiguration und Schlüssel zugreifen kann, kann die Daten entschlüsseln. [Details zur Schlüsselverwaltung](README.md#security-and-operational-notes)

### Systemanforderungen

| | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Betriebssystem | macOS 13 oder neuer | Windows 10 oder 11, 64 Bit (auf echter Hardware nicht geprüft) | Ubuntu 24.04; andere Distributionen nicht geprüft |
| Prozessor | Apple Silicon oder Intel | x64; kein Paket für Arm | x86_64 (amd64) |
| GStreamer | im Installer (1.26) | im Installer (1.26) | ab 1.24 über die Paketabhängigkeiten |

Arbeitsspeicher: keine gemessene Mindestangabe. Grafikkarte: optional für VideoToolbox, NVENC, Quick Sync/VA-API oder AMF, sonst kodiert OpenH264 (macOS, Windows) bzw. x264 (Linux) auf dem Prozessor. Eingang: DeckLink/UltraStudio mit Blackmagic Desktop Video, USB/UVC bis 1080p60, Dateien oder Netzwerkquellen. Browser: ein aktueller Desktop-Browser (geprüft mit Chromium). Vor einer Produktion den lokalen Test mit dem geplanten Format laufen lassen.

## Wie starte ich einen YouTube-Livestream?

1. LZ Streamer öffnen. Falls der Browser nicht startet, [die lokale Oberfläche](http://127.0.0.1:4200) aufrufen.
2. Kamera, Bildmischer oder Testbild auswählen. In der Vorschau das Eingangssignal prüfen.
3. Den Modus **Lokaler Test** starten, Bildrate und Ton kontrollieren und den Test wieder beenden. Dabei geht kein Video an YouTube.
4. **YouTube** wählen, die voreingestellte Serveradresse mit der Endung `/live2` stehen lassen und den Stream-Key separat einfügen. Drei Punkte kennzeichnen einen gespeicherten Key.
5. Für die erste Probe H.264, AAC und 1080p wählen. Die Übertragung starten und Bild und Ton in YouTube Studio prüfen. Je nach Event muss die Veröffentlichung dort separat gestartet werden.

Ein Stream-Key genügt für den manuellen Start. Wer Termine, Streamstatus, Zuschauerzahlen und Chat direkt in LZ Streamer sehen möchte, benötigt für die Kontoverbindung einen eigenen [Google-OAuth-Desktop-Client](README.md#latency-and-youtube-setup). Der Chat lässt sich derzeit nur mitlesen. Die Prüfung mit echten YouTube-Events steht aus. Vor dem Start prüft der Encoder ein YouTube-Ziel gegen die Ingest-Regeln (bis 2160p, höchstens 60 Bilder/s, HDR nur mit HEVC oder AV1 in 10 Bit, Keyframe-Abstand bis 4 s). Fehler verhindern den Start, Warnungen nicht; `GET /api/youtube/validate` listet die Befunde. `cargo test --test youtube_matrix` prüft jede Kombination aus Auflösung (720p bis 2160p), Bildrate (24 bis 60), Codec, Farbformat und SDR/PQ/HLG gegen Profil- und Pipelineprüfung. Für YouTube gilt 4:2:0, HDR nur mit HEVC in 10 Bit, AV1 nur mit 8 Bit und SDR. Bei laufendem Kanal ergänzt dieselbe Schnittstelle Upload-Befunde: Sendewarteschlange fast voll, Durchsatz unter 70 % der eingestellten Bitrate, verworfene Bilder, Wiederverbindungen und unterbrochene Verbindung. Wiederverbindungen laufen zum selben Event und beenden es nie. RTMP-`flashVer` und HLS-User-Agent tragen `Lars Zumpe LZ Streamer/<Version>` aus den Build-Daten, ohne Benutzerdaten. Läuft ein YouTube-Kanal, lehnt die REST-Schnittstelle Änderungen an Codec, Auflösung, Bildrate, Keyframes, Farbformat, Eingang sowie Ziel und Key ab. Untertitel, Grafik und Ton bleiben schaltbar.

Weitere Ziele im Schnellstart sind Twitch, Facebook, Vimeo und eigene RTMP- oder RTMPS-Server. Für die Übertragung zwischen Standorten stehen unter anderem SRT und RIST zur Verfügung.

## Kann ich gleichzeitig horizontal und vertikal streamen?

Ja, wenn YouTube für den Kanal zwei passende Stream-Keys bereitstellt. Für den zweiten Stream den Hochformatmodus aktivieren und einen eigenen Key eintragen. Das Querformat bleibt erhalten. Der Hochformatausschnitt lässt sich von Hand setzen oder einer Bewegung im Bild nachführen. Bei mehreren Personen oder Kameraschwenks empfiehlt sich eine Probe, da die Automatik auf Bildänderungen reagiert.

| Hauptsignal | Zusätzliches Hochformat |
| --- | --- |
| HD | 720 × 1280 |
| UHD | 1080 × 1920 |

Beide Vorschauen in YouTube Studio kontrollieren. Für den zweiten Stream und den optionalen Backup-Sender zusätzliche Upload-Bandbreite einplanen. Der Backup-Sender nutzt denselben Rechner und Internetzugang.

## Geht 4K-Streaming mit einer 1080p-Kamera?

Ja. LZ Streamer kann Full HD mit Lanczos auf 3840 × 2160 Pixel hochskalieren. Die Detailauflösung bleibt durch die Kamera begrenzt. Im YouTube-Preset stehen 2160p mit 25, 30, 50, 59,94 und 60 Bildern pro Sekunde zur Wahl. Ob der Rechner die Bildrate hält, hängt von Encoder, Hardware und parallelen Ausgaben ab. Für UHD in YouTube Studio die normale Latenz wählen.

H.264, HEVC und AV1 stehen abhängig von Ausgabe und installierten Plugins zur Verfügung. AV1 im Schnellstart schließt unter anderem die gleichzeitige lokale Aufnahme aus. AV2 dient dem kurzen lokalen Probeexport. [Codec-Details](docs/av1-av2.md)

## Wie gering ist die Latenz?

Im lokalen Kurztest mit H.264 und Testbild lag die mittlere Bildrate bei 50,04 Bildern pro Sekunde in Full HD und 24,94 in UHD. Die interne Verzögerung bis zum Messpunkt am Encoder betrug im Median [8 ms bei 1080p50](docs/measurements/1080p50.csv) und [24 ms bei 2160p25](docs/measurements/2160p25.csv). Netzwerk, Streaming-Plattform und Zuschauergerät kommen hinzu.

Bei einem separaten [SRT-Test auf einem MacBook Pro M1 Pro](docs/vergleich-hardware-latenz.md) lagen Kodierung, lokale Übertragung und Dekodierung mit H.264 und 40 ms SRT-Puffer zusammen bei 113 bis 116 ms. Kamera und Bildschirm waren ausgenommen.

Für RTMP gibt es drei Profile. **Echtzeit** hält die Warteschlange für Gespräche kurz. **Ausgewogen** ist der Einstieg für Veranstaltungen. **Broadcast** bietet zusätzliche Reserve bei kurzen Upload-Schwankungen. [Puffergrenzen und Messverfahren](README.md#latency-and-youtube-setup)

## Welche Technik brauche ich?

- Ein Rechner mit passendem GStreamer und eine Quelle wie USB-Kamera, Datei oder IP-Signal. Für SDI oder HDMI über DeckLink oder UltraStudio sind passende Hardware und Blackmagic Desktop Video erforderlich.
- Für die Bedienung genügt ein Browser. Die Anwendung läuft weiter, wenn das Browserfenster geschlossen wird. Vor Netzwerkzugriff ein Administratorkonto einrichten und den Zugriff absichern.
- Beim Fernabhören lassen sich bis zu 16 Eingangskanäle einzeln kontrollieren. Für die eigentliche Ausgabe sind bis zu acht Tonspuren möglich. Ein Kopfhörer hilft, Rückkopplungen zu vermeiden.

Die [Builds für alle drei Systeme](https://github.com/larszu/lz-streamer/actions/runs/49279583144) sind durchgelaufen. Die Abnahme an realer SDI-Hardware, der 72-Stunden-Test und die [YouTube-Prüfungen](docs/youtube-live-verified.md) stehen noch aus. Eine YouTube-Zertifizierung liegt nicht vor. [Offene Punkte nach Funktion](docs/issues-0.7.md)

## Was kostet LZ Streamer?

LZ Streamer ist in der Betaphase. Kommerzielle Angebote sind noch nicht freigegeben. Wenn du dich für eine spätere Lizenz interessierst, beschreibe im Kontaktformular kurz deine Produktion, das Betriebssystem, die vorhandene Technik, die Zahl der Kanäle und den geplanten Einsatztermin. LZ Streamer ist proprietäre Software, siehe [LICENSE](LICENSE). Lizenzfragen: [lizenz@zumpelars.de](mailto:lizenz@zumpelars.de). Fremdbestandteile stehen in [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt), die jedem Paket beiliegt. Update-Weg, Absturzverhalten und Installer: [docs/verkaufsreife.md](docs/verkaufsreife.md).

**[Interesse bei Lars Zumpe Medienproduktion anmelden](https://streamer.zumpelars.de/#kontakt)** · [info@zumpelars.de](mailto:info@zumpelars.de) · [Weitere AV-Werkzeuge](https://zumpelars.de/av-suite/)

Technische Probleme kannst du mit Versionsnummer und bereinigtem Diagnosebericht [auf GitHub melden](https://github.com/larszu/lz-streamer/issues). Bitte keine Stream-Keys, Zugangsdaten oder vollständigen Upload-Adressen mitsenden.
