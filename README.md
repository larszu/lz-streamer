# lz-streamer

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/betrieb-dark.png">
  <img src="docs/screenshots/betrieb.png" alt="lz-streamer: Seite Betrieb mit laufendem Kanal (Testbild, Hardware-Encoder, SRT-Listener)" width="100%">
</picture>

A single-channel SRT video encoder/decoder in Rust + GStreamer with a one-screen web UI. Hardware encoders first (VideoToolbox, NVENC, VA-API/QSV), x264/x265 as fallback, standby picture on signal loss without dropping the output, and a supervisor that restarts the channel process. Decoder role uses the same binary.*

Eigener Video-Encoder und -Decoder: **Eingang → Encoder → SRT** (dazu optional RTMP), bedient über eine Weboberfläche auf einem Bildschirm. Dieselbe Software empfängt auch: **SRT → Decoder → DeckLink-Ausgang oder Fenster**.

## Was es kann (Version 0.1)

- **Ein Kanal**, Rolle umschaltbar: *Senden* (Encoder) oder *Empfangen* (Decoder).
- **Eingänge:** DeckLink/UltraStudio (SDI/HDMI, Format wird erkannt, Halbbilder werden aufgelöst), USB-Video (UVC, z. B. AJA U-TAP; höchstens 1080p60, Ton über den Standard-Toneingang, kein VANC), Videodatei oder Testbild mit 1-kHz-Ton. Dazu **Netz-Eingänge:** MPEG-TS über SRT (Caller, Listener, Rendezvous; Passwort, Stream-ID), UDP und RTP (auch Multicast) sowie RTMP von einem Server abholen. Eine eingefügte Adresse (`srt://…`, `udp://@239.1.2.3:1234`, `rtp://…`, `rtmp://…`) wird zerlegt und stellt die Eingangsart. „Neu kodieren“ dekodiert und läuft durch die ganze Kette (Standbild, Tonmatrix, Untertitel); fällt die Quelle aus, kommt das Standbild, kehrt sie zurück, verbindet der Eingang selbst neu. „Durchreichen“ gibt den Transportstrom ohne Neukodierung auf alle TS-Ausgänge (Gateway), ohne Standbild und ohne RTMP-Ausgang. „Automatisch“ nimmt das erste gefundene DeckLink-Gerät, sonst das Testbild – und sagt das in der Oberfläche.
- **Encoder:** Hardware zuerst – Mac `vtenc_h264_hw`/`vtenc_h265_hw`, Linux NVENC, VA-API, Quick Sync –, sonst x264/x265. Lässt sich ein Hardware-Encoder laden, aber nicht öffnen, nimmt der Kanal von selbst den nächsten. Voreinstellung latenzarm: keine B-Frames, kein Lookahead, GOP 1 s, CBR, SPS/PPS vor jedem Keyframe.
- **Formate:** 720p30 bis 2160p60, H.264 oder H.265 sowie AV1 für RTMP. Ein HD-Eingang wird für UHD-Ausgänge mehrthreadig mit Lanczos (Hüllkurve 3) hochskaliert (am M1 Pro 1080p50 → 2160p50 in Echtzeit).
- **SRT** als Caller („An Ziel senden“) oder Listener („Auf Gegenstelle warten“), Latenz, Passwort (AES), Stream-ID. Eine eingefügte Adresse `srt://host:port?mode=…` wird zerlegt.
- **RTMP** zusätzlich (H.264 oder HEVC + AAC) in einer eigenen Teil-Pipeline: Bricht RTMP ab, versucht es nach 5 s erneut, SRT läuft unberührt weiter.
- **Robust wie das Vorbild:**
  - Ein Signalwächter (`fallbackswitch`) schaltet nach 500 ms ohne Bild auf ein Standbild um (Balken, Schwarz oder Bilddatei, mit Text), Ton auf Stille. Der Ausgang reißt nicht ab, und kommt das Signal zurück, schaltet er zurück.
  - Der Kanal läuft als eigener Prozess. Ein Aufpasser startet ihn neu, wenn er abstürzt, sich 6 s nicht meldet oder 8 s keine Daten mehr ausgibt. Die Pause zwischen den Versuchen wächst von 1 s bis höchstens 10 s.
  - Endet der Aufpasser, beendet sich auch der Kanal. Es bleiben keine verwaisten Prozesse zurück.
- **Live-Status:** Vorschaubild, Signal und Eingangsformat, Bitrate, SRT-RTT, Verluste und Wiederholungen, Encoder (Hardware/Software), Bilder/s, Laufzeit, Neustarts, Ereignisliste. Mit „Signalverlust testen“ lässt sich das Standbild ohne Kabelziehen ausprobieren.
- **Ton wie im Broadcast:** Matrix vom Eingang (2/8/16 eingebettete SDI-Kanäle) auf bis zu 8 Tonspuren je Ausgang, Mono/Stereo/Downmix, Pegel, Stumm, Sprachkennung (ISO 639) im TS. Der Decoder wählt die Spur nach Sprache oder Nummer.
- **Grafiken (OGraf):** Neben den Untertiteln (Ebene 1) nimmt Ebene 2 beliebige OGraf-Grafiken des Renderers auf, etwa Bauchbinde (`lz-lower-third`), Titel oder Liedtexte (`lz-lyrics`). Bedienung in der Karte „Grafik“, über `POST /api/graphics` oder per OSC an `127.0.0.1:4211` (andere Adresse mit `serve --osc 0.0.0.0:4211`, etwa für Companion auf einem anderen Rechner):
  - `/lzs/gfx/show s:grafik [s:JSON]` lädt und blendet ein
  - `/lzs/gfx/next` und `/lzs/gfx/prev` schalten weiter und zurück
  - `/lzs/gfx/update s:JSON` ändert den Inhalt
  - `/lzs/gfx/stop` blendet aus, `/lzs/gfx/clear` entlädt
  - `/lzs/gfx/custom s:id [s:JSON]` löst eine eigene Aktion der Grafik aus

  In Companion geht das mit dem Modul „Generic OSC“. Verbindet sich der Renderer neu, zeigt er die laufende Grafik wieder.
