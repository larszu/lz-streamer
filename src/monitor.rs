//! Video-only confidence monitor while the encoder is stopped. No outputs,
//! fallback image, microphone, recording or encoder are started here.
use crate::{
    config::EncoderConfig,
    pipeline::{self, ResolvedInput},
};
use gst::prelude::*;
use gstreamer as gst;
use std::time::{Duration, Instant};

pub struct Monitor {
    pipeline: gst::Pipeline,
    sink: gstreamer_app::AppSink,
    source: String,
    frame: Option<(Instant, Vec<u8>)>,
    pub requested: Instant,
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

impl Monitor {
    pub fn source(config: &EncoderConfig, input: &ResolvedInput) -> String {
        let mut cfg = config.clone();
        cfg.video.width = 640;
        cfg.video.height = 360;
        cfg.video.fps = 10;
        cfg.video.scale_quality = crate::config::ScaleQuality::Fast;
        pipeline::primary_video(&cfg, input)
    }
    pub fn open(source: String) -> Option<Self> {
        let desc = format!(
            "{source} ! videorate drop-only=true max-rate=4 ! videoconvert ! video/x-raw,format=I420 ! jpegenc quality=78 ! appsink name=monitor sync=false max-buffers=1 drop=true"
        );
        let pipeline = gst::parse::launch(&desc)
            .ok()?
            .downcast::<gst::Pipeline>()
            .ok()?;
        let sink = pipeline.by_name("monitor")?.downcast().ok()?;
        let monitor = Self {
            pipeline,
            sink,
            source,
            frame: None,
            requested: Instant::now(),
        };
        monitor.pipeline.set_state(gst::State::Playing).ok()?;
        Some(monitor)
    }
    pub fn matches(&self, source: &str) -> bool {
        self.source == source
            && self.pipeline.bus().is_some_and(|bus| {
                bus.timed_pop_filtered(
                    gst::ClockTime::ZERO,
                    &[gst::MessageType::Error, gst::MessageType::Eos],
                )
                .is_none()
            })
    }
    pub fn jpeg(&mut self) -> Option<Vec<u8>> {
        self.requested = Instant::now();
        if let Some(sample) = self.sink.try_pull_sample(gst::ClockTime::ZERO) {
            let data = sample.buffer()?.map_readable().ok()?;
            self.frame = Some((Instant::now(), data.as_slice().to_vec()));
        }
        self.frame
            .as_ref()
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(1))
            .map(|(_, data)| data.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_preview_is_video_only() {
        gst::init().unwrap();
        let mut cfg = EncoderConfig::default();
        cfg.rtmp.enabled = true;
        cfg.rtmp.url = "rtmps://example.org/live/secret".into();
        let source = Monitor::source(&cfg, &ResolvedInput::Test);
        let mut monitor = Monitor::open(source.clone()).unwrap();
        assert!(monitor.matches(&source));
        for n in [
            "srtout", "venc", "rtmpout", "rtmp_v", "mux", "asw", "vsw", "rec",
        ] {
            assert!(monitor.pipeline.by_name(n).is_none());
        }
        for _ in 0..60 {
            if let Some(jpeg) = monitor.jpeg() {
                assert!(jpeg.starts_with(&[255, 216]) && jpeg.ends_with(&[255, 217]));
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("no preview frame");
    }
}
