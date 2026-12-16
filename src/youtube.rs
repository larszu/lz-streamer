//! Optional local YouTube control. Tokens and ingest credentials never go to JS.
use crate::config::url_escape as esc;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::{
    io::{BufRead, Write},
    path::Path,
    time::{Duration, Instant},
};

#[derive(Default, Serialize, Deserialize)]
struct Tokens {
    access: String,
    refresh: String,
    expires: i64,
}
fn random() -> String {
    URL_SAFE_NO_PAD.encode(crate::admin::new_token())
}
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()))
}
fn credentials() -> Result<(String, String)> {
    let path = std::env::var_os("LZS_YOUTUBE_CLIENT")
        .context("Desktop-OAuth fehlt. LZS_YOUTUBE_CLIENT auf die Google-Client-JSON setzen oder den Stream-Key manuell eingeben.")?;
    let v: V = serde_json::from_slice(&std::fs::read(path).context("Google-Clientdatei fehlt")?)
        .map_err(|_| anyhow::anyhow!("Ungültige Google-Clientdatei"))?;
    Ok((
        v["installed"]["client_id"].as_str().context("Desktop-Client fehlt")?.into(),
        v["installed"]["client_secret"].as_str().unwrap_or("").into(),
    ))
}
/// Basisadresse für Google; nur für Tests auf eine lokale Gegenstelle umlenkbar
/// (`LZS_YOUTUBE_TEST_BASE=http://127.0.0.1:PORT`), sonst immer die echten Dienste.
fn base(real: &str, kind: &str) -> String {
    match std::env::var("LZS_YOUTUBE_TEST_BASE") {
        Ok(b) if b.starts_with("http://127.0.0.1:") => format!("{}/{kind}", b.trim_end_matches('/')),
        _ => real.into(),
    }
}
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into()
}
fn decode(r: Result<hyper::Response<ureq::Body>, ureq::Error>) -> Result<V> {
    let mut r = r.map_err(|_| anyhow::anyhow!("Google nicht erreichbar"))?;
    let body = r.body_mut().read_to_string().unwrap_or_default();
    let v: V = serde_json::from_str(&body).unwrap_or_default();
    if !r.status().is_success() {
        let msg = match v.pointer("/error/errors/0/reason").and_then(V::as_str).unwrap_or_default() {
            "quotaExceeded" | "rateLimitExceeded" | "dailyLimitExceeded" => "API-Kontingent erschöpft. Später erneut versuchen.",
            "liveStreamingNotEnabled" | "livePermissionBlocked" => "Live auf diesem Kanal nicht freigeschaltet. YouTube Studio öffnen.",
            "invalidTransition" | "errorExecutingTransition" | "inactiveStream" => "Statuswechsel nicht möglich. Eingang und Eventstatus prüfen.",
            "liveChatEnded" | "liveChatDisabled" => "Chat beendet oder deaktiviert.",
            _ if r.status().as_u16() == 401 || v["error"] == "invalid_grant" => "Anmeldung abgelaufen. Konto neu verbinden.",
            _ => "YouTube hat die Anfrage abgelehnt. Berechtigungen und Eingaben prüfen.",
        };
        bail!("{msg} (HTTP {})", r.status().as_u16())
    }
    Ok(v)
}
fn exchange(file: &Path, form: &str, old: &str) -> Result<Tokens> {
    let (id, secret) = credentials()?;
    let v = decode(
        agent()
            .post(&base("https://oauth2.googleapis.com/token","token"))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .send(format!("client_id={}&client_secret={}&{form}", esc(&id), esc(&secret))),
    )?;
    let t = Tokens {
        access: v["access_token"].as_str().context("Anmeldung fehlgeschlagen")?.into(),
        refresh: v["refresh_token"].as_str().unwrap_or(old).into(),
        expires: chrono::Utc::now().timestamp() + v["expires_in"].as_i64().unwrap_or(3600),
    };
    ensure!(!t.refresh.is_empty(), "Offlinezugriff fehlt");
    crate::vault::save(file, &t)?;
    Ok(t)
}
fn login(file: &Path) -> Result<V> {
    let (id, _) = credentials()?;
    let server = std::net::TcpListener::bind("127.0.0.1:0").context("Lokaler OAuth-Port nicht verfügbar")?;
    server.set_nonblocking(true)?;
    let redirect = format!("http://{}/", server.local_addr()?);
    let state = random();
    let verifier = random();
    let auth = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fyoutube&access_type=offline&prompt=consent%20select_account&state={state}&code_challenge_method=S256&code_challenge={}",
        esc(&id),
        esc(&redirect),
        challenge(&verifier)
    );
    #[cfg(target_os = "macos")]
    let open = "open";
    #[cfg(windows)]
    let open = "explorer.exe";
    #[cfg(not(any(windows, target_os = "macos")))]
    let open = "xdg-open";
    std::process::Command::new(open)
        .arg(auth)
        .spawn()
        .context("Browser konnte nicht geöffnet werden")?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(180) {
        let Ok((mut socket, _)) = server.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        socket.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut line = String::new();
        use std::io::Read;
        if std::io::BufReader::new((&socket).take(8192)).read_line(&mut line).is_err() {
            continue;
        }
        let Some(query) = line.strip_prefix("GET /?").and_then(|l| l.split_once(' ')).map(|p| p.0) else {
            continue;
        };
        let Ok(q) = axum::extract::Query::<std::collections::HashMap<String, String>>::try_from_uri(
            &format!("/?{query}")
                .parse::<hyper::Uri>()
                .map_err(|_| anyhow::anyhow!("OAuth-Antwort ungültig"))?,
        ) else {
            continue;
        };
        if q.get("state") != Some(&state) {
            continue;
        }
        let _ = socket
            .write_all(b"HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nReturn to LZ Streamer.");
        drop(socket);
        let code = q.get("code").context("Anmeldung abgebrochen")?;
        exchange(
            file,
            &format!(
                "code={}&redirect_uri={}&code_verifier={verifier}&grant_type=authorization_code",
                esc(code),
                esc(&redirect)
            ),
            "",
        )?;
        return Ok(json!({"ok":true}));
    }
    bail!("Anmeldefrist abgelaufen")
}
struct Api(String);
impl Api {
    fn call(&self, method: &str, path: &str, data: V) -> Result<V> {
        let url = format!("{}/{path}", base("https://www.googleapis.com/youtube/v3", "api"));
        let auth = format!("Bearer {}", self.0);
        let a = agent();
        decode(match method {
            "POST" if data.is_null() => a.post(url).header("Authorization", auth).send_empty(),
            "POST" => a
                .post(url)
                .header("Authorization", auth)
                .header("Content-Type", "application/json")
                .send(data.to_string()),
            "PUT" => a
                .put(url)
                .header("Authorization", auth)
                .header("Content-Type", "application/json")
                .send(data.to_string()),
            "DELETE" => a.delete(url).header("Authorization", auth).call(),
            _ => a.get(url).header("Authorization", auth).call(),
        })
    }
    fn get(&self, path: &str) -> Result<V> {
        self.call("GET", path, V::Null)
    }
}
fn id(s: &str) -> Result<&str> {
    ensure!(
        !s.is_empty() && s.len() < 160 && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)),
        "Event oder Stream auswählen"
    );
    Ok(s)
}
fn event_data(r: &V) -> Result<V> {
    let title = r["title"].as_str().unwrap_or("").trim();
    let privacy = r["privacy"].as_str().unwrap_or("");
    ensure!(
        !title.is_empty() && title.chars().count() <= 100 && matches!(privacy, "unlisted" | "private" | "public"),
        "Titel und Sichtbarkeit prüfen"
    );
    let at = chrono::DateTime::parse_from_rfc3339(r["at"].as_str().unwrap_or("")).context("Startzeit fehlt")?;
    Ok(
        json!({"snippet":{"title":title,"description":r["description"].as_str().unwrap_or(""),"scheduledStartTime":at.to_rfc3339()},"status":{"privacyStatus":privacy,"selfDeclaredMadeForKids":r["kids"].as_bool().context("Zielgruppe wählen")?}}),
    )
}
fn redact(mut v: V) -> V {
    if let Some(items) = v["items"].as_array_mut() {
        for item in items {
            if let Some(cdn) = item["cdn"].as_object_mut() {
                cdn.remove("ingestionInfo");
            }
        }
    }
    v
}
pub fn execute(dir: &Path, r: &V, cfg: &mut crate::config::Config) -> Result<V> {
    let file = dir.join("youtube.lzs");
    let action = r["action"].as_str().unwrap_or("");
    if action == "login" {
        return login(&file);
    }
    let mut t: Tokens = crate::vault::load(&file)?;
    if action == "session" {
        return Ok(json!({"connected":!t.refresh.is_empty(),"available":credentials().is_ok()}));
    }
    ensure!(!t.refresh.is_empty(), "Zuerst Konto verbinden");
    if action == "unlink" {
        ensure!(r["confirmed"] == true, "Bestätigung fehlt");
        let result = decode(
            agent()
                .post(&base("https://oauth2.googleapis.com/revoke","revoke"))
                .header("Content-Type", "application/x-www-form-urlencoded")
                .send(format!("token={}", esc(&t.refresh))),
        );
        std::fs::remove_file(file)?;
        result.context("Lokal abgemeldet. Google-Zugriff im Konto prüfen.")?;
        return Ok(json!({"ok":true}));
    }
    if t.expires <= chrono::Utc::now().timestamp() + 90 {
        t = exchange(&file, &format!("grant_type=refresh_token&refresh_token={}", esc(&t.refresh)), &t.refresh)?;
    }
    let api = Api(t.access);
    let event = r["event"].as_str().unwrap_or("");
    let stream = r["stream"].as_str().unwrap_or("");
    let event_id = || id(event);
    let stream_id = || id(stream);
    let result = match action {
        "channel" => api.get("channels?part=snippet&mine=true")?,
        "events" => api.get("liveBroadcasts?part=id,snippet,status,contentDetails&mine=true&broadcastType=all&maxResults=50")?,
        "streams" => redact(api.get("liveStreams?part=id,snippet,status,cdn&mine=true&maxResults=50")?),
        "create" | "update" => {
            let mut data = event_data(r)?;
            if action == "update" {
                ensure!(r["confirmed"] == true, "Bestätigung fehlt");
                data["id"] = json!(event_id()?);
            }
            api.call(
                if action == "create" { "POST" } else { "PUT" },
                "liveBroadcasts?part=snippet,status",
                data,
            )?
        }
        "newStream" => {
            let title = r["title"].as_str().unwrap_or("").trim();
            ensure!(!title.is_empty(), "Titel fehlt");
            let v=api.call("POST","liveStreams?part=snippet,cdn,contentDetails",json!({"snippet":{"title":title},"cdn":{"ingestionType":"rtmp","resolution":"variable","frameRate":"variable"},"contentDetails":{"isReusable":true}}))?;
            json!({"id":v["id"]})
        }
        "use" | "bind" => {
            let s = stream_id()?;
            let data = api.get(&format!("liveStreams?part=cdn&id={s}"))?;
            let cdn = &data["items"][0]["cdn"];
            let info = &cdn["ingestionInfo"];
            let resolution = cdn["resolution"].as_str().unwrap_or("variable");
            let fps = cdn["frameRate"].as_str().unwrap_or("variable");
            let suggested = match fps {
                "60fps" => 60,
                "30fps" => 30,
                _ => 0,
            };
            ensure!(
                resolution == "variable" || matches!(resolution, "720p" | "1080p" | "1440p" | "2160p"),
                "Key mit automatischer Auflösung auswählen"
            );
            let target = info["rtmpsIngestionAddress"].as_str().context("RTMPS-Ziel fehlt")?;
            let key = info["streamName"].as_str().context("Stream-Key fehlt")?;
            ensure!(
                target == "rtmps://a.rtmps.youtube.com/live2" || target == "rtmps://a.rtmps.youtube.com:443/live2",
                "Unbekanntes Ingest-Ziel"
            );
            id(key)?;
            if action == "bind" {
                ensure!(r["confirmed"] == true, "Bestätigung fehlt");
                api.call("POST", &format!("liveBroadcasts/bind?part=id&id={}&streamId={s}", event_id()?), V::Null)?;
            }
            let rt = &mut cfg.encoder.rtmp;
            rt.backup_address = info["rtmpsBackupIngestionAddress"].as_str().unwrap_or("").into();
            rt.backup = false;
            if suggested > 0 && resolution != "variable" {
                let v = &mut cfg.encoder.video;
                v.height = resolution.trim_end_matches('p').parse()?;
                v.width = v.height * 16 / 9;
                v.ntsc = false;
                v.fps = suggested;
                rt.skip_srt = true;
            }
            rt.url = format!("{target}/{key}");
            rt.local_test = false;
            rt.enabled = true;
            json!({"ok":true,"resolution":cdn["resolution"],"fps":cdn["frameRate"]})
        }
        "delete" => {
            ensure!(r["confirmed"] == true, "Bestätigung fehlt");
            api.call("DELETE", &format!("liveBroadcasts?id={}", event_id()?), V::Null)?
        }
        "transition" => {
            ensure!(r["confirmed"] == true, "Bestätigung fehlt");
            let state = r["state"].as_str().unwrap_or("");
            ensure!(matches!(state, "testing" | "live" | "complete"), "Ungültiger Status");
            api.call(
                "POST",
                &format!("liveBroadcasts/transition?part=status&broadcastStatus={state}&id={}", event_id()?),
                V::Null,
            )?
        }
        "health" => {
            let e = event_id()?;
            let data = api.get(&format!("liveBroadcasts?part=status,contentDetails,snippet,statistics&id={e}"))?;
            let item = data["items"].get(0).context("Event nicht gefunden")?;
            let mut result = json!({"status":item["status"]["lifeCycleStatus"],"chat":item["snippet"]["liveChatId"],"viewers":item["statistics"]["concurrentViewers"]});
            if let Some(s) = item["contentDetails"]["boundStreamId"].as_str() {
                let data = api.get(&format!("liveStreams?part=status,cdn&id={}", id(s)?))?;
                result["stream"] = data["items"][0]["status"].clone();
                let cdn = &data["items"][0]["cdn"];
                let height = format!("{}p", cfg.encoder.video.height);
                let fps = if cfg.encoder.video.fps > 30 { "60fps" } else { "30fps" };
                result["format_ok"] = json!(
                    (cdn["resolution"] == "variable" || cdn["resolution"] == height) && (cdn["frameRate"] == "variable" || cdn["frameRate"] == fps)
                );
                result["matching"] = json!(
                    data["items"][0]["cdn"]["ingestionInfo"]["streamName"]
                        .as_str()
                        .is_some_and(|k| !k.is_empty() && cfg.encoder.rtmp.url.ends_with(&format!("/{k}")))
                );
            }
            let video = api.get(&format!("videos?part=statistics,liveStreamingDetails&id={e}"))?;
            result["likes"] = video["items"][0]["statistics"]["likeCount"].clone();
            result["viewers"] = video["items"][0]["liveStreamingDetails"]["concurrentViewers"].clone();
            result
        }
        "chat" => {
            let chat = r["chat"].as_str().context("Kein Chat verfügbar")?;
            ensure!(chat.len() < 512, "Chat-ID ungültig");
            let page = r["page"].as_str().unwrap_or("");
            api.get(&format!(
                "liveChat/messages?part=snippet,authorDetails&liveChatId={}&pageToken={}",
                esc(chat),
                esc(page)
            ))?
        }
        _ => bail!("Unbekannte Aktion"),
    };
    Ok(result)
}
#[test]
fn oauth_and_redaction() {
    assert_eq!(
        challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    assert!(id("x&part=cdn").is_err());
    assert!(
        !redact(json!({"items":[{"cdn":{"ingestionInfo":{"streamName":"fake-key"}}}]}))
            .to_string()
            .contains("fake-key")
    );
    assert!(event_data(&json!({"title":"Test","privacy":"public"})).is_err());
}
