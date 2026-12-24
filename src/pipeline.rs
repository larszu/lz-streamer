//! Pipeline-Beschreibungen (gst-launch-Syntax). Reine Funktionen, damit sie
//! ohne laufendes GStreamer prüfbar sind.
//!
//! Encoder:
//! ```text
//! Eingang ─► valve(sigv) ─► fallbackswitch(vsw) ─► NV12 ─► tee ─► Encoder ─► Parser ─► tee ─► mpegtsmux ─► srtsink
//! Standby ───────────────►        ▲ sink_1                 └► Vorschau (JPEG)        └► RTMP-Abgriff
//! ```

use crate::config::{BurnTarget, CaptionSource, Codec, EncoderConfig, InputKind, OutputKind, OutputType, RecordContainer, ScaleQuality, StandbyPattern};

/// Eingang nach Auflösung von „Automatisch“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedInput {
    Test,
    Decklink { device: u32, connection: &'static str },
    File { path: String },
    /// UVC-Gerät (Nummer), Ton vom Standard-Toneingang
    Uvc { index: u32, audio: bool },
    /// Netz-Eingang; `label` ohne Passwort und Stream-Key
    Net { kind: InputKind, uri: String, label: String, passthrough: bool },
}

impl ResolvedInput {
    pub fn label(&self) -> String {
        match self {
            ResolvedInput::Test => "Testbild (keine Capture-Hardware)".into(),
            ResolvedInput::File { path } => format!("Datei {} (Echtzeit)", std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
            ResolvedInput::Decklink { device, connection } => {
                format!("DeckLink/UltraStudio Nr. {device} ({})", connection.to_uppercase())
            }
            ResolvedInput::Uvc { index, .. } => format!("USB-Video (UVC) Nr. {index}"),
            ResolvedInput::Net { label, passthrough, .. } => {
                format!("{label} ({})", if *passthrough { "durchgereicht" } else { "neu kodiert" })
            }
        }
    }
}

/// Wert für gst-launch in Anführungszeichen setzen.
pub fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Deinterlacer vor Beschnitt und Skalierung. `fields=all` liefert die Halbbildrate (50i → 50p);
/// die eingestellte Bildrate stellt danach `videorate` her. `tff` korrigiert eine falsch
/// gekennzeichnete Quelle, `mode=interlaced` löst auch fälschlich progressiv gemeldete Quellen auf.
pub fn deinterlace_chain(v: &crate::config::VideoConfig) -> String {
    match v.deinterlace.method() {
        None => "identity".into(),
        Some(m) => format!(
            "deinterlace method={m} fields=all tff={} mode={}",
            v.input_field_order.gst_nick(),
            if v.deinterlace_force { "interlaced" } else { "auto" }
        ),
    }
}

/// Halbbild-Ausgabe: Vollbilder paarweise in Halbbilder, Reihenfolge ausdrücklich in den Caps
/// (fehlt `field-order`, kodiert x264 still unteres Halbbild zuerst)
pub fn interlace_chain(cfg: &EncoderConfig) -> String {
    if !interlaced_output(cfg) {
        return String::new();
    }
    let tff = cfg.video.output_field_order == crate::config::OutputFieldOrder::Tff;
    format!(
        " ! interlace field-pattern=1:1 top-field-first={tff} ! video/x-raw,interlace-mode=interleaved,field-order={}",
        if tff { "top-field-first" } else { "bottom-field-first" }
    )
}

/// Halbbild-Ausgabe aktiv (nur H.264)
pub fn interlaced_output(cfg: &EncoderConfig) -> bool {
    cfg.video.interlaced && cfg.video.codec == Codec::H264
}

/// Rohformat der Kette zwischen Eingang und Encoder.
pub fn raw_format(cfg: &EncoderConfig) -> &'static str {
    match cfg.video.chroma {
        crate::config::Chroma::C420_8 => "NV12",
        crate::config::Chroma::C420_10 => "P010_10LE",
        crate::config::Chroma::C422_10 => "I422_10LE",
    }
}

/// Kennzeichnung: BT.2100 mit PQ bzw. HLG; SDR bleibt, wie die Quelle es meldet.
/// videoconvert passt dabei nur die Matrix an, die Kennlinie wird nicht umgerechnet.
fn colorimetry(cfg: &EncoderConfig) -> &'static str {
    match cfg.video.transfer {
        crate::config::Transfer::Sdr if cfg.video.codec == Codec::Av1 => ",colorimetry=bt709",
        crate::config::Transfer::Sdr => "",
        crate::config::Transfer::Pq => ",colorimetry=bt2100-pq",
        crate::config::Transfer::Hlg => ",colorimetry=bt2100-hlg",
    }
}

fn raw_caps(cfg: &EncoderConfig) -> String {
    let v = &cfg.video;
    format!(
        "video/x-raw,format={},width={},height={},framerate={},pixel-aspect-ratio=1/1,interlace-mode=progressive{}",
        raw_format(cfg),
        v.width,
        v.height,
        v.rate(),
        colorimetry(cfg)
    )
}


fn threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8)
}

/// Skalierer für Hoch-/Herunterskalieren (z. B. HD-Eingang auf UHD-Ausgang).
/// Mehrere Threads sind Pflicht: einthreadig schafft videoscale HD→UHD am
/// M-Mac nur ≈ 25 fps, mit 8 Threads 50 fps auch mit Lanczos.
pub fn scaler(cfg: &EncoderConfig) -> String {
    // Lanczos mit Hüllkurve 3 statt 2: gemessen +0,3 dB PSNR-Y und +0,8 VMAF-NEG
    // bei +1,8 ms je UHD-Bild (docs/skalierung.md)
    let method = match cfg.video.scale_quality {
        ScaleQuality::Fast => "method=bilinear",
        ScaleQuality::High => "method=lanczos envelope=3",
    };
    let n = threads();
    format!("videoconvert n-threads={n} ! videoscale n-threads={n} {method} add-borders=true")
}

/// Das Testbild entsteht wie eine HD-Kamera höchstens in 1920×1080 und wird
/// für größere Ausgänge hochskaliert – damit läuft derselbe Weg wie beim
/// HD-Eingang auf einen UHD-Stream.
pub fn test_source_size(cfg: &EncoderConfig) -> (u32, u32) {
    let v = &cfg.video;
    if v.width > 1920 || v.height > 1080 { (1920, 1080) } else { (v.width, v.height) }
}

/// `videocrop` für den Beschnitt, leer ohne Beschnitt.
pub fn crop(cfg: &EncoderConfig) -> String {
    let [t, b, l, r] = cfg.input.crop;
    if t + b + l + r == 0 { String::new() } else { format!(" ! videocrop top={t} bottom={b} left={l} right={r}") }
}

pub fn primary_video(cfg: &EncoderConfig, input: &ResolvedInput) -> String {
    let caps = raw_caps(cfg);
    let deint = deinterlace_chain(&cfg.video);
    let crop = crop(cfg);
    match input {
        ResolvedInput::Test => {
            let (w, h) = test_source_size(cfg);
            let src_caps = format!("video/x-raw,format={},width={w},height={h},framerate={},pixel-aspect-ratio=1/1", raw_format(cfg), cfg.video.rate());
            let scale = if (w, h) == (cfg.video.width, cfg.video.height) && crop.is_empty() {
                String::new()
            } else {
                format!("{crop} ! {}", scaler(cfg))
            };
            format!(
                "videotestsrc name=testsrc is-live=true pattern=smpte ! {src_caps} \
                 ! timeoverlay halignment=right valignment=bottom font-desc={}{scale} ! {caps}",
                quote("Sans 28")
            )
        }
        ResolvedInput::File { path } => format!(
            "filesrc location={} ! decodebin name=fsrc  fsrc. ! video/x-raw ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 \
             ! videoconvert ! {deint}{crop} ! {} ! videorate max-duplication-time=100000000 ! {caps} ! clocksync name=filesync",
            quote(path),
            scaler(cfg)
        ),
        ResolvedInput::Uvc { index, .. } => format!(
            "{} ! videoconvert ! {deint}{crop} ! {} ! videorate max-duplication-time=100000000 ! {caps}",
            uvc_source(*index),
            scaler(cfg)
        ),
        ResolvedInput::Net { uri, .. } => format!(
            "{} netsrc.video_0 ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 \
             ! videoconvert ! {deint}{crop} ! {} ! videorate max-duplication-time=100000000 ! {caps}",
            net_source(cfg, uri),
            scaler(cfg)
        ),
        ResolvedInput::Decklink { device, connection } => format!(
            "decklinkvideosrc name=capsrc device-number={device} connection={connection} mode=auto \
             drop-no-signal-frames=true{}{}{} ! {deint}{crop} ! {} \
             ! videorate max-duplication-time=100000000 ! {caps}",
            if cfg.captions.source == CaptionSource::Sdi { " output-cc=true" } else { "" },
            if cfg.anc.st2038 { " output-afd-bar=true" } else { "" },
            if cfg.video.chroma.ten_bit() { " video-format=10bit-yuv" } else { "" },
            scaler(cfg)
        ),
    }
}

/// Netzquelle zum Neukodieren: `fallbacksrc` dekodiert, verbindet bei Abriss
/// oder Streamende selbst neu und liefert ohne Quelle nichts (kein eigenes
/// Ersatzbild) – dann übernimmt das Standbild am Umschalter `vsw`.
pub fn net_source(cfg: &EncoderConfig, uri: &str) -> String {
    // Ausfall erst nach der Standbild-Schwelle melden, frühestens nach 1 s
    let timeout = (cfg.standby.timeout_ms as u64).max(1000) * 1_000_000;
    format!(
        "fallbacksrc name=netsrc uri={} enable-dummy=false restart-on-eos=true timeout={timeout} \
         restart-timeout=2000000000 retry-timeout=18446744073709551614",
        quote(uri)
    )
}

