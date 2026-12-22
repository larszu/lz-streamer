//! Was dieser Rechner kann: Encoder, Decoder, Ein- und Ausgänge.
//! Hardware zuerst, Software als Rückfallebene.

use crate::config::Codec;
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct EncoderInfo {
    pub factory: &'static str,
    pub label: &'static str,
    pub hardware: bool,
}

const fn enc(factory: &'static str, label: &'static str, hardware: bool) -> EncoderInfo {
    EncoderInfo { factory, label, hardware }
}

/// Reihenfolge = Vorrang bei „Automatisch“.
pub const H264_ENCODERS: &[EncoderInfo] = &[
    enc("vtenc_h264_hw", "Apple VideoToolbox (Hardware)", true),
    enc("nvh264enc", "NVIDIA NVENC", true),
    enc("amfh264enc", "AMD AMF", true),
    enc("vah264enc", "VA-API (Intel/AMD)", true),
    enc("qsvh264enc", "Intel Quick Sync", true),
    enc("vaapih264enc", "VA-API (alt)", true),
    enc("mfh264enc", "Windows Media Foundation", true),
    enc("x264enc", "x264 (Software)", false),
    // Die Installer bringen x264 (GPL) nicht mit; OpenH264 (BSD) ist dort die Software-Rückfallebene.
    enc("openh264enc", "OpenH264 (Software)", false),
];

pub const H265_ENCODERS: &[EncoderInfo] = &[
    enc("vtenc_h265_hw", "Apple VideoToolbox (Hardware)", true),
    enc("nvh265enc", "NVIDIA NVENC", true),
    enc("amfh265enc", "AMD AMF", true),
    enc("vah265enc", "VA-API (Intel/AMD)", true),
    enc("qsvh265enc", "Intel Quick Sync", true),
    enc("vaapih265enc", "VA-API (alt)", true),
    enc("mfh265enc", "Windows Media Foundation", true),
    enc("x265enc", "x265 (Software)", false),
];

pub const AV1_ENCODERS: &[EncoderInfo] = &[
    enc("nvav1enc", "NVIDIA NVENC", true),
    enc("qsvav1enc", "Intel Quick Sync", true),
    enc("amfav1enc", "AMD AMF", true),
    enc("vaav1enc", "VA-API (Intel/AMD)", true),
    enc("av1enc", "AV1 (Software)", false),
];

pub fn encoders(codec: Codec) -> &'static [EncoderInfo] {
    match codec {
        Codec::H264 => H264_ENCODERS,
        Codec::H265 => H265_ENCODERS,
        Codec::Av1 => AV1_ENCODERS,
    }
}

pub fn encoder_info(factory: &str) -> Option<EncoderInfo> {
    H264_ENCODERS.iter().chain(H265_ENCODERS).chain(AV1_ENCODERS).find(|e| e.factory == factory).copied()
}

pub fn element_available(factory: &str) -> bool {
    gstreamer::ElementFactory::find(factory).is_some()
}

/// Kandidaten in Versuchsreihenfolge. Ein ausdrücklich gewählter Encoder
/// kommt zuerst, die übrigen bleiben als Rückfallebene dahinter.
pub fn encoder_candidates_with(codec: Codec, choice: &str, available: impl Fn(&str) -> bool) -> Vec<EncoderInfo> {
    let all = encoders(codec);
    let mut out: Vec<EncoderInfo> = Vec::new();
    if choice != "auto" {
        if let Some(e) = all.iter().find(|e| e.factory == choice) {
            if available(e.factory) {
                out.push(*e);
            }
        }
    }
    for e in all {
        if !out.contains(e) && available(e.factory) {
            out.push(*e);
        }
    }
    out
}

/// YouTube requires at least two tile columns at UHD. libaom's property
/// uses log2, whereas VA exposes the actual count. Don't guess for drivers
/// that expose no tile configuration.
pub fn av1_tiles(factory: &str) -> Option<(&'static str, u32)> {
    match factory {
        "av1enc" => Some(("tile-columns", 1)),
        "vaav1enc" => Some(("num-tile-cols", 2)),
        _ => None,
    }
}

pub fn av1_uhd(factory: &str) -> bool {
    use gstreamer::prelude::*;
    let Some((key, _)) = av1_tiles(factory) else { return false };
    gstreamer::ElementFactory::make(factory).build().is_ok_and(|e| e.has_property(key))
}

