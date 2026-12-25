//! Ein laufender Kanal (Encoder oder Decoder). Läuft im Normalbetrieb in
//! einem eigenen Kindprozess (siehe `supervisor.rs`), lässt sich für Tests
//! und Messungen aber auch direkt im selben Prozess betreiben.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use serde::{Deserialize, Serialize};

use crate::caps::{self, EncoderInfo};
use crate::config::{Codec, Config, DecoderConfig, EncoderConfig, OutputKind, Role, StandbyPattern};
use crate::devices::{self, CaptureDevice};
use crate::pipeline::{self, EncoderParts, ResolvedInput};
use crate::stats::{self, SrtSummary};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ChannelStatus {
    #[serde(default)]
    pub tr101290:Option<crate::tsanalyse::Tr101290>,
    pub role: Role,
    pub input: String,
    pub encoder: Option<String>,
    pub encoder_label: Option<String>,
    pub encoder_hw: bool,
    pub codec: Option<Codec>,
    /// "ok", "lost" oder "unknown"
    pub signal: String,
    pub standby: bool,
    pub frames: u64,
    pub fps: f64,
    pub bytes: u64,
    pub bitrate_kbps: f64,
    pub resolution: Option<String>,
    /// Vom Eingang erkanntes Format (DeckLink) bzw. Erzeugungsformat (Testbild)
    pub input_format: Option<String>,
    pub srt: SrtSummary,
    pub rtmp: Option<String>,
    #[serde(default)]
    pub live: Vec<crate::live::Live>,
    #[serde(default)]
    pub rtmp_transport: Vec<(u64, u64)>,
    #[serde(default)]
    pub portrait_left_pct: Option<f64>,
    /// weitere Ausgänge
    pub outputs: Vec<OutputStatus>,
    /// laufende Aufnahmedatei
    pub recording: Option<String>,
    pub audio_tracks: Vec<TrackInfo>,
    /// Untertitel: CEA-608/708 im Strom
    pub captions: CaptionStatus,
    /// eingebrannte Grafik
    pub graphics: Option<GfxStatus>,
    /// Ancillary: Timecode und AFD
    #[serde(default)]
    pub anc: Option<crate::anc::AncStatus>,
    /// gesendete SCTE-35-Cues
    #[serde(default)]
    pub scte35: Option<crate::scte35::CueStatus>,
    pub luma: Option<f64>,
    pub uptime_s: f64,
    /// Empfangsstelle bzw. Standort-Decoder: Zuspieler und Ziele
    #[serde(default)]
    pub playout: Option<crate::rsp::PlayoutStatus>,
    /// weitere Bildstufen der ABR-Leiter
    #[serde(default)]
    pub abr: Vec<AbrStatus>,
    /// HLS-Hochladen per HTTP PUT
    #[serde(default)]
    pub hls_upload: Option<crate::hlsupload::UploadStatus>,
    /// Verbindungslog des SRT-Eingangs mit Reconnect-Zähler
    #[serde(default)]
    pub connlog: crate::connlog::ConnLog,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct CaptionStatus {
    #[serde(default)]
    pub second_text: Option<String>,
    /// Spracherkennung, falls Quelle „speech“
    pub asr: Option<crate::asr::AsrStatus>,
    /// Übersetzung für die zweite Sprache (CC3)
    #[serde(default)]
    pub translation: Option<crate::asr::AsrStatus>,
    /// Bilder mit Untertitel-Daten seit Start
    pub frames: u64,
    /// in den letzten 2 s Untertitel-Daten gesehen
    pub present: bool,
    /// zuletzt gesendeter bzw. empfangener Text
    pub text: Option<String>,
    /// Untertitel per HTTP POST an YouTube
    #[serde(default)]
    pub youtube: Option<crate::ytcaptions::YoutubeStatus>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct GfxStatus {
    pub renderer_connected: bool,
    pub graphic_visible: bool,
    pub frame_port: u16,
    /// Bild-Port je Ebene (1: Untertitel, 2: freie Grafik)
    #[serde(default)]
    pub frame_ports: Vec<u16>,
    /// freie Grafik (Ebene 2) sichtbar
    #[serde(default)]
    pub layer2_visible: bool,
    /// Rückfall-Einblendung des Untertiteltexts aktiv
    pub text_fallback: bool,
}

#[derive(Default)]
struct CaptionCounter {
    /// Decoder: (Zeitpunkt, Text) jeder Anzeige – für Verzugsmessungen
    shown: Mutex<Vec<(Instant, String)>>,
    frames: AtomicU64,
    last: Mutex<Option<Instant>>,
    text: Mutex<Option<String>>,
    /// Untertitelzeilen mit Laufzeit, für die Dateien neben der Aufnahme
    cues: crate::subtitles::CueStore,
    /// Untertitel stumm: nichts einspeisen
    muted: AtomicBool,
    /// Anzeigedauer je eingespeistem Text (tttocea608 löscht danach)
    durations: Mutex<std::collections::HashMap<String, u64>>,
    /// dieselben Zeilen zusätzlich per HTTP POST an YouTube
    youtube: Option<crate::ytcaptions::YtSender>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct OutputStatus {
    pub name: String,
    pub target: String,
    pub connected: Option<bool>,
    pub rtt_ms: Option<f64>,
    pub lost: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TrackInfo {
    pub index: u32,
    pub language: Option<String>,
    pub name: Option<String>,
    pub selected: bool,
    /// Lautheit nach EBU R 128 (Encoder: je Spur hinter Matrix und Pegel; Decoder: ausgegebene Spur)
    pub loudness: Option<crate::loudness::Loudness>,
    /// Regelung der Lautheitsregelung: (AGC dB, schnelle Absenkung dB)
    pub leveler_gain: Option<(f64, f64)>,
    /// eigenes Lautheitsziel der Spur (bei eingeschalteter Regelung)
    pub target: Option<f64>,
    /// VST3-Plugins der Spur: läuft oder Bypass
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<crate::plugin::PluginStatus>,
    /// Klare Sprache: aktuelle Absenkung, Gesang erkannt
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear_speech: Option<crate::clearspeech::ClearSpeechStatus>,
    #[serde(skip)]
    pub demux_pad: String,
    #[serde(skip)]
    pub sel_pad: String,
}

/// Tonspur wählen: gewünschte Sprache, sonst die n-te Spur mit Sprachkennung,
/// sonst die n-te überhaupt.
fn select_audio(asel: &gst::Element, list: &mut [TrackInfo], language: &str, index: u32) {
    if list.is_empty() {
        return;
    }
    let want = crate::audio::language_key(language);
    let by_lang = (!language.trim().is_empty())
        .then(|| list.iter().position(|t| t.language.as_deref().map(crate::audio::language_key).as_deref() == Some(want.as_str())))
        .flatten();
    let tagged: Vec<usize> = (0..list.len()).filter(|&i| list[i].language.is_some()).collect();
    let pick = by_lang
        .or_else(|| tagged.get(index as usize).copied())
        .unwrap_or_else(|| (index as usize).min(list.len() - 1));
    for (i, t) in list.iter_mut().enumerate() {
        t.selected = i == pick;
    }
    if let Some(p) = asel.static_pad(&list[pick].sel_pad) {
        if asel.property::<Option<gst::Pad>>("active-pad").as_ref() != Some(&p) {
            asel.set_property("active-pad", &p);
        }
    }
}

fn output_target(o: &crate::config::ExtraOutput) -> String {
    match o.kind {
        crate::config::OutputType::Srt => o.srt.uri(),
        crate::config::OutputType::Udp => format!("udp://{}:{}", o.host, o.port),
        crate::config::OutputType::Rtp => format!("rtp://{}:{}", o.host, o.port),
        crate::config::OutputType::Rist => format!("rist://{}", crate::config::rist_paths(Some((&o.host, o.port)), &o.rist_paths)),
    }
}

/// Sprachkennung und Titel je Tonspur setzen (vor PLAYING).
fn configure_audio(pipeline: &gst::Pipeline, cfg: &EncoderConfig) {
    for (i, track) in crate::audio::effective_tracks(&cfg.audio.tracks).iter().enumerate() {
        if let Some(l) = pipeline.by_name(&format!("lev{i}")).and_then(|e| e.downcast::<crate::lzloudness::LzLoudness>().ok()) {
            l.set_config(track.leveler.clone());
        }
        if let Some(c) = pipeline.by_name(&format!("cs{i}")).and_then(|e| e.downcast::<crate::clearspeech::LzClearSpeech>().ok()) {
            c.set_config(track.clear_speech.clone());
        }
        for (j, p) in track.plugins.iter().enumerate() {
            if let Some(e) = pipeline.by_name(&format!("plug{i}_{j}")).and_then(|e| e.downcast::<crate::plugin::LzPlugin>().ok()) {
                e.set_path(&p.path);
                e.set_bypass(p.bypass);
            }
        }
        if let Some(t) = pipeline.by_name(&format!("atag{i}")) {
            let title = track.name.replace('"', "'");
            t.set_property("tags", format!("language-code={},title=\"{title}\"", track.language));
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ChildMsg {
    Listen { audio:String,channels:u32 },
    Status(ChannelStatus),
    Event { level: String, text: String },
    /// neuer Untertiteltext (für den Grafik-Renderer)
    Caption { text: String },
    Fatal { text: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "lowercase")]
pub enum ChildCmd {
    Seek { wall_ms:u64 },
    Listen,
    /// Signalverlust nachstellen (sperrt den Eingang vor dem Umschalter).
    Signal { lost: bool },
    Keyframe,
    /// Untertiteltext live einspeisen (Quelle „live“)
    Caption { text: String },
    /// Text der zweiten Sprache (CC3) live einspeisen, z. B. von einer Dolmetscherin
    Caption2 { text: String },
    /// schaltbare Eigenschaft live umstellen (siehe `control.rs`); `cfg` ist die neue Konfiguration
    Control { path: String, cfg: Box<Config> },
    /// Empfangsstelle: auf die Soll-Verzögerung zurückspringen
    #[serde(rename = "catch_up")]
    CatchUp,
    /// SCTE-35-Cue setzen (Encoder mit `anc.scte35`)
    Scte35 { cue: crate::scte35::Cue },
    Stop,
}

#[derive(Default)]
pub struct Counters {
    ts:crate::tsanalyse::Sampler,
    pub frames: AtomicU64,
    pub bytes: AtomicU64,
    luma_bits: AtomicU64,
    has_luma: AtomicBool,
    luma_rise: Mutex<Option<Instant>>,
    resolution: Mutex<Option<(i32, i32)>>,
    /// Bilder, die mehr als 20 ms nach ihrer Zeit gezeigt wurden (nur Ausgabe „keine“)
    pub late_frames: AtomicU64,
}

impl Counters {
    pub fn luma(&self) -> Option<f64> {
        self.has_luma.load(Ordering::Relaxed).then(|| f64::from_bits(self.luma_bits.load(Ordering::Relaxed)))
    }
    /// Zeitpunkt, zu dem die mittlere Helligkeit zuletzt über 50 % stieg.
    pub fn luma_rise(&self) -> Option<Instant> {
        *self.luma_rise.lock().unwrap()
    }
    fn set_luma(&self, v: f64) {
        let prev = self.luma();
        self.luma_bits.store(v.to_bits(), Ordering::Relaxed);
        self.has_luma.store(true, Ordering::Relaxed);
        if v > 128.0 && prev.is_none_or(|p| p <= 128.0) {
            *self.luma_rise.lock().unwrap() = Some(Instant::now());
        }
    }
}

type Events = Arc<Mutex<Vec<ChildMsg>>>;

fn event(events: &Events, level: &str, text: impl Into<String>) {
    events.lock().unwrap().push(ChildMsg::Event { level: level.into(), text: text.into() });
}

pub struct Channel {
    role: Role,
    pipeline: gst::Pipeline,
    counters: Arc<Counters>,
    events: Events,
    started: Instant,
    last_tick: (Instant, u64, u64),
    rates: (f64, f64),
    input: String,
    encoder: Option<EncoderInfo>,
    codec: Arc<Mutex<Option<Codec>>>,
    prev_standby: Option<bool>,
    connlog: crate::connlog::ConnLog,
    prev_connected: bool,
    rtmp: Option<RtmpSender>,
    backup: Option<RtmpSender>,
    portrait: Option<RtmpSender>,
    stopped: bool,
    recording: Option<String>,
    outputs: Vec<(String, String, String)>,
    tracks: Arc<Mutex<Vec<TrackInfo>>>,
    cc: Arc<CaptionCounter>,
    asr: Option<crate::asr::AsrRunner>,
    /// zweite Untertitelsprache (Übersetzung auf CC3)
    second: Option<SecondLanguage>,
    gfx: Option<crate::gfx::FrameReceiver>,
    caption_seen: Option<(String, Instant)>,
    /// Laufzeit, zu der das aktuelle Aufnahme-Segment begann
    rec_start_ns: u64,
    /// so viele Zeilen stehen schon in den Untertiteldateien (None = neu schreiben)
    cues_written: Option<usize>,
    /// Standort-Decoder: Abruf und Zuspieler (Empfangsstelle)
    pull: Option<PullRun>,
    /// Gateway: Eingangsbytes, Stand beim letzten Abruf, Zeitpunkt der letzten Daten
    net_in: Option<(Arc<AtomicU64>, u64, Option<Instant>)>,
    abr: Vec<AbrRung>,
    publisher: Option<crate::hlsplaylist::Publisher>,
    uploader: Option<crate::hlsupload::Uploader>,
    /// Timecode/AFD (Encoder: vom Eingang, Decoder: aus ST 2038)
    anc: Arc<Mutex<Option<crate::anc::AncStatus>>>,
    scte: Option<crate::scte35::CueStatus>,
    next_cue_id: u32,
    /// Laufzeit und Dauer des letzten Bilds vor dem Encoder (Splice-Punkt aufs Bildraster)
    frame_clock: FrameClock,
}

type FrameClock = Arc<Mutex<Option<(gst::ClockTime, gst::ClockTime)>>>;

fn hook_frame_clock(pipeline: &gst::Pipeline, clock: &FrameClock) {
    let Some(pad) = pipeline.by_name("venc").and_then(|e| e.static_pad("sink")) else { return };
    let c = clock.clone();
    pad.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
        if let Some(gst::PadProbeData::Buffer(buf)) = &info.data {
            let rt = pad
                .sticky_event::<gst::event::Segment>(0)
                .and_then(|e| e.segment().downcast_ref::<gst::ClockTime>().and_then(|seg| buf.pts().and_then(|p| seg.to_running_time(p))));
            if let (Some(rt), Some(d)) = (rt, buf.duration()) {
                *c.lock().unwrap() = Some((rt, d));
            }
        }
        gst::PadProbeReturn::Ok
    });
}

/// Decoder mit Quelle „Empfangsstelle“
pub struct PullRun {
    _fetcher: crate::rsp::Fetcher,
    fetch: Arc<Mutex<crate::rsp::FetchStatus>>,
    ctl: Arc<crate::rsp::FeedControl>,
    feed: Arc<Mutex<crate::rsp::FeedStatus>>,
}

impl Drop for PullRun {
    fn drop(&mut self) {
        self.ctl.stop.store(true, Ordering::Relaxed);
    }
}

/// Text in die Live-Untertitelquelle `ccin` schieben (etwas in die Zukunft
/// gestempelt: cccombiner hängt Untertitel nur an Bilder, die noch nicht
/// ausgegeben sind).
fn push_caption_text(pipeline: &gst::Pipeline, cc: &CaptionCounter, text: &str) -> bool {
    push_caption_at(pipeline, cc, text, None)
}

/// Wie `push_caption_text`, aber mit Wunschzeit (Laufzeit ns), etwa „gesprochen + Erkennungsverzug“.
fn push_caption_at(pipeline: &gst::Pipeline, cc: &CaptionCounter, text: &str, at_ns: Option<u64>) -> bool {
    push_caption_to(pipeline, "ccin", cc, text, at_ns)
}

fn wrap_caption(text:&str)->String {
    let mut lines=Vec::new();
    for line in text.lines() {
        let mut chars:Vec<char>=line.trim().chars().collect();
        while chars.len()>32 {
            let at=chars[..=32].iter().rposition(|c|c.is_whitespace()).filter(|&i|i>0).unwrap_or(32);
            lines.push(chars.drain(..at).collect::<String>());
            while chars.first().is_some_and(|c|c.is_whitespace()){chars.remove(0);}
        }
        if !chars.is_empty(){lines.push(chars.into_iter().collect());}
    }
    lines.join("\n")
}

#[test]
fn live_caption_wraps() {
    assert_eq!(wrap_caption("Zeile 1: Guten Abend und willkommen"),"Zeile 1: Guten Abend und\nwillkommen");
    assert_eq!(wrap_caption(&"ä".repeat(65)).lines().map(|l|l.chars().count()).collect::<Vec<_>>(),[32,32,1]);
}

fn push_caption_to(pipeline: &gst::Pipeline, appsrc: &str, cc: &CaptionCounter, text: &str, at_ns: Option<u64>) -> bool {
    let wrapped = wrap_caption(text);
    let text = wrapped.trim();
    if text.is_empty() || cc.muted.load(Ordering::Relaxed) {
        return true;
    }
    let Some(src) = pipeline.by_name(appsrc).and_then(|s| s.downcast::<gst_app::AppSrc>().ok()) else { return false };
    let mut buf = gst::Buffer::from_slice(text.as_bytes().to_vec());
    let ms = (text.chars().count() as u64 * 70).clamp(2000, 6000);
    let rt = pipeline.current_running_time().unwrap_or(gst::ClockTime::ZERO);
    let earliest = rt + gst::ClockTime::from_mseconds(300);
    let pts = at_ns.map(gst::ClockTime::from_nseconds).map(|t| t.max(earliest)).unwrap_or(earliest);
    let b = buf.get_mut().unwrap();
    b.set_pts(pts);
    b.set_duration(gst::ClockTime::from_mseconds(ms));
    let _ = src.push_buffer(buf);
    if let Some(y) = &cc.youtube {
        y.send(text, Duration::from_nanos(pts.saturating_sub(rt).nseconds()));
    }
    {
        let mut d = cc.durations.lock().unwrap();
        if d.len() > 64 {
            d.clear();
        }
        d.insert(text.to_string(), ms * 1_000_000);
    }
    *cc.text.lock().unwrap() = Some(text.to_string());
    true
}

struct SecondLanguage {
    /// Übersetzung aus der Spracherkennung; ohne sie wird CC3 live eingespeist
    asr: Option<crate::asr::AsrRunner>,
    cc: Arc<CaptionCounter>,
    language: String,
    written: Option<usize>,
}

/// Untertiteldateien einer Sprache nachführen; `lang` setzt den Dateinamen `<aufnahme>.<lang>.srt`.
fn sync_subtitle_files(cc: &CaptionCounter, rec: &str, start: u64, written: &mut Option<usize>, lang: Option<&str>) {
    let mut cues = cc.cues.lock().unwrap();
    // Zeilen vor dem Segment gehören zu früheren Dateien
    cues.retain(|c| c.end_ns > start);
    if *written == Some(cues.len()) || cues.is_empty() && written.is_some() {
        return;
    }
    let base = std::path::Path::new(rec);
    let path = match lang {
        Some(l) => base.with_extension(format!("{l}.ts")),
        None => base.to_path_buf(),
    };
    if crate::subtitles::write(&path, &cues, start).is_ok() {
        *written = Some(cues.len());
    }
}

/// Encoder mit Aufnahme: den eingebetteten 608-Strom zurücklesen. Jede sichtbare
/// Zeile wird mit ihrer Anzeigezeit (Laufzeit) für die Untertiteldateien gemerkt,
/// ein Löschen beendet die Zeile.
fn hook_recording_cues(pipeline: &gst::Pipeline, cc: &Arc<CaptionCounter>, suffix: &str) {
    if let Some(pad) = pipeline.by_name(&format!("encjson{suffix}")).and_then(|e| e.static_pad("sink")) {
        pad.add_probe(gst::PadProbeType::BUFFER, |_, info| {
            if let Some(gst::PadProbeData::Buffer(b)) = info.data.as_mut() {
                if b.duration().is_none() {
                    b.make_mut().set_duration(gst::ClockTime::from_mseconds(20));
                }
            }
            gst::PadProbeReturn::Ok
        });
    }
    let Some(sink) = pipeline.by_name(&format!("enccc{suffix}")).and_then(|s| s.downcast::<gst_app::AppSink>().ok()) else { return };
    let cc = cc.clone();
    let last: Arc<Mutex<Option<String>>> = Arc::default();
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |s| {
                let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let (Some(buf), Some(seg)) = (sample.buffer(), sample.segment().and_then(|s| s.downcast_ref::<gst::ClockTime>().cloned())) else {
                    return Ok(gst::FlowSuccess::Ok);
                };
                let Some(rt) = buf.pts().and_then(|p| seg.to_running_time(p)) else { return Ok(gst::FlowSuccess::Ok) };
                let Ok(map) = buf.map_readable() else { return Ok(gst::FlowSuccess::Ok) };
                let raw = String::from_utf8_lossy(map.as_slice()).to_string();
                if std::env::var("LZS_CC_DEBUG").is_ok() {
                    eprintln!("ENCJSON {} {raw}", rt.mseconds());
                }
                let text = caption_json_text(&raw);
                let mut last = last.lock().unwrap();
                if *last != text {
                    let mut cues = cc.cues.lock().unwrap();
                    match &text {
                        // neue Zeile: so lange wie eingespeist (sonst 6 s), die nächste kürzt sie
                        Some(t) => {
                            let dur = cc.durations.lock().unwrap().get(t).copied().unwrap_or(6_000_000_000);
                            crate::subtitles::push(&mut cues, rt.nseconds(), dur, t)
                        }
                        None => {
                            if let Some(c) = cues.last_mut() {
                                c.end_ns = c.end_ns.min(rt.nseconds()).max(c.start_ns + 1);
                            }
                        }
                    }
                    *last = text;
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
}

/// Bilder mit Untertitel-Meta zählen (Encoder: vor dem Encoder).
fn count_captions(pad: &gst::Pad, cc: &Arc<CaptionCounter>) {
    let cc = cc.clone();
    pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
        if let Some(gst::PadProbeData::Buffer(b)) = &info.data {
            if b.meta::<gstreamer_video::VideoCaptionMeta>().is_some() {
                cc.frames.fetch_add(1, Ordering::Relaxed);
                *cc.last.lock().unwrap() = Some(Instant::now());
            }
        }
        gst::PadProbeReturn::Ok
    });
}

/// Sichtbarer Text aus einer `cea608tojson`-Zeile (Zeilen → Chunks → Text).
pub fn caption_json_text(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let lines = v.get("lines")?.as_array()?;
    let text: Vec<String> = lines
        .iter()
        .map(|l| {
            l.get("chunks")
                .and_then(|c| c.as_array())
                .map(|c| c.iter().filter_map(|x| x.get("text").and_then(|t| t.as_str())).collect::<String>())
                .unwrap_or_default()
                .trim()
                .to_string()
        })
        .filter(|t| !t.is_empty())
        .collect();
    (!text.is_empty()).then(|| text.join(" "))
}

/// Text aus `cea608tojson` (Decoder, Ausgabe zur Anzeigezeit) einsammeln.
fn hook_caption_text(bin: &gst::Bin, cc: &Arc<CaptionCounter>) {
    // cea608tojson verlangt Dauern, der Extraktor liefert keine
    if let Some(pad) = bin.by_name("ccjson").and_then(|e| e.static_pad("sink")) {
        pad.add_probe(gst::PadProbeType::BUFFER, |_, info| {
            if let Some(gst::PadProbeData::Buffer(b)) = info.data.as_mut() {
                if b.duration().is_none() {
                    b.make_mut().set_duration(gst::ClockTime::from_mseconds(20));
                }
            }
            gst::PadProbeReturn::Ok
        });
    }
    let Some(sink) = bin.by_name("ccsink").and_then(|s| s.downcast::<gst_app::AppSink>().ok()) else { return };
    let cc = cc.clone();
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |s| {
                let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                if let Some(buf) = sample.buffer() {
                    if let Ok(map) = buf.map_readable() {
                        let raw = String::from_utf8_lossy(map.as_slice()).to_string();
                        if std::env::var("LZS_CC_DEBUG").is_ok() {
                            eprintln!("CCJSON {raw}");
                        }
                        if let Some(t) = caption_json_text(&raw) {
                            cc.frames.fetch_add(1, Ordering::Relaxed);
                            *cc.last.lock().unwrap() = Some(Instant::now());
                            cc.shown.lock().unwrap().push((Instant::now(), t.clone()));
                            *cc.text.lock().unwrap() = Some(t);
                        }
                    }
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
}

#[derive(Debug, Clone, Default)]
pub struct ChannelOptions {
    pub preview_path: Option<PathBuf>,
}

fn count_bytes(pad: &gst::Pad, counters: &Arc<Counters>) {
    let c = counters.clone();
    pad.add_probe(gst::PadProbeType::BUFFER | gst::PadProbeType::BUFFER_LIST, move |_, info| {
        let n = match &info.data {
            Some(gst::PadProbeData::Buffer(b)) => b.size(),
            Some(gst::PadProbeData::BufferList(l)) => l.calculate_size(),
            _ => 0,
        };
        match &info.data {
            Some(gst::PadProbeData::Buffer(b))=>c.ts.push(b),
            Some(gst::PadProbeData::BufferList(l))=>for b in l.iter(){c.ts.push(b)},
            _=>{}
        }
        c.bytes.fetch_add(n as u64, Ordering::Relaxed);
        gst::PadProbeReturn::Ok
    });
}

/// Encoder: je Rohbild vor dem Encoder Timecode- und AFD-Meta lesen, anzeigen
/// und – falls `ancsrc` existiert – als ST-2038-Pakete in den TS geben.
fn hook_anc_encoder(pipeline: &gst::Pipeline, status: &Arc<Mutex<Option<crate::anc::AncStatus>>>) {
    use gst::glib::translate::IntoGlib;
    let Some(pad) = pipeline.by_name("vencq").and_then(|q| q.static_pad("sink")) else { return };
    let src = pipeline.by_name("ancsrc").and_then(|s| s.downcast::<gst_app::AppSrc>().ok());
    let st = status.clone();
    pad.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
        let Some(gst::PadProbeData::Buffer(buf)) = &info.data else { return gst::PadProbeReturn::Ok };
        let tc = buf.meta::<gstreamer_video::VideoTimeCodeMeta>().map(|m| {
            let t = m.tc();
            crate::anc::Timecode {
                hours: t.hours() as u8,
                minutes: t.minutes() as u8,
                seconds: t.seconds() as u8,
                frames: t.frames() as u8,
                drop_frame: t.flags().contains(gstreamer_video::VideoTimeCodeFlags::DROP_FRAME),
            }
        });
        let wide = pad
            .current_caps()
            .and_then(|c| c.structure(0).and_then(|s| Some((s.get::<i32>("width").ok()?, s.get::<i32>("height").ok()?))))
            .is_none_or(|(w, h)| w * 9 >= h * 16);
        let afd = buf.meta::<gstreamer_video::VideoAFDMeta>().map(|m| (m.afd().into_glib() as u8, wide));
        let mut packets = Vec::new();
        if let Some(tc) = &tc {
            packets.push(crate::anc::atc_packet(tc, 9));
        }
        if let Some((code, w)) = afd {
            packets.push(crate::anc::afd_packet(code, w, 11));
        }
        let mut s = st.lock().unwrap();
        let s = s.get_or_insert_with(Default::default);
        s.timecode = tc.map(|t| t.to_string());
        s.afd = afd.map(|(c, w)| crate::anc::afd_label(c, w));
        if let (Some(src), false) = (&src, packets.is_empty()) {
            let rt = pad
                .sticky_event::<gst::event::Segment>(0)
                .and_then(|e| e.segment().downcast_ref::<gst::ClockTime>().and_then(|seg| buf.pts().and_then(|p| seg.to_running_time(p))));
            if let Some(rt) = rt {
                // ein Puffer je Zeile (alignment=line)
                for p in &packets {
                    let mut b = gst::Buffer::from_slice(crate::anc::st2038_encode(std::slice::from_ref(p)));
                    b.get_mut().unwrap().set_pts(rt);
                    if src.push_buffer(b).is_ok() {
                        s.packets += 1;
                    }
                }
            }
        }
        gst::PadProbeReturn::Ok
    });
}

/// Decoder: ST-2038-Pakete aus dem TS zerlegen und Timecode/AFD anzeigen.
fn hook_anc_decoder(pad: &gst::Pad, status: &Arc<Mutex<Option<crate::anc::AncStatus>>>) {
    let st = status.clone();
    pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
        let Some(gst::PadProbeData::Buffer(buf)) = &info.data else { return gst::PadProbeReturn::Ok };
        let Ok(map) = buf.map_readable() else { return gst::PadProbeReturn::Ok };
        let packets = crate::anc::st2038_decode(&map);
        let mut s = st.lock().unwrap();
        let s = s.get_or_insert_with(Default::default);
        for p in &packets {
            if let Some(tc) = crate::anc::parse_atc(p) {
                s.timecode = Some(tc.to_string());
            }
            if let Some((c, w)) = crate::anc::parse_afd(p) {
                s.afd = Some(crate::anc::afd_label(c, w));
            }
        }
        s.packets += packets.len() as u64;
        gst::PadProbeReturn::Ok
    });
}

fn count_frames(pad: &gst::Pad, counters: &Arc<Counters>) {
    let c = counters.clone();
    pad.add_probe(gst::PadProbeType::BUFFER, move |pad, _| {
        if c.frames.fetch_add(1, Ordering::Relaxed) % 25 == 0 {
            if let Some(caps) = pad.current_caps() {
                if let Some(s) = caps.structure(0) {
                    if let (Ok(w), Ok(h)) = (s.get::<i32>("width"), s.get::<i32>("height")) {
                        *c.resolution.lock().unwrap() = Some((w, h));
                    }
                }
            }
        }
        gst::PadProbeReturn::Ok
    });
}

/// Helligkeit beim Zeigen (`handoff` kommt nach dem Takt-Warten). Bilder, die mehr
/// als 20 ms nach ihrer Zeit kommen, zählt `late_frames` – ein Bildschirm würde
/// sie verwerfen.
fn measure_luma(sink: &gst::Element, counters: &Arc<Counters>) {
    let c = counters.clone();
    sink.connect("handoff", false, move |args| {
        let sink = args.first().and_then(|v| v.get::<gst::Element>().ok());
        let pad = args.get(2).and_then(|v| v.get::<gst::Pad>().ok());
        if let Some(b) = args.get(1).and_then(|v| v.get::<gst::Buffer>().ok()) {
            if let (Some(sink), Some(pad)) = (sink, pad) {
                let rt = pad
                    .sticky_event::<gst::event::Segment>(0)
                    .and_then(|e| e.segment().clone().downcast::<gst::ClockTime>().ok())
                    .and_then(|seg| seg.to_running_time(b.pts()?));
                let lat = sink.downcast_ref::<gstreamer_base::BaseSink>().map(|s| gstreamer_base::prelude::BaseSinkExt::latency(s).nseconds() as i64).unwrap_or(0);
                let off: i64 = sink.property("ts-offset");
                if let (Some(rt), Some(now)) = (rt, sink.current_running_time())
                    && now.nseconds() as i64 - (rt.nseconds() as i64 + lat + off) > 20_000_000
                {
                    c.late_frames.fetch_add(1, Ordering::Relaxed);
                }
            }
            if let Ok(map) = b.map_readable() {
                let s = map.as_slice();
                if !s.is_empty() {
                    let sum: u64 = s.iter().map(|&x| x as u64).sum();
                    c.set_luma(sum as f64 / s.len() as f64);
                }
            }
        }
        None
    });
}

fn hook_preview(pipeline: &impl IsA<gst::Bin>, path: Option<PathBuf>) {
    let (Some(path), Some(sink)) = (path, pipeline.as_ref().by_name("preview")) else { return };
    let Ok(sink) = sink.downcast::<gst_app::AppSink>() else { return };
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |s| {
                let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                if let Some(buf) = sample.buffer() {
                    if let Ok(map) = buf.map_readable() {
                        let tmp = path.with_extension("tmp");
                        if std::fs::write(&tmp, map.as_slice()).is_ok() {
                            let _ = std::fs::rename(&tmp, &path);
                        }
                    }
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
}

fn set_props(el: &gst::Element, props: &[(&str, String)], events: &Events) {
    for (k, v) in props {
        if el.find_property(k).is_none() {
            tracing::debug!("{} kennt {k} nicht – übersprungen", el.name());
            continue;
        }
        if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| el.set_property_from_str(k, v))) {
            event(events, "warn", format!("{}: {k}={v} nicht gesetzt ({e:?})", el.name()));
        }
    }
}

/// Eine laufende Stufe der ABR-Leiter mit Bildzähler
struct AbrRung {
    resolution: String,
    bitrate_kbps: u32,
    frames: Arc<AtomicU64>,
    last: (Instant, u64),
    fps: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AbrStatus {
    pub resolution: String,
    pub bitrate_kbps: u32,
    /// codierte Bilder je Sekunde
    pub fps: f64,
}

const KEY_ALIGN: &str = "lz-keyalign";

/// ABR-Leiter einrichten: Encoder der Stufen wie den Haupt-Encoder einstellen,
/// Keyframes aller Bild-Encoder auf ein gemeinsames Raster legen und die
/// Segmentierer keine eigenen Keyframes anfordern lassen.
fn setup_abr(pipeline: &gst::Pipeline, cfg: &EncoderConfig, factory: &str, events: &Events) -> Vec<AbrRung> {
    let rungs = crate::hls::rungs(cfg);
    if rungs.is_empty() || pipeline.by_name("venc_r1").is_none() {
        return Vec::new();
    }
    let align = Arc::new(crate::hls::KeyAlign::new(cfg.video.gop_frames(), cfg.video.fps));
    let mut out = Vec::new();
    let encoders = std::iter::once(("venc".to_string(), None)).chain(rungs.iter().map(|r| (format!("venc_r{}", r.index), Some(r))));
    for (name, rung) in encoders {
        let Some(enc) = pipeline.by_name(&name) else { continue };
        if let Some(r) = rung {
            set_props(&enc, &caps::encoder_props(factory, r.bitrate_kbps, cfg.video.gop_frames()), events);
            set_props(&enc, &caps::option_props(factory, &cfg.video), events);
            let frames = Arc::new(AtomicU64::new(0));
            let f = frames.clone();
            enc.static_pad("src").unwrap().add_probe(gst::PadProbeType::BUFFER, move |_, _| {
                f.fetch_add(1, Ordering::Relaxed);
                gst::PadProbeReturn::Ok
            });
            out.push(AbrRung { resolution: format!("{}×{}", r.width, r.height), bitrate_kbps: r.bitrate_kbps, frames, last: (Instant::now(), 0), fps: 0.0 });
        }
        // x264 setzt sonst bei Szenenwechseln eigene Keyframes
        if factory == "x264enc" {
            let s: String = enc.property("option-string");
            enc.set_property("option-string", format!("{s}:scenecut=0").trim_start_matches(':'));
        }
        let a = align.clone();
        let st = Mutex::new(crate::hls::KeyState::default());
        enc.static_pad("sink").unwrap().add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
            if let Some(pts) = info.buffer().and_then(|b| b.pts())
                && a.should_force(&mut st.lock().unwrap(), pts.nseconds())
            {
                let ev = gstreamer_video::DownstreamForceKeyUnitEvent::builder().all_headers(true).build();
                pad.send_event(ev);
            }
            gst::PadProbeReturn::Ok
        });
    }
    for i in 0..=rungs.len() {
        let name = if i == 0 { "hlsv".to_string() } else { format!("hlsv{i}") };
        if let Some(s) = pipeline.by_name(&name).filter(|s| s.find_property("send-keyframe-requests").is_some()) {
            s.set_property("send-keyframe-requests", false);
        }
    }
    // SAFETY: Der Wert wird nur unter diesem Schlüssel und nur als Arc<KeyAlign> gelesen (force_keyframe).
    unsafe { pipeline.set_data(KEY_ALIGN, align) };
    event(events, "info", format!("ABR-Leiter: {} weitere Stufen", out.len()));
    out
}

struct StartError {
    source: String,
    text: String,
}

/// PLAYING abwarten und – beim Encoder – das erste codierte Bild. So fallen
/// Hardware-Encoder, die sich zwar laden, aber nicht öffnen lassen, sofort auf.
fn play_and_wait(pipeline: &gst::Pipeline, ready: impl Fn() -> bool, timeout: Duration) -> Result<(), StartError> {
    pipeline
        .set_state(gst::State::Playing)
        .map_err(|e| StartError { source: String::new(), text: format!("{e}") })?;
    let bus = pipeline.bus().expect("Pipeline ohne Bus");
    let deadline = Instant::now() + timeout;
    let mut playing = false;
    while Instant::now() < deadline {
        if let Some(msg) = bus.timed_pop(gst::ClockTime::from_mseconds(50)) {
            match msg.view() {
                gst::MessageView::Error(err) => {
                    return Err(StartError {
                        source: msg.src().map(|s| s.name().to_string()).unwrap_or_default(),
                        text: format!("{} ({})", err.error(), err.debug().unwrap_or_default()),
                    });
                }
                gst::MessageView::StateChanged(sc) if msg.src() == Some(pipeline.upcast_ref()) => {
                    playing |= sc.current() == gst::State::Playing;
                }
                _ => {}
            }
        }
        if playing && ready() {
            return Ok(());
        }
    }
    if playing {
        Ok(())
    } else {
        Err(StartError { source: String::new(), text: "Pipeline erreicht PLAYING nicht".into() })
    }
}

impl Channel {
    pub fn start(cfg: &Config, opts: &ChannelOptions) -> Result<Self> {
        match cfg.role {
            Role::Encoder => {
                let kind = cfg.encoder.input.kind;
                let devices = if kind == crate::config::InputKind::Test || kind.is_network() {
                    Vec::new()
                } else {
                    devices::decklink_devices()
                };
                Self::start_encoder(&cfg.encoder, &devices, opts)
            }
            Role::Decoder => Self::start_decoder(&cfg.decoder, opts),
            Role::Relay => Err(anyhow!("Die Empfangsstelle läuft ohne Kanal-Pipeline")),
        }
    }

    pub fn start_encoder(cfg: &EncoderConfig, devices: &[CaptureDevice], opts: &ChannelOptions) -> Result<Self> {
        let mut cfg_run = cfg.clone();
        // Keep local rehearsals isolated even when started through the API or scheduler.
        if cfg.rtmp.enabled && cfg.rtmp.local_test {
            cfg_run.rtmp.skip_srt = true;
            cfg_run.rtmp.portrait = false;
            cfg_run.input.net.mode = crate::config::NetMode::Transcode;
            cfg_run.outputs.clear();
            cfg_run.hls.enabled = false;
            cfg_run.rsp.enabled = false;
            cfg_run.record.enabled = false;
            cfg_run.captions.youtube.enabled = false;
        }
        if let Some(reason) = pipeline::output_error(&cfg_run) { bail!("{reason}"); }
        let mut publisher = None;
        // Untertitelzeilen je Sprache (Rücklesen aus dem 608-Strom): Aufnahme und HLS
        let (cues_main, cues_second): (crate::subtitles::CueStore, crate::subtitles::CueStore) = Default::default();
        if cfg_run.hls.enabled && !cfg_run.hls.dir.trim().is_empty() {
            // eindeutige Kennung je Start: Segmente überschreiben nichts, was ein Player noch lädt
            let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            cfg_run.hls.generation = format!("{:x}", ms % 0xff_ffff_ffff);
            let cfg = &cfg_run;
            let resume = crate::hls::prepare_dir(&cfg_run).with_context(|| format!("HLS-Ordner {}", cfg.hls.dir))?;
            let mut tasks: Vec<crate::hlsplaylist::Task> = Vec::new();
            let langs: Vec<crate::hlsvtt::Language> = crate::hlsvtt::names(&cfg_run)
                .into_iter()
                .zip([cues_main.clone(), cues_second.clone()])
                .map(|(name, cues)| crate::hlsvtt::Language { name, cues })
                .collect();
            if !langs.is_empty() {
                let mut w = crate::hlsvtt::VttWriter::new(&cfg_run, langs);
                tasks.push(Box::new(move || w.tick()));
            }
            if crate::dash::active(&cfg_run) {
                let mut w = crate::dash::DashWriter::new(&cfg_run);
                tasks.push(Box::new(move || w.tick()));
            }
            publisher = Some(crate::hlsplaylist::Publisher::start(
                PathBuf::from(cfg.hls.dir.trim()),
                crate::hls::rendition_names(&cfg_run),
                cfg.hls.playlist_length.max(3) as usize,
                resume,
                tasks,
            ));
        }
        let cfg = &cfg_run;
        crate::lzloudness::register();
        crate::plugin::register();
        crate::clearspeech::register();
        crate::tsmux::register();
        let events: Events = Arc::default();
        let input = devices::resolve_input(&cfg.input, devices);
        if let ResolvedInput::Net { kind, uri, passthrough: true, .. } = &input {
            return Self::start_passthrough(cfg, *kind, uri, input.label(), events);
        }
        if matches!(input, ResolvedInput::Net { .. }) && !caps::element_available("fallbacksrc") {
            bail!("fallbacksrc fehlt (gst-plugins-rs) – bitte nachinstallieren");
        }
        if !caps::element_available("fallbackswitch") {
            bail!("fallbackswitch fehlt (gst-plugins-rs) – bitte nachinstallieren");
        }
        let mut candidates = caps::encoder_candidates(cfg.video.codec, &cfg.video.encoder);
        let needs_tiles = cfg.video.codec == Codec::Av1 && cfg.video.width >= 3840 && cfg.video.height >= 2160;
        if needs_tiles {
            candidates.retain(|e| caps::av1_uhd(e.factory));
            if candidates.is_empty() { bail!("AV1 in 4K benötigt zwei Kachelspalten. av1enc oder vaav1enc installieren."); }
        }
        if pipeline::interlaced_output(cfg) {
            // Halbbild-Kodierung kann hier nur x264
            candidates.retain(|e| e.factory == "x264enc");
        }
        // 10 bit bzw. 4:2:2: nur Encoder, die das können (z. B. H.264 → x264 statt VideoToolbox)
        candidates.retain(|e| caps::supports_chroma(e.factory, cfg.video.chroma));
        if candidates.is_empty() {
            bail!("Kein Encoder für {:?} gefunden", cfg.video.codec);
        }
        let aac = caps::aac_encoder();
        if cfg.audio.enabled && aac.is_none() {
            event(&events, "warn", "Kein AAC-Encoder gefunden – Ton bleibt aus.");
        }
        let image_ok = cfg.standby.pattern == StandbyPattern::Image && Path::new(&cfg.standby.image_path).is_file();
        if cfg.standby.pattern == StandbyPattern::Image && !image_ok && !cfg.standby.image_path.is_empty() {
            event(&events, "warn", format!("Standbild {} nicht lesbar – nehme Farbbalken.", cfg.standby.image_path));
        }
        let rtmp = pipeline::rtmp_active(cfg) && (cfg.rtmp.local_test || caps::element_available("rtmp2sink"));
        let record_location = if cfg.record.enabled {
            let dir = if cfg.record.dir.trim().is_empty() {
                std::env::temp_dir().join("lz-streamer-aufnahmen")
            } else {
                PathBuf::from(cfg.record.dir.trim())
            };
            std::fs::create_dir_all(&dir).with_context(|| format!("Aufnahmeordner {} nicht anlegbar", dir.display()))?;
            let ext = match cfg.record.container {
                crate::config::RecordContainer::Ts => "ts",
                crate::config::RecordContainer::Mp4 => "mp4",
            };
            let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
            Some(dir.join(format!("lz-{stamp}_%03d.{ext}")).to_string_lossy().to_string())
        } else {
            None
        };
        if matches!(input, ResolvedInput::Test) && cfg.input.kind != crate::config::InputKind::Test {
            event(&events, "info", "Keine DeckLink/UltraStudio gefunden – sende Testbild.");
        }

        let mut last_err = anyhow!("kein Encoder versucht");
        for (i, enc) in candidates.iter().enumerate() {
            let parts = EncoderParts { input: &input, encoder: enc.factory, aac, image_ok, rtmp, record: record_location.as_deref() };
            let desc = pipeline::encoder_description(cfg, &parts);
            tracing::debug!("Encoder-Pipeline wird aufgebaut");
            let pipeline = match gst::parse::launch(&desc) {
                Ok(p) => p.downcast::<gst::Pipeline>().map_err(|_| anyhow!("keine Pipeline"))?,
                Err(err) => {
                    last_err = anyhow!("Pipeline mit {} nicht baubar: {err}", enc.factory);
                    continue;
                }
            };
            let counters: Arc<Counters> = Arc::default();
            let encoded = Arc::new(AtomicU64::new(0));

            let venc = pipeline.by_name("venc").unwrap();
            set_props(&venc, &caps::encoder_props(enc.factory, cfg.video.bitrate_kbps, cfg.video.gop_frames()), &events);
            set_props(&venc, &caps::option_props(enc.factory, &cfg.video), &events);
            for (k, v) in caps::extra_props(&cfg.video.extra) {
                if venc.find_property(&k).is_none() {
                    event(&events, "warn", format!("Zusatzparameter {k}: {} kennt ihn nicht", enc.factory));
                    continue;
                }
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| venc.set_property_from_str(&k, &v))).is_err() {
                    event(&events, "warn", format!("Zusatzparameter {k}={v} nicht gesetzt"));
                }
            }
            if needs_tiles {
                let (property, value) = caps::av1_tiles(enc.factory).unwrap();
                for el in std::iter::once(venc.clone()).chain(pipeline.by_name("venc2")) {
                    el.set_property(property, value);
                }
            }
            count_frames(&venc.static_pad("sink").unwrap(), &counters);
            {
                let e = encoded.clone();
                venc.static_pad("src").unwrap().add_probe(gst::PadProbeType::BUFFER, move |_, _| {
                    e.fetch_add(1, Ordering::Relaxed);
                    gst::PadProbeReturn::Ok
                });
            }
            let srt = pipeline.by_name("srtout").or_else(|| pipeline.by_name("tscounter")).unwrap();
            if srt.has_property("passphrase") && !cfg.srt.passphrase.is_empty() {
                srt.set_property("passphrase", &cfg.srt.passphrase);
            }
            if srt.has_property("streamid") && !cfg.srt.streamid.is_empty() {
                srt.set_property("streamid", &cfg.srt.streamid);
            }
            count_bytes(&srt.static_pad("sink").unwrap(), &counters);
            for sw in ["vsw", "asw"] {
                if let Some(pad) = pipeline.by_name(sw).and_then(|s| s.static_pad("sink_1")) {
                    pad.set_property("priority", 1u32);
                }
                if let Some(pad) = pipeline.by_name(sw).and_then(|s| s.static_pad("sink_0")) {
                    pad.set_property("priority", 0u32);
                }
            }
            let abr = setup_abr(&pipeline, cfg, enc.factory, &events);
            hook_preview(&pipeline, opts.preview_path.clone());
            configure_audio(&pipeline, cfg);
            let anc_status: Arc<Mutex<Option<crate::anc::AncStatus>>> = Arc::default();
            if cfg.anc.st2038 || cfg.anc.stamp_timecode {
                hook_anc_encoder(&pipeline, &anc_status);
            }
            let frame_clock: FrameClock = Arc::default();
            if cfg.anc.scte35 {
                hook_frame_clock(&pipeline, &frame_clock);
            }
            let cc = Arc::new(CaptionCounter {
                youtube: crate::ytcaptions::YtSender::spawn(&cfg.captions.youtube),
                cues: cues_main.clone(),
                ..Default::default()
            });
            count_captions(&venc.static_pad("sink").unwrap(), &cc);
            hook_recording_cues(&pipeline, &cc, "");
            if let Some(v2) = pipeline.by_name("venc2") {
                set_props(&v2, &caps::encoder_props(enc.factory, cfg.video.bitrate_kbps, cfg.video.gop_frames()), &events);
                set_props(&v2, &caps::option_props(enc.factory, &cfg.video), &events);
            }
            if let Some(sink) = pipeline.by_name("cctext").and_then(|s| s.downcast::<gst_app::AppSink>().ok()) {
                let c = cc.clone();
                sink.set_callbacks(
                    gst_app::AppSinkCallbacks::builder()
                        .new_sample(move |s| {
                            let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                            if let Some(t) = sample.buffer().and_then(|b| b.map_readable().ok().map(|m| String::from_utf8_lossy(m.as_slice()).trim().to_string())) {
                                if !t.is_empty() {
                                    *c.text.lock().unwrap() = Some(t);
                                }
                            }
                            Ok(gst::FlowSuccess::Ok)
                        })
                        .build(),
                );
            }
            let gfx = match pipeline.by_name("gfx") {
                Some(el) => match crate::gfx::FrameReceiver::listen(&cfg.graphics.layer_ports(), cfg.video.width, cfg.video.height) {
                    Ok(r) => {
                        if r.ports.len() < cfg.graphics.layer_ports().len() {
                            event(&events, "warn", format!("Grafik-Port {} für Ebene 2 belegt – nur Untertitel-Ebene", cfg.graphics.layer_ports()[1]));
                        }
                        r.attach(&el);
                        if let Some(e2) = pipeline.by_name("gfx").filter(|e| e != &el) {
                            r.attach(&e2);
                        }
                        Some(r)
                    }
                    Err(e) => {
                        event(&events, "warn", format!("Grafik-Ports {:?} nicht frei: {e} – ohne Grafik", cfg.graphics.layer_ports()));
                        None
                    }
                },
                None => None,
            };
            if let Some(rec) = pipeline.by_name("rec") {
                if cfg.record.container == crate::config::RecordContainer::Mp4 {
                    // fragmentiert: Datei bleibt lesbar, auch wenn der Prozess hart endet
                    rec.set_property("muxer-properties", gst::Structure::builder("p").field("fragment-duration", 1000u32).build());
                }
            }
            crate::rsp::attach_spool(&pipeline, &cfg.rsp);
            let audio = cfg.audio.enabled && aac.is_some();
            let rtmp_sender = rtmp.then(|| RtmpSender::new(&pipeline, cfg.video.codec, if cfg.rtmp.local_test { "" } else { cfg.rtmp.url.trim() }, audio, None,false));
            let portrait_sender = (rtmp && !cfg.rtmp.local_test && crate::portrait::active(cfg)).then(|| {
                RtmpSender::new(&pipeline, cfg.video.codec, cfg.rtmp.portrait_url.trim(), audio, Some(crate::portrait::Portrait::new(cfg, enc.factory)),false)
            });

            let e2 = encoded.clone();
            match play_and_wait(&pipeline, move || e2.load(Ordering::Relaxed) > 0, Duration::from_secs(6)) {
                Ok(()) => {
                    if encoded.load(Ordering::Relaxed) == 0 {
                        event(&events, "warn", "Noch kein codiertes Bild – Eingang liefert nichts?");
                    }
                    event(
                        &events,
                        "ok",
                        format!("Encoder läuft: {} · {} · {}", enc.label, input.label(), if pipeline.by_name("tscounter").is_some() { "RTMP".into() } else { format!("SRT {}", cfg.srt.uri()) }),
                    );
                    let asr = (cfg.captions.source == crate::config::CaptionSource::Speech).then(|| {
                            let (w, c) = (pipeline.downgrade(), cc.clone());
                            let mut acfg = cfg.captions.asr.clone();
                            if cfg.captions.second_active() && acfg.threads == 0 {
                                acfg.threads = 6;
                            }
                            crate::asr::AsrRunner::new(
                                &pipeline,
                                "asr_tap",
                                acfg,
                                Arc::new(move |t: String, at: Option<u64>| {
                                    if let Some(p) = w.upgrade() {
                                        push_caption_at(&p, &c, &t, at);
                                    }
                                }),
                            )
                        });
                    let second = cfg.captions.second_active().then(|| {
                        let cc2 = Arc::new(CaptionCounter { cues: cues_second.clone(), ..Default::default() });
                        hook_recording_cues(&pipeline, &cc2, "2");
                        let speech = cfg.captions.source == crate::config::CaptionSource::Speech;
                        let mut acfg = cfg.captions.asr.clone();
                        acfg.translate = true;
                        // eigenes Modell neben dem der Hauptsprache, Kerne geteilt
                        let model = cfg.captions.second.model.trim();
                        if !model.is_empty() && model != acfg.model {
                            acfg.model_path = std::path::Path::new(&acfg.model_path)
                                .with_file_name(format!("ggml-{model}.bin"))
                                .to_string_lossy()
                                .into_owned();
                            acfg.model = model.to_string();
                        }
                        acfg.threads = 4;
                        let (w, c) = (pipeline.downgrade(), cc2.clone());
                        let runner = speech.then(|| crate::asr::AsrRunner::new(
                            &pipeline,
                            "asr_tap2",
                            acfg,
                            Arc::new(move |t: String, at: Option<u64>| {
                                if let Some(p) = w.upgrade() {
                                    push_caption_to(&p, "ccin2", &c, &t, at);
                                }
                            }),
                        ));
                        SecondLanguage { asr: runner, cc: cc2, language: cfg.captions.second.language.clone(), written: None }
                    });
                    let mut ch = Channel {
                        role: Role::Encoder,
                        second,
                        pipeline:pipeline.clone(),
                        counters,
                        events,
                        started: Instant::now(),
                        last_tick: (Instant::now(), 0, 0),
                        rates: (0.0, 0.0),
                        input: input.label(),
                        encoder: Some(*enc),
                        codec: Arc::new(Mutex::new(Some(cfg.video.codec))),
                        prev_standby: None,
                        connlog: Default::default(),
                        prev_connected: false,
                        rtmp: rtmp_sender,
                        backup: cfg.rtmp.backup_target().filter(|_|rtmp).map(|url|RtmpSender::new(&pipeline,cfg.video.codec,&url,audio,None,true)),
                        portrait: portrait_sender,
                        stopped: false,
                        recording: None,
                        asr,
                        gfx,
                        caption_seen: None,
                        rec_start_ns: 0,
                        cues_written: None,
                        pull: None,
                        net_in: None,
                        abr,
                        publisher: publisher.take(),
                        anc: anc_status.clone(),
                        scte: None,
                        next_cue_id: 0,
                        frame_clock: frame_clock.clone(),
                        uploader: (cfg.hls.enabled && !cfg.hls.upload_url.trim().is_empty() && !cfg.hls.dir.trim().is_empty()).then(|| {
                            crate::hlsupload::Uploader::start(
                                PathBuf::from(cfg.hls.dir.trim()),
                                cfg.hls.upload_url.trim().to_string(),
                                cfg.hls.upload_header.clone(),
                                cfg.hls.upload_delete,
                            )
                        }),
                        cc,
                        outputs: cfg
                            .outputs
                            .iter()
                            .enumerate()
                            .filter(|(_, o)| o.enabled)
                            .map(|(j, o)| (format!("out{j}"), o.name.clone(), output_target(o)))
                            .collect(),
                        tracks: Arc::new(Mutex::new(
                            crate::audio::effective_tracks(&cfg.audio.tracks)
                                .iter()
                                .enumerate()
                                .map(|(i, t)| TrackInfo {
                                    index: i as u32,
                                    language: Some(t.language.clone()),
                                    name: Some(t.name.clone()),
                                    selected: i == 0,
                                    target: t.leveler.enabled.then_some(t.leveler.target),
                                    ..Default::default()
                                })
                                .collect(),
                        )),
                    };
                    for r in ch.rtmp.iter_mut().chain(ch.portrait.iter_mut()).chain(ch.backup.iter_mut()) {
                        r.mode=cfg.rtmp.latency;
                        r.start(&ch.events);
                    }
                    return Ok(ch);
                }
                Err(e) => {
                    let _ = pipeline.set_state(gst::State::Null);
                    // VideoToolbox can reject caps while the upstream source reports the error.
                    let encoder_fault = e.source == "venc" || e.source.is_empty() || e.text.contains("enc")
                        || (enc.hardware && e.text.contains("not-negotiated"));
                    if encoder_fault && i + 1 < candidates.len() {
                        event(
                            &events,
                            "warn",
                            format!("{} nicht nutzbar ({}) – weiter mit {}", enc.label, e.text, candidates[i + 1].label),
                        );
                        last_err = anyhow!(e.text);
                        continue;
                    }
                    bail!("Start fehlgeschlagen ({}): {}", e.source, e.text);
                }
            }
        }
        Err(last_err)
    }

    /// Gateway: Netz-TS unverändert auf die Ausgänge. Ohne Neukodierung gibt
    /// es kein Standbild; fällt die Quelle aus, stehen die Ausgänge, bis sie zurück ist.
    fn start_passthrough(cfg: &EncoderConfig, kind: crate::config::InputKind, uri: &str, label: String, events: Events) -> Result<Self> {
        if pipeline::rtmp_active(cfg) {
            event(&events, "warn", "RTMP-Ausgang nur beim Neukodieren – beim Durchreichen bleibt er aus.");
        }
        let desc = pipeline::passthrough_description(cfg, kind, uri);
        tracing::debug!("Gateway-Pipeline wird aufgebaut");
        let pipeline = gst::parse::launch(&desc)
            .context("Gateway-Pipeline nicht baubar")?
            .downcast::<gst::Pipeline>()
            .map_err(|_| anyhow!("keine Pipeline"))?;
        let counters: Arc<Counters> = Arc::default();
        let srt = pipeline.by_name("srtout").unwrap();
        if !cfg.srt.passphrase.is_empty() {
            srt.set_property("passphrase", &cfg.srt.passphrase);
        }
        if !cfg.srt.streamid.is_empty() {
            srt.set_property("streamid", &cfg.srt.streamid);
        }
        count_bytes(&srt.static_pad("sink").unwrap(), &counters);
        let net_in = Arc::new(AtomicU64::new(0));
        if let Some(pad) = pipeline.by_name("netq").and_then(|q| q.static_pad("sink")) {
            let n = net_in.clone();
            pad.add_probe(gst::PadProbeType::BUFFER | gst::PadProbeType::BUFFER_LIST, move |_, info| {
                let len = match &info.data {
                    Some(gst::PadProbeData::Buffer(b)) => b.size(),
                    Some(gst::PadProbeData::BufferList(l)) => l.calculate_size(),
                    _ => 0,
                };
                n.fetch_add(len as u64, Ordering::Relaxed);
                gst::PadProbeReturn::Ok
            });
        }
        play_and_wait(&pipeline, || true, Duration::from_secs(6)).map_err(|e| anyhow!("Start fehlgeschlagen ({}): {}", e.source, e.text))?;
        event(&events, "ok", format!("Gateway läuft: {label} → SRT {}", cfg.srt.uri()));
        Ok(Channel {
            second: None,
            role: Role::Encoder,
            pipeline,
            counters,
            events,
            started: Instant::now(),
            last_tick: (Instant::now(), 0, 0),
            rates: (0.0, 0.0),
            input: label,
            encoder: None,
            codec: Arc::default(),
            prev_standby: None,
                        connlog: Default::default(),
            prev_connected: false,
            rtmp: None,
            backup:None,
            portrait: None,
            stopped: false,
            recording: None,
            outputs: cfg
                .outputs
                .iter()
                .enumerate()
                .filter(|(_, o)| o.enabled)
                .map(|(j, o)| (format!("out{j}"), o.name.clone(), output_target(o)))
                .collect(),
            tracks: Arc::default(),
            cc: Arc::default(),
            asr: None,
            gfx: None,
            caption_seen: None,
            rec_start_ns: 0,
            cues_written: None,
            net_in: Some((net_in, 0, None)),
            pull: None,
            abr: Vec::new(),
            publisher: None,
            uploader: None,
            anc: Arc::default(),
            scte: None,
            next_cue_id: 0,
            frame_clock: Arc::default(),
        })
    }

    pub fn start_decoder(cfg: &DecoderConfig, opts: &ChannelOptions) -> Result<Self> {
        let events: Events = Arc::default();
        let counters: Arc<Counters> = Arc::default();
        let codec: Arc<Mutex<Option<Codec>>> = Arc::default();
        let tracks: Arc<Mutex<Vec<TrackInfo>>> = Arc::default();
        let from_relay = cfg.source == crate::rsp::DecoderSource::Relay;
        let desc = if cfg.source == crate::rsp::DecoderSource::Rist {
            // RIST liefert RTP; mehrere Wege werden zusammengeführt, Doppeltes verworfen
            format!(
                "ristsrc name=srtin bonding-addresses={} receiver-buffer={} \
                 caps=\"application/x-rtp,media=video,encoding-name=MP2T,clock-rate=90000,payload=33\" \
                 ! rtpmp2tdepay ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! tsdemux name=demux latency={}",
                pipeline::quote(&crate::config::rist_paths(None, &cfg.rist.paths)),
                cfg.rist.buffer_ms.clamp(50, 10_000),
                cfg.demux_latency_ms
            )
        } else if from_relay {
            // Bytes kommen getaktet vom Zuspieler (Aufnahmezeit + Verzögerung)
            format!(
                "appsrc name=srtin is-live=true format=bytes do-timestamp=true block=false max-bytes=16000000 \
                 ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 ! tsdemux name=demux latency={}",
                cfg.demux_latency_ms
            )
        } else {
            format!(
                "srtsrc name=srtin uri={} latency={} ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=2000000000 \
                 ! tsdemux name=demux latency={}",
                pipeline::quote(&cfg.srt.uri()),
                cfg.srt.latency_ms,
                cfg.demux_latency_ms
            )
        };
        let pipeline = gst::parse::launch(&desc)?.downcast::<gst::Pipeline>().map_err(|_| anyhow!("keine Pipeline"))?;
        let srt = pipeline.by_name("srtin").unwrap();
        if cfg.source == crate::rsp::DecoderSource::Srt && !cfg.srt.passphrase.is_empty() {
            srt.set_property("passphrase", &cfg.srt.passphrase);
        }
        if cfg.source == crate::rsp::DecoderSource::Srt && !cfg.srt.streamid.is_empty() {
            srt.set_property("streamid", &cfg.srt.streamid);
        }
        count_bytes(&srt.static_pad("src").unwrap(), &counters);

        let demux = pipeline.by_name("demux").unwrap();
        let weak = pipeline.downgrade();
        let (c2, e2, k2, cfg2, prev) = (counters.clone(), events.clone(), codec.clone(), cfg.clone(), opts.preview_path.clone());
        let t2 = tracks.clone();
        let cc: Arc<CaptionCounter> = Arc::default();
        let cc2 = cc.clone();
        let anc: Arc<Mutex<Option<crate::anc::AncStatus>>> = Arc::default();
        let anc2 = anc.clone();
        let ts_off = if cfg.source != crate::rsp::DecoderSource::Srt { 0 } else { -(cfg.srt.latency_ms as i64) * 1_000_000 };
        demux.connect_pad_added(move |_, pad| {
            let Some(pipeline) = weak.upgrade() else { return };
            let name = pad
                .current_caps()
                .or_else(|| Some(pad.query_caps(None)))
                .and_then(|c| c.structure(0).map(|s| s.name().to_string()))
                .unwrap_or_default();
            let branch = match name.as_str() {
                "video/x-h264" | "video/x-h265" => {
                    let codec = if name == "video/x-h264" { Codec::H264 } else { Codec::H265 };
                    let mut list = caps::decoder_candidates(codec);
                    if cfg2.decoder != "auto" && caps::element_available(&cfg2.decoder) {
                        list.insert(0, Box::leak(cfg2.decoder.clone().into_boxed_str()));
                    }
                    let Some(dec) = list.into_iter().next() else {
                        event(&e2, "error", format!("Kein Decoder für {name}"));
                        return;
                    };
                    *k2.lock().unwrap() = Some(codec);
                    event(&e2, "info", format!("Videostrom {name}, Decoder {dec}"));
                    pipeline::decoder_video_branch(codec, dec, cfg2.output, cfg2.device, &cfg2.deck_mode, ts_off, (cfg2.show_captions, cfg2.cc_line, cfg2.caption_channel))
                }
                "audio/mpeg" => {
                    // Alle Tonspuren auf einen Umschalter, ausgegeben wird eine.
                    // So bleibt die Wahl live änderbar, und ein vom Demuxer
                    // verworfenes Pad (Programmwechsel beim Einstieg) stört nicht.
                    let asel = match pipeline.by_name("asel") {
                        Some(a) => a,
                        None => {
                            let Ok(asel) = gst::ElementFactory::make("input-selector").name("asel").property("sync-streams", false).build() else { return };
                            let branch = pipeline::decoder_audio_branch(cfg2.output, cfg2.audio, cfg2.device, ts_off);
                            let Ok(bin) = gst::parse::bin_from_description(&branch, true) else { return };
                            if pipeline.add_many([&asel, bin.upcast_ref()]).is_err() || asel.link(&bin).is_err() {
                                event(&e2, "error", "Tonausgabe nicht baubar");
                                return;
                            }
                            let _ = bin.sync_state_with_parent();
                            let _ = asel.sync_state_with_parent();
                            asel
                        }
                    };
                    let Some(sel_pad) = asel.request_pad_simple("sink_%u") else { return };
                    {
                        let mut list = t2.lock().unwrap();
                        let index = list.len() as u32;
                        list.push(TrackInfo {
                            index,
                            demux_pad: pad.name().to_string(),
                            sel_pad: sel_pad.name().to_string(),
                            ..Default::default()
                        });
                    }
                    // Sprachkennung kommt als Tag-Ereignis aus dem PMT-Deskriptor
                    let (t3, a3, c3, dp) = (t2.clone(), asel.clone(), cfg2.clone(), pad.name().to_string());
                    pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
                        if let Some(gst::PadProbeData::Event(ev)) = &info.data {
                            if let gst::EventView::Tag(tag) = ev.view() {
                                let tags = tag.tag();
                                let mut list = t3.lock().unwrap();
                                if let Some(t) = list.iter_mut().find(|t| t.demux_pad == dp) {
                                    if let Some(l) = tags.get::<gst::tags::LanguageCode>() {
                                        t.language = Some(l.get().to_string());
                                    }
                                    if let Some(n) = tags.get::<gst::tags::Title>() {
                                        t.name = Some(n.get().to_string());
                                    }
                                }
                                select_audio(&a3, &mut list, &c3.audio_language, c3.audio_track);
                            }
                        }
                        gst::PadProbeReturn::Ok
                    });
                    pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, |_, info| match &info.data {
                        Some(gst::PadProbeData::Event(ev)) if ev.type_() == gst::EventType::Eos => gst::PadProbeReturn::Drop,
                        _ => gst::PadProbeReturn::Ok,
                    });
                    if let Err(e) = pad.link(&sel_pad) {
                        event(&e2, "error", format!("Tonspur nicht verknüpfbar: {e:?}"));
                    }
                    select_audio(&asel, &mut t2.lock().unwrap(), &cfg2.audio_language, cfg2.audio_track);
                    return;
                }
                "meta/x-st-2038" => {
                    hook_anc_decoder(pad, &anc2);
                    "fakesink sync=false async=false".to_string()
                }
                _ => "fakesink sync=false".to_string(),
            };
            let bin = match gst::parse::bin_from_description(&branch, true) {
                Ok(b) => b,
                Err(e) => {
                    event(&e2, "error", format!("Zweig für {name} nicht baubar: {e}"));
                    return;
                }
            };
            if let Some(vc) = bin.by_name("vconv") {
                count_frames(&vc.static_pad("sink").unwrap(), &c2);
            }
            if cfg2.output == OutputKind::None {
                if let Some(vs) = bin.by_name("vsink") {
                    measure_luma(&vs, &c2);
                }
            }
            hook_preview(&bin, prev.clone());
            hook_caption_text(&bin, &cc2);
            if pipeline.add(&bin).is_err() {
                return;
            }
            let _ = bin.sync_state_with_parent();
            // tsdemux schickt beim Einstieg mitten in einen Strom gelegentlich
            // EOS über ein Pad, bevor dessen Zweig Caps hatte (osxaudiosink:
            // „not negotiated before eos“ → Kanal-Neustart). Hier schlucken;
            // ein echtes Streamende meldet srtsrc selbst.
            pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, |_, info| match &info.data {
                Some(gst::PadProbeData::Event(ev)) if ev.type_() == gst::EventType::Eos => gst::PadProbeReturn::Drop,
                _ => gst::PadProbeReturn::Ok,
            });
            if let Some(sink) = bin.static_pad("sink") {
                if let Err(e) = pad.link(&sink) {
                    event(&e2, "error", format!("Verknüpfen von {name} fehlgeschlagen: {e:?}"));
                }
            }
        });

        let (t4, c4, w4) = (tracks.clone(), cfg.clone(), pipeline.downgrade());
        demux.connect_pad_removed(move |_, pad| {
            let Some(pipeline) = w4.upgrade() else { return };
            let Some(asel) = pipeline.by_name("asel") else { return };
            let mut list = t4.lock().unwrap();
            if let Some(pos) = list.iter().position(|t| t.demux_pad == pad.name().as_str()) {
                let t = list.remove(pos);
                if let Some(p) = asel.static_pad(&t.sel_pad) {
                    asel.release_request_pad(&p);
                }
                for (i, t) in list.iter_mut().enumerate() {
                    t.index = i as u32;
                }
                select_audio(&asel, &mut list, &c4.audio_language, c4.audio_track);
            }
        });

        // Ausgabepuffer: Demux-Puffer plus Reserve. Die SRT-Latenz ist hier
        // bewusst nicht enthalten (siehe ts-offset oben).
        pipeline.set_latency(gst::ClockTime::from_mseconds((cfg.demux_latency_ms + cfg.output_buffer_ms) as u64));
        pipeline.set_state(gst::State::Playing).context("Decoder-Pipeline startet nicht")?;
        let pull = if from_relay {
            let r = &cfg.relay;
            let _ = std::fs::create_dir_all(&r.cache_dir);
            crate::rsp::prune_cache(std::path::Path::new(&r.cache_dir), 48);
            let fetcher = crate::rsp::Fetcher::spawn(r.clone());
            let (ctl, feed) = (Arc::new(crate::rsp::FeedControl::default()), Arc::new(Mutex::new(crate::rsp::FeedStatus::default())));
            let appsrc = srt.clone().downcast::<gst_app::AppSrc>().map_err(|_| anyhow!("appsrc"))?;
            crate::rsp::spawn_feeder(
                crate::rsp::DirSource { root: r.cache_dir.clone().into(), session: r.session.clone() },
                r.delay_s as u64 * 1000,
                ctl.clone(),
                feed.clone(),
                Box::new(move |data, _, _| {
                    let _ = appsrc.push_buffer(gst::Buffer::from_slice(data.to_vec()));
                }),
            );
            event(&events, "ok", format!("Decoder holt von {} (Verzögerung {} s)", r.url, r.delay_s));
            Some(PullRun { fetch: fetcher.status.clone(), _fetcher: fetcher, ctl, feed })
        } else {
            event(&events, "ok", format!("Decoder wartet auf {}", cfg.srt.uri()));
            None
        };
        Ok(Channel {
            second: None,
            role: Role::Decoder,
            pipeline,
            counters,
            events,
            started: Instant::now(),
            last_tick: (Instant::now(), 0, 0),
            rates: (0.0, 0.0),
            input: if from_relay { format!("Empfangsstelle {}", cfg.relay.url) } else { format!("SRT {}", cfg.srt.uri()) },
            encoder: None,
            codec,
            prev_standby: None,
                        connlog: Default::default(),
            prev_connected: false,
            rtmp: None,
            backup:None,
            portrait: None,
            stopped: false,
            recording: None,
            outputs: Vec::new(),
            tracks,
            cc,
            asr: None,
            gfx: None,
            caption_seen: None,
            rec_start_ns: 0,
            cues_written: None,
            pull,
            net_in: None,
            abr: Vec::new(),
            publisher: None,
            uploader: None,
            anc,
            scte: None,
            next_cue_id: 0,
            frame_clock: Arc::default(),
        })
    }

    fn update_loudness(&mut self, i: usize, mut l: crate::loudness::Loudness) {
        let mut list = self.tracks.lock().unwrap();
        // Decoder: lvl0 misst die ausgegebene Spur
        let idx = if self.role == Role::Decoder { list.iter().position(|t| t.selected) } else { Some(i) };
        let Some(t) = idx.and_then(|i| list.get_mut(i)) else { return };
        let silent = l.momentary.is_none_or(|m| m < crate::loudness::SILENCE_LUFS);
        let prev = t.loudness.as_ref().map(|p| p.silent_s).unwrap_or(0.0);
        l.silent_s = if silent { prev + 0.5 } else { 0.0 };
        t.loudness = Some(l);
    }

    /// `.srt` und `.vtt` neben dem aktuellen Aufnahme-Segment nachführen.
    fn update_sidecars(&mut self) {
        if self.pipeline.by_name("rec").is_none() {
            // ohne Aufnahme genügt HLS-WebVTT ein kurzer Rückblick (es führt eine eigene Kopie)
            let trim = |c: &CaptionCounter| {
                let mut cues = c.cues.lock().unwrap();
                let newest = cues.last().map(|x| x.start_ns).unwrap_or(0);
                cues.retain(|x| x.start_ns + 60_000_000_000 > newest);
            };
            trim(&self.cc);
            if let Some(s) = &self.second {
                trim(&s.cc);
            }
            return;
        }
        let Some(rec) = self.recording.clone().or_else(|| self.newest_recording()) else { return };
        self.recording.get_or_insert(rec.clone());
        let start = self.rec_start_ns;
        sync_subtitle_files(&self.cc, &rec, start, &mut self.cues_written, None);
        if let Some(s) = self.second.as_mut() {
            sync_subtitle_files(&s.cc, &rec, start, &mut s.written, Some(&s.language));
        }
    }

    /// Neueste Datei zum Aufnahme-Muster (falls die Startmeldung beim
    /// Hochfahren schon verbraucht wurde).
    fn newest_recording(&self) -> Option<String> {
        let pattern = self.pipeline.by_name("rec")?.property::<Option<String>>("location")?;
        let path = PathBuf::from(&pattern);
        let dir = path.parent()?;
        let prefix = path.file_name()?.to_string_lossy().split('%').next()?.to_string();
        std::fs::read_dir(dir)
            .ok()?
            .filter_map(|e| e.ok())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with(&prefix) && (n.ends_with(".ts") || n.ends_with(".mp4"))
            })
            .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
            .map(|e| e.path().to_string_lossy().to_string())
    }

    pub fn counters(&self) -> &Arc<Counters> {
        &self.counters
    }

    pub fn pipeline(&self) -> &gst::Pipeline {
        &self.pipeline
    }

    pub fn command(&mut self, cmd: &ChildCmd) {
        match cmd {
            ChildCmd::Seek{wall_ms}=>if let Some(p)=&self.pull{p.ctl.seek.store(*wall_ms,Ordering::Relaxed);},
            ChildCmd::Listen=>{},
            ChildCmd::Signal { lost } => {
                for v in ["sigv", "siga"] {
                    if let Some(el) = self.pipeline.by_name(v) {
                        el.set_property("drop", *lost);
                    }
                }
                event(&self.events, "info", if *lost { "Signalverlust nachgestellt" } else { "Eingang wieder freigegeben" });
            }
            ChildCmd::Keyframe => self.force_keyframe(),
            ChildCmd::Scte35 { cue } => self.send_cue(cue),
            ChildCmd::Caption { text } => self.push_caption(text),
            ChildCmd::Caption2 { text } => self.push_caption2(text),
            ChildCmd::Control { path, cfg } => self.apply_control(path, cfg),
            ChildCmd::CatchUp => {
                if let Some(p) = &self.pull {
                    p.ctl.catch_up.store(true, Ordering::Relaxed);
                }
            }
            ChildCmd::Stop => self.stop(),
        }
    }

    /// Text in die Live-Untertitelquelle schieben. Anzeigedauer nach Länge
    /// (Pop-on braucht eine Dauer, Roll-up ignoriert sie).
    pub fn push_caption(&self, text: &str) {
        if !push_caption_text(&self.pipeline, &self.cc, text) {
            event(&self.events, "warn", "Untertitelquelle steht nicht auf „live“");
        }
    }

    /// Eigenschaft live umstellen: Stummschalten der Untertitel oder die Ton-Elemente neu einstellen
    pub fn apply_control(&mut self, path: &str, cfg: &Config) {
        self.cc.muted.store(cfg.encoder.captions.muted, Ordering::Relaxed);
        if let Some(s) = &self.second {
            s.cc.muted.store(cfg.encoder.captions.muted, Ordering::Relaxed);
        }
        configure_audio(&self.pipeline, &cfg.encoder);
        event(&self.events, "info", format!("Umgestellt: {path}"));
    }

    pub fn push_caption2(&self, text: &str) {
        let ok = self.second.as_ref().is_some_and(|s| push_caption_to(&self.pipeline, "ccin2", &s.cc, text, None));
        if !ok {
            event(&self.events, "warn", "Zweite Untertitelsprache ist nicht eingeschaltet");
        }
    }

    /// Zeilen der Übersetzung (zweite Sprache, für Messungen).
    pub fn asr2_phrases(&self) -> Vec<crate::asr::Phrase> {
        self.second.as_ref().and_then(|s| s.asr.as_ref()).map(|a| a.phrases.lock().unwrap().clone()).unwrap_or_default()
    }

    /// Zeilen der Spracherkennung (für Messungen).
    pub fn asr_phrases(&self) -> Vec<crate::asr::Phrase> {
        self.asr.as_ref().map(|a| a.phrases.lock().unwrap().clone()).unwrap_or_default()
    }

    /// Decoder: jede Untertitel-Anzeige mit Zeitpunkt (für Messungen).
    pub fn captions_shown(&self) -> Vec<(Instant, String)> {
        self.cc.shown.lock().unwrap().clone()
    }

    /// Laufzeit der Pipeline zu einem Zeitpunkt (ns), über die gemeinsame Systemuhr.
    pub fn running_ns_at(&self, at: Instant) -> Option<u64> {
        let now_rt = self.pipeline.current_running_time()?.nseconds();
        let back = Instant::now().saturating_duration_since(at).as_nanos() as u64;
        Some(now_rt.saturating_sub(back))
    }

    /// Spracherkennung abstürzen lassen (Test „Kanal läuft weiter“).
    pub fn crash_asr(&mut self) {
        if let Some(a) = self.asr.as_mut() {
            a.crash();
        }
    }

    pub fn force_keyframe(&self) {
        force_keyframe(&self.pipeline);
    }

    /// SCTE-35-Cue: Splice-Punkt = jetzt + Vorlauf (Laufzeit). mpegtsmux setzt die
    /// PTS, der Encoder legt an genau diese Stelle ein IDR-Bild.
    fn send_cue(&mut self, cue: &crate::scte35::Cue) {
        let Some(mux) = self.pipeline.by_name("mux").filter(|m| m.has_property("scte-35-pid") && m.property::<u32>("scte-35-pid") != 0) else {
            event(&self.events, "warn", "SCTE-35 ist aus (Ancillary → SCTE-35-PID)");
            return;
        };
        let Some(now) = self.pipeline.current_running_time() else { return };
        let mut splice = now + crate::scte35::effective_preroll(cue);
        // auf den Zeitpunkt eines Bilds legen, sonst läge das IDR bis zu ein Bild dahinter
        if let Some((last, dur)) = *self.frame_clock.lock().unwrap() {
            if dur.nseconds() > 0 && splice > last {
                let n = (splice - last).nseconds().div_ceil(dur.nseconds());
                splice = last + dur * n;
            }
        }
        self.next_cue_id += 1;
        let id = cue.event_id.unwrap_or(self.next_cue_id);
        if let Some(sink) = self.pipeline.by_name("venc").and_then(|e| e.static_pad("sink")) {
            let ev = gstreamer_video::DownstreamForceKeyUnitEvent::builder().running_time(splice).all_headers(true).build();
            sink.send_event(ev);
        }
        if crate::scte35::send(&mux, cue, id, splice) {
            let s = self.scte.get_or_insert_with(Default::default);
            s.sent += 1;
            s.last_event_id = Some(id);
            s.last_splice_ms = Some(splice.mseconds());
            s.last_kind = Some(cue.kind);
            event(&self.events, "info", format!("SCTE-35 {} (Nr. {id}) in {} ms", if cue.kind == crate::scte35::CueKind::Out { "Werbung" } else { "Rückkehr" }, (splice - now).mseconds()));
        } else {
            event(&self.events, "warn", "SCTE-35-Cue nicht gesendet");
        }
    }

    pub fn stop(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        if let Some(u) = self.uploader.as_mut() {
            u.stop();
        }
        for r in self.rtmp.iter_mut().chain(self.portrait.iter_mut()).chain(self.backup.iter_mut()) {
            r.stop();
        }
        if let Some(a) = self.asr.as_mut() {
            a.stop();
        }
        if let Some(a) = self.second.as_mut().and_then(|s| s.asr.as_mut()) {
            a.stop();
        }
        if self.pipeline.by_name("rec").is_some() {
            self.update_sidecars();
        }
        if std::env::var("LZS_STOP_DEBUG").is_ok() {
            eprintln!("vor EOS");
        }
        if let Some(rec) = self.pipeline.by_name("rec") {
            // Aufnahme sauber abschließen: EOS nur in den Mitschnitt schicken
            // (ein EOS an die ganze Pipeline blockiert an Live-Quellen, deren
            // Streaming-Thread gerade wartet), dann auf „Fragment geschlossen“ warten.
            // Bild zuerst: der Ton läuft dem Bild voraus und wartet in splitmuxsink
            // auf es; ein EOS am Ton zuerst blockiert so lange.
            let mut pads = rec.sink_pads();
            pads.sort_by_key(|p| p.name() != "video");
            for pad in pads {
                let t = Instant::now();
                pad.send_event(gst::event::Eos::new());
                if std::env::var("LZS_STOP_DEBUG").is_ok() {
                    eprintln!("EOS {} {:?}", pad.name(), t.elapsed());
                }
            }
            if let Some(bus) = self.pipeline.bus() {
                let end = Instant::now() + Duration::from_secs(3);
                while Instant::now() < end {
                    let Some(msg) = bus.timed_pop(gst::ClockTime::from_mseconds(100)) else { continue };
                    if let gst::MessageView::Element(e) = msg.view() {
                        if e.structure().is_some_and(|s| s.name() == "splitmuxsink-fragment-closed") {
                            break;
                        }
                    }
                }
            }
        }
        let t = Instant::now();
        let _ = self.pipeline.set_state(gst::State::Null);
        if std::env::var("LZS_STOP_DEBUG").is_ok() {
            eprintln!("Null nach {:?}", t.elapsed());
        }
        if let Some(p) = self.publisher.as_mut() {
            p.stop();
        }
    }

    /// Bus leeren, Zustände vergleichen, Status bauen. Etwa zweimal pro Sekunde aufrufen.
    pub fn poll(&mut self) -> Vec<ChildMsg> {
        let mut out = Vec::new();
        let bus = self.pipeline.bus().unwrap();
        while let Some(msg) = bus.pop() {
            match msg.view() {
                gst::MessageView::Error(err) => {
                    let src = msg.src().map(|s| s.name().to_string()).unwrap_or_default();
                    out.push(ChildMsg::Fatal {
                        text: format!("{src}: {} ({})", err.error(), err.debug().unwrap_or_default()),
                    });
                }
                gst::MessageView::Warning(w) => {
                    let src = msg.src().map(|s| s.name().to_string()).unwrap_or_default();
                    event(&self.events, "warn", format!("{src}: {}", w.error()));
                }
                gst::MessageView::Eos(_) => out.push(ChildMsg::Fatal { text: "Strom zu Ende (EOS)".into() }),
                gst::MessageView::Element(e) => {
                    let src = msg.src().map(|s| s.name().to_string()).unwrap_or_default();
                    if let (Some(i), Some(l)) = (
                        src.strip_prefix("lvl").and_then(|n| n.parse::<usize>().ok()),
                        e.structure().and_then(crate::loudness::from_message),
                    ) {
                        self.update_loudness(i, l);
                    }
                    if let Some(st) = e.structure() {
                        if st.name() == "splitmuxsink-fragment-opened" {
                            if let Ok(loc) = st.get::<String>("location") {
                                event(&self.events, "info", format!("Aufnahme: {loc}"));
                                // altes Segment fertig schreiben, dann neu beginnen
                                self.update_sidecars();
                                self.recording = Some(loc);
                                self.rec_start_ns = st.get::<u64>("running-time").unwrap_or(0);
                                self.cues_written = None;
                                if let Some(s) = self.second.as_mut() {
                                    s.written = None;
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        for r in self.rtmp.iter_mut().chain(self.portrait.iter_mut()).chain(self.backup.iter_mut()) {
            r.poll(&self.events);
        }
        // Untertitel: neuen Text melden (Renderer) und Rückfall-Einblendung steuern
        let cur = self.cc.text.lock().unwrap().clone();
        if let Some(t) = cur {
            if self.caption_seen.as_ref().is_none_or(|(s, _)| *s != t) {
                out.push(ChildMsg::Caption { text: t.clone() });
                self.caption_seen = Some((t, Instant::now()));
            }
        }
        self.update_sidecars();
        let mut text_fallback = false;
        if let Some(ov) = self.pipeline.by_name("cctxt") {
            let graphic = self.gfx.as_ref().is_some_and(|g| g.has_graphic());
            let fresh = self.caption_seen.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(6));
            match (graphic, fresh) {
                (false, Some((t, _))) => {
                    if ov.property::<Option<String>>("text").as_deref() != Some(t.as_str()) {
                        ov.set_property("text", t.as_str());
                    }
                    ov.set_property("silent", false);
                    text_fallback = true;
                }
                _ => ov.set_property("silent", true),
            }
        }
        if let Some(a) = self.asr.as_mut() {
            for t in a.poll() {
                event(&self.events, if t.contains("läuft") { "ok" } else { "warn" }, t);
            }
        }
        if let Some(a) = self.second.as_mut().and_then(|s| s.asr.as_mut()) {
            for t in a.poll() {
                event(&self.events, if t.contains("läuft") { "ok" } else { "warn" }, format!("Übersetzung: {t}"));
            }
        }

        let standby = self
            .pipeline
            .by_name("vsw")
            .and_then(|s| s.property::<Option<gst::Pad>>("active-pad"))
            .map(|p| p.name() == "sink_1");
        if let Some(sb) = standby {
            if self.prev_standby.is_some_and(|p| p != sb) || (self.prev_standby.is_none() && sb && self.counters.frames.load(Ordering::Relaxed) > 0) {
                if sb {
                    event(&self.events, "warn", "Signal weg – Standbild läuft, Ausgang bleibt stehen");
                } else {
                    event(&self.events, "ok", "Signal zurück – Eingang wieder auf Sendung");
                }
            }
            self.prev_standby = Some(sb);
        }
        let deck_signal = self.pipeline.by_name("capsrc").map(|c| c.property::<bool>("signal"));
        let input_format = self
            .pipeline
            .by_name("capsrc")
            .or_else(|| self.pipeline.by_name("testsrc"))
            .and_then(|c| c.static_pad("src"))
            .or_else(|| self.pipeline.by_name("netsrc").filter(|_| self.net_in.is_none()).and_then(|c| c.static_pad("video_0")))
            .and_then(|p| p.current_caps())
            .and_then(|c| c.structure(0).map(describe_video))
            .map(|f| if self.pipeline.by_name("testsrc").is_some() { format!("{f} (Testbild)") } else { f });

        let srt_el = self.pipeline.by_name(if self.role == Role::Encoder { "srtout" } else { "srtin" });
        let srt = srt_el.as_ref().map(stats::read).unwrap_or_default();
        let connected = srt.connected || (self.role == Role::Decoder && self.counters.bytes.load(Ordering::Relaxed) > 0);
        if connected != self.prev_connected {
            if connected {
                event(&self.events, "ok", "Gegenstelle verbunden");
            } else {
                event(&self.events, "warn", "Gegenstelle getrennt");
            }
            self.prev_connected = connected;
        }

        let now = Instant::now();
        if self.role == Role::Encoder || srt_el.is_some() {
            self.connlog.observe(self.started.elapsed().as_secs_f64(), srt.connected, srt.rtt_ms, self.rates.1, None);
        }
        let frames = self.counters.frames.load(Ordering::Relaxed);
        let bytes = self.counters.bytes.load(Ordering::Relaxed);
        let dt = now.duration_since(self.last_tick.0).as_secs_f64();
        if dt >= 0.9 {
            self.rates = (
                (frames - self.last_tick.2) as f64 / dt,
                (bytes - self.last_tick.1) as f64 * 8.0 / 1000.0 / dt,
            );
            self.last_tick = (now, bytes, frames);
        }
        // Gateway: Signal heißt „Daten kommen an“ (bis 1 s Lücke)
        let net_signal = self.net_in.as_mut().map(|(n, last, seen)| {
            let now_bytes = n.load(Ordering::Relaxed);
            if now_bytes > *last {
                *seen = Some(Instant::now());
            }
            *last = now_bytes;
            seen.is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        });
        if let Some(ok) = net_signal {
            if self.prev_standby.is_some_and(|p| p == ok) || (self.prev_standby.is_none() && ok) {
                if ok {
                    event(&self.events, "ok", "Netzquelle liefert");
                } else {
                    event(&self.events, "warn", "Netzquelle weg – Ausgänge stehen, bis sie zurück ist");
                }
            }
            self.prev_standby = Some(!ok);
        }
        for r in &mut self.abr {
            let n = r.frames.load(Ordering::Relaxed);
            let dt = now.duration_since(r.last.0).as_secs_f64();
            if dt >= 0.9 {
                r.fps = (n - r.last.1) as f64 / dt;
                r.last = (now, n);
            }
        }
        let signal = match (deck_signal, standby, self.role) {
            _ if net_signal.is_some() => if net_signal == Some(true) { "ok" } else { "lost" },
            (Some(true), Some(false), _) => "ok",
            (Some(false), _, _) | (_, Some(true), _) => "lost",
            (None, Some(false), _) => "ok",
            (_, _, Role::Decoder) if self.rates.0 > 0.0 => "ok",
            (_, _, Role::Decoder) if frames > 0 => "lost",
            _ => "unknown",
        };
        let status = ChannelStatus {
            tr101290:self.counters.ts.latest(),
            role: self.role,
            input: self.input.clone(),
            encoder: self.encoder.map(|e| e.factory.to_string()),
            encoder_label: self.encoder.map(|e| e.label.to_string()),
            encoder_hw: self.encoder.is_some_and(|e| e.hardware),
            codec: *self.codec.lock().unwrap(),
            signal: signal.into(),
            standby: standby.unwrap_or(false),
            frames,
            fps: (self.rates.0 * 10.0).round() / 10.0,
            bytes,
            bitrate_kbps: self.rates.1.round(),
            resolution: self.counters.resolution.lock().unwrap().map(|(w, h)| format!("{w}×{h}")),
            input_format,
            srt,
            portrait_left_pct: self.portrait.as_ref().and_then(|r| {
                let crop = r.pipeline.as_ref()?.by_name("reframe")?;
                Some(100.0 * f64::from(crop.property::<i32>("left")) / f64::from(r.portrait.as_ref()?.width))
            }),
            live: self.rtmp.iter_mut().chain(self.portrait.iter_mut()).chain(self.backup.iter_mut()).map(RtmpSender::diagnostics).collect(),
            rtmp_transport: self.rtmp.iter().chain(self.portrait.iter()).chain(self.backup.iter())
                .map(|r| (r.last_bytes, r.acked)).collect(),
            rtmp: self.rtmp.as_ref().map(|r| match &self.portrait {
                Some(p) => format!("16:9 {} · 9:16 {}", r.state, p.state),
                None => r.state.clone(),
            }),
            outputs: self
                .outputs
                .iter()
                .map(|(el, name, target)| {
                    let st = target
                        .starts_with("srt://")
                        .then(|| self.pipeline.by_name(el))
                        .flatten()
                        .map(|e| stats::read(&e));
                    OutputStatus {
                        name: name.clone(),
                        target: target.clone(),
                        connected: st.as_ref().map(|s| s.connected),
                        rtt_ms: st.as_ref().and_then(|s| s.rtt_ms),
                        lost: st.as_ref().map(|s| s.lost).unwrap_or(0),
                    }
                })
                .collect(),
            recording: self.recording.clone().or_else(|| self.newest_recording()),
            audio_tracks: {
                let mut t = self.tracks.lock().unwrap().clone();
                for (i, tr) in t.iter_mut().enumerate() {
                    tr.leveler_gain = self
                        .pipeline
                        .by_name(&format!("lev{i}"))
                        .and_then(|e| e.downcast::<crate::lzloudness::LzLoudness>().ok())
                        .and_then(|l| l.gain());
                    tr.clear_speech = self
                        .pipeline
                        .by_name(&format!("cs{i}"))
                        .and_then(|e| e.downcast::<crate::clearspeech::LzClearSpeech>().ok())
                        .and_then(|c| c.status());
                    // Plugin-Plätze sind je Spur nummeriert; deaktivierte fehlen in der Pipeline
                    tr.plugins = (0..16)
                        .filter_map(|j| self.pipeline.by_name(&format!("plug{i}_{j}")))
                        .filter_map(|e| e.downcast::<crate::plugin::LzPlugin>().ok())
                        .map(|p| p.status())
                        .collect();
                }
                t
            },
            graphics: self.gfx.as_ref().map(|g| GfxStatus {
                renderer_connected: g.connected(),
                graphic_visible: g.has_graphic(),
                frame_port: g.port(),
                frame_ports: g.ports.clone(),
                layer2_visible: g.layer_visible(1),
                text_fallback,
            }),
            captions: CaptionStatus {
                second_text:self.second.as_ref().and_then(|s|s.cc.text.lock().unwrap().clone()),
                asr: self.asr.as_ref().map(|a| a.status()),
                translation: self.second.as_ref().and_then(|s| s.asr.as_ref()).map(|a| a.status()),
                frames: self.cc.frames.load(Ordering::Relaxed),
                present: self.cc.last.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(2)),
                text: self.cc.text.lock().unwrap().clone(),
                youtube: self.cc.youtube.as_ref().map(|y| y.status.lock().unwrap().clone()),
            },
            luma: self.counters.luma(),
            uptime_s: self.started.elapsed().as_secs_f64().round(),
            playout: self.pull.as_ref().map(|p| {
                // je einmal sperren (std-Mutex ist nicht wiedereintrittsfähig)
                let mut feed = p.feed.lock().unwrap().clone();
                let fetch = p.fetch.lock().unwrap().clone();
                feed.cues=fetch.cues.clone();
                crate::rsp::PlayoutStatus {
                    destinations: vec![crate::rsp::DestStatus {
                        name: "Empfangsstelle".into(),
                        target: fetch.session.clone().unwrap_or_default(),
                        state: match (fetch.connected, fetch.last_error) {
                            (true, _) => "verbunden".into(),
                            (false, Some(e)) => format!("Fehler: {e}"),
                            (false, None) => "verbindet".into(),
                        },
                        bytes: fetch.fetched,
                        delay_s: feed.current_delay_s,
                    }],
                    feed,
                }
            }),
            abr: self.abr.iter().map(|r| AbrStatus { resolution: r.resolution.clone(), bitrate_kbps: r.bitrate_kbps, fps: (r.fps * 10.0).round() / 10.0 }).collect(),
            hls_upload: self.uploader.as_ref().map(|u| u.status()),
            connlog: self.connlog.clone(),
            anc: self.anc.lock().unwrap().clone(),
            scte35: self.scte.clone(),
        };
        out.splice(0..0, self.events.lock().unwrap().drain(..));
        out.push(ChildMsg::Status(status));
        out
    }
}

/// „1920×1080p50“ bzw. „1920×1080i25“ aus Video-Caps.
pub fn describe_video(s: &gst::StructureRef) -> String {
    let w = s.get::<i32>("width").unwrap_or(0);
    let h = s.get::<i32>("height").unwrap_or(0);
    let fps = s.get::<gst::Fraction>("framerate").ok().map(|f| f.numer() as f64 / f.denom().max(1) as f64);
    let interlaced = s.get::<&str>("interlace-mode").is_ok_and(|m| m != "progressive");
    let fps = fps.map(|f| if (f - f.round()).abs() < 0.01 { format!("{}", f.round()) } else { format!("{f:.2}") });
    format!("{w}×{h}{}{}", if interlaced { "i" } else { "p" }, fps.unwrap_or_default())
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.stop();
    }
}

fn force_keyframe(pipeline: &gst::Pipeline) {
    // Mit ABR-Leiter alle Stufen auf demselben Bild, sonst nur den Haupt-Encoder
    // SAFETY: unter KEY_ALIGN liegt nur ein Arc<KeyAlign> (setup_abr).
    if let Some(a) = unsafe { pipeline.data::<Arc<crate::hls::KeyAlign>>(KEY_ALIGN) } {
        unsafe { a.as_ref() }.request_now();
        return;
    }
    if let Some(src) = pipeline.by_name("venc").and_then(|e| e.static_pad("src")) {
        let ev = gstreamer_video::UpstreamForceKeyUnitEvent::builder().all_headers(true).build();
        src.send_event(ev);
    }
}

// ---------------------------------------------------------------- RTMP

#[derive(Default)]
struct RtmpTaps {
    v: Option<gst_app::AppSrc>,
    a: Option<gst_app::AppSrc>,
    need_key: bool,
    congestion:bool,
}

/// Zeitstempel eines Abgriffs auf Laufzeit umrechnen. Encoder legen ihr
/// Segment oft 1000 h nach vorn (Platz für negative DTS); die Teil-Pipeline
/// hinter appsrc kennt dieses Segment nicht. Ohne Umrechnung liegt das Bild
/// 1000 h hinter dem Ton und flvmux schreibt nur Ton.
fn to_running_time(buf: &mut gst::BufferRef, seg: &gst::FormattedSegment<gst::ClockTime>) {
    let pts = buf.pts().and_then(|t| seg.to_running_time(t));
    // DTS vor Segmentbeginn (B-Bilder) gibt es in FLV nicht: auf PTS zurückfallen
    let dts = buf.dts().and_then(|t| seg.to_running_time(t)).or(if buf.dts().is_some() { pts } else { None });
    buf.set_pts(pts);
    buf.set_dts(dts);
}

/// RTMP läuft als eigene kleine Pipeline. Bricht sie ab, versucht sie es
/// nach einer Pause erneut – SRT läuft davon unberührt weiter.
struct RtmpSender {
    timing: Arc<Mutex<crate::live::Timing>>,
    backup:bool,
    mode: crate::config::LatencyMode,
    rate_sample: (Instant,u64),
    failures: u32,
    connected_at: Instant,
    codec: Codec,
    acked: u64,
    progress: Instant,
    portrait: Option<crate::portrait::Portrait>,
    url: String,
    audio: bool,
    main: gst::Pipeline,
    taps: Arc<Mutex<RtmpTaps>>,
    pipeline: Option<gst::Pipeline>,
    retry_at: Option<Instant>,
    bytes: Arc<AtomicU64>,
    last_bytes: u64,
    state: String,
}

impl RtmpSender {
    fn new(main: &gst::Pipeline, codec: Codec, url: &str, audio: bool, portrait: Option<crate::portrait::Portrait>,backup:bool) -> Self {
        let taps: Arc<Mutex<RtmpTaps>> = Arc::default();
        let timing = Arc::new(Mutex::new(crate::live::Timing::default()));
        if portrait.is_none() {crate::live::attach(main,&timing);}
        let names = if backup {("backup_v","backup_a")}else if portrait.is_some() { ("portrait_v", "portrait_a") } else { ("rtmp_v", "rtmp_a") };
        for (name, is_video) in [(names.0, true), (names.1, false)] {
            let Some(sink) = main.by_name(name).and_then(|s| s.downcast::<gst_app::AppSink>().ok()) else { continue };
            let meter=timing.clone();
            let t = taps.clone();
            sink.set_callbacks(
                gst_app::AppSinkCallbacks::builder()
                    .new_sample(move |s| {
                        let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                        let mut taps = t.lock().unwrap();
                        let Some(mut buf) = sample.buffer_owned() else { return Ok(gst::FlowSuccess::Ok) };
                        if let Some(seg) = sample.segment().and_then(|s| s.downcast_ref::<gst::ClockTime>().cloned()) {
                            to_running_time(buf.make_mut(), &seg);
                        }
                        let mut timing = meter.lock().unwrap();
                        let limit = timing.live.limit_ms;
                        if let Some(pts)=buf.pts() {
                            if is_video {
                                let age=s.current_running_time().and_then(|now|now.checked_sub(pts)).map(|d|d.mseconds());
                                timing.video(pts.mseconds(),Instant::now(),age);
                            } else { timing.audio(pts.mseconds()); }
                        }
                        let saturated=limit>0 && taps.v.iter().chain(taps.a.iter()).any(|s|s.property::<u64>("current-level-time")>=limit*1_000_000);
                        if saturated {taps.need_key=true;taps.congestion=true;}
                        if is_video && (saturated || (taps.need_key && buf.flags().contains(gst::BufferFlags::DELTA_UNIT))) {
                            if taps.congestion {timing.live.dropped+=1;}
                            return Ok(gst::FlowSuccess::Ok);
                        }
                        drop(timing);
                        if is_video {
                            taps.need_key = false;
                            taps.congestion=false;
                        } else if taps.need_key {
                            return Ok(gst::FlowSuccess::Ok);
                        }
                        let src = if is_video { taps.v.clone() } else { taps.a.clone() };
                        drop(taps);
                        if let Some(src) = src {
                            if src.caps().is_none() {
                                src.set_caps(sample.caps().map(|c| c.to_owned()).as_ref());
                            }
                            let _ = src.push_buffer(buf);
                        }
                        Ok(gst::FlowSuccess::Ok)
                    })
                    .build(),
            );
        }
        RtmpSender {
            backup, timing, mode: Default::default(), failures:0, connected_at:Instant::now(),rate_sample:(Instant::now(),0),
            codec, acked: 0, progress: Instant::now(),
            portrait,
            url: url.to_string(),
            audio,
            main: main.clone(),
            taps,
            pipeline: None,
            retry_at: None,
            bytes: Arc::default(),
            last_bytes: 0,
            state: "startet".into(),
        }
    }

    fn description(&self) -> String {
        let video = self.portrait.as_ref().map(|p| p.chain()).unwrap_or_default();
        pipeline::rtmp_mux(&self.url, self.audio, &video, self.codec)
    }

    fn start(&mut self, events: &Events) {
        self.start_pipeline(events, &self.description());
    }

    fn diagnostics(&mut self) -> crate::live::Live {
        let taps=self.taps.lock().unwrap();
        let queued=taps.v.iter().chain(taps.a.iter()).map(|s|s.property::<u64>("current-level-time")/1_000_000).max().unwrap_or(0);
        let queued=queued+self.pipeline.as_ref().and_then(|p|p.by_name("flvsrc")).map(|s|s.property::<u64>("current-level-time")/1_000_000).unwrap_or(0);
        let mut t=self.timing.lock().unwrap();
        t.adapt(self.mode,queued);
        t.live.state=self.state.clone();
        t.live.target=if self.backup {"Backup"}else if self.portrait.is_some() {"9:16"}else{"16:9"}.into();
        let dt=self.rate_sample.0.elapsed().as_secs_f64();
        if dt>=0.5 {
            t.live.kbps=(!self.url.is_empty() && self.pipeline.is_some()).then(||(self.last_bytes.saturating_sub(self.rate_sample.1) as f64*0.008/dt) as u64);
            self.rate_sample=(Instant::now(),self.last_bytes);
        }
        t.live.clone()
    }

    fn start_pipeline(&mut self, events: &Events, desc: &str) {
        let p = match gst::parse::launch(desc).map(|e| e.downcast::<gst::Pipeline>()) {
            Ok(Ok(p)) => p,
            _ => {
                self.state = "Fehler: RTMP-Pipeline nicht baubar".into();
                return;
            }
        };
        if self.backup {
            if let Some((_, key)) = self.url.split_once("/live2?backup=1/") {
                if let Some(sink) = p.by_name("rtmpout").filter(|s| s.has_property("application") && s.has_property("stream")) {
                    sink.set_property("application", "live2?backup=1");
                    sink.set_property("stream", key);
                }
            }
        }
        if let Some(sink)=p.by_name("rtmpout").filter(|s|s.has_property("flash-version")){
            sink.set_property("flash-version",crate::INGEST_IDENT);
        }
        let (mux,min,max)=self.mode.limits_ms();
        self.timing.lock().unwrap().live.limit_ms=min;
        if let Some(fm)=p.by_name("fm"){fm.set_property("latency",mux*1_000_000);}
        if let Some(src)=p.by_name("flvsrc"){src.set_property("max-time",max*1_000_000);}
        if self.codec == Codec::Av1 { crate::av1flv::attach(&p, self.audio); }
        if let Some(portrait) = &self.portrait {
            if let Some(enc) = p.by_name("vertical") {
                set_props(&enc, &portrait.props(), events);
            }
            portrait.attach(&p);
        }
        if let Some(clock) = self.main.clock() {
            p.use_clock(Some(&clock));
        }
        if let Some(bt) = self.main.base_time() {
            p.set_base_time(bt);
        }
        p.set_start_time(gst::ClockTime::NONE);
        if let Some(out) = p.by_name("rtmpout").and_then(|o| o.static_pad("sink")) {
            let b = self.bytes.clone();
            out.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
                if let Some(gst::PadProbeData::Buffer(buf)) = &info.data {
                    b.fetch_add(buf.size() as u64, Ordering::Relaxed);
                }
                gst::PadProbeReturn::Ok
            });
        }
        let get = |n: &str| p.by_name(n).and_then(|e| e.downcast::<gst_app::AppSrc>().ok());
        let (v, a) = (get("v"), get("a"));
        for src in v.iter().chain(a.iter()) {
            src.set_property("max-time",max*1_000_000);
            if self.portrait.is_some() && v.as_ref() == Some(src) {
                src.set_property("max-buffers", 2u64);
                src.set_max_bytes(0);
            } else {
                src.set_max_bytes(4_000_000);
            }
            if src.find_property("leaky-type").is_some() {
                src.set_property_from_str("leaky-type", "downstream");
            }
        }
        {
            let mut t = self.taps.lock().unwrap();
            t.v = v;
            t.a = a;
            t.need_key = true;
            t.congestion=false;
        }
        if p.set_state(gst::State::Playing).is_err() {
            self.fail(events, "RTMP startet nicht".into());
            return;
        }
        self.connected_at=Instant::now();
        self.rate_sample=(Instant::now(),0);
        self.pipeline = Some(p);
        self.last_bytes = 0;
        self.acked = 0;
        self.progress = Instant::now();
        self.state = "verbindet".into();
        if self.portrait.is_none() { force_keyframe(&self.main); }
        event(events, "info", format!("{} verbindet …", self.label()));
    }

    fn label(&self) -> &'static str {
        if self.backup {"RTMP Backup"}else if self.url.is_empty() { "Lokaler Test" } else if self.portrait.is_some() { "RTMP 9:16" } else { "RTMP" }
    }

    fn fail(&mut self, events: &Events, why: String) {
        {
            let mut t = self.taps.lock().unwrap();
            t.v = None;
            t.a = None;
        }
        if let Some(p) = self.pipeline.take() {
            let _ = p.set_state(gst::State::Null);
        }
        let delay=(2u64 << self.failures.min(4)).min(30);
        self.failures=self.failures.saturating_add(1);
        self.timing.lock().unwrap().live.retries+=1;
        self.retry_at = Some(Instant::now() + Duration::from_secs(delay));
        self.state = format!("Fehler, neuer Versuch in {delay} s: {why}");
        event(events, "warn", format!("{}: {why} – neuer Versuch in {delay} s", self.label()));
    }

    fn poll(&mut self, events: &Events) {
        if let Some(p) = self.pipeline.clone() {
            let bus = p.bus().unwrap();
            while let Some(msg) = bus.pop() {
                if let gst::MessageView::Error(err) = msg.view() {
                    // Classify locally. GStreamer debug strings can contain the stream key.
                    let detail = format!("{} {:?}", err.error(), err.debug()).to_ascii_lowercase();
                    let why = if detail.contains("already exists") || detail.contains("badname") {
                        "Stream belegt oder Key abgelehnt. Zweiten Sender und Stream-Key prüfen."
                    } else if detail.contains("denied") || detail.contains("authentication") || detail.contains("unauthorized") {
                        "Ziel lehnt den Zugriff ab. Stream-Key und Freigabe prüfen."
                    } else if detail.contains("tls") || detail.contains("certificate") {
                        "TLS-Verbindung fehlgeschlagen. Serveradresse und Systemzeit prüfen."
                    } else if detail.contains("not-negotiated") {
                        "Bild- oder Tonformat konnte nicht verarbeitet werden."
                    } else { "Verbindung unterbrochen. Netzwerk und Empfang beim Anbieter prüfen." };
                    self.fail(events, why.into());
                    return;
                }
            }
            // The input pad also sees buffers while RTMP is still connecting.
            // Count transport bytes for external destinations, not queued FLV.
            let local = self.url.is_empty();
            let b = if local {
                self.bytes.load(Ordering::Relaxed)
            } else {
                p.by_name("rtmpout").filter(|sink| sink.has_property("stats")).and_then(|sink| sink.property::<Option<gst::Structure>>("stats"))
                    .and_then(|stats| {
                        self.acked = stats.get::<u64>("out-bytes-acked").unwrap_or_default();
                        stats.get::<u64>("out-bytes-total").ok()
                    }).unwrap_or_default()
            };
            if b > self.last_bytes { self.progress = Instant::now(); if self.connected_at.elapsed().as_secs()>=30 {self.failures=0;} }
            if !local && self.progress.elapsed() > Duration::from_secs(15) {
                self.fail(events, "Keine Datenübertragung seit 15 Sekunden".into());
                return;
            }
            if !local && self.progress.elapsed() > Duration::from_secs(4) {
                self.state = "Datenfluss stockt".into();
            }
            let state = if local { "Test läuft" } else { "sendet" };
            if b > self.last_bytes && (local || b > 4096) && self.state != state {
                event(events, "ok", format!("{} · {state}", self.label()));
                self.state = state.into();
            }
            self.last_bytes = b;
        } else if self.retry_at.is_some_and(|t| Instant::now() >= t) {
            self.retry_at = None;
            self.start(events);
        }
    }

    fn stop(&mut self) {
        if let Some(p) = self.pipeline.take() {
            let _ = p.set_state(gst::State::Null);
        }
    }
}