- **Klare Sprache:** Eine zusätzliche Tonspur, in der DeepFilterNet3 Musik, Geräusch und Hall um einen einstellbaren Wert absenkt (Vorgabe −9 dB). Bei erkanntem Gesang wird nicht abgesenkt. Die Spur ist 30 ms verzögert und bleibt über die Zeitstempel lippensynchron; die Hauptspur bleibt unverändert. Messung: [docs/klare-sprache.md](docs/klare-sprache.md).
- **Plugins je Tonspur, VST3, CLAP und am Mac Audio Units** (z. B. LZ Defeedback, Airwindows Consolidated als CLAP, Apples AU-Effekte): Das Plugin läuft in einem eigenen Hilfsprozess. Stürzt es ab oder antwortet es nicht innerhalb einer halben Blockdauer, geht der Ton unbearbeitet weiter, ohne Lücke und ohne Neustart des Kanals; der Hilfsprozess startet von selbst neu. Die Anzeige je Spur zeigt „aktiv“ oder „Bypass“. Gefunden werden die Plugins in den üblichen VST3- und CLAP-Ordnern und über die AU-Registrierung des Mac. CLAP läuft über `clack-host`; feste Parameterwerte stehen in der Kennung hinter dem Pfad, z. B. `…/Airwindows Consolidated.clap;Output Level=0`. Jedes wird beim ersten Mal in einem eigenen Prozess geprüft. Wer dabei abstürzt oder hängt, kommt auf eine Sperrliste. Das Ergebnis bleibt zwischengespeichert, „Plugins neu suchen“ prüft erneut.
- **Gesicherte Übertragung wie bei Resi:** Der Encoder schickt kurze Segmente mit Prüfsumme an eine Empfangsstelle (dasselbe Programm in der Rolle „Empfangsstelle“) und puffert sie, bis sie quittiert sind. Die Empfangsstelle spielt mit fester Verzögerung (Vorgabe 90 s) an YouTube, Facebook, Twitch, Vimeo, RTMP, SRT oder UDP aus und zeigt die Sendung im Web-Player `/player` mit Mediathek, Kapiteln und Zuschauerzahlen. Standort-Decoder holen dort ab und laufen bei gleicher Verzögerung bildgleich. Gekoppelt wird mit einem Code statt mit Stream-Schlüsseln. Fällt das Netz kürzer aus als die Verzögerung, merkt niemand etwas. Details: [docs/gesicherte-uebertragung.md](docs/gesicherte-uebertragung.md).
- **Halbbilder:** Eingänge mit Halbbildern werden aufgelöst (yadif, greedyh, linear oder weave für PsF), mit Halbbildrate (50i → 50p). Die Reihenfolge kommt aus der Quelle oder wird erzwungen (oberes/unteres zuerst), auch fälschlich progressiv gemeldete Quellen lassen sich auflösen. Ausgegeben werden wahlweise Halbbilder mit oberem (1080i, 576i) oder unterem Halbbild zuerst (480i, DV), kodiert mit x264. Der Decoder löst für das Fenster auf, an DeckLink gehen die Halbbilder unverändert.
- **DVB-Untertitel im TS** (EN 300 743) zusätzlich zu CEA-608: derselbe Text als Bild gesetzt (`dvbsubenc`), eigene PID 0x60 (zweite Sprache 0x61) mit Sprachkennung im Subtitling-Descriptor, für IPTV- und Multicast-Empfänger. Läuft auf SRT/UDP/RTP mit, nicht über RTMP. Mit DVB-Untertiteln trägt das Bild fest PID 0x41 und die PCR.
- **YouTube-Untertitel per HTTP POST** zusätzlich, falls YouTube die 608-Untertitel im Strom nicht zeigt: Live-Text und Spracherkennung gehen an die Ingest-URL aus dem YouTube-Studio, je Zeile ein POST mit fortlaufender `seq` und UTC-Zeitstempel, sonst alle 20 s ein Herzschlag. Die URL wird in der Oberfläche nicht angezeigt. YouTube zeigt die Zeilen nur mit 30 oder 60 s Stream-Verzögerung.
- **Timecode und AFD als ST 2038:** Timecode (vom DeckLink-Eingang oder aus der Systemzeit) und AFD gehen je Bild als SMPTE-ST-2038-Pakete auf PID 0x62 in den TS. Encoder und Decoder zeigen Timecode und AFD in der Kopfzeile.
- **SCTE-35-Werbemarken:** Mit eingeschalteter SCTE-35-PID (0x1F6) setzt `POST /api/scte35` einen Cue, etwa `{"kind":"out","duration_s":30,"preroll_ms":4000}` oder `{"kind":"in"}`. Der Splice-Punkt liegt nach dem Vorlauf (Vorgabe 4 s); mpegtsmux schreibt die passende PTS, der Encoder legt genau dort ein IDR-Bild.
- **10 bit, 4:2:2 und HDR:** Farbformat 4:2:0 8 bit (Vorgabe), 4:2:0 10 bit oder 4:2:2 10 bit; Kennlinie SDR, PQ (HDR10) oder HLG mit BT.2020. H.265 kodiert VideoToolbox (4:2:2 10 bit über AYUV64) oder x265, H.264 mit 10 bit nur x264 – der wird dann automatisch gewählt. Die Kennlinie wird im Strom gekennzeichnet, nicht umgerechnet. DeckLink liefert dafür 10-bit-YUV.
- **Mehrere Kanäle in einer Instanz:** Neben dem Hauptkanal laufen weitere Kanäle (Encoder oder Decoder, `channels` in der Konfiguration), jeder als eigener Prozess unter eigenem Aufpasser. Stürzt einer ab, startet nur er neu. Karte „Weitere Kanäle“ und API: `GET /api/channels`, `POST /api/channels/<n>/start|stop`, `GET /api/channels/<n>/preview.jpg` (`n` ab 0).
- **Eigener TS-Multiplexer** (`lztsmux`, Vorgabe): schreibt jedes Bild sofort statt auf den Ton zu warten, PCR aus der Pipeline-Uhr, Puffer PCR → PTS selbst gelernt (`ts.delay_ms` legt ihn fest). Spart gegenüber `mpegtsmux` 60–75 ms bei SRT 40 ms. SCTE-35, ST 2038 und DVB-Untertitel kann nur `mpegtsmux`; damit wird er automatisch genommen, `ts.muxer` wählt fest. Geprüft nach TR 101 290 Prio 1/2 und mit TSDuck ([Messung](docs/vergleich-hardware-latenz.md#51-gemessen-aufgeschlüsselt-m)).
- **Broadcast-TS:** Auf Wunsch konstante TS-Rate mit Nullpaketen (`ts.cbr_kbps`). Der eigene Mux taktet dann Paket für Paket, PCR exakt aus der Sendeposition, Tonpakete nach dem T-STD-Transportpuffer; mit `mpegtsmux` sendet `ts.pace` im Takt der PCR. Ist die Rate knapper als Bild + Ton + 15 %, erscheint ein Hinweis.
- **Mehrere Ausgänge** aus demselben Strom: weitere SRT-Ziele (auch Rendezvous), TS über UDP/RTP (auch Multicast), RIST, dazu RTMP.
- **Redundanz und FEC:** Ein RIST-Ausgang sendet jedes Paket über mehrere Wege (zwei Netze, zwei Leitungen); der Decoder mit Quelle „RIST“ führt sie zusammen. Fällt ein Weg aus, läuft das Bild ohne Lücke weiter. SRT kann zusätzlich FEC (libsrt-Paketfilter, z. B. `fec,cols:10,rows:5`, auf beiden Seiten gleich). SRT-Gruppen (Socket Groups) gibt es nicht: das libsrt dieser Installation ist ohne Bonding gebaut.
- **Aufnahme parallel** zum Stream: TS oder fragmentiertes MP4, Segmente, alle Tonspuren. Mit Untertiteln liegen neben jedem Segment `.srt` und `.vtt`, deren Zeiten aus dem gesendeten 608-Strom stammen. Eine zweite Untertitelsprache liegt auf CC3. Mit Spracherkennung übersetzt Whisper ins Englische, bei Live-Text kommt sie aus einem eigenen Eingabefeld. Der Decoder wählt CC1 oder CC3 ([Messung](docs/untertitel-messung.md)). Aufnahmen-Liste mit Download; älteste löschen, wenn die Platte voll wird.
- **Upload fertiger Segmente** zu WebDAV, S3 oder SFTP, samt `.srt`/`.vtt`: Bandbreite in kbit/s begrenzbar (Token-Bucket für alle Uploads zusammen), Warteschlange auf Platte, nach einem Abbruch neuer Versuch mit wachsender Pause (5 s bis 10 min). WebDAV und S3 laden dann vollständig neu, SFTP setzt per `reput` fort. Auf Wunsch wird lokal gelöscht, sobald alle Ziele die Datei haben. S3 signiert selbst (SigV4, Nutzlast unsigniert) und nimmt höchstens 5 GB je Datei. Passwörter und Secret Keys liegen nur in `upload.json` (Rechte 0600) und kommen nie über API, Oberfläche, Diagnose oder Export zurück.
- **Verwaltung:**
  - Profile (mitgelieferte und eigene)
  - Zeitplan: wöchentlich oder einmalig, mit Profilwahl
  - Alarme mit Schwellen, per Mail (SMTP) mit Entwarnung und Testmail
  - Messwerte für Prometheus (`/metrics`) und Influx (Push)
  - Standbilder hochladen
  - Statistik über 24 h, Bericht als CSV
  - Systemlast mit GPU (Mac über ioreg, NVIDIA über nvidia-smi), Alarme für Bildrate und Formatwechsel am Eingang
  - Diagnose-Paket und Kanal-Export/-Import als Datei
  - Benutzer mit Rollen (Verwalten/Bedienen/Ansehen)
  - HTTPS mit selbst signiertem oder eigenem Zertifikat (PEM), TLS 1.2/1.3
  - Beschnitt
- **Schalter live:** Untertitel, Klare Sprache, Lautheitsregelung samt Profil, Plugin-Umgehung und Grafik lassen sich während der Sendung umschalten, ohne dass der Kanal neu startet. Das geht in der Karte „Schalter“, über `/api/control` oder per OSC.
- **Companion:** Das private Modul [companion-module-lz-streamer](https://github.com/larszu/companion-module-lz-streamer) schaltet alle Schalter, schickt Live-Untertitel und Grafikbefehle, startet und stoppt den Kanal, erzwingt Keyframes und setzt SCTE-35-Marken, wahlweise über REST oder OSC. Rückmeldungen und Variablen liest es aus `/api/state`. Mit Companion 5.1.3 ist jede Aktion einmal über beide Wege geschaltet und in `/api/state` geprüft.
- **Keine Pflichtfelder:** Ein leerer Start ergibt einen SRT-Listener auf Port 9000 mit Testbild. Fehlt etwas, erscheint ein Hinweis, gesperrt wird nichts.

## HLS und ABR-Leiter

- HLS als MPEG-TS (Vorgabe) oder CMAF unter `/hls/index.m3u8`, alle Tonspuren als wählbare Sprachen, Untertitel als CEA-608 (CC1/CC3) und als WebVTT-Rendition je Sprache.
- DASH bei CMAF unter `/hls/index.mpd`: dieselben Segmente, Bildstufen als Representations eines AdaptationSets, je Tonspur ein AdaptationSet mit Sprachkennung.
- ABR-Leiter: weitere Bildstufen mit eigenem Encoder (Vorschlag 1080p → 720p/480p, 2160p → 1080p/720p, frei wählbar). Die Keyframes aller Stufen liegen auf denselben Bildern, Segmente sind darum umschaltbar.
- Hochladen per HTTP PUT an ein Ziel (Segmente vor der Playlist, mit Wiederholung, wahlweise Löschen per DELETE).
- Nach einem Kanal-Neustart läuft die Playlist mit `#EXT-X-DISCONTINUITY` weiter, laufende Player bleiben dran.
- Testwiedergabe unter `/hls-test` mit Stufen-, Ton- und Untertitelwahl; Prüfung in Chrome: `node scripts/hls/wiedergabe-pruefen.mjs http://127.0.0.1:<Port>/hls-test --neustart`.
- Last und Grenzen: [docs/abr-leiter.md](docs/abr-leiter.md).

## Gemessen (MacBook Pro M1 Pro, 05.11.2026)

`lz-streamer latenz` misst ohne Kamera. Encoder und Decoder laufen im selben Prozess, über SRT auf 127.0.0.1. Das Testbild springt von Schwarz auf Weiß, und die Zeit läuft, bis der Decoder-Ausgang hell wird. Nicht enthalten sind Kamera, Capture, Netz und Bildschirm.

| Weg | SRT-Latenz | Median (7 Runden) |
|---|---|---|
| H.264 VideoToolbox → avdec_h264, eigener Mux (18.11.) | 120 ms | 194–197 ms |
| H.264 VideoToolbox → avdec_h264, eigener Mux (18.11.) | 40 ms | 113–116 ms |
| H.265 VideoToolbox → avdec_h265 | 120 ms | 220 ms |
| H.265 VideoToolbox → vtdec_hw (Voreinstellung für H.265) | 120 ms | 549 ms |

`latenz` schlüsselt zusätzlich nach Stationen auf (Quelle, Encode, Parser+Mux, SRT+Demux+Decode, Ausgabe), zählt zu spät gezeigte Bilder und misst beim Zeigen. Mit SRT 40 ms, Demux 0 und Reserve 20 sind es mit dem eigenen Mux 113–116 ms, mit `mpegtsmux` 176–193 ms (`--mux mpegtsmux`). Weitere Dokumente:

| Thema | Dokument |
|---|---|
| Vergleich mit Lynx, AJA, Haivision und Matrox, Hardware-Empfehlung, Latenz-Rechenmodell | [docs/vergleich-hardware-latenz.md](docs/vergleich-hardware-latenz.md) |
| Funktionsparität mit dem Vorbild | [docs/funktionsparitaet-kb.md](docs/funktionsparitaet-kb.md) |
| Messung des Hochskalierens (Zeit, Last, VMAF/PSNR) | [docs/skalierung.md](docs/skalierung.md) |
| Hardware-Skalierer und Plattformen | [docs/recherche-hardware-scaler.md](docs/recherche-hardware-scaler.md) |

Unterwegs gefunden und behoben:

- `srtsrc` meldet die SRT-Latenz als Pipeline-Latenz, obwohl die Pakete erst nach Ablauf dieses Puffers ankommen. Die Latenz kam dadurch am Ausgang doppelt dazu. Ausgeglichen wird das mit `ts-offset` und einer festen Pipeline-Latenz: 456 statt 227 ms.
- `vtdec_hw` hält Bilder zurück. Bei H.264 bringt das rund +100 ms, bei H.265 rund +330 ms. Für H.264 dekodiert deshalb libav im Slice-Threading.
- H.265 in UHD schafft libav am Mac nicht in Echtzeit (8–12 fps bei 2160p25). Für H.265 bleibt darum die Hardware die Voreinstellung.
- Dynamisch angehängte Decoder-Senken brauchen `async=false`. Sonst blockiert die Ton-Senke im Preroll, und der Decoder steht still (Deadlock).

## Herunterladen

Fertige Pakete stehen unter [Releases](../../releases):
Die ausführbare Datei enthält die Weboberfläche. Ohne Argumente öffnet sich die GUI im Standardbrowser auf dem lokalen Rechner. Mit `serve` bleibt der Browser geschlossen. GStreamer muss auf dem Zielrechner installiert sein.

- **macOS (Apple Silicon)** – `lz-streamer-macos-arm64.zip` entpacken und „LZ Streamer.app“ öffnen. Ein erneuter Doppelklick öffnet die Oberfläche wieder. Über „LZ Streamer“ in der Menüleiste lässt sich der Dienst beenden. Ist eine andere Kopie aktiv, kann der Starter sie öffnen oder nach Bestätigung regulär beenden und zur neuen Version wechseln. Voraussetzung ist `brew install gstreamer`. Die App ist lokal signiert und nicht notarisiert.
- **Windows (x64)** – ZIP entpacken und `lz-streamer.exe` starten. Zuvor GStreamer MSVC 64 Bit mit „Complete“ installieren und den bin-Ordner in den PATH aufnehmen.
- **Linux (x86_64)** – `lz-streamer-linux-x86_64.tar.gz` entpacken und `./lz-streamer` starten. Für den Browserstart wird `xdg-open` benötigt. Die GStreamer-Pakete stehen unten.

Das Schließen des Browser-Tabs lässt den Dienst weiterlaufen. Im Terminal beendet Strg+C den Dienst. Die Installer im [Release](https://github.com/larszu/lz-streamer/releases/latest) sind PKG für macOS arm64, Setup-EXE für Windows x64 und DEB für Ubuntu 24.04 amd64. Für macOS und Windows muss GStreamer installiert sein. Unter Ubuntu installiert `sudo apt install ./lz-streamer-0.5.0-linux-amd64.deb` die Systemabhängigkeiten und zwei mitgelieferte GStreamer-Plugins.

Der Workflow „Desktop“ baut aus einem v-Tag oder der in `packaging/release-version` genannten Version. Eine Änderung dieser Datei auf main oder ein manueller Start auf main veröffentlicht einen neuen Release, sobald alle Installer erfolgreich gebaut wurden. Für einen neuen Release auch `packaging/RELEASE.md` aktualisieren. Lokal auf dem Mac mit `cargo build --locked --release && packaging/macos.sh` bauen. Der separate manuelle Workflow „Release Windows“ lädt das Windows-Paket für einen angegebenen Release-Tag hoch.

## Schnellstart

1. Die Bildquelle unter der Vorschau wählen. Die Vorschau läuft bereits vor der Sendung, ohne Tonaufnahme oder Stream-Ausgabe. Sie gibt die Quelle beim Sendestart und einige Sekunden nach dem letzten Abruf frei. „Automatisch“ nutzt DeckLink oder ein Testbild mit Prüfton. USB-Kameras separat auswählen.
2. Unter „Preset“ zwischen lokalem Test, YouTube, Twitch, Facebook, Vimeo und einem eigenen RTMP(S)-Ziel wählen. Ohne gespeichertes Ziel startet die Einrichtung mit „Lokaler Test“. Er prüft die Encoder und den FLV-Multiplexer ohne Upload. „Test stoppen“ gibt die Einstellungen wieder frei.
3. Für eine Sendung die Stream-URL prüfen, den Stream-Key separat einfügen, die Qualität wählen und „Stream starten“ drücken. Die Konfiguration wird lokal gespeichert. Das Preset verwendet standardmäßig H.264, AAC und zwei Sekunden Keyframe-Abstand. Es deaktiviert den Haupt-SRT-Ausgang und weitere Streaming-Ziele des Hauptkanals. Für SRT, zusätzliche Ziele, Grafiken und Tonmatrix „Erweitert“ öffnen.
4. Den Status beim Anbieter prüfen. „Sendet“ bezeichnet den RTMP-Datentransfer. Die Veröffentlichung kann noch einen Klick im Studio erfordern.

Die lokale Konfiguration und ein vollständiger Konfigurationsexport enthalten Schlüssel im Klartext. Die Oberfläche erhält beim Abruf der Einstellungen maskierte RTMP-Schlüssel.

## 4K, Upload und Empfang prüfen

- Für YouTube und den lokalen Test stehen 2160p25/30/50/60 bereit. HD wird automatisch mit Lanczos skaliert. Das erzeugt keine zusätzlichen Bilddetails. YouTube verwendet für 4K normale Latenz.
- Die Werte folgen den [YouTube-Empfehlungen](https://support.google.com/youtube/answer/2853702?hl=de). Für 25 und 50 fps nehmen wir die entsprechenden 30- und 60-fps-Werte. Bei UHD sind das 42 bzw. 50 Mbit/s für H.264 und 30 bzw. 35 Mbit/s für HEVC und AV1. Am besten zuerst eine lokale Probe mit Bewegung und Ton machen und die tatsächlich erreichte Bildrate prüfen.
- Optional den verfügbaren Upload eintragen. „Upload testen“ sendet auf Klick dreimal 4 MB synthetische Daten vom Browser an Cloudflare. Bei Fernbedienung den Upload des Senderechners manuell eintragen. Die Messung schätzt die Geschwindigkeit zu Cloudflare, der Weg zu YouTube kann abweichen. 25 % Reserve, AAC und ggf. der zweite Stream werden vor dem Start berücksichtigt. Bei zu wenig Bandbreite eine kleinere Auflösung wählen. Die Bitrate wird während der Sendung nicht automatisch verändert.
- „Key gespeichert“ bedeutet, dass der Server beim nächsten Start den vollständigen lokalen Schlüssel wieder einsetzt. „Ändern“ ersetzt ihn beim nächsten Start. Bei ausbleibendem Empfang den Key des gewählten Events in YouTube Studio prüfen. Die Anzeige nennt gesendete und vom RTMP-Server quittierte Bytes. Nicht jede Gegenstelle sendet Quittungen. Nach 15 Sekunden ohne ausgehende Daten wird die Verbindung neu aufgebaut. Nur die Vorschau in Studio bestätigt, dass YouTube das Bild verarbeitet.
- HEVC braucht GStreamers `eflvmux`. AV1 verwendet einen eigenen Enhanced-FLV-Ausgang für Main, SDR, 8 Bit ohne B-Frames. Im AV1-Schnellstart entfallen TS, eingebettete Untertitel und Aufnahme. Beide Codecs benötigen am Ziel Enhanced RTMP. Hardware je nach Gerät und installierten Plugins (Apple VideoToolbox für H.264/HEVC, NVIDIA NVENC, AMD AMF, Intel Quick Sync und VA-API), andernfalls Software. AV1-Software-Encoding kann bei UHD zu langsam sein.

## YouTube gleichzeitig in 16:9 und 9:16

1. Im [YouTube Live Control Room](https://support.google.com/youtube/answer/2474026) für Hochformat „Encoder“ wählen und einen zweiten eigenen Stream-Key zuweisen. Bei automatischem Zuschnitt durch YouTube genügt der horizontale Stream.
2. Im Schnellstart „YouTube Live“ wählen und den ersten Key einfügen. „Auch im Hochformat senden“ aktivieren und den zweiten Key einfügen.
3. „Bewegung automatisch folgen“ verschiebt den Ausschnitt horizontal, hält bei Ruhe und ignoriert großflächige Bildwechsel. Der Rahmen in der Vorschau zeigt vor dem Start die Mitte und während der Sendung die zuletzt gemeldete Position. Eine manuelle Mitte ist unter „Erweitert“ möglich. **Änderungen an den Encoder-Einstellungen starten den laufenden Kanal neu.**
4. Beide Vorschauen in Studio prüfen. Die zweite Pipeline beschneidet das Programm inklusive eingebrannter Grafiken auf 1080 × 1920 bei UHD, sonst 720 × 1280. Sie nutzt einen eigenen Bitratengrenzwert, denselben Encoder-Typ und die erste AAC-Spur, falls aktiv. Zusätzliche Encoder-Kapazität und Upload-Bandbreite einplanen. Beide RTMP-Verbindungen versuchen getrennt einen Neustart.

Das Tracking wertet Helligkeitsänderungen aus. Es erkennt keine Gesichter oder Personenidentitäten. Bei Kameraschwenks, animierten Grafiken oder mehreren bewegten Motiven kann der Ausschnitt wechseln. Für ein festes Rednerpult empfiehlt sich eine manuelle Mitte. Der zweite Ausgang gilt für den direkten Encoder, nicht für das Durchreichen oder die Empfangsstelle.

## Starten

```bash
# Abhängigkeiten (macOS)
brew install rust gstreamer          # enthält gst-plugins-base/good/bad/ugly, libav, rs (fallbackswitch), srt
# Linux (Debian/Ubuntu)
sudo apt install cargo libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libgstreamer-plugins-bad1.0-dev xdg-utils gstreamer1.0-plugins-{base,good,bad,ugly} \
  gstreamer1.0-libav gstreamer1.0-plugins-rs   # fallbackswitch steckt in gst-plugins-rs

cargo build --release
./target/release/lz-streamer info          # was ist da: Encoder, DeckLink, fehlende Bausteine
./target/release/lz-streamer               # Oberfläche auf http://127.0.0.1:4200
./target/release/lz-streamer serve --bind 0.0.0.0 --autostart   # im Netz erreichbar, Kanal sofort an
./target/release/lz-streamer serve --bind 0.0.0.0 --https       # über HTTPS (auch in der Verwaltung einstellbar)
./target/release/lz-streamer latenz [--h265] [--srt-latency 40] [--decoder avdec_h265] [--demux 0] [--reserve 20] [--mux lz|mpegtsmux] [--mux-verzug 90]
```

- **Port 4200.** 4181–4198 belegt die AV-Suite, 4199 belegt `lz-nvx-toolbox`.
- Die Konfiguration liegt unter `~/Library/Application Support/lz-streamer/config.json` (Linux: `~/.config/lz-streamer/`). Dort stehen auch SRT-Passwort und RTMP-Key im Klartext; sie gelangen nie ins Repo.
- Encoder und Decoder auf einem Rechner: zwei Instanzen mit `--port` und `--config` trennen.
- **HTTPS:** Beim ersten Start mit HTTPS entsteht ein selbst signiertes Zertifikat (CN = Rechnername, SANs = Rechnername, `localhost`, eigene IPv4-Adressen, 790 Tage gültig) unter `tls/` neben der Konfiguration. Fehlt später eine Adresse, wird es neu erzeugt. Ein eigenes Zertifikat (PEM mit Kette und Schlüssel) lässt sich in der Verwaltung einspielen und gilt sofort. HTTPS und Klartext teilen sich den Port: Klartext von außen bekommt eine Weiterleitung auf `https://`, Klartext von 127.0.0.1 wird weiter bedient (Grafik-Renderer, lokale Werkzeuge). Die Prüfung „nur lokal“ sieht die echte Gegenstelle.

**DeckLink/UltraStudio am Mac:** Blackmagic Desktop Video installieren und die Treibererweiterung freigeben (Systemeinstellungen → Anmeldeobjekte & Erweiterungen). Ohne angestecktes Gerät meldet `lz-streamer info` keine DeckLink-Geräte, und „Automatisch“ nimmt das Testbild. Nach dem Anstecken in der Oberfläche neu laden (`POST /api/devices/refresh`) oder den Dienst neu starten. Ein UltraStudio Recorder 3G nimmt höchstens 1080p (3G-SDI). Für 12G/2160p braucht es z. B. ein UltraStudio 4K Mini oder eine DeckLink-4K/8K-Karte; der Weg über `decklinkvideosrc mode=auto` bleibt derselbe.

## Tests

```bash
cargo test
```

- **51 Unit-Tests** prüfen Konfiguration, Zielzerlegung, Encoder-Auswahl und Voreinstellungen, Pipeline-Bau, SRT-Statistik und das Kindprozess-Protokoll.
- **4 API-Tests** (`tests/api.rs`): Anmeldung und Rollen, Profile, Standbilder, Zeitplan, Alarme, Aufnahmen, Bericht.
- **3 Überwachungstests** (`tests/alarm_mail.rs`): Ein lokaler Mini-SMTP-Server empfängt die Alarm-Mail bei nachgestelltem Signalverlust und die Entwarnung. Passwort und Token tauchen in keiner Antwort auf. `/metrics` prüft Anmeldung, HTTP-Basic und Freigabe.
- **2 HTTPS-Tests** (`tests/https.rs`): `/api/state` über TLS 1.3 und 1.2 (rustls-Client), Zertifikat für IP und Namen, eigenes Zertifikat gilt ohne Neustart, falscher Schlüssel wird abgelehnt, Renderer von einer Netzadresse abgelehnt, Klartext von außen umgeleitet.
- **5 Upload-Tests** (`tests/upload.rs`): WebDAV-Ersatz (axum) mit Basic-Auth, Abbruch mitten im PUT und Neuversuch, gemessene Drosselung (4000 kbit/s eingestellt, ≈ 4040 gemessen); Warteschlange übersteht Neustart; S3-PUT mit vom Ersatz nachgerechneter Signatur; SFTP gegen eigenen `sshd` (Drosselung, `reput`); 4 MB Upload neben laufendem SRT-Durchlauf ohne Verluste, danach folgt das beendete Segment automatisch. SigV4 zusätzlich gegen zwei Beispielvektoren aus der AWS-Dokumentation.
- **13 Integrationstests** laufen über echte SRT-Verbindungen auf 127.0.0.1:
  - Listener → Caller, Caller → Listener
  - H.265 sowie x264 in Software
  - HD-Testbild auf UHD hochskaliert, als H.265 übertragen
  - Signalverlust: Das Standbild übernimmt, der Decoder bekommt weiter Bilder
  - Latenzmessung
  - RTMP-Abbruch reißt SRT nicht mit; ffmpeg als RTMP-Gegenstelle sieht Bildgröße und Ton, mit Hardware-Encoder und x264, ebenso bei der Ausspielung der Empfangsstelle (braucht `ffmpeg`)
  - Kindprozess meldet Status und beendet sich ohne Elternprozess
  - Mehrere Kanäle (`tests/channels.rs`): zwei Encoder 1080p50 parallel in getrennten Prozessen, beide in Echtzeit; `kill -9` auf den zweiten – der Hauptkanal liefert weiter und wird nicht neu gestartet, der zweite kommt von selbst wieder
  - Broadcast-TS mit `mpegtsmux`: 3000 kbit/s CBR mit PCR-Takt, keine CC-Fehler, PAT/PMT ≤ 500 ms, PCR ≤ 40 ms, Nullpakete, Rate ±2 %
  - Eigener Mux: CBR 3000 kbit/s ohne Fehler nach TR 101 290 Prio 1/2 (PCR-Genauigkeit ±500 ns), ohne T-STD-Überlauf, TSDuck `continuity`/`pcrverify` sauber; variabel mit H.264 und H.265 ohne Fehler; Bild und Ton kommen am Decoder an
  - RIST über zwei Wege: je Weg 3 s getrennt, in jeder Sekunde kommen ≥ 20 Bilder an; beide getrennt → nichts (eigener UDP-Verlust-Proxy statt netem)
  - SRT-FEC: bei jedem 50. verlorenen Paket keine Wiederholungen mit FEC, ohne FEC über 20
  - 10 bit/4:2:2/HDR: ffprobe sieht yuv422p10le bzw. yuv420p10le mit smpte2084 bzw. arib-std-b67 und bt2020 (VideoToolbox, x265, x264)
  - SCTE-35: Cue per Befehl, im TS splice_insert mit Ereignisnummer und Splice-PTS auf 0x1F6, an dieser PTS ein IDR-Bild (TS selbst zerlegt, ohne TSDuck)
  - Timecode als ST 2038: der gestempelte Timecode kommt am Decoder an, ffprobe sieht den Datenstrom „VANC“ auf 0x62, PCR auf dem Bild
  - YouTube-Untertitel: zwei Live-Zeilen kommen bei einem HTTP-Ersatz als POST mit `seq=1`, `seq=2` und passendem UTC-Zeitstempel an
  - DVB-Untertitel aus einer Untertiteldatei: ffprobe sieht `dvb_subtitle` mit `deu` auf PID 0x60, Seiten und Löschseiten, PCR auf dem Bild
  - drei Tonspuren mit Sprache (de/en/fr) kommen am Decoder an, Sprachwahl greift
  - Aufnahme als TS und MP4 mit allen Spuren (Prüfung mit ffprobe)
  - zweiter SRT-Ausgang und UDP-Ausgang
  - Netz-Eingänge: SRT (H.265) neu kodiert auf H.264 mit Standbild bei Ausfall und Wiederverbinden, SRT durchgereicht ohne Encoder, UDP neu kodiert, RTP durchgereicht, RTMP von ffmpeg abgeholt

## Aufbau

```
lz-streamer serve ── axum (REST + Weboberfläche, eingebettet) ── Aufpasser
                                                                   │ startet/überwacht
                                                                   ▼
                                     lz-streamer channel  (ein Prozess je Kanal, JSON-Zeilen über stdin/stdout)
   Eingang ─► valve ─► fallbackswitch ◄─ Standbild           ┌► mpegtsmux ─► srtsink (Caller/Listener)
                         └► NV12 ─► tee ─► Encoder ─► Parser ┤
                                     └► Vorschau-JPEG        └► Abgriff ─► eigene RTMP-Pipeline (flvmux ─► rtmp2sink)
   Decoder: srtsrc ─► tsdemux ─► Parser ─► Decoder ─► DeckLink/Fenster/keine  (+ Ton, + Vorschau)
```

`src/pipeline.rs` baut die Pipelines als reine Funktionen (prüfbar ohne GStreamer), `src/channel.rs` betreibt sie, `src/supervisor.rs` ist der Aufpasser, `src/latency.rs` die Messung.

### API

| Weg | Zweck |
|---|---|
| `GET /api/state` | Konfiguration, Hinweise, Fähigkeiten, Geräte, Laufzeitstatus, Ereignisse |
| `GET/PUT /api/config` | Konfiguration lesen/schreiben; Teil-JSON genügt, der Rest bekommt Vorgaben. Bei laufendem Kanal folgt ein Neustart mit den neuen Werten |
| `POST /api/start` · `/api/stop` | Kanal ein/aus |
| `POST /api/signal {"lost":true}` | Signalverlust nachstellen |
| `POST /api/keyframe` | Keyframe erzwingen |
| `POST /api/devices/refresh` | DeckLink-Geräte neu suchen |
| `GET /api/preview.jpg` | Vorschaubild (2 fps) |
| `GET/POST /api/presets`, `POST /api/presets/{name}/load`, `DELETE …` | Profile |
| `GET/PUT /api/settings` | Zeitplan, Alarmschwellen, Aufnahmen automatisch löschen, Mail, Messwerte; Passwort und Token kommen leer zurück |
| `GET /api/alarms` · `/api/stats?minutes=` · `/api/system` · `/api/report.csv` | Alarme, Verlauf, Systemlast, Bericht |
| `POST /api/mail/test` | Testmail mit den gespeicherten Mail-Einstellungen |
| `GET /metrics` | Messwerte im Prometheus-Textformat (siehe unten) |
| `GET /api/diagnose.json` · `GET /api/config/export` | Diagnose-Paket (Passwörter geschwärzt) · Kanal als Datei (vollständig; einspielen mit `PUT /api/config`) |
| `GET/POST /api/standby`, `GET/DELETE /api/standby/{name}`, `POST …/use` | Standbilder |
| `GET /api/recordings`, `GET/DELETE /api/recordings/{name}`, `POST …/upload` | Aufnahmen; von Hand hochladen |
| `GET/PUT /api/uploads`, `POST /api/uploads/retry` · `/clear` | Upload-Ziele (ohne Geheimnisse; leeres Feld = unverändert, `clear_secret: true` löscht) · sofort neu versuchen · Warteschlange leeren. Status steht in `/api/state` unter `uploads` |
| `GET /api/plugins` · `POST /api/plugins/scan` | geprüfte Plugins und Sperrliste · neu prüfen |
| `GET/POST /api/control` | schaltbare Eigenschaften lesen bzw. live umstellen, ohne Neustart: `{"path":"captions.enabled","value":false}`; Pfade siehe `src/control.rs`, benannt für NMOS IS-12. Per OSC: `/lzs/set/<pfad mit />` mit Wert, z. B. `/lzs/set/audio/tracks/0/plugins/0/bypass T` |
| `GET/POST /api/graphics` | Zustand der Grafik-Ebenen; Befehl `{"action":"show","graphicId":"lz-lower-third","data":{…}}` (`load`, `show`, `play`, `next`, `prev`, `update`, `stop`, `clear`, `custom`) |
| `GET/POST /api/tls`, `POST /api/tls/self-signed` | Zertifikat ansehen (ohne Schlüssel) · eigenes einspielen `{"cert":"PEM","key":"PEM"}` · selbst signiertes neu erzeugen |
| `POST /api/login` · `/api/logout`, `GET /api/me`, `GET/POST /api/users`, `DELETE /api/users/{name}` | Anmeldung und Benutzer; ohne Benutzer bleibt die Oberfläche offen, der erste wird Administrator |

### Überwachung: Prometheus, Influx, Mail

- **`GET /metrics`** liefert alle Werte im Prometheus-Textformat, Präfix `lzs_`. Dazu gehören Bitrate, SRT-RTT, verlorene, wiederholte und verworfene Pakete, Lautheit und True Peak je Spur (Labels `track`, `name`, `language`), CPU, GPU, Speicher, freier Platz, Bilder/s (gemessen und eingestellt), Neustarts, Signal, Standbild und aktive Alarme. Ohne angelegte Benutzer ist der Weg offen. Mit Benutzern braucht er eine Sitzung oder HTTP-Basic mit Name und Passwort aus der Benutzerliste; ohne Anmeldung nur, wenn „`/metrics` ohne Anmeldung abrufbar“ eingeschaltet ist.

  ```yaml
  scrape_configs:
    - job_name: lz-streamer
      static_configs: [{ targets: ["streamer.local:4200"] }]
      basic_auth: { username: prometheus, password: "…" }
  ```

  Datenraten stehen in Byte/s (`lzs_bitrate_bytes_per_second`, `lzs_srt_bandwidth_bytes_per_second`), in Grafana also `* 8` für bit/s. Geprüft mit Prometheus 3 gegen einen laufenden Kanal ([Messung](docs/funktionsparitaet-kb.md#prometheus-64)).
- **Influx:** Mit einer Schreibadresse (z. B. `http://influx:8086/api/v2/write?org=technik&bucket=streamer`) schickt lz-streamer im eingestellten Takt Influx-Line-Protocol, Messung `lz_streamer`, Tag `host`. Das Token geht als `Authorization: Token …` mit. Ein Ausfall erscheint einmal im Ereignisprotokoll, die Rückkehr ebenso.
- **Alarme per Mail:** SMTP mit STARTTLS (587), TLS (465) oder unverschlüsselt im eigenen Netz. Zur Wahl stehen „nur Fehler“ und eine Entwarnung, wenn ein Alarm erledigt ist. Jeder Alarm kommt einmal bei Beginn; alle neuen Alarme eines Prüfdurchlaufs stehen in einer Mail. „Testmail senden“ prüft die Einstellungen sofort.
- **Zugangsdaten** für Mail und Influx stehen nur in `verwaltung.json` im Datenverzeichnis. `GET /api/settings`, das Diagnose-Paket und die Oberfläche geben Passwort und Token nie zurück. Ein leeres Feld beim Speichern lässt den gespeicherten Wert stehen.

## Bezug zum Vorbild

Vorbild ist ein Software-Encoder auf Server-Hardware aus dem Broadcast-Umfeld (Haivision KB). Übernommen ist nur das Betriebsmuster, nicht Code, Texte oder Gestaltung:

- ein Prozess je Kanal unter einem Aufpasser mit Neustart
- ein Standby-Eingang, der bei Signalverlust einspringt, ohne dass der Ausgang abreißt
- SRT als Hauptweg, Caller und Listener

Anders als dort:

- Hardware-Encoder der jeweiligen Plattform statt Intel-only
- alles auf einer Seite, ohne Pflichtfelder
- Encoder und Decoder in einer Software
- offen gegenüber jeder Standard-libsrt-Gegenstelle

## Was (noch) nicht geht – Fahrplan

Reihenfolge nach `haivision-kb-analyse/docs/nachbau-konzept.md` §5–§7:

1. **Broadcast-TS:** T-STD-Prüfung von Multiplex- und Elementarpuffer (MB/EB), Abnahme an einem echten IRD.
2. **A/V-Sync über Tage:** DeckLink-Uhr als Pipeline-Uhr, Ton-PTS aus dem Samplezähler, adaptives Resampling, 72-h-Dauertest.
3. **Ancillary:** CEA-608/708 aus VANC nach SEI, ST 2038, **SCTE-104 → SCTE-35** mit IDR am Splice-Punkt.
4. **Redundanz:** SRT Socket Groups (broadcast/backup) über zwei Netze, FEC/RIST, SMPTE 2022-7 – Voraussetzung für Ziele wie 120 ms interkontinental (§5.8).
5. **Mehrkanal**.
6. **4:2:2 10-bit** (NVENC Blackwell / VideoToolbox), HDR-Kennzeichnung (PQ/HLG).
7. **Decoder:**
   - Latenzarmer UHD-HEVC-Decode am Mac, denn `vtdec_hw` puffert, siehe Messung
   - Genlock und Referenz
   - Standbild bei SRT-Abriss
8. **Hochskalieren auf der GPU** statt auf der CPU (Metal/VideoToolbox), Seitenverhältnis- und Beschnittmodi.
9. **Anmeldung** für die Oberfläche und Anbindung an `lz-camera-bridge` (Geräteseite, NMOS).

## Offene Punkte

- **Echte Hardware ungeprüft:** Am UltraStudio Recorder 3G lief noch kein Test, das Gerät war beim Bau nicht angesteckt. Das betrifft den DeckLink-Ausgang des Decoders, NVENC und VA-API unter Linux.
- **Umschaltlücke:** Zwischen Signalverlust und Standbild liegen `standby.timeout_ms` ohne neue Bilder (Voreinstellung 500 ms).
- **H.265 mit `vtdec_hw`** hält rund 20 Bilder zurück (450 ms bei 50p, 826 ms bei 25p). Für H.265 bis 1080p ist `--decoder avdec_h265` die latenzarme Wahl (220 ms).
- Offene Paritätspunkte mit Begründung: [docs/funktionsparitaet-kb.md](docs/funktionsparitaet-kb.md).
- **Plugins mit eigener Latenz:** Beim Wechsel zwischen Bypass und Plugin verschiebt sich der Ton um die Plugin-Latenz. LZ Defeedback meldet 0 Samples und ist davon nicht betroffen. Geprüft sind LZ Defeedback (VST3), Airwindows Consolidated (CLAP, `scripts/plugin/clap-laden.sh`) und AUHipass (AU) am Mac.
- **UHD50 H.265** ist am M1 Pro Grenzlast: 4K-HEVC-Encode schafft dort ≈ 52 fps.