/// Netzquelle zum Durchreichen: liefert MPEG-TS, ohne zu dekodieren.
/// SRT wartet nach einem Abriss weiter (Listener) bzw. ruft neu an (Caller),
/// UDP/RTP lauschen ohnehin weiter. RTMP wird ohne Neukodierung in TS umverpackt.
pub fn passthrough_source(kind: InputKind, uri: &str) -> String {
    match kind {
        InputKind::Srt => format!(
            "srtsrc name=netsrc uri={} keep-listening=true auto-reconnect=true ! queue name=netq max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000",
            quote(uri)
        ),
        InputKind::Udp => format!(
            "udpsrc name=netsrc uri={} buffer-size=4194304 caps=\"video/mpegts,systemstream=(boolean)true,packetsize=(int)188\" \
             ! queue name=netq max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000",
            quote(uri)
        ),
        InputKind::Rtp => format!(
            "udpsrc name=netsrc uri={} buffer-size=4194304 \
             caps=\"application/x-rtp,media=(string)video,clock-rate=(int)90000,encoding-name=(string)MP2T,payload=(int)33\" \
             ! queue name=netq max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 ! rtpjitterbuffer latency=50 ! rtpmp2tdepay",
            quote(&uri.replacen("rtp://", "udp://", 1))
        ),
        _ => format!(
            "mpegtsmux name=pmux alignment=7 pcr-interval=1800  \
             rtmp2src name=netsrc location={} ! queue name=netq max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 \
             ! flvdemux name=fdx  fdx.video ! queue ! h264parse config-interval=-1 ! pmux.  fdx.audio ! queue ! aacparse ! pmux.  pmux.",
            quote(uri)
        ),
    }
}

/// Gateway-Pipeline: Netz-TS ohne Neukodierung auf SRT-Ziel und weitere Ausgänge.
pub fn passthrough_description(cfg: &EncoderConfig, kind: InputKind, uri: &str) -> String {
    let mut d = vec![format!("{} ! tsparse name=tsp alignment=7 ! tee name=tsout allow-not-linked=true", passthrough_source(kind, uri))];
    d.extend(ts_outputs(cfg));
    d.join("  ")
}

pub fn standby_video(cfg: &EncoderConfig, image_ok: bool) -> String {
    let caps = raw_caps(cfg);
    let s = &cfg.standby;
    let text = if s.text.trim().is_empty() {
        String::new()
    } else {
        format!(
            " ! textoverlay text={} valignment=center halignment=center font-desc={} shaded-background=true",
            quote(&s.text),
            quote("Sans Bold 40")
        )
    };
    match (s.pattern, image_ok) {
        (StandbyPattern::Image, true) => format!(
            "filesrc location={} ! decodebin ! videoconvert ! videoscale add-borders=true \
             ! video/x-raw,width={},height={},pixel-aspect-ratio=1/1 ! imagefreeze is-live=true \
             ! video/x-raw,framerate={} ! videoconvert ! {caps}",
            quote(&s.image_path),
            cfg.video.width,
            cfg.video.height,
            cfg.video.rate()
        ),
        (StandbyPattern::Black, _) => format!("videotestsrc is-live=true pattern=black ! {caps}{text}"),
        _ => format!("videotestsrc is-live=true pattern=smpte ! {caps}{text}"),
    }
}

/// Roh-Ton am Umschalter: N Kanäle ohne Positionen (wie eingebettetes SDI-Audio).
pub fn audio_caps(n: u32) -> String {
    format!("audio/x-raw,format=F32LE,layout=interleaved,rate=48000,channels={n},channel-mask=(bitmask)0x0")
}

/// Videoquelle für ein UVC-Gerät: AVFoundation am Mac, V4L2 unter Linux
pub fn uvc_source(index: u32) -> String {
    if cfg!(target_os = "macos") {
        format!("avfvideosrc name=capsrc device-index={index} do-timestamp=true")
    } else {
        format!("v4l2src name=capsrc device=/dev/video{index} do-timestamp=true")
    }
}

pub fn primary_audio(input: &ResolvedInput, n: u32) -> String {
    let caps = audio_caps(n);
    match input {
        // 1 kHz bei -20 dBFS, der übliche Messton, auf allen Kanälen; Puffer von 10 ms
        // wie bei einer Capture-Karte (die Vorgabe 1024 Samples ließe den Ton 21 ms später kommen)
        ResolvedInput::Test => format!(
            "audiotestsrc name=testasrc is-live=true wave=sine freq=1000 volume=0.1 samplesperbuffer=480 \
             ! audio/x-raw,format=F32LE,layout=interleaved,rate=48000,channels=1 \
             ! audioconvert mix-matrix={} ! {caps}",
            crate::audio::matrix_string(&vec![vec![1.0f32]; n as usize])
        ),
        // Stereo der Datei auf die Eingangskanäle verteilen: 1 = L, 2 = R, 3 = L …
        ResolvedInput::File { .. } => format!(
            "fsrc. ! audio/x-raw ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 ! audioconvert ! audioresample \
             ! audio/x-raw,format=F32LE,layout=interleaved,rate=48000,channels=2,channel-mask=(bitmask)0x3 \
             ! audioconvert mix-matrix={} ! {caps} ! clocksync",
            crate::audio::matrix_string(&(0..n).map(|i| if i % 2 == 0 { vec![1.0f32, 0.0] } else { vec![0.0, 1.0] }).collect::<Vec<_>>())
        ),
        // UAC: 2 Kanäle vom Standard-Toneingang, auf die Eingangskanäle verteilt wie bei der Datei
        ResolvedInput::Uvc { audio: true, .. } => format!(
            "autoaudiosrc name=capasrc ! audioconvert ! audioresample \
             ! audio/x-raw,format=F32LE,layout=interleaved,rate=48000,channels=2,channel-mask=(bitmask)0x3 \
             ! audioconvert mix-matrix={} ! {caps}",
            crate::audio::matrix_string(&(0..n).map(|i| if i % 2 == 0 { vec![1.0f32, 0.0] } else { vec![0.0, 1.0] }).collect::<Vec<_>>())
        ),
        ResolvedInput::Uvc { audio: false, .. } => format!("audiotestsrc name=capasrc is-live=true wave=silence ! {caps}"),
        // Ton der Netzquelle (ohne Tonspur liefert fallbacksrc Stille), verteilt wie bei der Datei
        ResolvedInput::Net { .. } => format!(
            "netsrc.audio_0 ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 ! audioconvert ! audioresample \
             ! audio/x-raw,format=F32LE,layout=interleaved,rate=48000,channels=2,channel-mask=(bitmask)0x3 \
             ! audioconvert mix-matrix={} ! {caps}",
            crate::audio::matrix_string(&(0..n).map(|i| if i % 2 == 0 { vec![1.0f32, 0.0] } else { vec![0.0, 1.0] }).collect::<Vec<_>>())
        ),
        ResolvedInput::Decklink { device, .. } => format!(
            "decklinkaudiosrc name=capasrc device-number={device} channels={n} ! audioconvert ! audioresample ! {caps}"
        ),
    }
}

pub struct EncoderParts<'a> {
    pub input: &'a ResolvedInput,
    pub encoder: &'a str,
    pub aac: Option<&'a str>,
    pub image_ok: bool,
    pub rtmp: bool,
    /// Aufnahme-Dateimuster (splitmuxsink-`location`), wenn aufgenommen wird
    pub record: Option<&'a str>,
}

pub fn output_error(cfg: &EncoderConfig) -> Option<&'static str> {
    if cfg.hls.enabled && cfg.hls.upload_url.contains("upload.youtube.com") {
        let h=&cfg.hls;
        if !h.youtube() { return Some("YouTube HLS benötigt die vollständige HTTPS-Adresse mit cid, copy und file=."); }
        if h.abr || h.format!=crate::hls::SegmentFormat::Ts || !(1..=4).contains(&h.segment_s) || h.playlist_length>5 ||
            !cfg.audio.enabled || cfg.video.codec==Codec::Av1 || cfg.video.gop_ms==0 || h.segment_s*1000%cfg.video.gop_ms!=0 {
            return Some("YouTube HLS benötigt TS, AAC, H.264 oder HEVC, keine ABR-Leiter, 1–4 s pro Segment, passende GOP und höchstens 5 Segmente.");
        }
    }
    if cfg.rtmp.enabled && !cfg.rtmp.local_test && cfg.rtmp.backup && cfg.rtmp.backup_target().is_none() {
        return Some("Backup benötigt die primäre YouTube-RTMPS-Adresse und einen gültigen Key.");
    }
    if cfg.rtmp.youtube() && std::iter::once(&cfg.rtmp.url).chain(cfg.rtmp.portrait.then_some(&cfg.rtmp.portrait_url)).any(|url| {
        let path = url.trim().trim_end_matches('/');
        path.ends_with("/live2")
    }) {
        return Some("YouTube Stream-Key fehlt.");
    }
    if cfg.rtmp.youtube() || cfg.hls.youtube() {
        use crate::config::{Transfer, Chroma};
        let v = &cfg.video;
        if v.fps > 60 || v.fps == 0 || v.interlaced || v.gop_ms > 4000 || v.gop_ms == 0 || v.bframes > 2 {
            return Some("YouTube benötigt progressives Video bis 60 fps. GOP auf 2 Sekunden und B-Frames auf 0 setzen.");
        }
        if !cfg.audio.enabled || cfg.input.net.mode == crate::config::NetMode::Passthrough {
            return Some("Für YouTube Ton aktivieren und Transkodierung wählen.");
        }
        if v.chroma == Chroma::C422_10 || (v.transfer != Transfer::Sdr && (v.codec != Codec::H265 || v.chroma != Chroma::C420_10)) {
            return Some("Für YouTube HDR HEVC mit 4:2:0 und 10 Bit wählen. Für SDR 4:2:0 wählen.");
        }
        let (w,h) = (v.width.max(v.height),v.width.min(v.height));
        if w > 3840 || h > 2160 || w%2!=0 || h%2!=0 { return Some("YouTube benötigt gerade Bildmaße bis 3840 × 2160."); }
        let fast = v.fps > 30;
        let (avc, enhanced) = match h {
            2160.. if fast => (14000,10000), 2160.. => (11000,8000),
            1440.. if fast => (8000,6000), 1440.. => (7000,6000),
            1080.. if fast => (6000,4000), 1080.. => (5000,4000),
            720.. => (3000,2000), _ => (400,300)
        };
        if v.bitrate_kbps < (if v.codec==Codec::H264 { avc } else { enhanced }) {
            return Some("Bitrate zu niedrig für YouTube. Schnellstart verwenden oder Auflösung reduzieren.");
        }
    }
    let v = &cfg.video;
    if v.codec == Codec::Av1 && (v.transfer != crate::config::Transfer::Sdr || v.bframes != 0 ||
        v.fps == 0 || v.fps > 60 || v.gop_ms > 4000 || !v.extra.trim().is_empty() ||
        !v.profile.is_empty() && v.profile != "main" || !v.level.is_empty()) {
        return Some("AV1 benötigt SDR, Main, automatisches Level, maximal 60 fps, GOP bis 4 Sekunden und keine B-Frames oder Zusatzparameter.");
    }
    if v.codec == Codec::Av1 && (!rtmp_active(cfg) || !cfg.rtmp.skip_srt ||
        cfg.record.enabled || cfg.outputs.iter().any(|o| o.enabled) || cfg.hls.enabled ||
        cfg.rsp.enabled || cfg.anc.st2038 || cfg.anc.scte35 || cfg.captions.source != CaptionSource::Off ||
        cfg.input.net.mode == crate::config::NetMode::Passthrough || v.chroma.ten_bit() || v.interlaced) {
        return Some("AV1 benötigt den RTMP-Schnellstart ohne TS, Aufnahme, HLS oder eingebettete Untertitel und ein progressives 8-Bit-Bild.");
    }
    if rtmp_active(cfg) && v.codec == Codec::H265 && !crate::caps::element_available("eflvmux") {
        return Some("Enhanced RTMP fehlt. H.264 wählen oder GStreamer mit eflvmux installieren.");
    }
    if rtmp_active(cfg) && cfg.rtmp.portrait && !crate::portrait::active(cfg) {
        return Some("Hochformat benötigt zwei verschiedene Ziele und ein progressives SDR-Bild in 16:9 mit 8 Bit.");
    }
    None
}

