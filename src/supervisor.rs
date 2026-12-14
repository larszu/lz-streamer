//! Der Aufpasser: startet den Kanal als eigenen Prozess, liest dessen
//! Status, startet ihn bei Absturz oder Stillstand neu (mit wachsender
//! Pause) und hält eine kurze Ereignisliste für die Oberfläche.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, Notify};

use crate::channel::{ChannelStatus, ChildCmd, ChildMsg};
use crate::config::{Config, Role};

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub at_ms: u64,
    pub level: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Snapshot {
    pub running: bool,
    pub phase: String,
    pub restarts: u32,
    pub status: Option<ChannelStatus>,
    pub last_error: Option<String>,
    pub events: Vec<Event>,
    pub ever_connected: bool,
    /// Prozess-ID des laufenden Kanals
    #[serde(default)]
    pub pid: Option<u32>,
}

struct State {
    config: Config,
    desired: bool,
    generation: u64,
    phase: String,
    restarts: u32,
    status: Option<ChannelStatus>,
    last_error: Option<String>,
    events: VecDeque<Event>,
    stdin: Option<ChildStdin>,
    ever_connected: bool,
    pid: Option<u32>,
}

pub struct Supervisor {
    pub listen: tokio::sync::broadcast::Sender<axum::body::Bytes>,
    state: Mutex<State>,
    monitor: Mutex<Option<crate::monitor::Monitor>>,
    wake: Notify,
    exe: PathBuf,
    pub config_path: PathBuf,
    pub preview_path: PathBuf,
    run_dir: PathBuf,
    /// Aufnahmeordner, wenn in der Konfiguration keiner steht
    pub record_dir: PathBuf,
    /// neue Untertiteltexte aus dem Kanal (für den Grafik-Renderer)
    pub captions: tokio::sync::broadcast::Sender<String>,
    /// Kennung der laufenden Sendung (neu bei jedem Start), für die gesicherte Übertragung
    pub session: std::sync::Mutex<String>,
}

pub fn new_session_id() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Nach so vielen Sekunden ohne neue Bytes gilt ein Encoder als hängend.
const STALL_SECS: u64 = 8;
/// Ohne Statuszeile so lange → Kindprozess hängt.
const SILENT_SECS: u64 = 6;

impl Supervisor {
    pub fn new(config: Config, config_path: PathBuf, run_dir: PathBuf, record_dir: PathBuf) -> Arc<Self> {
        let _ = std::fs::create_dir_all(&run_dir);
        // Tests starten Kanäle mit dem fertigen Programm statt mit sich selbst
        let exe = std::env::var_os("LZS_CHANNEL_EXE").map(PathBuf::from).unwrap_or_else(|| std::env::current_exe().expect("eigener Programmpfad"));
        Arc::new(Self {
            state: Mutex::new(State {
                config,
                desired: false,
                generation: 0,
                phase: "gestoppt".into(),
                restarts: 0,
                status: None,
                last_error: None,
                events: VecDeque::new(),
                stdin: None,
                ever_connected: false,
                pid: None,
            }),
            monitor: Mutex::new(None),
            wake: Notify::new(),
            exe,
            config_path,
            preview_path: run_dir.join("preview.jpg"),
            run_dir,
            record_dir,
            listen:tokio::sync::broadcast::channel(5).0,
            captions: tokio::sync::broadcast::channel(32).0,
            session: std::sync::Mutex::new(new_session_id()),
        })
    }

    /// Whisper-Modelle liegen neben den Aufnahmen im Datenverzeichnis.
    pub fn models_dir(&self) -> PathBuf {
        self.record_dir.parent().map(|p| p.join("modelle")).unwrap_or_else(|| PathBuf::from("modelle"))
    }

    /// Datenverzeichnis (Eltern der Aufnahmen)
    pub fn data_dir(&self) -> PathBuf {
        self.record_dir.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
    }

