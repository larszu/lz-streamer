//! YouTube-Steuerung gegen eine lokale Gegenstelle mit aufgezeichneten Antworten (#101-#105, #109, #110).
//! Kein Konto nötig; das Verhalten gegen das echte Google-Konto bleibt Abnahme.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use lz_streamer::config::Config;
use serde_json::{Value, json};

type Log = Arc<Mutex<Vec<(String, String, String)>>>;

fn serve(route: fn(&str, &str) -> (u16, String)) -> (String, Log) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let log: Log = Default::default();
    let lg = log.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { continue };
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let (head, mut body);
            loop {
                let n = s.read(&mut tmp).unwrap_or(0);
                buf.extend_from_slice(&tmp[..n]);
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    head = String::from_utf8_lossy(&buf[..i]).into_owned();
                    body = buf[i + 4..].to_vec();
                    let len = head
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
                        .unwrap_or(0);
                    while body.len() < len {
                        let n = s.read(&mut tmp).unwrap_or(0);
                        if n == 0 { break; }
                        body.extend_from_slice(&tmp[..n]);
                    }
                    break;
                }
                if n == 0 { return; }
            }
            let mut first = head.lines().next().unwrap().split(' ');
            let (m, p) = (first.next().unwrap().to_string(), first.next().unwrap().to_string());
            let body = String::from_utf8_lossy(&body).into_owned();
            lg.lock().unwrap().push((m.clone(), p.clone(), body));
            let (code, out) = route(&m, &p);
            let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len());
        }
    });
    (base, log)
}

fn route(m: &str, p: &str) -> (u16, String) {
    let r = |v: Value| (200, v.to_string());
    match (m, p.split('?').next().unwrap()) {
        ("POST", "/token") => r(json!({"access_token":"acc-1","expires_in":3600})),
        ("POST", "/revoke") => r(json!({})),
        ("GET", "/api/channels") => r(json!({"items":[{"id":"UC1","snippet":{"title":"Testkanal"}}]})),
        ("GET", "/api/liveBroadcasts") if p.contains("id=ev1") => r(json!({"items":[{"id":"ev1","status":{"lifeCycleStatus":"live"},
            "snippet":{"liveChatId":"chat1"},"contentDetails":{"boundStreamId":"st1"},"statistics":{"concurrentViewers":"7"}}]})),
        ("GET", "/api/liveBroadcasts") => r(json!({"items":[{"id":"ev1"}]})),
        ("GET", "/api/liveStreams") if p.contains("part=status,cdn") => r(json!({"items":[{"status":{"streamStatus":"active","healthStatus":{"status":"good","configurationIssues":[]}},
            "cdn":{"resolution":"1080p","frameRate":"60fps","ingestionInfo":{"streamName":"abcd-efgh-1234"}}}]})),
        ("GET", "/api/liveStreams") if p.contains("part=cdn") => r(json!({"items":[{"cdn":{"resolution":"1080p","frameRate":"60fps","ingestionInfo":{
            "rtmpsIngestionAddress":"rtmps://a.rtmps.youtube.com:443/live2","rtmpsBackupIngestionAddress":"rtmps://b.rtmps.youtube.com:443/live2?backup=1","streamName":"abcd-efgh-1234"}}}]})),
        ("GET", "/api/liveStreams") => r(json!({"items":[{"id":"st1","cdn":{"ingestionInfo":{"streamName":"geheim-key"}}}]})),
        ("POST", "/api/liveStreams") => r(json!({"id":"st2"})),
        ("POST", "/api/liveBroadcasts") => r(json!({"id":"ev2"})),
        ("POST", "/api/liveBroadcasts/bind") | ("POST", "/api/liveBroadcasts/transition") => r(json!({"id":"ev1"})),
        ("DELETE", "/api/liveBroadcasts") => r(json!({})),
        ("GET", "/api/videos") => r(json!({"items":[{"statistics":{"likeCount":"3"},"liveStreamingDetails":{"concurrentViewers":"12"}}]})),
        ("GET", "/api/liveChat/messages") => r(json!({"pollingIntervalMillis":5000,"nextPageToken":"n2","items":[{"snippet":{"displayMessage":"Hallo"}}]})),
        _ => (404, "{}".into()),
    }
}

fn run(dir: &std::path::Path, cfg: &mut Config, v: Value) -> anyhow::Result<Value> {
    lz_streamer::youtube::execute(dir, &v, cfg)
}

