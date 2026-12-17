//! HTTP-API und Weboberfläche (axum).

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{Mutex, RwLock};

use crate::admin::{self, Role, Settings, User};
use crate::caps::Capabilities;
use crate::channel::ChildCmd;
use crate::config::{Config, StandbyPattern};
use crate::devices::{self, CaptureDevice};
use crate::ops::{self, Ops};
use crate::supervisor::Supervisor;

pub struct App {
    pub sup: Arc<Supervisor>,
    pub ops: Arc<Ops>,
    pub caps: Capabilities,
    pub devices: RwLock<Vec<CaptureDevice>>,
    pub users: RwLock<Vec<User>>,
    pub(crate) intercom:Mutex<std::collections::VecDeque<serde_json::Value>>,
    youtube: Mutex<()>,
    sessions: Mutex<HashMap<String, (String, Role)>>,
    pub renderer: Arc<crate::renderer::RendererHub>,
    /// Plugin-Scan läuft gerade
    pub plugin_scanning: Arc<std::sync::atomic::AtomicBool>,
    /// Zertifikat für HTTPS
    pub certs: Arc<crate::tls::CertStore>,
    /// Oberfläche läuft über HTTPS (Sitzungs-Cookie nur verschlüsselt)
    pub https: std::sync::atomic::AtomicBool,
    /// weitere Kanäle (je eigener Aufpasser)
    pub channels: Arc<crate::supervisor::ChannelSet>,
}

impl App {
    pub fn new(sup: Arc<Supervisor>, ops: Arc<Ops>, caps: Capabilities, devices: Vec<CaptureDevice>) -> Arc<Self> {
        let users: Vec<User> = admin::load_json(&ops.data.users());
        let certs = crate::tls::CertStore::new(ops.data.tls());
        Arc::new(Self {
            sup,
            ops,
            caps,
            devices: RwLock::new(devices),
            users: RwLock::new(users),
            intercom:Default::default(),
            youtube: Mutex::new(()),
            sessions: Mutex::new(HashMap::new()),
            renderer: Arc::default(),
            plugin_scanning: Arc::default(),
            certs,
            https: Default::default(),
            channels: Arc::default(),
        })
    }

    /// Weitere Kanäle aus der Konfiguration anlegen bzw. angleichen
    pub async fn sync_channels(&self, first_run: bool) {
        let cfg = self.sup.config().await;
        self.channels.sync(&self.sup, &cfg.channels, first_run).await;
    }
}

type S = State<Arc<App>>;

const INDEX: &str = include_str!("../web/index.html");
const CSS: &str = include_str!("../web/app.css");
const JS: &str = concat!(include_str!("../web/presets.js"), "\n", include_str!("../web/app.js"), "\n", include_str!("../web/youtube.js"),"\n",include_str!("../web/listen.js"),"\n",include_str!("../web/language.js"));
const HLS_JS: &str = include_str!("../web/vendor/hls.min.js");
const HLS_TEST: &str = include_str!("../web/hls-test.html");
const FONT: &[u8] = include_bytes!("../web/fonts/public-sans-latin-wght-normal.woff2");
const FONT_EXT: &[u8] = include_bytes!("../web/fonts/public-sans-latin-ext-wght-normal.woff2");
const COOKIE: &str = "lzs_session";

