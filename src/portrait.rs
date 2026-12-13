//! Independent 9:16 RTMP encoder. Sample only the luma plane, before cropping.
use crate::config::{EncoderConfig, Transfer};
use gstreamer as gst;
use gstreamer_video::{VideoFrameRef, VideoInfo, prelude::*};
use std::sync::Mutex;

pub fn active(cfg: &EncoderConfig) -> bool {
    let v = &cfg.video;
    let r = &cfg.rtmp;
    let valid = |url: &str| {
        url.trim().parse::<hyper::Uri>().ok().is_some_and(|u| {
            matches!(u.scheme_str(), Some("rtmp" | "rtmps"))
                && u.host().is_some()
                && u.path().trim_matches('/').contains('/')
        })
    };
    r.portrait
        && crate::pipeline::rtmp_active(cfg)
        && valid(&r.url)
        && valid(&r.portrait_url)
        && r.url.trim() != r.portrait_url.trim()
        && !v.interlaced
        && !v.chroma.ten_bit()
        && v.transfer == Transfer::Sdr
        && v.height >= 90
        && u64::from(v.width) * 9 == u64::from(v.height) * 16
}

fn portrait_limit(v: &crate::config::VideoConfig) -> u32 {
    match (v.height >= 2160, v.codec == crate::config::Codec::H264, v.fps > 30) {
        (false, true, _) => 8000, (false, false, _) => 6000,
        (true, true, false) => 14000, (true, true, true) => 17000,
        (true, false, false) => 10000, (true, false, true) => 12000,
    }
}

pub struct Portrait {
    pub width: u32,
    height: u32,
    center: f64,
    follow: bool,
    factory: String,
    bitrate: u32,
    gop: u32,
    fps: u32,
}

impl Portrait {
    pub fn new(cfg: &EncoderConfig, factory: &str) -> Self {
        let v = &cfg.video;
        Self {
            width: v.width,
            height: v.height,
            center: f64::from(cfg.rtmp.center_pct.min(100)) / 100.,
            follow: cfg.rtmp.follow_motion,
            factory: factory.into(),
            bitrate: v.bitrate_kbps.min(portrait_limit(v)),
            gop: v.gop_frames(),
            fps: v.fps,
        }
    }

    pub fn props(&self) -> Vec<(&'static str, String)> {
        crate::caps::encoder_props(&self.factory, self.bitrate, self.gop)
    }

    fn margins(&self, center: f64) -> (i32, i32) {
        // Even offsets keep the NV12 chroma samples aligned.
        let crop = ((self.height * 9 + 16) / 32 * 2) as i32;
        let spare = self.width as i32 - crop;
        let left = ((center * self.width as f64).round() as i32 - crop / 2).clamp(0, spare) & !1;
        (left, spare - left)
    }

    pub fn chain(&self) -> String {
        let (left, right) = self.margins(self.center);
        let size = if self.height >= 2160 { "width=1080,height=1920" } else { "width=720,height=1280" };
        format!(
            "videoconvert ! video/x-raw,format=NV12 ! videocrop name=reframe left={left} right={right} ! videoscale add-borders=false ! videoconvert ! video/x-raw,{size},pixel-aspect-ratio=1/1 ! {} name=vertical ! ",
            self.factory
        )
    }

    pub fn attach(&self, pipeline: &gst::Pipeline) {
        if !self.follow {
            return;
        }
        let Some(crop) = pipeline.by_name("reframe") else {
            return;
        };
        let pad = crop.static_pad("sink").unwrap();
        let geometry = Self {
            factory: self.factory.clone(),
            ..*self
        };
        let state = Mutex::new((
            0u32,
            Motion::default(),
            self.center,
            self.margins(self.center),
        ));
        pad.add_probe(gst::PadProbeType::BUFFER, move |pad, probe| {
            let mut state = state.lock().unwrap();
            let (tick, motion, center, last) = &mut *state;
            *tick = (*tick + 1) % (geometry.fps / 10).max(1);
            if *tick == 0 {
                if let Some(target) = probe.buffer().and_then(|b| motion.sample(pad, b)) {
                    let delta = target - *center;
                    if delta.abs() > 0.025 {
                        *center += (delta * 0.22).clamp(-0.02, 0.02);
                    }
                }
                let next = geometry.margins(*center);
                if next != *last {
                    if let Some(el) = pad.parent_element() {
                        el.set_properties(&[("left", &next.0), ("right", &next.1)]);
                    }
                    *last = next;
                }
            }
            gst::PadProbeReturn::Ok
        });
    }
}

const W: usize = 128;
const H: usize = 72;
#[derive(Default)]
struct Motion {
    previous: Option<[u8; W * H]>,
}