    /// Spool der gesicherten Übertragung, Ablage der Empfangsstelle, Standort-Cache
    pub fn spool_dir(&self) -> PathBuf {
        self.data_dir().join("spool")
    }
    pub fn relay_dir(&self) -> PathBuf {
        self.data_dir().join("empfang")
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.data_dir().join("standort-cache")
    }

    /// Ordner und Sendungskennung eintragen
    pub fn fill_rsp(&self, cfg: &mut Config) {
        cfg.encoder.rsp.spool_dir = self.spool_dir().to_string_lossy().to_string();
        cfg.encoder.rsp.session = self.session.lock().unwrap().clone();
        let _ = std::fs::create_dir_all(self.spool_dir());
        if cfg.relay.dir.trim().is_empty() {
            cfg.relay.dir = self.relay_dir().to_string_lossy().to_string();
        }
        if cfg.decoder.relay.cache_dir.trim().is_empty() {
            cfg.decoder.relay.cache_dir = self.cache_dir().to_string_lossy().to_string();
        }
    }

    /// Ordner der HLS-Ausgabe (neben den Aufnahmen)
    pub fn hls_dir(&self) -> PathBuf {
        self.record_dir.parent().map(|p| p.join("hls")).unwrap_or_else(|| PathBuf::from("hls"))
    }

    pub async fn config(&self) -> Config {
        self.state.lock().await.config.clone()
    }

    fn push(st: &mut State, level: &str, text: impl Into<String>) {
        st.events.push_back(Event { at_ms: now_ms(), level: level.into(), text: text.into() });
        while st.events.len() > 60 {
            st.events.pop_front();
        }
    }

    pub async fn log(&self, level: &str, text: impl Into<String>) {
        Self::push(&mut *self.state.lock().await, level, text);
    }

    pub async fn set_config(&self, mut cfg: Config) -> anyhow::Result<()> {
        cfg.normalize();
        let mut st = self.state.lock().await;
        if (st.desired || st.pid.is_some()) && st.config.role == Role::Encoder && (st.config.encoder.rtmp.youtube() || st.config.encoder.hls.youtube())
            && (st.config.role != cfg.role || st.config.encoder != cfg.encoder) {
            anyhow::bail!("YouTube läuft. Vor Änderungen am Encoder den Stream stoppen.");
        }

        if let Some(dir) = self.config_path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::vault::save(&self.config_path, &cfg)?;
        // weitere Kanäle laufen unter eigenen Aufpassern: ihre Änderung startet diesen Kanal nicht neu
        let strip = |c: &Config| Config { channels: Vec::new(), ..c.clone() };
        let changed = strip(&st.config) != strip(&cfg);
        st.config = cfg;
        if changed && st.desired {
            st.generation += 1;
            Self::push(&mut st, "info", "Einstellungen geändert – Kanal startet neu");
            if let Some(mut stdin) = st.stdin.take() {
                let _ = stdin.write_all(b"{\"cmd\":\"stop\"}\n").await;
            }
        }
        drop(st);
        self.wake.notify_one();
        Ok(())
    }

    /// Konfiguration speichern, ohne den Kanal neu zu starten (Live-Umstellung).
    pub async fn set_config_live(&self, mut cfg: Config) -> anyhow::Result<()> {
        cfg.normalize();
        let mut st = self.state.lock().await;
        if (st.desired || st.pid.is_some()) && (st.config.encoder.rtmp.youtube() || st.config.encoder.hls.youtube()) &&
           (st.config.encoder.video != cfg.encoder.video || st.config.encoder.rtmp != cfg.encoder.rtmp || st.config.role != cfg.role) {
            anyhow::bail!("YouTube läuft. Vor Änderungen am Encoder den Stream stoppen.");
        }
        crate::vault::save(&self.config_path, &cfg)?;
        st.config = cfg;
        Ok(())
    }