pub fn rtmp_active(cfg: &EncoderConfig) -> bool {
    cfg.rtmp.enabled && (cfg.rtmp.local_test || !cfg.rtmp.url.trim().is_empty())
}

/// Komplette Encoder-Pipeline. Encoder-, SRT- und Pad-Eigenschaften werden
/// danach programmatisch gesetzt (siehe `channel.rs`), weil nicht jede
/// GStreamer-Version jede Eigenschaft kennt.
pub fn encoder_description(cfg: &EncoderConfig, parts: &EncoderParts) -> String {
    let timeout_ns = cfg.standby.timeout_ms as u64 * 1_000_000;
    let av1 = cfg.video.codec == Codec::Av1;
    let parser = if av1 { "av1parse ! video/x-av1,stream-format=obu-stream,alignment=tu" } else if cfg.video.codec == Codec::H265 { "h265parse config-interval=-1" } else { "h264parse config-interval=-1" };
    let mut d = Vec::new();

    let has_cc = caption_branch(cfg).is_some();
    d.push(format!(
        "fallbackswitch name=vsw timeout={timeout_ns} immediate-fallback=true ! videoconvert ! {}{}{} ! tee name=vt",
        raw_caps(cfg),
        // vorhandenen Timecode (DeckLink) behalten, sonst aus der Systemzeit
        if cfg.anc.stamp_timecode { " ! timecodestamper name=tcs set=keep source=rtc" } else { "" },
        if has_cc { " ! cccombiner name=ccc" } else { "" }
    ));
    let inserter =
        if cfg.captions.source != CaptionSource::Off { format!(" ! {} name=ccins", cc_inserter(cfg.video.codec)) } else { String::new() };
    let burn = burn_mode(cfg, parts.rtmp);
    let enc_src = match burn {
        BurnTarget::All => {
            d.push(format!("vt. ! queue name=vencq max-size-buffers=3 max-size-bytes=0 max-size-time=0 ! {} ! tee name=vb", burn_chain(cfg)));
            "vb. ! queue max-size-buffers=3 max-size-bytes=0 max-size-time=0"
        }
        _ => "vt. ! queue name=vencq max-size-buffers=3 max-size-bytes=0 max-size-time=0",
    };
    let pcaps = crate::caps::profile_caps(&cfg.video);
    // Halbbilder: je zwei Vollbilder → ein Bild mit zwei Halbbildern, oberes zuerst
    let il = interlace_chain(cfg);
    let enc_in = crate::caps::encoder_input(parts.encoder, cfg.video.chroma);
    d.push(format!("{enc_src}{il} ! {enc_in}{} name=venc ! {pcaps}{parser}{inserter} ! tee name=ve", parts.encoder));
    // HLS: Bild-Rendition (die Ton-Renditionen folgen bei den Tonspuren)
    d.extend(crate::hls::branches(cfg).into_iter().take(1));
    // ABR-Leiter: weitere Bildstufen aus demselben Rohbild wie der Haupt-Encoder
    let rung_src = if burn == BurnTarget::All { "vb" } else { "vt" };
    let rung_tail = |i: usize| {
        if cfg.captions.source != CaptionSource::Off { format!(" ! {} name=ccins_r{i}", cc_inserter(cfg.video.codec)) } else { String::new() }
    };
    d.extend(crate::hls::rung_branches(cfg, rung_src, parts.encoder, &rung_tail));
    if let Some(b) = caption_branch(cfg) {
        d.push(b);
        // Decode the captions from the same encoded pictures that reach the
        // recording/HLS outputs, not the earlier caption-generator timestamps.
        if !av1 && !interlaced_output(cfg) && (cfg.record.enabled || cfg.hls.enabled && !cfg.hls.dir.trim().is_empty()) {
            // GStreamer 1.26.11 needs explicit rate negotiation on the readback branch.
            let extractor = cc_extractor(cfg.video.codec);
            let readback = |suffix: &str, field: u8| format!(
                "ve. ! queue leaky=downstream max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 \
                 ! {extractor} ! ccconverter ! closedcaption/x-cea-608,format=raw,field={field},framerate={} \
                 ! cea608tojson name=encjson{suffix} unbuffered=true ! appsink name=enccc{suffix} sync=false async=false", cfg.video.rate()
            );
            d.push(readback("", 0));
            if cfg.captions.second_active() {
                d.push(readback("2", 1));
            }
        }
    }
    // Mit DVB-Untertiteln oder ST 2038 hat das Bild eine feste PID und trägt die PCR (siehe `dvb_branch`)
    let fixed_pcr = cfg.captions.dvb.enabled && caption_branch(cfg).is_some() || cfg.anc.st2038;
    if av1 {
        // AV1 is RTMP-only. Count the elementary stream for the watchdog.
        d.push("ve. ! queue ! fakesink name=tscounter sync=false async=false".into());
    } else {
        d.push(format!("ve. ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! mux.{}", if fixed_pcr { "sink_65" } else { "" }));
    }
    if cfg.anc.st2038 {
        // je Bild und Zeile ein ST-2038-Puffer mit Timecode/AFD, gefüllt in `channel.rs` (PID 0x62);
        // mpegtsmux nimmt nur alignment=line
        d.push(
            "appsrc name=ancsrc is-live=true format=time do-timestamp=false caps=meta/x-st-2038,alignment=line \
             ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! mux.sink_98"
                .into(),
        );
    }
    let rtmp_sink = "appsink name=rtmp_v sync=false async=false emit-signals=false max-buffers=120 drop=true";
    let rtmp_sink=if cfg.rtmp.backup_target().is_some() {
        format!("tee name=redundant  redundant. ! queue leaky=downstream ! {rtmp_sink}  redundant. ! queue leaky=downstream ! appsink name=backup_v sync=false async=false max-buffers=60 drop=true")
    }else{rtmp_sink.to_string()};
    if burn == BurnTarget::Rtmp {
        // zweiter Encoder nur für RTMP mit eingebrannter Grafik
        d.push(format!(
            "vt. ! queue leaky=downstream max-size-buffers=3 max-size-bytes=0 max-size-time=0 ! {} ! tee name=vb  \
             vb. ! queue max-size-buffers=3 max-size-bytes=0 max-size-time=0 ! {enc_in}{} name=venc2 ! {parser} \
             ! queue leaky=downstream max-size-buffers=120 max-size-bytes=0 max-size-time=0 ! {rtmp_sink}",
            burn_chain(cfg),
            parts.encoder
        ));
    } else if parts.rtmp {
        d.push(format!("ve. ! queue leaky=downstream max-size-buffers=120 max-size-bytes=0 max-size-time=0 ! {rtmp_sink}"));
    }
    let preview_src = if burn == BurnTarget::Off { "vt" } else { "vb" };
    if parts.rtmp && crate::portrait::active(cfg) {
        d.push(format!("{preview_src}. ! queue leaky=downstream max-size-buffers=2 max-size-bytes=0 max-size-time=0 \
            ! appsink name=portrait_v sync=false async=false max-buffers=1 drop=true"));
    }
    d.push(format!(
        "{preview_src}. ! queue leaky=downstream max-size-buffers=1 max-size-bytes=0 max-size-time=0 \
         ! videorate drop-only=true max-rate=2 ! videoscale ! videoconvert ! video/x-raw,width=480,pixel-aspect-ratio=1/1 \
         ! jpegenc quality=70 ! appsink name=preview sync=false async=false max-buffers=1 drop=true"
    ));
    d.push(format!("{} ! valve name=sigv drop=false ! vsw.sink_0", primary_video(cfg, parts.input)));
    d.push(format!("{} ! vsw.sink_1", standby_video(cfg, parts.image_ok)));

    let tracks = crate::audio::effective_tracks(&cfg.audio.tracks);
    if let (true, Some(aac)) = (cfg.audio.enabled, parts.aac) {
        let n = cfg.audio.input_channels;
        d.push(format!("fallbackswitch name=asw timeout={timeout_ns} immediate-fallback=true ! tee name=ain allow-not-linked=true"));
        for (i, t) in tracks.iter().enumerate() {
            let k = t.layout.channels();
            let out_caps = if k == 2 { "audio/x-raw,channels=2,channel-mask=(bitmask)0x3" } else { "audio/x-raw,channels=1" };
            let mix = crate::audio::matrix_string(&crate::audio::matrix(t, n as usize));
            d.push(format!(
                "ain. ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 \
                 ! audioconvert name=amx{i} mix-matrix={mix} ! {out_caps} \
                 ! volume name=avol{i} volume={:.4} mute={}{}{}{} ! ebur128level name=lvl{i} interval=500000000{} \
                 ! audioconvert ! {aac} name=aenc{i} bitrate={} \
                 ! aacparse ! taginject name=atag{i} ! tee name=ae{i}",
                crate::audio::db_to_linear(t.gain_db),
                t.mute,
                if t.clear_speech.enabled {
                    format!(" ! audioconvert ! audio/x-raw,format=F32LE,rate=48000 ! audiobuffersplit output-buffer-duration=1/100 ! lzclearspeech name=cs{i}")
                } else {
                    String::new()
                },
                t.plugins
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.enabled && !p.path.is_empty())
                    .map(|(j, _)| format!(" ! audioconvert ! audio/x-raw,format=F32LE,rate=48000 ! lzplugin name=plug{i}_{j}"))
                    .collect::<String>(),
                if t.leveler.enabled { format!(" ! audioconvert ! audio/x-raw,format=F32LE ! lzloudness name=lev{i}") } else { String::new() },
                if asr_track(cfg) == Some(i) { format!(" ! tee name=araw{i} ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000") } else { String::new() },
                t.bitrate_kbps.clamp(32, 512) * 1000
            ));
            if av1 {
                d.push(format!("ae{i}. ! queue ! fakesink async=false sync=false"));
            } else {
                d.push(format!("ae{i}. ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! mux."));
            }
            if asr_track(cfg) == Some(i) {
                d.push(format!(
                    "araw{i}. ! queue leaky=downstream max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 \
                     ! audioconvert ! audioresample ! audio/x-raw,format=F32LE,layout=interleaved,rate=16000,channels=1 \
                     ! {}appsink name=asr_tap sync=false async=false max-buffers=0 drop=false{}",
                    if cfg.captions.second_active() { "tee name=asrt ! queue ! " } else { "" },
                    if cfg.captions.second_active() {
                        "  asrt. ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! appsink name=asr_tap2 sync=false async=false max-buffers=0 drop=false"
                    } else {
                        ""
                    }
                ));
            }
            if parts.rtmp && i == 0 {
                if cfg.rtmp.backup_target().is_some(){
                    d.push("ae0. ! queue leaky=downstream ! appsink name=backup_a sync=false async=false max-buffers=100 drop=true".into());
                }
                if crate::portrait::active(cfg) {
                    d.push("ae0. ! queue leaky=downstream ! appsink name=portrait_a sync=false async=false max-buffers=200 drop=true".into());
                }
                d.push(
                    "ae0. ! queue leaky=downstream max-size-buffers=200 max-size-bytes=0 max-size-time=0 \
                     ! appsink name=rtmp_a sync=false async=false max-buffers=200 drop=true"
                        .into(),
                );
            }
            if parts.record.is_some() {
                d.push(format!("ae{i}. ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! rec.audio_{i}"));
            }
        }
        d.extend(crate::hls::branches(cfg).into_iter().skip(1));
        d.push(format!("{} ! valve name=siga drop=false ! asw.sink_0", primary_audio(parts.input, n)));
        d.push(format!("audiotestsrc is-live=true wave=silence ! {} ! asw.sink_1", audio_caps(n)));
    } else if matches!(parts.input, ResolvedInput::File { .. }) {
        // Ton der Datei verwerfen, sonst bricht decodebin mit „not linked“ ab
        d.push("fsrc. ! audio/x-raw ! fakesink sync=false".into());
    } else if matches!(parts.input, ResolvedInput::Net { .. }) {
        d.push("netsrc.audio_0 ! fakesink sync=false async=false".into());
    }

    if av1 { return d.join("  "); }
    d.extend(crate::rsp::encoder_branches(cfg));

    if let Some(location) = parts.record {
        // eigener Parser: MP4 braucht avc-Format, der TS-Weg liefert byte-stream
        d.push(format!("ve. ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! {parser} ! rec.video"));
        let muxer = match cfg.record.container {
            RecordContainer::Ts => "mpegtsmux",
            RecordContainer::Mp4 => "mp4mux",
        };
        let seg = cfg.record.segment_minutes as u64 * 60_000_000_000;
        d.push(format!(
            "splitmuxsink name=rec location={} muxer-factory={muxer} max-size-time={seg} async-handling=true",
            quote(location)
        ));
    }

    if cfg.uses_lztsmux() {
        d.push(format!("{} ! tee name=tsout allow-not-linked=true", lztsmux_description(cfg)));
        d.extend(ts_outputs(cfg));
        return d.join("  ");
    }
    d.push(format!(
        // pcr-interval in 90 kHz: mpegtsmux schreibt die PCR erst, wenn mehr als
        // dieser Abstand vergangen ist, und ohne feste Rate nur mit neuen
        // Puffern. 3600 (40 ms) ergab 60 ms bei 50p und 80 ms bei 25p; 1800
        // hält ≈ 21 ms (TR 101 290 2.3: ≤ 40 ms).
        "mpegtsmux name=mux alignment=7 pcr-interval=1800{}{}{} ! tee name=tsout allow-not-linked=true",
        // konstante Rate: mpegtsmux füllt mit Nullpaketen auf und stempelt jeden Puffer mit seiner PCR-Zeit
        if cfg.ts.cbr_kbps > 0 { format!(" bitrate={}", cfg.ts.cbr_kbps as u64 * 1000) } else { String::new() },
        if cfg.anc.scte35 { format!(" scte-35-pid={}", crate::scte35::PID) } else { String::new() },
        if fixed_pcr { " prog-map=\"progmap,PCR_1=(string)sink_65\"" } else { "" }
    ));
    d.extend(ts_outputs(cfg));
    let d = d.join("  ");
    // K2 verzögert eine Spur um Sekunden: alle Wege zu Mux und Aufnahme müssen so
    // lange puffern, damit Bild und Spuren nach Zeitstempel zusammenfinden
    match k2_delay_ns(cfg) {
        0 => d,
        k2 => d.replace("max-size-time=2000000000", &format!("max-size-time={}", 2_000_000_000 + k2)),
    }
}

