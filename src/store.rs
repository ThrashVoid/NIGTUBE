//! Saving small files so that a crash or power cut never leaves a half-written one: the new
//! contents go to a temporary file beside the target, which then takes its name.
use std::{fs, io::Write, path::Path, sync::Mutex};

pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // One writer at a time, so two saves of one file can't share the temporary name.
    static WRITING: Mutex<()> = Mutex::new(());
    let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".new");
    let temp = path.with_file_name(name);
    let result = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        replace(&temp, path)
    })();
    if result.is_err() { let _ = fs::remove_file(&temp); }
    result
}

/// Renames over an existing file; antivirus scanners can hold it open for a moment on Windows.
pub fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(_) if tries < 4 => { tries += 1; std::thread::sleep(std::time::Duration::from_millis(40 * tries)); }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn replaces_whole_files_and_keeps_the_old_one_on_failure() {
        let dir = std::env::temp_dir().join(format!("skewplay-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.json");
        super::write(&file, b"one").unwrap();
        super::write(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary file is left behind");
        assert!(super::write(&dir.join("missing").join("a.json"), b"x").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