pub fn encoder_candidates(codec: Codec, choice: &str) -> Vec<EncoderInfo> {
    encoder_candidates_with(codec, choice, element_available)
}

/// Latenzarme CBR-Voreinstellungen je Encoder: keine B-Frames, kurzes GOP,
/// kein Lookahead. Eigenschaften, die ein Element (in einer anderen
/// GStreamer-Version) nicht kennt, werden beim Setzen übersprungen.
pub fn encoder_props(factory: &str, bitrate_kbps: u32, gop_frames: u32) -> Vec<(&'static str, String)> {
    let b = bitrate_kbps.to_string();
    let g = gop_frames.to_string();
    let p = |k: &'static str, v: &str| (k, v.to_string());
    match factory {
        "vtenc_h264_hw" | "vtenc_h265_hw" | "vtenc_h264" | "vtenc_h265" => vec![
            p("realtime", "true"),
            p("allow-frame-reordering", "false"),
            p("rate-control", "cbr"),
            p("bitrate", &b),
            p("max-keyframe-interval", &g),
        ],
        "amfh264enc" | "amfh265enc" | "amfav1enc" => vec![
            p("usage", "low-latency"), p("rate-control", "cbr"), p("b-frames", "0"), p("max-b-frames", "0"), p("bitrate", &b), p("gop-size", &g),
        ],
        "av1enc" => vec![
            p("usage-profile", "realtime"), p("cpu-used", "8"), p("lag-in-frames", "0"),
            p("threads", "8"), p("row-mt", "true"), p("end-usage", "cbr"),
            // GStreamer 1.28 defaults both bounds to zero. Give CBR room to adjust.
            p("min-quantizer", "2"), p("max-quantizer", "63"),
            p("target-bitrate", &b), p("keyframe-max-dist", &g),
        ],
        "nvh264enc" | "nvh265enc" | "nvav1enc" => vec![
            p("preset", "p2"),
            p("tune", "ultra-low-latency"),
            p("rc-mode", "cbr"),
            p("bitrate", &b),
            p("gop-size", &g),
            p("bframes", "0"),
            p("zerolatency", "true"),
            p("rc-lookahead", "0"),
        ],
        "vah264enc" | "vah265enc" | "vaav1enc" => vec![
            p("rate-control", "cbr"),
            p("bitrate", &b),
            p("key-int-max", &g),
            p("b-frames", "0"),
            p("target-usage", "6"),
        ],
        "vaapih264enc" | "vaapih265enc" => vec![
            p("rate-control", "cbr"),
            p("bitrate", &b),
            p("keyframe-period", &g),
            p("max-bframes", "0"),
        ],
        "qsvh264enc" | "qsvh265enc" | "qsvav1enc" => vec![
            p("rate-control", "cbr"),
            p("bitrate", &b),
            p("gop-size", &g),
            p("b-frames", "0"),
            p("target-usage", "7"),
        ],
        "mfh264enc" | "mfh265enc" => vec![
            p("rc-mode", "cbr"),
            p("bitrate", &b),
            p("gop-size", &g),
            p("bframes", "0"),
            p("low-latency", "true"),
        ],
        // OpenH264 rechnet in bit/s, alle anderen in kbit/s.
        "openh264enc" => vec![
            p("usage-type", "camera"),
            p("rate-control", "bitrate"),
            p("bitrate", &(u64::from(bitrate_kbps) * 1000).to_string()),
            p("gop-size", &g),
            p("complexity", "low"),
        ],
        "x264enc" => vec![
            p("tune", "zerolatency"),
            p("speed-preset", "veryfast"),
            p("bitrate", &b),
            p("key-int-max", &g),
            p("bframes", "0"),
            p("vbv-buf-capacity", "500"),
            p("option-string", "nal-hrd=cbr:force-cfr=1"),
        ],
        "x265enc" => vec![
            p("tune", "zerolatency"),
            p("speed-preset", "veryfast"),
            p("bitrate", &b),
            p("key-int-max", &g),
            p("option-string", "bframes=0"),
        ],
        _ => vec![p("bitrate", &b)],
    }
}

