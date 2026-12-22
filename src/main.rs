use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use gstreamer as gst;

use lz_streamer::caps::Capabilities;
use lz_streamer::channel::{self, ChannelOptions};
use lz_streamer::config::{Codec, Config, OutputKind, Role};
use lz_streamer::server::{self, App};
use lz_streamer::supervisor::Supervisor;
use lz_streamer::{devices, latency};

#[derive(Parser)]
#[command(name = "lz-streamer", version, about = "Video-Encoder/Decoder: Eingang → Encoder → SRT/RTMP")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// AV2-Videoprobe aus einer lokalen Aufnahme, 8 fps, ohne Ton
    Av2 {
        input: PathBuf,
        output: PathBuf,
        #[arg(long,default_value_t=320)]
        width: u32,
        #[arg(long,default_value_t=8)]
        frames: u32,
    },
    /// Weboberfläche und Aufpasser starten (Standard)
    Serve {
        #[arg(long, default_value_t = lz_streamer::DEFAULT_PORT)]
        port: u16,
        /// 0.0.0.0, um die Oberfläche im Netz erreichbar zu machen (ohne Anmeldung!)
        #[arg(long, default_value = "127.0.0.1")]
        bind: String,
        /// Eigene Konfigurationsdatei statt der im Benutzerordner
        #[arg(long)]
        config: Option<PathBuf>,
        /// Kanal nach dem Start sofort einschalten
        #[arg(long)]
        autostart: bool,
        /// Oberfläche über HTTPS (auch in der Verwaltung einstellbar)
        #[arg(long)]
        https: bool,
        /// OSC-Empfang (Untertitel, Grafik, Schalter), z. B. 0.0.0.0:4211 für Companion auf einem anderen Rechner
        #[arg(long, default_value = "127.0.0.1:4211")]
        osc: String,
    },
    /// Einen Kanal direkt ausführen (so startet der Aufpasser seine Kindprozesse)
    Channel {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        preview: Option<PathBuf>,
    },
    /// Latenz Testbild → SRT → Decoder auf diesem Rechner messen
    Latenz {
        #[arg(long, default_value = "auto")]
        encoder: String,
        #[arg(long)]
        h265: bool,
        #[arg(long, default_value_t = 120)]
        srt_latency: u32,
        #[arg(long, default_value_t = 7)]
        runden: usize,
        /// Ohne Tonspur messen
        #[arg(long)]
        ohne_ton: bool,
        #[arg(long, default_value = "auto")]
        decoder: String,
        /// Puffer des TS-Demuxers in ms
        #[arg(long, default_value_t = 40)]
        demux: u32,
        /// TS mit konstanter Rate in kbit/s (Nullpakete), 0 = variabel
        #[arg(long, default_value_t = 0)]
        cbr: u32,
        /// im Takt der PCR senden
        #[arg(long)]
        takt: bool,
        /// Multiplexer: auto, lz (eigener) oder mpegtsmux
        #[arg(long, default_value = "auto")]
        mux: String,
        /// eigener Mux: fester Abstand PCR → PTS in ms (0 = lernen)
        #[arg(long, default_value_t = 0)]
        mux_verzug: u32,
        /// Reserve am Decoder-Ausgang in ms
        #[arg(long, default_value_t = 60)]
        reserve: u32,
        /// Ausgabeformat, z. B. 3840x2160 (größer als HD: Testbild wird hochskaliert)
        #[arg(long, default_value = "1280x720")]
        format: String,
        #[arg(long, default_value_t = 50)]
        fps: u32,
    },
    /// Spracherkennung an einer Aufnahme messen: Text, Verzug, Wortfehlerrate
    UntertitelMessen {
        #[arg(long)]
        audio: PathBuf,
        /// Referenztext (Datei) für die Wortfehlerrate
        #[arg(long)]
        referenz: Option<PathBuf>,
        /// Pfad zur ggml-Modelldatei
        #[arg(long)]
        modell: PathBuf,
        #[arg(long, default_value = "de")]
        sprache: String,
        #[arg(long, default_value_t = 2000)]
        chunk: u32,
    },
    /// Untertitel live messen: Video in Echtzeit durch Encoder (Spracherkennung) → SRT → Decoder
    UntertitelLiveMessen {
        #[arg(long)]
        video: PathBuf,
        /// Sprachbeginn je Äußerung (s) und Text, TAB-getrennt
        #[arg(long)]
        onsets: PathBuf,
        #[arg(long)]
        referenz: PathBuf,
        #[arg(long)]
        modell: PathBuf,
        #[arg(long, default_value = "de")]
        sprache: String,
        /// ins Englische übersetzen
        #[arg(long)]
        uebersetzen: bool,
        /// zusätzlich Englisch auf CC3 (Übersetzung); Pfad zur englischen Referenz
        #[arg(long)]
        zweitsprache: Option<PathBuf>,
        /// Whisper-Modell der Übersetzung (z. B. base, small)
        #[arg(long)]
        zweitmodell: Option<String>,
        /// pop-on, roll-up2, roll-up3 …
        #[arg(long, default_value = "roll-up2")]
        modus: String,
        #[arg(long, default_value_t = 3000)]
        chunk: u32,
        /// Wort für Wort senden (Roll-up)
        #[arg(long)]
        woerter: bool,
        /// Ausgabe nicht nach Sprechzeit takten
        #[arg(long)]
        ungetaktet: bool,
    },
    /// Sprache/Musik/Pause-Erkennung an einem Korpus prüfen (<ordner>/<klasse>/*.wav)
    KlassenMessen {
        #[arg(long)]
        korpus: PathBuf,
        /// regeln (Merkmale, ohne Modell) oder netz (Silero + YAMNet)
        #[arg(long, default_value = "regeln")]
        verfahren: String,
        /// Modellordner für `netz` (Vorgabe: <Daten>/lz-streamer/modelle/a3)
        #[arg(long)]
        modelle: Option<PathBuf>,
        /// `netz` ohne gelernten Kopf (feste Regeln über AudioSet-Gruppen)
        #[arg(long)]
        ohne_kopf: bool,
        /// Merkmale je Fenster als JSON-Zeilen schreiben (für kopf-lernen.py)
        #[arg(long)]
        merkmale: Option<PathBuf>,
    },
    /// Hilfsprozess für ein VST3-Plugin (wird von `lzplugin` gestartet)
    #[command(hide = true)]
    PluginHost {
        #[arg(long)]
        plugin: String,
        /// nur prüfen (für den Scan): laden, kurz verarbeiten, `ok <latenz>` ausgeben
        #[arg(long)]
        probe: bool,
        #[arg(long, default_value_t = 2)]
        channels: usize,
    },
    /// Gefundene Encoder, Geräte und fehlende Bausteine anzeigen
    Info,
}

