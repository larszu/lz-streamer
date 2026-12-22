# LZ Streamer | Live streaming software, SRT encoder and decoder

[Product website](https://streamer.zumpelars.de/en/) · [Deutsch](README.de.md) · [Download](#installation) · [Quick start](#quick-start) · [YouTube setup](#live-streaming) · [Performance tests](#performance-and-validation) · [Contact](#project-and-support)

**LZ Streamer** is desktop software for macOS, Windows and Linux by [Lars Zumpe Medienproduktion](https://zumpelars.de/). Take a program feed from a camera, switcher or IP source, check it in your browser and send it to YouTube Live or a remote production site. The encoder runs on your computer.

- **Live events** · Send a 16:9 program and a separate 9:16 crop to YouTube. Set the crop yourself or let it follow motion.
- **Remote production** · Send a low-latency SRT feed to a second computer running LZ Streamer as a decoder. Monitor packet loss and retransmissions.
- **Churches and multi-site events** · Buffer the program for delayed playback, mark cues and share live captions with the audience by QR code.

[Register interest in LZ Streamer](https://streamer.zumpelars.de/en/#kontakt) · [Technical documentation](#documentation) · [Known limitations](docs/issues-0.7.md)

## Installation

**Version 0.8.3** · [Beta status](https://streamer.zumpelars.de/en/#product-status) · [All packages and release notes](https://github.com/larszu/lz-streamer/releases/tag/v0.8.3) · [SHA-256 checksums](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/SHA256SUMS)

Upgrading from 0.6.1 or earlier? Stop streams and recordings and [back up your settings](#security-and-operational-notes) first. Opening a legacy configuration migrates it to an encrypted format that older versions cannot read.

| Operating system | Package | Installation |
| --- | --- | --- |
| macOS (Apple silicon) | [Download DMG](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/lz-streamer-0.8.3-macos-arm64.dmg) | Drag “LZ Streamer” to Applications. |
| macOS (Intel) | [Download DMG](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/lz-streamer-0.8.3-macos-x64.dmg) | Drag “LZ Streamer” to Applications. |
| Windows 10/11 (x64) | [Download setup EXE](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/lz-streamer-0.8.3-windows-x64-setup.exe) | Double-click; no administrator rights needed. |
| Ubuntu 24.04 (amd64) | [Download DEB](https://github.com/larszu/lz-streamer/releases/download/v0.8.3/lz-streamer-0.8.3-linux-amd64.deb) | Double-click (App Center) or install with apt |

The macOS and Windows installers include GStreamer; nothing has to be installed first. Until the builds are notarized/signed, macOS asks once to confirm (right-click → Open, or System Settings → Privacy & Security → Open Anyway) and Windows SmartScreen asks once (More info → Run anyway). [What the installers contain](docs/installer.md).

For Ubuntu, use the actual filename of the downloaded package:

```bash
sudo apt install ./lz-streamer-0.8.3-linux-amd64.deb
```

The interface opens in the default browser. Streaming continues after you close the browser. The macOS menu bar or terminal Ctrl+C can stop the service. Step-by-step instructions with screenshots: [user guide](docs/handbuch/handbook.en.md).

### System requirements

| | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Operating system | macOS 13 or later | Windows 10 or 11, 64-bit (not tested on real hardware) | Ubuntu 24.04; other distributions not tested |
| Processor | Apple silicon or Intel | x64; no Arm package | x86_64 (amd64) |
| GStreamer | included (1.26) | included (1.26) | 1.24 or later via package dependencies |

Memory: no measured minimum. GPU: optional, used for VideoToolbox, NVENC, Quick Sync/VA-API or AMF; otherwise OpenH264 (macOS, Windows) or x264 (Linux) on the CPU. Capture: DeckLink/UltraStudio with Blackmagic Desktop Video, USB/UVC up to 1080p60, files or network sources. Browser: a current desktop browser (tested with Chromium). Run the local test with your format before a production.

### Quick start

1. Launch LZ Streamer and open [http://127.0.0.1:4200](http://127.0.0.1:4200) if the browser does not open automatically.
2. Select your source and check the input preview before starting the stream. Automatic source selection prefers detected DeckLink hardware, otherwise a test signal.
3. Choose the local test preset to validate capture, encoder, preview and frame rate without uploading video.
4. Choose a destination and quality. For YouTube, keep the preset server URL ending in `/live2` and paste the key in the separate field. Three dots in the key field indicate a saved key. For SRT, additional outputs, audio routing or broadcast settings, use the advanced controls.
5. Start the stream and confirm reception on the destination. Going live may require an additional action in the platform's studio.
6. Add additional channels from the channel controls if needed.

For a new DeckLink device, refresh the device list or restart the service. An UltraStudio Recorder 3G is not a 12G/UHD capture device; use suitable hardware for UHD.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/betrieb-dark.png">
  <img src="docs/screenshots/betrieb.png" alt="LZ Streamer web interface with live preview, encoder status and SRT channel" width="100%">
</picture>

## What can I stream?

| Production question | Answer for LZ Streamer 0.7.0 |
| --- | --- |
| Can I use a 1080p camera for a 4K stream? | Yes. Select 2160p to upscale with Lanczos. Test sustained frame rate and upload capacity first. Upscaling preserves the detail available in the source. |
| Can I go live without connecting a Google account to the app? | Yes. Choose the YouTube preset and enter the stream key. Account-based event management requires a separate OAuth setup. |
| Can I stream landscape and portrait at once? | Yes, with two eligible YouTube stream keys. [Check both previews](#simultaneous-horizontal-and-vertical-streaming) before going live. |
| Can I try the encoder without broadcasting? | Yes. Choose a test pattern or camera and select **Local test**. The local preset sends no video to a streaming platform. |
| Can I send SRT directly to YouTube? | Use SRT between production sites. For YouTube, use RTMPS or the dedicated HLS upload path. |
| Can I use AV2 live? | AV2 is a short offline export for codec evaluation. For a first live test use H.264 and AAC. |

## What's new in 0.7.0

- Choose a latency profile and watch queue time, dropped frames and reconnects for each sender.
- Configure a second YouTube ingest connection, or connect a Google account for scheduled events, stream health, read-only chat and session statistics.
- Monitor individual audio channels in a browser and open a two-language caption view on a second device.
- Switch the quick-start interface between German and English. Some advanced controls and messages remain in German.

**Deployment status** · The [desktop builds and selected tests](https://github.com/larszu/lz-streamer/actions/runs/49279583144) passed on GitHub Actions. Test your capture device, codecs and destination before production. YouTube account and ingest validation, physical SDI tests and the 72-hour endurance run remain open. LZ Streamer has no YouTube Live Verified or Preferred Partner designation.

## Overview

| Capability | What LZ Streamer offers |
| --- | --- |
| Multi-channel operation | Independent encoder and decoder processes with automatic supervision and recovery |
| Video inputs | SDI/HDMI via DeckLink or UltraStudio, USB/UVC, files, test signals and IP sources |
| Encoding | H.264, HEVC; AV1 for Enhanced RTMP |
| Video formats | HD to UHD/4K, up to 60 fps depending on encoder and hardware; 10-bit and HDR options |
| Transport | SRT, RIST, UDP/RTP, RTMP/RTMPS, HLS and DASH |
| Live streaming | YouTube, Twitch, Facebook, Vimeo and custom RTMP(S) destinations |
| Resilient delivery | Standby picture, automatic reconnect, process recovery and buffered contribution |
| Audio | Multi-track routing, loudness control, speech enhancement and isolated plugin hosting |
| Captions and graphics | Live transcription, translation, closed captions and OGraf graphics integration |
| Recording | Segmented TS or fragmented MP4; automated uploads |
| Management | Web UI, REST API, OSC, monitoring, alarms, profiles and scheduling |

## Architecture and workflows

LZ Streamer is not limited to one channel. One instance can run multiple encoder and decoder channels, each in its own supervised process. Each encoder can also distribute its stream to multiple outputs. The practical channel count is determined by available CPU, GPU, encoder sessions, capture devices, network bandwidth and disk throughput.

```text
SDI / HDMI / USB / File / IP
              |
              v
       Independent channel
  Input monitoring + standby source
              |
  Video processing + audio + graphics
              |
       Hardware / software encoder
              |
    +---------+----------+-----------+
    |         |          |           |
 SRT/RIST   UDP/RTP    RTMP(S)   HLS/DASH
    |                                |
 Remote decoder                 Web playback
 SDI / window                   and distribution

 Optional: local recording and segment upload
```

| Operating mode | Signal path |
| --- | --- |
| Encoder | Capture or network input → processing → encoding → one or more outputs |
| Decoder | Network input → decoding → DeckLink output or local preview window |
| Transcoder | Network input → decode → process → re-encode |
| Transport gateway | Supported incoming TS → TS outputs without re-encoding |
| Resilient contribution | Encoder → acknowledged, buffered segments → receiver → distribution |

The transport gateway bypasses video processing, standby substitution and RTMP output. In direct encoding mode, RTMP runs in a separate branch so that an RTMP connection failure does not interrupt an active SRT output.

## Video and broadcast transport

### Capture and processing

- DeckLink/UltraStudio SDI or HDMI capture with input format detection; install Blackmagic Desktop Video and enable its driver where required.
- USB/UVC capture up to 1080p60, using the default audio input; no SDI ancillary data via UVC.
- Files, test patterns with test tone, SRT, UDP, RTP (including multicast) and RTMP network input.
- Interlaced input processing with yadif, greedyh, linear or weave for PsF, automatic or manual field order, and optional interlaced output via x264.
- Lanczos scaling from HD to UHD, cropping and format conversion. Upscaling does not create additional source detail.
- H.264/H.265 encoding, with selectable 8-bit/10-bit and 4:2:0/4:2:2 configurations where supported. PQ (HDR10) and HLG/BT.2020 signaling is available; signaling is not automatic HDR conversion or tone mapping.

### Hardware acceleration

| Platform / hardware | Encoder options |
| --- | --- |
| Apple Silicon | VideoToolbox for H.264 and HEVC |
| NVIDIA | NVENC, depending on GPU, driver and GStreamer plugins |
| Intel | Quick Sync and VA-API, depending on platform |
| AMD | AMF where available |
| CPU fallback | x264/x265; AV1 options depend on available plugins |

The encoder detects available backends and can fall back if a hardware encoder fails to open. Use the local test before a live production to verify the actual frame rate and system load. AV1 uses Enhanced FLV/RTMP and currently excludes TS output, embedded captions and recording in the AV1 quick-start workflow.

### Transport and redundancy

| Protocol | Implementation |
| --- | --- |
| SRT | Caller/listener; rendezvous for supported routes, latency, stream ID, AES and optional packet-filter FEC |
| RIST | Redundant network paths and receiver-side packet merging |
| UDP / RTP | MPEG-TS transport, including multicast |
| RTMP / RTMPS | H.264/AAC; HEVC via `eflvmux`; AV1 via Enhanced RTMP on compatible destinations |
| HLS | MPEG-TS or CMAF, aligned adaptive bitrate renditions, multilingual audio and captions |
| DASH | CMAF-based manifests and representations |
| Buffered delivery | Acknowledged segments, receiver-side delayed playback and distribution |

The custom `lztsmux` MPEG-TS multiplexer is designed to minimize latency and supports constant-rate TS output, PCR pacing and null packets. Standard `mpegtsmux` is selected for features requiring its ancillary-data support.

Broadcast metadata includes SMPTE ST 2038 timecode/AFD, SCTE-35 cue insertion with aligned IDR frames and DVB subtitles. Full SRT socket-group bonding, SMPTE 2022-7 and further external IRD validation remain development items.

### Resilient operation

Each channel is supervised independently. A missing input can trigger a standby picture with silent audio (default timeout: 500 ms), while the output pipeline remains running. The original source is restored when it returns. A stalled or crashed channel process is restarted automatically with backoff.

The optional buffered contribution workflow sends checksummed segments to a receiver, retains them until acknowledged, and plays them out after a configurable delay (default: 90 seconds). It can bridge network interruptions within the available buffer and recovery capacity; it is not a guarantee against every outage.

The receiver can distribute to streaming platforms, SRT, UDP and an integrated web player at `/player`, including a media library, chapters and viewer counts. Remote site decoders can use a common playback delay. Operators can exchange site messages, mark cues and seek within the receiver buffer.

See [resilient delivery documentation](docs/gesicherte-uebertragung.md).

## AV1 live and offline AV2 export

AV1 uses 8-bit Main 4:2:0 SDR. For UHD, the streamer only selects encoders with explicit tile controls (libaom or VA-API). The test suite checks the tile count in the encoded 4K bitstream and decodes the AV1 and AAC tracks. Local RTMP tests do not certify YouTube interoperability. Validate stream health and playback for the intended event in Studio before going live.

Under **Verwaltung → Aufnahmen**, an administrator can export the first second of a finished recording as a silent 320 × 180 AV2 clip at 8 fps. The AVM reference decoder verifies the output before download. This is a local IVF export. YouTube has no documented AV2 live ingest. See [codec details and CLI options](docs/av1-av2.md) and [background on live media networks](docs/sten-bjoernebro.md).

## Live streaming

The quick-start interface provides presets for YouTube, Twitch, Facebook, Vimeo and custom RTMP(S) destinations, plus a local test mode. YouTube presets offer 2160p25/30/50/59.94/60, with recommended bitrate settings and a default two-second keyframe interval.

Upload bandwidth can be entered manually or estimated using a browser-based test (12 MB of synthetic data sent to Cloudflare). The estimate reserves 25% bandwidth and accounts for audio and a second stream. When using remote management, measure or enter the bandwidth of the actual encoder host. Bitrate is currently not adapted automatically during a broadcast.

Local status and RTMP acknowledgements help diagnose the connection, but only the destination's own preview confirms that video is being processed.

### Simultaneous horizontal and vertical streaming

LZ Streamer can send a separate 9:16 output alongside the horizontal program feed:

| Horizontal program | Vertical output |
| --- | --- |
| HD | 720 × 1280 |
| UHD | 1080 × 1920 |

The second stream has an independent bitrate limit and reconnect path. Crop position can be fixed manually or follow motion automatically. Motion tracking uses brightness changes, not face recognition; camera movements, animated graphics and multiple moving subjects may affect framing.

1. In YouTube Live Control Room, choose encoder-based vertical streaming and obtain the second stream key, if available for the account.
2. Select YouTube in LZ Streamer, enter the primary key and enable the vertical stream with its separate key.
3. Set framing and quality; verify sufficient encoder capacity and upload bandwidth.
4. Check both previews in YouTube Studio before going live.

This feature applies to the direct encoder, not TS passthrough or buffered receiver output. Critical settings are locked during a YouTube broadcast. On other outputs a configuration change can restart the channel.

### Latency and YouTube setup

| RTMP sender profile | Typical use | Adaptive queue limit |
| --- | --- | ---: |
| Realtime | Interviews and talkback-sensitive productions | 100–300 ms |
| Balanced | First setup and general event streaming | 300–900 ms |
| Broadcast | Extra headroom for short upload stalls | 800–2400 ms |

These limits describe local buffering capacity. The internal delay reads the timestamp age at the encoder tap. Check the platform preview separately for end-to-end delay. Audio lead is a packet timing indicator. Measure lip sync with a flash and click.

For manual setup choose YouTube, enter the server and key separately, then check the preview in Studio. Use normal platform latency for UHD. Backup adds a parallel sender to the secondary YouTube server and needs extra upload capacity. For optional account control enable YouTube Data API v3, provision a Desktop OAuth client and set LZS_YOUTUBE_CLIENT to its JSON path in the server environment before launch. Open the local interface as administrator. Connect in the system browser, check the selected channel, choose an event and bind its stream. Keep test events private. Account controls, health, chat and statistics need live account validation. `cargo test --test youtube_mock` runs the account actions (token refresh, events, bind, transition, health, chat, unlink, quota errors) against recorded answers on a loopback server; `LZS_YOUTUBE_TEST_BASE` redirects Google calls to `http://127.0.0.1:PORT` for such tests only. Before starting, the encoder checks a YouTube destination against the ingest rules (resolution up to 2160p, at most 60 fps, HDR only with 10-bit HEVC or AV1, keyframe interval up to 4 s). Errors block the start; warnings such as bitrate outside the recommended range or plain RTMP do not. `GET /api/youtube/validate` lists the findings. `cargo test --test youtube_matrix` checks every combination of resolution (720p to 2160p), frame rate (24 to 60), codec, chroma format and SDR/PQ/HLG against both the profile check and the pipeline check, so the UI can never offer a setting the pipeline rejects. YouTube output requires 4:2:0, HDR only with 10-bit HEVC and AV1 only 8-bit SDR. While a channel runs, the same endpoint adds upload findings: send queue nearly full, throughput below 70 % of the set bitrate, dropped frames, reconnects and a broken link. Reconnects use the same event and never stop it. The RTMP `flashVer` and the HLS user agent carry `Lars Zumpe LZ Streamer/<version>` from the build metadata, with no user data. While a YouTube channel is running, the REST API rejects changes to codec, resolution, frame rate, keyframes, colour format, input and destination or key; captions, graphics and audio stay switchable.

For HLS ingest, select a single MPEG-TS rendition with AAC and disable the adaptive ladder. Use two-second segments and a matching GOP. Treat the full Studio upload URL as a secret. The RTMPS backup sender shares the same computer and network connection as the primary sender.

See [setup and acceptance matrix](docs/youtube-live-verified.md) and [issue status](docs/issues-0.7.md) for limitations. No official endorsement is claimed.

## Audio, accessibility and graphics

- Enable browser monitoring to solo up to 16 inputs. Use headphones to prevent feedback. The monitor feed is downsampled for listening.
- Use LZ Streamer as an SRT-to-multicast gateway without re-encoding: set the network input to pass-through, add a UDP output with the multicast address and the network interface, and read the connection log (reconnect counter, round-trip time, bitrate, state changes) in the channel status under `connlog`. TR 101 290 priority 1 and 2 checks of the outgoing transport stream appear in the same status.
- Share the QR code for `/captions` on a trusted network. Phones need access to the server and, when enabled, a login. A loopback URL only works on the host.

- Route 2/8/16 embedded SDI channels to up to eight output audio tracks, with mono/stereo/downmix, gain, mute, metering and ISO 639 language labels in TS.
- Apply loudness management and true-peak limiting. Optional DeepFilterNet3 speech enhancement creates an additional track, with configurable attenuation of background music/noise and documented 30 ms processing delay; the main track remains unchanged.
- Host VST3, CLAP and macOS Audio Units per track in isolated helper processes. A failed plugin is bypassed while its helper restarts; incompatible plugins can be blocklisted during scanning.
- Use manual live text or local Whisper-based transcription, including English translation as a second caption language.
- Deliver CEA-608 (CC1/CC3), DVB subtitles in TS, WebVTT/SRT recording sidecars and HLS WebVTT renditions. YouTube captions can be sent separately via its HTTP POST ingest URL. Full SDI CEA-608/708 interoperability remains subject to hardware testing.
- Integrate OGraf graphics such as lower thirds, lyrics and titles through the graphics renderer. Control graphics and selected audio/caption functions live over REST or OSC without restarting the channel.

See [speech enhancement](docs/klare-sprache.md) and [caption measurements](docs/untertitel-messung.md). The [Companion module](https://github.com/larszu/companion-module-lz-streamer) is currently private; Generic OSC can be used without access to it.

## Recording and distribution

- Record simultaneously to segmented MPEG-TS or fragmented MP4, including multiple audio tracks and caption sidecars where supported.
- Browse and download recordings; optionally remove the oldest files when disk space runs low.
- Upload completed segments to S3, SFTP or WebDAV through a persistent queue with bandwidth limiting, retry/backoff and optional deletion after successful delivery.
- Provide HLS/DASH playback with multiple synchronized video renditions, selectable audio languages and captions. Generic HLS uploads use HTTP PUT; YouTube upload uses a single muxed TS rendition with separate HTTPS handling.
- HLS playlists mark discontinuities following a channel restart. Local test playback: `/hls-test`.

Endpoints: `/hls/index.m3u8` (HLS) and `/hls/index.mpd` (DASH with CMAF).

See [ABR ladder and performance](docs/abr-leiter.md).

## Monitoring and remote control

The integrated web UI provides live previews, source status, encoder backend, frame rate, bitrate, SRT RTT/loss/retransmission, process uptime, restart counters, audio metrics, resource usage and event history.

Management includes saved profiles, one-time and weekly scheduling, email alarms, CSV reports, diagnostic downloads, role-based access, TLS 1.2/1.3 and custom certificates.

- Prometheus: `GET /metrics` with `lzs_` metrics, including data rates in bytes/s (multiply by 8 for bits/s).
- InfluxDB: configurable line-protocol push using measurement `lz_streamer`.
- SMTP: alarm notifications, recovery messages and test mail.
- OSC: default local graphics/control endpoint on UDP port 4211.

### REST API

These endpoints describe version 0.7.0 and may change in future releases.

| Endpoint | Purpose |
| --- | --- |
| `GET /api/state` | Configuration, capabilities, signal and operational status |
| `GET/PUT /api/config` | Read/update configuration; changes can restart the running channel |
| `POST /api/start`, `/api/stop` | Start/stop main channel |
| `GET /api/channels` | List additional channels |
| `POST /api/channels/<n>/start`, `/stop` | Start/stop individual channel |
| `GET /api/channels/<n>/preview.jpg` | Channel preview, zero-based index |
| `GET /api/input.jpg`, `GET /api/preview.jpg` | Input before transmission and main channel preview |
| `POST /api/youtube` | Local browser account and event management |
| `GET /api/captions/live` | Live caption text |
| `/api/listen` | WebSocket audio monitor when enabled |
| `POST /api/rsp/seek`, `POST /api/rsp/chat` | Buffered playback control and site chat |
| `POST /api/signal`, `/api/keyframe` | Simulate signal loss / request keyframe |
| `POST /api/devices/refresh` | Refresh capture devices |
| `GET/POST /api/presets` | Profiles; load/delete by name |
| `GET/PUT /api/settings` | Scheduling, alarms, retention and monitoring |
| `GET /api/alarms`, `/api/stats?minutes=`, `/api/system`, `/api/report.csv` | Health and reporting |
| `POST /api/mail/test` | Test alarm email |
| `GET /api/diagnose.json`, `/api/config/export` | Redacted diagnostics / redacted configuration export |
| `GET/POST /api/standby` | Standby images |
| `GET /api/recordings` | Recordings; download/delete/upload actions |
| `GET/PUT /api/uploads` | Upload destinations; retry/clear queue actions |
| `GET /api/plugins`, `POST /api/plugins/scan` | Audio plugin management |
| `GET/POST /api/control` | Live switchable properties |
| `GET/POST /api/graphics` | Graphics state and commands |
| `POST /api/scte35` | Insert SCTE-35 cue |
| `GET/POST /api/tls` | Certificate management |
| `POST /api/login`, `/api/logout`, `GET /api/me`, `GET/POST /api/users` | Authentication and user roles |

Example live control body:

```json
{"path":"captions.enabled","value":false}
```

OGraf OSC commands: `/lzs/gfx/show`, `/next`, `/prev`, `/update`, `/stop`, `/clear`, `/custom` (all under `/lzs/gfx`). Property control uses `/lzs/set/<path>`. See [control definitions](src/control.rs).

### Security and operational notes

- The web interface is open until users are configured; the first user becomes administrator. Configure authentication before exposing the service to other hosts.
- **Back up before upgrading.** Opening legacy configuration, upload settings and profiles can migrate them to AES-256-GCM (LZS1). Older versions cannot open migrated files. Preserve the matching .lz-master-key beside the file or provision LZS_KEY_FILE with 32 raw bytes before first use. Protect the entire directory including backups. The default file key (0600 on Unix, inherited permissions on Windows) allows anyone with directory access to decrypt the data. Review old exports, temporary files and unused profiles for plaintext. Redacted API exports cannot restore credentials.
- TLS supports generated self-signed certificates or custom PEM certificates. Use trusted certificates and restrict network access for remote operation.
- Keep production endpoints on trusted networks; do not expose unauthenticated services to the public internet.

## Performance and validation

### Local encoding delay

Short synthetic H.264 runs in Balanced mode measured the age of video timestamps at the encoder tap after warm-up. These results exclude the network, platform processing and viewer playback.

| Test and raw data | Mean frame rate | Median internal delay |
| --- | ---: | ---: |
| [1080p50](docs/measurements/1080p50.csv) | 50.04 fps | 8 ms |
| [2160p25](docs/measurements/2160p25.csv) | 24.94 fps | 24 ms |

Reproduce with `python3 scripts/soak.py --profile 1080p50 --hours 0.005 --out hd.csv` after building the release binary. Choose a fresh output filename for each run.

### SRT loopback latency

Documented loopback measurements on a MacBook Pro M1 Pro (November 2026):

| Codec / path | Configured SRT latency | Median measured latency |
| --- | ---: | ---: |
| H.264 VideoToolbox → avdec_h264, custom mux | 40 ms | 113–116 ms |
| H.264 VideoToolbox → avdec_h264, custom mux | 120 ms | 194–197 ms |
| HEVC VideoToolbox → avdec_h265 | 120 ms | 220 ms |
| HEVC VideoToolbox → vtdec_hw | 120 ms | 549 ms |

These are seven-run median measurements using a synthetic black-to-white transition, local encoding and decoding, and loopback SRT. Camera, capture hardware, external network and display latency are excluded. They are not guaranteed real-world glass-to-glass latency.

With a 40 ms SRT setting, the custom mux measured 113–116 ms versus 176–193 ms with standard `mpegtsmux`. The documented multi-channel integration test ran two independent 1080p50 encoders in real time, then verified that killing the second channel did not interrupt the first.

The repository documents unit and integration tests covering pipeline construction, supervised channels, failover, SRT/RIST, TS timing and TR 101 290 priority 1/2, ancillary data, recordings, HTTP caption ingest, uploads, authentication, alarms and TLS.

Known limitations include hardware interoperability tests still outstanding, approximately 500 ms default input-loss detection, HEVC hardware decoder buffering on macOS, GPU/CPU capacity limits at UHD and changes in audio delay when switching plugins with different latency.

See [latency and hardware comparison](docs/vergleich-hardware-latenz.md), [scaling measurements](docs/skalierung.md) and [feature parity and validation](docs/funktionsparitaet-kb.md).

## Build from source

Install Rust, GStreamer and the required development libraries and plugins.

```bash
# macOS
brew install rust gstreamer

# Debian / Ubuntu
sudo apt install cargo libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
  libgstreamer-plugins-bad1.0-dev xdg-utils gstreamer1.0-plugins-{base,good,bad,ugly} \
  gstreamer1.0-libav gstreamer1.0-plugins-rs

cargo build --locked --release
cargo test

./target/release/lz-streamer info
./target/release/lz-streamer
```

Optional server and measurement commands:

```bash
# Headless / remote management (configure authentication first)
./target/release/lz-streamer serve --bind 0.0.0.0 --https

# Local latency benchmark
./target/release/lz-streamer latenz --srt-latency 40
```

Default HTTP port: 4200. Multiple channels can run in one instance; use separate `--port` and `--config` settings only when separate instances are desired. Configuration locations include `~/Library/Application Support/lz-streamer/config.json` on macOS and `~/.config/lz-streamer/` on Linux.

| Component | Source |
| --- | --- |
| Pipeline construction | [src/pipeline.rs](src/pipeline.rs) |
| Channel execution | [src/channel.rs](src/channel.rs) |
| Process supervision | [src/supervisor.rs](src/supervisor.rs) |
| Latency measurement | [src/latency.rs](src/latency.rs) |
| Release packaging | [packaging/](packaging/) |

The Desktop workflow builds releases from version tags or `packaging/release-version`. Release maintainers should update [release notes](packaging/RELEASE.md) alongside version changes.

## Roadmap

The [issue tracker](https://github.com/larszu/lz-streamer/issues) is the source of truth for planned work and verification tasks. Some issues track further validation of capabilities already present in the implementation.

| Area | Next steps |
| --- | --- |
| YouTube | Live acceptance of OAuth, event lifecycle, health, backup ingest, live chat, statistics and certification ([#101–#123](https://github.com/larszu/lz-streamer/issues/122)) |
| Release quality | [macOS notarization](https://github.com/larszu/lz-streamer/issues/112), [credential storage](https://github.com/larszu/lz-streamer/issues/107), [English UI](https://github.com/larszu/lz-streamer/issues/92) |
| Reliability | [72-hour stability and A/V sync test](https://github.com/larszu/lz-streamer/issues/108), extended TS and decoder testing |
| Hardware | [Physical SDI capture/output validation](https://github.com/larszu/lz-streamer/issues/37), further GPU and IRD testing |
| Broadcast | Full ancillary interoperability, additional redundancy mechanisms, GPU scaling and decoder improvements |

## Documentation

| Topic | Reference |
| --- | --- |
| User guide with screenshots | [English](docs/handbuch/handbook.en.md) · [Deutsch](docs/handbuch/README.md) |
| Hardware and measured transport latency | [Hardware & latency](docs/vergleich-hardware-latenz.md) |
| Broadcast feature parity | [Feature parity](docs/funktionsparitaet-kb.md) |
| Resilient contribution | [Buffered delivery](docs/gesicherte-uebertragung.md) |
| HLS/DASH and adaptive bitrate | [ABR ladder](docs/abr-leiter.md) |
| Video scaling | [Scaling](docs/skalierung.md) |
| Hardware scaling research | [GPU research](docs/recherche-hardware-scaler.md) |
| Speech enhancement | [Clear speech](docs/klare-sprache.md) |
| Live caption validation | [Captions](docs/untertitel-messung.md) |

Most detailed technical documentation is currently in German. LZ Streamer was independently developed using professional broadcast encoder operating patterns; references to other products describe workflow comparisons, not affiliation or endorsement.

## Project and support

LZ Streamer is in beta. Commercial offers have not yet been released. To discuss a deployment or future licensing, [register your interest with Lars Zumpe Medienproduktion](https://streamer.zumpelars.de/en/#kontakt). Include your operating system, camera or switcher, number of channels, target formats and planned event date. LZ Streamer is proprietary software, see [LICENSE](LICENSE). Licence questions: [lizenz@zumpelars.de](mailto:lizenz@zumpelars.de). Third-party components are listed in [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt), shipped with every package. Update channel, crash behaviour and installer details: [docs/verkaufsreife.md](docs/verkaufsreife.md) (German).

[Company website](https://zumpelars.de/) · [AV Suite](https://zumpelars.de/av-suite/) · [Report a bug](https://github.com/larszu/lz-streamer/issues) · [Releases](https://github.com/larszu/lz-streamer/releases)

For a bug report, include the app and GStreamer versions, operating system, source, output format, selected encoder and a redacted diagnostic report. Keep stream keys, upload URLs and account credentials private.
