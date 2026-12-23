use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::HistoryProcessSnapshot;

const FLUSH_BATCH_SIZE: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryRecord {
    pub ts_secs: u64,
    pub cpu_pct: f32,
    pub mem_pct: f32,
    #[serde(default)]
    pub mem_used_bytes: u64,
    pub disk_io_bps: f64,
    #[serde(default)]
    pub disk_read_bps: f64,
    #[serde(default)]
    pub disk_write_bps: f64,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    #[serde(default)]
    pub gpu_util_pct: f32,
    pub gpu_vram_pct: f32,
    #[serde(default)]
    pub cpu_temp_c: Option<f32>,
    #[serde(default)]
    pub gpu_temp_c: Option<f32>,
    #[serde(default)]
    pub top_procs: Vec<HistoryProcessSnapshot>,
}

impl HistoryRecord {
    pub fn hms_label(&self) -> String {
        let day_secs = self.ts_secs % 86_400;
        let h = day_secs / 3600;
        let m = (day_secs % 3600) / 60;
        let s = day_secs % 60;
        format!("{h:02}:{m:02}:{s:02}")
    }

    pub fn date_hm_label(&self) -> String {
        let (_, m, d) = civil_from_days((self.ts_secs / 86_400) as i64);
        let day_secs = self.ts_secs % 86_400;
        let h = day_secs / 3600;
        let min = (day_secs % 3600) / 60;
        format!("{d:02}/{m:02}, {h:02}:{min:02}")
    }
}

pub fn history_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("RustyTasks").join("history")
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Converts Unix day count (days since 1970-01-01) to Gregorian `(year, month, day)`.
/// Howard Hinnant's civil-from-days algorithm (public domain).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

fn date_file_name(unix_secs: u64) -> String {
    let (y, m, d) = civil_from_days((unix_secs / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}.jsonl")
}

pub fn load_recent_history(capacity: usize) -> Vec<HistoryRecord> {
    load_recent_history_from_dir(&history_dir(), now_unix_secs(), capacity)
}

fn load_recent_history_from_dir(
    dir: &Path,
    now_secs: u64,
    capacity: usize,
) -> Vec<HistoryRecord> {
    if capacity == 0 {
        return Vec::new();
    }
    let yesterday_secs = now_secs.saturating_sub(86_400);
    let files = [
        dir.join(date_file_name(yesterday_secs)),
        dir.join(date_file_name(now_secs)),
    ];
    let mut records = Vec::new();
    for path in files {
        let Ok(file) = fs::File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        for line in reader.lines() {
            let Ok(line) = line else {
                continue;
            };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(rec) = serde_json::from_str::<HistoryRecord>(trimmed) {
                records.push(rec);
            }
        }
    }
    if records.len() > capacity {
        records.drain(0..records.len() - capacity);
    }
    records
}

fn append_batch_to_dir(dir: &Path, batch: &[HistoryRecord]) {
    if batch.is_empty() {
        return;
    }
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let mut current_name: Option<String> = None;
    let mut file: Option<fs::File> = None;

    for rec in batch {
        let name = date_file_name(rec.ts_secs);
        if current_name.as_deref() != Some(name.as_str()) {
            if let Some(ref mut f) = file {
                let _ = f.flush();
            }
            file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(&name))
                .ok();
            current_name = Some(name);
        }
        if let Some(ref mut f) = file
            && let Ok(json) = serde_json::to_string(rec)
        {
            let _ = writeln!(f, "{json}");
        }
    }
    if let Some(ref mut f) = file {
        let _ = f.flush();
    }
}

pub struct HistoryWriter {
    tx: Option<Sender<HistoryRecord>>,
    handle: Option<thread::JoinHandle<()>>,
}

impl HistoryWriter {
    pub fn new() -> Self {
        Self::with_dir(history_dir())
    }

    pub fn with_dir(dir: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<HistoryRecord>();
        let handle = thread::Builder::new()
            .name("taskpulse-history-writer".to_string())
            .spawn(move || {
                let mut buf = Vec::with_capacity(FLUSH_BATCH_SIZE);
                while let Ok(rec) = rx.recv() {
                    buf.push(rec);
                    while buf.len() < FLUSH_BATCH_SIZE {
                        match rx.try_recv() {
                            Ok(next) => buf.push(next),
                            Err(_) => break,
                        }
                    }
                    if buf.len() >= FLUSH_BATCH_SIZE {
                        append_batch_to_dir(&dir, &buf);
                        buf.clear();
                    }
                }
                if !buf.is_empty() {
                    append_batch_to_dir(&dir, &buf);
                }
            })
            .ok();

        Self {
            tx: Some(tx),
            handle,
        }
    }

    pub fn push(&self, rec: HistoryRecord) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(rec);
        }
    }
}

impl Default for HistoryWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for HistoryWriter {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SignatureStatus;

    #[test]
    fn write_and_read_history_records_in_dir() {
        let tmp = std::env::temp_dir().join(format!(
            "rustytasks_hist_test_{}_{}",
            std::process::id(),
            now_unix_secs()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let ts = now_unix_secs();

        {
            let writer = HistoryWriter::with_dir(tmp.clone());
            for i in 0..3u64 {
                writer.push(HistoryRecord {
                    ts_secs: ts + i,
                    cpu_pct: 12.5 + i as f32,
                    mem_pct: 48.0,
                    mem_used_bytes: 4_000_000_000,
                    disk_io_bps: 1024.0 * i as f64,
                    disk_read_bps: 512.0,
                    disk_write_bps: 512.0,
                    net_rx_bps: 200.0,
                    net_tx_bps: 100.0,
                    gpu_util_pct: 9.0,
                    gpu_vram_pct: 22.0,
                    cpu_temp_c: Some(55.0),
                    gpu_temp_c: Some(46.0),
                    top_procs: vec![HistoryProcessSnapshot {
                        pid: 42,
                        name: "demo.exe".to_string(),
                        exe_path: None,
                        cpu_percent: 4.5,
                        memory_bytes: 123_456,
                        disk_bytes_per_sec: 10.0,
                        status: "En ejecución".to_string(),
                        is_32bit: true,
                        signature_status: SignatureStatus::Unsigned,
                    }],
                });
            }
        }

        // Inject a malformed line to verify graceful skipping.
        let path = tmp.join(date_file_name(ts));
        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(f, "{{corrupt-json-line").unwrap();

        let loaded = load_recent_history_from_dir(&tmp, ts + 5, 10);
        let _ = fs::remove_dir_all(&tmp);

        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded[0].cpu_pct, 12.5);
        assert!(loaded[2].top_procs[0].is_32bit);
        assert_eq!(
            loaded[2].top_procs[0].signature_status,
            SignatureStatus::Unsigned
        );
    }
}