/// Zusätzliche Encoder-Einstellungen aus den Encoder-Optionen (nach `encoder_props` setzen).
pub fn option_props(factory: &str, v: &crate::config::VideoConfig) -> Vec<(&'static str, String)> {
    use crate::config::Entropy;
    let b = v.bframes.to_string();
    let p = |k: &'static str, v: String| (k, v);
    let mut out = Vec::new();
    if v.bframes > 0 {
        match factory {
            "vtenc_h264_hw" | "vtenc_h265_hw" | "vtenc_h264" | "vtenc_h265" => out.push(p("allow-frame-reordering", "true".into())),
            "nvh264enc" | "nvh265enc" => out.push(p("bframes", b.clone())),
            "vah264enc" | "vah265enc" | "qsvh264enc" | "qsvh265enc" => out.push(p("b-frames", b.clone())),
            "vaapih264enc" | "vaapih265enc" => out.push(p("max-bframes", b.clone())),
            "x264enc" => out.push(p("bframes", b.clone())),
            "x265enc" => out.push(p("option-string", format!("bframes={b}"))),
            _ => {}
        }
    }
    if factory == "x264enc" {
        match v.entropy {
            Entropy::Cabac => out.push(p("cabac", "true".into())),
            Entropy::Cavlc => out.push(p("cabac", "false".into())),
            Entropy::Auto => {}
        }
        if v.interlaced {
            out.push(p("interlaced", "true".into()));
        }
        // zerolatency schaltet B-Frames ab; mit B-Frames nur die übrigen Latenz-Einstellungen
        if v.bframes > 0 {
            out.push(p("tune", "fastdecode".into()));
        }
    }
    out
}

/// Freie Zusatzparameter `name=wert name=wert` zerlegen.
pub fn extra_props(s: &str) -> Vec<(String, String)> {
    s.split_whitespace().filter_map(|kv| kv.split_once('=')).filter(|(k, _)| !k.is_empty()).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// Caps hinter dem Encoder für Profil und Level (leer, wenn nichts gewählt).
pub fn profile_caps(v: &crate::config::VideoConfig) -> String {
    use crate::config::Chroma;
    let mut f = Vec::new();
    if !v.profile.is_empty() {
        f.push(format!("profile={}", v.profile));
    } else if v.codec == Codec::H265 && v.chroma.ten_bit() {
        // VideoToolbox braucht das Profil, sonst kodiert es 8 bit
        f.push(format!("profile={}", if v.chroma == Chroma::C422_10 { "main-422-10" } else { "main-10" }));
    }
    if !v.level.is_empty() {
        f.push(format!("level=(string){}", v.level));
    }
    if f.is_empty() {
        return String::new();
    }
    let media = match v.codec {
        Codec::H264 => "video/x-h264",
        Codec::H265 => "video/x-h265",
        Codec::Av1 => "video/x-av1",
    };
    format!("{media},{} ! ", f.join(","))
}

/// Kann der Encoder diese Unterabtastung/Bittiefe? (hier geprüft: VideoToolbox
/// HEVC 4:2:0 und 4:2:2 10 bit, x264/x265 alle, NVENC HEVC 4:2:0 10 bit)
pub fn supports_chroma(factory: &str, chroma: crate::config::Chroma) -> bool {
    use crate::config::Chroma;
    match chroma {
        Chroma::C420_8 => true,
        Chroma::C420_10 => matches!(factory, "x264enc" | "x265enc" | "vtenc_h265" | "vtenc_h265_hw" | "nvh265enc"),
        Chroma::C422_10 => matches!(factory, "x264enc" | "x265enc" | "vtenc_h265" | "vtenc_h265_hw"),
    }
}

/// Wandler vor dem Encoder bei 10 bit: jeder Encoder will sein eigenes Format.
/// VideoToolbox nimmt 4:2:2 10 bit nur aus AYUV64 an und tastet selbst ab.
pub fn encoder_input(factory: &str, chroma: crate::config::Chroma) -> &'static str {
    use crate::config::Chroma;
    let vt = factory.starts_with("vtenc_");
    if matches!(factory, "av1enc" | "x265enc") && chroma == Chroma::C420_8 { return "videoconvert ! video/x-raw,format=I420 ! "; }
    match (chroma, vt) {
        (Chroma::C420_8, _) => "",
        (Chroma::C420_10, true) => "videoconvert ! video/x-raw,format=P010_10LE ! ",
        (Chroma::C422_10, true) => "videoconvert ! video/x-raw,format=AYUV64 ! ",
        (Chroma::C420_10, false) if factory.starts_with("nv") => "videoconvert ! video/x-raw,format=P010_10LE ! ",
        (Chroma::C420_10, false) => "videoconvert ! video/x-raw,format=I420_10LE ! ",
        (Chroma::C422_10, false) => "videoconvert ! video/x-raw,format=I422_10LE ! ",
    }
}

