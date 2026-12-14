//! Betrieb neben dem Kanal: Statistik-Verlauf, Systemlast, Alarme, Zeitplan.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::Mutex;

use crate::admin::{self, Alarm, AlarmInput, DataDir, Settings};
use crate::config::Role as ChannelRole;
use crate::config::Config;
use crate::supervisor::{Snapshot, Supervisor};

/// Ein Messpunkt alle 5 s, 24 h Verlauf.
const STEP_S: u64 = 5;
const KEEP: usize = 24 * 3600 / STEP_S as usize;

#[derive(Debug, Clone, Serialize, Default)]
pub struct StatPoint {
    pub at_ms: u64,
    pub running: bool,
    pub bitrate_kbps: f64,
    pub rtt_ms: Option<f64>,
    pub lost: u64,
    pub retransmitted: u64,
    pub fps: f64,
    #[serde(default)]
    pub gpu: Option<f64>,
    pub standby: bool,
    pub connected: bool,
    pub cpu: f64,
    /// Short-Term-Lautheit je Spur (LUFS)
    pub loudness: Vec<Option<f64>>,
    /// True Peak je Spur (dBTP)
    pub true_peak: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SystemInfo {
    pub cpu_percent: f64,
    pub memory_percent: f64,
    pub memory_total_gb: f64,
    pub disk_free_gb: f64,
    pub disk_total_gb: f64,
    pub hostname: String,
    pub uptime_s: u64,
    /// GPU-Auslastung, wenn das System sie meldet (Mac: ioreg, NVIDIA: nvidia-smi)
    pub gpu_percent: Option<f64>,
}

/// Freier und gesamter Platz (GB) des Laufwerks, auf dem `dir` liegt. Fragt nur
/// dieses eine Dateisystem ab (statvfs), nicht alle Laufwerke wie `sysinfo::Disks`.
#[cfg(unix)]
pub fn disk_space(dir: &std::path::Path) -> Option<(f64, f64)> {
    use std::os::unix::ffi::OsStrExt;
    // der Ordner muss nicht existieren: nächster vorhandener Elternordner
    let existing = dir.ancestors().find(|p| p.exists())?;
    let c = std::ffi::CString::new(existing.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let frag = st.f_frsize as f64;
    Some((st.f_bavail as f64 * frag / 1e9, st.f_blocks as f64 * frag / 1e9))
}

#[cfg(not(unix))]
pub fn disk_space(dir: &std::path::Path) -> Option<(f64, f64)> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let d = disks.iter().filter(|d| dir.starts_with(d.mount_point())).max_by_key(|d| d.mount_point().as_os_str().len())?;
    Some((d.available_space() as f64 / 1e9, d.total_space() as f64 / 1e9))
}

/// GPU-Auslastung ohne Administratorrechte: macOS über `ioreg` (IOAccelerator,
/// „Device Utilization %“), sonst `nvidia-smi`, wenn vorhanden.
pub fn gpu_percent() -> Option<f64> {
    let run = |cmd: &str, args: &[&str]| std::process::Command::new(cmd).args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    if cfg!(target_os = "macos") {
        return run("ioreg", &["-r", "-d", "1", "-c", "IOAccelerator"]).and_then(|t| parse_ioreg_gpu(&t));
    }
    run("nvidia-smi", &["--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"]).and_then(|t| t.lines().filter_map(|l| l.trim().parse::<f64>().ok()).reduce(f64::max))
}

/// höchste „Device Utilization %“ aller Grafikchips
pub fn parse_ioreg_gpu(t: &str) -> Option<f64> {
    t.match_indices("\"Device Utilization %\"=")
        .filter_map(|(i, m)| t[i + m.len()..].split(|c: char| !c.is_ascii_digit()).next()?.parse::<f64>().ok())
        .reduce(f64::max)
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveAlarm {
    #[serde(flatten)]
    pub alarm: Alarm,
    pub since_ms: u64,
}

/// Zustand zwischen zwei Alarm-Prüfungen (Dauer ohne Signal, Neustarts, Formatwechsel).
#[derive(Default)]
pub struct AlarmTracker {
    standby_for: f64,
    no_peer_for: f64,
    restarts: VecDeque<(u64, u32)>,
    last_lost: u64,
    last_format: Option<String>,
    /// letzter Wechsel: vorher, nachher, Zeitpunkt
    format_change: Option<(String, String, u64)>,
    last_uptime: f64,
}

impl AlarmTracker {
    /// Ein Durchlauf (alle 5 s). Zweiter Wert: Formatwechsel fürs Protokoll.
    pub fn step(&mut self, snap: &Snapshot, cfg: &Config, info: &SystemInfo, now: u64) -> (AlarmInput, Option<String>) {
        let st = snap.status.as_ref();
        let running = snap.running;
        let mut log = None;
        self.standby_for = if st.is_some_and(|s| s.standby) { self.standby_for + STEP_S as f64 } else { 0.0 };
        self.no_peer_for = if running && st.is_some_and(|s| !s.srt.connected) { self.no_peer_for + STEP_S as f64 } else { 0.0 };
        if self.restarts.back().is_none_or(|&(_, n)| n != snap.restarts) {
            self.restarts.push_back((now, snap.restarts));
        }
        while self.restarts.front().is_some_and(|&(t, _)| now - t > 600_000) && self.restarts.len() > 1 {
            self.restarts.pop_front();
        }
        let restarts_10min = match (self.restarts.front(), self.restarts.back()) {
            (Some(a), Some(b)) => b.1.saturating_sub(a.1),
            _ => 0,
        };
        // Kanal neu gestartet (Laufzeit kleiner als zuletzt): neues Format ist kein Wechsel am Eingang
        let up = st.map(|s| s.uptime_s).unwrap_or(0.0);
        if up < self.last_uptime {
            self.last_format = None;
        }
        self.last_uptime = up;
        if let Some(f) = st.and_then(|s| s.input_format.clone()) {
            if let Some(prev) = self.last_format.as_ref().filter(|p| **p != f) {
                self.format_change = Some((prev.clone(), f.clone(), now));
                log = Some(format!("Eingangsformat gewechselt: {prev} → {f}"));
            }
            self.last_format = Some(f);
        }
        if !running {
            self.last_format = None;
        }
        let lost = st.map(|s| s.srt.lost).unwrap_or(0);
        let lost_per_min = lost.saturating_sub(self.last_lost) as f64 * 60.0 / STEP_S as f64;
        self.last_lost = lost;

        let input = AlarmInput {
            running,
            encoder: cfg.role == ChannelRole::Encoder,
            standby_for_s: self.standby_for,
            no_peer_for_s: self.no_peer_for,
            bitrate_kbps: st.map(|s| s.bitrate_kbps),
            lost_per_min,
            restarts_10min,
            cpu_percent: info.cpu_percent,
            memory_percent: info.memory_percent,
            disk_free_gb: if info.disk_total_gb > 0.0 { info.disk_free_gb } else { f64::MAX },
            last_error: snap.last_error.clone(),
            gpu_percent: info.gpu_percent,
            // Bildrate erst nach dem Anlauf bewerten
            fps: st.filter(|s| s.uptime_s >= 10.0 && cfg.role == ChannelRole::Encoder).map(|s| (s.fps, cfg.encoder.video.fps)),
            format_change: self.format_change.as_ref().map(|(a, b, t)| (a.clone(), b.clone(), now.saturating_sub(*t) as f64 / 1000.0)),
            // Short-Term braucht 3 s Anlauf; vorher keine Lautheitsalarme
            tracks: st
                .filter(|s| s.uptime_s >= 6.0)
                .map(|s| {
                    s.audio_tracks
                        .iter()
                        .map(|t| {
                            let l = t.loudness.clone().unwrap_or_default();
                            (t.name.clone().unwrap_or_else(|| format!("Spur {}", t.index + 1)), l.short_term, l.true_peak, l.silent_s, t.target)
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        (input, log)
    }
}

pub struct Ops {
    pub data: DataDir,
    pub settings: Mutex<Settings>,
    pub stats: Mutex<VecDeque<StatPoint>>,
    pub alarms: Mutex<Vec<ActiveAlarm>>,
    pub system: Mutex<SystemInfo>,
    /// Uploads fertiger Aufnahmen
    pub uploads: Arc<crate::upload::Uploader>,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Ops {
    pub fn new(data: DataDir) -> Arc<Self> {
        let settings: Settings = crate::vault::load(&data.settings()).unwrap_or_else(|_|{tracing::error!("Einstellungen nicht lesbar");Default::default()});
        Arc::new(Self {
            uploads: crate::upload::Uploader::new(data.root.clone()),
            data,
            settings: Mutex::new(settings),
            stats: Mutex::new(VecDeque::new()),
            alarms: Mutex::new(Vec::new()),
            system: Mutex::new(SystemInfo::default()),
        })
    }

    pub async fn save_settings(&self, s: Settings) -> anyhow::Result<()> {
        crate::vault::save(&self.data.settings(), &s)?;
        *self.settings.lock().await = s;
        Ok(())
    }

    /// Statistik, Systemlast und Alarme – alle 5 s.
    pub async fn monitor(self: Arc<Self>, sup: Arc<Supervisor>) {
        let mut sys = sysinfo::System::new();
        let mut tick = tokio::time::interval(Duration::from_secs(STEP_S));
        let mut tracker = AlarmTracker::default();
        let disk_busy = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut disk = (0.0, 0.0);
        loop {
            tick.tick().await;
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            let rec_dir = self.data.recordings();
            // Platz nur für den Aufnahmeordner und außerhalb der Laufzeit: ein
            // hängendes Netzlaufwerk blockiert statfs, im Worker stünde sonst
            // der ganze Webserver.
            if !disk_busy.swap(true, std::sync::atomic::Ordering::AcqRel) {
                let (busy, dir) = (disk_busy.clone(), rec_dir.clone());
                let job = tokio::task::spawn_blocking(move || {
                    let r = disk_space(&dir);
                    busy.store(false, std::sync::atomic::Ordering::Release);
                    r
                });
                match tokio::time::timeout(Duration::from_secs(2), job).await {
                    Ok(Ok(Some(d))) => disk = d,
                    Ok(_) => disk = (0.0, 0.0),
                    Err(_) => sup.log("warn", format!("Freier Platz in {} nicht lesbar (Laufwerk antwortet nicht)", rec_dir.display())).await,
                }
            }
            let info = SystemInfo {
                cpu_percent: sys.global_cpu_usage() as f64,
                memory_percent: if sys.total_memory() > 0 { sys.used_memory() as f64 * 100.0 / sys.total_memory() as f64 } else { 0.0 },
                memory_total_gb: sys.total_memory() as f64 / 1e9,
                disk_free_gb: disk.0,
                disk_total_gb: disk.1,
                hostname: sysinfo::System::host_name().unwrap_or_default(),
                uptime_s: sysinfo::System::uptime(),
                gpu_percent: tokio::task::spawn_blocking(gpu_percent).await.ok().flatten(),
            };

            // Platz schaffen: älteste Aufnahmen löschen
            let (auto_delete, min_free) = {
                let s = self.settings.lock().await;
                (s.delete_oldest_recordings, s.alarms.disk_free_gb as f64)
            };
            if auto_delete && min_free > 0.0 && info.disk_total_gb > 0.0 && info.disk_free_gb < min_free {
                let need = ((min_free - info.disk_free_gb) * 1e9) as u64;
                let files = admin::list_files(&rec_dir, &[".ts", ".mp4"]);
                for name in admin::recordings_to_delete(&files, need) {
                    if admin::remove_recording(&rec_dir, &name).is_ok() {
                        sup.log("warn", format!("Platz knapp – älteste Aufnahme gelöscht: {name}")).await;
                    }
                }
            }
            let snap = sup.snapshot().await;
            let cfg = sup.config().await;
            let st = snap.status.as_ref();
            let running = snap.running;
            let now = now_ms();
            let (input, format_log) = tracker.step(&snap, &cfg, &info, now);
            if let Some(t) = format_log {
                sup.log("warn", t).await;
            }
            let fresh = admin::evaluate_alarms(&self.settings.lock().await.alarms, &input);
            self.apply_alarms(&sup, &fresh, now).await;
            let lost = st.map(|s| s.srt.lost).unwrap_or(0);

            let point = StatPoint {
                at_ms: now,
                running,
                bitrate_kbps: st.map(|s| s.bitrate_kbps).unwrap_or(0.0),
                rtt_ms: st.and_then(|s| s.srt.rtt_ms),
                lost,
                retransmitted: st.map(|s| s.srt.retransmitted).unwrap_or(0),
                fps: st.map(|s| s.fps).unwrap_or(0.0),
                gpu: info.gpu_percent,
                standby: st.is_some_and(|s| s.standby),
                connected: st.is_some_and(|s| s.srt.connected),
                cpu: info.cpu_percent,
                loudness: st.map(|s| s.audio_tracks.iter().map(|t| t.loudness.as_ref().and_then(|l| l.short_term)).collect()).unwrap_or_default(),
                true_peak: st.map(|s| s.audio_tracks.iter().map(|t| t.loudness.as_ref().and_then(|l| l.true_peak)).collect()).unwrap_or_default(),
            };
            *self.system.lock().await = info;
            let mut stats = self.stats.lock().await;
            stats.push_back(point);
            while stats.len() > KEEP {
                stats.pop_front();
            }
        }
    }

    /// Neue und erledigte Alarme übernehmen, protokollieren und per Mail melden.
    pub async fn apply_alarms(&self, sup: &Arc<Supervisor>, fresh: &[Alarm], now: u64) {
        let mut fired: Vec<(&'static str, String)> = Vec::new();
        let mut cleared: Vec<(&'static str, String)> = Vec::new();
        {
            let mut active = self.alarms.lock().await;
            for a in fresh {
                if !active.iter().any(|x| x.alarm.id == a.id) {
                    fired.push((a.level, a.text.clone()));
                    active.push(ActiveAlarm { alarm: a.clone(), since_ms: now });
                }
            }
            active.retain(|x| {
                let keep = fresh.iter().any(|a| a.id == x.alarm.id);
                if !keep {
                    cleared.push((x.alarm.level, x.alarm.text.clone()));
                }
                keep
            });
            for x in active.iter_mut() {
                if let Some(a) = fresh.iter().find(|a| a.id == x.alarm.id) {
                    x.alarm.text = a.text.clone();
                }
            }
        }
        for (level, t) in &fired {
            sup.log(level, format!("Alarm: {t}")).await;
        }
        for (_, c) in &cleared {
            sup.log("ok", format!("Alarm erledigt: {c}")).await;
        }
        let m = self.settings.lock().await.mail.clone();
        if !m.enabled {
            return;
        }
        let relevant = |(l, _): &(&str, String)| !m.errors_only || *l == "error";
        fired.retain(relevant);
        cleared.retain(relevant);
        if !m.cleared {
            cleared.clear();
        }
        if fired.is_empty() && cleared.is_empty() {
            return;
        }
        let host = self.hostname().await;
        let cleared: Vec<String> = cleared.into_iter().map(|(_, t)| t).collect();
        let (subject, body) = crate::mail::alarm_mail(&host, &fired, &cleared);
        let sup = sup.clone();
        tokio::spawn(async move {
            match crate::mail::send(&m, &subject, &body).await {
                Ok(()) => sup.log("info", format!("Alarm-Mail an {} verschickt", m.to.trim())).await,
                Err(e) => sup.log("warn", format!("Alarm-Mail nicht verschickt: {e:#}")).await,
            }
        });
    }

    pub async fn hostname(&self) -> String {
        let h = self.system.lock().await.hostname.clone();
        if h.is_empty() { sysinfo::System::host_name().unwrap_or_default() } else { h }
    }

    /// Messwerte für Prometheus und Influx
    pub async fn metrics(&self, sup: &Supervisor) -> Vec<crate::metrics::Sample> {
        let (snap, cfg) = (sup.snapshot().await, sup.config().await);
        let sys = self.system.lock().await.clone();
        let alarms = self.alarms.lock().await.clone();
        crate::metrics::collect(&snap, &cfg, &sys, &alarms)
    }

    /// Influx-Push im eingestellten Takt; ohne Adresse ruht die Schleife.
    pub async fn influx_push(self: Arc<Self>, sup: Arc<Supervisor>) {
        let mut failing = false;
        loop {
            let s = self.settings.lock().await.metrics.influx.clone();
            tokio::time::sleep(Duration::from_secs(s.interval_s.max(1) as u64)).await;
            if s.url.trim().is_empty() {
                failing = false;
                continue;
            }
            let ts = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0) as i128;
            let body = crate::metrics::influx(&self.metrics(&sup).await, &self.hostname().await, ts);
            let err = match crate::metrics::post(s.url.trim(), s.token.trim(), &body).await {
                Ok(c) if (200..300).contains(&c) => None,
                Ok(c) => Some(format!("Antwort {c}")),
                Err(e) => Some(format!("{e:#}")),
            };
            // nur Wechsel protokollieren, nicht jeden Takt
            match (err, failing) {
                (Some(e), false) => {
                    sup.log("warn", format!("Influx-Push fehlgeschlagen: {e}")).await;
                    failing = true;
                }
                (None, true) => {
                    sup.log("ok", "Influx-Push läuft wieder").await;
                    failing = false;
                }
                _ => {}
            }
        }
    }

    /// Zeitplan: schaltet nur bei Wechsel des Sollzustands, damit Handbedienung
    /// zwischen zwei Terminen nicht überstimmt wird.
    pub async fn scheduler(self: Arc<Self>, sup: Arc<Supervisor>) {
        let mut tick = tokio::time::interval(Duration::from_secs(10));
        let mut was: Option<String> = None;
        loop {
            tick.tick().await;
            let entries = self.settings.lock().await.schedule.clone();
            let now_entry = admin::schedule_active(&entries, admin::local_now()).cloned();
            let key = now_entry.as_ref().map(|e| format!("{}|{}|{}", e.name, e.start, e.stop));
            if key == was {
                continue;
            }
            match &now_entry {
                Some(e) => {
                    if !e.preset.is_empty() {
                        if let Some(p) = load_preset(&self.data, &e.preset) {
                            let cfg = admin::apply_preset(&sup.config().await, &p);
                            let _ = sup.set_config(cfg).await;
                        }
                    }
                    sup.log("info", format!("Zeitplan: „{}“ beginnt", e.name)).await;
                    sup.start().await;
                }
                None => {
                    if was.is_some() {
                        sup.log("info", "Zeitplan: Sendefenster vorbei").await;
                        sup.stop().await;
                    }
                }
            }
            was = key;
        }
    }
}

pub fn load_preset(data: &DataDir, name: &str) -> Option<crate::config::Config> {
    if let Some((_, c)) = admin::builtin_presets().into_iter().find(|(n, _)| *n == name) {
        return Some(c);
    }
    let file = admin::safe_name(name)?;
    let p = data.presets().join(format!("{file}.json"));
    p.is_file().then(||crate::vault::load(&p).ok()).flatten()
}

pub fn list_presets(data: &DataDir) -> Vec<serde_json::Value> {
    let mut v: Vec<serde_json::Value> =
        admin::builtin_presets().into_iter().map(|(n, _)| serde_json::json!({"name": n, "builtin": true})).collect();
    for f in admin::list_files(&data.presets(), &[".json"]) {
        v.push(serde_json::json!({"name": f.name.trim_end_matches(".json"), "builtin": false, "modified_ms": f.modified_ms}));
    }
    v
}

/// Bericht als CSV: Verlauf und Ereignisse.
pub fn report_csv(stats: &[StatPoint], events: &[crate::supervisor::Event]) -> String {
    let ts = |ms: u64| {
        chrono::DateTime::from_timestamp_millis(ms as i64)
            .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default()
    };
    let mut s = String::from("zeit;laeuft;bitrate_kbps;rtt_ms;verloren;wiederholt;fps;standbild;verbunden;cpu;lautheit_s_lufs_je_spur;true_peak_dbtp_je_spur\n");
    let join = |v: &[Option<f64>]| v.iter().map(|x| x.map(|x| format!("{x:.1}")).unwrap_or_default()).collect::<Vec<_>>().join("/");
    for p in stats {
        s.push_str(&format!(
            "{};{};{:.0};{};{};{};{:.1};{};{};{:.0};{};{}\n",
            ts(p.at_ms),
            p.running as u8,
            p.bitrate_kbps,
            p.rtt_ms.map(|r| format!("{r:.2}")).unwrap_or_default(),
            p.lost,
            p.retransmitted,
            p.fps,
            p.standby as u8,
            p.connected as u8,
            p.cpu,
            join(&p.loudness),
            join(&p.true_peak)
        ));
    }
    s.push_str("\nzeit;stufe;ereignis\n");
    for e in events {
        s.push_str(&format!("{};{};{}\n", ts(e.at_ms), e.level, e.text.replace(';', ",")));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_space_of_missing_subdir() {
        let (free, total) = disk_space(&std::env::temp_dir().join("lzs-gibt-es-nicht/aufnahmen")).expect("statvfs");
        assert!(total > 0.0 && free >= 0.0 && free <= total, "{free} / {total}");
    }

    #[test]
    fn ioreg_gpu_parse() {
        let t = r#"| "PerformanceStatistics" = {"Device Utilization %"=23,"Renderer Utilization %"=20} ... {"Device Utilization %"=41}"#;
        assert_eq!(parse_ioreg_gpu(t), Some(41.0));
        assert_eq!(parse_ioreg_gpu("nichts"), None);
        #[cfg(target_os = "macos")]
        assert!(gpu_percent().is_some_and(|g| (0.0..=100.0).contains(&g)), "ioreg liefert keine GPU-Last");
    }

    #[test]
    fn csv_has_header_and_rows() {
        let p = StatPoint {
            at_ms: 1_762_300_000_000,
            running: true,
            bitrate_kbps: 8000.4,
            rtt_ms: Some(1.234),
            loudness: vec![Some(-23.04), None, Some(-18.0)],
            ..Default::default()
        };
        let e = crate::supervisor::Event { at_ms: 1_762_300_000_000, level: "ok".into(), text: "a;b".into() };
        let csv = report_csv(&[p], &[e]);
        assert!(csv.starts_with("zeit;laeuft;bitrate_kbps"));
        assert!(csv.contains(";1;8000;1.23;"));
        assert!(csv.contains(";-23.0//-18.0;"), "{csv}");
        assert!(csv.contains(";ok;a,b"));
    }

    #[test]
    fn builtin_preset_lookup() {
        let d = DataDir::new(std::env::temp_dir().join("lzs-preset-test"));
        assert!(load_preset(&d, "H.264 720p50 schmal").is_some());
        assert!(load_preset(&d, "../x").is_none());
        assert!(list_presets(&d).len() >= 5);
    }
}
