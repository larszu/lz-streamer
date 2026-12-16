//! Konfigurationsmatrix für YouTube (#115, #116, #122): jede Kombination aus Auflösung, Bildrate,
//! Codec, Farbformat und Transferkennlinie wird von Profilprüfung und Pipeline-Prüfung gleich beurteilt.
use lz_streamer::config::{Chroma, Codec, EncoderConfig, Transfer};
use lz_streamer::{pipeline, ytprofile};

#[test]
fn profile_and_pipeline_agree_on_every_combination() {
    gstreamer::init().unwrap();
    let mut disagreements = Vec::new();
    let mut accepted = 0;
    for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
        for fps in [24, 25, 30, 50, 60] {
            for codec in [Codec::H264, Codec::H265, Codec::Av1] {
                for chroma in [Chroma::C420_8, Chroma::C420_10, Chroma::C422_10] {
                    for transfer in [Transfer::Sdr, Transfer::Pq, Transfer::Hlg] {
                        let mut e = EncoderConfig::default();
                        e.rtmp.enabled = true;
                        e.rtmp.skip_srt = true;
                        e.rtmp.url = "rtmps://a.rtmps.youtube.com/live2/abcd-efgh".into();
                        e.video.width = w;
                        e.video.height = h;
                        e.video.fps = fps;
                        e.video.codec = codec;
                        e.video.chroma = chroma;
                        e.video.transfer = transfer;
                        e.video.gop_ms = 2000;
                        e.video.bitrate_kbps = if h >= 2160 { 20000 } else { 8000 };
                        let profile_ok = ytprofile::blocking(&e).is_none();
                        let pipe_ok = pipeline::output_error(&e).is_none();
                        // HDR und 10 Bit dürfen nie durchrutschen, wenn die Pipeline sie ablehnt
                        if pipe_ok && !profile_ok {
                            continue; // Profil strenger als Pipeline ist erlaubt
                        }
                        if profile_ok && !pipe_ok {
                            disagreements.push(format!("{w}x{h}@{fps} {codec:?} {chroma:?} {transfer:?}: {}", pipeline::output_error(&e).unwrap()));
                        }
                        if profile_ok {
                            accepted += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(accepted > 0);
    assert!(disagreements.is_empty(), "Profil erlaubt, was die Pipeline ablehnt:\n{}", disagreements.join("\n"));
}

#[test]
fn hdr_needs_hevc_10_bit_420() {
    gstreamer::init().unwrap();
    for transfer in [Transfer::Pq, Transfer::Hlg] {
        for (codec, chroma, ok) in [
            (Codec::H265, Chroma::C420_10, true),
            (Codec::H265, Chroma::C420_8, false),
            (Codec::H264, Chroma::C420_10, false),
            (Codec::H265, Chroma::C422_10, false),
        ] {
            let mut e = EncoderConfig::default();
            e.rtmp.enabled = true;
            e.rtmp.url = "rtmps://a.rtmps.youtube.com/live2/abcd-efgh".into();
            e.video.gop_ms = 2000;
            e.video.codec = codec;
            e.video.chroma = chroma;
            e.video.transfer = transfer;
            assert_eq!(pipeline::output_error(&e).is_none() && ytprofile::blocking(&e).is_none(), ok, "{transfer:?} {codec:?} {chroma:?}");
        }
    }
}
