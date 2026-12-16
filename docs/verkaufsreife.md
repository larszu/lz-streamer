# Verkaufsreife

Stand der Punkte, die vor dem Verkauf geklärt sein müssen. Bedienung und Systemanforderungen stehen im [Handbuch](handbuch/README.md).

## Drittlizenzen

`THIRD_PARTY_NOTICES.txt` im Repo-Wurzelordner listet alle Rust-Crates, die für macOS (arm64), Windows (x64) und Linux (x64) ins Programm eingehen, mit Lizenz und Lizenztext, dazu die Fremdteile außerhalb von Cargo. Erzeugt wird sie mit

```bash
python3 scripts/drittlizenzen/erzeugen.py            # neu schreiben
python3 scripts/drittlizenzen/erzeugen.py --pruefen  # Abweichung = Exit 1 (läuft im Desktop-Workflow)
```

Das Skript bricht ab, wenn eine Crate eine Lizenz außerhalb seiner Freigabeliste trägt (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, MPL-2.0 u. a.). GPL oder AGPL steht nicht darin.

| Ausgeliefert | Lizenz | Weg |
| --- | --- | --- |
| Rust-Crates (gut 300) | MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, CDLA-Permissive-2.0, MPL-2.0 (option-ext) u. a. | statisch im Programm |
| ONNX Runtime 1.31 (über `ort`, vorgebaut von pyke) | MIT, mit eigener ThirdPartyNotices | statisch im Programm |
| DirectML.dll | Microsoft-Lizenz, weiterverteilbar | nur Windows, neben `lz-streamer.exe` |
| AVM 1.0.0 (`avmenc`, `avmdec`) | BSD-3-Clause-Clear + AOM-Patentlizenz | eigene Programme, Texte als `AVM-*.txt` |
| gst-plugins-rs `fallbackswitch`, `rsaudiofx` | MPL-2.0, unverändert | nur Linux-Paket, eigene Dateien |
| hls.js, qr.js, Public Sans | Apache-2.0, MIT, OFL-1.1 | in der Weboberfläche eingebettet |

**GStreamer liefert LZ Streamer nicht mit.** Der Nutzer installiert es selbst (Homebrew, MSVC-Installer, Ubuntu-Pakete). Das Programm linkt die GStreamer-Bibliotheken (LGPL-2.1+) dynamisch und lädt Plugins zur Laufzeit über ihren Namen. `x264enc`/`x265enc` (GPL-2.0+, gst-plugins-ugly/-bad) und gst-libav/FFmpeg (LGPL oder GPL je nach Bau) gehören zur GStreamer-Installation des Nutzers; LZ Streamer nutzt `x264enc` als Software-Encoder, wenn kein Hardware-Encoder da ist. Das Linux-Paket hängt von `gstreamer1.0-plugins-ugly` ab und zieht x264 damit über apt nach. Ob diese Paketabhängigkeit für den Verkauf bleiben soll, ist offen.

Mitgeliefert wird die Datei so:

| Paket | Ort |
| --- | --- |
| macOS (.pkg, .zip) | `LZ Streamer.app/Contents/Resources/THIRD_PARTY_NOTICES.txt` und `LICENSE` |
| Windows (Setup, .zip) | Programmordner, `THIRD_PARTY_NOTICES.txt` und `LICENSE.txt` |
| Linux (.deb) | `/usr/share/doc/lz-streamer/` |
| Weboberfläche | `/third-party-notices.txt`, verlinkt unter Verwaltung → Benutzer |

## Update-Kanal

LZ Streamer prüft nicht selbst auf Updates. Neue Versionen erscheinen als GitHub-Release (Desktop-Workflow, ausgelöst durch einen `v*`-Tag oder eine Änderung an `packaging/release-version`) mit macOS-PKG, Windows-Setup, Linux-DEB und `SHA256SUMS`. Der Nutzer lädt und installiert sie von Hand.

Signierung: macOS mit Developer ID und Notarisierung, Windows mit Azure Artifact Signing, sobald die Secrets im Repo gesetzt sind; ohne Secrets ad hoc signiert (macOS) bzw. unsigniert (Windows). Der Stand der Secrets steht in lz-lizenz `docs/signierung.md`.

## Absturzverhalten

| Fall | Verhalten |
| --- | --- |
| Kanalprozess stürzt ab oder hängt | Der Aufpasser (`src/supervisor.rs`) startet ihn mit wachsender Pause (1 s bis 10 s) neu und meldet „Neustart Nr. …“ unter Ereignissen. Andere Kanäle laufen weiter. |
| Eingang fällt aus | Standbild mit Stille nach 500 ms, Rückschaltung bei Signal. |
| Audio-Plugin stürzt ab | Plugin läuft in einem eigenen Helferprozess; es wird überbrückt, bis der Helfer neu gestartet ist. |
| Hauptdienst beendet sich (macOS) | Der Starter (`packaging/Launcher.swift`) zeigt einen Dialog mit Grund: GStreamer fehlt, Port belegt oder Exit-Code. |
| Hauptdienst beendet sich (Windows, Linux) | Die Meldung steht im Konsolenfenster bzw. Terminal; ein eigener Dialog fehlt. |
| Dienst antwortet der Oberfläche nicht | Die Oberfläche zeigt „Keine Verbindung – Der lz-streamer-Dienst antwortet nicht“ statt einer leeren Seite und fragt jede Sekunde neu. |

Die Oberfläche ist reines HTML/JavaScript ohne Framework; ein Fehler in einem Bedienelement lässt die übrigen Teile stehen. Ein weißes Fenster wie bei einem abgestürzten Electron-Renderer gibt es nicht.

## Installer und Lizenzfenster

Keiner der Installer zeigt ein Lizenzfenster:

- Windows (Inno Setup, `packaging/windows.iss`): `InfoBeforeFile` zeigt `WINDOWS-LIESMICH.txt`, `LicenseFile` ist nicht gesetzt.
- macOS: `pkgbuild` erzeugt ein Komponentenpaket ohne Lizenzseite.
- Linux: `.deb` ohne Lizenzabfrage.

Der EULA-Entwurf ist deshalb nicht eingebunden. Ein Lizenzfenster bräuchte `LicenseFile` in Inno Setup bzw. `productbuild` mit Distribution-Datei auf dem Mac.

## Free/Pro

Die Lizenzprüfung nach lz-lizenz ist nicht eingebaut; die Beta enthält alle Funktionen. Aufteilung laut `katalog/produkte.json` in lz-lizenz: Free = SRT-Encoder, SRT-Decoder, ein Kanal, HLS; Pro = Mehrkanal, RIST, FEC, Empfangsstelle, DASH, SCTE-35, Untertitel, Upload-Ziele, Plugins, Metrics. Umsetzung als Issue „Free/Pro-Lizenzprüfung nach lz-lizenz einbauen“.