    pub async fn input_preview(self: &Arc<Self>, devices: &[crate::devices::CaptureDevice]) -> Option<Vec<u8>> {
        // Lock order matches start(). No new capture can race the handoff to the child.
        let mut slot = self.monitor.lock().await;
        let cfg = {
            let st = self.state.lock().await;
            if st.desired || st.pid.is_some() || st.config.role != Role::Encoder { return None; }
            st.config.encoder.clone()
        };
        let input = crate::devices::resolve_input(&cfg.input, devices);
        let source = crate::monitor::Monitor::source(&cfg, &input);
        if !slot.as_ref().is_some_and(|m| m.matches(&source)) {
            let needs_timer = slot.is_none();
            slot.take();
            *slot = crate::monitor::Monitor::open(source);
            slot.as_ref()?;
            if !needs_timer { return slot.as_mut()?.jpeg(); }
            let weak = Arc::downgrade(self);
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    let Some(sup) = weak.upgrade() else { break };
                    let mut guard = sup.monitor.lock().await;
                    let Some(m) = guard.as_ref() else { break };
                    if m.requested.elapsed() >= Duration::from_secs(3) {
                        guard.take();
                        break;
                    }
                }
            });
        }
        slot.as_mut()?.jpeg()
    }

    pub async fn start(&self) {
        let mut monitor = self.monitor.lock().await;
        monitor.take();
        let mut st = self.state.lock().await;
        if !st.desired {
            st.desired = true;
            st.restarts = 0;
            st.last_error = None;
            st.ever_connected = false;
            st.generation += 1;
            *self.session.lock().unwrap() = new_session_id();
            Self::push(&mut st, "info", "Start");
        }
        drop(st);
        self.wake.notify_one();
    }

    pub async fn stop(&self) {
        let mut st = self.state.lock().await;
        if st.desired {
            st.desired = false;
            st.generation += 1;
            Self::push(&mut st, "info", "Stopp");
            if let Some(mut stdin) = st.stdin.take() {
                let _ = stdin.write_all(b"{\"cmd\":\"stop\"}\n").await;
            }
        }
        drop(st);
        self.wake.notify_one();
    }

    pub async fn command(&self, cmd: &ChildCmd) -> bool {
        let mut st = self.state.lock().await;
        let line = serde_json::to_string(cmd).unwrap() + "\n";
        match st.stdin.as_mut() {
            Some(stdin) => stdin.write_all(line.as_bytes()).await.is_ok(),
            None => false,
        }
    }

    pub async fn snapshot(&self) -> Snapshot {
        let st = self.state.lock().await;
        Snapshot {
            running: st.desired,
            phase: st.phase.clone(),
            restarts: st.restarts,
            status: st.status.clone(),
            last_error: st.last_error.clone(),
            events: st.events.iter().cloned().collect(),
            ever_connected: st.ever_connected,
            pid: st.pid,
        }
    }

    async fn spawn_child(&self, cfg: &Config) -> std::io::Result<Child> {

        let mut cfg = cfg.clone();
        if cfg.encoder.record.dir.trim().is_empty() {
            cfg.encoder.record.dir = self.record_dir.to_string_lossy().to_string();
        }
        if cfg.encoder.hls.dir.trim().is_empty() {
            cfg.encoder.hls.dir = self.hls_dir().to_string_lossy().to_string();
        }
        self.fill_rsp(&mut cfg);
        let asr = &mut cfg.encoder.captions.asr;
        if asr.model_path.trim().is_empty() {
            asr.model_path = self.models_dir().join(format!("ggml-{}.bin", asr.model)).to_string_lossy().to_string();
        }

        let _ = std::fs::remove_file(&self.preview_path);
        let mut child=Command::new(&self.exe)
            .arg("channel")
            .arg("--config")
            .arg("-")
            .arg("--preview")
            .arg(&self.preview_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()?;
        let mut data=serde_json::to_vec(&cfg)?;
        data.push(b'\n');
        child.stdin.as_mut().unwrap().write_all(&data).await?;
        Ok(child)
    }

    /// Endlosschleife des Aufpassers. Einmal als Task starten.
    pub async fn run(self: Arc<Self>) {
        let mut backoff = Duration::from_secs(1);
        loop {
            let (cfg, generation) = {
                let mut st = self.state.lock().await;
                if !st.desired {
                    st.phase = "gestoppt".into();
                    st.status = None;
                    drop(st);
                    self.wake.notified().await;
                    continue;
                }
                st.phase = "startet".into();
                (st.config.clone(), st.generation)
            };

            let mut child = match self.spawn_child(&cfg).await {
                Ok(c) => c,
                Err(e) => {
                    let mut st = self.state.lock().await;
                    st.last_error = Some(format!("Kanalprozess startet nicht: {e}"));
                    Self::push(&mut st, "error", format!("Kanalprozess startet nicht: {e}"));
                    drop(st);
                    tokio::time::sleep(backoff).await;
                    continue;
                }
            };
            let started = Instant::now();
            let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
            {
                let mut st = self.state.lock().await;
                st.stdin = child.stdin.take();
                st.pid = child.id();
            }

            let mut last_line = Instant::now();
            let mut last_bytes = (0u64, Instant::now());
            let mut fatal: Option<String> = None;
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            let exit = loop {
                tokio::select! {
                    line = lines.next_line() => match line {
                        Ok(Some(l)) => {
                            last_line = Instant::now();
                            let Ok(msg) = serde_json::from_str::<ChildMsg>(&l) else { continue };
                            let mut st = self.state.lock().await;
                            match msg {
                                ChildMsg::Listen{audio,channels}=>{
                                    use base64::Engine;
                                    if self.listen.receiver_count()>0 && st.config.encoder.audio.listen {
                                        let mut bytes=(channels as u16).to_le_bytes().to_vec();
                                        if base64::engine::general_purpose::STANDARD.decode_vec(audio,&mut bytes).is_ok(){
                                            let _=self.listen.send(bytes.into());
                                        }
                                    }
                                }
                                ChildMsg::Status(s) => {
                                    st.phase = "läuft".into();
                                    if s.bytes > last_bytes.0 { last_bytes = (s.bytes, Instant::now()); }
                                    st.ever_connected |= s.srt.connected;
                                    st.status = Some(s);
                                }
                                ChildMsg::Event { level, text } => Self::push(&mut st, &level, text),
                                ChildMsg::Caption { text } => {
                                    let _ = self.captions.send(text);
                                }
                                ChildMsg::Fatal { text } => {
                                    Self::push(&mut st, "error", text.clone());
                                    fatal = Some(text);
                                }
                            }
                        }
                        _ => break child.wait().await.ok(),
                    },
                    status = child.wait() => break status.ok(),
                    _ = tick.tick() => {
                        let st = self.state.lock().await;
                        let gone = st.generation != generation || !st.desired;
                        let encoder = cfg.role == Role::Encoder;
                        drop(st);
                        let reason = if gone && started.elapsed() > Duration::from_secs(3) {
                            Some("Stopp angefordert, Kanal antwortet nicht")
                        } else if last_line.elapsed() > Duration::from_secs(SILENT_SECS) {
                            Some("Kanal meldet sich nicht mehr")
                        } else if encoder && started.elapsed() > Duration::from_secs(STALL_SECS)
                            && last_bytes.1.elapsed() > Duration::from_secs(STALL_SECS) {
                            Some("Ausgang steht – keine Daten mehr")
                        } else { None };
                        if let Some(r) = reason {
                            if !gone { self.log("error", format!("Aufpasser: {r} – starte neu")).await; }
                            let _ = child.start_kill();
                        }
                    }
                }
            };

            let mut st = self.state.lock().await;
            st.stdin = None;
            st.status = None;
            st.pid = None;
            let code = exit.and_then(|s| s.code());
            if st.generation != generation || !st.desired {
                backoff = Duration::from_secs(1);
                continue;
            }
            st.restarts += 1;
            if started.elapsed() > Duration::from_secs(30) {
                backoff = Duration::from_secs(1);
            }
            let why = fatal.unwrap_or_else(|| format!("Kanal beendet (Code {code:?})"));
            st.last_error = Some(why);
            st.phase = format!("Neustart in {} s", backoff.as_secs());
            let n = st.restarts;
            Self::push(&mut st, "warn", format!("Neustart Nr. {n} in {} s", backoff.as_secs()));
            drop(st);
            tokio::select! {
                _ = tokio::time::sleep(backoff) => {},
                _ = self.wake.notified() => {},
            }
            backoff = (backoff * 2).min(Duration::from_secs(10));
        }
    }
}

