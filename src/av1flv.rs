//! Enhanced FLV for GStreamer releases whose eflvmux accepts HEVC only.
//! One low-delay AV1 Main 8-bit 4:2:0 video track and optional AAC-LC.
use gstreamer::{self as gst, prelude::*};
use gstreamer_app as app;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Mux {
    config: Vec<u8>,
    sequence: Vec<u8>,
    audio_config: Vec<u8>,
    last: u64,
    watermark: [u64; 2],
    pending: std::collections::VecDeque<Packet>,
    queued: usize,
}

struct Packet {
    ms: u64,
    kind: u8,
    data: Vec<u8>,
}

// Low-overhead OBU stream, AV1 §5.3 and §4.10.5. Even a small size
// may have up to eight LEB128 bytes. Reject overflow before slicing.
fn obus(mut data: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut seq = Vec::new();
    let mut frame = Vec::with_capacity(data.len());
    while !data.is_empty() {
        let header = data[0];
        let kind = (header >> 3) & 15;
        if header & 0x83 != 2 {
            return None;
        }
        let mut i = 1 + usize::from(header & 4 != 0);
        let mut size = 0u64;
        for shift in (0..56).step_by(7) {
            let b = *data.get(i)?;
            i += 1;
            size |= u64::from(b & 127) << shift;
            if b < 128 {
                break;
            }
            if shift == 49 {
                return None;
            }
        }
        let end = i.checked_add(u32::try_from(size).ok()? as usize)?;
        let unit = data.get(..end)?;
        match kind {
            1 if size == 0 || !seq.is_empty() => return None,
            1 => seq.extend_from_slice(unit),
            2 | 15 => (),
            _ => frame.extend_from_slice(unit),
        }
        data = &data[end..];
    }
    Some((seq, frame))
}

// av1parse has validated the sequence and exposes the operating point in caps.
// In Main 8-bit 4:2:0, the last four bits before trailing_bits() are
// chroma_sample_position, separate_uv_delta_q and film_grain_params_present.
fn config(caps: &gst::StructureRef, seq: &[u8]) -> Option<Vec<u8>> {
    if caps.get::<&str>("profile").ok()? != "main"
        || caps.get::<&str>("chroma-format").ok()? != "4:2:0"
        || caps.get::<u32>("bit-depth-luma").ok()? != 8
        || caps.get::<u32>("bit-depth-chroma").ok()? != 8
    {
        return None;
    }
    let (a, b) = caps.get::<&str>("level").ok()?.split_once('.')?;
    let major = a.parse::<u8>().ok()?;
    let minor = b.parse::<u8>().ok()?;
    if !(2..=7).contains(&major) || minor > 3 {
        return None;
    }
    let level = (major - 2) * 4 + minor;
    let tier = match caps.get::<&str>("tier").ok()? {
        "main" => 0,
        "high" if level > 7 => 128,
        _ => return None,
    };
    let end = seq.iter().rposition(|b| *b != 0)?;
    if end < 3 {
        return None;
    }
    let tail = u16::from_be_bytes([seq[end - 1], seq[end]]);
    let position = ((tail >> (tail.trailing_zeros() + 3)) & 3) as u8;
    if position == 3 {
        return None;
    }
    let mut out = vec![0x81, level, tier | 12 | position, 0];
    out.extend_from_slice(seq);
    Some(out)
}
fn push(src: &app::AppSrc, ms: u64, data: Vec<u8>) -> Result<(), gst::FlowError> {
    let mut buf = gst::Buffer::from_mut_slice(data);
    buf.get_mut()
        .unwrap()
        .set_pts(gst::ClockTime::from_mseconds(ms));
    src.push_buffer(buf).map(|_| ())
}

fn tag(src: &app::AppSrc, ms: u64, kind: u8, data: &[u8]) -> Result<(), gst::FlowError> {
    let len = data.len();
    if len > 0xffffff {
        return Err(gst::FlowError::Error);
    }
    let mut out = Vec::with_capacity(len + 15);
    out.push(kind);
    out.extend_from_slice(&(len as u32).to_be_bytes()[1..]);
    let time = (ms as u32).to_be_bytes();
    out.extend_from_slice(&time[1..]);
    out.extend_from_slice(&[time[0], 0, 0, 0]);
    out.extend_from_slice(data);
    out.extend_from_slice(&(len as u32 + 11).to_be_bytes());
    push(src, ms, out)
}

