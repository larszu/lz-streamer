//! Low-rate monitoring tap. The encoder never waits for a browser or a pipe.
use crate::channel::{ChildMsg, emit};
use base64::{Engine, engine::general_purpose::STANDARD};
use gst::prelude::*;
use gstreamer as gst;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[allow(deprecated)] // Rust versions before the try_update rename
pub fn attach(p: &gst::Pipeline, channels: u32, enabled: bool) -> Arc<AtomicU64> {
    let demand = Arc::new(AtomicU64::new(0));
    if !enabled || !(1..=16).contains(&channels) {
        return demand;
    }
    let Some(pad) = p.by_name("ain").and_then(|e| e.static_pad("sink")) else {
        return demand;
    };
    let (send, recv) = std::sync::mpsc::sync_channel::<gst::Buffer>(4);
    let remaining = demand.clone();
    pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
        if let Some(b) = info.buffer() {
            if remaining
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                    (n > 0).then(|| n.saturating_sub(b.size() as u64))
                })
                .is_ok()
            {
                let _ = send.try_send(b.clone());
            }
        }
        gst::PadProbeReturn::Ok
    });
    let _ = std::thread::Builder::new()
        .name("listen".into())
        .spawn(move || {
            let n = channels as usize;
            let mut pending = Vec::new();
            let mut sum = [0f32; 16];
            let mut count = 0;
            for b in recv {
                let Ok(data) = b.map_readable() else { continue };
                for frame in data.chunks_exact(4 * n) {
                    for (i, s) in frame.chunks_exact(4).enumerate() {
                        sum[i] += f32::from_le_bytes(s.try_into().unwrap());
                    }
                    count += 1;
                    if count == 3 {
                        for s in &mut sum[..n] {
                            let sample = ((*s / 3.).clamp(-1., 1.) * 32767.) as i16;
                            pending.extend_from_slice(&sample.to_le_bytes());
                            *s = 0.;
                        }
                        count = 0;
                    }
                    if pending.len() >= 1600 * n * 2 {
                        emit(&ChildMsg::Listen {
                            audio: STANDARD.encode(&pending),
                            channels,
                        });
                        pending.clear();
                    }
                }
            }
        });
    demand
}