pub fn parser_for(codec: Codec) -> &'static str {
    match codec {
        Codec::H264 => "h264parse",
        Codec::H265 => "h265parse",
        Codec::Av1 => "av1parse",
    }
}

pub fn decoder_candidates(codec: Codec) -> Vec<&'static str> {
    let list: &[&str] = match codec {
        // vtdec_hw hält bei Strömen ohne VUI-Angabe zur Bildumordnung mehrere
        // Bilder zurück (gemessen ≈ +100 ms gegenüber avdec), daher für H.264
        // zuerst libav im Slice-Threading. H.265 in UHD schafft libav am Mac
        // nicht in Echtzeit (gemessen 8–12 fps bei 2160p25), dort Hardware zuerst.
        Codec::H264 => &["nvh264dec", "vah264dec", "qsvh264dec", "avdec_h264", "vtdec_hw"],
        Codec::Av1 => &["dav1ddec", "av1dec"],
        Codec::H265 => &["vtdec_hw", "nvh265dec", "vah265dec", "qsvh265dec", "avdec_h265"],
    };
    list.iter().copied().filter(|f| element_available(f)).collect()
}

/// AAC-Encoder und sein Bitraten-Wert (alle drei erwarten bit/s).
pub fn aac_encoder() -> Option<&'static str> {
    ["fdkaacenc", "avenc_aac", "faac"].into_iter().find(|f| element_available(f))
}

#[derive(Debug, Clone, Serialize)]
pub struct Capabilities {
    pub platform: &'static str,
    pub h264: Vec<EncoderInfo>,
    pub h265: Vec<EncoderInfo>,
    pub av1: Vec<EncoderInfo>,
    pub av1_uhd: Vec<EncoderInfo>,
    pub enhanced_rtmp: bool,
    pub av2_export: bool,
    pub srt: bool,
    pub rtmp: bool,
    pub decklink_plugin: bool,
    pub standby_switch: bool,
    pub aac: Option<&'static str>,
    pub gstreamer: String,
}

impl Capabilities {
    pub fn probe() -> Self {
        Self {
            platform: std::env::consts::OS,
            h264: encoder_candidates(Codec::H264, "auto"),
            h265: encoder_candidates(Codec::H265, "auto"),
            av1: if element_available("av1parse") { encoder_candidates(Codec::Av1, "auto") } else { vec![] },
            av1_uhd: if element_available("av1parse") {
                encoder_candidates(Codec::Av1, "auto").into_iter().filter(|e| av1_uhd(e.factory)).collect()
            } else { vec![] },
            enhanced_rtmp: element_available("eflvmux"),
            av2_export: crate::av2::available(),
            srt: element_available("srtsink") && element_available("srtsrc"),
            rtmp: element_available("rtmp2sink") && element_available("flvmux"),
            decklink_plugin: element_available("decklinkvideosrc"),
            standby_switch: element_available("fallbackswitch"),
            aac: aac_encoder(),
            gstreamer: gstreamer::version_string().to_string(),
        }
    }