impl Mux {
    // The encoder and AAC callbacks run independently. Interleave by PTS,
    // with finite buffering even when one track stalls.
    fn send(
        &mut self,
        src: &app::AppSrc,
        ms: u64,
        kind: u8,
        data: Vec<u8>,
        audio: bool,
    ) -> Result<(), gst::FlowError> {
        if data.len() > 0xffffff {
            return Err(gst::FlowError::Error);
        }
        let t = &mut self.watermark[usize::from(kind == 8)];
        *t = ms.max(*t);
        let at = self.pending.partition_point(|p| p.ms <= ms);
        self.queued += data.len();
        self.pending.insert(at, Packet { ms, kind, data });
        let until = self.watermark[0].min(self.watermark[1]);
        let newest = self.watermark[0].max(self.watermark[1]);
        while let Some(p) = self.pending.front() {
            if audio
                && p.ms > until
                && newest - p.ms < 300
                && self.queued < 8_000_000
                && self.pending.len() < 128
            {
                break;
            }
            let p = self.pending.pop_front().unwrap();
            self.last = self.last.max(p.ms);
            self.queued -= p.data.len();
            tag(src, self.last, p.kind, &p.data)?;
        }
        Ok(())
    }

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
            if !seq.is_empty() {
                self.sequence = seq;
            }
            if frame.is_empty() {
                return Ok(());
            }
            let key = !buf.flags().contains(gst::BufferFlags::DELTA_UNIT);
            if self.config.is_empty() && (!key || self.sequence.is_empty()) {
                return Ok(());
            }
            if key {
                let next = config(caps, &self.sequence).ok_or(err)?;
                if self.config.is_empty() {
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
                    self.last = ms;
                }
                if next != self.config {
                    self.send(src, ms, 9, [&b"\x90av01"[..], &next].concat(), audio)?;
                    self.config = next;
                }
            }
            // Keep each random-access point independently decodable.
            let mut body = Vec::with_capacity(5 + frame.len() + self.sequence.len());
            body.push(if key { 0x91 } else { 0xa1 });
            body.extend_from_slice(b"av01");
            if key {
                body.extend_from_slice(&self.sequence);
            }
            body.extend_from_slice(&frame);
            self.send(src, ms, 9, body, audio)?;
        } else if !self.config.is_empty() && ms >= self.last {
            let info = caps.get::<gst::Buffer>("codec_data").map_err(|_| err)?;
            let info = info.map_readable().map_err(|_| err)?;
            if self.audio_config.as_slice() != info.as_slice() {
                self.send(
                    src,
                    ms,
                    8,
                    [&[0xaf, 0][..], info.as_slice()].concat(),
                    audio,
                )?;
                self.audio_config = info.to_vec();
            }
            self.send(src, ms, 8, [&[0xaf, 1][..], map.as_slice()].concat(), audio)?;
        }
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

#[test]
fn strips_delimiters_and_accepts_padded_sizes() {
    let (seq, body) =
        obus(&[0x12, 0, 10, 1, 8, 50, 0x81, 0x80, 0x80, 0x80, 0, 42, 122, 0]).unwrap();
    assert_eq!(seq, [10, 1, 8]);
    assert_eq!(body, [50, 0x81, 0x80, 0x80, 0x80, 0, 42]);
    assert!(obus(&[10, 1, 8, 10, 1, 8]).is_none());
    assert!(obus(&[10, 255, 255, 255, 255, 255, 255, 255, 255]).is_none());
}

#[test]
fn av1_uhd_two_tile_columns() {
    gst::init().unwrap();
    if !crate::caps::av1_uhd("av1enc") {
        return;
    }
    let (_, cols) = crate::caps::av1_tiles("av1enc").unwrap();
    let p=gst::parse::launch(&format!(
        "videotestsrc num-buffers=1 pattern=black ! video/x-raw,format=I420,width=3840,height=2160,framerate=30/1 ! av1enc usage-profile=realtime cpu-used=8 lag-in-frames=0 threads=8 tile-columns={cols} ! av1parse ! video/x-av1,alignment=tu,stream-format=obu-stream ! appsink name=out sync=false"
    )).unwrap().downcast::<gst::Pipeline>().unwrap();
    let sink = p
        .by_name("out")
        .unwrap()
        .downcast::<app::AppSink>()
        .unwrap();
    p.set_state(gst::State::Playing).unwrap();
    let s = sink.try_pull_sample(gst::ClockTime::from_seconds(30));
    p.set_state(gst::State::Null).unwrap();
    let sample = s.expect("UHD encoder timed out");
    let map = sample.buffer().unwrap().map_readable().unwrap();
    let (seq, frame) = obus(&map).unwrap();
    assert!(!frame.is_empty());
    let av1c = config(sample.caps().unwrap().structure(0).unwrap(), &seq).unwrap();
    assert_eq!(av1c[0], 0x81);
    assert_eq!(&av1c[4..], &seq);
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut ff = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-f",
            "obu",
            "-i",
            "pipe:0",
            "-c:v",
            "copy",
            "-bsf:v",
            "trace_headers",
            "-f",
            "null",
            "-",
        ])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    ff.stdin.take().unwrap().write_all(&map).unwrap();
    let output = ff.wait_with_output().unwrap();
    let trace = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success()
            && trace
                .lines()
                .any(|l| l.contains("tile_cols_log2") && l.trim_end().ends_with("= 1")),
        "{trace}"
    );
}

#[test]
fn av1_cbr_respects_budget_on_moving_video() {
    gst::init().unwrap();
    if !crate::caps::element_available("av1enc") {
        return;
    }
    let p = gst::parse::launch(
        "videotestsrc num-buffers=90 pattern=smpte ! video/x-raw,format=I420,width=640,height=360,framerate=30/1 ! av1enc name=enc ! appsink name=out sync=false"
    ).unwrap().downcast::<gst::Pipeline>().unwrap();
    let enc = p.by_name("enc").unwrap();
    let kbps = 1500;
    for (key, value) in crate::caps::encoder_props("av1enc", kbps, 60) {
        enc.set_property_from_str(key, &value);
    }
    let sink = p
        .by_name("out")
        .unwrap()
        .downcast::<app::AppSink>()
        .unwrap();
    p.set_state(gst::State::Playing).unwrap();
    let mut sizes = Vec::new();
    while let Some(sample) = sink.try_pull_sample(gst::ClockTime::from_seconds(10)) {
        sizes.push(sample.buffer().unwrap().size());
    }
    p.set_state(gst::State::Null).unwrap();
    assert_eq!(sizes.len(), 90);
    // Allow keyframe bursts and rate-control convergence during these 3 s.
    let rate = sizes.iter().sum::<usize>() * 8 / 3000;
    assert!(
        (500..=2250).contains(&rate),
        "AV1 CBR at {kbps} kbit/s produced {rate} kbit/s"
    );
}