/// größte Zusatzverzögerung durch Klare Sprache K2 über alle Spuren, ns
pub fn k2_delay_ns(cfg: &EncoderConfig) -> u64 {
    if !cfg.audio.enabled {
        return 0;
    }
    crate::audio::effective_tracks(&cfg.audio.tracks).iter().map(|t| t.clear_speech.output_delay_ns()).max().unwrap_or(0)
}

/// Eigener Mux (`lztsmux`). Der Spielraum über der gelernten Eingangsverspätung
/// ist die längste SRT-Latenz: Der Decoder stellt nach SRT-Sendezeit dar und
/// zieht die SRT-Latenz wieder ab (siehe `decoder_video_branch`), die Pakete kommen
/// aber erst nach ihr an. Für das Dekodieren selbst hat der Decoder seine Reserve.
pub fn lztsmux_description(cfg: &EncoderConfig) -> String {
    let srt = cfg.outputs.iter().filter(|o| o.enabled && o.kind == OutputType::Srt).map(|o| o.srt.latency_ms).chain([cfg.srt.latency_ms]).max().unwrap_or(0);
    let mut s = format!("lztsmux name=mux headroom={srt}");
    if cfg.ts.delay_ms > 0 {
        s += &format!(" delay={}", cfg.ts.delay_ms);
    }
    if cfg.ts.cbr_kbps > 0 {
        s += &format!(" bitrate={}", cfg.ts.cbr_kbps as u64 * 1000);
    }
    s
}

/// Ausgänge hinter dem TS-Verteiler `tsout`: SRT-Ziel und weitere Ausgänge.
pub fn ts_outputs(cfg: &EncoderConfig) -> Vec<String> {
    // PCR-getaktet: die Senken warten auf die Zeit jedes Puffers (mit CBR = PCR-Zeit).
    // Der eigene Mux stempelt mit der Sendezeit und taktet selbst.
    let sync = cfg.ts.pace && !cfg.uses_lztsmux();
    let mut d = vec![if cfg.rtmp.skip_srt && rtmp_active(cfg) && cfg.input.net.mode != crate::config::NetMode::Passthrough {
        // Keep the mux counter used by the watchdog without opening a listening port.
        "tsout. ! fakesink name=tscounter sync=false async=false".into()
    } else { format!(
        "tsout. ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 ! srtsink name=srtout uri={} latency={} \
         wait-for-connection=false async=false sync={sync}",
        quote(&cfg.srt.uri()),
        cfg.srt.latency_ms
    ) }];
    for (j, o) in cfg.outputs.iter().enumerate().filter(|(_, o)| o.enabled) {
        let q = "tsout. ! queue leaky=downstream max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000";
        let iface=if o.multicast_iface.trim().is_empty(){String::new()}else{format!(" multicast-iface={}",quote(o.multicast_iface.trim()))};
        d.push(match o.kind {
            OutputType::Srt => format!(
                "{q} ! srtsink name=out{j} uri={} latency={} wait-for-connection=false async=false sync={sync}",
                quote(&o.srt.uri()),
                o.srt.latency_ms
            ),
            OutputType::Udp => format!("{q} ! udpsink name=out{j} host={} port={} ttl-mc={}{iface} sync={sync} async=false", quote(&o.host), o.port, o.ttl),
            OutputType::Rtp => format!(
                "{q} ! rtpmp2tpay ! udpsink name=out{j} host={} port={} ttl-mc={}{iface} sync={sync} async=false",
                quote(&o.host),
                o.port,
                o.ttl
            ),
            // jeder Weg bekommt jedes Paket (broadcast): fällt einer aus, läuft der Strom über die anderen
            OutputType::Rist => format!(
                "{q} ! rtpmp2tpay ! ristsink name=out{j} bonding-addresses={} bonding-method=broadcast sender-buffer={} multicast-ttl={}",
                quote(&crate::config::rist_paths(Some((&o.host, o.port)), &o.rist_paths)),
                o.rist_buffer_ms.clamp(50, 10_000),
                o.ttl
            ),
        });
    }
    d
}