fn config_path(custom: Option<PathBuf>) -> PathBuf {
    custom.unwrap_or_else(|| {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("lz-streamer").join("config.json")
    })
}

fn load_config(path: &PathBuf) -> Result<Config> {
    let mut c: Config = lz_streamer::vault::load(path)?;
    c.normalize();
    Ok(c)
}

fn main() -> Result<()> {
    lz_streamer::bundle::prepare();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .init();
    gst::init().context("GStreamer lässt sich nicht starten – ist es installiert?")?;
    let cli = Cli::parse();
    let desktop = cli.cmd.is_none();
    match cli.cmd.unwrap_or(Cmd::Serve { port: lz_streamer::DEFAULT_PORT, bind: "127.0.0.1".into(), config: None, autostart: false, https: false, osc: "127.0.0.1:4211".into() }) {
        Cmd::Av2 { input, output, width, frames } => {
            use std::io::Write;
            anyhow::ensure!(!output.exists(), "Ausgabedatei existiert bereits");
            let data = lz_streamer::av2::export(&input, width, frames)?;
            std::fs::File::create_new(output)?.write_all(&data)?;
            println!("AV2 geprüft, {frames} Bilder, {} Bytes", data.len());
            Ok(())
        }
        Cmd::Channel { config, preview } => {
            let cfg: Config = if config.as_os_str()=="-" {
                let mut line=String::new();
                std::io::stdin().read_line(&mut line)?;
                serde_json::from_str(&line)?
            } else { serde_json::from_slice(&std::fs::read(&config)?)? };
            let opts = ChannelOptions { preview_path: preview };
            // macOS: Videofenster brauchen die Ereignisschleife im Hauptthread
            let windowed = cfg.role == Role::Decoder && cfg.decoder.output == OutputKind::Window;
            #[cfg(target_os = "macos")]
            let code = if windowed { gst::macos_main(move || channel::run_child(cfg, opts)) } else { channel::run_child(cfg, opts) };
            #[cfg(not(target_os = "macos"))]
            let code = {
                let _ = windowed;
                channel::run_child(cfg, opts)
            };
            std::process::exit(code);
        }
        Cmd::Latenz { encoder, h265, srt_latency, runden, ohne_ton, decoder, demux, cbr, takt, mux, mux_verzug, reserve, format, fps } => {
            let opts = latency::MeasureOptions {
                codec: if h265 { Codec::H265 } else { Codec::H264 },
                encoder,
                srt_latency_ms: srt_latency,
                rounds: runden.max(1),
                audio: !ohne_ton,
                decoder,
                demux_latency_ms: demux,
                output_buffer_ms: reserve,
                cbr_kbps: cbr,
                pace: takt,
                muxer: serde_json::from_value(serde_json::Value::String(mux.clone())).map_err(|_| anyhow::anyhow!("--mux: auto, lz oder mpegtsmux, nicht „{mux}“"))?,
                mux_delay_ms: mux_verzug,
                width: format.split('x').next().and_then(|w| w.parse().ok()).unwrap_or(1280),
                height: format.split('x').nth(1).and_then(|h| h.parse().ok()).unwrap_or(720),
                fps,
                ..Default::default()
            };
            let r = latency::measure(&opts)?;
            println!(
                "Encoder {} · SRT-Latenz {} ms · Testbild→SRT→Decoder-Ausgang: Median {} ms (min {}, max {}) · Einzelwerte {:?} · gemeldete Pipeline-Latenz Encoder {:?} ms, Decoder {:?} ms",
                r.encoder, r.srt_latency_ms, r.median_ms, r.min_ms, r.max_ms, r.samples_ms, r.encoder_pipeline_ms, r.decoder_pipeline_ms
            );
            let s = &r.stages;
            println!(
                "Aufschlüsselung (Median): Quelle {} ms · Encode {} ms · Parser+Mux {} ms · SRT+Demux+Decode {} ms · Ausgabe {} ms",
                s.source_ms, s.encode_ms, s.mux_ms, s.transport_decode_ms, s.output_ms
            );
            println!(
                "Zu spät gezeigte Bilder am Decoder (> 20 ms): {}{}",
                r.late_frames,
                r.mux_delay_ms.map(|d| format!(" · eigener Mux, PCR→PTS {d} ms")).unwrap_or_default()
            );
            Ok(())
        }
        Cmd::UntertitelMessen { audio, referenz, modell, sprache, chunk } => {
            let name = modell.file_stem().map(|s| s.to_string_lossy().trim_start_matches("ggml-").to_string()).unwrap_or_default();
            let cfg = lz_streamer::asr::AsrConfig { model: name, model_path: modell.to_string_lossy().to_string(), language: sprache, chunk_ms: chunk, ..Default::default() };
            let reference = referenz.map(std::fs::read_to_string).transpose()?;
            let m = lz_streamer::asr::measure_file(&audio, &cfg, reference.as_deref())?;
            println!("{}", serde_json::to_string_pretty(&m)?);
            Ok(())
        }
        Cmd::UntertitelLiveMessen { video, onsets, referenz, modell, sprache, uebersetzen, zweitsprache, zweitmodell, modus, chunk, woerter, ungetaktet } => {
            let mode: lz_streamer::config::CaptionMode = serde_json::from_value(serde_json::Value::String(modus))?;
            let m = lz_streamer::caption_measure::LiveMeasure {
                video,
                onsets,
                reference: referenz,
                language: sprache,
                model_path: modell.to_string_lossy().to_string(),
                translate: uebersetzen,
                second: zweitsprache,
                second_model: zweitmodell,
                mode,
                chunk_ms: chunk,
                word_mode: woerter,
                paced: !ungetaktet,
                work_dir: std::env::temp_dir(),
            };
            let r = lz_streamer::caption_measure::run(&m)?;
            println!("{}", serde_json::to_string_pretty(&r)?);
            Ok(())
        }
        Cmd::PluginHost { plugin, channels, probe } => if probe { lz_streamer::plugin::probe(&plugin, channels) } else { lz_streamer::plugin::run_host(&plugin, channels) },
        Cmd::KlassenMessen { korpus, verfahren, modelle, ohne_kopf, merkmale } => {
            let r = if verfahren == "netz" {
                let dir = modelle.unwrap_or_else(lz_streamer::vadml::default_dir);
                let (rows, us) = lz_streamer::vadml::run_corpus(&korpus, &dir, !ohne_kopf)?;
                if let Some(path) = merkmale {
                    use std::io::Write;
                    let mut f = std::io::BufWriter::new(std::fs::File::create(&path)?);
                    for l in &rows {
                        let mut v = serde_json::to_value(&l.w)?;
                        v["truth"] = serde_json::to_value(l.truth)?;
                        v["file"] = l.file.clone().into();
                        v["emb"] = serde_json::to_value(&l.w.emb)?;
                        writeln!(f, "{v}")?;
                    }
                }
                lz_streamer::vad::tally(rows.iter().map(|l| (l.truth, l.class)), us)
            } else {
                lz_streamer::vad::evaluate_corpus(&korpus)?
            };
            for (c, ok, n) in &r.per_class {
                println!("{c:?}: {ok}/{n} = {:.1} %", if *n > 0 { *ok as f64 * 100.0 / *n as f64 } else { 0.0 });
            }
            println!("Verwechslungen: {:?}", r.confusion.iter().filter(|(a, b, _)| a != b).collect::<Vec<_>>());
            // Gruppe „Musik“ (Gesang oder Orgel) – das, was A2/K1 brauchen
            let music: usize = r.confusion.iter().filter(|(a, b, _)| a.is_music() && b.is_music()).map(|(_, _, n)| n).sum();
            let music_all: usize = r.confusion.iter().filter(|(a, _, _)| a.is_music()).map(|(_, _, n)| n).sum();
            if music_all > 0 {
                println!("Musik als Musik erkannt: {music}/{music_all} = {:.1} %", music as f64 * 100.0 / music_all as f64);
            }
            println!("Rechenzeit: {:.0} µs je 10 ms Audio", r.us_per_10ms);
            Ok(())
        }
        Cmd::Info => {
            let caps = Capabilities::probe();
            println!("{}", serde_json::to_string_pretty(&caps)?);
            println!("DeckLink-Geräte: {:?}", devices::decklink_devices());
            for m in caps.missing() {
                println!("Fehlt: {m}");
            }
            Ok(())
        }
        Cmd::Serve { port, bind, config, autostart, https, osc } => serve(port, bind, config_path(config), autostart, https, osc, desktop),
    }
}

