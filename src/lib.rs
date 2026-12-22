//! lz-streamer – eigener Video-Encoder/Decoder auf Rust + GStreamer.

pub mod admin;
mod av1flv;
pub mod ytprofile;
pub mod av2;
pub mod anc;
pub mod asr;
#[cfg(target_os = "macos")]
pub mod au;
pub mod audio;
pub mod bundle;
pub mod caps;
pub mod caption_measure;
pub mod channel;
pub mod clap;
pub mod clearspeech;
pub mod clearspeech_k2;
pub mod config;
pub mod connlog;
pub mod control;
pub mod dash;
pub mod devices;
pub mod gfx;
pub mod hls;
pub mod relay;
pub mod rsp;
pub mod scte35;
pub mod segtime;
pub mod hlsplaylist;
pub mod hlsupload;
pub mod hlsvtt;
pub mod latency;
pub mod leveler;
pub mod loudness;
pub mod lzloudness;
pub mod mail;
pub mod metrics;
mod monitor;
pub mod ops;
pub mod plugin;
pub mod pipeline;
mod portrait;
pub mod renderer;
pub mod report;
pub mod server;
pub mod stats;
pub mod subtitles;
pub mod supervisor;
pub mod tls;
pub mod tsanalyse;
pub mod tsmux;
pub mod upload;
pub mod vad;
pub mod vadml;
pub mod ytcaptions;

/// 4181–4198 belegt die AV-Suite, 4199 lz-nvx-toolbox.
pub const DEFAULT_PORT: u16 = 4200;
pub mod live;
pub mod vault;
pub mod youtube;
pub mod listen;

/// Kennung gegenüber Ingest-Servern (RTMP `flashVer`, HTTP-User-Agent): Hersteller, Produkt, Version
/// aus den Build-Metadaten. Enthält weder Benutzer noch Zugangsdaten (#120).
pub const INGEST_IDENT: &str = concat!("Lars Zumpe LZ Streamer/", env!("CARGO_PKG_VERSION"));

#[cfg(test)]
mod ident_tests {
    #[test]
    fn ingest_ident_has_vendor_product_version() {
        let (name, ver) = super::INGEST_IDENT.rsplit_once('/').unwrap();
        assert_eq!(name, "Lars Zumpe LZ Streamer");
        assert_eq!(ver, env!("CARGO_PKG_VERSION"));
        assert!(super::INGEST_IDENT.is_ascii());
    }
}
