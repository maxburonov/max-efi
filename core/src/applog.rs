//! Max EFI's own journal: every scan, build, stick write and error, so a problem can be looked
//! at (and fixed) later. %LOCALAPPDATA%\MaxEFI Logs\maxefi.log, the previous one kept as maxefi.1.log.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());
const MAX: u64 = 2 << 20;

/// Separate from the download cache, so "clear cache" keeps the journal.
pub fn dir() -> PathBuf {
    if let Ok(p) = std::env::var("MAXEFI_LOGS") { return p.into(); }
    dirs::data_local_dir().unwrap_or_else(|| ".".into()).join("MaxEFI Logs")
}
pub fn path() -> PathBuf { dir().join("maxefi.log") }

fn now() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // UTC, YYYY-MM-DD HH:MM:SS (no extra crate)
    let (days, rem) = (s / 86400, s % 86400);
    let (y, m, d) = civil(days as i64);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}Z", y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// Append one entry. `what` is a short tag such as "scan", "build", "usb", "error".
pub fn write(what: &str, text: &str) {
    let _g = LOCK.lock();
    let p = path();
    let _ = std::fs::create_dir_all(dir());
    if p.metadata().map(|m| m.len() > MAX).unwrap_or(false) { let _ = std::fs::rename(&p, dir().join("maxefi.1.log")); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        for (i, line) in text.lines().enumerate() {
            let _ = writeln!(f, "{} [{}] {}{}", now(), what, if i > 0 { "  " } else { "" }, line);
        }
    }
}

/// The last `n` lines.
pub fn tail(n: usize) -> String {
    let t = std::fs::read_to_string(path()).unwrap_or_default();
    let lines: Vec<&str> = t.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() { assert_eq!(super::civil(20817), (2026, 12, 30)); }
}