fn asset(ct: &'static str, body: impl IntoResponse) -> Response {
    ([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

fn err(code: StatusCode, text: impl Into<String>) -> Response {
    (code, Json(json!({"ok": false, "error": text.into()}))).into_response()
}

fn ok() -> Response {
    Json(json!({"ok": true})).into_response()
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(|| async { asset("text/html; charset=utf-8", INDEX) }))
        .route("/app.css", get(|| async { asset("text/css; charset=utf-8", CSS) }))
        .route("/captions",get(||async{asset("text/html; charset=utf-8",include_str!("../web/captions.html"))}))
        .route("/vendor/qr.js",get(||async{asset("text/javascript; charset=utf-8",include_str!("../web/vendor/qr.js"))}))
        .route("/vendor/qr-LICENSE.txt",get(||async{asset("text/plain",include_str!("../web/vendor/qr-LICENSE.txt"))}))
        .route("/third-party-notices.txt",get(||async{asset("text/plain; charset=utf-8",include_str!("../THIRD_PARTY_NOTICES.txt"))}))
        .route("/api/captions/live",get(|State(app): S|async move{
            let snapshot=app.sup.snapshot().await;
            let c=snapshot.status.filter(|_|snapshot.running).map(|s|s.captions).unwrap_or_default();
            ([(header::CACHE_CONTROL,"no-store")],Json(json!({"text":c.text,"second_text":c.second_text})))
        }))
        .route("/app.js", get(|| async { asset("text/javascript; charset=utf-8", JS) }))
        .route("/favicon.svg", get(|| async { asset("image/svg+xml", include_str!("../web/brand/favicon.svg")) }))
        .route("/favicon.ico", get(|| async { asset("image/x-icon", &include_bytes!("../web/brand/favicon.ico")[..]) }))
        .route("/apple-touch-icon.png", get(|| async { asset("image/png", &include_bytes!("../web/brand/apple-touch-icon.png")[..]) }))
        .route("/fonts/public-sans.woff2", get(|| async { asset("font/woff2", FONT) }))
        .route("/fonts/public-sans-ext.woff2", get(|| async { asset("font/woff2", FONT_EXT) }))
        .route("/vendor/hls.min.js", get(|| async { asset("text/javascript; charset=utf-8", HLS_JS) }))
        .route("/renderer", get(renderer_ws))
        .route("/hls/{name}", get(hls_file))
        .route("/metrics", get(metrics))
        .route("/hls-test", get(|| async { asset("text/html; charset=utf-8", HLS_TEST) }))
        .route("/api/listen",get(listen))
        .route("/api/state", get(state))
        .route("/api/youtube",post(youtube))
        .route("/api/config", get(get_config).put(put_config))
        .route("/api/start", post(start))
        .route("/api/youtube/validate", get(|State(app): S|async move{
            let cfg=app.sup.config().await;
            let mut findings=crate::ytprofile::validate(&cfg.encoder);
            if let Some(st)=app.sup.snapshot().await.status {
                findings.extend(crate::ytprofile::upload_findings(&st.live,cfg.encoder.video.bitrate_kbps,0));
            }
            Json(json!({"findings":findings}))
        }))
        .route("/api/stop", post(stop))
        .route("/api/signal", post(signal))
        .route("/api/keyframe", post(keyframe))
        .route("/api/caption", post(caption))
        .route("/api/scte35", post(scte35))
        .route("/api/channels", get(channels_list))
        .route("/api/channels/{n}/start", post(channel_start))
        .route("/api/channels/{n}/stop", post(channel_stop))
        .route("/api/channels/{n}/preview.jpg", get(channel_preview))
        .route("/api/control", get(controls).post(control))
        .route("/api/devices/refresh", post(refresh_devices))
        .route("/api/devices/uvc", get(uvc_devices))
        .route("/api/preview.jpg", get(preview))
        .route("/api/input.jpg", get(input_preview))
        // Verwaltung
        .route("/api/presets", get(presets).post(save_preset))
        .route("/api/presets/{name}", delete(delete_preset))
        .route("/api/presets/{name}/load", post(load_preset))
        .route("/api/settings", get(get_settings).put(put_settings))
        .route("/api/alarms", get(alarms))
        .route("/api/mail/test", post(mail_test))
        .route("/api/stats", get(stats))
        .route("/api/system", get(system))
        .route("/api/diagnose.json", get(diagnose))
        .route("/api/config/export", get(config_export))
        .route("/api/report.csv", get(report))
        .route("/api/report.pdf", get(report_pdf))
        .route("/api/report.html", get(report_html))
        .route("/api/standby", get(standby_list).post(standby_upload))
        .route("/api/standby/{name}", get(standby_get).delete(standby_delete))
        .route("/api/standby/{name}/use", post(standby_use))
        .route("/api/plugins", get(plugins))
        .route("/api/plugins/scan", post(plugins_scan))
        .route("/api/graphics", get(graphics_state).post(graphics_cmd))
        .route("/api/models", get(models))
        .route("/api/models/{name}/download", post(model_download))
        .route("/api/models/{name}", delete(model_delete))
        .route("/api/recordings", get(recordings))
        .route("/api/recordings/{name}", get(recording_get).delete(recording_delete))
        .route("/api/recordings/{name}/upload", post(recording_upload))
        .route("/api/recordings/{name}/av2", post(av2_export))
        .route("/api/uploads", get(uploads_get).put(uploads_put))
        .route("/api/uploads/retry", post(uploads_retry))
        .route("/api/uploads/clear", post(uploads_clear))
        // Anmeldung
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/users", get(users).post(add_user))
        .route("/api/users/{name}", delete(delete_user))
        .merge(crate::relay::routes().layer(DefaultBodyLimit::max(256 * 1024 * 1024)))
        .route("/api/tls", get(tls_info).post(tls_install))
        .route("/api/tls/self-signed", post(tls_self_signed))
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(app.clone(), auth))
        .with_state(app)
}

// ------------------------------------------------------------ Anmeldung

fn session_token(headers: &HeaderMap) -> Option<String> {
    let c = headers.get(header::COOKIE)?.to_str().ok()?;
    c.split(';').find_map(|kv| kv.trim().strip_prefix(&format!("{COOKIE}=")).map(|v| v.to_string()))
}

async fn current_user(app: &App, headers: &HeaderMap) -> Option<(String, Role)> {
    let t = session_token(headers)?;
    app.sessions.lock().await.get(&t).cloned()
}

/// Ohne angelegte Benutzer ist die Oberfläche offen (wie bisher, nur
/// lokal erreichbar). Sobald es Benutzer gibt, braucht jeder API-Aufruf
/// eine Sitzung, und die Rolle entscheidet über Schreibzugriffe.
async fn auth(State(app): S, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    if path == "/metrics" {
        return metrics_auth(&app, req, next).await;
    }
    // /renderer ist kein /api-Pfad und nimmt nur Verbindungen von 127.0.0.1 an (siehe renderer_ws)
    if !path.starts_with("/api/") || path == "/api/login" || path == "/api/me" || crate::relay::public_path(&path) {
        return next.run(req).await;
    }
    if app.users.read().await.is_empty() {
        return next.run(req).await;
    }
    let Some((_, role)) = current_user(&app, req.headers()).await else {
        return err(StatusCode::UNAUTHORIZED, "Bitte anmelden");
    };
    if !admin::allowed(role, req.method().as_str(), &path) {
        return err(StatusCode::FORBIDDEN, "Dafür fehlt die Berechtigung");
    }
    next.run(req).await
}

/// `/metrics`: offen ohne Benutzer oder mit Freigabe, sonst Sitzung oder
/// HTTP-Basic mit einem Benutzer der Verwaltung (für Prometheus `basic_auth`).
async fn metrics_auth(app: &App, req: Request, next: Next) -> Response {
    let open = app.users.read().await.is_empty() || app.ops.settings.lock().await.metrics.public;
    if open || current_user(app, req.headers()).await.is_some() || basic_user_ok(app, req.headers()).await {
        return next.run(req).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let mut r = err(StatusCode::UNAUTHORIZED, "Bitte anmelden");
    r.headers_mut().insert(header::WWW_AUTHENTICATE, header::HeaderValue::from_static("Basic realm=\"lz-streamer\""));
    r
}

async fn basic_user_ok(app: &App, headers: &HeaderMap) -> bool {
    use base64::Engine;
    let Some(b64) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Basic ")) else {
        return false;
    };
    let Some(pair) = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok().and_then(|b| String::from_utf8(b).ok()) else {
        return false;
    };
    let Some((name, pw)) = pair.split_once(':') else { return false };
    app.users.read().await.iter().any(|u| u.name == name && admin::verify_password(pw, &u.hash))
}

async fn metrics(State(app): S) -> Response {
    let text = crate::metrics::prometheus(&app.ops.metrics(&app.sup).await);
    ([(header::CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], text).into_response()
}

#[derive(Deserialize)]
struct LoginReq {
    name: String,
    password: String,
}

async fn login(State(app): S, Json(r): Json<LoginReq>) -> Response {
    let users = app.users.read().await;
    let Some(u) = users.iter().find(|u| u.name == r.name && admin::verify_password(&r.password, &u.hash)) else {
        drop(users);
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        return err(StatusCode::UNAUTHORIZED, "Name oder Passwort falsch");
    };
    let token = admin::new_token();
    app.sessions.lock().await.insert(token.clone(), (u.name.clone(), u.role));
    let secure = if app.https.load(std::sync::atomic::Ordering::Relaxed) { "; Secure" } else { "" };
    let cookie = format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=604800{secure}");
    ([(header::SET_COOKIE, cookie)], Json(json!({"ok": true, "name": u.name, "role": u.role}))).into_response()
}

async fn logout(State(app): S, headers: HeaderMap) -> Response {
    if let Some(t) = session_token(&headers) {
        app.sessions.lock().await.remove(&t);
    }
    ([(header::SET_COOKIE, format!("{COOKIE}=; Path=/; Max-Age=0"))], Json(json!({"ok": true}))).into_response()
}

async fn me(State(app): S, headers: HeaderMap) -> Response {
    let open = app.users.read().await.is_empty();
    match current_user(&app, &headers).await {
        Some((name, role)) => Json(json!({"open": open, "name": name, "role": role})).into_response(),
        None if open => Json(json!({"open": true, "name": null, "role": "admin"})).into_response(),
        None => Json(json!({"open": false, "name": null, "role": null})).into_response(),
    }
}

async fn users(State(app): S) -> Response {
    let list: Vec<_> = app.users.read().await.iter().map(|u| json!({"name": u.name, "role": u.role})).collect();
    Json(list).into_response()
}

#[derive(Deserialize)]
struct NewUser {
    name: String,
    password: String,
    role: Role,
}

async fn add_user(State(app): S, Json(r): Json<NewUser>) -> Response {
    let Some(name) = admin::safe_name(&r.name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    if let Err(e) = admin::check_new_password(&r.password) {
        return err(StatusCode::BAD_REQUEST, e.to_string());
    }
    let mut users = app.users.write().await;
    // Der erste Benutzer ist immer Administrator, sonst sperrt man sich aus.
    let role = if users.is_empty() { Role::Admin } else { r.role };
    let Ok(hash) = admin::hash_password(&r.password) else { return err(StatusCode::INTERNAL_SERVER_ERROR, "Hash") };
    users.retain(|u| u.name != name);
    users.push(User { name: name.clone(), role, hash });
    if let Err(e) = admin::save_json(&app.ops.data.users(), &*users) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    drop(users);
    app.sup.log("info", format!("Benutzer {name} angelegt ({role:?})")).await;
    ok()
}

async fn delete_user(State(app): S, Path(name): Path<String>) -> Response {
    let mut users = app.users.write().await;
    let admins_left = users.iter().filter(|u| u.name != name && u.role == Role::Admin).count();
    if admins_left == 0 && users.iter().any(|u| u.name != name) {
        return err(StatusCode::BAD_REQUEST, "Der letzte Administrator bleibt");
    }
    users.retain(|u| u.name != name);
    let _ = admin::save_json(&app.ops.data.users(), &*users);
    app.sessions.lock().await.retain(|_, (n, _)| *n != name);
    ok()
}

// ------------------------------------------------------------ HTTPS

async fn tls_info(State(app): S) -> impl IntoResponse {
    let https = app.https.load(std::sync::atomic::Ordering::Relaxed);
    let wanted = app.ops.settings.lock().await.https;
    Json(json!({"active": https, "enabled": wanted, "cert": app.certs.info()}))
}

#[derive(Deserialize)]
struct TlsUpload {
    cert: String,
    key: String,
}

/// Eigenes Zertifikat (PEM) übernehmen – gilt sofort für neue Verbindungen
async fn tls_install(State(app): S, Json(r): Json<TlsUpload>) -> Response {
    let certs = app.certs.clone();
    match tokio::task::spawn_blocking(move || certs.install(r.cert.as_bytes(), r.key.as_bytes())).await {
        Ok(Ok(())) => {
            app.sup.log("info", "Eigenes HTTPS-Zertifikat übernommen").await;
            Json(json!({"ok": true, "cert": app.certs.info()})).into_response()
        }
        Ok(Err(e)) => err(StatusCode::BAD_REQUEST, e.to_string()),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Zurück zum selbst signierten Zertifikat (neu erzeugt)
async fn tls_self_signed(State(app): S) -> Response {
    let certs = app.certs.clone();
    match tokio::task::spawn_blocking(move || certs.create_self_signed(crate::tls::own_names())).await {
        Ok(Ok(())) => Json(json!({"ok": true, "cert": app.certs.info()})).into_response(),
        Ok(Err(e)) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

// ------------------------------------------------------------ Grafik-Renderer

async fn renderer_ws(
    State(app): S,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    ws: axum::extract::WebSocketUpgrade,
) -> Response {
    if !addr.ip().is_loopback() {
        return err(StatusCode::FORBIDDEN, "Renderer nur lokal");
    }
    let (sup, hub) = (app.sup.clone(), app.renderer.clone());
    ws.on_upgrade(move |s| crate::renderer::serve(s, sup, hub))
}

// ------------------------------------------------------------ Kanal

async fn state(State(app): S, headers: HeaderMap) -> impl IntoResponse {
    let mut cfg = app.sup.config().await;
    let hints = cfg.hints();
    crate::relay::mask_config(&mut cfg);
    let snap = app.sup.snapshot().await;
    let devices = app.devices.read().await.clone();
    let alarms = app.ops.alarms.lock().await.clone();
    let open = app.users.read().await.is_empty();
    let me = current_user(&app, &headers).await;
    Json(json!({
        "config": cfg,
        "hints": hints,
        "rsp": crate::relay::send_status(),
        "caps": app.caps,
        "missing": app.caps.missing(),
        "devices": devices,
        "detected_input": devices::resolve_input(&cfg.encoder.input, &devices).label(),
        "runtime": snap,
        "alarms": alarms,
        "system": *app.ops.system.lock().await,
        "loudness_target": app.ops.settings.lock().await.alarms.loudness_target,
        "renderer": app.renderer.state.lock().await.clone(),
        "controls": control_list(&app).await,
        "user": {"open": open, "name": me.as_ref().map(|m| m.0.clone()), "role": me.map(|m| m.1).unwrap_or(Role::Admin)},
        "https": app.https.load(std::sync::atomic::Ordering::Relaxed),
        "uploads": app.ops.uploads.status().await,
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn youtube(State(app): S, axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>, headers:HeaderMap, Json(req):Json<serde_json::Value>) -> Response {
    let host=headers.get(header::HOST).and_then(|h|h.to_str().ok()).unwrap_or("");
    let origin=headers.get(header::ORIGIN).and_then(|h|h.to_str().ok()).unwrap_or("");
    if !peer.ip().is_loopback() || !matches!(host.split(':').next(),Some("localhost"|"127.0.0.1")) ||
       (origin!=format!("http://{host}") && origin!=format!("https://{host}")) {
        return err(StatusCode::FORBIDDEN,"YouTube-Konto nur lokal am Senderechner verwalten.");
    }
    let Ok(_lock)=app.youtube.try_lock() else {return err(StatusCode::CONFLICT,"YouTube-Anfrage läuft noch.")};
    let dir=app.ops.data.root.clone();
    let changes=matches!(req["action"].as_str(),Some("bind"|"use"));
    if changes && app.sup.snapshot().await.running {return err(StatusCode::CONFLICT,"Vor dem Wechsel den Stream stoppen.");}
    let before=app.sup.config().await;
    let mut cfg=before.clone();
    let result=tokio::task::spawn_blocking(move ||crate::youtube::execute(&dir,&req,&mut cfg).map(|v|(v,cfg))).await;
    match result {
        Ok(Ok((v,cfg)))=>{
            if changes {
                if app.sup.config().await!=before || app.sup.snapshot().await.running {
                    return err(StatusCode::CONFLICT,"Konfiguration geändert. Stream-Zuordnung prüfen.");
                }
                if let Err(e)=app.sup.set_config(cfg).await{return err(StatusCode::CONFLICT,e.to_string());}
            }
            Json(v).into_response()
        }
        Ok(Err(e))=>err(StatusCode::BAD_REQUEST,e.to_string()),
        Err(_)=>err(StatusCode::INTERNAL_SERVER_ERROR,"YouTube-Anfrage fehlgeschlagen")
    }
}

async fn listen(State(app):S,headers:HeaderMap,ws:axum::extract::WebSocketUpgrade)->Response{
    use axum::extract::ws::Message;
    let host=headers.get(header::HOST).and_then(|h|h.to_str().ok()).unwrap_or("");
    let origin=headers.get(header::ORIGIN).and_then(|h|h.to_str().ok()).unwrap_or("");
    if (origin!=format!("http://{host}") && origin!=format!("https://{host}")) || !app.sup.config().await.encoder.audio.listen {
        return err(StatusCode::FORBIDDEN,"Abhören nicht freigegeben");
    }
    ws.on_upgrade(move|mut socket|async move{
        let mut feed=app.sup.listen.subscribe();
        let mut heartbeat=tokio::time::interval(std::time::Duration::from_secs(1));
        loop {
            tokio::select!{
                _=heartbeat.tick()=>{
                    if !app.users.read().await.is_empty() && current_user(&app,&headers).await.is_none(){break;}
                    if !app.sup.config().await.encoder.audio.listen || !app.sup.command(&ChildCmd::Listen).await{break;}
                }
                next=feed.recv()=>match next {
                    Ok(p)=>if socket.send(Message::Binary(p)).await.is_err(){break;},
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_))=>continue,
                    Err(_)=>break
                },
                msg=socket.recv()=>if matches!(msg,None|Some(Err(_))|Some(Ok(Message::Close(_)))){break;}
            }
        }
    })
}

async fn get_config(State(app): S) -> impl IntoResponse {
    let mut cfg = app.sup.config().await;
    crate::relay::mask_config(&mut cfg);
    Json(cfg)
}

async fn put_config(State(app): S, Json(mut cfg): Json<Config>) -> Response {
    crate::relay::keep_secrets(&mut cfg, &app.sup.config().await);
    let current=app.sup.config().await;
    for (i,c) in current.channels.iter().enumerate() {
        if cfg.channels.get(i)!=Some(c) && c.role==crate::config::Role::Encoder && (c.encoder.rtmp.youtube() || c.encoder.hls.youtube()) {
            if let Some(ch)=app.channels.get(i).await {
                if ch.snapshot().await.running {return err(StatusCode::CONFLICT,"YouTube-Kanal vor Änderungen stoppen.");}
            }
        }
    }
    if app.sup.snapshot().await.running && current.role == crate::config::Role::Encoder {
        if let Some(what) = crate::ytprofile::locked_change(&current.encoder, &cfg.encoder) {
            return err(StatusCode::CONFLICT, format!("{what} lässt sich während des YouTube-Livestreams nicht ändern. Zuerst stoppen."));
        }
    }
    let r = &cfg.encoder.rtmp;
    if r.url.contains(crate::relay::MASK) || r.portrait_url.contains(crate::relay::MASK) {
        return err(StatusCode::BAD_REQUEST, "Bitte den Stream-Key erneut eingeben.");
    }
    if r.enabled && r.portrait && r.skip_srt && r.url == r.portrait_url {
        return err(StatusCode::BAD_REQUEST, "Für Hochformat einen anderen Stream-Key verwenden.");
    }
    match app.sup.set_config(cfg).await {
        Ok(()) => {
            app.sync_channels(false).await;
            ok()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// weitere Kanäle mit Zustand (`n` in den Pfaden zählt ab 0 in `channels`)
async fn channels_list(State(app): S) -> impl IntoResponse {
    Json(json!({"channels": app.channels.overview().await}))
}

async fn channel_start(State(app): S, Path(n): Path<usize>) -> Response {
    match app.channels.get(n).await {
        Some(s) => {
            s.start().await;
            ok()
        }
        None => err(StatusCode::NOT_FOUND, "kein solcher Kanal"),
    }
}

async fn channel_stop(State(app): S, Path(n): Path<usize>) -> Response {
    match app.channels.get(n).await {
        Some(s) => {
            s.stop().await;
            ok()
        }
        None => err(StatusCode::NOT_FOUND, "kein solcher Kanal"),
    }
}

async fn channel_preview(State(app): S, Path(n): Path<usize>) -> Response {
    let Some(s) = app.channels.get(n).await else { return err(StatusCode::NOT_FOUND, "kein solcher Kanal") };
    match tokio::fs::read(&s.preview_path).await {
        Ok(b) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], b).into_response(),
        Err(_) => StatusCode::NO_CONTENT.into_response(),
    }
}

fn valid_stream_target(value: &str) -> bool {
    let Ok(uri) = value.trim().parse::<hyper::Uri>() else { return false };
    if !matches!(uri.scheme_str(), Some("rtmp" | "rtmps")) || uri.host().is_none() { return false; }
    uri.path().trim_matches('/').contains('/')
}

async fn start(State(app): S) -> Response {
    let cfg = app.sup.config().await;
    if cfg.role == crate::config::Role::Encoder {
        let e = &cfg.encoder;
        let r = &e.rtmp;
        if e.video.codec == crate::config::Codec::Av1 {
            let uhd = e.video.width >= 3840 && e.video.height >= 2160;
            if app.caps.av1.is_empty() || uhd && app.caps.av1_uhd.is_empty() {
                return err(StatusCode::BAD_REQUEST, "Kein geeigneter AV1-Encoder. Für UHD werden zwei Kachelspalten benötigt.");
            }
        }
        if let Some(reason) = crate::ytprofile::blocking(e) {
            return err(StatusCode::BAD_REQUEST, reason);
        }
        if let Some(reason) = crate::pipeline::output_error(e) {
            return err(StatusCode::BAD_REQUEST, reason);
        }
        if r.enabled && !r.local_test {
            if !app.caps.rtmp {
                return err(StatusCode::BAD_REQUEST, "RTMP benötigt flvmux und rtmp2sink.");
            }
            if !valid_stream_target(&r.url) || (r.portrait && !valid_stream_target(&r.portrait_url)) {
                return err(StatusCode::BAD_REQUEST, "Stream-Key fehlt oder Ziel ist ungültig. Adresse und Key im Schnellstart eingeben.");
            }
        }
        if !r.skip_srt && e.srt.host.trim().to_ascii_lowercase().starts_with("rtmp") {
            return err(StatusCode::BAD_REQUEST, "RTMP-Adresse im SRT-Feld. Bitte im Schnellstart das passende Ziel wählen.");
        }
    }
    app.sup.start().await;
    ok()
}

async fn stop(State(app): S) -> Response {
    app.sup.stop().await;
    ok()
}

#[derive(Deserialize)]
struct SignalReq {
    lost: bool,
}

async fn signal(State(app): S, Json(r): Json<SignalReq>) -> impl IntoResponse {
    Json(json!({"ok": app.sup.command(&ChildCmd::Signal { lost: r.lost }).await}))
}

async fn keyframe(State(app): S) -> impl IntoResponse {
    Json(json!({"ok": app.sup.command(&ChildCmd::Keyframe).await}))
}

#[derive(Deserialize)]
struct CaptionReq {
    text: String,
    /// zweite Sprache (CC3)
    #[serde(default)]
    second: bool,
}

async fn caption(State(app): S, Json(r): Json<CaptionReq>) -> impl IntoResponse {
    let cmd = if r.second { ChildCmd::Caption2 { text: r.text } } else { ChildCmd::Caption { text: r.text } };
    Json(json!({"ok": app.sup.command(&cmd).await}))
}

/// SCTE-35-Cue: `{"kind":"out","duration_s":30,"preroll_ms":4000}` bzw. `{"kind":"in"}`
async fn scte35(State(app): S, Json(cue): Json<crate::scte35::Cue>) -> impl IntoResponse {
    Json(json!({"ok": app.sup.command(&ChildCmd::Scte35 { cue }).await}))
}

#[derive(Deserialize)]
struct ControlReq {
    path: String,
    value: serde_json::Value,
}

/// alle schaltbaren Eigenschaften mit Wert
async fn control_list(app: &App) -> Vec<crate::control::Control> {
    let cfg = app.sup.config().await;
    let mut l = crate::control::list(&cfg);
    let playing = app.renderer.state.lock().await.gfx.playing;
    l.push(crate::control::Control { path: "graphics.layer2.visible".into(), value: json!(playing), kind: "bool", options: None });
    l
}

async fn controls(State(app): S) -> impl IntoResponse {
    Json(control_list(&app).await)
}

/// Eigenschaft umstellen: speichern ohne Neustart, laufender Kanal stellt live um.
pub async fn set_control(app: &App, path: &str, value: &serde_json::Value) -> Result<(), String> {
    if path == "graphics.layer2.visible" {
        let on = value.as_bool().ok_or("bool erwartet")?;
        let c = crate::renderer::GfxCommand { action: if on { "play" } else { "stop" }.into(), ..Default::default() };
        return crate::renderer::gfx_command(&app.renderer, &c).await;
    }
    let before = app.sup.config().await;
    let mut cfg = before.clone();
    crate::control::apply(&mut cfg, path, value)?;
    if crate::control::needs_restart(&before, path) {
        // Element fehlt in der laufenden Pipeline: mit Neustart übernehmen
        return app.sup.set_config(cfg).await.map_err(|e| e.to_string());
    }
    app.sup.set_config_live(cfg.clone()).await.map_err(|e| e.to_string())?;
    app.sup.command(&ChildCmd::Control { path: path.to_string(), cfg: Box::new(cfg) }).await;
    Ok(())
}

async fn control(State(app): S, Json(r): Json<ControlReq>) -> Response {
    match set_control(&app, &r.path, &r.value).await {
        Ok(()) => Json(json!({"ok": true, "controls": control_list(&app).await})).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

/// USB-Videogeräte (nur auf Abruf, der Geräte-Monitor ist teuer)
async fn uvc_devices() -> impl IntoResponse {
    let list = tokio::task::spawn_blocking(devices::uvc_devices).await.unwrap_or_default();
    Json(list.into_iter().map(|(index, name)| json!({"index": index, "name": name})).collect::<Vec<_>>())
}

async fn refresh_devices(State(app): S) -> impl IntoResponse {
    let list = tokio::task::spawn_blocking(devices::decklink_devices).await.unwrap_or_default();
    *app.devices.write().await = list.clone();
    Json(list)
}

async fn input_preview(State(app): S) -> Response {
    let devices = app.devices.read().await.clone();
    match app.sup.input_preview(&devices).await {
        Some(b) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], b).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

async fn preview(State(app): S) -> Response {
    match tokio::fs::read(&app.sup.preview_path).await {
        Ok(b) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], b).into_response(),
        Err(_) => StatusCode::NO_CONTENT.into_response(),
    }
}

// ------------------------------------------------------------ Profile

async fn presets(State(app): S) -> impl IntoResponse {
    Json(ops::list_presets(&app.ops.data))
}

#[derive(Deserialize)]
struct NameReq {
    name: String,
}

async fn save_preset(State(app): S, Json(r): Json<NameReq>) -> Response {
    let Some(name) = admin::safe_name(&r.name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let cfg = app.sup.config().await;
    match crate::vault::save(&app.ops.data.presets().join(format!("{name}.json")), &cfg) {
        Ok(()) => ok(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn load_preset(State(app): S, Path(name): Path<String>) -> Response {
    let Some(p) = ops::load_preset(&app.ops.data, &name) else { return err(StatusCode::NOT_FOUND, "Profil nicht gefunden") };
    let cfg = admin::apply_preset(&app.sup.config().await, &p);
    match app.sup.set_config(cfg).await {
        Ok(()) => {
            app.sup.log("info", format!("Profil „{name}“ geladen")).await;
            ok()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn delete_preset(State(app): S, Path(name): Path<String>) -> Response {
    let Some(n) = admin::safe_name(&name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let _ = std::fs::remove_file(app.ops.data.presets().join(format!("{n}.json")));
    ok()
}

// ------------------------------------------------------------ Zeitplan, Alarme, Statistik

async fn get_settings(State(app): S) -> impl IntoResponse {
    Json(app.ops.settings.lock().await.redacted())
}

async fn put_settings(State(app): S, Json(mut s): Json<Settings>) -> Response {
    s.keep_secrets(&*app.ops.settings.lock().await);
    match app.ops.save_settings(s).await {
        Ok(()) => ok(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn alarms(State(app): S) -> impl IntoResponse {
    Json(app.ops.alarms.lock().await.clone())
}

/// Testmail mit den gespeicherten Mail-Einstellungen
async fn mail_test(State(app): S) -> Response {
    let m = app.ops.settings.lock().await.mail.clone();
    let host = app.ops.hostname().await;
    let subject = format!("[lz-streamer {host}] Testmail");
    let body = format!("Testmail von lz-streamer auf {host}.\nAlarme kommen an diese Adresse.\n");
    match crate::mail::send(&m, &subject, &body).await {
        Ok(()) => {
            app.sup.log("info", format!("Testmail an {} verschickt", m.to.trim())).await;
            ok()
        }
        Err(e) => err(StatusCode::BAD_GATEWAY, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
struct StatsQ {
    minutes: Option<u64>,
}

async fn stats(State(app): S, Query(q): Query<StatsQ>) -> impl IntoResponse {
    let n = (q.minutes.unwrap_or(60).clamp(1, 24 * 60) * 12) as usize;
    let all = app.ops.stats.lock().await;
    let skip = all.len().saturating_sub(n);
    Json(all.iter().skip(skip).cloned().collect::<Vec<_>>())
}

/// Passwörter und Stream-Schlüssel unkenntlich machen (Diagnose geht an Dritte)
fn mask_secrets(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                let secret = ["passphrase", "streamid", "password", "stream_key", "key", "token", "portrait_url", "upload_header", "upload_url", "url", "secret"].iter().any(|s| k == s) || (k == "url" && x.as_str().is_some_and(|u| u.trim_start().to_ascii_lowercase().starts_with("rtmp")));
                if secret && x.as_str().is_some_and(|s| !s.is_empty()) {
                    *x = json!("•••");
                } else {
                    mask_secrets(x);
                }
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(mask_secrets),
        _ => {}
    }
}

/// Diagnose-Paket: alles für eine Fehlersuche in einer Datei, Geheimnisse geschwärzt
async fn diagnose(State(app): S) -> Response {
    let snap = app.sup.snapshot().await;
    let mut cfg = serde_json::to_value(app.sup.config().await).unwrap_or_default();
    mask_secrets(&mut cfg);
    let stats: Vec<_> = app.ops.stats.lock().await.iter().rev().take(720).cloned().collect();
    let body = json!({
        "erstellt": chrono::Local::now().to_rfc3339(),
        "version": env!("CARGO_PKG_VERSION"),
        "gstreamer": gstreamer::version_string().to_string(),
        "system": app.ops.system.lock().await.clone(),
        "faehigkeiten": app.caps,
        "konfiguration": cfg,
        "einstellungen": app.ops.settings.lock().await.redacted(),
        "alarme": app.ops.alarms.lock().await.clone(),
        "laufzeit": snap,
        "statistik_letzte_stunde": stats,
        "plugins": std::fs::read(app.ops.data.plugin_scan()).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()),
    });
    let name = format!("lz-streamer-diagnose-{}.json", chrono::Local::now().format("%Y-%m-%d_%H-%M"));
    (
        [(header::CONTENT_TYPE, "application/json".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))],
        serde_json::to_vec_pretty(&body).unwrap_or_default(),
    )
        .into_response()
}

/// Export ohne Zugangsdaten.
/// Einspielen geht über `PUT /api/config`.
async fn config_export(State(app): S) -> Response {
    let mut export=serde_json::to_value(app.sup.config().await).unwrap();
    mask_secrets(&mut export);
    fn clear(v:&mut serde_json::Value) {
        match v {
            serde_json::Value::Object(o)=>o.values_mut().for_each(clear),
            serde_json::Value::Array(a)=>a.iter_mut().for_each(clear),
            serde_json::Value::String(s) if s==crate::relay::MASK=>s.clear(),
            _=>{}
        }
    }
    clear(&mut export);
    let name = format!("lz-streamer-kanal-{}.json", chrono::Local::now().format("%Y-%m-%d"));
    (
        [(header::CONTENT_TYPE, "application/json".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))],
        serde_json::to_vec_pretty(&export).unwrap_or_default(),
    )
        .into_response()
}

async fn system(State(app): S) -> impl IntoResponse {
    Json(app.ops.system.lock().await.clone())
}

async fn report(State(app): S) -> Response {
    let stats: Vec<_> = app.ops.stats.lock().await.iter().cloned().collect();
    let events = app.sup.snapshot().await.events;
    let name = format!("lz-streamer-bericht-{}.csv", chrono::Local::now().format("%Y-%m-%d_%H-%M"));
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        ],
        ops::report_csv(&stats, &events),
    )
        .into_response()
}

// ------------------------------------------------------------ Standbilder

async fn standby_list(State(app): S) -> impl IntoResponse {
    Json(admin::list_files(&app.ops.data.standby(), &[".png", ".jpg", ".jpeg"]))
}

#[derive(Deserialize)]
struct UploadQ {
    name: String,
}

async fn standby_upload(State(app): S, Query(q): Query<UploadQ>, body: Bytes) -> Response {
    let Some(kind) = admin::image_kind(&body) else { return err(StatusCode::BAD_REQUEST, "Nur PNG oder JPEG") };
    let Some(base) = admin::safe_name(&q.name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let stem = base.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or(base);
    let name = format!("{stem}.{kind}");
    match std::fs::write(app.ops.data.standby().join(&name), &body) {
        Ok(()) => Json(json!({"ok": true, "name": name})).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn send_file(path: std::path::PathBuf, ct: &'static str, download: bool) -> Response {
    let Ok(f) = tokio::fs::File::open(&path).await else { return err(StatusCode::NOT_FOUND, "Datei nicht gefunden") };
    let len = f.metadata().await.map(|m| m.len()).unwrap_or(0);
    let mut r = Response::new(Body::from_stream(tokio_util::io::ReaderStream::new(f)));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, ct.parse().unwrap());
    h.insert(header::CONTENT_LENGTH, len.into());
    if download {
        let n = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if let Ok(v) = format!("attachment; filename=\"{n}\"").parse() {
            h.insert(header::CONTENT_DISPOSITION, v);
        }
    }
    r
}

async fn standby_get(State(app): S, Path(name): Path<String>) -> Response {
    let Some(n) = admin::safe_name(&name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let ct = if n.ends_with(".png") { "image/png" } else { "image/jpeg" };
    send_file(app.ops.data.standby().join(n), ct, false).await
}

async fn standby_delete(State(app): S, Path(name): Path<String>) -> Response {
    let Some(n) = admin::safe_name(&name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let _ = std::fs::remove_file(app.ops.data.standby().join(n));
    ok()
}

async fn standby_use(State(app): S, Path(name): Path<String>) -> Response {
    let Some(n) = admin::safe_name(&name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let path = app.ops.data.standby().join(&n);
    if !path.is_file() {
        return err(StatusCode::NOT_FOUND, "Bild nicht gefunden");
    }
    let mut cfg = app.sup.config().await;
    cfg.encoder.standby.pattern = StandbyPattern::Image;
    cfg.encoder.standby.image_path = path.to_string_lossy().to_string();
    match app.sup.set_config(cfg).await {
        Ok(()) => ok(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

// ------------------------------------------------------------ HLS

fn hls_dir(app: &App, cfg: &Config) -> std::path::PathBuf {
    let d = cfg.encoder.hls.dir.trim();
    if d.is_empty() { app.sup.hls_dir() } else { std::path::PathBuf::from(d) }
}

async fn hls_file(State(app): S, Path(name): Path<String>) -> Response {
    let Some(n) = admin::safe_name(&name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let cfg = app.sup.config().await;
    let path = hls_dir(&app, &cfg).join(&n);
    let ct = if n.ends_with(".m3u8") {
        "application/vnd.apple.mpegurl"
    } else if n.ends_with(".m4s") {
        "video/iso.segment"
    } else if n.ends_with(".mp4") {
        "video/mp4"
    } else if n.ends_with(".ts") {
        "video/mp2t"
    } else if n.ends_with(".mpd") {
        "application/dash+xml"
    } else if n.ends_with(".vtt") {
        "text/vtt; charset=utf-8"
    } else {
        return err(StatusCode::NOT_FOUND, "nicht gefunden");
    };
    match tokio::fs::read(&path).await {
        // Playlists ändern sich laufend: nicht zwischenspeichern; Player auf anderen Seiten erlauben
        Ok(b) => (
            [
                (header::CONTENT_TYPE, ct),
                (header::CACHE_CONTROL, if n.ends_with(".m3u8") || n.ends_with(".mpd") { "no-store" } else { "max-age=60" }),
                (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            ],
            b,
        )
            .into_response(),
        Err(_) => err(StatusCode::NOT_FOUND, "nicht gefunden"),
    }
}

// ------------------------------------------------------------ Aufnahmen

fn record_dir(app: &App, cfg: &Config) -> std::path::PathBuf {
    let d = cfg.encoder.record.dir.trim();
    if d.is_empty() { app.ops.data.recordings() } else { std::path::PathBuf::from(d) }
}

async fn recordings(State(app): S) -> impl IntoResponse {
    let cfg = app.sup.config().await;
    let dir = record_dir(&app, &cfg);
    let list: Vec<serde_json::Value> = admin::list_files(&dir, &[".ts", ".mp4"])
        .into_iter()
        .map(|f| {
            let subs = admin::subtitle_files(&dir, &f.name);
            let mut v = serde_json::to_value(&f).unwrap_or_default();
            v["subtitles"] = json!(subs);
            v
        })
        .collect();
    Json(list)
}

async fn av2_export(State(app): S, Path(name): Path<String>) -> Response {
    static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let Some(n) = admin::safe_name(&name).filter(|n| n.ends_with(".mp4") || n.ends_with(".ts")) else {
        return err(StatusCode::BAD_REQUEST, "Nur TS oder MP4 aus den Aufnahmen");
    };
    let file = record_dir(&app, &app.sup.config().await).join(n);
    if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return err(StatusCode::NOT_FOUND, "Aufnahme nicht gefunden");
    }
    if app.sup.snapshot().await.running {
        return err(StatusCode::CONFLICT, "AV2-Proben sind nur bei gestopptem Hauptkanal möglich.");
    }
    let Ok(slot) = SLOT.try_acquire() else { return err(StatusCode::CONFLICT, "AV2-Export läuft bereits."); };
    let result = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        crate::av2::export(&file, 320, 8)
    }).await;
    match result {
        Ok(Ok(bytes)) => ([(header::CONTENT_TYPE, "application/octet-stream"),
            (header::CONTENT_DISPOSITION, "attachment; filename=av2-probe.ivf"),
            (header::CACHE_CONTROL, "no-store")], bytes).into_response(),
        _ => err(StatusCode::UNPROCESSABLE_ENTITY, "AV2-Probe fehlgeschlagen. Abgeschlossene Aufnahme ab einer Sekunde und AVM-Installation prüfen."),
    }
}

async fn recording_get(State(app): S, Path(name): Path<String>) -> Response {
    let Some(n) = admin::safe_name(&name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let cfg = app.sup.config().await;
    let ct = if n.ends_with(".mp4") {
        "video/mp4"
    } else if n.ends_with(".vtt") {
        "text/vtt; charset=utf-8"
    } else if n.ends_with(".srt") {
        "application/x-subrip; charset=utf-8"
    } else {
        "video/mp2t"
    };
    send_file(record_dir(&app, &cfg).join(n), ct, true).await
}

async fn recording_delete(State(app): S, Path(name): Path<String>) -> Response {
    let Some(n) = admin::safe_name(&name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let cfg = app.sup.config().await;
    match admin::remove_recording(&record_dir(&app, &cfg), &n) {
        Ok(()) => {
            app.sup.log("info", format!("Aufnahme {n} gelöscht")).await;
            ok()
        }
        Err(e) => err(StatusCode::NOT_FOUND, e.to_string()),
    }
}

/// Aufnahme (samt Untertiteln) von Hand für alle eingeschalteten Ziele einreihen
async fn recording_upload(State(app): S, Path(name): Path<String>) -> Response {
    let Some(n) = admin::safe_name(&name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let cfg = app.sup.config().await;
    let path = record_dir(&app, &cfg).join(&n);
    if !path.is_file() {
        return err(StatusCode::NOT_FOUND, "Aufnahme nicht gefunden");
    }
    let jobs = app.ops.uploads.enqueue(&path, std::time::Duration::ZERO).await;
    if jobs == 0 {
        return err(StatusCode::BAD_REQUEST, "Kein Upload-Ziel eingeschaltet");
    }
    Json(json!({"ok": true, "jobs": jobs})).into_response()
}

// ------------------------------------------------------------ Upload-Ziele

/// Einstellungen ohne Geheimnisse (`has_secret` zeigt, ob eines gesetzt ist)
async fn uploads_get(State(app): S) -> impl IntoResponse {
    Json(app.ops.uploads.settings.lock().await.redacted())
}

/// Speichern; leeres Geheimnis = bisheriges behalten, `clear_secret: true` löscht es
async fn uploads_put(State(app): S, Json(v): Json<serde_json::Value>) -> Response {
    let clear: Vec<bool> = v["targets"].as_array().map(|a| a.iter().map(|t| t["clear_secret"].as_bool().unwrap_or(false)).collect()).unwrap_or_default();
    let mut s: crate::upload::UploadSettings = match serde_json::from_value(v) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::BAD_REQUEST, e.to_string()),
    };
    let old = app.ops.uploads.settings.lock().await.clone();
    s.merge_secrets(&old, &clear);
    match app.ops.uploads.save_settings(s).await {
        Ok(()) => ok(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn uploads_retry(State(app): S) -> Response {
    app.ops.uploads.retry_now().await;
    ok()
}

async fn uploads_clear(State(app): S) -> Response {
    app.ops.uploads.clear_queue().await;
    ok()
}

// ------------------------------------------------------------ Whisper-Modelle

async fn graphics_state(State(app): S) -> impl IntoResponse {
    Json(app.renderer.state.lock().await.clone())
}

async fn graphics_cmd(State(app): S, Json(c): Json<crate::renderer::GfxCommand>) -> axum::response::Response {
    match crate::renderer::gfx_command(&app.renderer, &c).await {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(e) => (axum::http::StatusCode::BAD_REQUEST, Json(json!({"error": e}))).into_response(),
    }
}

/// Scan im Hintergrund starten (jedes Plugin in einem eigenen Prüfprozess)
fn start_plugin_scan(app: &Arc<App>, force: bool) {
    use std::sync::atomic::Ordering;
    if app.plugin_scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    let (flag, file, sup) = (app.plugin_scanning.clone(), app.ops.data.plugin_scan(), app.sup.clone());
    tokio::spawn(async move {
        let r = tokio::task::spawn_blocking(move || crate::plugin::scan_cached(&file, force)).await;
        flag.store(false, Ordering::SeqCst);
        if let Ok(r) = r {
            let blocked = r.blocked.iter().map(|b| format!("{} ({})", b.name, b.reason)).collect::<Vec<_>>();
            let text = if blocked.is_empty() {
                format!("Plugin-Suche fertig: {} gefunden", r.plugins.len())
            } else {
                format!("Plugin-Suche fertig: {} gefunden, gesperrt: {}", r.plugins.len(), blocked.join(", "))
            };
            sup.log(if blocked.is_empty() { "info" } else { "warn" }, text).await;
        }
    });
}

async fn plugins(State(app): S) -> impl IntoResponse {
    let file = app.ops.data.plugin_scan();
    let cache: Option<crate::plugin::ScanResult> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if cache.is_none() {
        start_plugin_scan(&app, false);
    }
    let r = cache.unwrap_or_default();
    Json(json!({
        "plugins": r.plugins,
        "blocked": r.blocked,
        "scanning": app.plugin_scanning.load(std::sync::atomic::Ordering::SeqCst),
    }))
}

async fn plugins_scan(State(app): S) -> impl IntoResponse {
    start_plugin_scan(&app, true);
    Json(json!({"scanning": true}))
}

async fn models(State(app): S) -> impl IntoResponse {
    let dir = app.sup.models_dir();
    let list: Vec<_> = crate::asr::MODELS
        .iter()
        .map(|(name, _, size)| {
            let f = dir.join(format!("ggml-{name}.bin"));
            let part = dir.join(format!("ggml-{name}.bin.part"));
            json!({
                "name": name,
                "bytes": *size,
                "present": f.is_file(),
                "downloading": part.is_file(),
                "loaded_bytes": std::fs::metadata(&part).map(|m| m.len()).ok(),
                "url": crate::asr::model_url(name),
            })
        })
        .collect();
    Json(list)
}

/// Modell von whisper.cpp (Hugging Face) laden – nur auf Klick in der Oberfläche.
async fn model_download(State(app): S, Path(name): Path<String>) -> Response {
    if !crate::asr::MODELS.iter().any(|(n, _, _)| *n == name) {
        return err(StatusCode::NOT_FOUND, "Unbekanntes Modell");
    }
    let dir = app.sup.models_dir();
    let _ = std::fs::create_dir_all(&dir);
    let part = dir.join(format!("ggml-{name}.bin.part"));
    let done = dir.join(format!("ggml-{name}.bin"));
    if part.is_file() {
        return err(StatusCode::CONFLICT, "Lädt schon");
    }
    let url = crate::asr::model_url(&name);
    let sup = app.sup.clone();
    tokio::spawn(async move {
        sup.log("info", format!("Lade Modell {name} …")).await;
        let st = tokio::process::Command::new("curl").args(["-L", "-f", "-s", "-o"]).arg(&part).arg(&url).status().await;
        match st {
            Ok(s) if s.success() && std::fs::rename(&part, &done).is_ok() => sup.log("ok", format!("Modell {name} geladen")).await,
            _ => {
                let _ = std::fs::remove_file(&part);
                sup.log("error", format!("Modell {name} nicht ladbar")).await
            }
        }
    });
    ok()
}

async fn model_delete(State(app): S, Path(name): Path<String>) -> Response {
    let Some(n) = admin::safe_name(&name) else { return err(StatusCode::BAD_REQUEST, "Ungültiger Name") };
    let _ = std::fs::remove_file(app.sup.models_dir().join(format!("ggml-{n}.bin")));
    ok()
}

// ------------------------------------------------------------ PDF-Bericht

#[derive(Deserialize)]
struct RangeQ {
    from: Option<String>,
    to: Option<String>,
}

/// Zeitpunkt als ms seit 1970 oder „JJJJ-MM-TTTHH:MM“ (Ortszeit).
fn parse_time(s: &str) -> Option<u64> {
    if let Ok(n) = s.parse::<u64>() {
        return Some(n);
    }
    let dt = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok()?;
    dt.and_local_timezone(chrono::Local).single().map(|d| d.timestamp_millis() as u64)
}

async fn report_data(app: &App, q: &RangeQ) -> (String, String) {
    let all: Vec<_> = app.ops.stats.lock().await.iter().cloned().collect();
    let to = q.to.as_deref().and_then(parse_time).unwrap_or_else(|| all.last().map(|p| p.at_ms).unwrap_or(0));
    let from = q.from.as_deref().and_then(parse_time).unwrap_or_else(|| all.first().map(|p| p.at_ms).unwrap_or(0));
    let pts: Vec<_> = all.into_iter().filter(|p| p.at_ms >= from && p.at_ms <= to).collect();
    let events = app.sup.snapshot().await.events;
    let host = app.ops.system.lock().await.hostname.clone();
    let name = format!("lz-streamer-bericht-{}", chrono::Local::now().format("%Y-%m-%d_%H-%M"));
    (crate::report::html(&pts, &events, from, to, &host), name)
}

async fn report_html(State(app): S, Query(q): Query<RangeQ>) -> Response {
    let (html, _) = report_data(&app, &q).await;
    asset("text/html; charset=utf-8", html)
}

async fn report_pdf(State(app): S, Query(q): Query<RangeQ>) -> Response {
    let (html, name) = report_data(&app, &q).await;
    match crate::report::to_pdf(&html, &std::env::temp_dir()).await {
        Ok(pdf) => (
            [
                (header::CONTENT_TYPE, "application/pdf".to_string()),
                (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}.pdf\"")),
            ],
            pdf,
        )
            .into_response(),
        // ohne Chrome: druckfertiges HTML (im Browser „Als PDF sichern“)
        Err(_) => asset("text/html; charset=utf-8", html),
    }
}

/// Oberfläche ausliefern, mit HTTPS über rustls (Zertifikat aus `app.certs`)
/// oder im Klartext. Die Gegenstelle bleibt in beiden Fällen sichtbar.
pub async fn run(listener: tokio::net::TcpListener, app: Arc<App>, https: bool, shutdown: impl std::future::Future<Output = ()> + Send + 'static) -> anyhow::Result<()> {
    use axum::serve::ListenerExt;
    let svc = router(app.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    if !https {
        axum::serve(listener, svc).with_graceful_shutdown(shutdown).await?;
        return Ok(());
    }
    let certs = app.certs.clone();
    tokio::task::spawn_blocking(move || certs.load_or_create()).await??;
    app.https.store(true, std::sync::atomic::Ordering::Relaxed);
    let tls = crate::tls::TlsListener::new(listener, app.certs.server_config()?)?;
    // tap_io: so liefert axum die echte Gegenstelle als ConnectInfo<SocketAddr>
    axum::serve(tls.tap_io(|_| {}), svc).with_graceful_shutdown(shutdown).await?;
    Ok(())
}
