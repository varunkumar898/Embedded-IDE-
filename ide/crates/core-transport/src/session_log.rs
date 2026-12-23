//! Structured hardware session logger.
//!
//! Maintains a persistent timestamped session log under `logs/session_<timestamp>.log`.
//! Captures all physical hardware operations (probe enumeration, WinUSB open, IDCODE read,
//! flash operations, debug core halt/step/resume, and serial connect/disconnect).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;

static LOGGER_INITIALIZED: AtomicBool = AtomicBool::new(false);
static ACTIVE_LOG_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Format epoch timestamp as ISO-8601 UTC string
pub fn format_timestamp(secs: u64, millis: u32) -> String {
    let days = secs / 86400;
    let day_secs = secs % 86400;
    let hours = day_secs / 3600;
    let mins = (day_secs % 3600) / 60;
    let s = day_secs % 60;

    // Howard Hinnant civil calendar algorithm (verified against Gregorian calendar)
    let z = (days as i64) + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = (z - era * 146097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = if m <= 2 { y + 1 } else { y };

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year, m, d, hours, mins, s, millis
    )
}

/// Format current system time as ISO-8601 UTC string
pub fn current_iso_timestamp() -> String {
    let now = SystemTime::now();
    let duration = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    format_timestamp(duration.as_secs(), duration.subsec_millis())
}

/// Initialize the session logger with a target directory (defaults to "logs")
pub fn init_session_logger<P: AsRef<Path>>(base_dir: P) -> PathBuf {
    let logs_dir = base_dir.as_ref().join("logs");
    let _ = fs::create_dir_all(&logs_dir);

    let ts = current_iso_timestamp().replace([':', '-', '.'], "");
    let filename = format!("session_{}.log", &ts[..15]);
    let file_path = logs_dir.join(filename);

    if let Ok(mut lock) = ACTIVE_LOG_FILE.lock() {
        *lock = Some(file_path.clone());
    }
    LOGGER_INITIALIZED.store(true, Ordering::SeqCst);

    log_hardware_event(
        "SESSION",
        "START",
        &format!(
            "Embedded IDE Session Log initialized at {}",
            file_path.display()
        ),
    );
    file_path
}

/// Retrieve the active log file path, if initialized
pub fn get_active_log_file() -> Option<PathBuf> {
    ACTIVE_LOG_FILE.lock().ok().and_then(|lock| lock.clone())
}

/// Record a hardware event to the active session log file
pub fn log_hardware_event(subsystem: &str, action: &str, details: &str) {
    let ts = current_iso_timestamp();
    let log_line = format!("[{}] [{}] [{}] {}\n", ts, subsystem, action, details);

    let target_path = {
        let lock = ACTIVE_LOG_FILE.lock().ok();
        lock.and_then(|l| l.clone())
            .unwrap_or_else(|| PathBuf::from("logs").join("session.log"))
    };

    if let Some(parent) = target_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&target_path)
    {
        let _ = file.write_all(log_line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_structured_session_logger() {
        let tmp = std::env::temp_dir().join("embedded_ide_test_logs");
        let path = init_session_logger(&tmp);
        assert!(path.exists());

        log_hardware_event("PROBE", "OPEN", "ST-LINK V2 opened on WinUSB interface 0");
        log_hardware_event(
            "SWD",
            "IDCODE_READ",
            "DBGMCU_IDCODE: 0x10006410, DEV_ID: 0x410",
        );
        log_hardware_event("DEBUG", "HALT", "Core halted at PC 0x08000100");

        let content = fs::read_to_string(&path).expect("log read ok");
        assert!(content.contains("[PROBE] [OPEN]"));
        assert!(content.contains("[SWD] [IDCODE_READ]"));
        assert!(content.contains("[DEBUG] [HALT]"));
        assert!(content.contains("DEV_ID: 0x410"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_civil_calendar_algorithm() {
        // 1970-01-01 00:00:00.000 UTC
        assert_eq!(format_timestamp(0, 0), "1970-01-01T00:00:00.000Z");

        // 2000-02-29 12:30:45.123 UTC (leap year)
        // 951827445 = 11016 days * 86400 + 12 * 3600 + 30 * 60 + 45
        assert_eq!(format_timestamp(951827445, 123), "2000-02-29T12:30:45.123Z");

        // 2024-02-29 00:00:00.000 UTC (leap year)
        // 1709164800
        assert_eq!(format_timestamp(1709164800, 0), "2024-02-29T00:00:00.000Z");

        // 2026-11-19 15:26:00.500 UTC (today's actual date)
        // Days from 1970-01-01 to 2026-11-19: 20776 * 86400 + 15 * 3600 + 26 * 60 = 1795101960
        assert_eq!(
            format_timestamp(1795101960, 500),
            "2026-11-19T15:26:00.500Z"
        );

        // Verify current_iso_timestamp produces a valid ISO-8601 UTC timestamp
        let now = current_iso_timestamp();
        assert_eq!(
            now.len(),
            24,
            "Expected YYYY-MM-DDTHH:MM:SS.mmmZ, got {}",
            now
        );
        assert_eq!(&now[4..5], "-");
        assert_eq!(&now[7..8], "-");
        assert_eq!(&now[10..11], "T");
        assert_eq!(&now[13..14], ":");
        assert_eq!(&now[16..17], ":");
        assert_eq!(&now[19..20], ".");
        assert!(now.ends_with('Z'));
        let year: u32 = now[0..4].parse().unwrap();
        let month: u32 = now[5..7].parse().unwrap();
        let day: u32 = now[8..10].parse().unwrap();
        assert!(year >= 2024);
        assert!((1..=12).contains(&month));
        assert!((1..=31).contains(&day));
    }
}
