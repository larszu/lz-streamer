//! Kanal-Konfiguration. Jedes Feld hat eine brauchbare Vorgabe, damit ein
//! leeres oder unvollständiges JSON trotzdem einen lauffähigen Kanal ergibt.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    #[default]
    Encoder,
    Decoder,
    /// Empfangsstelle: nimmt gesicherte Übertragungen an, verzögert und verteilt sie
    Relay,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum InputKind {
    /// DeckLink, wenn eines gefunden wird, sonst Testbild.
    #[default]
    Auto,
    Test,
    Decklink,
    /// Videodatei, läuft in Echtzeit wie ein Live-Eingang (für Tests und Zuspieler)
    File,
    /// USB-Video (UVC), z. B. AJA U-TAP: höchstens 1080p60, Ton als UAC (2 Kanäle), kein VANC
    Uvc,
    /// MPEG-TS über SRT (Caller oder Listener)
    Srt,
    /// MPEG-TS über UDP, auch Multicast
    Udp,
    /// MPEG-TS über RTP (Nutzlasttyp 33), auch Multicast
    Rtp,
    /// RTMP-Strom von einem Server abholen
    Rtmp,
}

impl InputKind {
    pub fn is_network(self) -> bool {
        matches!(self, InputKind::Srt | InputKind::Udp | InputKind::Rtp | InputKind::Rtmp)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum NetMode {
    /// dekodieren und mit der eigenen Kette neu kodieren
    #[default]
    Transcode,
    /// Transportstrom unverändert auf die Ausgänge (Gateway)
    Passthrough,
}

/// Netz-Eingang des Encoders.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct NetInputConfig {
    pub mode: NetMode,
    pub srt: SrtConfig,
    /// UDP/RTP: Empfangsadresse; leer = alle Schnittstellen, 224.–239.x = Multicast-Gruppe
    pub host: String,
    pub port: u16,
    /// RTMP: Quelle `rtmp://server/app/stream`
    pub url: String,
}

impl Default for NetInputConfig {
    fn default() -> Self {
        Self {
            mode: NetMode::Transcode,
            srt: SrtConfig { port: 9100, ..SrtConfig::default() },
            host: String::new(),
            port: 5000,
            url: String::new(),
        }
    }
}

/// Eingefügte Netzadresse, zerlegt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetAddress {
    Srt(Target),
    Udp { host: String, port: Option<u16> },
    Rtp { host: String, port: Option<u16> },
    Rtmp(String),
}

/// Erkennt `srt://…`, `udp://[@]host:port`, `rtp://host:port` und `rtmp(s)://…`.
pub fn parse_net_address(s: &str) -> Option<NetAddress> {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("rtmp://") || lower.starts_with("rtmps://") {
        return Some(NetAddress::Rtmp(s.to_string()));
    }
    if lower.starts_with("srt://") {
        return parse_target(s).map(NetAddress::Srt);
    }
    let (rtp, rest) = if lower.starts_with("udp://") {
        (false, &s[6..])
    } else if lower.starts_with("rtp://") {
        (true, &s[6..])
    } else {
        return None;
    };
    let t = parse_target(rest.trim_start_matches('@'))?;
    let host = t.host;
    Some(if rtp { NetAddress::Rtp { host, port: t.port } } else { NetAddress::Udp { host, port: t.port } })
}

impl NetInputConfig {
    /// URI für `srtsrc`/`udpsrc`/`rtmp2src` bzw. `fallbacksrc`.
    pub fn uri(&self, kind: InputKind) -> String {
        match kind {
            InputKind::Srt => {
                let s = &self.srt;
                let mut u = format!("{}&latency={}", s.uri(), s.latency_ms);
                if !s.passphrase.is_empty() {
                    u.push_str(&format!("&passphrase={}", url_escape(&s.passphrase)));
                }
                if !s.streamid.is_empty() {
                    u.push_str(&format!("&streamid={}", url_escape(&s.streamid)));
                }
                u
            }
            InputKind::Udp | InputKind::Rtp => {
                let h = self.listen_host();
                let h = if h.contains(':') { format!("[{h}]") } else { h.to_string() };
                format!("{}://{h}:{}", if kind == InputKind::Rtp { "rtp" } else { "udp" }, self.port)
            }
            InputKind::Rtmp => self.url.trim().to_string(),
            _ => String::new(),
        }
    }

    pub fn listen_host(&self) -> &str {
        let h = self.host.trim();
        if h.is_empty() { "0.0.0.0" } else { h }
    }

    /// Anzeige ohne Passwort/Stream-Key.
    pub fn label(&self, kind: InputKind) -> String {
        match kind {
            InputKind::Srt => format!("SRT {}", self.srt.uri()),
            InputKind::Udp | InputKind::Rtp => self.uri(kind),
            InputKind::Rtmp => {
                let u = self.url.trim();
                // letzter Pfadteil ist meist der Stream-Key
                match u.rsplit_once('/') {
                    Some((base, _)) if base.matches('/').count() >= 3 && !base.contains(['@','?','#']) => format!("{base}/…"),
                    _ => "RTMP".into(),
                }
            }
            _ => String::new(),
        }
    }
}

pub(crate) fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Connection {
    #[default]
    Auto,
    Sdi,
    Hdmi,
}

