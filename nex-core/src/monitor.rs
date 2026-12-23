//! Pembacaan sumber daya perangkat yang nyata (Phase 8).
//! Sumber: /proc/meminfo dan /proc/stat. Jika file tidak bisa dibaca, nilainya kosong (None),
//! bukan angka tiruan.

use std::sync::Mutex;

use serde::Serialize;

/// Ambang RAM tersedia, dalam persen dari total RAM.
const RAM_LOW_PCT: u64 = 15;
const RAM_CRITICAL_PCT: u64 = 5;
/// Ambang CPU, dalam persen.
const CPU_LOW: f32 = 85.0;
const CPU_CRITICAL: f32 = 95.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Pressure {
    Normal,
    Low,
    Critical,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resources {
    pub ram_total_mb: Option<u64>,
    pub ram_available_mb: Option<u64>,
    pub cpu_percent: Option<f32>,
    pub pressure: Pressure,
}

/// Pembacaan /proc/stat sebelumnya, dipakai untuk menghitung persen CPU antar-pembacaan.
static LAST_CPU: Mutex<Option<(u64, u64)>> = Mutex::new(None);

fn read_file(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Parse /proc/meminfo. Mengembalikan (total_kb, available_kb).
pub fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
    let mut total: Option<u64> = None;
    let mut avail: Option<u64> = None;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("MemTotal:") => total = parts.next().and_then(|v| v.parse().ok()),
            Some("MemAvailable:") => avail = parts.next().and_then(|v| v.parse().ok()),
            _ => {}
        }
    }
    Some((total?, avail?))
}

/// Parse baris `cpu ` di /proc/stat. Mengembalikan (idle_termasuk_iowait, total) dalam jiffies.
pub fn parse_cpu_stat(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let vals: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .map(|v| v.parse::<u64>().ok())
        .collect::<Option<Vec<u64>>>()?;
    if vals.len() < 4 {
        return None;
    }
    let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
    let total: u64 = vals.iter().take(8).sum();
    Some((idle, total))
}

/// Persen CPU sibuk di antara dua pembacaan. None jika tidak ada waktu yang berlalu.
pub fn cpu_percent_from(prev: (u64, u64), cur: (u64, u64)) -> Option<f32> {
    let total_d = cur.1.checked_sub(prev.1)?;
    let idle_d = cur.0.checked_sub(prev.0)?;
    if total_d == 0 {
        return None;
    }
    let busy = total_d.saturating_sub(idle_d);
    Some(100.0 * busy as f32 / total_d as f32)
}

/// Menentukan tingkat tekanan. Data yang tidak ada tidak dianggap sebagai tekanan.
pub fn classify(total_kb: Option<u64>, avail_kb: Option<u64>, cpu: Option<f32>) -> Pressure {
    let ram_pct = match (total_kb, avail_kb) {
        (Some(t), Some(a)) if t > 0 => Some(a * 100 / t),
        _ => None,
    };
    let critical = ram_pct.map_or(false, |p| p < RAM_CRITICAL_PCT)
        || cpu.map_or(false, |c| c >= CPU_CRITICAL);
    if critical {
        return Pressure::Critical;
    }
    let low = ram_pct.map_or(false, |p| p < RAM_LOW_PCT) || cpu.map_or(false, |c| c >= CPU_LOW);
    if low {
        Pressure::Low
    } else {
        Pressure::Normal
    }
}

/// Membaca kondisi perangkat sekarang. Persen CPU dihitung dari selisih dengan pembacaan
/// sebelumnya, jadi pembacaan pertama selalu kosong.
pub fn sample() -> Resources {
    let mem = read_file("/proc/meminfo").and_then(|t| parse_meminfo(&t));
    let cpu_now = read_file("/proc/stat").and_then(|t| parse_cpu_stat(&t));
    let cpu_percent = cpu_now.and_then(|now| {
        let mut last = LAST_CPU.lock().unwrap_or_else(|e| e.into_inner());
        let prev = last.replace(now);
        prev.and_then(|p| cpu_percent_from(p, now))
    });
    let pressure = classify(mem.map(|m| m.0), mem.map(|m| m.1), cpu_percent);
    Resources {
        ram_total_mb: mem.map(|m| m.0 / 1024),
        ram_available_mb: mem.map(|m| m.1 / 1024),
        cpu_percent,
        pressure,
    }
}

/// `true` hanya jika RAM tersedia sudah di bawah ambang kritis.
/// Sengaja tidak memakai CPU: CPU bisa sibuk sesaat tanpa menandakan masalah.
pub fn ram_critical() -> bool {
    read_file("/proc/meminfo")
        .and_then(|t| parse_meminfo(&t))
        .map_or(false, |(t, a)| t > 0 && a * 100 / t < RAM_CRITICAL_PCT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_meminfo() {
        let s = "MemTotal:       8000000 kB\nMemFree:  100 kB\nMemAvailable:    2000000 kB\n";
        assert_eq!(parse_meminfo(s), Some((8000000, 2000000)));
    }

    #[test]
    fn missing_meminfo_field_is_none() {
        assert_eq!(parse_meminfo("MemTotal: 10 kB\n"), None);
    }

    #[test]
    fn parses_cpu_stat_first_line() {
        let s = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3 4\n";
        assert_eq!(parse_cpu_stat(s), Some((850, 1000)));
    }

    #[test]
    fn cpu_percent_from_delta() {
        assert_eq!(cpu_percent_from((850, 1000), (900, 1200)), Some(75.0));
        assert_eq!(cpu_percent_from((850, 1000), (850, 1000)), None);
    }

    #[test]
    fn classify_thresholds() {
        assert_eq!(classify(Some(100), Some(50), None), Pressure::Normal);
        assert_eq!(classify(Some(100), Some(10), None), Pressure::Low);
        assert_eq!(classify(Some(100), Some(4), None), Pressure::Critical);
        assert_eq!(classify(Some(100), Some(50), Some(96.0)), Pressure::Critical);
        assert_eq!(classify(None, None, None), Pressure::Normal);
    }
}
