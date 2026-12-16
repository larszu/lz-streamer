# YouTube Live acceptance record · 14 December 2026

LZ Streamer is a desktop encoder for macOS, Windows and Linux. A local web interface controls GStreamer worker processes. [Installation and support](../README.md) · [Report a problem](https://github.com/larszu/lz-streamer/issues) · [Verification requirements](https://support.google.com/youtube/answer/6259859?hl=en).

## Mandatory gates

Run every row on Apple Silicon, Windows x64 and Ubuntu amd64. Record OS, build SHA, GStreamer version, actual codec, GPU, time, result and a redacted screenshot per target. Local means a development test only. All platform acceptance cells remain open until independent ingest evidence exists. Use disposable non-public events. Check public visibility in the selector only.

| Issue | Reproduction and required observation | Evidence or gap |
|---|---|---|
| #101 | Set LZS_YOUTUBE_CLIENT to Desktop JSON, sign in, deny once, repeat with linked channels, verify selected channel | System browser, loopback PKCE and state implemented. Brand channel coverage pending |
| #101 | Restart, expire access token, revoke grant, disconnect | Refresh and revocation implemented, real account pending |
| #101 | Try a live-disabled account, verify activation guidance | Dedicated eligibility check pending |
| #102 | Create, edit, bind, test, go live, complete, delete disposable event | API actions implemented, first 50 results, live test pending |
| #102 | Compare private, unlisted and public options, open viewer and control room in one click | Watch and Studio links present. Direct event control room pending |
| #104 #117 | Create reusable stream, compare reported video and audio with actual feed and event | Variable frame rate and resolution requested. Exact event matching pending |
| #103 | Disconnect sender and observe health, warnings and recovery | API polling implemented. Verify stale data and quota behavior |
| #107 | Restart, reuse saved key, inspect diagnostics, config export and child arguments | Local encryption and masking tests. OS credential stores and old plaintext cleanup pending |
| #117 | Try invalid GOP, chroma, scan, resolution, rate and disabled audio. Inspect output by capture | Local guards and preset tests. Full custom bitrate matrix pending |
| #117 | Compare quality options across platforms, inspect 9:16 for slating | No slating requested. Test both feeds separately and simultaneously |
| #118 | Attempt codec and format changes from UI and API during transmission | Locks implemented. Concurrent client acceptance pending |
| #119 | Throttle below target, observe warning, queue, drops and timestamp gaps | Local timing tests. Check DTS and PTS on wire |
| #119 | Hang up RTMPS and interrupt uplink, restore and check unchanged broadcast ID | Sender retries. Live outage test pending |
| #120 | Capture test server connect payload or HTTP request | Versioned flashVer where supported and User-Agent configured. Wire proof pending |
| #121 | Review every screen and installer against [branding policy](https://developers.google.com/youtube/terms/branding-guidelines) | Partial English interface. No partner logo or certification claim |
| #112 | Install on clean Mac, check Gatekeeper and stapled ticket | Optional signing workflow needs Apple credentials |

## Recommended behavior

| Issue | Check | Status |
|---|---|---|
| #102 | Start saved setup, select pre-scheduled Studio event, edit metadata after start | Manual and API flows. Live acceptance pending |
| #102 | Inspect predictable event title, category and post-event watch link | Manual title, category automation and archive guidance outstanding |
| #108 | Log CPU, memory, focus changes, unanswered dialogs and A/V drift over 72 hours | Short local test only |
| #109 | Open chat, handle disabled chat, verify polling interval and permissions | Read-only implementation. Sending unavailable |
| #123 | Supply installation estimates by region, document DVR and archive limits | No installation telemetry. Estimates and guidance outstanding |

Mobile geotags and game-specific scene composition are outside this desktop broadcast workflow.

## Additional interoperability tests

- #105 Compare primary and backup, disconnect each separately and confirm continuous playback. Both use the same host and uplink. #106 No direct SRT destination offered in the [public comparison](https://developers.google.com/youtube/data/live/guides/ingestion-protocol-comparison).
- #111 #114 #115 #116 Test H.264, HEVC and AV1 in SDR at 1080p50, 2160p25, 59.94 and 60. Check HEVC Main10 4:2:0 PQ and HLG with known patches and player metadata. Use normal latency for UHD and 2 s GOP. Compare with [encoder settings](https://support.google.com/youtube/answer/2853702?hl=en). Local encode evidence cannot establish platform decoding or HDR.
- #113 Use the [HLS ingest address](https://developers.google.com/youtube/data/live/guides/hls-ingestion) ending in file= from Studio, TS, AAC, no ABR, 2 s segments and GOP, 3–5 entries. Check segments precede v.m3u8, 200/202, invalid key, throttling and recovery. Select one endpoint per upload. Live validation pending.
- #17 Compare both caption languages against a clocked reference in playback. #110 Compare concurrent viewers and likes with Studio and inspect session CSV. Pending.
- #108 Run python3 scripts/soak.py --profile 1080p50 --hours 72 --out hd.csv and repeat with 2160p25 and a fresh filename. Separately test a private ingest with network interruption and flash/click reference. Short balanced synthetic samples after warmup measured 50.04 fps and 8 ms median internal delay at [1080p50](measurements/1080p50.csv), 24.94 fps and 24 ms at [2160p25](measurements/2160p25.csv). No viewer latency or 72-hour conclusion.

## Partner application draft · #123

Demo sequence for an operator with a test channel — preview a local pattern, select YouTube, authorize, create a private event, bind, check health, interrupt and restore the sender, end and disconnect. [OAuth](https://developers.google.com/identity/protocols/oauth2/native-app) uses the youtube scope for [events](https://developers.google.com/youtube/v3/live/docs/liveBroadcasts), [streams](https://developers.google.com/youtube/v3/live/docs/liveStreams) and [chat](https://developers.google.com/youtube/v3/live/docs/liveChatMessages/list). Google receives API requests and ingest media when enabled. Tokens are encrypted locally. Protect local keys, recordings and exported metrics. The optional bandwidth test sends synthetic data to Cloudflare.

Before [applying](https://support.google.com/youtube/answer/6259875?hl=en), obtain owner approval, publish a reviewed privacy policy, attach signed builds, recorded demo and platform results. Confirm vendor eligibility and Preferred Partner placement separately. No application submitted.

## Desk research, 16 December 2026

Sources: [ingestion protocol comparison](https://developers.google.com/youtube/data/live/guides/ingestion-protocol-comparison) and [branding guidelines](https://developers.google.com/youtube/terms/branding-guidelines), read on this date.

### SRT ingest (#106)

The protocol comparison lists RTMP and RTMPS (H.264 only), HLS (H.264 and H.265, with HDR) and DASH (H.264 and VP9). SRT is not listed and no partner programme for it is named. Result: no documented access, so this is a blocker, not a test result. LZ Streamer sends to YouTube over RTMPS or the HLS upload path. A real SRT trial needs a written answer from the YouTube partner team; ask together with the application in #123.

HEVC and AV1 over RTMPS use Enhanced RTMP and are not in that comparison. They stay behind the profile check and need a live confirmation before they are advertised for YouTube (#114, #111). HDR belongs to HLS or Enhanced RTMPS with 10-bit HEVC (#115).

### Branding checklist (#121)

| Rule from the guidelines | State in LZ Streamer |
|---|---|
| No "YouTube" or variants in the app name | Name is LZ Streamer |
| No implied endorsement or partnership | No YouTube logo in the app, no Verified or Partner claim; README states the missing designation |
| Official logos only, unaltered, never the most prominent element | No YouTube logo shipped (`web/brand` holds only the own logo) |
| Do not pair YouTube branding with the app name | Not used |
| Describe as working with YouTube | README and interface say "send to YouTube" |

Open for the OAuth consent screen: app name, support address and privacy policy URL are entered in the Google Cloud console by the account owner.