    /// Fehlende Pflichtbausteine als lesbare Meldungen.
    pub fn missing(&self) -> Vec<String> {
        let mut m = Vec::new();
        if !self.srt {
            m.push("GStreamer-SRT-Elemente fehlen (srtsink/srtsrc, Paket gst-plugins-bad mit libsrt).".into());
        }
        if !self.standby_switch {
            m.push("fallbackswitch fehlt (gst-plugins-rs). Ohne ihn gibt es kein Standbild bei Signalverlust.".into());
        }
        if self.h264.is_empty() {
            m.push("Kein H.264-Encoder gefunden (z. B. x264enc aus gst-plugins-ugly).".into());
        }
        if self.aac.is_none() {
            m.push("Kein AAC-Encoder gefunden (avenc_aac aus gst-libav) – Ton bleibt aus.".into());
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_bit_formats_and_profiles() {
        use crate::config::{Chroma, VideoConfig};
        assert!(!supports_chroma("vtenc_h264_hw", Chroma::C420_10) && supports_chroma("x264enc", Chroma::C422_10));
        assert!(supports_chroma("vtenc_h265_hw", Chroma::C422_10) && !supports_chroma("nvh265enc", Chroma::C422_10));
        assert_eq!(encoder_input("vtenc_h265_hw", Chroma::C422_10), "videoconvert ! video/x-raw,format=AYUV64 ! ");
        assert_eq!(encoder_input("x265enc", Chroma::C420_10), "videoconvert ! video/x-raw,format=I420_10LE ! ");
        assert_eq!(encoder_input("x264enc", Chroma::C420_8), "");
        let mut v = VideoConfig { codec: Codec::H265, chroma: Chroma::C422_10, ..Default::default() };
        assert_eq!(profile_caps(&v), "video/x-h265,profile=main-422-10 ! ");
        v.profile = "main-10".into();
        assert_eq!(profile_caps(&v), "video/x-h265,profile=main-10 ! ", "eigenes Profil geht vor");
        v.codec = Codec::H264;
        v.profile.clear();
        assert_eq!(profile_caps(&v), "", "x264 wählt das Profil aus dem Format");
    }

    #[test]
    fn auto_prefers_hardware_order() {
        let c = encoder_candidates_with(Codec::H264, "auto", |f| f == "x264enc" || f == "nvh264enc");
        assert_eq!(c.iter().map(|e| e.factory).collect::<Vec<_>>(), vec!["nvh264enc", "x264enc"]);
    }

    #[test]
    fn explicit_choice_first_rest_as_fallback() {
        let c = encoder_candidates_with(Codec::H264, "x264enc", |_| true);
        assert_eq!(c[0].factory, "x264enc");
        assert_eq!(c.len(), H264_ENCODERS.len());
    }

    #[test]
    fn unavailable_choice_falls_back() {
        let c = encoder_candidates_with(Codec::H265, "nvh265enc", |f| f == "x265enc");
        assert_eq!(c.iter().map(|e| e.factory).collect::<Vec<_>>(), vec!["x265enc"]);
    }

    #[test]
    fn every_encoder_gets_low_latency_cbr_props() {
        for e in H264_ENCODERS.iter().chain(H265_ENCODERS) {
            let props = encoder_props(e.factory, 6000, 50);
            // openh264enc erwartet bit/s und kennt keine B-Frames
            let rate = if e.factory == "openh264enc" { "6000000" } else { "6000" };
            assert!(props.iter().any(|(k, v)| k.contains("bitrate") && v == rate), "{}", e.factory);
            let no_b = e.factory == "openh264enc" || props.iter().any(|(k, v)| {
                (*k == "bframes" || *k == "b-frames" || *k == "max-bframes") && v == "0"
                    || *k == "allow-frame-reordering" && v == "false"
                    || *k == "option-string" && v.contains("bframes=0")
            });
            assert!(no_b, "{} ohne B-Frame-Sperre", e.factory);
        }
    }

    #[test]
    fn x264_is_cbr_zerolatency() {
        let mut v = crate::config::VideoConfig { bframes: 2, entropy: crate::config::Entropy::Cavlc, interlaced: true, profile: "high".into(), level: "4.1".into(), ..Default::default() };
        let o = option_props("x264enc", &v);
        assert!(o.contains(&("bframes", "2".into())) && o.contains(&("cabac", "false".into())) && o.contains(&("interlaced", "true".into())));
        assert_eq!(option_props("vtenc_h264_hw", &v), vec![("allow-frame-reordering", "true".to_string())]);
        assert_eq!(profile_caps(&v), "video/x-h264,profile=high,level=(string)4.1 ! ");
        v.codec = Codec::H265;
        v.level.clear();
        v.profile = "main-10".into();
        assert_eq!(profile_caps(&v), "video/x-h265,profile=main-10 ! ");
        assert!(option_props("x264enc", &crate::config::VideoConfig::default()).is_empty());
        assert_eq!(extra_props(" threads=4  sliced-threads=true kaputt =x"), vec![("threads".into(), "4".into()), ("sliced-threads".into(), "true".into())]);
        let p = encoder_props("x264enc", 8000, 25);
        assert!(p.contains(&("tune", "zerolatency".into())));
        assert!(p.iter().any(|(k, v)| *k == "option-string" && v.contains("nal-hrd=cbr")));
        assert!(p.contains(&("key-int-max", "25".into())));
    }
}
