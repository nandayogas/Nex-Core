//! Pembacaan sumber daya perangkat yang nyata (Phase 8).
//! Sumber: /proc/meminfo dan /proc/stat. Jika file tidak bisa dibaca, nilainya kosong (None),
//! bukan angka tiruan.

use std::{path::Path, sync::Mutex};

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

/// Baterai dan suhu nyata dari sysfs. Kolom kosong jika Android tidak mengizinkan pembacaannya.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Power {
    pub battery_percent: Option<u8>,
    pub charging: Option<bool>,
    /// Suhu tertinggi dari semua thermal zone, dalam derajat Celsius.
    pub temp_c: Option<f32>,
}

/// Pembacaan /proc/stat sebelumnya, dipakai untuk menghitung persen CPU antar-pembacaan.
static LAST_CPU: Mutex<Option<(u64, u64)>> = Mutex::new(None);

fn read_file(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn read_path(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Kapasitas baterai dalam persen, dari isi file `capacity`.
pub fn parse_capacity(text: &str) -> Option<u8> {
    let v: u8 = text.trim().parse().ok()?;
    (v <= 100).then_some(v)
}

/// Status pengisian dari isi file `status` baterai.
pub fn parse_charging(text: &str) -> Option<bool> {
    match text.trim() {
        "Charging" | "Full" => Some(true),
        "Discharging" | "Not charging" => Some(false),
        _ => None,
    }
}

/// Suhu dalam millidegree Celsius (format sysfs) menjadi derajat Celsius.
pub fn parse_temp_millic(text: &str) -> Option<f32> {
    let v: i64 = text.trim().parse().ok()?;
    let c = v as f32 / 1000.0;
    (-40.0..=150.0).contains(&c).then_some(c)
}

/// Baterai dan suhu yang dikirim dari Android lewat JNI (`nativeSetDevicePower`).
/// Dipakai sebagai cadangan hanya untuk kolom yang tidak bisa dibaca dari sysfs.
static ANDROID_POWER: Mutex<Power> = Mutex::new(Power {
    battery_percent: None,
    charging: None,
    temp_c: None,
});

/// Menyimpan nilai daya dari Android. Dipanggil dari sisi JNI.
pub fn set_android_power(battery_percent: Option<u8>, charging: Option<bool>, temp_c: Option<f32>) {
    let mut g = ANDROID_POWER.lock().unwrap_or_else(|e| e.into_inner());
    *g = Power {
        battery_percent,
        charging,
        temp_c,
    };
}

/// Nilai baterai dari Android: di luar 0..=100 dianggap tidak diketahui.
pub fn android_battery(value: i32) -> Option<u8> {
    u8::try_from(value).ok().filter(|v| *v <= 100)
}

/// Nilai suhu dari Android: NaN atau di luar -40..=150 dianggap tidak diketahui.
pub fn android_temp(value: f32) -> Option<f32> {
    (value.is_finite() && (-40.0..=150.0).contains(&value)).then_some(value)
}

/// Mengisi kolom yang kosong di `sys` dengan nilai dari `pushed`. Nilai sysfs selalu diutamakan.
pub fn merge_power(sys: Power, pushed: Power) -> Power {
    Power {
        battery_percent: sys.battery_percent.or(pushed.battery_percent),
        charging: sys.charging.or(pushed.charging),
        temp_c: sys.temp_c.or(pushed.temp_c),
    }
}

/// Baterai dan suhu terbaik yang tersedia: sysfs dulu, lalu nilai dari Android untuk kolom yang kosong.
pub fn sample_power() -> Power {
    let pushed = *ANDROID_POWER.lock().unwrap_or_else(|e| e.into_inner());
    merge_power(sample_sysfs_power(), pushed)
}

/// Membaca baterai dari /sys/class/power_supply dan suhu tertinggi dari /sys/class/thermal.
fn sample_sysfs_power() -> Power {
    let mut p = Power::default();
    if let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") {
        for entry in dir.flatten() {
            let path = entry.path();
            let is_battery = read_path(&path.join("type")).map_or(false, |t| t.trim() == "Battery");
            if !is_battery || p.battery_percent.is_some() {
                continue;
            }
            p.battery_percent = read_path(&path.join("capacity")).and_then(|t| parse_capacity(&t));
            p.charging = read_path(&path.join("status")).and_then(|t| parse_charging(&t));
        }
    }
    p.temp_c = std::fs::read_dir("/sys/class/thermal")
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("thermal_zone"))
        .filter_map(|e| read_path(&e.path().join("temp")).and_then(|t| parse_temp_millic(&t)))
        .fold(None, |max: Option<f32>, t| Some(max.map_or(t, |m| m.max(t))));
    p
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

/// Mode operasi server, dari kondisi perangkat nyata.
/// `normal`: semua baik. `saving`: pengecekan dan riwayat diperjarang. `critical`: pengecekan dibatasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Normal,
    Saving,
    Critical,
}