/// Weitere Kanäle: je einer mit eigenem Aufpasser, Laufordner und Vorschaubild.
#[derive(Default)]
pub struct ChannelSet {
    list: Mutex<Vec<(crate::config::ExtraChannel, Arc<Supervisor>)>>,
}

impl ChannelSet {
    /// An die Konfiguration angleichen: neue Kanäle anlegen (und bei `autostart`
    /// starten), geänderte neu konfigurieren, entfernte stoppen.
    pub async fn sync(&self, main: &Supervisor, wanted: &[crate::config::ExtraChannel], first_run: bool) {
        let mut list = self.list.lock().await;
        while list.len() > wanted.len() {
            let (_, sup) = list.pop().unwrap();
            sup.stop().await;
        }
        for (i, ch) in wanted.iter().enumerate() {
            if let Some((old, sup)) = list.get_mut(i) {
                if old != ch {
                    let _ = sup.set_config(ch.config()).await;
                    *old = ch.clone();
                }
                continue;
            }
            let dir = main.run_dir.join(format!("kanal-{}", i + 2));
            let sup = Supervisor::new(ch.config(), dir.join("config.json"), dir, main.record_dir.join(format!("kanal-{}", i + 2)));
            tokio::spawn(sup.clone().run());
            if ch.autostart && first_run {
                sup.start().await;
            }
            list.push((ch.clone(), sup));
        }
    }

