//! YouTube-Profilprüfung (#117): Encoder-Einstellungen gegen die Ingest-Vorgaben
//! (support.google.com/youtube/answer/2853702 und 6259859) prüfen. Fehler blockieren
//! den Start, Warnungen nicht. Gilt nur, wenn das RTMP-Ziel YouTube ist; SRT und andere Ziele bleiben unberührt.

use serde::Serialize;

use crate::config::{Chroma, Codec, EncoderConfig, Transfer};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Level { Error, Warning }

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    pub code: &'static str,
    pub message: String,
}

fn f(level: Level, code: &'static str, message: impl Into<String>) -> Finding {
    Finding { level, code, message: message.into() }
}

/// Empfohlener Bereich der Videobitrate in kbit/s (H.264, SDR) nach Zeilenzahl und Bildrate.
pub fn bitrate_range_kbps(height: u32, fps: u32) -> (u32, u32) {
    let hi = fps > 30;
    let (lo, up) = match height {
        0..=360 => (400, 1000),
        361..=480 => (500, 2000),
        481..=720 => if hi { (2250, 6000) } else { (1500, 4000) },
        721..=1080 => if hi { (4500, 9000) } else { (3000, 6000) },
        1081..=1440 => if hi { (9000, 18000) } else { (6000, 13000) },
        _ => if hi { (12000, 51000) } else { (8000, 35000) },
    };
    (lo, up)
}

/// Alle Befunde für die Konfiguration; leer, wenn kein YouTube-Ziel aktiv ist.
pub fn validate(e: &EncoderConfig) -> Vec<Finding> {
    let mut out = Vec::new();
    if !e.rtmp.youtube() {
        return out;
    }
    let v = &e.video;
    let hdr = v.transfer != Transfer::Sdr;
    if v.height > 2160 || v.width > 3840 {
        out.push(f(Level::Error, "resolution", "YouTube nimmt höchstens 3840x2160 an. Auflösung verkleinern."));
    }
    if v.fps > 60 {
        out.push(f(Level::Error, "fps", "YouTube nimmt höchstens 60 Bilder pro Sekunde an. Bildrate auf 60 oder weniger stellen."));
    }
    if v.interlaced {
        out.push(f(Level::Warning, "interlaced", "YouTube empfiehlt progressive Bilder. Zeilensprung abschalten oder deinterlacen."));
    }
    if hdr && !v.chroma.ten_bit() {
        out.push(f(Level::Error, "hdr-depth", "HDR braucht 10 Bit. Farbformat auf 4:2:0 10 Bit stellen."));
    }
    if hdr && v.codec != Codec::H265 {
        out.push(f(Level::Error, "hdr-codec", "HDR sendet LZ Streamer zu YouTube nur mit HEVC. Video-Codec auf HEVC stellen."));
    }
    if !hdr && v.chroma.ten_bit() && v.codec == Codec::H264 {
        out.push(f(Level::Error, "h264-10bit", "H.264 mit 10 Bit nimmt YouTube nicht an. 8 Bit wählen oder HEVC verwenden."));
    }
    if !hdr && v.codec == Codec::Av1 && v.chroma.ten_bit() {
        out.push(f(Level::Error, "av1-10bit", "AV1 geht zu YouTube nur mit 8 Bit und SDR. Farbformat auf 4:2:0 8 Bit stellen."));
    }
    if v.chroma == Chroma::C422_10 {
        out.push(f(Level::Error, "chroma-422", "YouTube-Ausgabe braucht 4:2:0. Farbformat auf 4:2:0 stellen."));
    }
    if v.gop_ms == 0 || v.gop_ms > 4000 {
        out.push(f(Level::Error, "gop", "Der Keyframe-Abstand darf höchstens 4 Sekunden betragen. Empfohlen sind 2 Sekunden."));
    } else if v.gop_ms != 2000 {
        out.push(f(Level::Warning, "gop-recommended", "YouTube empfiehlt 2 Sekunden Keyframe-Abstand."));
    }
    if v.codec == Codec::H264 && v.bframes > 2 {
        out.push(f(Level::Warning, "bframes", "Mehr als zwei B-Frames können die Latenz bei YouTube erhöhen."));
    }
    if v.bitrate_kbps > 0 {
        let (lo, mut up) = bitrate_range_kbps(v.height, v.fps);
        let mut lo = lo;
        if hdr { lo = lo * 5 / 4; up = up * 5 / 4; }
        if v.codec != Codec::H264 { lo = lo * 3 / 5; }
        if v.bitrate_kbps < lo {
            out.push(f(Level::Warning, "bitrate-low", format!("Die Bitrate ({} kbit/s) liegt unter dem empfohlenen Bereich ab {lo} kbit/s.", v.bitrate_kbps)));
        } else if v.bitrate_kbps > up {
            out.push(f(Level::Warning, "bitrate-high", format!("Die Bitrate ({} kbit/s) liegt über dem empfohlenen Bereich bis {up} kbit/s.", v.bitrate_kbps)));
        }
    }
    let url = e.rtmp.url.trim().to_ascii_lowercase();
    if url.starts_with("rtmp://") {
        out.push(f(Level::Warning, "rtmps", "RTMPS ist sicherer als RTMP. Die Adresse mit rtmps:// verwenden."));
    }
    if !e.audio.enabled {
        out.push(f(Level::Warning, "audio", "Ohne Ton wirkt der Stream bei YouTube als gestört. Audio einschalten."));
    }
    out
}

