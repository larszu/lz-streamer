# LZ Streamer · Bedienungsanleitung

[English](handbook.en.md) · [Projekt-README](../../README.de.md)

LZ Streamer nimmt ein Videosignal entgegen, kodiert es auf diesem Rechner und sendet es per SRT, RTMP(S), RIST, UDP/RTP, HLS oder DASH weiter. Als Empfänger dekodiert er ein SRT- oder RIST-Signal. Bedient wird er im Browser. LZ Streamer ist in der Betaphase.

## Systemanforderungen

| | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Betriebssystem | macOS 13 oder neuer | Windows 10 oder 11, 64 Bit | Ubuntu 24.04 |
| Prozessor | Apple Silicon oder Intel | x64 | x86_64 (amd64) |
| GStreamer | in der App enthalten | im Setup enthalten | über die Abhängigkeiten des .deb-Pakets (ab 1.24) |
| Geprüft | Bau und Tests auf macOS 15 (GitHub Actions), Messungen auf MacBook Pro M1 Pro | Bau und Programmstart auf Windows Server (GitHub Actions); auf Windows 10/11 nicht geprüft | Bau, Tests und Paketinstallation auf Ubuntu 24.04 (GitHub Actions) |

- **Arbeitsspeicher**: Eine Mindestangabe ist nicht gemessen. Vor einer Produktion den lokalen Test mit dem geplanten Format laufen lassen.
- **Grafikkarte**: optional. LZ Streamer nutzt Hardware-Encoder, wenn GStreamer sie anbietet: VideoToolbox (Apple), NVENC (NVIDIA), Quick Sync oder VA-API (Intel), AMF (AMD). Ohne sie kodiert OpenH264 (macOS, Windows) bzw. x264 (Linux) auf dem Prozessor. UHD in Echtzeit hängt vom Encoder ab.
- **Videoeingang**: DeckLink oder UltraStudio mit Blackmagic Desktop Video für SDI/HDMI, USB-Kameras (UVC) bis 1080p60, Dateien, Testbild oder Netzwerkquellen. Physische SDI-Abnahme steht aus.
- **Browser**: ein aktueller Desktop-Browser. Die Bilder in dieser Anleitung stammen aus Chromium; andere Browser sind nicht systematisch geprüft.
- **Netzwerk**: Die Oberfläche läuft auf Port 4200 (nur dieser Rechner), OSC auf UDP 4211. Für Livestreams Upload-Bandbreite für Bild, Ton und gegebenenfalls einen zweiten Stream einplanen.
- **Windows auf Arm**: kein Paket.

## Installieren und starten

| System | Paket | Start |
| --- | --- | --- |
| macOS | `lz-streamer-<version>-macos-arm64.dmg` (Apple-Chip) bzw. `…-macos-x64.dmg` (Intel): „LZ Streamer“ auf „Programme“ ziehen | „LZ Streamer“ in Programme öffnen. In der Menüleiste erscheint „LZ Streamer“ mit „Oberfläche öffnen“ und „Streamer beenden“. |
| Windows | `lz-streamer-<version>-windows-x64-setup.exe`, ohne Administratorrechte | „LZ Streamer“ im Startmenü oder auf dem Desktop. Im Infobereich der Taskleiste erscheint ein Symbol mit „Oberfläche öffnen“ und „Streamer beenden“. |
| Linux | Doppelklick auf `lz-streamer-<version>-linux-amd64.deb` oder `sudo apt install ./…deb` | „LZ Streamer“ im Anwendungsmenü; „Streamer beenden“ im Kontextmenü des Symbols. |