    pub async fn get(&self, i: usize) -> Option<Arc<Supervisor>> {
        self.list.lock().await.get(i).map(|(_, s)| s.clone())
    }

    /// Name, Rolle und Zustand je weiterem Kanal
    pub async fn overview(&self) -> Vec<serde_json::Value> {
        let list = self.list.lock().await.clone();
        let mut out = Vec::new();
        for (i, (ch, sup)) in list.iter().enumerate() {
            let s = sup.snapshot().await;
            out.push(serde_json::json!({
                "index": i,
                "number": i + 2,
                "name": if ch.name.trim().is_empty() { format!("Kanal {}", i + 2) } else { ch.name.clone() },
                "role": ch.role,
                "running": s.running,
                "phase": s.phase,
                "restarts": s.restarts,
                "last_error": s.last_error,
                "pid": s.pid,
                "status": s.status,
            }));
        }
        out
    }
}

#[tokio::test]
async fn idle_preview_releases_source_before_start() {
    gstreamer::init().unwrap();
    let dir = std::env::temp_dir();
    let sup = Supervisor::new(Config::default(), dir.join("unused.json"), dir.clone(), dir);
    let mut jpeg = None;
    for _ in 0..50 {
        jpeg = sup.input_preview(&[]).await;
        if jpeg.is_some() { break; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(jpeg.is_some());
    assert!(!sup.snapshot().await.running);
    sup.start().await;
    assert!(sup.monitor.lock().await.is_none());
    assert!(sup.input_preview(&[]).await.is_none());
    sup.stop().await;
}

#[tokio::test]
async fn youtube_live_lock_precedes_disk_write() {
    let dir=std::env::temp_dir().join(format!("lz-lock-{}",std::process::id()));
    let mut cfg=Config::default();
    cfg.encoder.rtmp.enabled=true;
    cfg.encoder.rtmp.url="rtmps://a.rtmps.youtube.com/live2/demo".into();
    cfg.normalize();
    let s=Supervisor::new(cfg.clone(),dir.join("config.json"),dir.clone(),dir.join("rec"));
    s.start().await;
    cfg.encoder.video.fps=25;
    assert!(s.set_config(cfg.clone()).await.is_err());
    assert!(s.set_config_live(cfg.clone()).await.is_err());
    assert!(!dir.join("config.json").exists());
    s.stop().await;
    s.set_config(cfg).await.unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}