/// Welche Tonspur die Spracherkennung hört (nur bei Quelle „speech“).
pub fn asr_track(cfg: &EncoderConfig) -> Option<usize> {
    if cfg.captions.source != CaptionSource::Speech || !cfg.audio.enabled {
        return None;
    }
    let n = crate::audio::effective_tracks(&cfg.audio.tracks).len();
    Some((cfg.captions.asr.track as usize).min(n.saturating_sub(1)))
}

pub fn cc_inserter(codec: Codec) -> &'static str {
    match codec {
        Codec::H264 => "h264ccinserter",
        Codec::H265 => "h265ccinserter",
        Codec::Av1 => "identity",
    }
}

pub fn cc_extractor(codec: Codec) -> &'static str {
    match codec {
        Codec::H264 => "h264ccextractor",
        Codec::H265 => "h265ccextractor",
        Codec::Av1 => "identity",
    }
}

/// DVB-Untertitel einer Sprache (`n` = "" erste, "2" zweite): Text als Bild
/// gesetzt (textrender, AYUV in Bildgröße) → `dvbsubenc` → eigene PID im
/// Haupt-TS, Sprachkennung über das Tag für den Subtitling-Descriptor.
/// Zeilen mit Dauer löscht dvbsubenc danach selbst. `identity sync=true` gibt
/// jede Seite erst zu ihrer Zeit an den Muxer: Aus einer Datei kämen sonst alle
/// Seiten vor dem ersten Bild, mpegtsmux nähme die Untertitel-PID als PCR und
/// hielte den ganzen Strom bis zur ersten Zeile an. Zusätzlich legt `prog-map`
/// die PCR fest auf das Bild (PID 0x41), denn mpegtsmux nimmt sonst den Strom,
/// dessen Caps zuerst ankommen. Feste PIDs 0x60/0x61 für die Untertitel, damit
/// Bild und Ton ihre gewohnten PIDs behalten.
pub fn dvb_branch(cfg: &EncoderConfig, n: &str) -> Option<String> {
    let c = &cfg.captions;
    if !c.dvb.enabled {
        return None;
    }
    let lang = crate::config::iso639_2(if n.is_empty() { &c.dvb.language } else { &c.second.language });
    let size = (cfg.video.height / 16).max(14);
    Some(format!(
        "  dvbt{n}. ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 \
         ! textrender valignment=bottom halignment=center line-alignment=center font-desc={} \
         ! video/x-raw,width={},height={} ! videoconvert ! video/x-raw,format=AYUV \
         ! dvbsubenc name=dvbsub{n} ! identity sync=true ! taginject tags={} ! mux.sink_{}",
        quote(&format!("Sans Bold {size}px")),
        cfg.video.width,
        cfg.video.height,
        quote(&format!("language-code={lang}")),
        if n.is_empty() { 0x60 } else { 0x61 }
    ))
}

/// Untertitelquelle → CEA-608 im 708-cc_data-Rahmen → `cccombiner` vor dem
/// Encoder. Der Inserter hinter dem Parser schreibt sie als SEI ins Video.
/// Bei SDI hängt die Meta schon am Bild (`output-cc=true`), dann kein Zweig.
pub fn caption_branch(cfg: &EncoderConfig) -> Option<String> {
    let c = &cfg.captions;
    // Je Sprache: tttocea608 → 608 (raw); H.264/H.265 werden am kodierten
    // Ausgang zurückgelesen. Zwei Sprachen: cea608mux legt
    // die zweite auf CC3 (Feld 2).
    let second = c.second_active();
    let lang = |n: &str, src: &str, pad: &str| {
        // AV1 hat keinen 608-Inserter. Halbbilder bleiben bis zur eigenen
        // Caption-Abnahme ebenfalls beim bisherigen Text-Rücklesepfad.
        let (tap, side) = if (cfg.video.codec == Codec::Av1 || interlaced_output(cfg)) && (cfg.record.enabled || cfg.hls.enabled && !cfg.hls.dir.trim().is_empty()) {
            (
                format!("tee name=ccrt{n} ! "),
                format!(
                    "  ccrt{n}. ! queue leaky=downstream max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 \
                     ! cea608tojson name=encjson{n} unbuffered=true ! appsink name=enccc{n} sync=false async=false"
                ),
            )
        } else {
            (String::new(), String::new())
        };
        let (dvb_tap, dvb) = match dvb_branch(cfg, n) {
            Some(b) => (format!("tee name=dvbt{n} ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! "), b),
            None => (String::new(), String::new()),
        };
        format!(
            "{src} ! {dvb_tap}tttocea608 name=cc608{n} mode={} ! closedcaption/x-cea-608,format=raw,framerate={} \
             ! {tap}queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! {pad}{side}{dvb}",
            c.mode.gst_nick(),
            cfg.video.rate()
        )
    };
    let to_combiner = format!(
        "ccconverter ! closedcaption/x-cea-708,format=cc_data,framerate={} ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! ccc.caption",
        cfg.video.rate()
    );
    let tail = |src: &str| {
        if second {
            // Mux zuerst, damit die Zweige seine Pads beim Parsen finden
            format!(
                "cea608mux name=cmux ! {to_combiner}  {}  {}",
                lang("", src, "cmux.cc1"),
                // tttocea608 schreibt immer Feld 1; CC3 ist derselbe Kanal im zweiten Feld
                lang(
                    "2",
                    "appsrc name=ccin2 is-live=true format=time do-timestamp=false caps=text/x-raw,format=utf8",
                    "capssetter caps=closedcaption/x-cea-608,field=(int)1 ! cmux.cc3"
                )
            )
        } else {
            lang("", src, &to_combiner)
        }
    };
    match c.source {
        CaptionSource::File if !c.file.trim().is_empty() => {
            // Text zusätzlich abgreifen: für die Grafik und die Rückfall-Einblendung
            let tap = if cfg.graphics.burn != BurnTarget::Off {
                "tee name=cct ! queue ! ".to_string()
            } else {
                String::new()
            };
            let side = if tap.is_empty() { String::new() } else { "  cct. ! queue ! appsink name=cctext sync=true async=false".to_string() };
            let src = format!("filesrc location={} ! subparse ! text/x-raw,format=utf8 ! {tap}identity", quote(c.file.trim()));
            Some(format!("{}{side}", tail(&src)))
        }
        CaptionSource::Live | CaptionSource::Speech => Some(tail("appsrc name=ccin is-live=true format=time do-timestamp=false caps=text/x-raw,format=utf8")),
        _ => None,
    }
}

/// Einbrennen wirklich aktiv? „Nur RTMP“ ohne aktives RTMP heißt: nichts.
pub fn burn_mode(cfg: &EncoderConfig, rtmp: bool) -> BurnTarget {
    match cfg.graphics.burn {
        BurnTarget::Rtmp if !rtmp => BurnTarget::Off,
        b => b,
    }
}

/// Untertiteltext als Rückfallebene (ohne Renderer) und darüber die
/// OGraf-Grafik vom Renderer. Beide lassen Bildformat und Metadaten stehen.
pub fn burn_chain(cfg: &EncoderConfig) -> String {
    let size = (cfg.video.height / 18).max(16);
    format!(
        "textoverlay name=cctxt silent=true valignment=bottom halignment=center line-alignment=center wrap-mode=word \
         shaded-background=true font-desc={} ! overlaycomposition name=gfx",
        quote(&format!("Sans Bold {size}px"))
    )
}

/// Teil-Pipeline für RTMP: gespeist aus den Abgriffen der Haupt-Pipeline,
/// damit ein RTMP-Abbruch den SRT-Ausgang nicht mitreißt.
pub fn rtmp_description(url: &str, audio: bool) -> String {
    rtmp_with_video(url, audio, "")
}

pub fn rtmp_with_video(url: &str, audio: bool, video: &str) -> String {
    rtmp_mux(url, audio, video, Codec::H264)
}

pub fn rtmp_mux(url: &str, audio: bool, video: &str, codec: Codec) -> String {
    let sink = if url.is_empty() {
        "fakesink name=rtmpout async=false sync=false".to_owned()
    } else {
        format!("rtmp2sink name=rtmpout async=false sync=false location={}", quote(url))
    };
    let parser = match codec {
        Codec::H264 => "h264parse ! video/x-h264,stream-format=avc,alignment=au",
        Codec::H265 => "h265parse ! video/x-h265,stream-format=hvc1,alignment=au",
        Codec::Av1 => "av1parse ! video/x-av1,stream-format=obu-stream,alignment=tu",
    };
    if codec == Codec::Av1 {
        let a = if audio { "appsrc name=a is-live=true format=time ! aacparse ! audio/mpeg,mpegversion=4,stream-format=raw ! appsink name=aactap sync=false async=false" } else { "" };
        return format!("appsrc name=flvsrc is-live=true format=time caps=video/x-flv max-bytes=8000000 block=true ! {sink}  appsrc name=v is-live=true format=time ! {video}{parser} ! appsink name=av1tap sync=false async=false  {a}");
    }
    let mux = if codec == Codec::H264 { "flvmux" } else { "eflvmux video::flv-track-mode=non-multitrack" };
    let mut d = vec![
        format!("{mux} name=fm streamable=true latency=100000000 ! {sink}  appsrc name=v is-live=true format=time do-timestamp=false ! {video}{parser} ! fm.video"),
    ];
    if audio {
        d.push("appsrc name=a is-live=true format=time do-timestamp=false ! aacparse ! fm.audio".into());
    }
    d.join("  ")
}