impl Connection {
    pub fn gst_nick(self) -> &'static str {
        match self {
            Connection::Auto => "auto",
            Connection::Sdi => "sdi",
            Connection::Hdmi => "hdmi",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct InputConfig {
    pub kind: InputKind,
    pub device: u32,
    pub connection: Connection,
    /// Beschnitt in Pixeln des Eingangs (oben, unten, links, rechts)
    pub crop: [u32; 4],
    /// Pfad bei Eingang „Datei“
    pub file: String,
    /// UVC-Gerät (Nummer in der Geräteliste des Systems)
    #[serde(default)]
    pub uvc_device: u32,
    /// Ton vom Standard-Toneingang (UAC des Geräts dort auswählen); sonst Stille
    #[serde(default)]
    pub uvc_audio: bool,
    /// Netz-Eingang (SRT/UDP/RTP/RTMP)
    #[serde(default)]
    pub net: NetInputConfig,
}

impl InputConfig {
    /// Eingefügte Adresse (`srt://…`, `udp://…`, `rtp://…`, `rtmp://…`) in einem der
    /// Adressfelder zerlegen und die Eingangsart danach stellen.
    pub fn normalize(&mut self) {
        let n = &mut self.net;
        let found = [n.srt.host.clone(), n.host.clone(), n.url.clone()].into_iter().find_map(|s| parse_net_address(&s));
        let rtp = matches!(found, Some(NetAddress::Rtp { .. }));
        match found {
            Some(NetAddress::Srt(t)) => {
                self.kind = InputKind::Srt;
                if n.url.trim().to_ascii_lowercase().starts_with("srt://") {
                    n.url.clear();
                }
                if n.host.trim().to_ascii_lowercase().starts_with("srt://") {
                    n.host.clear();
                }
                n.srt.host = t.host;
                if let Some(p) = t.port {
                    n.srt.port = p;
                }
                n.srt.mode = t.mode.unwrap_or(if n.srt.host.is_empty() { SrtMode::Listener } else { SrtMode::Caller });
            }
            Some(NetAddress::Udp { host, port }) | Some(NetAddress::Rtp { host, port }) => {
                self.kind = if rtp { InputKind::Rtp } else { InputKind::Udp };
                for f in [&mut n.srt.host, &mut n.url] {
                    if parse_net_address(f).is_some() {
                        f.clear();
                    }
                }
                n.host = host;
                if let Some(p) = port {
                    n.port = p;
                }
            }
            Some(NetAddress::Rtmp(u)) => {
                self.kind = InputKind::Rtmp;
                for f in [&mut n.srt.host, &mut n.host] {
                    if parse_net_address(f).is_some() {
                        f.clear();
                    }
                }
                n.url = u;
            }
            None => n.srt.normalize(),
        }
    }
}

impl Default for InputConfig {
    fn default() -> Self {
        Self { kind: InputKind::Auto, device: 0, connection: Connection::Auto, crop: [0; 4], file: String::new(), uvc_device: 0, uvc_audio: true, net: NetInputConfig::default() }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    #[default]
    H264,
    H265,
    Av1,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ScaleQuality {
    Fast,
    /// Lanczos – für HD→UHD
    #[default]
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct VideoConfig {
    pub codec: Codec,
    /// "auto" oder ein GStreamer-Elementname (z. B. "x264enc").
    pub encoder: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub ntsc: bool,
    pub bitrate_kbps: u32,
    /// GOP-Länge in Millisekunden (kurz = schneller Einstieg, latenzarm).
    pub gop_ms: u32,
    pub scale_quality: ScaleQuality,
    /// Halbbilder des Eingangs auflösen (nur wenn der Eingang Halbbilder meldet, sonst Durchlauf)
    #[serde(default)]
    pub deinterlace: Deinterlace,
    /// Halbbildreihenfolge des Eingangs: automatisch (aus der Quelle) oder erzwungen,
    /// wenn eine Quelle falsch kennzeichnet (Bewegung zittert vor und zurück)
    #[serde(default)]
    pub input_field_order: FieldOrder,
    /// auch Quellen auflösen, die sich fälschlich als progressiv melden (Kammeffekt im Bild)
    #[serde(default)]
    pub deinterlace_force: bool,
    /// Halbbildreihenfolge der Ausgabe bei `interlaced`
    #[serde(default)]
    pub output_field_order: OutputFieldOrder,
    /// B-Frames (0 = latenzarm; jedes B-Frame kostet ≈ eine Bilddauer)
    #[serde(default)]
    pub bframes: u32,
    /// Profil, z. B. baseline/main/high (H.264) oder main/main-10 (H.265); leer = Encoder wählt
    #[serde(default)]
    pub profile: String,
    /// Level, z. B. "4.1"; leer = Encoder wählt
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub entropy: Entropy,
    /// Halbbilder ausgeben (nur H.264, x264): `fps` ist dann die Halbbildrate, 50 → 1080i50.
    /// Der Eingang wird wie sonst aufgelöst und vor dem Encoder wieder in Halbbilder geteilt.
    #[serde(default)]
    pub interlaced: bool,
    /// freie Zusatzparameter für den Encoder: `name=wert name=wert`
    #[serde(default)]
    pub extra: String,
    /// Farbunterabtastung und Bittiefe des kodierten Bilds
    #[serde(default)]
    pub chroma: Chroma,
    /// Übertragungskennlinie (SDR oder HDR), wird im Strom gekennzeichnet
    #[serde(default)]
    pub transfer: Transfer,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Chroma {
    #[default]
    #[serde(rename = "420-8")]
    C420_8,
    #[serde(rename = "420-10")]
    C420_10,
    #[serde(rename = "422-10")]
    C422_10,
}

impl Chroma {
    pub fn ten_bit(self) -> bool {
        self != Chroma::C420_8
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Transfer {
    #[default]
    Sdr,
    /// HDR10 / PQ (SMPTE ST 2084), BT.2020
    Pq,
    /// HLG (ARIB STD-B67), BT.2020
    Hlg,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Deinterlace {
    /// bewegungsadaptiv, beste Qualität hier (Klasse von bwdif), mittlere Last
    #[default]
    Yadif,
    /// bewegungsadaptiv, weniger Last (nur 8 bit)
    Greedyh,
    /// schnell, halbe vertikale Auflösung bei Bewegung
    Linear,
    /// Halbbilder nur zusammenfügen: richtig für PsF und 2:2-Material, sonst Kammeffekt
    Weave,
    /// nicht auflösen
    Off,
}

impl Deinterlace {
    pub fn method(self) -> Option<&'static str> {
        match self {
            Deinterlace::Yadif => Some("yadif"),
            Deinterlace::Greedyh => Some("greedyh"),
            Deinterlace::Linear => Some("linear"),
            Deinterlace::Weave => Some("weave"),
            Deinterlace::Off => None,
        }
    }
}

/// Halbbildreihenfolge am Eingang
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum FieldOrder {
    /// aus der Quelle (DeckLink: SD-PAL und HD oberes zuerst, NTSC unteres zuerst)
    #[default]
    Auto,
    /// oberes Halbbild zuerst (TFF)
    Tff,
    /// unteres Halbbild zuerst (BFF), z. B. DV
    Bff,
}

impl FieldOrder {
    pub fn gst_nick(self) -> &'static str {
        match self {
            FieldOrder::Auto => "auto",
            FieldOrder::Tff => "tff",
            FieldOrder::Bff => "bff",
        }
    }
}

/// Halbbildreihenfolge der Ausgabe
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputFieldOrder {
    /// oberes Halbbild zuerst (TFF): 1080i und 576i nach Norm
    #[default]
    Tff,
    /// unteres Halbbild zuerst (BFF): 480i, DV
    Bff,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Entropy {
    #[default]
    Auto,
    Cabac,
    Cavlc,
}

impl Default for VideoConfig {
    fn default() -> Self {
        Self {
            codec: Codec::H264,
            encoder: "auto".into(),
            width: 1920,
            height: 1080,
            fps: 50, ntsc: false,
            bitrate_kbps: 8000,
            gop_ms: 1000,
            scale_quality: ScaleQuality::High,
            deinterlace: Deinterlace::Yadif,
            input_field_order: FieldOrder::Auto,
            deinterlace_force: false,
            output_field_order: OutputFieldOrder::Tff,
            bframes: 0,
            profile: String::new(),
            level: String::new(),
            entropy: Entropy::Auto,
            interlaced: false,
            extra: String::new(),
            chroma: Chroma::default(),
            transfer: Transfer::default(),
        }
    }
}

impl VideoConfig {
    pub fn rate(&self) -> String {
        if self.ntsc && self.fps == 60 { "60000/1001".into() } else { format!("{}/1", self.fps) }
    }

    pub fn gop_frames(&self) -> u32 {
        // Halbbilder: `fps` zählt Halbbilder (1080i50 = 25 Bilder/s)
        let rate = if self.interlaced { (self.fps / 2).max(1) } else { self.fps.max(1) };
        ((self.gop_ms as u64 * rate as u64) / 1000).max(1) as u32
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AudioConfig {
    pub listen:bool,
    pub enabled: bool,
    /// Kanäle am Eingang: 2, 8 oder 16 (eingebettetes SDI-Audio)
    pub input_channels: u32,
    /// Tonspuren je Ausgang; leer = eine Stereospur aus Kanal 1/2
    pub tracks: Vec<crate::audio::AudioTrack>,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self { listen:false,enabled: true, input_channels: 16, tracks: vec![crate::audio::AudioTrack::default()] }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputType {
    #[default]
    Srt,
    Udp,
    Rtp,
    /// RIST (Simple Profile) mit Wiederholung; mehrere Wege gleichzeitig (Redundanz)
    Rist,
}

/// Weiterer Kanal: eigene Rolle und Einstellungen, eigener Prozess unter
/// einem eigenen Aufpasser. Stürzt er ab, läuft der Hauptkanal weiter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ExtraChannel {
    pub name: String,
    /// beim Start der Instanz mitstarten
    pub autostart: bool,
    pub role: Role,
    pub encoder: EncoderConfig,
    pub decoder: DecoderConfig,
}

impl ExtraChannel {
    /// Konfiguration für den Kindprozess dieses Kanals
    pub fn config(&self) -> Config {
        Config { role: self.role, encoder: self.encoder.clone(), decoder: self.decoder.clone(), ..Config::default() }
    }
}

/// Weiterer Ausgang desselben Transportstroms (wie die Mehrfachausgänge des Vorbilds).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ExtraOutput {
    pub enabled: bool,
    pub name: String,
    pub kind: OutputType,
    pub srt: SrtConfig,
    /// UDP/RTP: Ziel (auch Multicast)
    pub host: String,
    pub port: u16,
    pub ttl: u32,
    pub multicast_iface: String,
    /// RIST: weitere Wege `host:port, host:port`; dasselbe Paket geht über jeden Weg
    #[serde(default)]
    pub rist_paths: String,
    /// RIST: Puffer für Wiederholungen beim Sender (ms)
    #[serde(default = "default_rist_buffer")]
    pub rist_buffer_ms: u32,
}

fn default_rist_buffer() -> u32 {
    1000
}

/// RIST-Wege als `host:port,host:port` für `bonding-addresses`; Ports gerade (RTCP = Port + 1).
pub fn rist_paths(first: Option<(&str, u16)>, more: &str) -> String {
    let mut v: Vec<String> = first.map(|(h, p)| format!("{}:{p}", if h.trim().is_empty() { "127.0.0.1" } else { h.trim() })).into_iter().collect();
    v.extend(more.split([',', ';', ' ']).map(str::trim).filter(|s| s.contains(':')).map(str::to_string));
    v.join(",")
}

/// Decoder: RIST empfangen, auf einem oder mehreren Wegen
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RistInput {
    /// Empfangswege `adresse:port, …` (Port gerade); `0.0.0.0:5004` = alle Schnittstellen
    pub paths: String,
    /// Empfangspuffer für Wiederholungen (ms)
    pub buffer_ms: u32,
}

impl Default for RistInput {
    fn default() -> Self {
        Self { paths: "0.0.0.0:5004".into(), buffer_ms: 400 }
    }
}

impl Default for ExtraOutput {
    fn default() -> Self {
        Self {
            enabled: true,
            name: "Ausgang".into(),
            kind: OutputType::Srt,
            srt: SrtConfig { mode: SrtMode::Caller, port: 9001, ..SrtConfig::default() },
            host: "239.0.0.1".into(),
            port: 5000,
            ttl: 16,
            multicast_iface: String::new(),
            rist_paths: String::new(),
            rist_buffer_ms: default_rist_buffer(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum RecordContainer {
    /// MPEG-TS: übersteht auch einen harten Abbruch
    #[default]
    Ts,
    Mp4,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RecordConfig {
    pub enabled: bool,
    /// leer = Aufnahmeordner im Datenverzeichnis
    pub dir: String,
    pub container: RecordContainer,
    /// neue Datei alle n Minuten (0 = eine Datei)
    pub segment_minutes: u32,
}

impl Default for RecordConfig {
    fn default() -> Self {
        Self { enabled: false, dir: String::new(), container: RecordContainer::Ts, segment_minutes: 60 }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum StandbyPattern {
    #[default]
    Bars,
    Black,
    Image,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct StandbyConfig {
    pub pattern: StandbyPattern,
    pub image_path: String,
    pub text: String,
    /// So lange darf der Eingang schweigen, bevor das Standbild übernimmt.
    pub timeout_ms: u32,
}

impl Default for StandbyConfig {
    fn default() -> Self {
        Self {
            pattern: StandbyPattern::Bars,
            image_path: String::new(),
            text: "Kein Eingangssignal".into(),
            timeout_ms: 500,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SrtMode {
    Caller,
    #[default]
    Listener,
    /// beide Seiten rufen gleichzeitig an (für Firewalls ohne Portfreigabe)
    Rendezvous,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SrtConfig {
    pub mode: SrtMode,
    pub host: String,
    pub port: u16,
    pub latency_ms: u32,
    pub passphrase: String,
    pub streamid: String,
    /// SRT-FEC (libsrt-Paketfilter), z. B. `fec,cols:10,rows:5`; beide Seiten
    /// brauchen denselben Filter, leer = aus
    #[serde(default)]
    pub fec: String,
}

impl Default for SrtConfig {
    fn default() -> Self {
        Self {
            mode: SrtMode::Listener,
            host: String::new(),
            port: 9000,
            latency_ms: 120,
            passphrase: String::new(),
            streamid: String::new(),
            fec: String::new(),
        }
    }
}

impl SrtConfig {
    /// URI-Zusatz für den Paketfilter (FEC), leer ohne
    fn fec_query(&self) -> String {
        let f = self.fec.trim();
        if f.is_empty() { String::new() } else { format!("&packetfilter={}", url_escape(f)) }
    }

    /// Host für den Caller-Modus; leer heißt „dieser Rechner“.
    pub fn effective_host(&self) -> &str {
        let h = self.host.trim();
        if h.is_empty() { "127.0.0.1" } else { h }
    }

    pub fn uri(&self) -> String {
        match self.mode {
            SrtMode::Caller => {
                let h = self.effective_host();
                let h = if h.contains(':') && !h.starts_with('[') { format!("[{h}]") } else { h.to_string() };
                format!("srt://{h}:{}?mode=caller{}", self.port, self.fec_query())
            }
            SrtMode::Listener => format!("srt://:{}?mode=listener{}", self.port, self.fec_query()),
            SrtMode::Rendezvous => {
                let h = self.effective_host();
                let h = if h.contains(':') && !h.starts_with('[') { format!("[{h}]") } else { h.to_string() };
                format!("srt://{h}:{}?mode=rendezvous{}", self.port, self.fec_query())
            }
        }
    }

    /// Ein eingefügtes Ziel wie `srt://10.0.0.5:9000?mode=caller` oder
    /// `10.0.0.5:9000` in Host/Port/Modus zerlegen.
    pub fn normalize(&mut self) {
        let raw = self.host.trim().to_string();
        if raw.is_empty() {
            return;
        }
        if let Some(t) = parse_target(&raw) {
            self.host = t.host;
            if let Some(p) = t.port {
                self.port = p;
            }
            if let Some(m) = t.mode {
                self.mode = m;
            } else if raw.contains("://") || t.port.is_some() {
                self.mode = SrtMode::Caller;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: Option<u16>,
    pub mode: Option<SrtMode>,
}

/// Zerlegt `srt://host:port?mode=…`, `host:port`, `[v6]:port` oder `host`.
pub fn parse_target(s: &str) -> Option<Target> {
    let s = s.trim();
    let s = s.strip_prefix("srt://").unwrap_or(s);
    let (hostport, query) = match s.split_once('?') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    let hostport = hostport.trim_end_matches('/');
    let mode = query.and_then(|q| {
        q.split('&').find_map(|kv| match kv.split_once('=') {
            Some(("mode", "caller")) => Some(SrtMode::Caller),
            Some(("mode", "listener")) => Some(SrtMode::Listener),
            Some(("mode", "rendezvous")) => Some(SrtMode::Rendezvous),
            _ => None,
        })
    });
    let (host, port) = if let Some(rest) = hostport.strip_prefix('[') {
        let (h, after) = rest.split_once(']')?;
        let port = after.strip_prefix(':').and_then(|p| p.parse().ok());
        (h.to_string(), port)
    } else if hostport.matches(':').count() == 1 {
        let (h, p) = hostport.split_once(':')?;
        (h.to_string(), Some(p.parse().ok()?))
    } else {
        (hostport.to_string(), None)
    };
    Some(Target { host, port, mode })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RtmpConfig {
    pub skip_srt: bool,
    pub latency: LatencyMode,
    pub backup: bool,
    pub backup_address: String,
    pub local_test: bool,
    pub portrait: bool,
    pub portrait_url: String,
    pub follow_motion: bool,
    /// Mittelpunkt des Ausschnitts in Prozent der Bildbreite.
    pub center_pct: u8,
    pub enabled: bool,
    /// Vollständige Ziel-URL einschließlich Stream-Key. Wird nur lokal gespeichert.
    pub url: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum LatencyMode { Realtime, #[default] Balanced, Broadcast }

impl LatencyMode {
    pub fn limits_ms(self) -> (u64, u64, u64) {
        match self {
            Self::Realtime => (25, 100, 300),
            Self::Balanced => (100, 300, 900),
            Self::Broadcast => (200, 800, 2400),
        }
    }
}

impl RtmpConfig {
    pub fn backup_target(&self)->Option<String>{
        if !self.enabled || !self.backup || self.local_test {return None;}
        let (base,key)=self.url.trim().rsplit_once('/')?;
        if !matches!(base,"rtmps://a.rtmps.youtube.com/live2"|"rtmps://a.rtmps.youtube.com:443/live2") ||
          key.is_empty() || !key.bytes().all(|c|c.is_ascii_alphanumeric()||b"_-".contains(&c)) {return None;}
        let server=match self.backup_address.as_str() {
            ""=>"rtmps://b.rtmps.youtube.com:443/live2?backup=1",
            s @ ("rtmps://b.rtmps.youtube.com:443/live2?backup=1"|"rtmps://b.rtmps.youtube.com/live2?backup=1"|"rtmps://b.rtmps.youtube.com/live2"|"rtmps://b.rtmps.youtube.com:443/live2")=>s,
            _=>return None,
        };
        Some(format!("{server}/{key}"))
    }
    pub fn youtube(&self) -> bool {
        self.enabled && !self.local_test && std::iter::once(self.url.as_str())
            .chain(self.portrait.then_some(self.portrait_url.as_str()))
            .any(|url| url.trim().parse::<hyper::Uri>().ok().and_then(|u| u.host().map(str::to_ascii_lowercase))
                .is_some_and(|h| h.ends_with(".youtube.com") || h=="youtube.com"))
    }
}

impl Default for RtmpConfig {
    fn default() -> Self {
        Self { backup:false, backup_address:String::new(), latency: LatencyMode::default(), enabled: false, url: String::new(), skip_srt: false, local_test: false, portrait: false, portrait_url: String::new(), follow_motion: false, center_pct: 50 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct EncoderConfig {
    pub input: InputConfig,
    pub video: VideoConfig,
    pub audio: AudioConfig,
    pub standby: StandbyConfig,
    pub srt: SrtConfig,
    pub rtmp: RtmpConfig,
    /// weitere Ausgänge (SRT, UDP, RTP) neben dem Haupt-SRT
    pub outputs: Vec<ExtraOutput>,
    pub record: RecordConfig,
    /// gesicherte Übertragung an eine Empfangsstelle
    #[serde(default)]
    pub rsp: crate::rsp::SendConfig,
    /// HLS-Ausgabe (CMAF), lokal unter /hls/
    #[serde(default)]
    pub hls: crate::hls::HlsConfig,
    pub captions: CaptionConfig,
    pub graphics: GraphicsConfig,
    /// Ancillary: Timecode und AFD als ST 2038 im TS
    #[serde(default)]
    pub anc: AncConfig,
    /// Transportstrom: konstante Rate, PCR-getaktetes Senden
    #[serde(default)]
    pub ts: TsOutputConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct TsOutputConfig {
    /// Gesamtrate des TS in kbit/s, aufgefüllt mit Nullpaketen (0 = variabel)
    pub cbr_kbps: u32,
    /// TS-Ausgänge senden im Takt der PCR statt so schnell wie möglich (nur mpegtsmux;
    /// der eigene Mux taktet bei konstanter Rate immer selbst)
    pub pace: bool,
    /// Multiplexer
    pub muxer: TsMuxer,
    /// eigener Mux: Abstand PCR → PTS in ms (0 = selbst lernen)
    pub delay_ms: u32,
}

/// Welcher Multiplexer den TS schreibt
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TsMuxer {
    /// eigener Mux, wenn der Strom nichts braucht, was nur mpegtsmux kann
    #[default]
    Auto,
    /// eigener Mux ohne Wartezeit (`lztsmux`)
    Lz,
    /// GStreamer `mpegtsmux`
    Mpegtsmux,
}

impl EncoderConfig {
    /// Was nur mpegtsmux kann: SCTE-35, ST 2038, DVB-Untertitel
    pub fn needs_mpegtsmux(&self) -> Option<&'static str> {
        if self.anc.scte35 {
            Some("SCTE-35")
        } else if self.anc.st2038 {
            Some("ST 2038")
        } else if self.captions.dvb.enabled && self.captions.source != CaptionSource::Off {
            Some("DVB-Untertitel")
        } else {
            None
        }
    }

    /// Schreibt der eigene Mux den TS?
    pub fn uses_lztsmux(&self) -> bool {
        self.ts.muxer != TsMuxer::Mpegtsmux && self.needs_mpegtsmux().is_none()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct AncConfig {
    /// Timecode und AFD des Eingangs als ST 2038 (eigene PID 0x62) mitsenden
    pub st2038: bool,
    /// Timecode aus der Systemzeit erzeugen, wenn der Eingang keinen liefert
    pub stamp_timecode: bool,
    /// SCTE-35-PID (0x1F6) im TS; Cues per `POST /api/scte35`
    pub scte35: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum BurnTarget {
    #[default]
    Off,
    /// in alle Ausgänge einbrennen
    All,
    /// nur RTMP mit Grafik, SRT/Aufnahme sauber (zweiter Encoder)
    Rtmp,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct GraphicsConfig {
    pub burn: BurnTarget,
    /// Renderer-Programm (LZ Vision Mixer Graphics); leer = nicht starten, nur annehmen
    pub renderer: String,
    /// TCP-Port, auf dem der Kanal die Renderer-Bilder annimmt
    pub frame_port: u16,
    /// OGraf-Grafik für Untertitel
    pub graphic: String,
    /// weiterer Grafikordner für den Renderer
    pub graphics_dir: String,
}

impl GraphicsConfig {
    /// Bild-Ports der beiden Ebenen: Untertitel auf `frame_port`, freie Grafik
    /// eins darüber (0 = jeweils frei wählen)
    pub fn layer_ports(&self) -> [u16; 2] {
        if self.frame_port == 0 { [0, 0] } else { [self.frame_port, self.frame_port.saturating_add(1)] }
    }
}

impl Default for GraphicsConfig {
    fn default() -> Self {
        Self { burn: BurnTarget::Off, renderer: String::new(), frame_port: 4201, graphic: "lz-captions".into(), graphics_dir: String::new() }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum CaptionSource {
    #[default]
    Off,
    /// CEA-608/708 aus dem SDI-VANC des DeckLink-Eingangs durchreichen
    Sdi,
    /// Untertiteldatei (.srt/.vtt) zeitgenau einspielen
    File,
    /// Text live per API oder OSC
    Live,
    /// Spracherkennung aus einer Tonspur (Whisper lokal)
    Speech,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CaptionMode {
    #[default]
    PopOn,
    RollUp2,
    RollUp3,
    RollUp4,
    PaintOn,
}

impl CaptionMode {
    pub fn gst_nick(self) -> &'static str {
        match self {
            CaptionMode::PopOn => "pop-on",
            CaptionMode::RollUp2 => "roll-up2",
            CaptionMode::RollUp3 => "roll-up3",
            CaptionMode::RollUp4 => "roll-up4",
            CaptionMode::PaintOn => "paint-on",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct CaptionConfig {
    pub source: CaptionSource,
    /// Pfad zur Untertiteldatei bei `file`
    pub file: String,
    pub mode: CaptionMode,
    /// Untertitel live stumm (Quelle bleibt eingestellt)
    pub muted: bool,
    pub asr: crate::asr::AsrConfig,
    /// zweite Untertitelsprache (608 CC3), aus der Spracherkennung übersetzt
    #[serde(default)]
    pub second: SecondCaptions,
    /// zusätzlich als DVB-Untertitel (Bitmap) im Transportstrom
    #[serde(default)]
    pub dvb: DvbSubtitles,
    /// zusätzlich per HTTP POST an YouTube (Live-Text und Spracherkennung)
    #[serde(default)]
    pub youtube: crate::ytcaptions::YoutubeCaptions,
}

/// DVB-Untertitel (EN 300 743) für IPTV-/Multicast-Empfänger: derselbe Text,
/// als Bild gesetzt, mit Sprachkennung im Subtitling-Descriptor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DvbSubtitles {
    pub enabled: bool,
    /// Sprachkennung der ersten Sprache (ISO 639-2, drei Buchstaben); die zweite nimmt `second.language`
    pub language: String,
}

impl Default for DvbSubtitles {
    fn default() -> Self {
        Self { enabled: false, language: "deu".into() }
    }
}

/// ISO 639-2 für den Descriptor: drei Kleinbuchstaben; Zweibuchstaben-Codes
/// der häufigen Sprachen werden umgesetzt, Unbekanntes wird „und“.
pub fn iso639_2(code: &str) -> String {
    let c = code.trim().to_ascii_lowercase();
    let mapped = match c.as_str() {
        "de" => "deu",
        "en" => "eng",
        "fr" => "fra",
        "es" => "spa",
        "it" => "ita",
        "nl" => "nld",
        "pl" => "pol",
        "ru" => "rus",
        "uk" => "ukr",
        "tr" => "tur",
        "ar" => "ara",
        "pt" => "por",
        _ => "",
    };
    if !mapped.is_empty() {
        mapped.into()
    } else if c.len() == 3 && c.chars().all(|ch| ch.is_ascii_lowercase()) {
        c
    } else {
        "und".into()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SecondCaptions {
    pub enabled: bool,
    /// Sprachkennung der zweiten Sprache (Whisper übersetzt nur ins Englische)
    pub language: String,
    /// Whisper-Modell für die Übersetzung; ein kleineres, weil zwei Erkennungen
    /// gleichzeitig laufen (small + small schafft ein M1 Pro nicht in Echtzeit)
    pub model: String,
}

impl Default for SecondCaptions {
    fn default() -> Self {
        Self { enabled: false, language: "eng".into(), model: "base".into() }
    }
}

impl CaptionConfig {
    /// zweite Sprache: übersetzt aus der Spracherkennung oder live eingespeist
    pub fn second_active(&self) -> bool {
        self.second.enabled && matches!(self.source, CaptionSource::Speech | CaptionSource::Live)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputKind {
    /// Fenster auf diesem Rechner.
    #[default]
    Window,
    Decklink,
    /// Keine Ausgabe – nur empfangen und messen.
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DecoderConfig {
    /// SRT direkt oder von einer Empfangsstelle (gepuffert, standortsynchron)
    pub source: crate::rsp::DecoderSource,
    pub relay: crate::rsp::PullConfig,
    pub srt: SrtConfig,
    /// Quelle RIST: Empfangswege und Puffer
    #[serde(default)]
    pub rist: RistInput,
    pub output: OutputKind,
    pub device: u32,
    /// DeckLink-Ausgabemodus, z. B. "1080p50"; "auto" nimmt das Format des Stroms.
    pub deck_mode: String,
    pub audio: bool,
    /// Pufferzeit des TS-Demuxers. Der GStreamer-Standard (700 ms) ist für
    /// Contribution viel zu lang.
    pub demux_latency_ms: u32,
    /// "auto" oder ein GStreamer-Decoder (z. B. "avdec_h264").
    pub decoder: String,
    /// Reserve am Ausgang zusätzlich zum Demux-Puffer (Jitter, Decodierzeit).
    pub output_buffer_ms: u32,
    /// welche Tonspur ausgegeben wird (0 = erste)
    pub audio_track: u32,
    /// bevorzugte Sprache (z. B. "deu"); hat Vorrang vor `audio_track`
    pub audio_language: String,
    /// CEA-608 ins Bild einblenden (Fenster/DeckLink)
    pub show_captions: bool,
    /// VANC-Zeile für CC am DeckLink-Ausgang (0 = aus, üblich 9 bei HD)
    pub cc_line: u32,
    /// welche Untertitel: 1 = CC1 (Hauptsprache), 3 = CC3 (zweite Sprache)
    pub caption_channel: u8,
}

impl Default for DecoderConfig {
    fn default() -> Self {
        Self {
            source: crate::rsp::DecoderSource::Srt,
            relay: crate::rsp::PullConfig::default(),
            srt: SrtConfig { mode: SrtMode::Caller, ..SrtConfig::default() },
            rist: RistInput::default(),
            output: OutputKind::Window,
            device: 0,
            deck_mode: "auto".into(),
            audio: true,
            demux_latency_ms: 40,
            decoder: "auto".into(),
            output_buffer_ms: 60,
            audio_track: 0,
            audio_language: String::new(),
            show_captions: false,
            cc_line: 0,
            caption_channel: 1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Config {
    pub role: Role,
    pub encoder: EncoderConfig,
    pub decoder: DecoderConfig,
    pub relay: crate::rsp::RelayConfig,
    /// weitere Kanäle in derselben Instanz, je ein eigener Kindprozess
    #[serde(default)]
    pub channels: Vec<ExtraChannel>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Hint {
    pub level: &'static str,
    pub text: String,
}

impl Config {
    pub fn normalize(&mut self) {
        self.encoder.srt.normalize();
        self.decoder.srt.normalize();
        self.encoder.input.normalize();
        self.encoder.input.net.srt.latency_ms = self.encoder.input.net.srt.latency_ms.clamp(20, 8000);
        let v = &mut self.encoder.video;
        v.width = v.width.clamp(160, 7680) & !1;
        v.height = v.height.clamp(90, 4320) & !1;
        v.fps = v.fps.clamp(1, 120);
        v.bitrate_kbps = v.bitrate_kbps.clamp(100, 200_000);
        v.gop_ms = v.gop_ms.clamp(40, 10_000);
        v.bframes = v.bframes.min(4);
        v.profile = v.profile.trim().to_lowercase();
        v.level = v.level.trim().to_string();
        if v.encoder.trim().is_empty() {
            v.encoder = "auto".into();
        }
        self.encoder.srt.latency_ms = self.encoder.srt.latency_ms.clamp(20, 8000);
        self.decoder.srt.latency_ms = self.decoder.srt.latency_ms.clamp(20, 8000);
        self.encoder.standby.timeout_ms = self.encoder.standby.timeout_ms.clamp(100, 10_000);
        let a = &mut self.encoder.audio;
        a.input_channels = match a.input_channels { 0..=2 => 2, 3..=8 => 8, _ => 16 };
        for t in &mut a.tracks {
            t.language = crate::audio::normalize_language(&t.language);
            t.gain_db = t.gain_db.clamp(-60.0, 20.0);
            t.bitrate_kbps = t.bitrate_kbps.clamp(32, 512);
        }
        a.tracks.truncate(8);
        for o in &mut self.encoder.outputs {
            o.srt.normalize();
        }
        let r = &mut self.encoder.rsp;
        r.segment_s = r.segment_s.clamp(1, 10);
        r.parallel = r.parallel.clamp(1, 8);
        r.spool_minutes = r.spool_minutes.clamp(1, 24 * 60);
        self.relay.delay_s = self.relay.delay_s.clamp(4, 6 * 3600);
        for d in &mut self.relay.destinations {
            d.srt.normalize();
        }
        self.decoder.relay.delay_s = self.decoder.relay.delay_s.clamp(4, 7 * 24 * 3600);
    }

    /// Hinweise statt Pflichtfelder: nichts davon verhindert den Start.
    pub fn hints(&self) -> Vec<Hint> {
        let mut h = Vec::new();
        let warn = |t: &str| Hint { level: "warn", text: t.to_string() };
        let info = |t: &str| Hint { level: "info", text: t.to_string() };
        match self.role {
            Role::Encoder => {
                let e = &self.encoder;
                let srt_active = !(e.rtmp.skip_srt && crate::pipeline::rtmp_active(e));
                if srt_active && e.srt.mode == SrtMode::Caller && e.srt.host.trim().is_empty() {
                    h.push(warn("Kein Ziel eingetragen – gesendet wird an diesen Rechner (127.0.0.1)."));
                }
                if let (TsMuxer::Lz, Some(what)) = (e.ts.muxer, e.needs_mpegtsmux()) {
                    h.push(warn(&format!("{what} schreibt nur mpegtsmux – dafür bleibt der eigene Mux aus.")));
                }
                if e.ts.cbr_kbps > 0 {
                    let audio: u32 = if e.audio.enabled { crate::audio::effective_tracks(&e.audio.tracks).iter().map(|t| t.bitrate_kbps).sum() } else { 0 };
                    let need = (e.video.bitrate_kbps + audio) * 115 / 100;
                    if e.ts.cbr_kbps < need {
                        h.push(warn(&format!("TS-Rate {} kbit/s ist knapp: Bild und Ton brauchen mit Verpackung etwa {need} kbit/s.", e.ts.cbr_kbps)));
                    }
                }
                if srt_active && e.srt.mode == SrtMode::Listener {
                    h.push(info(&format!("Wartet auf Port {} auf eine Gegenstelle (Listener).", e.srt.port)));
                }
                if srt_active && !e.srt.passphrase.is_empty() && !(10..=79).contains(&e.srt.passphrase.chars().count()) {
                    h.push(warn("SRT-Passwort muss 10 bis 79 Zeichen lang sein, sonst lehnt libsrt ab."));
                }
                if e.rtmp.enabled && !e.rtmp.local_test && e.rtmp.url.trim().is_empty() {
                    h.push(warn("RTMP ist eingeschaltet, aber ohne Ziel-URL – RTMP bleibt aus."));
                }
                if e.rtmp.enabled && e.rtmp.portrait && !crate::portrait::active(e) {
                    h.push(warn("9:16 bleibt aus. Zwei verschiedene vollständige RTMP(S)-Ziele und Bild in 16:9, SDR, 8 Bit progressiv wählen."));
                }
                if e.rtmp.enabled && e.video.codec != Codec::H264 {
                    h.push(info("Für HEVC und AV1 muss das Ziel Enhanced RTMP unterstützen."));
                }
                if e.standby.pattern == StandbyPattern::Image && e.standby.image_path.trim().is_empty() {
                    h.push(info("Kein Standbild gewählt – bei Signalverlust kommen Farbbalken."));
                }
                if e.video.width > 1920 && e.video.codec == Codec::H264 {
                    h.push(info("Für UHD ist H.265 sparsamer: gleiche Qualität bei etwa halber Bitrate."));
                }
                if e.video.width > 1920 && e.video.bitrate_kbps < 12_000 {
                    h.push(info("UHD mit weniger als 12 Mbit/s wird sichtbar weich."));
                }
                if e.rsp.enabled && (e.rsp.url.trim().is_empty() || e.rsp.token.is_empty()) {
                    h.push(warn("Gesicherte Übertragung ist an, aber das Gerät ist mit keiner Empfangsstelle gekoppelt."));
                }
                if e.video.interlaced && e.video.codec == Codec::H265 {
                    h.push(warn("Halbbilder gibt es hier nur mit H.264 – mit H.265 bleibt das Bild progressiv."));
                } else if e.video.interlaced {
                    let first = if e.video.output_field_order == OutputFieldOrder::Bff { "unteres" } else { "oberes" };
                    h.push(info(&format!("Halbbilder: {}i{} = {} Bilder/s, {first} Halbbild zuerst. Kodiert wird mit x264 (VideoToolbox kann keine Halbbilder).", e.video.height, e.video.fps, e.video.fps / 2)));
                    if e.video.height == 1080 && first == "unteres" {
                        h.push(warn("1080i ist nach Norm oberes Halbbild zuerst – unteres zuerst nur, wenn das Ziel es verlangt."));
                    }
                }
                if e.srt.latency_ms < 80 {
                    h.push(info("SRT-Latenz unter 80 ms: Verluste lassen sich kaum noch reparieren (Faustregel 3–4 × RTT)."));
                }
            }
            Role::Decoder => {
                let d = &self.decoder;
                if d.source == crate::rsp::DecoderSource::Relay {
                    if d.relay.url.trim().is_empty() || d.relay.token.is_empty() {
                        h.push(warn("Quelle Empfangsstelle: Das Gerät ist noch nicht gekoppelt."));
                    }
                    h.push(info(&format!("Ausgabe zur Aufnahmezeit + {} s. Standorte mit gleicher Verzögerung laufen bildgleich, wenn die Rechneruhren per NTP gehen.", d.relay.delay_s)));
                } else if d.srt.mode == SrtMode::Caller && d.srt.host.trim().is_empty() {
                    h.push(warn("Keine Encoder-Adresse eingetragen – verbunden wird mit diesem Rechner (127.0.0.1)."));
                }
            }
            Role::Relay => {
                let r = &self.relay;
                if r.destinations.iter().all(|d| !d.enabled) {
                    h.push(info("Kein Ziel eingetragen – die Sendung läuft nur im Web-Player (/player)."));
                }
                for d in r.destinations.iter().filter(|d| d.enabled && d.kind == crate::rsp::DestKind::Rtmp) {
                    if d.platform != crate::rsp::Platform::Custom && d.key.trim().is_empty() {
                        h.push(warn(&format!("{}: Stream-Schlüssel fehlt.", d.label())));
                    }
                }
                h.push(info(&format!("Verzögerung {} s: So lange darf die Verbindung zum Encoder ausfallen, ohne dass Zuschauer etwas merken.", r.delay_s)));
            }
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_fec_and_rist_paths() {
        let mut s = SrtConfig { mode: SrtMode::Listener, port: 9000, ..Default::default() };
        assert_eq!(s.uri(), "srt://:9000?mode=listener");
        s.fec = "fec,cols:10,rows:5".into();
        assert!(s.uri().starts_with("srt://:9000?mode=listener&packetfilter=fec"), "{}", s.uri());
        assert_eq!(rist_paths(Some(("10.0.0.1", 5004)), "10.1.0.1:5004, 10.2.0.1:6000;x"), "10.0.0.1:5004,10.1.0.1:5004,10.2.0.1:6000");
        assert_eq!(rist_paths(Some(("", 5004)), ""), "127.0.0.1:5004");
        assert_eq!(rist_paths(None, &RistInput::default().paths), "0.0.0.0:5004");
    }

    #[test]
    fn ts_muxer_choice() {
        let t: TsOutputConfig = serde_json::from_str(r#"{"muxer":"lz","delay_ms":90}"#).unwrap();
        assert_eq!((t.muxer, t.delay_ms), (TsMuxer::Lz, 90));
        assert_eq!(serde_json::to_value(TsMuxer::Mpegtsmux).unwrap(), "mpegtsmux");
        let mut e = EncoderConfig::default();
        assert!(e.uses_lztsmux(), "Vorgabe: eigener Mux");
        e.anc.st2038 = true;
        assert_eq!(e.needs_mpegtsmux(), Some("ST 2038"));
        assert!(!e.uses_lztsmux());
    }

    #[test]
    fn empty_json_gives_defaults() {
        let c: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(c.encoder.srt.port, 9000);
        assert_eq!(c.encoder.srt.mode, SrtMode::Listener);
        assert_eq!(c.decoder.srt.mode, SrtMode::Caller);
        assert_eq!(c.encoder.video.encoder, "auto");
    }

    #[test]
    fn partial_json_keeps_other_defaults() {
        let c: Config = serde_json::from_str(r#"{"encoder":{"video":{"bitrate_kbps":4000}}}"#).unwrap();
        assert_eq!(c.encoder.video.bitrate_kbps, 4000);
        assert_eq!(c.encoder.video.fps, 50);
        assert!(c.encoder.audio.enabled);
    }

    #[test]
    fn gop_frames_from_ms() {
        let v = VideoConfig { fps: 50, gop_ms: 1000, ..Default::default() };
        assert_eq!(v.gop_frames(), 50);
        let v = VideoConfig { fps: 25, gop_ms: 40, ..Default::default() };
        assert_eq!(v.gop_frames(), 1);
    }

    #[test]
    fn uri_caller_and_listener() {
        let mut s = SrtConfig { mode: SrtMode::Caller, host: "10.1.2.3".into(), port: 9001, ..Default::default() };
        assert_eq!(s.uri(), "srt://10.1.2.3:9001?mode=caller");
        s.host = String::new();
        assert_eq!(s.uri(), "srt://127.0.0.1:9001?mode=caller");
        s.host = "fe80::1".into();
        assert_eq!(s.uri(), "srt://[fe80::1]:9001?mode=caller");
        s.mode = SrtMode::Listener;
        assert_eq!(s.uri(), "srt://:9001?mode=listener");
        s.mode = SrtMode::Rendezvous;
        s.host = "198.51.100.7".into();
        assert_eq!(s.uri(), "srt://198.51.100.7:9001?mode=rendezvous");
    }

    #[test]
    fn pasted_network_inputs_are_split() {
        let mut i = InputConfig::default();
        i.net.srt.host = "srt://example.org:7000?mode=caller".into();
        i.normalize();
        assert_eq!(i.kind, InputKind::Srt);
        assert_eq!((i.net.srt.host.as_str(), i.net.srt.port, i.net.srt.mode), ("example.org", 7000, SrtMode::Caller));
        i.net.srt.host = "srt://:9200".into();
        i.normalize();
        assert_eq!((i.net.srt.host.as_str(), i.net.srt.port, i.net.srt.mode), ("", 9200, SrtMode::Listener));

        let mut i = InputConfig::default();
        i.net.host = "udp://@239.1.2.3:1234".into();
        i.normalize();
        assert_eq!((i.kind, i.net.host.as_str(), i.net.port), (InputKind::Udp, "239.1.2.3", 1234));
        assert_eq!(i.net.uri(i.kind), "udp://239.1.2.3:1234");
        i.net.host = "rtp://239.1.2.4:5004".into();
        i.normalize();
        assert_eq!((i.kind, i.net.host.as_str(), i.net.port), (InputKind::Rtp, "239.1.2.4", 5004));
        i.net.host.clear();
        assert_eq!(i.net.uri(InputKind::Rtp), "rtp://0.0.0.0:5004");

        // RTMP in ein beliebiges Adressfeld eingefügt
        let mut i = InputConfig::default();
        i.net.host = "rtmp://example.org/live/geheim".into();
        i.normalize();
        assert_eq!((i.kind, i.net.url.as_str(), i.net.host.as_str()), (InputKind::Rtmp, "rtmp://example.org/live/geheim", ""));
        assert_eq!(i.net.label(i.kind), "rtmp://example.org/live/…");

        // SRT-Parameter landen in der URI
        let mut n = NetInputConfig::default();
        n.srt.passphrase = "ab cd&1234".into();
        assert_eq!(n.uri(InputKind::Srt), "srt://:9100?mode=listener&latency=120&passphrase=ab%20cd%261234");
        // Ohne eingefügte Adresse bleibt die Art stehen
        let mut i = InputConfig { kind: InputKind::Test, ..Default::default() };
        i.normalize();
        assert_eq!(i.kind, InputKind::Test);
    }

    #[test]
    fn parse_targets() {
        let t = parse_target("srt://example.org:7000?mode=listener&latency=200").unwrap();
        assert_eq!(t, Target { host: "example.org".into(), port: Some(7000), mode: Some(SrtMode::Listener) });
        let t = parse_target("10.0.0.5:9000").unwrap();
        assert_eq!(t.port, Some(9000));
        assert_eq!(t.mode, None);
        let t = parse_target("[::1]:5000").unwrap();
        assert_eq!(t.host, "::1");
        assert_eq!(t.port, Some(5000));
        let t = parse_target("encoder.local").unwrap();
        assert_eq!(t.port, None);
        assert!(parse_target("host:notaport").is_none());
    }

    #[test]
    fn normalize_pasted_url_switches_to_caller() {
        let mut s = SrtConfig { host: "srt://192.0.2.10:9500".into(), ..Default::default() };
        s.normalize();
        assert_eq!(s.host, "192.0.2.10");
        assert_eq!(s.port, 9500);
        assert_eq!(s.mode, SrtMode::Caller);
    }

    #[test]
    fn normalize_clamps_values() {
        let mut c = Config::default();
        c.encoder.video.width = 1921;
        c.encoder.video.bitrate_kbps = 1;
        c.encoder.video.encoder = " ".into();
        c.normalize();
        assert_eq!(c.encoder.video.width, 1920);
        assert_eq!(c.encoder.video.bitrate_kbps, 100);
        assert_eq!(c.encoder.video.encoder, "auto");
    }

    #[test]
    fn hints_never_block_but_warn() {
        let mut c = Config::default();
        c.encoder.srt.mode = SrtMode::Caller;
        c.encoder.rtmp.enabled = true;
        c.encoder.srt.passphrase = "kurz".into();
        let h = c.hints();
        assert!(h.iter().any(|x| x.text.contains("127.0.0.1")));
        assert!(h.iter().any(|x| x.text.contains("RTMP")));
        assert!(h.iter().any(|x| x.text.contains("10 bis 79")));
    }
}