#[test]
fn live_api_against_recorded_answers() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let (base, log) = serve(route);
    // Umgebungsvariablen gelten prozessweit, daher sperren sich die Tests gegenseitig.
    unsafe { std::env::set_var("LZS_YOUTUBE_TEST_BASE", &base) };
    let dir = std::env::temp_dir().join(format!("lzs-yt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let client = dir.join("client.json");
    std::fs::write(&client, json!({"installed":{"client_id":"cid","client_secret":"sec"}}).to_string()).unwrap();
    unsafe { std::env::set_var("LZS_YOUTUBE_CLIENT", &client) };
    // abgelaufenes Token, damit der erste Aufruf erneuert
    lz_streamer::vault::save(&dir.join("youtube.lzs"), &json!({"access":"alt","refresh":"ref-1","expires":0})).unwrap();
    let mut cfg = Config::default();

    let s = run(&dir, &mut cfg, json!({"action":"session"})).unwrap();
    assert_eq!(s["connected"], true);
    let ch = run(&dir, &mut cfg, json!({"action":"channel"})).unwrap();
    assert_eq!(ch["items"][0]["snippet"]["title"], "Testkanal");
    assert!(log.lock().unwrap().iter().any(|(m, p, b)| m == "POST" && p == "/token" && b.contains("grant_type=refresh_token") && b.contains("refresh_token=ref-1")), "Token nicht erneuert");

    // Stream-Keys erscheinen nie in der Antwort
    let streams = run(&dir, &mut cfg, json!({"action":"streams"})).unwrap();
    assert!(!streams.to_string().contains("geheim-key"));

    // anlegen
    let ev = json!({"action":"create","title":"Gottesdienst","privacy":"unlisted","at":"2026-12-20T10:00:00+01:00","kids":false});
    assert_eq!(run(&dir, &mut cfg, ev).unwrap()["id"], "ev2");
    assert!(log.lock().unwrap().iter().any(|(m, p, b)| m == "POST" && p.starts_with("/api/liveBroadcasts?") && b.contains("unlisted") && b.contains("Gottesdienst")));
    assert!(run(&dir, &mut cfg, json!({"action":"create","title":"x","privacy":"public","at":"nope","kids":false})).is_err());
    assert_eq!(run(&dir, &mut cfg, json!({"action":"newStream","title":"Key"})).unwrap()["id"], "st2");

    // Bindung ohne Bestätigung abgelehnt, mit Bestätigung übernimmt Ziel, Backup und Format
    assert!(run(&dir, &mut cfg, json!({"action":"bind","event":"ev1","stream":"st1"})).is_err());
    run(&dir, &mut cfg, json!({"action":"bind","event":"ev1","stream":"st1","confirmed":true})).unwrap();
    assert_eq!(cfg.encoder.rtmp.url, "rtmps://a.rtmps.youtube.com:443/live2/abcd-efgh-1234");
    assert_eq!(cfg.encoder.rtmp.backup_address, "rtmps://b.rtmps.youtube.com:443/live2?backup=1");
    assert!(cfg.encoder.rtmp.enabled && cfg.encoder.video.height == 1080 && cfg.encoder.video.fps == 60);

    // Statuswechsel nur bestätigt und nur mit gültigem Zustand
    assert!(run(&dir, &mut cfg, json!({"action":"transition","event":"ev1","state":"live"})).is_err());
    assert!(run(&dir, &mut cfg, json!({"action":"transition","event":"ev1","state":"boom","confirmed":true})).is_err());
    run(&dir, &mut cfg, json!({"action":"transition","event":"ev1","state":"live","confirmed":true})).unwrap();
    assert!(log.lock().unwrap().iter().any(|(_, p, _)| p.contains("broadcastStatus=live&id=ev1")));
    assert!(run(&dir, &mut cfg, json!({"action":"delete","event":"ev1"})).is_err());

    // Health: Status, Zuschauer, Formatabgleich, Key-Abgleich
    let h = run(&dir, &mut cfg, json!({"action":"health","event":"ev1"})).unwrap();
    assert_eq!(h["status"], "live");
    assert_eq!(h["stream"]["healthStatus"]["status"], "good");
    assert_eq!(h["format_ok"], true);
    assert_eq!(h["matching"], true);
    assert_eq!(h["viewers"], "12");
    cfg.encoder.video.height = 720;
    assert_eq!(run(&dir, &mut cfg, json!({"action":"health","event":"ev1"})).unwrap()["format_ok"], false);

    // Chat lesen mit Seitenmarke
    let c = run(&dir, &mut cfg, json!({"action":"chat","chat":"chat1","page":"n1"})).unwrap();
    assert_eq!(c["nextPageToken"], "n2");
    assert!(log.lock().unwrap().iter().any(|(_, p, _)| p.contains("liveChatId=chat1&pageToken=n1")));

    // ungültige Kennungen werden nicht an Google geschickt
    assert!(run(&dir, &mut cfg, json!({"action":"health","event":"a&b=c"})).is_err());

    // Abmelden widerruft und löscht lokal
    assert!(run(&dir, &mut cfg, json!({"action":"unlink"})).is_err());
    run(&dir, &mut cfg, json!({"action":"unlink","confirmed":true})).unwrap();
    assert!(log.lock().unwrap().iter().any(|(_, p, b)| p == "/revoke" && b.contains("token=ref-1")));
    assert!(!dir.join("youtube.lzs").exists());
    assert!(run(&dir, &mut cfg, json!({"action":"channel"})).is_err());
}

fn quota(_m: &str, p: &str) -> (u16, String) {
    if p == "/token" {
        return (200, json!({"access_token":"a","expires_in":3600}).to_string());
    }
    (403, json!({"error":{"errors":[{"reason":"quotaExceeded"}]}}).to_string())
}

#[test]
fn quota_error_is_understandable() {
    let (base, _) = serve(quota);
    let dir = std::env::temp_dir().join(format!("lzs-yt-q-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let client = dir.join("client.json");
    std::fs::write(&client, json!({"installed":{"client_id":"cid"}}).to_string()).unwrap();
    lz_streamer::vault::save(&dir.join("youtube.lzs"), &json!({"access":"x","refresh":"r","expires":i64::MAX / 2})).unwrap();
    // eigener Prozesszustand: Umgebung nur lesend aus dem ersten Test teilen ist unsicher, daher lokal setzen
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        std::env::set_var("LZS_YOUTUBE_TEST_BASE", &base);
        std::env::set_var("LZS_YOUTUBE_CLIENT", &client);
    }
    let e = run(&dir, &mut Config::default(), json!({"action":"channel"})).unwrap_err().to_string();
    assert!(e.contains("Kontingent") && e.contains("403"), "{e}");
}
static ENV: Mutex<()> = Mutex::new(());