/// Zweig hinter dem Video-Pad des TS-Demuxers.
///
/// `ts_offset_ns` zieht den bereits in SRT abgelaufenen Puffer vom
/// Ausgabezeitpunkt ab: srtsrc meldet die SRT-Latenz als Pipeline-Latenz,
/// obwohl die Pakete erst nach Ablauf dieses Puffers ankommen. Ohne Ausgleich
/// käme sie am Ausgang ein zweites Mal dazu (gemessen: +120 ms bei 120 ms SRT).
pub fn decoder_video_branch(
    codec: Codec,
    decoder: &str,
    output: OutputKind,
    device: u32,
    deck_mode: &str,
    ts_offset_ns: i64,
    captions: (bool, u32, u8),
) -> String {
    let parser = crate::caps::parser_for(codec);
    let (show, cc_line, channel) = captions;
    // CC3 liegt im zweiten Feld
    let field = if channel == 3 { 1 } else { 0 };
    let sink = match output {
        // Bildschirme zeigen progressiv: Halbbilder auflösen (progressive Ströme laufen durch)
        OutputKind::Window => format!("deinterlace method=yadif fields=all ! videoconvert ! autovideosink name=vsink sync=true async=false ts-offset={ts_offset_ns}"),
        OutputKind::Decklink => format!(
            "videoconvert ! decklinkvideosink name=vsink device-number={device} mode={} cc-line={cc_line} sync=true async=false ts-offset={ts_offset_ns}",
            if deck_mode.trim().is_empty() { "auto" } else { deck_mode.trim() }
        ),
        OutputKind::None => {
            // gemessen wird beim Zeigen (handoff), zu späte Bilder zählt `measure_luma`
            format!(
                "videoscale ! videoconvert ! video/x-raw,format=GRAY8,width=64,height=36 \
                 ! fakesink name=vsink sync=true async=false signal-handoffs=true ts-offset={ts_offset_ns}"
            )
        }
    };
    // libav dekodiert sonst im Frame-Threading und hält dafür mehrere Bilder zurück
    let dec_props = if decoder.starts_with("avdec_") { " thread-type=slice" } else { "" };
    let overlay = if show && output != OutputKind::None { format!("cea608overlay field={field} ! videoconvert ! ") } else { String::new() };
    let extractor = cc_extractor(codec);
    format!(
        "queue name=vq max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 ! {parser} ! tee name=pt  \
         pt. ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 ! {decoder} name=vdec{dec_props} \
         ! videoconvert name=vconv ! tee name=dt  \
         pt. ! queue leaky=downstream max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! {extractor} \
         ! ccconverter ! closedcaption/x-cea-608,format=raw,field={field} ! cea608tojson name=ccjson unbuffered=true ! appsink name=ccsink sync=false async=false max-buffers=20 drop=true  \
         dt. ! queue max-size-buffers=2 max-size-bytes=0 max-size-time=0 ! {overlay}{sink}  \
         dt. ! queue leaky=downstream max-size-buffers=1 max-size-bytes=0 max-size-time=0 \
         ! videorate drop-only=true max-rate=2 ! videoscale ! videoconvert ! video/x-raw,width=480,pixel-aspect-ratio=1/1 \
         ! jpegenc quality=70 ! appsink name=preview sync=false async=false max-buffers=1 drop=true"
    )
}

