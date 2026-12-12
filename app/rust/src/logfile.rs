//! The app's own log file on a phone: what goes to logcat, kept in the app's folder too, so that the person can send
//! it from the app's settings without a cable or developer options. `dsip.log`, at most [`MAX_BYTES`]; the one before
//! is kept as `dsip.old.log`. A Windows desktop has its own (`%LOCALAPPDATA%\dsip\dsip.log`, `api/app.rs`).
//!
//! Spec: none (infrastructure).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The file's name in the app's folder, and the name the one before it is kept under.
pub(crate) const NAME: &str = "dsip.log";
pub(crate) const OLD: &str = "dsip.old.log";

/// The size past which the file is set aside and a new one begun: with the one before, about a megabyte is kept.
const MAX_BYTES: u64 = 512 * 1024;

struct Sink {
    dir: PathBuf,
    file: File,
    size: u64,
}

static SINK: Mutex<Option<Sink>> = Mutex::new(None);

/// Keep the log in `dir` from now on, after what the file there holds. The first call decides; a folder that cannot
/// be written leaves the log where it was (logcat).
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
pub(crate) fn open(dir: &Path) {
    let mut sink = SINK.lock().unwrap_or_else(|e| e.into_inner());
    if sink.is_some() {
        return;
    }
    let _ = std::fs::create_dir_all(dir);
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(dir.join(NAME)) {
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        *sink = Some(Sink { dir: dir.to_path_buf(), file, size });
    }
}

/// One line for the file, with the time it was written (UTC). Nothing without [`open`].
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
pub(crate) fn line(text: &str) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut sink = SINK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = sink.as_mut() else { return };
    if s.size > MAX_BYTES {
        let _ = std::fs::rename(s.dir.join(NAME), s.dir.join(OLD));
        match File::create(s.dir.join(NAME)) {
            Ok(file) => (s.file, s.size) = (file, 0),
            Err(_) => return,
        }
    }
    let entry = format!("{} {text}\n", stamp(now));
    if s.file.write_all(entry.as_bytes()).is_ok() {
        s.size += entry.len() as u64;
    }
}

/// `secs` since 1970 as `2026-12-12T18:22:38Z`.
fn stamp(secs: u64) -> String {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3_600, rest % 3_600 / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_stamped_as_its_utc_date_and_time() {
        assert_eq!(stamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(stamp(1_797_099_758), "2026-12-12T18:22:38Z");
        assert_eq!(stamp(1_709_251_199), "2024-02-29T23:59:59Z");
    }

    #[test]
    fn lines_are_kept_with_their_time_and_a_full_file_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("dsip-logfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        line("before the folder is known: nowhere");
        open(&dir);
        line("INFO dsip_app: one");
        let text = std::fs::read_to_string(dir.join(NAME)).unwrap();
        assert!(text.ends_with("Z INFO dsip_app: one\n") && text.lines().count() == 1, "{text}");
        // past the size kept, the file is set aside and a new one begun with the next line
        let long = "x".repeat(1024);
        for _ in 0..=MAX_BYTES / 1024 {
            line(&long);
        }
        line("INFO dsip_app: two");
        assert!(std::fs::metadata(dir.join(OLD)).unwrap().len() > MAX_BYTES);
        let text = std::fs::read_to_string(dir.join(NAME)).unwrap();
        assert!(text.ends_with("Z INFO dsip_app: two\n") && (text.len() as u64) < MAX_BYTES / 8, "{}", text.len());
    }
}
