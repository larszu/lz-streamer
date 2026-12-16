//! Verbindungslog des SRT-Eingangs (#98): Verbindungswechsel mit Reconnect-Zähler,
//! RTT, Bitrate und Last. Hält die letzten Einträge im Speicher, nichts davon verlässt den Rechner.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

const KEEP: usize = 200;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ConnEntry {
    /// Sekunden seit Kanalstart
    pub at_s: f64,
    /// "up", "down" oder "sample"
    pub kind: String,
    pub reconnects: u32,
    pub rtt_ms: Option<f64>,
    pub bitrate_kbps: f64,
    pub cpu_percent: Option<f64>,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ConnLog {
    pub reconnects: u32,
    pub entries: VecDeque<ConnEntry>,
    #[serde(skip)]
    connected: Option<bool>,
    #[serde(skip)]
    last_sample_s: f64,
}

impl ConnLog {
    fn push(&mut self, e: ConnEntry) {
        if self.entries.len() >= KEEP {
            self.entries.pop_front();
        }
        self.entries.push_back(e);
    }

    /// Zustand je Statusabfrage melden. Wechsel werden sofort protokolliert, sonst alle 30 s eine Messprobe.
    pub fn observe(&mut self, at_s: f64, connected: bool, rtt_ms: Option<f64>, bitrate_kbps: f64, cpu_percent: Option<f64>) {
        let entry = |kind: &str, text: String, n: u32| ConnEntry { at_s, kind: kind.into(), reconnects: n, rtt_ms, bitrate_kbps, cpu_percent, text };
        match (self.connected, connected) {
            (None, true) => {
                self.push(entry("up", "Verbindung aufgebaut".into(), self.reconnects));
                self.last_sample_s = at_s;
            }
            (Some(false), true) => {
                self.reconnects += 1;
                let n = self.reconnects;
                self.push(entry("up", format!("Wieder verbunden (Verbindung Nr. {})", n + 1), n));
                self.last_sample_s = at_s;
            }
            (Some(true), false) => self.push(entry("down", "Verbindung verloren".into(), self.reconnects)),
            (None, false) => {}
            _ if connected && at_s - self.last_sample_s >= 30.0 => {
                self.last_sample_s = at_s;
                let r = rtt_ms.map(|r| format!("RTT {r:.0} ms, ")).unwrap_or_default();
                self.push(entry("sample", format!("{r}{bitrate_kbps:.0} kbit/s"), self.reconnects));
            }
            _ => {}
        }
        if self.connected.is_some() || connected {
            self.connected = Some(connected);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_reconnects_and_samples() {
        let mut l = ConnLog::default();
        l.observe(1.0, false, None, 0.0, None);
        assert!(l.entries.is_empty());
        l.observe(2.0, true, Some(12.0), 4000.0, Some(20.0));
        l.observe(10.0, true, Some(12.0), 4000.0, None);
        assert_eq!(l.entries.len(), 1, "keine Probe vor 30 s");
        l.observe(40.0, true, Some(15.0), 4100.0, Some(21.0));
        assert_eq!(l.entries.back().unwrap().kind, "sample");
        l.observe(50.0, false, None, 0.0, None);
        l.observe(60.0, true, Some(11.0), 3900.0, None);
        assert_eq!(l.reconnects, 1);
        let kinds: Vec<_> = l.entries.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["up", "sample", "down", "up"]);
        assert!(l.entries.back().unwrap().text.contains("Nr. 2"));
    }

    #[test]
    fn keeps_only_recent_entries() {
        let mut l = ConnLog::default();
        for i in 0..500 {
            l.observe(i as f64, i % 2 == 0, None, 0.0, None);
        }
        assert_eq!(l.entries.len(), KEEP);
    }
}
