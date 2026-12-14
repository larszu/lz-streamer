//! Offline AV2 reference export. AVM is not a real-time RTMP encoder.
//! Use fixed tools next to the executable or an explicit installation directory.
use anyhow::{Context, Result, bail, ensure};
use gstreamer as gst;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn tools() -> Option<[PathBuf; 2]> {
    let dir = std::env::var_os("LZS_AVM_DIR")
        .map(PathBuf::from)
        .or_else(|| Some(std::env::current_exe().ok()?.parent()?.to_owned()))?;
    if !dir.is_absolute() {
        return None;
    }
    let pair = ["avmenc", "avmdec"]
        .map(|tool| dir.join(format!("{tool}{}", std::env::consts::EXE_SUFFIX)));
    pair.iter().all(|p| p.is_file()).then_some(pair)
}

pub fn available() -> bool {
    tools().is_some()
}

struct Work(PathBuf);
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(dir: &Path, bin: &Path, args: &[&str]) -> Result<()> {
    let mut child = Command::new(bin)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .context("AVM konnte nicht gestartet werden")?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "AVM-Prozess fehlgeschlagen ({status})");
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(300) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Zeitlimit für AV2 überschritten");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

// Widths are multiples of 32 and heights even, so I420 planes can be
// copied row by row even if a decoder allocates custom strides.
fn input_clip(input: &Path, dir: &Path, width: u32, frames: u32) -> Result<()> {
    use gstreamer_video::{VideoFrameRef, VideoInfo, prelude::*};
    let height = width * 9 / 16;
    let mut file = fs::File::create(dir.join("input.y4m"))?;
    writeln!(file, "YUV4MPEG2 W{width} H{height} F8:1 Ip A1:1 C420jpeg")?;
    let p=gst::parse::launch(&format!(
        "filesrc name=source ! decodebin ! video/x-raw ! videoconvert ! videoscale add-borders=true ! videorate ! video/x-raw,format=I420,width={width},height={height},pixel-aspect-ratio=1/1,framerate=8/1 ! appsink name=frames sync=false max-buffers=2"
    ))?.downcast::<gst::Pipeline>().map_err(|_|anyhow::anyhow!("Keine Pipeline"))?;
    p.by_name("source")
        .context("Dateiquelle fehlt")?
        .set_property("location", input.to_str().context("Ungültiger Dateiname")?);
    let sink = p
        .by_name("frames")
        .and_then(|e| e.downcast::<gstreamer_app::AppSink>().ok())
        .context("Videoausgang fehlt")?;
    let result = (|| -> Result<()> {
        p.set_state(gst::State::Playing)?;
        for _ in 0..frames {
            let sample = sink
                .try_pull_sample(gst::ClockTime::from_seconds(5))
                .context("Quelle zu kurz oder nicht dekodierbar")?;
            let info = VideoInfo::from_caps(sample.caps().context("Kein Videoformat")?)?;
            let frame = VideoFrameRef::from_buffer_ref_readable(
                sample.buffer().context("Leeres Bild")?,
                &info,
            )?;
            file.write_all(b"FRAME\n")?;
            for i in 0..3 {
                let data = frame.plane_data(i)?;
                let stride = usize::try_from(frame.plane_stride()[i as usize])?;
                let w = if i == 0 { width } else { width / 2 } as usize;
                let rows = if i == 0 { height } else { height / 2 } as usize;
                ensure!(
                    stride >= w && data.len() >= stride * (rows - 1) + w,
                    "Ungültiges Bildlayout"
                );
                for row in 0..rows {
                    file.write_all(&data[row * stride..row * stride + w])?;
                }
            }
        }
        Ok(())
    })();
    let _ = p.set_state(gst::State::Null);
    result
}