// ---------------------------------------------------------------- Kindprozess

pub fn emit(msg: &ChildMsg) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = serde_json::to_writer(&mut out, msg);
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}

/// Hauptschleife des Kindprozesses: Status als JSON-Zeilen auf stdout,
/// Befehle als JSON-Zeilen von stdin. Endet stdin (Elternprozess weg),
/// beendet sich der Kanal selbst – keine verwaisten Prozesse.
pub fn run_child(cfg: Config, opts: ChannelOptions) -> i32 {
    if cfg.role == Role::Relay {
        return crate::rsp::run_relay_child(&cfg.relay);
    }
    let mut ch = match Channel::start(&cfg, &opts) {
        Ok(c) => c,
        Err(e) => {
            emit(&ChildMsg::Fatal { text: format!("{e:#}") });
            return 2;
        }
    };
    let demand=crate::listen::attach(&ch.pipeline,cfg.encoder.audio.input_channels,cfg.encoder.audio.listen);
    let (tx, rx) = std::sync::mpsc::channel::<Option<ChildCmd>>();
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Ok(cmd) = serde_json::from_str::<ChildCmd>(&line) {
                let _ = tx.send(Some(cmd));
            }
        }
        let _ = tx.send(None);
    });
    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                None | Some(ChildCmd::Stop) => {
                    ch.stop();
                    return 0;
                }
                Some(ChildCmd::Listen)=>demand.store(48000*4*3*cfg.encoder.audio.input_channels as u64,Ordering::Relaxed),
                Some(c) => ch.command(&c),
            }
        }
        for m in ch.poll() {
            emit(&m);
            if matches!(m, ChildMsg::Fatal { .. }) {
                ch.stop();
                return 2;
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enhanced_rtmp_local_output() {
        gst::init().unwrap();
        if std::process::Command::new("ffprobe").arg("-version").output().is_err() { return; }
        for (codec, factory, name) in [(Codec::H265, "x265enc", "hevc"), (Codec::Av1, "av1enc", "av1")] {
            if !caps::element_available(factory) || (codec == Codec::H265 && !caps::element_available("eflvmux")) { continue; }
            let mut cfg = EncoderConfig::default();
            cfg.input.kind = crate::config::InputKind::Test;
            cfg.video.codec = codec;
            cfg.video.encoder = factory.into();
            cfg.video.width = 640;
            cfg.video.height = 360;
            cfg.video.bitrate_kbps = 1800;
            cfg.video.fps = 25;
            cfg.rtmp.enabled = true;
            cfg.rtmp.local_test = true;
            let mut ch = Channel::start_encoder(&cfg, &[], &ChannelOptions::default()).unwrap();
            let file = std::env::temp_dir().join(format!("lz-enhanced-{}-{name}.flv", std::process::id()));
            let sender = ch.rtmp.as_mut().unwrap();
            sender.stop();
            let output = format!("filesink location={}", pipeline::quote(&file.to_string_lossy()));
            sender.start_pipeline(&ch.events, &sender.description().replacen("fakesink", &output, 1));
            for _ in 0..15 {
                std::thread::sleep(Duration::from_millis(150));
                ch.poll();
            }
            let state = ch.rtmp.as_ref().unwrap().state.clone();
            ch.stop();
            assert_eq!(state, "Test läuft", "{name}");
            let probe = std::process::Command::new("ffprobe").args(["-v","error","-show_entries","stream=codec_name,width,height","-of","csv=p=0"]).arg(&file).output().unwrap();
            let decoded = std::process::Command::new("ffmpeg").args(["-v", "error", "-xerror", "-i"])
                .arg(&file).args(["-map","0:v:0","-map","0:a:0","-f","null","-"]).output().unwrap();
            let _ = std::fs::remove_file(file);
            assert!(decoded.status.success(), "{name}: {}", String::from_utf8_lossy(&decoded.stderr));
            let streams = String::from_utf8_lossy(&probe.stdout);
            assert!(streams.contains("640,360") && streams.contains("aac") && streams.contains(name), "{name}: {streams} {:?}", probe.stderr);
        }
    }

    #[test]
    fn rtmp_transport_reports_bytes() {
        gst::init().unwrap();
        let sink = gst::ElementFactory::make("rtmp2sink").build().unwrap();
        let stats = sink.property::<Option<gst::Structure>>("stats").unwrap();
        assert_eq!(stats.get::<u64>("out-bytes-total").unwrap(), 0);
        assert_eq!(stats.get::<u64>("out-bytes-acked").unwrap(), 0);
    }

    #[test]
    fn portrait_simultaneous_flv_outputs() {
        gst::init().unwrap();
        if std::process::Command::new("ffprobe").arg("-version").output().is_err() { return; }
        let main = gst::parse::launch(
            "videotestsrc is-live=true pattern=ball ! video/x-raw,format=NV12,width=640,height=360,framerate=25/1 ! tee name=t \
             t. ! queue ! appsink name=portrait_v sync=false async=false \
             t. ! queue ! x264enc tune=zerolatency key-int-max=25 ! h264parse ! appsink name=rtmp_v sync=false async=false \
             audiotestsrc is-live=true ! audioconvert ! avenc_aac ! aacparse ! tee name=a \
             a. ! queue ! appsink name=portrait_a sync=false async=false \
             a. ! queue ! appsink name=rtmp_a sync=false async=false"
        ).unwrap().downcast::<gst::Pipeline>().unwrap();
        let mut cfg = EncoderConfig::default();
        cfg.video.width = 640;
        cfg.video.height = 360;
        cfg.video.fps = 25;
        cfg.rtmp.follow_motion = true;
        let mut outputs = [
            RtmpSender::new(&main, Codec::H264, "", true, None,false),
            RtmpSender::new(&main, Codec::H264, "", true, Some(crate::portrait::Portrait::new(&cfg, "x264enc")),false),
        ];
        main.set_state(gst::State::Playing).unwrap();
        let events = Events::default();
        let files = ["640,360", "720,1280"].map(|size| (size, std::env::temp_dir().join(format!("lz-test-{}-{size}.flv", std::process::id()))));
        for (r, (_, path)) in outputs.iter_mut().zip(&files) {
            let output = format!("filesink location={}", pipeline::quote(&path.to_string_lossy()));
            r.start_pipeline(&events, &r.description().replacen("fakesink", &output, 1));
        }
        std::thread::sleep(Duration::from_secs(3));
        main.set_state(gst::State::Null).unwrap();
        for r in &mut outputs { r.stop(); }
        for (size, file) in files {
            let probe = std::process::Command::new("ffprobe").args(["-v","error","-show_entries","stream=codec_name,width,height","-of","csv=p=0"]).arg(&file).output().unwrap();
            let _ = std::fs::remove_file(file);
            let streams = String::from_utf8_lossy(&probe.stdout);
            assert!(streams.contains(size) && streams.contains("aac") && streams.contains("h264"), "{size}: {streams}");
        }
    }

    #[test]
    fn child_protocol_roundtrip() {
        let m = ChildMsg::Event { level: "ok".into(), text: "x".into() };
        let s = serde_json::to_string(&m).unwrap();
        assert!(s.contains("\"type\":\"event\""));
        assert_eq!(serde_json::from_str::<ChildMsg>(&s).unwrap(), m);
        let c: ChildCmd = serde_json::from_str(r#"{"cmd":"signal","lost":true}"#).unwrap();
        assert_eq!(c, ChildCmd::Signal { lost: true });
    }

    #[test]
    fn luma_rise_detected_once() {
        let c = Counters::default();
        c.set_luma(10.0);
        assert!(c.luma_rise().is_none());
        c.set_luma(200.0);
        let t = c.luma_rise().unwrap();
        c.set_luma(210.0);
        assert_eq!(c.luma_rise(), Some(t));
    }

    #[test]
    fn rtmp_tap_timestamps_become_running_time() {
        gst::init().unwrap();
        // Encoder-Segment beginnt 1000 h später (Platz für negative DTS)
        let off = gst::ClockTime::from_seconds(3_600_000);
        let mut seg = gst::FormattedSegment::<gst::ClockTime>::new();
        seg.set_start(off);
        seg.set_time(gst::ClockTime::ZERO);
        let mut buf = gst::Buffer::new();
        {
            let b = buf.get_mut().unwrap();
            b.set_pts(off + gst::ClockTime::from_mseconds(120));
            b.set_dts(off - gst::ClockTime::from_mseconds(40));
            to_running_time(b, &seg);
        }
        assert_eq!(buf.pts(), Some(gst::ClockTime::from_mseconds(120)));
        // DTS vor Segmentbeginn → PTS
        assert_eq!(buf.dts(), Some(gst::ClockTime::from_mseconds(120)));
    }
}
