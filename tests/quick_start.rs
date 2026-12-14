//! Exercise the real router, supervisor and child binary without binding any port.
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use lz_streamer::{
    admin::DataDir,
    caps::Capabilities,
    config::Config,
    ops::Ops,
    server::{App, router},
    supervisor::Supervisor,
};
use std::time::Duration;
use tower::ServiceExt;

#[tokio::test]
async fn start_rejects_missing_key_and_runs_local_encoder() {
    gstreamer::init().unwrap();
    // Only test in this integration binary, before spawning the supervisor.
    unsafe { std::env::set_var("LZS_CHANNEL_EXE", env!("CARGO_BIN_EXE_lz-streamer")) };
    let root = std::env::temp_dir().join(format!("lz-quick-{}", std::process::id()));
    let data = DataDir::new(root.clone());
    let sup = Supervisor::new(
        Config::default(),
        root.join("config.json"),
        root.join("run"),
        data.recordings(),
    );
    let router = router(App::new(
        sup.clone(),
        Ops::new(data),
        Capabilities::probe(),
        vec![],
    ));
    let task = tokio::spawn(sup.clone().run());
    let post = |url: &str| {
        router
            .clone()
            .oneshot(Request::post(url).body(Body::empty()).unwrap())
    };
    let put = |cfg: &Config| {
        router.clone().oneshot(
            Request::put("/api/config")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(cfg).unwrap()))
                .unwrap(),
        )
    };
    let mut cfg = Config::default();
    cfg.encoder.input.kind = lz_streamer::config::InputKind::Test;
    cfg.encoder.rtmp.enabled = true;
    cfg.encoder.rtmp.url = "rtmp://a.rtmp.youtube.com/live2".into();
    cfg.encoder.srt.host = cfg.encoder.rtmp.url.clone();
    assert!(put(&cfg).await.unwrap().status().is_success());
    assert_eq!(
        post("/api/start").await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    assert!(!sup.snapshot().await.running);
    // A masked GET followed by repeated saves must keep the original destination.
    cfg.encoder.rtmp.url.push_str("/demo-only-test-key");
    let original = cfg.encoder.rtmp.url.clone();
    assert!(put(&cfg).await.unwrap().status().is_success());
    lz_streamer::relay::mask_config(&mut cfg);
    assert!(!cfg.encoder.rtmp.url.contains("demo-only"));
    for _ in 0..2 {
        assert!(put(&cfg).await.unwrap().status().is_success());
        assert_eq!(sup.config().await.encoder.rtmp.url, original);
    }
    cfg.encoder.rtmp.skip_srt = true;
    cfg.encoder.rtmp.local_test = true;
    cfg.encoder.audio.listen=true;
    cfg.encoder.video.fps = 30;
    cfg.encoder.video.bitrate_kbps = 14000;
    cfg.encoder.video.gop_ms = 2000;
    cfg.encoder.audio.tracks[0].bitrate_kbps = 128;
    assert!(put(&cfg).await.unwrap().status().is_success());
    for _ in 0..30 {
        let res = router
            .clone()
            .oneshot(Request::get("/api/input.jpg").body(Body::empty()).unwrap())
            .await
            .unwrap();
        if res.status() == StatusCode::OK {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(post("/api/start").await.unwrap().status().is_success());
    for _ in 0..80 {
        let s = sup.snapshot().await;
        if s.status
            .as_ref()
            .is_some_and(|s| s.rtmp.as_deref() == Some("Test läuft") && s.frames >= 45)
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    let mut monitor=sup.listen.subscribe();
    assert!(sup.command(&lz_streamer::channel::ChildCmd::Listen).await);
    let pcm=tokio::time::timeout(Duration::from_secs(5),monitor.recv()).await.unwrap().unwrap();
    let channels=u16::from_le_bytes([pcm[0],pcm[1]]) as usize;
    assert_eq!(channels,cfg.encoder.audio.input_channels as usize);
    assert_eq!(pcm.len(),2+channels*3200);
    assert!(pcm[2..].iter().any(|b|*b!=0));
    let snapshot = sup.snapshot().await;
    eprintln!(
        "status {:?}, events {:?}",
        snapshot
            .status
            .as_ref()
            .map(|s| (&s.rtmp, s.frames, s.bytes, s.audio_tracks.len())),
        snapshot.events
    );
    assert!(post("/api/stop").await.unwrap().status().is_success());
    for _ in 0..50 {
        if sup.snapshot().await.pid.is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(sup.snapshot().await.pid.is_none());
    task.abort();
    let _ = std::fs::remove_dir_all(root);
    let status = snapshot.status.expect("child did not start");
    assert_eq!(status.rtmp.as_deref(), Some("Test läuft"));
    assert!(status.frames >= 45 && status.bytes > 0 && !status.audio_tracks.is_empty());
    let live=&status.live[0];
    assert!(live.internal_ms.is_some() && live.encoder_ms.is_some(),"{live:?}");
    assert!(live.kbps.is_none());
    assert_eq!(snapshot.restarts, 0);
}