fn verify_ivf(data: &[u8], width: u32, height: u32) -> Result<()> {
    ensure!(
        data.len() > 44 && &data[..4] == b"DKIF" && &data[8..12] == b"AV02",
        "Kein AV2-IVF"
    );
    ensure!(
        data[4..8] == [0, 0, 32, 0]
            && data[12..14] == (width as u16).to_le_bytes()
            && data[14..16] == (height as u16).to_le_bytes(),
        "Falscher IVF-Header"
    );
    let mut pos = 32;
    while pos < data.len() {
        let header = data
            .get(pos..pos + 12)
            .context("Unvollständiger IVF-Paketkopf")?;
        let n = u32::from_le_bytes(header[..4].try_into()?) as usize;
        ensure!(
            n > 0 && n <= data.len() - pos - 12,
            "Unvollständiges IVF-Paket"
        );
        pos += 12 + n;
    }
    Ok(())
}

pub fn export(input: &Path, width: u32, frames: u32) -> Result<Vec<u8>> {
    ensure!(
        matches!(width, 320 | 640 | 1280) && (1..=120).contains(&frames),
        "Breite 320, 640 oder 1280 und 1 bis 120 Bilder wählen"
    );
    let [enc, dec] = tools().context(
        "AVM fehlt. avmenc und avmdec neben dem Streamer installieren oder LZS_AVM_DIR setzen.",
    )?;
    let dir = std::env::temp_dir().join(format!("lz-av2-{}", crate::admin::new_token()));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&dir)?;
    let _cleanup = Work(dir.clone());
    input_clip(input, &dir, width, frames)?;
    run(
        &dir,
        &enc,
        &[
            "--codec=av2",
            "--ivf",
            "--cpu-used=9",
            "--threads=2",
            "--output=out.ivf",
            "input.y4m",
        ],
    )?;
    let path = dir.join("out.ivf");
    ensure!(
        path.metadata()?.len() <= 64 * 1024 * 1024,
        "AV2-Probe zu groß"
    );
    let data = fs::read(path)?;
    let height = width * 9 / 16;
    verify_ivf(&data, width, height)?;
    run(
        &dir,
        &dec,
        &[
            "--codec=av2",
            "--i420",
            "--output-bit-depth=8",
            "--output=check.yuv",
            "out.ivf",
        ],
    )?;
    ensure!(
        dir.join("check.yuv").metadata()?.len()
            == u64::from(width) * u64::from(height) * 3 / 2 * u64::from(frames),
        "AV2-Rückprüfung hat nicht alle Bilder dekodiert"
    );
    Ok(data)
}

#[test]
fn rejects_fake_av2() {
    let mut data = vec![0; 45];
    data[..16].copy_from_slice(b"DKIF\0\0 \0AV02\x40\x01\xb4\0");
    data[32] = 1;
    assert!(verify_ivf(&data, 320, 180).is_ok());
    data[11] = b'1';
    assert!(verify_ivf(&data, 320, 180).is_err());
    data[11] = b'2';
    data[32] = 2;
    assert!(verify_ivf(&data, 320, 180).is_err());
}

#[test]
fn convert_real_video_to_avm_input() {
    gst::init().unwrap();
    let dir = std::env::temp_dir().join(format!("lz-av2-input-{}", crate::admin::new_token()));
    fs::create_dir(&dir).unwrap();
    let _guard = Work(dir.clone());
    let in_file = dir.join("input test.mp4");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=480x270:rate=25",
            "-t",
            "1.1",
            "-c:v",
            "libx264",
        ])
        .arg(&in_file)
        .status()
        .unwrap();
    assert!(status.success());
    input_clip(&in_file, &dir, 320, 8).unwrap();
    let bytes = fs::read(dir.join("input.y4m")).unwrap();
    let header = b"YUV4MPEG2 W320 H180 F8:1 Ip A1:1 C420jpeg\n";
    assert!(bytes.starts_with(header));
    assert_eq!(bytes.len(), header.len() + 8 * (6 + 320 * 180 * 3 / 2));
}
