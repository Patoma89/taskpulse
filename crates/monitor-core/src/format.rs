/// Formats a byte count into human-readable IEC/decimal units.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Formats a byte-per-second rate into human-readable units.
pub fn format_rate(bytes_per_sec: f64) -> String {
    let rate = bytes_per_sec.max(0.0);
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    if rate >= GB {
        format!("{:.2} GB/s", rate / GB)
    } else if rate >= MB {
        format!("{:.1} MB/s", rate / MB)
    } else if rate >= KB {
        format!("{:.0} KB/s", rate / KB)
    } else {
        format!("{:.0} B/s", rate)
    }
}

/// Formats a byte-per-second rate in either bytes/s (`MB/s`) or bits/s (`Mbps`).
pub fn format_rate_unit(bytes_per_sec: f64, use_bits: bool) -> String {
    if !use_bits {
        return format_rate(bytes_per_sec);
    }
    let bps = (bytes_per_sec.max(0.0)) * 8.0;
    const KBPS: f64 = 1_000.0;
    const MBPS: f64 = 1_000_000.0;
    const GBPS: f64 = 1_000_000_000.0;
    if bps >= GBPS {
        format!("{:.2} Gbps", bps / GBPS)
    } else if bps >= MBPS {
        format!("{:.1} Mbps", bps / MBPS)
    } else if bps >= KBPS {
        format!("{:.0} Kbps", bps / KBPS)
    } else {
        format!("{:.0} bps", bps)
    }
}

pub fn format_percent(pct: f32) -> String {
    format!("{:.1}%", pct.clamp(0.0, 100.0))
}

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    let s = secs % 60;
    if days > 0 {
        format!("{days}d {hours:02}:{mins:02}:{s:02}")
    } else {
        format!("{hours:02}:{mins:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes_and_rates() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_rate(1536.0), "2 KB/s");
        assert_eq!(format_rate_unit(125_000.0, true), "1.0 Mbps");
        assert_eq!(format_uptime(3661), "01:01:01");
        assert_eq!(format_uptime(90061), "1d 01:01:01");
    }
}