impl Motion {
    fn sample(&mut self, pad: &gst::Pad, b: &gst::BufferRef) -> Option<f64> {
        let info = VideoInfo::from_caps(pad.current_caps()?.as_ref()).ok()?;
        let frame = VideoFrameRef::from_buffer_ref_readable(b, &info).ok()?;
        let y = frame.plane_data(0).ok()?;
        let stride = usize::try_from(frame.plane_stride()[0]).ok()?;
        let mut grid = [0; W * H];
        for (i, p) in grid.iter_mut().enumerate() {
            *p = *y.get(
                (i / W * frame.height() as usize / H) * stride + i % W * frame.width() as usize / W,
            )?;
        }
        self.update(grid)
    }

    fn update(&mut self, grid: [u8; W * H]) -> Option<f64> {
        let old = self.previous.replace(grid)?;
        let mut columns = [0usize; W];
        for (i, (&a, b)) in grid.iter().zip(old).enumerate() {
            if a.abs_diff(b) > 24 {
                columns[i % W] += 1;
            }
        }
        // Ignore noise and cuts. Follow the densest moving region, not the
        // empty space between two people. Hold the last shot at rest.
        let count: usize = columns.iter().sum();
        if !(20..W * H / 3).contains(&count) {
            return None;
        }
        let (x, region) = columns
            .windows(24)
            .enumerate()
            .max_by_key(|(_, r)| r.iter().sum::<usize>())?;
        let mass = region.iter().sum::<usize>();
        if mass < 16 || mass * 3 < count {
            return None;
        }
        let sum = region
            .iter()
            .enumerate()
            .map(|(i, n)| (x + i) * n)
            .sum::<usize>();
        Some((sum as f64 / mass as f64 + 0.5) / W as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn motion_holds_on_cuts_and_still_frames() {
        let mut m = Motion::default();
        assert_eq!(m.update([0; W * H]), None);
        let mut frame = [0; W * H];
        for row in 10..42 {
            frame[row * W + 96] = 180;
        }
        assert!((m.update(frame).unwrap() - 0.75).abs() < 0.01);
        assert_eq!(m.update(frame), None);
        assert_eq!(m.update([255; W * H]), None);
    }
    #[test]
    fn portrait_uhd_is_full_hd_with_own_rate() {
        let mut cfg = EncoderConfig::default();
        cfg.video.width = 3840;
        cfg.video.height = 2160;
        cfg.video.fps = 50;
        cfg.video.bitrate_kbps = 50000;
        let p = Portrait::new(&cfg, "x264enc");
        assert_eq!(p.bitrate, 17000);
        assert!(p.chain().contains("width=1080,height=1920"));
        let (left, right) = p.margins(0.5);
        assert_eq!(3840-left-right, 1216);
    }

    #[test]
    fn portrait_requires_two_targets() {
        let mut c = EncoderConfig::default();
        c.rtmp.enabled = true;
        c.rtmp.portrait = true;
        c.rtmp.url = "rtmps://host/live/a".into();
        c.rtmp.portrait_url = c.rtmp.url.clone();
        assert!(!active(&c));
        c.rtmp.portrait_url = "rtmps://host/live/b".into();
        assert!(active(&c));
        let p = Portrait::new(&c, "x264enc");
        assert_eq!(p.margins(0.).0, 0);
        assert_eq!(p.margins(1.).1, 0);
        assert_eq!(p.margins(0.5).0 % 2, 0);
    }
}

#[test]
fn moving_ball_reframes_and_encodes_without_network() {
    gst::init().unwrap();
    let mut cfg = EncoderConfig::default();
    cfg.video.width = 640;
    cfg.video.height = 360;
    cfg.video.fps = 25;
    cfg.rtmp.follow_motion = true;
    let portrait = Portrait::new(&cfg, "x264enc");
    let desc = format!(
        "videotestsrc pattern=ball num-buffers=60 ! video/x-raw,width=640,height=360,framerate=25/1 ! {} h264parse ! video/x-h264,width=720,height=1280 ! fakesink name=end",
        portrait.chain()
    );
    let p = gst::parse::launch(&desc)
        .unwrap()
        .downcast::<gst::Pipeline>()
        .unwrap();
    portrait.attach(&p);
    p.set_state(gst::State::Playing).unwrap();
    let result = p.bus().unwrap().timed_pop_filtered(
        gst::ClockTime::from_seconds(10),
        &[gst::MessageType::Eos, gst::MessageType::Error],
    );
    let offset = p.by_name("reframe").unwrap().property::<i32>("left");
    let caps = p
        .by_name("end")
        .unwrap()
        .static_pad("sink")
        .unwrap()
        .current_caps();
    p.set_state(gst::State::Null).unwrap();
    assert!(
        matches!(
            result.as_ref().map(|m| m.view()),
            Some(gst::MessageView::Eos(_))
        ),
        "{result:?}"
    );
    assert!(caps.is_some());
    assert_ne!(offset, portrait.margins(0.5).0);
}