pub fn decoder_audio_branch(output: OutputKind, audio: bool, device: u32, ts_offset_ns: i64) -> String {
    let sink = match (audio, output) {
        (false, _) | (_, OutputKind::None) => "fakesink sync=true async=false".to_string(),
        (true, OutputKind::Window) => format!("autoaudiosink sync=true async=false ts-offset={ts_offset_ns}"),
        (true, OutputKind::Decklink) => format!("decklinkaudiosink device-number={device} sync=true async=false ts-offset={ts_offset_ns}"),
    };
    format!(
        "queue max-size-buffers=0 max-size-bytes=0 max-size-time=1000000000 ! aacparse ! avdec_aac \
         ! audioconvert ! ebur128level name=lvl0 interval=500000000 ! audioconvert ! audioresample ! {sink}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::*;

    fn parts<'a>(input: &'a ResolvedInput) -> EncoderParts<'a> {
        EncoderParts { input, encoder: "x264enc", aac: Some("avenc_aac"), image_ok: false, rtmp: false, record: None }
    }

    #[test]
    fn recording_reads_back_608_for_subtitle_files() {
        let mut cfg = EncoderConfig::default();
        cfg.captions.source = CaptionSource::Live;
        assert!(!encoder_description(&cfg, &parts(&ResolvedInput::Test)).contains("encjson"));
        cfg.record.enabled = true;
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        assert!(d.contains("ve. ! queue leaky=downstream") && d.contains(&format!("h264ccextractor ! ccconverter ! closedcaption/x-cea-608,format=raw,field=0,framerate={}", cfg.video.rate())), "{d}");
        assert!(!d.contains("tee name=ccrt"), "{d}");
        assert!(d.contains("cea608tojson name=encjson unbuffered=true ! appsink name=enccc"));
        cfg.video.fps = 60;
        cfg.video.ntsc = true;
        let ntsc = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        assert!(ntsc.contains("field=0,framerate=60000/1001"));
        cfg.video.interlaced = true;
        let interlaced = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        assert!(interlaced.contains("tee name=ccrt"));
        assert!(!interlaced.contains("h264ccextractor ! ccconverter"));
    }

    #[test]
    fn clear_speech_track_leaves_main_track_untouched() {
        let mut cfg = EncoderConfig::default();
        cfg.audio.tracks = vec![crate::audio::AudioTrack::default()];
        let main = |d: &str| {
            let a = d.find("audioconvert name=amx0").unwrap();
            d[a..a + d[a..].find("! mux.").unwrap()].to_string()
        };
        let before = main(&encoder_description(&cfg, &parts(&ResolvedInput::Test)));
        let mut cs = crate::audio::AudioTrack { name: "Klare Sprache".into(), ..Default::default() };
        cs.clear_speech.enabled = true;
        cs.leveler.enabled = true;
        cfg.audio.tracks.push(cs);
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        assert_eq!(main(&d), before, "Hauptspur verändert");
        assert!(!before.contains("lzclearspeech"));
        let (c, lev) = (d.find("lzclearspeech name=cs1").unwrap(), d.find("lzloudness name=lev1").unwrap());
        assert!(c < lev, "{d}");
        assert!(d.contains("audiobuffersplit output-buffer-duration=1/100 ! lzclearspeech"));
    }

    #[test]
    fn plugins_sit_before_leveler_and_meter() {
        let mut cfg = EncoderConfig::default();
        let mut t = crate::audio::AudioTrack::default();
        t.leveler.enabled = true;
        t.plugins = vec![
            crate::plugin::PluginConfig { enabled: true, path: "/a.vst3".into(), ..Default::default() },
            crate::plugin::PluginConfig { enabled: false, path: "/b.vst3".into(), ..Default::default() },
            crate::plugin::PluginConfig { enabled: true, path: "/c.vst3".into(), ..Default::default() },
        ];
        cfg.audio.tracks = vec![t];
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        let (a, c, lev, lvl) = (d.find("lzplugin name=plug0_0").unwrap(), d.find("lzplugin name=plug0_2").unwrap(), d.find("lzloudness name=lev0").unwrap(), d.find("ebur128level name=lvl0").unwrap());
        assert!(a < c && c < lev && lev < lvl, "{d}");
        assert!(!d.contains("plug0_1"));
    }

    #[test]
    fn uvc_input() {
        let cfg = EncoderConfig::default();
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Uvc { index: 1, audio: true }));
        let src = if cfg!(target_os = "macos") { "avfvideosrc name=capsrc device-index=1" } else { "v4l2src name=capsrc device=/dev/video1" };
        assert!(d.contains(src), "{d}");
        assert!(d.contains("autoaudiosrc name=capasrc"), "{d}");
        assert!(d.contains("deinterlace method=yadif fields=all tff=auto mode=auto"));
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Uvc { index: 0, audio: false }));
        assert!(d.contains("audiotestsrc name=capasrc is-live=true wave=silence"), "{d}");
        assert_eq!(ResolvedInput::Uvc { index: 2, audio: true }.label(), "USB-Video (UVC) Nr. 2");
    }

    #[test]
    fn encoder_options_in_pipeline() {
        let mut cfg = EncoderConfig::default();
        let d = encoder_description(&cfg, &parts(&ResolvedInput::File { path: "/x.mp4".into() }));
        assert!(d.contains("deinterlace method=yadif fields=all tff=auto mode=auto"), "{d}");
        assert!(!d.contains("profile="));
        cfg.video.deinterlace = Deinterlace::Greedyh;
        cfg.video.input_field_order = crate::config::FieldOrder::Bff;
        cfg.video.deinterlace_force = true;
        cfg.video.profile = "high".into();
        cfg.video.level = "4.2".into();
        let d = encoder_description(&cfg, &parts(&ResolvedInput::File { path: "/x.mp4".into() }));
        assert!(d.contains("deinterlace method=greedyh fields=all tff=bff mode=interlaced"), "{d}");
        assert!(d.contains("name=venc ! video/x-h264,profile=high,level=(string)4.2 ! h264parse"), "{d}");
        cfg.video.interlaced = true;
        let mut c = crate::config::Config { encoder: cfg, ..Default::default() };
        c.normalize();
        let d = encoder_description(&c.encoder, &parts(&ResolvedInput::File { path: "/x.mp4".into() }));
        assert!(d.contains("! interlace field-pattern=1:1 top-field-first=true ! video/x-raw,interlace-mode=interleaved,field-order=top-field-first ! "), "{d}");
        c.encoder.video.output_field_order = crate::config::OutputFieldOrder::Bff;
        assert!(interlace_chain(&c.encoder).contains("top-field-first=false ! video/x-raw,interlace-mode=interleaved,field-order=bottom-field-first"));
        assert_eq!(c.encoder.video.gop_frames(), 25, "GOP in Bildern, nicht Halbbildern");
    }

    #[test]
    fn test_input_pipeline_has_all_stages() {
        let cfg = EncoderConfig::default();
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        for needle in [
            "videotestsrc name=testsrc",
            "valve name=sigv",
            "fallbackswitch name=vsw",
            "vsw.sink_1",
            "x264enc name=venc",
            "h264parse config-interval=-1",
            "lztsmux name=mux headroom=120",
            "srtsink name=srtout uri=\"srt://:9000?mode=listener\" latency=120",
            "fallbackswitch name=asw",
            "avenc_aac name=aenc0 bitrate=192000",
            "appsink name=preview",
            "framerate=50/1",
            "width=1920,height=1080",
        ] {
            assert!(d.contains(needle), "fehlt: {needle}\n{d}");
        }
        assert!(!d.contains("decklink"));
        assert!(!d.contains("rtmp_v"));
    }

    #[test]
    fn decklink_input_and_timeout() {
        let mut cfg = EncoderConfig::default();
        cfg.standby.timeout_ms = 300;
        let input = ResolvedInput::Decklink { device: 1, connection: "sdi" };
        let d = encoder_description(&cfg, &parts(&input));
        assert!(d.contains("decklinkvideosrc name=capsrc device-number=1 connection=sdi mode=auto drop-no-signal-frames=true"));
        assert!(d.contains("decklinkaudiosrc name=capasrc device-number=1"));
        assert!(d.contains("timeout=300000000"));
        assert!(d.contains("max-duplication-time"));
    }

    #[test]
    fn uhd_output_upscales_hd_test_source() {
        let mut cfg = EncoderConfig::default();
        cfg.video.width = 3840;
        cfg.video.height = 2160;
        assert_eq!(test_source_size(&cfg), (1920, 1080));
        let d = primary_video(&cfg, &ResolvedInput::Test);
        assert!(d.contains("width=1920,height=1080"));
        assert!(d.contains("method=lanczos envelope=3"));
        assert!(d.contains("width=3840,height=2160"));
        cfg.video.scale_quality = ScaleQuality::Fast;
        assert!(primary_video(&cfg, &ResolvedInput::Test).contains("method=bilinear"));
        // gleiche Größe: kein Skalierer im Testbildweg
        let cfg = EncoderConfig::default();
        assert!(!primary_video(&cfg, &ResolvedInput::Test).contains("videoscale"));
    }

    #[test]
    fn print_default_description() {
        let cfg = EncoderConfig::default();
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        if std::env::var("LZS_PRINT").is_ok() {
            println!("{d}");
        }
        crate::latency::ensure_init();
        gstreamer::parse::launch(&d).map(|_| ()).unwrap_or_else(|e| panic!("{e}\n{d}"));
    }

    #[test]
    fn caption_sources() {
        let mut cfg = EncoderConfig::default();
        let input = ResolvedInput::Test;
        assert!(!encoder_description(&cfg, &parts(&input)).contains("cccombiner"));
        cfg.captions.source = CaptionSource::File;
        cfg.captions.file = "/tmp/a.srt".into();
        let d = encoder_description(&cfg, &parts(&input));
        assert!(d.contains("! cccombiner name=ccc ! tee name=vt"));
        assert!(d.contains("h264parse config-interval=-1 ! h264ccinserter name=ccins"));
        assert!(d.contains("subparse") && d.contains("framerate=50/1"));
        cfg.captions.source = CaptionSource::Live;
        cfg.captions.mode = crate::config::CaptionMode::RollUp2;
        let d = encoder_description(&cfg, &parts(&input));
        assert!(d.contains("appsrc name=ccin") && d.contains("mode=roll-up2"));
        cfg.captions.source = CaptionSource::Speech;
        let d = encoder_description(&cfg, &parts(&input));
        assert!(d.contains("tee name=araw0") && d.contains("appsink name=asr_tap") && d.contains("rate=16000"));
        cfg.captions.source = CaptionSource::Sdi;
        let deck = ResolvedInput::Decklink { device: 0, connection: "sdi" };
        let d = encoder_description(&cfg, &parts(&deck));
        assert!(d.contains("output-cc=true") && d.contains("ccinserter") && !d.contains("cccombiner"));
    }

    #[test]
    fn dvb_subtitles_branch() {
        let mut cfg = EncoderConfig::default();
        let input = ResolvedInput::Test;
        cfg.captions.source = CaptionSource::Live;
        assert!(!encoder_description(&cfg, &parts(&input)).contains("dvbsubenc"));
        cfg.captions.dvb.enabled = true;
        cfg.captions.dvb.language = "de".into();
        let d = encoder_description(&cfg, &parts(&input));
        assert!(d.contains("appsrc name=ccin") && d.contains("tee name=dvbt ! queue"), "{d}");
        assert!(d.contains("! mux.sink_65") && d.contains("PCR_1=(string)sink_65"), "{d}");
        assert!(d.contains("dvbsubenc name=dvbsub ! identity sync=true ! taginject tags=\"language-code=deu\" ! mux.sink_96"), "{d}");
        // zweite Sprache bekommt eine eigene DVB-Spur
        cfg.captions.source = CaptionSource::Speech;
        cfg.captions.second.enabled = true;
        cfg.captions.second.language = "eng".into();
        let d = encoder_description(&cfg, &parts(&input));
        assert!(d.contains("dvbsubenc name=dvbsub2 ! identity sync=true ! taginject tags=\"language-code=eng\""), "{d}");
        assert_eq!(crate::config::iso639_2("EN"), "eng");
        assert_eq!(crate::config::iso639_2("xx1"), "und");
    }

    #[test]
    fn st2038_branch_and_timecode() {
        let mut cfg = EncoderConfig::default();
        let input = ResolvedInput::Test;
        let d = encoder_description(&cfg, &parts(&input));
        assert!(!d.contains("ancsrc") && !d.contains("timecodestamper") && !d.contains("prog-map"));
        cfg.anc.st2038 = true;
        cfg.anc.stamp_timecode = true;
        let d = encoder_description(&cfg, &parts(&input));
        assert!(d.contains("timecodestamper name=tcs set=keep source=rtc ! tee name=vt"), "{d}");
        assert!(d.contains("caps=meta/x-st-2038,alignment=line") && d.contains("! mux.sink_98"), "{d}");
        assert!(d.contains("! mux.sink_65") && d.contains("PCR_1=(string)sink_65"), "{d}");
        let deck = ResolvedInput::Decklink { device: 0, connection: "sdi" };
        assert!(encoder_description(&cfg, &parts(&deck)).contains("output-afd-bar=true"));
        assert!(!d.contains("scte-35-pid"));
        cfg.anc.scte35 = true;
        assert!(encoder_description(&cfg, &parts(&input)).contains("mpegtsmux name=mux alignment=7 pcr-interval=1800 scte-35-pid=502"));
    }

    #[test]
    fn rist_output_broadcasts_over_all_paths() {
        use crate::config::{ExtraOutput, OutputType};
        let cfg = EncoderConfig {
            outputs: vec![ExtraOutput { kind: OutputType::Rist, host: "10.0.0.1".into(), port: 5004, rist_paths: "10.1.0.1:5004".into(), ..Default::default() }],
            ..Default::default()
        };
        let d = ts_outputs(&cfg).join("  ");
        assert!(d.contains("rtpmp2tpay ! ristsink name=out0 bonding-addresses=\"10.0.0.1:5004,10.1.0.1:5004\" bonding-method=broadcast sender-buffer=1000"), "{d}");
    }

    #[test]
    fn own_muxer_unless_mpegtsmux_features() {
        use crate::config::TsMuxer;
        let mut cfg = EncoderConfig::default();
        cfg.srt.latency_ms = 40;
        cfg.ts.cbr_kbps = 12000;
        cfg.ts.pace = true;
        cfg.ts.delay_ms = 90;
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        assert!(d.contains("lztsmux name=mux headroom=40 delay=90 bitrate=12000000 ! tee name=tsout"), "{d}");
        assert!(d.contains("srtsink name=srtout") && d.contains("async=false sync=false"), "der Mux taktet selbst: {d}");
        // SCTE-35 kann nur mpegtsmux
        cfg.anc.scte35 = true;
        assert!(encoder_description(&cfg, &parts(&ResolvedInput::Test)).contains("mpegtsmux name=mux"));
        cfg.ts.muxer = TsMuxer::Lz;
        assert!(crate::config::Config { encoder: cfg.clone(), ..Default::default() }.hints().iter().any(|h| h.text.contains("SCTE-35 schreibt nur mpegtsmux")));
        cfg.anc.scte35 = false;
        cfg.ts.muxer = TsMuxer::Mpegtsmux;
        assert!(encoder_description(&cfg, &parts(&ResolvedInput::Test)).contains("mpegtsmux name=mux"));
        // längste SRT-Latenz aller Ausgänge geht in den Spielraum
        cfg.ts.muxer = TsMuxer::Auto;
        cfg.outputs.push(crate::config::ExtraOutput { enabled: true, kind: OutputType::Srt, srt: crate::config::SrtConfig { latency_ms: 300, ..Default::default() }, ..Default::default() });
        assert!(lztsmux_description(&cfg).starts_with("lztsmux name=mux headroom=300"));
    }

    #[test]
    fn cbr_and_pcr_pacing() {
        let mut cfg = EncoderConfig::default();
        cfg.ts.muxer = crate::config::TsMuxer::Mpegtsmux;
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        assert!(d.contains("pcr-interval=1800 ! tee name=tsout") && d.contains("srtsink name=srtout") && d.contains("async=false sync=false"));
        cfg.ts.cbr_kbps = 12000;
        cfg.ts.pace = true;
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        assert!(d.contains("mpegtsmux name=mux alignment=7 pcr-interval=1800 bitrate=12000000"), "{d}");
        assert!(d.contains("wait-for-connection=false async=false sync=true"), "{d}");
        assert!(crate::config::Config { encoder: cfg.clone(), ..Default::default() }.hints().iter().all(|h| !h.text.contains("TS-Rate")));
        cfg.ts.cbr_kbps = 6000;
        assert!(crate::config::Config { encoder: cfg, ..Default::default() }.hints().iter().any(|h| h.text.contains("TS-Rate")));
    }

    #[test]
    fn burn_modes() {
        let mut cfg = EncoderConfig::default();
        let input = ResolvedInput::Test;
        cfg.graphics.burn = BurnTarget::All;
        let d = encoder_description(&cfg, &parts(&input));
        assert!(d.contains("overlaycomposition name=gfx ! tee name=vb"));
        assert!(d.contains("vb. ! queue max-size-buffers=3 max-size-bytes=0 max-size-time=0 ! x264enc name=venc"));
        assert!(d.contains("vb. ! queue leaky=downstream max-size-buffers=1"), "Vorschau zeigt das eingebrannte Bild");
        cfg.graphics.burn = BurnTarget::Rtmp;
        let d = encoder_description(&cfg, &parts(&input));
        assert!(!d.contains("venc2"), "ohne RTMP kein zweiter Encoder");
        let p = EncoderParts { rtmp: true, ..parts(&input) };
        let d = encoder_description(&cfg, &p);
        assert!(d.contains("x264enc name=venc2") && d.contains("appsink name=rtmp_v"));
        assert!(d.contains("vt. ! queue name=vencq max-size-buffers=3 max-size-bytes=0 max-size-time=0 ! x264enc name=venc"), "SRT bleibt sauber");
    }

    #[test]
    fn crop_only_when_set() {
        let mut cfg = EncoderConfig::default();
        assert_eq!(crop(&cfg), "");
        cfg.input.crop = [0, 0, 240, 240];
        assert_eq!(crop(&cfg), " ! videocrop top=0 bottom=0 left=240 right=240");
        let d = primary_video(&cfg, &ResolvedInput::Test);
        assert!(d.contains("videocrop") && d.contains("videoscale"));
    }

    #[test]
    fn audio_off_removes_audio_branch() {
        let mut cfg = EncoderConfig::default();
        cfg.audio.enabled = false;
        let d = encoder_description(&cfg, &parts(&ResolvedInput::Test));
        assert!(!d.contains("asw"));
        assert!(!d.contains("aenc"));
    }

    #[test]
    fn h265_uses_h265parse() {
        let mut cfg = EncoderConfig::default();
        cfg.video.codec = Codec::H265;
        let input = ResolvedInput::Test;
        let p = EncoderParts { encoder: "x265enc", ..parts(&input) };
        let d = encoder_description(&cfg, &p);
        assert!(d.contains("x265enc name=venc ! h265parse"));
    }

    #[test]
    fn youtube_has_no_srt_listener() {
        let mut cfg = EncoderConfig::default();
        cfg.rtmp.enabled = true;
        cfg.rtmp.skip_srt = true;
        cfg.rtmp.url = "rtmps://a.rtmps.youtube.com/live2/demo".into();
        let d = ts_outputs(&cfg).join(" ");
        assert!(!d.contains("srtsink") && d.contains("tscounter"));
    }

    #[test]
    fn rtmp_taps_only_when_active() {
        let mut cfg = EncoderConfig::default();
        cfg.rtmp.enabled = true;
        assert!(!rtmp_active(&cfg), "ohne URL kein RTMP");
        cfg.rtmp.url = "rtmp://example.invalid/live/key".into();
        assert!(rtmp_active(&cfg));
        let input = ResolvedInput::Test;
        let p = EncoderParts { rtmp: true, ..parts(&input) };
        let d = encoder_description(&cfg, &p);
        assert!(d.contains("appsink name=rtmp_v") && d.contains("appsink name=rtmp_a"));
        cfg.video.codec = Codec::H265;
        assert!(rtmp_active(&cfg));
        let r = rtmp_description("rtmp://example.invalid/live/key", true);
        assert!(r.contains("flvmux name=fm") && r.contains("appsrc name=a"));
    }

    #[test]
    fn standby_variants_and_quoting() {
        let mut cfg = EncoderConfig::default();
        cfg.standby.text = "Bitte \"warten\"".into();
        assert!(standby_video(&cfg, false).contains("text=\"Bitte \\\"warten\\\"\""));
        cfg.standby.pattern = StandbyPattern::Black;
        assert!(standby_video(&cfg, false).contains("pattern=black"));
        cfg.standby.pattern = StandbyPattern::Image;
        cfg.standby.image_path = "/tmp/standbild.png".into();
        assert!(standby_video(&cfg, true).contains("imagefreeze is-live=true"));
        // fehlende Datei -> Balken statt Absturz
        assert!(standby_video(&cfg, false).contains("pattern=smpte"));
    }

    #[test]
    fn decoder_branches() {
        let v = decoder_video_branch(Codec::H264, "vtdec_hw", OutputKind::Decklink, 0, "1080p50", -120_000_000, (true, 9, 1));
        assert!(v.contains("cc-line=9") && v.contains("cea608overlay") && v.contains("h264ccextractor"));
        assert!(v.contains("ts-offset=-120000000"));
        assert!(v.contains("h264parse ! tee name=pt") && v.contains("vtdec_hw name=vdec"));
        assert!(v.contains("decklinkvideosink name=vsink device-number=0 mode=1080p50"));
        let v = decoder_video_branch(Codec::H265, "avdec_h265", OutputKind::None, 0, "", 0, (true, 0, 3));
        assert!(v.contains("h265ccextractor") && !v.contains("cea608overlay"));
        assert!(v.contains("thread-type=slice"));
        assert!(v.contains("GRAY8") && v.contains("h265parse"));
        assert!(decoder_audio_branch(OutputKind::Window, false, 0, 0).contains("fakesink"));
        assert!(decoder_audio_branch(OutputKind::Window, true, 0, 0).contains("autoaudiosink"));
    }

    #[test]
    fn srt_to_multicast_gateway_without_transcoding() {
        let mut cfg = EncoderConfig::default();
        cfg.outputs.push(crate::config::ExtraOutput {
            enabled: true, kind: crate::config::OutputType::Udp, host: "239.10.0.1".into(), port: 5000, ttl: 8, multicast_iface: "en0".into(),
            ..Default::default()
        });
        let d = passthrough_description(&cfg, InputKind::Srt, "srt://:9100?mode=listener&latency=200");
        assert!(d.starts_with("srtsrc name=netsrc") && d.contains("tsparse") && d.contains("tee name=tsout"), "{d}");
        assert!(d.contains("udpsink name=out0 host=\"239.10.0.1\" port=5000 ttl-mc=8 multicast-iface=\"en0\""), "{d}");
        assert!(!d.contains("x264enc") && !d.contains("decodebin") && !d.contains("fallbacksrc"), "{d}");
    }

    #[test]
    fn network_input_transcode_and_passthrough() {
        let cfg = EncoderConfig::default();
        let net = ResolvedInput::Net { kind: InputKind::Srt, uri: "srt://:9100?mode=listener&latency=120".into(), label: "SRT".into(), passthrough: false };
        let d = encoder_description(&cfg, &parts(&net));
        assert!(d.contains("fallbacksrc name=netsrc") && d.contains("enable-dummy=false restart-on-eos=true"), "{d}");
        assert!(d.contains("netsrc.video_0") && d.contains("fallbackswitch"), "{d}");
        assert!(d.contains("netsrc.audio_0"), "{d}");
        assert!(d.contains("x264enc"));

        let p = passthrough_description(&cfg, InputKind::Srt, "srt://:9100?mode=listener");
        assert!(p.starts_with("srtsrc name=netsrc") && p.contains("keep-listening=true auto-reconnect=true"), "{p}");
        assert!(p.contains("tsparse") && p.contains("srtsink name=srtout"), "{p}");
        assert!(!p.contains("x264enc") && !p.contains("decodebin") && !p.contains("fallbacksrc"), "{p}");
        let p = passthrough_description(&cfg, InputKind::Udp, "udp://239.1.2.3:1234");
        assert!(p.contains("udpsrc name=netsrc uri=\"udp://239.1.2.3:1234\"") && p.contains("video/mpegts"), "{p}");
        let p = passthrough_description(&cfg, InputKind::Rtp, "rtp://0.0.0.0:5004");
        assert!(p.contains("uri=\"udp://0.0.0.0:5004\"") && p.contains("rtpmp2tdepay"), "{p}");
        let p = passthrough_description(&cfg, InputKind::Rtmp, "rtmp://example.org/live/key");
        assert!(p.contains("rtmp2src name=netsrc") && p.contains("flvdemux") && p.contains("mpegtsmux name=pmux"), "{p}");
    }
}