async fn open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(windows)]
    let opener = "explorer.exe";
    #[cfg(not(any(windows, target_os = "macos")))]
    let opener = "xdg-open";
    if tokio::process::Command::new(opener).arg(url).status().await.is_err() {
        tracing::warn!("Bitte im Browser öffnen: {url}");
    }
}

#[tokio::main]
async fn serve(port: u16, bind: String, cfg_path: PathBuf, autostart: bool, https: bool, osc: String, desktop: bool) -> Result<()> {
    let cfg = load_config(&cfg_path)?;
    let run_dir = std::env::temp_dir().join(format!("lz-streamer-{port}"));
    let data = lz_streamer::admin::DataDir::new(cfg_path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from(".")));
    let sup = Supervisor::new(cfg, cfg_path.clone(), run_dir, data.recordings());
    let ops = lz_streamer::ops::Ops::new(data);
    let caps = Capabilities::probe();
    for m in caps.missing() {
        tracing::warn!("{m}");
    }
    let devices = tokio::task::spawn_blocking(devices::decklink_devices).await.unwrap_or_default();
    if devices.is_empty() {
        sup.log("info", "Keine DeckLink/UltraStudio gefunden – Eingang „Automatisch“ nimmt das Testbild.").await;
    } else {
        for d in &devices {
            sup.log("ok", format!("Gefunden: {} ({}, Nr. {})", d.name, d.direction, d.device)).await;
        }
    }
    let app = App::new(sup.clone(), ops.clone(), caps, devices);
    lz_streamer::relay::start_uploader(app.clone());
    tokio::spawn(sup.clone().run());
    app.sync_channels(true).await;
    tokio::spawn(ops.clone().monitor(sup.clone()));
    tokio::spawn(ops.clone().scheduler(sup.clone()));
    tokio::spawn(ops.clone().influx_push(sup.clone()));
    tokio::spawn(ops.uploads.clone().run(sup.clone()));
    if autostart {
        sup.start().await;
    }
    let addr = format!("{bind}:{port}");
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        // Doppelklick auf das Programmsymbol, obwohl es schon läuft: nur die Oberfläche öffnen.
        Err(e) if desktop && e.kind() == std::io::ErrorKind::AddrInUse => {
            tracing::info!("lz-streamer läuft bereits auf {addr}, öffne die Oberfläche");
            open_browser(&format!("http://{addr}/")).await;
            return Ok(());
        }
        Err(e) => return Err(e).with_context(|| format!("Port {addr} belegt?")),
    };
    let https = https || ops.settings.lock().await.https;
    tracing::info!("lz-streamer auf {}://{addr} · Konfiguration {}", if https { "https" } else { "http" }, cfg_path.display());
    if desktop {
        let url = format!("{}://{addr}/", if https { "https" } else { "http" });
        tokio::spawn(async move { open_browser(&url).await });
    }
    let shutdown = {
        let sup = sup.clone();
        async move {
            #[cfg(unix)]
            {
                let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM");
                tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
            }
            #[cfg(not(unix))]
            let _ = tokio::signal::ctrl_c().await;
            sup.stop().await;
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    };
    tokio::spawn(lz_streamer::renderer::osc_listener(osc, app.clone()));
    tokio::spawn(lz_streamer::renderer::keep_running(sup.clone(), format!("ws://127.0.0.1:{port}/renderer")));
    // Der Renderer bleibt bei HTTPS im Klartext: lokal nimmt derselbe Port beides an
    server::run(listener, app, https, shutdown).await
}
