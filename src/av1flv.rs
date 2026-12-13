//! Enhanced FLV for GStreamer releases whose eflvmux accepts HEVC only.
//! One low-delay AV1 Main 8-bit 4:2:0 video track and optional AAC-LC.
use gstreamer::{self as gst, prelude::*};
use gstreamer_app as app;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Mux {
    video: bool,
    audio: bool,
    last: u64,
}

// obu-stream always has size fields. Drop temporal delimiters and padding.
fn obus(mut data: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut seq = Vec::new();
    let mut frame = Vec::with_capacity(data.len());
    while !data.is_empty() {
        let header = data[0];
        let kind = (header >> 3) & 15;
        if header & 0x82 != 2 {
            return None;
        }
        let mut i = 1 + usize::from(header & 4 != 0);
        let mut size = 0usize;
        for shift in (0..28).step_by(7) {
            let b = *data.get(i)?;
            i += 1;
            size |= usize::from(b & 127) << shift;
            if b < 128 {
                break;
            }
            if shift == 21 {
                return None;
            }
        }
        let unit = data.get(..i + size)?;
        match kind {
            1 => seq.extend_from_slice(unit),
            2 | 15 => (),
            _ => frame.extend_from_slice(unit),
        }
        data = &data[unit.len()..];
    }
    Some((seq, frame))
}

fn push(src: &app::AppSrc, ms: u64, data: Vec<u8>) -> Result<(), gst::FlowError> {
    let mut buf = gst::Buffer::from_mut_slice(data);
    buf.get_mut()
        .unwrap()
        .set_pts(gst::ClockTime::from_mseconds(ms));
    src.push_buffer(buf).map(|_| ())
}

fn tag(
    src: &app::AppSrc,
    ms: u64,
    kind: u8,
    prefix: &[u8],
    data: &[u8],
) -> Result<(), gst::FlowError> {
    let len = prefix.len() + data.len();
    if len > 0xffffff {
        return Err(gst::FlowError::Error);
    }
    let mut out = Vec::with_capacity(len + 15);
    out.push(kind);
    out.extend_from_slice(&(len as u32).to_be_bytes()[1..]);
    let time = (ms as u32).to_be_bytes();
    out.extend_from_slice(&time[1..]);
    out.extend_from_slice(&[time[0], 0, 0, 0]);
    out.extend_from_slice(prefix);
    out.extend_from_slice(data);
    out.extend_from_slice(&(len as u32 + 11).to_be_bytes());
    push(src, ms, out)
}

impl Mux {
    fn write(
        &mut self,
        src: &app::AppSrc,
        sample: &gst::Sample,
        video: bool,
        audio: bool,
    ) -> Result<(), gst::FlowError> {
        let err = gst::FlowError::Error;
        let buf = sample.buffer().ok_or(err)?;
        let map = buf.map_readable().map_err(|_| err)?;
        let ms = buf.pts().ok_or(err)?.mseconds();
        let caps = sample.caps().and_then(|c| c.structure(0)).ok_or(err)?;
        if video {
            let (seq, frame) = obus(&map).ok_or(err)?;
            let key = !buf.flags().contains(gst::BufferFlags::DELTA_UNIT);
            if !self.video {
                if !key || seq.is_empty() {
                    return Ok(());
                }
                if caps.get::<&str>("profile").ok() != Some("main") {
                    return Err(err);
                }
                let level = caps
                    .get::<&str>("level")
                    .ok()
                    .and_then(|v| v.split_once('.'))
                    .and_then(|(a, b)| {
                        Some((a.parse::<u8>().ok()?.checked_sub(2)? * 4) + b.parse::<u8>().ok()?)
                    })
                    .filter(|&v| v < 24)
                    .unwrap_or(31);
                let tier = if caps.get::<&str>("tier").ok() == Some("high") {
                    128
                } else {
                    0
                };
                push(
                    src,
                    ms,
                    vec![
                        70,
                        76,
                        86,
                        1,
                        if audio { 5 } else { 1 },
                        0,
                        0,
                        0,
                        9,
                        0,
                        0,
                        0,
                        0,
                    ],
                )?;
                // ExVideoTagHeader, SequenceStart, av1C and sequence header OBU.
                tag(
                    src,
                    ms,
                    9,
                    &[0x90, b'a', b'v', b'0', b'1', 0x81, level, tier | 12, 0],
                    &seq,
                )?;
                self.video = true;
            }
            if frame.is_empty() {
                return Ok(());
            }
            tag(
                src,
                ms.max(self.last),
                9,
                &[if key { 0x91 } else { 0xa1 }, b'a', b'v', b'0', b'1'],
                &frame,
            )?;
        } else if self.video {
            if !self.audio {
                let info = caps.get::<gst::Buffer>("codec_data").map_err(|_| err)?;
                tag(
                    src,
                    ms.max(self.last),
                    8,
                    &[0xaf, 0],
                    &info.map_readable().map_err(|_| err)?,
                )?;
                self.audio = true;
            }
            tag(src, ms.max(self.last), 8, &[0xaf, 1], &map)?;
        } else {
            return Ok(());
        }
        self.last = self.last.max(ms);
        Ok(())
    }
}

pub fn attach(p: &gst::Pipeline, audio: bool) {
    let src = p
        .by_name("flvsrc")
        .unwrap()
        .downcast::<app::AppSrc>()
        .unwrap();
    let state = Arc::new(Mutex::new(Mux::default()));
    for (name, video) in [("av1tap", true), ("aactap", false)] {
        if !video && !audio {
            continue;
        }
        let tap = p.by_name(name).unwrap().downcast::<app::AppSink>().unwrap();
        let state = state.clone();
        let src = src.clone();
        tap.set_callbacks(
            app::AppSinkCallbacks::builder()
                .new_sample(move |s| {
                    let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    state.lock().unwrap().write(&src, &sample, video, audio)?;
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
    }
}

#[test]
fn rejects_truncated_obus() {
    for input in [
        &[0x0a, 0xff][..],
        &[0x0a, 2, 1],
        &[0x0e],
        &[0x0a, 0xff, 0xff, 0xff, 0xff],
    ] {
        assert!(obus(input).is_none());
    }
}