/// Laufende Überwachung des Uploads zu YouTube (#119): Warteschlange, verworfene Bilder,
/// Wiederverbindungen und Durchsatz gegen die eingestellte Bitrate. `previous_dropped` ist der
/// Zählerstand der vorigen Abfrage, damit nur neue Verluste gemeldet werden.
pub fn upload_findings(lives: &[crate::live::Live], target_kbps: u32, previous_dropped: u64) -> Vec<Finding> {
    let mut out = Vec::new();
    let dropped: u64 = lives.iter().map(|l| l.dropped).sum();
    for l in lives {
        if l.state.contains("getrennt") || l.state.contains("Fehler") {
            out.push(f(Level::Error, "link", format!("{}: Verbindung unterbrochen. Der Sender verbindet sich mit Wartezeit neu, das Event bleibt bestehen.", l.target)));
        }
        if l.limit_ms > 0 && l.queue_ms * 10 >= l.limit_ms * 8 {
            out.push(f(Level::Warning, "queue", format!("{}: Sendewarteschlange fast voll ({} von {} ms). Upload zu knapp, Bitrate oder Auflösung senken.", l.target, l.queue_ms, l.limit_ms)));
        }
        if let Some(k) = l.kbps {
            if target_kbps > 0 && k > 0 && k * 100 < u64::from(target_kbps) * 70 {
                out.push(f(Level::Warning, "throughput", format!("{}: Nur {k} von {target_kbps} kbit/s kommen an. Verbindung prüfen.", l.target)));
            }
        }
        if l.retries > 0 {
            out.push(f(Level::Warning, "retries", format!("{}: {} Wiederverbindungen seit Start.", l.target, l.retries)));
        }
    }
    if dropped > previous_dropped {
        out.push(f(Level::Warning, "dropped", format!("{} Bilder wurden verworfen, weil der Upload nicht mitkam.", dropped - previous_dropped)));
    }
    out
}

/// Während eines laufenden YouTube-Events gesperrte Änderungen (#118): alles, was den
/// Strom neu startet oder unverträglich macht. Untertitel, Grafik und Ton bleiben schaltbar.
pub fn locked_change(old: &EncoderConfig, new: &EncoderConfig) -> Option<&'static str> {
    if !(old.rtmp.youtube() || old.hls.youtube()) {
        return None;
    }
    let (a, b) = (&old.video, &new.video);
    let checks: [(bool, &str); 10] = [
        (a.codec != b.codec, "Video-Codec"),
        (a.width != b.width || a.height != b.height, "Auflösung"),
        (a.fps != b.fps || a.ntsc != b.ntsc, "Bildrate"),
        (a.gop_ms != b.gop_ms, "Keyframe-Abstand"),
        (a.chroma != b.chroma || a.transfer != b.transfer, "Farbformat und HDR"),
        (a.interlaced != b.interlaced || a.bframes != b.bframes || a.profile != b.profile || a.level != b.level || a.extra != b.extra, "Encoder-Profil"),
        (old.rtmp.url != new.rtmp.url || old.rtmp.portrait_url != new.rtmp.portrait_url || old.rtmp.backup_address != new.rtmp.backup_address, "Ziel und Stream-Key"),
        (old.rtmp.enabled != new.rtmp.enabled || old.rtmp.local_test != new.rtmp.local_test || old.rtmp.portrait != new.rtmp.portrait || old.rtmp.backup != new.rtmp.backup, "Ausgabeziel"),
        (old.hls.enabled != new.hls.enabled || old.hls.upload_url != new.hls.upload_url, "HLS-Ziel"),
        (old.input != new.input, "Eingang"),
    ];
    checks.iter().find(|(c, _)| *c).map(|(_, n)| *n)
}

