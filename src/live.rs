//! Per-output measurements. All clocks refer to the local GStreamer pipeline.
use crate::config::LatencyMode;
use gst::prelude::*;
use gstreamer as gst;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Live {
    pub state: String,
    pub target: String,
    pub input_ms: Option<u64>,
    pub processing_ms: Option<u64>,
    pub encoder_ms: Option<u64>,
    pub internal_ms: Option<u64>,
    pub audio_lead_ms: Option<i64>,
    pub queue_ms: u64,
    pub limit_ms: u64,
    pub dropped: u64,
    pub retries: u64,
    pub kbps: Option<u64>,
    pub cadence_jitter_ms: Option<f64>,
}

#[derive(Default)]
pub struct Timing {
    pub live: Live,
    points: std::collections::VecDeque<(u64, Instant, Option<Instant>)>,
    last: Option<(u64, Instant)>,
    audio: Option<u64>,
    stable: u32,
}
impl Timing {
    pub fn video(&mut self, pts: u64, now: Instant, age: Option<u64>) {
        if let Some((old, t)) = self.last {
            let variation = now
                .duration_since(t)
                .as_millis()
                .abs_diff(pts.saturating_sub(old) as u128) as f64;
            let prev = self.live.cadence_jitter_ms.unwrap_or(variation);
            self.live.cadence_jitter_ms = Some((prev * 15. + variation) / 16.);
        }
        self.last = Some((pts, now));
        if let Some(i) = self.points.iter().position(|p| p.0 == pts) {
            let (_, start, enc) = self.points.remove(i).unwrap();
            let elapsed = now.duration_since(start).as_millis() as u64;
            self.live.internal_ms = age;
            self.live.input_ms = age.and_then(|a| a.checked_sub(elapsed));
            self.live.processing_ms = enc.map(|t| t.duration_since(start).as_millis() as u64);
            self.live.encoder_ms = enc.map(|t| now.duration_since(t).as_millis() as u64);
        }
        self.live.audio_lead_ms = self.audio.map(|a| a as i64 - pts as i64);
    }
    pub fn audio(&mut self, pts: u64) {
        self.audio = Some(pts)
    }
    pub fn adapt(&mut self, mode: LatencyMode, queued: u64) {
        let (_, floor, cap) = mode.limits_ms();
        let limit = self.live.limit_ms.max(floor);
        self.live.queue_ms = queued;
        self.live.limit_ms = if queued * 4 >= limit * 3 {
            self.stable = 0;
            (limit + floor / 2).min(cap)
        } else if queued * 4 < limit {
            self.stable += 1;
            if self.stable >= 10 {
                self.stable = 0;
                limit.saturating_sub(floor / 4).max(floor)
            } else {
                limit
            }
        } else {
            self.stable = 0;
            limit
        };
    }
}

pub fn attach(p: &gst::Pipeline, t: &Arc<Mutex<Timing>>) {
    for (name, pad) in [("vsw", "src"), ("venc", "sink")] {
        let Some(pad) = p.by_name(name).and_then(|e| e.static_pad(pad)) else {
            continue;
        };
        let timing = t.clone();
        pad.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
            let pts = info.buffer().and_then(|b| b.pts()).and_then(|pts| {
                pad.sticky_event::<gst::event::Segment>(0)?
                    .segment()
                    .downcast_ref::<gst::ClockTime>()?
                    .to_running_time(pts)
            });
            if let Some(pts) = pts {
                let mut t = timing.lock().unwrap();
                let pts = pts.mseconds();
                if name == "vsw" {
                    if t.points.len() >= 180 {
                        t.points.pop_front();
                    }
                    t.points.push_back((pts, Instant::now(), None));
                } else if let Some(point) = t.points.iter_mut().rev().find(|p| p.0 == pts) {
                    point.2 = Some(Instant::now());
                }
            }
            gst::PadProbeReturn::Ok
        });
    }
}
#[test]
fn bounded_adaptation() {
    for mode in [
        LatencyMode::Realtime,
        LatencyMode::Balanced,
        LatencyMode::Broadcast,
    ] {
        let mut t = Timing::default();
        for _ in 0..50 {
            t.adapt(mode, 3000);
        }
        assert_eq!(t.live.limit_ms, mode.limits_ms().2);
        for _ in 0..100 {
            t.adapt(mode, 0);
        }
        assert_eq!(t.live.limit_ms, mode.limits_ms().1);
    }
}
