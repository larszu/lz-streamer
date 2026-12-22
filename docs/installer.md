# Was in den Installern steckt

Ziel: herunterladen, doppelklicken, läuft. Kein Terminal, kein Homebrew, keine Vorab-Installation.

| System | Datei | Inhalt | Prüfung |
| --- | --- | --- | --- |
| macOS Apple-Chip | `lz-streamer-<v>-macos-arm64.dmg` | App mit GStreamer 1.26 (offizielle Laufzeit von gstreamer.freedesktop.org) in `Contents/Frameworks/GStreamer`, Menüleisten-Starter | CI: `packaging/macos-check.sh` startet die App mit leerem PATH ohne Homebrew und ohne `DYLD_*`, prüft jede Bibliothek per `otool -L` (nur Bündel und System) und dass jedes Plugin aus dem Bündel lädt |
| Windows x64 | `lz-streamer-<v>-windows-x64-setup.exe` | Inno Setup, Installation ohne Adminrechte nach `%LOCALAPPDATA%\Programs\LZ Streamer`, Startmenü- und Desktop-Verknüpfung, Starter „LZ Streamer.exe“ mit Symbol im Infobereich (keine Konsole), GStreamer 1.26 MSVC in `bin`, `lib\gstreamer-1.0` | CI: `packaging/windows-bundle.ps1` prüft mit PATH ohne GStreamer, dann stille Installation, Start der Weboberfläche, Deinstallation |
| Ubuntu 24.04 | `lz-streamer-<v>-linux-amd64.deb` | Programm und zwei Rust-Plugins; GStreamer kommt über die Paketabhängigkeiten aus Ubuntu | CI: `dpkg -i` und `lz-streamer --version` |

## Lizenzen: was nicht mitkommt

Mitgeliefert werden nur LGPL- und freizügig lizenzierte Teile von GStreamer, jeweils als eigene dynamische Bibliotheken. Die Bündel-Skripte lesen die eingetragene Lizenz jedes Plugins aus (`gst-inspect-1.0`) und lassen alles mit „GPL“ weg: x264, x265, a52dec, dtsdec, dvdread, resindvd. Die Bibliotheken libx264, libx265, liba52, libdca, libdvdread, libdvdnav, libmpeg2 und fdk-aac werden ausdrücklich ausgeschlossen, und der Bau bricht ab, wenn eine verbleibende Bibliothek sie braucht. libav (FFmpeg in gst-libav) ist in der offiziellen Laufzeit LGPL 2.1; das prüft `gstreamer-macos.sh` an der Lizenzkennung in `libavcodec`.

Damit fehlt auf macOS und Windows der Software-Encoder x264. Stattdessen:

- **macOS:** VideoToolbox (Hardware, jeder Mac seit 2015).
- **Windows:** NVENC, AMF oder Quick Sync, wenn eine passende Grafikkarte da ist, sonst Media Foundation (`mfh264enc`, Teil von Windows).
- **Rückfallebene überall:** OpenH264 (BSD-Lizenz, in der offiziellen Laufzeit enthalten).

Halbbilder (interlaced) und H.264 mit 10 bit bzw. 4:2:2 kann nur x264. Diese Einstellungen stehen in den Installern für macOS und Windows deshalb nicht zur Verfügung; HEVC 10 bit über VideoToolbox bleibt.

**Linux:** Kein AppImage. Ein eigenständiges AppImage müsste GStreamer samt gst-libav aus Ubuntu mitbringen; Ubuntus libavcodec ist mit `--enable-gpl` gebaut, und ohne gst-libav fehlen Decoder für den SRT-Empfang. Das `.deb` lässt Ubuntu GStreamer liefern. `gstreamer1.0-plugins-ugly` (x264) steht nur unter „Recommends“: apt installiert es standardmäßig mit, verteilt wird es von Ubuntu, nicht von uns. Ohne es nimmt LZ Streamer VA-API, NVENC oder OpenH264, soweit vorhanden.

ffmpeg wird nicht mitgeliefert: LZ Streamer ruft es nur in Tests und im Entwicklerbefehl `caption-measure` auf.

Die Lizenztexte der offiziellen GStreamer-Laufzeit und ihrer Abhängigkeiten stehen in `THIRD_PARTY_NOTICES.txt`. Die Quellen der verwendeten GStreamer-Fassung: https://gstreamer.freedesktop.org/src/ (Fassung siehe `GST_VERSION` in `packaging/gstreamer-macos.sh` und `release-windows.yml`). Die Laufzeit-Pakete werden mit fester SHA-256 von gstreamer.freedesktop.org geladen und im CI zwischengespeichert; der Server behält je Reihe nur die neueste Fassung, beim Wechsel Version und Prüfsummen in beiden Dateien anpassen. Die GPL-Pakete der offiziellen Laufzeit (`codecs-gpl`, `codecs-gpl-restricted`, `dvd`) werden gar nicht erst übernommen.

## Signierung

- **macOS:** Mit den Secrets `MAC_CERT_P12_BASE64`, `MAC_CERT_PASSWORD`, `MAC_APP_IDENTITY` („Developer ID Application: …“), `APPLE_API_KEY_P8_BASE64`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` signiert `packaging/mac-signing.sh` jede Bibliothek mit Hardened Runtime und lässt App und DMG notarisieren. Fehlt eines, wird ad hoc signiert und trotzdem gebaut.
- **Windows:** Mit den `AZURE_*`-Secrets (Azure Artifact Signing) werden Programme und Setup signiert, sonst bleibt alles unsigniert.

Die veröffentlichte Mac-App ist signiert und notarisiert. Das Windows-Setup ist noch unsigniert, SmartScreen fragt einmal nach („Weitere Informationen“ → „Trotzdem ausführen“). Selbst gebaute Mac-Pakete ohne Zertifikat öffnest du beim ersten Mal mit Rechtsklick → Öffnen.

## Kein Intel-Mac

ONNX Runtime (über `ort-sys`, für Rauschunterdrückung und Untertitel) liefert keine vorgebauten Bibliotheken für `x86_64-apple-darwin`; der Bau bricht dort ab. Ein Intel-DMG bräuchte ONNX Runtime aus dem Quelltext oder einen Bau ohne diese Funktionen.