/// Erster blockierender Fehler als Meldung.
pub fn blocking(e: &EncoderConfig) -> Option<String> {
    validate(e).into_iter().find(|x| x.level == Level::Error).map(|x| x.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yt() -> EncoderConfig {
        let mut e = EncoderConfig::default();
        e.rtmp.enabled = true;
        e.rtmp.url = "rtmps://a.rtmps.youtube.com/live2/abcd-efgh".into();
        e.video.gop_ms = 2000;
        e.video.width = 1920;
        e.video.height = 1080;
        e.video.fps = 30;
        e.video.bitrate_kbps = 5000;
        e
    }
    fn codes(e: &EncoderConfig, l: Level) -> Vec<&'static str> {
        validate(e).into_iter().filter(|x| x.level == l).map(|x| x.code).collect()
    }

    #[test]
    fn upload_findings_cover_overload_and_recovery() {
        let live = |state: &str, queue, dropped, retries, kbps| crate::live::Live {
            state: state.into(), target: "YouTube".into(), queue_ms: queue, limit_ms: 900, dropped, retries, kbps: Some(kbps), ..Default::default()
        };
        let ok = [live("sendet", 100, 0, 0, 4900)];
        assert!(upload_findings(&ok, 5000, 0).is_empty());
        let bad = [live("sendet", 800, 12, 2, 2000)];
        let codes: Vec<_> = upload_findings(&bad, 5000, 5).into_iter().map(|x| x.code).collect();
        assert_eq!(codes, ["queue", "throughput", "retries", "dropped"]);
        // gleicher Zählerstand: keine erneute Meldung der Verluste
        assert!(!upload_findings(&bad, 5000, 12).iter().any(|x| x.code == "dropped"));
        let down = [live("getrennt", 0, 0, 3, 0)];
        assert!(upload_findings(&down, 5000, 0).iter().any(|x| x.code == "link" && x.level == Level::Error));
    }

    #[test]
    fn live_lock() {
        let old = yt();
        let mut n = old.clone();
        n.captions.muted = true;
        n.audio.enabled = !n.audio.enabled;
        assert_eq!(locked_change(&old, &n), None);
        n.video.fps = 60;
        assert_eq!(locked_change(&old, &n), Some("Bildrate"));
        let mut n = old.clone();
        n.rtmp.url.push('x');
        assert_eq!(locked_change(&old, &n), Some("Ziel und Stream-Key"));
        let mut local = old.clone();
        local.rtmp.url = "rtmps://live.example.com/a/k".into();
        let mut n = local.clone();
        n.video.fps = 60;
        assert_eq!(locked_change(&local, &n), None);
    }

    #[test]
    fn clean_profile_has_no_errors() {
        assert!(blocking(&yt()).is_none());
    }

    #[test]
    fn other_targets_untouched() {
        let mut e = yt();
        e.rtmp.url = "rtmps://live.example.com/app/key".into();
        e.video.fps = 120;
        assert!(validate(&e).is_empty());
    }

    #[test]
    fn table() {
        let cases: &[(&str, fn(&mut EncoderConfig), &str, Level)] = &[
            ("fps", |e| e.video.fps = 120, "fps", Level::Error),
            ("res", |e| { e.video.width = 7680; e.video.height = 4320 }, "resolution", Level::Error),
            ("hdr h264", |e| e.video.transfer = Transfer::Pq, "hdr-codec", Level::Error),
            ("hdr 8bit", |e| { e.video.transfer = Transfer::Hlg; e.video.codec = Codec::H265 }, "hdr-depth", Level::Error),
            ("h264 10bit", |e| e.video.chroma = Chroma::C420_10, "h264-10bit", Level::Error),
            ("gop long", |e| e.video.gop_ms = 6000, "gop", Level::Error),
            ("gop 1s", |e| e.video.gop_ms = 1000, "gop-recommended", Level::Warning),
            ("422", |e| { e.video.codec = Codec::H265; e.video.chroma = Chroma::C422_10 }, "chroma-422", Level::Error),
            ("av1 10bit", |e| { e.video.codec = Codec::Av1; e.video.chroma = Chroma::C420_10 }, "av1-10bit", Level::Error),
            ("hdr av1", |e| { e.video.codec = Codec::Av1; e.video.chroma = Chroma::C420_10; e.video.transfer = Transfer::Hlg }, "hdr-codec", Level::Error),
            ("low", |e| e.video.bitrate_kbps = 800, "bitrate-low", Level::Warning),
            ("high", |e| e.video.bitrate_kbps = 20000, "bitrate-high", Level::Warning),
            ("rtmp", |e| e.rtmp.url = "rtmp://a.rtmp.youtube.com/live2/k".into(), "rtmps", Level::Warning),
            ("interlaced", |e| e.video.interlaced = true, "interlaced", Level::Warning),
        ];
        for (name, edit, code, level) in cases {
            let mut e = yt();
            edit(&mut e);
            assert!(codes(&e, *level).contains(code), "{name}: {:?}", validate(&e));
        }
    }

    #[test]
    fn uhd60_and_hdr_ranges() {
        let mut e = yt();
        e.video.width = 3840;
        e.video.height = 2160;
        e.video.fps = 60;
        e.video.codec = Codec::H265;
        e.video.chroma = Chroma::C420_10;
        e.video.transfer = Transfer::Pq;
        e.video.bitrate_kbps = 25000;
        assert!(codes(&e, Level::Error).is_empty() && codes(&e, Level::Warning).is_empty(), "{:?}", validate(&e));
    }
}