const TEMP_SAVING_C: f32 = 42.0;
const TEMP_CRITICAL_C: f32 = 45.0;
const BATTERY_SAVING_PCT: u8 = 20;
const BATTERY_CRITICAL_PCT: u8 = 5;

/// Menentukan mode dari tekanan RAM/CPU, suhu, dan baterai (hanya saat tidak dicas).
/// Data yang tidak ada tidak memicu mode hemat atau kritis.
pub fn decide_mode(res: &Resources, power: &Power) -> Mode {
    let battery = power
        .battery_percent
        .filter(|_| power.charging == Some(false));
    if res.pressure == Pressure::Critical
        || power.temp_c.map_or(false, |t| t >= TEMP_CRITICAL_C)
        || battery.map_or(false, |b| b <= BATTERY_CRITICAL_PCT)
    {
        return Mode::Critical;
    }
    if res.pressure == Pressure::Low
        || power.temp_c.map_or(false, |t| t >= TEMP_SAVING_C)
        || battery.map_or(false, |b| b <= BATTERY_SAVING_PCT)
    {
        return Mode::Saving;
    }
    Mode::Normal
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

    #[test]
    fn parses_capacity_within_range() {
        assert_eq!(parse_capacity("87\n"), Some(87));
        assert_eq!(parse_capacity("100"), Some(100));
        assert_eq!(parse_capacity("101"), None);
        assert_eq!(parse_capacity("abc"), None);
    }

    #[test]
    fn parses_charging_status() {
        assert_eq!(parse_charging("Charging\n"), Some(true));
        assert_eq!(parse_charging("Full"), Some(true));
        assert_eq!(parse_charging("Discharging"), Some(false));
        assert_eq!(parse_charging("Unknown"), None);
    }

    fn res(pressure: Pressure) -> Resources {
        Resources {
            ram_total_mb: None,
            ram_available_mb: None,
            cpu_percent: None,
            pressure,
        }
    }

    #[test]
    fn mode_follows_conditions() {
        let none = Power::default();
        assert_eq!(decide_mode(&res(Pressure::Normal), &none), Mode::Normal);
        assert_eq!(decide_mode(&res(Pressure::Low), &none), Mode::Saving);
        assert_eq!(decide_mode(&res(Pressure::Critical), &none), Mode::Critical);

        let hot = Power { temp_c: Some(43.0), ..Power::default() };
        assert_eq!(decide_mode(&res(Pressure::Normal), &hot), Mode::Saving);
        let very_hot = Power { temp_c: Some(46.0), ..Power::default() };
        assert_eq!(decide_mode(&res(Pressure::Normal), &very_hot), Mode::Critical);

        let low_batt = Power {
            battery_percent: Some(15),
            charging: Some(false),
            ..Power::default()
        };
        assert_eq!(decide_mode(&res(Pressure::Normal), &low_batt), Mode::Saving);
        let charging = Power { charging: Some(true), ..low_batt };
        assert_eq!(decide_mode(&res(Pressure::Normal), &charging), Mode::Normal);
        let empty = Power {
            battery_percent: Some(4),
            charging: Some(false),
            ..Power::default()
        };
        assert_eq!(decide_mode(&res(Pressure::Normal), &empty), Mode::Critical);
    }

    #[test]
    fn merge_prefers_sysfs_and_fills_gaps() {
        let sys = Power {
            battery_percent: None,
            charging: None,
            temp_c: Some(30.0),
        };
        let pushed = Power {
            battery_percent: Some(80),
            charging: Some(true),
            temp_c: Some(35.0),
        };
        let m = merge_power(sys, pushed);
        assert_eq!(m.battery_percent, Some(80));
        assert_eq!(m.charging, Some(true));
        assert_eq!(m.temp_c, Some(30.0));
    }

    #[test]
    fn android_values_are_validated() {
        assert_eq!(android_battery(-1), None);
        assert_eq!(android_battery(101), None);
        assert_eq!(android_battery(64), Some(64));
        assert_eq!(android_temp(f32::NAN), None);
        assert_eq!(android_temp(200.0), None);
        assert_eq!(android_temp(36.5), Some(36.5));
    }

    #[test]
    fn parses_millidegree_temperature() {
        assert_eq!(parse_temp_millic("38500\n"), Some(38.5));
        assert_eq!(parse_temp_millic("-1000"), Some(-1.0));
        assert_eq!(parse_temp_millic("999999"), None);
        assert_eq!(parse_temp_millic("x"), None);
    }
}
