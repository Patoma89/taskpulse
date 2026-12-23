use std::sync::atomic::{AtomicBool, Ordering};

static USE_DECIMAL_BYTE_UNITS: AtomicBool = AtomicBool::new(false);

/// Enables SI decimal byte units (`1 MB = 1000 KB`) when `true`, or IEC binary (`1024`) when `false`.
pub fn set_decimal_byte_units(decimal: bool) {
    USE_DECIMAL_BYTE_UNITS.store(decimal, Ordering::Relaxed);
}

/// Returns whether SI decimal byte units (`1000`) are active.
pub fn is_decimal_byte_units() -> bool {
    USE_DECIMAL_BYTE_UNITS.load(Ordering::Relaxed)
}

/// Formats a byte count into human-readable IEC (1024) or SI decimal (1000) units,
/// promoting to the next unit when rounding would reach the boundary (`1024.0 MB` -> `1.00 GB`).
pub fn format_bytes(bytes: u64) -> String {
    let base = if is_decimal_byte_units() {
        1000.0
    } else {
        1024.0
    };
    let kb = base;
    let mb = kb * base;
    let gb = mb * base;
    let tb = gb * base;

    let b = bytes as f64;
    if b >= tb {
        format!("{:.2} TB", b / tb)
    } else if b / gb >= 1.0 || (b / mb) >= base - 0.05 {
        if b / gb >= base - 0.005 {
            format!("{:.2} TB", b / tb)
        } else {
            format!("{:.2} GB", b / gb)
        }
    } else if b / mb >= 1.0 || (b / kb) >= base - 0.5 {
        format!("{:.1} MB", b / mb)
    } else if b >= kb {
        format!("{:.0} KB", b / kb)
    } else {
        format!("{bytes} B")
    }
}

/// Formats a byte-per-second rate into human-readable units with rounding carry-over.
pub fn format_rate(bytes_per_sec: f64) -> String {
    let rate = bytes_per_sec.max(0.0);
    let base = if is_decimal_byte_units() {
        1000.0
    } else {
        1024.0
    };
    let kb = base;
    let mb = kb * base;
    let gb = mb * base;

    if rate >= gb || (rate / mb) >= base - 0.05 {
        format!("{:.2} GB/s", rate / gb)
    } else if rate >= mb || (rate / kb) >= base - 0.5 {
        format!("{:.1} MB/s", rate / mb)
    } else if rate >= kb {
        format!("{:.0} KB/s", rate / kb)
    } else {
        format!("{:.0} B/s", rate)
    }
}

/// Formats a byte-per-second rate in either bytes/s (`MB/s`) or bits/s (`Mbps`) with carry-over.
pub fn format_rate_unit(bytes_per_sec: f64, use_bits: bool) -> String {
    if !use_bits {
        return format_rate(bytes_per_sec);
    }
    let bps = (bytes_per_sec.max(0.0)) * 8.0;
    const KBPS: f64 = 1_000.0;
    const MBPS: f64 = 1_000_000.0;
    const GBPS: f64 = 1_000_000_000.0;
    if bps >= GBPS || (bps / MBPS) >= 999.95 {
        format!("{:.2} Gbps", bps / GBPS)
    } else if bps >= MBPS || (bps / KBPS) >= 999.5 {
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
        set_decimal_byte_units(false);
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_rate(1536.0), "2 KB/s");
        assert_eq!(format_rate_unit(125_000.0, true), "1.0 Mbps");
        assert_eq!(format_uptime(3661), "01:01:01");
        assert_eq!(format_uptime(90061), "1d 01:01:01");
    }

    #[test]
    fn formats_decimal_byte_units_when_enabled() {
        set_decimal_byte_units(true);
        assert!(is_decimal_byte_units());
        assert_eq!(format_bytes(1_500_000), "1.5 MB");
        assert_eq!(format_rate(2_500_000.0), "2.5 MB/s");
        set_decimal_byte_units(false);
        assert!(!is_decimal_byte_units());
        assert_eq!(format_bytes(1_048_576), "1.0 MB");
    }

    #[test]
    fn rounding_boundary_carries_to_next_unit() {
        set_decimal_byte_units(false);
        assert_eq!(format_bytes(1024 * 1024 * 1024 - 1), "1.00 GB");
        assert_eq!(format_rate_unit(999_999.0 / 8.0, true), "1.0 Mbps");
    }
}
