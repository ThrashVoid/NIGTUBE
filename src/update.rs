//! Updates from inside the app. A small manifest on the download site names the newest
//! build, its installer and the installer's SHA-256. NIGTUBE checks it at start (and every
//! six hours), downloads the installer when asked, checks the hash, then runs the installer
//! silently: it replaces NIGTUBE in the folder it was installed to, keeps every setting and
//! download, and opens NIGTUBE again.
use crate::hold::Hold;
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
    /// Ed25519 over `signed_text`, in base64 (see scripts/sign-update.sh).
    #[serde(default)]
    pub signature: String,
}

/// The public half of the key updates are signed with, in base64, from `update-key.pub` when
/// NIGTUBE was built. Empty: updates aren't signed, and only the checksum is compared.
const KEY: &str = env!("NIGTUBE_UPDATE_KEY");

fn signed_text(release: &Release) -> String {
    format!("nigtube-update\n{}\n{}\n{}\n", release.build, release.url, release.sha256)
}

/// Whether `release` was signed by the holder of `key`; always, when there is no key.
fn trusted(release: &Release, key: &str) -> Result<(), String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    if key.trim().is_empty() { return Ok(()); }
    let wrong = "This update isn't signed by NIGTUBE's maker, so it won't be installed.";
    let key = STANDARD.decode(key.trim()).map_err(|_| wrong)?;
    let signature = STANDARD.decode(release.signature.trim()).map_err(|_| wrong)?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key).verify(signed_text(release).as_bytes(), &signature).map_err(|_| wrong.to_string())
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

pub fn state() -> State { STATE.hold().clone() }
fn set(state: State) { *STATE.hold() = state; }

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
        if !newer(&release.build, BUILD) { return Ok(None); }
        trusted(&release, KEY)?;
        Ok(Some(release))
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
    if let Err(e) = trusted(&release, KEY) { set(State::Failed(e)); return false; }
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
    fn only_signed_updates_pass_once_there_is_a_key() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use ring::signature::KeyPair;
        let pair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key = STANDARD.encode(pair.public_key().as_ref());
        let mut r = super::Release { build: "2027.1.1".into(), url: "/a.exe".into(), sha256: "ab".into(), notes: String::new(), size: 0, signature: String::new() };
        assert!(super::trusted(&r, "").is_ok(), "no key: as before");
        assert!(super::trusted(&r, &key).is_err(), "unsigned");
        r.signature = STANDARD.encode(pair.sign(super::signed_text(&r).as_bytes()));
        assert!(super::trusted(&r, &key).is_ok());
        r.sha256 = "ac".into();
        assert!(super::trusted(&r, &key).is_err(), "another installer under an old signature");
    }
    /// The signing script and this check agree on what is signed.
    #[test]
    #[ignore = "needs bash, python3 and openssl"]
    fn the_signing_script_makes_signatures_that_pass() {
        let dir = std::env::temp_dir().join(format!("nigtube-sign-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (private, public, manifest) = (dir.join("key.pem"), dir.join("key.pub"), dir.join("latest.json"));
        std::fs::write(&manifest, r#"{"build":"2027.1.1","url":"/download/NIGTUBE-Setup.exe","sha256":"ab","size":3,"notes":"Déjà vu"}"#).unwrap();
        let run = |args: &[&std::ffi::OsStr]| assert!(std::process::Command::new("bash").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/sign-update.sh")).args(args).env("UPDATE_KEY_PUB", &public).status().unwrap().success());
        run(&["new-key".as_ref(), private.as_ref()]);
        run(&["sign".as_ref(), private.as_ref(), manifest.as_ref()]);
        let release: super::Release = serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
        assert_eq!((release.notes.as_str(), release.size), ("Déjà vu", 3));
        super::trusted(&release, &std::fs::read_to_string(&public).unwrap()).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn ytdlp_updates_are_spaced_out() {
        assert!(super::ytdlp_due(None, 1_000_000, false));
        assert!(!super::ytdlp_due(Some(1_000_000), 1_000_000 + 3600, true));
        assert!(super::ytdlp_due(Some(1_000_000), 1_000_000 + 13 * 3600, true), "sooner when lookups fail");
        assert!(!super::ytdlp_due(Some(1_000_000), 1_000_000 + 13 * 3600, false));
        assert!(super::ytdlp_due(Some(1_000_000), 1_000_000 + 4 * 86400, false));
        assert!(super::ytdlp_due(Some(9_000_000), 1_000_000, false), "a clock that was set back");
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

/// Whether yt-dlp should look for its own update: every three days, or twice a day while it
/// can't find songs, which usually means YouTube changed something.
fn ytdlp_due(last: Option<u64>, now: u64, failing: bool) -> bool {
    let gap = if failing { 12 * 3600 } else { 3 * 86400 };
    last.is_none_or(|last| last > now || now - last >= gap)
}

/// Lets the bundled yt-dlp update itself, in the background. It gets the new version from its
/// makers' GitHub releases and checks it against their published checksums.
pub fn refresh_ytdlp(failing: bool) {
    static RUNNING: Mutex<()> = Mutex::new(());
    if !AUTO.load(std::sync::atomic::Ordering::Relaxed) { return; }
    let Some(mut command) = crate::native::bundled_ytdlp() else { return };
    std::thread::spawn(move || {
        let Ok(_running) = RUNNING.try_lock() else { return };
        let stamp = crate::native::data_dir().join("yt-dlp-checked.txt");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        if !ytdlp_due(std::fs::read_to_string(&stamp).ok().and_then(|s| s.trim().parse().ok()), now, failing) { return; }
        let _ = crate::store::write(&stamp, now.to_string().as_bytes());
        let done = command.args(["--ignore-config", "--update-to", "stable"]).stdin(std::process::Stdio::null()).output();
        crate::trace::log("yt-dlp.update", format_args!("{}", match &done { Ok(o) if o.status.success() => "checked".to_string(), Ok(o) => format!("failed: {}", o.status), Err(e) => e.to_string() }));
    });
}

/// Checks a few seconds after start, then every six hours, while `AUTO` is on.
pub fn start_checks(ctx: eframe::egui::Context) {
    if BUILD == "dev" { return; }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        loop {
            if AUTO.load(std::sync::atomic::Ordering::Relaxed) {
                check();
                ctx.request_repaint();
                refresh_ytdlp(false);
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