Die Pakete stehen unter [Releases](https://github.com/larszu/lz-streamer/releases). Der Mac-Installer ist nicht notarisiert. Die Oberfläche öffnet sich im Standardbrowser unter [http://127.0.0.1:4200](http://127.0.0.1:4200). Der Dienst läuft weiter, wenn das Browserfenster geschlossen wird.

## Die Oberfläche

Oben stehen drei Umschalter:

- **Betrieb / Verwaltung**: Betrieb zeigt Bild, Status und Ausgabe. Verwaltung enthält Profile, Zeitplan, Aufnahmen, Uploads, Alarme, Messwerte, Standbilder, HTTPS und Benutzer.
- **Schnellstart / Erweitert**: Der Schnellstart führt in drei Schritten (Bild, Ziel, Encoder) zum Stream. Erweitert zeigt alle Einstellungen.
- **Senden / Empfangen / Empfangsstelle** (in Erweitert): die Rolle dieses Rechners.

Rechts daneben stehen die Sprache (DE/EN) und die Darstellung (wie System, hell, dunkel).

### Schnellstart

![Schnellstart mit Testbild, Preset „Lokaler Test“ und Schaltfläche „Test starten“](bilder/schnellstart.png)

1. Unter **Bildquelle** Eingang, Anschluss und Gerät wählen. „Automatisch“ nimmt eine erkannte DeckLink-Karte, sonst das Testbild mit Prüfton. Die Vorschau zeigt das Eingangsbild, bevor etwas gesendet wird.
2. Unter **Preset** zuerst „Lokaler Test · ohne Upload“ wählen und **Test starten**. Der Test prüft Bild, Ton und Encoder auf diesem Rechner und sendet nichts ins Internet.
3. Für den Livestream das Ziel wählen, z. B. YouTube. Die Serveradresse mit der Endung `/live2` stehen lassen und den Stream-Key in das eigene Feld einfügen. Drei Punkte im Feld zeigen einen gespeicherten Key.
4. Bildqualität, Codec und **Lokale Latenz** wählen. Für die erste Probe H.264, AAC und 1080p.
5. Starten und Bild und Ton auf der Plattform prüfen, bei YouTube in YouTube Studio.

### Laufender Betrieb

![Betrieb mit Live-Vorschau, Signalanzeige, Kennzahlen und SRT-Ausgabe](../screenshots/betrieb.png)

Über dem Bild stehen Sendestatus und Signal. Darunter zeigen Kacheln Bilder pro Sekunde, Format, Bitrate, Laufzeit (RTT), verlorene Pakete und Neustarts. **Ereignisse** listet Warnungen und Neustarts. Fällt der Eingang aus, sendet der Kanal ein Standbild mit Stille weiter und schaltet zurück, sobald das Signal wiederkommt.

### Erweitert: Ausgabe

![Erweitert mit Bildquelle, Ausgabe über SRT und „Weitere Kanäle“](bilder/erweitert-ausgabe.png)

**Ausgabe** legt Ziel und Format fest: SRT als Sender („An Ziel senden“), als Listener („Auf Gegenstelle warten“) oder im Rendezvous-Modus, Port, Format, Bitrate und Codec (H.264, H.265, AV1 über RTMP). **Mehr Einstellungen** öffnet Tonspuren, weitere Ausgänge, HLS, gesicherte Übertragung, parallele Aufnahme, Transportstrom, Ancillary-Daten, Untertitel, eingebrannte Grafik, Beschnitt, das Verhalten bei Signalverlust und zusätzliches RTMP. **Weitere Kanäle** legt zusätzliche Encoder an; jeder Kanal läuft als eigener Prozess.

Änderungen an einer laufenden Ausgabe können den Kanal neu starten. Während einer YouTube-Übertragung sind kritische Einstellungen gesperrt.

### Empfangen

![Empfangen mit Quelle SRT direkt, Encoder-Adresse und Ausgabe im Fenster](bilder/empfangen.png)

In der Rolle **Empfangen** verbindet sich LZ Streamer mit einem Encoder („Mit Encoder verbinden“) oder wartet auf ihn. Quelle ist SRT direkt, eine Empfangsstelle (gepuffert) oder RIST über mehrere Wege. Ausgabe ist ein Fenster auf diesem Rechner, eine DeckLink-Karte oder keine (nur empfangen und messen). Encoder und Empfänger brauchen denselben Port und, falls gesetzt, dieselbe SRT-FEC-Einstellung.

Die Rolle **Empfangsstelle** nimmt gesicherte Übertragungen an, puffert sie, spielt sie verzögert ab und verteilt sie an Ziele und den Web-Player unter `/player`. Details: [Gesicherte Übertragung](../gesicherte-uebertragung.md).

### Verwaltung

![Verwaltung mit Profilen, Zeitplan, Statistik, Alarmen und Alarmen per Mail](bilder/verwaltung.png)

- **Profile** speichern und laden Einstellungen; Vorlagen sind enthalten.
- **Zeitplan** startet und stoppt zu festen Terminen, einmalig oder wöchentlich.
- **Aufnahmen** listet Mitschnitte zum Herunterladen; **Upload** schickt fertige Segmente an S3, SFTP oder WebDAV.
- **Alarme** und **Alarme per Mail** melden Überschreitungen der Schwellen, z. B. Signalverlust, fehlende Gegenstelle, niedrige Bitrate, Paketverluste, Neustarts, Last, freien Speicherplatz, Lautheit und Stille.
- **Messwerte** stellt Prometheus (`/metrics`) und InfluxDB bereit.
- **HTTPS** und **Benutzer**: Solange kein Benutzer angelegt ist, ist die Oberfläche ohne Anmeldung offen. Vor Zugriff aus dem Netz einen Administrator anlegen.
- Unter **Benutzer** führt „Lizenzen von Drittanbietern“ zur Liste der mitgelieferten Fremdbestandteile.

## Englische Oberfläche

![Quick start in English](bilder/quick-start-en.png)

Die Auswahl **DE/EN** schaltet den Schnellstart auf Englisch. Einzelne erweiterte Einstellungen und Meldungen bleiben deutsch.

## Wenn etwas nicht läuft

| Anzeige | Bedeutung und Abhilfe |
| --- | --- |
| „Keine Verbindung – Der lz-streamer-Dienst antwortet nicht“ | Der Dienst läuft nicht mehr. Auf dem Mac über die Menüleiste neu öffnen, sonst das Programm neu starten. |
| Mac: „Eine Bibliothek in der App fehlt“ | LZ Streamer erneut aus dem DMG nach „Programme“ ziehen. |
| Mac: „Port 4200 ist belegt“ | Eine andere Kopie läuft. Über die Menüleiste „Streamer beenden“ und neu öffnen. |
| Mac: „Der Dienst wurde beendet (Code …)“ | Für die Diagnose `lz-streamer serve` im Terminal starten. |
| Ereignis „Neustart Nr. … in … s“ | Ein Kanalprozess ist ausgefallen und startet mit wachsender Pause (bis 10 s) neu. Andere Kanäle laufen weiter. |

Für eine Fehlermeldung unter [Issues](https://github.com/larszu/lz-streamer/issues) Version, GStreamer-Version, Betriebssystem, Quelle, Ausgabeformat und den bereinigten Diagnosebericht (`/api/diagnose.json`) angeben. Stream-Keys und Zugangsdaten nicht mitsenden.

## Updates

LZ Streamer sucht nicht selbst nach Updates. Neue Versionen stehen unter [Releases](https://github.com/larszu/lz-streamer/releases) mit SHA-256-Prüfsummen. Vor dem Update laufende Streams und Aufnahmen beenden und die Konfiguration mit der Datei `.lz-master-key` sichern.

## Lizenz und Edition

LZ Streamer ist proprietäre Software von Lars Zumpe Medienproduktion, siehe [LICENSE](../../LICENSE). Die Beta enthält alle Funktionen ohne Lizenzprüfung. Eine Aufteilung in Free und Pro ist geplant. Fremdbestandteile und ihre Lizenzen stehen in [THIRD_PARTY_NOTICES.txt](../../THIRD_PARTY_NOTICES.txt); die Datei liegt jedem Paket bei.
