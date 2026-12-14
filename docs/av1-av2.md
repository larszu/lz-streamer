# AV1 live und AV2 als lokale Videoprobe

AV1 über [Enhanced RTMP](https://veovera.org/docs/enhanced/enhanced-rtmp-v2.pdf) verwendet Main, 8 Bit, 4:2:0 und SDR in Rec. 709. Bei 3840 × 2160 verlangt [YouTube](https://support.google.com/youtube/answer/2853702?hl=de) mindestens zwei Kachelspalten. Für UHD verwendet die Automatik deshalb nur Encoder, für die sich das einstellen lässt (VA-API oder libaom). AV1 kann in Software erheblich langsamer als Echtzeit sein. Vor dem Senden die Bildrate mit dem lokalen Test prüfen. Die Tests dekodieren Video und AAC und kontrollieren die Kachelung direkt im 4K-Bitstrom. Eine erfolgreiche Übertragung an einen lokalen Empfänger ersetzt die Vorschau des konkreten Events im YouTube Studio nicht.

[AV2 1.0](https://av2.aomedia.org/) wird über die [AVM-Referenzsoftware](https://github.com/AOMediaCodec/avm/tree/v1.0.0) unterstützt. Für YouTube gibt es derzeit keine dokumentierte AV2-Einspeisung. Bei gestopptem Hauptkanal unter **Verwaltung → Aufnahmen → AV2-Probe** eine fertige MP4- oder TS-Aufnahme wählen. Der Export erstellt eine Videodatei im IVF-Container ohne Ton. Er dekodiert sie vor dem Download erneut und prüft die Bildzahl. Es wird nichts an Dritte übertragen.

Über die Kommandozeile exportiert `lz-streamer av2 aufnahme.mp4 probe.ivf --width 640 --frames 16` zwei Sekunden bei acht Bildern pro Sekunde. Unterstützt sind 320, 640 und 1280 Pixel Breite und 1 bis 120 Bilder. Größere Proben können das Zeitlimit von fünf Minuten je AVM-Prozess erreichen. Die Ausgabedatei muss neu sein.

Für eigene Builds die AVM-Quellen mit Commit `966a7d7cd6fcf60360caf5dc413b2aeeb65e144d` unter `target/avm-src` auschecken und `python3 packaging/avm.py` ausführen. Das Skript benötigt CMake und einen C/C++-Compiler. Alternativ kann `LZS_AVM_DIR` auf einen absoluten, vertrauenswürdigen Ordner mit `avmenc` und `avmdec` zeigen. Die Installer enthalten beide Programme und ihre Lizenzhinweise.

## Messung am Entwicklungs-Mac

Kurzer Test der Release-Kompilierung mit GStreamer 1.28.8, libaom (av1enc), SMPTE-Testbild und lokaler FLV-Ausgabe ohne Netzwerk. Die Werte stammen aus jeweils etwa elf Sekunden nach dem Anlauf. Datenrate des AV1-Videopfads ohne Audio, CPU-Zeit des Kanalprozesses geteilt durch Laufzeit. 1,0 entspricht einem voll ausgelasteten Kern. Die Bildrate zählt am Encodereingang und ist kein Nachweis des Empfangs bei YouTube.

| Vorgabe | Bilder/s | Mbit/s Video | CPU-Kerne im Mittel |
|---|---:|---:|---:|
| 720p30 | 29,52 | 5,74 | 0,48 |
| 1080p30 | 30,00 | 9,97 | 0,77 |
| 2160p25 | 24,98 | 29,10 | 3,09 |
| 2160p50 | 34,56 | 22,91 | 4,60 |

2160p50 erreicht in dieser Konfiguration keine Echtzeit. Bei 2160p25 bleiben für ein zweites Format, dynamische Motive und andere Anwendungen weniger Reserven als bei 1080p30. Für Produktionen die tatsächliche Quelle längere Zeit testen.

Siehe auch die [Recherche zu Sten Björnebro und Live-Mediennetzen](sten-bjoernebro.md).
