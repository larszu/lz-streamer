# LZ Streamer · User guide

[Deutsch](README.md) · [Project README](../../README.md)

LZ Streamer takes a video signal, encodes it on this computer and sends it via SRT, RTMP(S), RIST, UDP/RTP, HLS or DASH. As a receiver it decodes an SRT or RIST signal. You operate it in a browser. LZ Streamer is in beta.

## System requirements

| | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Operating system | macOS 13 or later | Windows 10 or 11, 64-bit | Ubuntu 24.04 |
| Processor | Apple silicon or Intel | x64 | x86_64 (amd64) |
| GStreamer | included in the app | included in the setup | installed through the .deb dependencies (1.24 or later) |
| Tested | build and tests on macOS 15 (GitHub Actions), measurements on a MacBook Pro M1 Pro | build and program start on Windows Server (GitHub Actions); not tested on Windows 10/11 | build, tests and package installation on Ubuntu 24.04 (GitHub Actions) |

- **Memory**: no minimum has been measured. Run the local test with the planned format before a production.
- **Graphics**: optional. LZ Streamer uses hardware encoders offered by GStreamer: VideoToolbox (Apple), NVENC (NVIDIA), Quick Sync or VA-API (Intel), AMF (AMD). Without them, OpenH264 (macOS, Windows) or x264 (Linux) encodes on the CPU. Real-time UHD depends on the encoder.
- **Video input**: DeckLink or UltraStudio with Blackmagic Desktop Video for SDI/HDMI, USB cameras (UVC) up to 1080p60, files, test pattern or network sources. Physical SDI validation is outstanding.
- **Browser**: a current desktop browser. The pictures in this guide come from Chromium; other browsers are not systematically tested.
- **Network**: the interface runs on port 4200 (this computer only), OSC on UDP 4211. For live streams, plan upload bandwidth for video, audio and an optional second stream.
- **Windows on Arm**: no package.

## Install and start

| System | Package | Start |
| --- | --- | --- |
| macOS | `lz-streamer-<version>-macos-arm64.dmg` (Apple silicon) or `…-macos-x64.dmg` (Intel), drag to Applications | Open “LZ Streamer” in Applications. The menu bar shows “LZ Streamer” with “Oberfläche öffnen” (open interface) and “Streamer beenden” (quit). |
| Windows | `lz-streamer-<version>-windows-x64-setup.exe`, no administrator rights needed | “LZ Streamer” in the Start menu or on the desktop. A notification-area icon offers “Oberfläche öffnen” (open interface) and “Streamer beenden” (quit). |
| Linux | double-click `lz-streamer-<version>-linux-amd64.deb` or `sudo apt install ./…deb` | “LZ Streamer” in the application menu; “Streamer beenden” in the icon’s context menu. |

Packages are on the [releases page](https://github.com/larszu/lz-streamer/releases). The Mac installer is not notarized. The interface opens in the default browser at [http://127.0.0.1:4200](http://127.0.0.1:4200). The service keeps running when you close the browser window.

## The interface

Three switches sit at the top:

- **Studio / Management**: Studio shows picture, status and output. Management holds profiles, schedule, recordings, uploads, alarms, metrics, standby images, HTTPS and users.
- **Quick start / Advanced**: quick start leads to a stream in three steps (video, destination, encoder). Advanced shows every setting.
- **Send / Receive / Relay** (in Advanced): the role of this computer.

Language (DE/EN) and appearance (system, light, dark) sit next to them. Some advanced controls and messages remain in German.

### Quick start

![Quick start with test pattern, “Local test” preset and “Start test” button](bilder/quick-start-en.png)

1. Under **Video source**, choose input, connector and device. “Automatic” uses a detected DeckLink card, otherwise the test pattern with tone. The preview shows the input before anything is sent.
2. Choose the preset “Local test · no upload” first and press **Start test**. The test checks picture, sound and encoder on this computer and sends nothing to the internet.
3. For a live stream choose the destination, e.g. YouTube. Keep the server URL ending in `/live2` and paste the stream key into its own field. Three dots in the field indicate a saved key.
4. Choose video quality, codec and **Local latency**. For a first test use H.264, AAC and 1080p.
5. Start and check picture and sound on the platform, for YouTube in YouTube Studio.

### Running

![Studio view with live preview, signal, key figures and SRT output](../screenshots/betrieb.png)

Status and signal sit above the picture. Tiles below show frames per second, format, bitrate, round-trip time, lost packets and restarts. **Ereignisse** (events) lists warnings and restarts. If the input fails, the channel keeps sending a standby picture with silence and switches back when the signal returns.

### Advanced, receiving and management

The advanced view, the receiver and the management pages are shown in the [German guide](README.md#erweitert-ausgabe) with pictures. In short:

- **Output** sets SRT caller, listener or rendezvous, port, format, bitrate and codec (H.264, H.265, AV1 over RTMP). **More settings** opens audio tracks, further outputs, HLS, resilient delivery, recording, transport stream, ancillary data, captions, burnt-in graphics, cropping, signal-loss behaviour and additional RTMP. **Weitere Kanäle** adds encoder channels, each in its own process.
- **Receive** connects to an encoder or waits for it (SRT direct, buffered relay or RIST over several paths) and outputs to a window, a DeckLink card or nowhere (receive and measure only).
- **Relay** accepts resilient transfers, buffers them, plays them out with a delay and distributes them to destinations and the web player at `/player`.
- **Management**: profiles, schedule, recordings, uploads to S3/SFTP/WebDAV, alarms with thresholds and e-mail, Prometheus `/metrics` and InfluxDB, HTTPS and users. The interface is open without login until the first user exists; create an administrator before allowing network access. “Lizenzen von Drittanbietern” under **Benutzer** opens the third-party notices.

## Troubleshooting

| Message | Meaning and fix |
| --- | --- |
| “Keine Verbindung – Der lz-streamer-Dienst antwortet nicht” | The service has stopped. On the Mac, reopen it from the menu bar, otherwise restart the program. |
| Mac: “Eine Bibliothek in der App fehlt” | Drag LZ Streamer from the DMG to Applications again. |
| Mac: “Port 4200 ist belegt” | Another copy is running. Quit it from the menu bar and reopen. |
| Mac: “Der Dienst wurde beendet (Code …)” | Run `lz-streamer serve` in a terminal for diagnostics. |
| Event “Neustart Nr. … in … s” | A channel process failed and restarts with increasing delay (up to 10 s). Other channels keep running. |

For a bug report on [GitHub issues](https://github.com/larszu/lz-streamer/issues), include version, GStreamer version, operating system, source, output format and the redacted diagnostic report (`/api/diagnose.json`). Keep stream keys and credentials private.

## Updates

LZ Streamer does not check for updates itself. New versions are on the [releases page](https://github.com/larszu/lz-streamer/releases) with SHA-256 checksums. Before updating, stop streams and recordings and back up the configuration together with `.lz-master-key`.

## Licence and edition

LZ Streamer is proprietary software by Lars Zumpe Medienproduktion, see [LICENSE](../../LICENSE). The beta contains all features without a licence check. A Free/Pro split is planned. Third-party components and their licences are listed in [THIRD_PARTY_NOTICES.txt](../../THIRD_PARTY_NOTICES.txt), which ships with every package.
