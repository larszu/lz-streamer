# PROJECT_CONTEXT – lz-streamer

Stand 2026-12-16 · erzeugt aus Issues, PRs, Doku, git log, Memory (keine Chats) · Verifikationsstatus je Punkt: getestet / nur gebaut / unklar

## Zweck, Zielgruppe, Reife, Version
- Eigener SRT-Encoder/Decoder (Rust, axum, GStreamer) mit Weboberfläche auf Port 4200; Desktop-Software für macOS, Windows, Linux (README, Repo-Beschreibung, Memory: lz-streamer).
- Einsatz: Live-Events (16:9 plus 9:16-Ausschnitt zu YouTube), Remote-Produktion (SRT zu zweitem Rechner als Decoder), Gemeinden/Mehrstandort (Verzögerung, Cues, Live-Untertitel per QR) (README). Konzept nach Haivision-KB-Vorbild (Memory: lz-streamer, haivision-kb-mini).
- Repo öffentlich. Lizenz: im Repo-Metadatum nicht gesetzt, LICENSE-Datei fehlt im Wurzelverzeichnis (ls): unbelegt.
- Aktuelle Version: v0.7.0 vom 2026-12-14, Beta (README, gh release "Latest"). Pakete: macOS arm64 PKG, Windows x64 Setup-EXE, Ubuntu 24.04 DEB; macOS-App und Installer nicht notarisiert (README).
- Reife: Beta mit breitem Funktionsumfang, wesentliche Abnahmen (YouTube-Konto, SDI-Hardware, 72-Stunden-Test) offen (README "Deployment status").

