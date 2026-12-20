//! Updates from inside the app. A small manifest on the download site names the newest
//! build, its installer and the installer's SHA-256. NIGTUBE checks it at start (and every
//! six hours), downloads the installer when asked, checks the hash, then runs the installer
//! silently: it replaces NIGTUBE in the folder it was installed to, keeps every setting and
//! download, and opens NIGTUBE again.
use serde::Deserialize;
use std::{io::{Read, Write}, path::PathBuf, sync::Mutex, time::Duration};

/// The manifest the download site publishes next to the installer.
pub const MANIFEST: &str = "https://nigtube.vercel.app/download/latest.json";
const SITE: &str = "https://nigtube.vercel.app";

/// This build's date-based number (e.g. 2026.12.21), set by the release build; "dev" otherwise.
pub const BUILD: &str = env!("NIGTUBE_BUILD");

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Release {
    pub build: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading(Release, f32),
    /// Downloaded and verified; the installer is starting and NIGTUBE is about to close.
    Installing(Release),
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

pub fn state() -> State { STATE.lock().unwrap().clone() }
fn set(state: State) { *STATE.lock().unwrap() = state; }

/// Build numbers as numbers, part by part: 2026.12.21 < 2026.12.21.2 < 2027.1.3.
fn parts(build: &str) -> Option<Vec<u64>> {
    let parts: Option<Vec<u64>> = build.trim().split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| !p.is_empty())
}

pub fn newer(candidate: &str, current: &str) -> bool {
    match (parts(candidate), parts(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder().https_only(true).connect_timeout(Duration::from_secs(8))
        .user_agent(format!("NIGTUBE/{BUILD}")).build().map_err(|e| e.to_string())
}

/// Checks the manifest. Leaves an update that is downloading or installing alone.
pub fn check() {
    if matches!(state(), State::Downloading(..) | State::Installing(_)) { return; }
    set(State::Checking);
    let result = (|| -> Result<Option<Release>, String> {
        let release: Release = client()?.get(format!("{MANIFEST}?from={BUILD}")).send().map_err(|e| e.to_string())?
            .error_for_status().map_err(|e| e.to_string())?.json().map_err(|e| e.to_string())?;
        Ok(newer(&release.build, BUILD).then_some(release))
    })();
    set(match result {
        Ok(Some(release)) => State::Available(release),
        Ok(None) => State::UpToDate,
        Err(e) => State::Failed(format!("Couldn't check for updates: {e}")),
    });
}

/// Downloads the installer, checks its SHA-256, starts it silently and returns true when
/// NIGTUBE should now close (the installer reopens it when done).
pub fn install(release: Release) -> bool {
    set(State::Downloading(release.clone(), 0.));
    match download(&release) {
        Ok(path) => match launch(&path) {
            Ok(()) => { set(State::Installing(release)); true }
            Err(e) => { set(State::Failed(format!("Couldn't start the installer: {e}"))); false }
        },
        Err(e) => { set(State::Failed(e)); false }
    }
}

fn download(release: &Release) -> Result<PathBuf, String> {
    use sha2::Digest;
    let url = if release.url.starts_with("https://") { release.url.clone() } else { format!("{SITE}{}", release.url) };
    let url = format!("{url}{}build={}", if url.contains('?') { '&' } else { '?' }, release.build);
    let dir = crate::native::data_dir().join("update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("NIGTUBE-Setup-{}.exe", release.build.replace(|c: char| !c.is_ascii_alphanumeric() && c != '.', "")));
    let mut response = client()?.get(&url).timeout(Duration::from_secs(600)).send().map_err(|e| format!("Download failed: {e}"))?
        .error_for_status().map_err(|e| format!("Download failed: {e}"))?;
    let total = response.content_length().filter(|n| *n > 0).unwrap_or(release.size.max(1));
    let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut hash = sha2::Sha256::new();
    let mut done = 0u64;
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let n = response.read(&mut buffer).map_err(|e| format!("Download interrupted: {e}"))?;
        if n == 0 { break; }
        file.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        hash.update(&buffer[..n]);
        done += n as u64;
        set(State::Downloading(release.clone(), (done as f32 / total as f32).min(1.)));
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    let got = format!("{:x}", hash.finalize());
    if !got.eq_ignore_ascii_case(release.sha256.trim()) {
        let _ = std::fs::remove_file(&path);
        return Err("The downloaded update didn't match its checksum, so it wasn't installed. Try again in a few minutes.".into());
    }
    Ok(path)
}

#[cfg(windows)]
fn launch(path: &std::path::Path) -> Result<(), String> {
    // /S: no pages. It installs to the folder recorded at the last install, closes NIGTUBE
    // if it is still open, and opens the new version when it finishes.
    std::process::Command::new(path).arg("/S").spawn().map(|_| ()).map_err(|e| e.to_string())
}
#[cfg(not(windows))]
fn launch(_: &std::path::Path) -> Result<(), String> { Err("Updates install on Windows only".into()) }

#[cfg(test)]
mod tests {
    #[test]
    fn builds_compare_as_numbers() {
        assert!(super::newer("2026.12.21", "2026.12.20"));
        assert!(super::newer("2026.12.21.2", "2026.12.21"));
        assert!(super::newer("2027.1.3", "2026.12.31"));
        assert!(!super::newer("2026.12.20", "2026.12.20"));
        assert!(!super::newer("2026.12.9", "2026.12.10"));
        assert!(!super::newer("2026.12.21", "dev"), "development builds never update");
        assert!(!super::newer("garbage", "2026.12.20"));
    }
    #[test]
    fn manifest_parses() {
        let r: super::Release = serde_json::from_str(r#"{"build":"2026.12.21","url":"/download/NIGTUBE-Setup.exe","sha256":"ab","notes":"Fixes"}"#).unwrap();
        assert_eq!(r.build, "2026.12.21");
        assert_eq!(r.size, 0);
    }
}

/// Whether the background check runs (the Settings switch).
pub static AUTO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Checks a few seconds after start, then every six hours, while `AUTO` is on.
pub fn start_checks(ctx: eframe::egui::Context) {
    if BUILD == "dev" { return; }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        loop {
            if AUTO.load(std::sync::atomic::Ordering::Relaxed) {
                check();
                ctx.request_repaint();
            }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}

#[cfg(test)]
mod live {
    /// Fetches the published manifest and downloads the installer it names, checking the hash.
    #[test]
    #[ignore = "needs the network and the live download site"]
    fn published_update_downloads_and_verifies() {
        let release: super::Release = super::client().unwrap().get(super::MANIFEST).send().unwrap().json().unwrap();
        let path = super::download(&release).expect("download and checksum");
        assert!(std::fs::metadata(&path).unwrap().len() > 1_000_000);
        let _ = std::fs::remove_file(path);
    }
}