#[test]
fn youtube_profiles_and_backup() {
    gstreamer::init().unwrap();
    let mut c = EncoderConfig::default();
    c.rtmp.enabled=true;
    c.rtmp.url="rtmps://a.rtmps.youtube.com/live2/demo".into();
    c.rtmp.backup=true;
    c.rtmp.skip_srt=true;
    c.video.bitrate_kbps=14000;
    c.video.fps=60;
    c.video.ntsc=true;
    c.video.gop_ms=2000;
    assert_eq!(output_error(&c),None);
    assert_eq!(c.rtmp.backup_target().as_deref(),Some("rtmps://b.rtmps.youtube.com:443/live2?backup=1/demo"));
    let input=ResolvedInput::Test;
    let desc=encoder_description(&c,&EncoderParts{input:&input,encoder:"x264enc",aac:Some("avenc_aac"),image_ok:false,rtmp:true,record:None});
    assert!(desc.contains("framerate=60000/1001") && desc.contains("name=backup_v") && desc.contains("name=backup_a"));
    if crate::caps::element_available("fallbackswitch") && crate::caps::element_available("x264enc") && crate::caps::element_available("avenc_aac") {
        crate::tsmux::register();
        crate::lzloudness::register();
        gstreamer::parse::launch(&desc).unwrap();
    }
    for (width,height,min) in [(1280,720,3000),(1920,1080,6000),(2560,1440,8000),(3840,2160,14000)] {
        c.video.width=width;c.video.height=height;
        c.video.bitrate_kbps=min-1;
        assert!(output_error(&c).is_some());
        c.video.bitrate_kbps=min;
        assert_eq!(output_error(&c),None);
    }
    c.video.transfer=crate::config::Transfer::Hlg;
    assert!(output_error(&c).is_some());
    c.rtmp.enabled=false;
    assert_eq!(output_error(&c),None);
}
#[test]
fn youtube_hls_muxes_one_rendition(){
    gstreamer::init().unwrap();
    let mut c=EncoderConfig::default();
    c.video.gop_ms=2000;c.video.bitrate_kbps=14000;
    c.hls.enabled=true;c.hls.abr=false;c.hls.playlist_length=5;
    c.hls.upload_url="https://a.upload.youtube.com/http_upload_hls?cid=demo&copy=0&file=".into();
    c.hls.dir="/tmp/test".into();
    assert_eq!(output_error(&c),None);
    let b=crate::hls::branches(&c);
    assert_eq!(b.len(),2);
    assert!(b[0].contains("hlsv.video") && b[1].contains("hlsv.audio"));
    assert_eq!(crate::hls::rendition_names(&c),["v"]);
    c.hls.abr=true;
    assert!(output_error(&c).is_some());
}