## Entscheidungen (Datum, Quelle, wer)
- 2026-11 (Konzeptphase): Funktionsparität zur Haivision-KB, Issues je Baustein (KB-xx, A, U, P, F, I) (docs/funktionsparitaet-kb.md, geschlossene Issues #3 bis #42; Nutzer-Auftrag, KI-Umsetzung).
- 2026-11-15/18: Eigener TS-Mux lztsmux mit 113 bis 116 ms Latenz, mpegtsmux nur bei SCTE-35/ST 2038/DVB-Sub (PR #86, #76, #82; Memory: lz-streamer; KI).
- 2026-11-15: Mehrere Kanäle in einer Instanz (PR #77, #20); RIST-Redundanz und SRT-FEC (PR #75); 10 bit/4:2:2/HDR-Kennzeichnung (PR #74).
- 2026-11-18: Plugin-Host im eigenen Prozess (VST3, AU, CLAP über clack-host) (#8, #9, PR #89).
- 2026-11-24: GPU-Skalierer libplacebo nicht eingebaut, Zahlen tragen nicht (PR #91, #35; Memory).
- 2026-12-14: Version 0.7.0: Latenzprofile, YouTube-OAuth/Events/Health/Chat lesend, zweite Ingest-Verbindung, Kanalton im Browser, Untertitel-Ansicht in zwei Sprachen, German/English-Schnellstart (README "What's new").
- 2026-12-14: AV1 live nicht als Ziel; AV2 nur kurzer Offline-Export zur Codec-Bewertung (README FAQ, docs/av1-av2.md).
- 2026-12-14: Kein YouTube-Live-Verified-Status; Antrag ist vorbereitet, Einreichung wartet auf Freigabe des Projektinhabers (README, #123).
- 2026-12-16: Signierung per Secrets, sobald gesetzt (PR #127; KI-Umsetzung, Secrets Nutzeraufgabe).
- Release-Ablauf: Version in Cargo.toml, lokal Mac-Paket packen, annotierter Tag, `gh release create`, Windows per Workflow release-windows.yml (Memory: lz-streamer, Stand 18.11.; später durch packaging/release-version und desktop.yml ersetzt: unklar).

## Abgelehnt oder verworfen (mit Grund)
- libplacebo/GPU-Kantenadaptiv-Skalierer (#35): Kandidaten verfehlen die Qualitätsschwellen (docs/skalierung.md, docs/issues-0.7.md).
- Direkter SRT-Ingest zu YouTube (#106): kein öffentliches SRT-Ziel bestätigt; für YouTube RTMPS oder HLS-Upload (README, docs/issues-0.7.md).
- Native SRT-Gruppen für Redundanz: nicht verfügbar, stattdessen RIST/FEC (#33 laut docs/issues-0.7.md).
- AV2 live: nur Offline-Export (README).
- Geschlossene Issues mit Grund not planned/wontfix: keine gefunden.

## Bekannte Bugs und Grenzen
- #83 Live-Text über 32 Zeichen wird in CEA-608 und .srt abgeschnitten, mehrseitige Untertitel brauchen Abnahme (offen).
- Konfiguration wird beim Öffnen einer älteren Version auf verschlüsseltes Format migriert, ältere Versionen können sie nicht lesen; vorher sichern (README).
- GStreamer muss auf macOS (Homebrew) und Windows (MSVC, PATH) selbst installiert werden (README).
- UltraStudio Recorder 3G ist kein 12G/UHD-Gerät (README).
- Englische Oberfläche unvollständig: erweiterte Bedienelemente und Meldungen teils deutsch (README, #92).
- Echtzeit-Tests kippen unter Last, `s3_put_signed_against_stub` kippt im Verbund (Memory: lz-streamer).
- Segmente nie je Segment neu muxen; x264 ohne field-order kodiert still BFF (Memory).
- 1080p zu 1080i ohne Aliasing wartet auf FFmpeg-vtinterlace upstream (#99).

## Verifikationsstand je Kernfunktion
| Funktion | Stand | Beleg |
|---|---|---|
| Desktop-Builds und ausgewählte Tests | getestet (CI) | Lauf 49279583144 Desktop, success, 2026-12-14 |
| Eigener TS-Mux, TR 101 290, T-STD | getestet, Gegenprobe TSDuck/VLC | PR #86, #84 |
| Mehrkanal, HLS/ABR/DASH/WebVTT | getestet teilweise; DASH-Abnahme und Safari offen | PR #77, #80, #85; #23 |
| RIST-Redundanz, SRT-FEC | getestet lokal | PR #75, #33 |
| 10 bit, 4:2:2, HDR-Kennzeichnung | nur gebaut, Hardwareabnahme offen | PR #74, #34 |
| Metriken Prometheus/InfluxDB | getestet | PR #78, #29 |
| Plugins VST3/AU/CLAP | getestet (Mac) | PR #89, #8, #9 |
| Untertitel (Whisper), Einbrennen per OGraf, Übersetzung | getestet (Messungen) | #12, #15, PR #79, #90, docs/untertitel-messung.md |
| YouTube-OAuth, Events, Health, Chat | nur gebaut, kein echtes Konto geprüft | docs/youtube-live-verified.md, #101 bis #104 |
| YouTube Live Verified Abnahme | unklar, nicht begonnen | #122, #123 |
| Enhanced RTMP/HEVC, 2160p, HDR zu YouTube | nur lokal getestet | #114 bis #116 |
| AV1-Bitrate unter Last | getestet lokal | Commit 0e6f9eb |
| SDI/DeckLink-Hardware, UVC | unklar, Hardware nötig | #37, #36, #94 |
| 72-Stunden-Dauertest | nicht gelaufen | #108 |
| macOS-Notarisierung/Windows-Signatur | nur gebaut (Workflow), Zugangsdaten offen | PR #127, #112 |

## Abhängigkeiten zu anderen LZ-Repos
- companion-module-lz-streamer (privat): Companion-Steuerung (PR #88, #18; Memory).
- lz-camera-bridge: Steuerung (#18).
- lz-captions: Untertitel-Einbrennen/Abnahme (PR #79).
- lz-lizenz: Preisvorschlag Streamer Pro 149 EUR, Free = SRT 1 Kanal, HLS; noch nicht eingebunden (lz-lizenz docs/preise.md).
- Produktseite streamer.zumpelars.de (README; Repo website).
- lz-scopes: nur indirekt, kein Code-Bezug belegt.

## Offene Punkte (Issues)
- YouTube-Welle: #101 bis #105, #107, #109, #110, #113 bis #123 (Konto, Zertifizierung, Failover, Zugangsdaten-Tresore); P0 sind #102, #103, #117, #118, #122, #101.
- #92 English Language Support, #93 QR-Übersetzung, #94 SDI Out, #95 dav1d, #96 Mehrstandort, #97 Fernabhören, #98 SRT zu Multicast, #99 Interlace-Filter, #111 AV1, #112 macOS-Signierung, #124 HEVC 4:2:2 Latenz, #125 Media over QUIC, #126 Hochformat nach Motiv.
- Hardware/Altlast: #34 bis #37, #27, #28, #30, #31, #33, #59, #83, #19 (Anfrage extern).
- Stand der 52 offenen Issues am 2026-12-14: docs/issues-0.7.md. Ältere Memory-Liste (#37 #36 #10 #28 usw.) ist teils überholt.

## Widersprüche Doku/Code
- Cargo.toml: version = "0.3.0", README/Release/packaging/release-version: 0.7.0.
- Release "v3.0.2" (2026-12-13, Vergleich v0.3.1...v3.0.2, nur PR #100) neben v0.x-Zählung, vermutlich Fehl-Tag; Latest ist v0.7.0.
- Memory beschreibt Releases als manuellen Ablauf (v0.3.0), Repo hat jetzt desktop.yml und packaging/release-version.
- Memory führt #23, #83 als offen, in README/Memory-Liste teils nicht mehr aktuell (docs/issues-0.7.md ist die neuere Quelle).
