//! Keeps a note of what went wrong when part of SkewPlay panics, since a Windows app has no
//! console to print it to. The log stays on this computer.
use std::{io::Write, path::PathBuf};

const KEEP: u64 = 128 * 1024;

pub fn log_file() -> PathBuf { crate::native::data_dir().join("crash.log") }
fn marker() -> PathBuf { crate::native::data_dir().join("crashed") }

fn entry(when: u64, thread: &str, place: &str, message: &str, trace: &str) -> String {
    // What went wrong can quote an address with a key in it; the part after "?" is dropped.
    let message: String = message.split_inclusive(char::is_whitespace).map(|w| if w.contains("://") { w.split('?').next().unwrap_or(w) } else { w }).collect();
    format!("[{when}] build {} · thread {thread} · {place}\n{message}\n{trace}\n\n", crate::update::BUILD)
}

pub fn install() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("worker");
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let message = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let text = entry(when, name, &place, &message, &std::backtrace::Backtrace::force_capture().to_string());
        let path = log_file();
        let _ = std::fs::create_dir_all(crate::native::data_dir());
        // Starts over once it is long: the newest problem matters most.
        let fresh = std::fs::metadata(&path).is_ok_and(|m| m.len() > KEEP);
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).write(true).append(!fresh).truncate(fresh).open(&path) { let _ = file.write_all(text.as_bytes()); }
        // Only the window's own thread takes SkewPlay down with it.
        if name == "main" { let _ = std::fs::write(marker(), when.to_string()); }
    }));
}

/// Whether SkewPlay crashed the last time it was open. Asks once.
pub fn take_crashed() -> bool { std::fs::remove_file(marker()).is_ok() }

#[cfg(test)]
mod tests {
    #[test]
    fn entries_name_the_place_and_drop_address_keys() {
        let e = super::entry(5, "main", "src/a.rs:7", "bad https://x.com/v?sig=SECRET here", "");
        assert!(e.contains("src/a.rs:7") && e.contains("https://x.com/v"));
        assert!(!e.contains("SECRET"));
    }
}
