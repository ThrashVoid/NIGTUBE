//! Keeps yt-dlp, the program that finds songs when the direct lookup can't, up to date without
//! an app update: YouTube changes often, and an old yt-dlp stops working. (The unpacked yt-dlp
//! SkewPlay comes with starts fastest, but can't update itself.)
//!
//! New versions come from yt-dlp's own GitHub releases, are compared with the checksums
//! published there, and are tried once before they are used. They live in the data folder, next
//! to the bundled one, which stays as the fallback.
use std::{fs, io::Read, path::{Path, PathBuf}, sync::Mutex, time::Duration};

const RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases";
const PACKAGE: &str = "yt-dlp_win.zip";
/// The package is about 20 MB; anything far larger isn't it.
const MOST: u64 = 200 * 1024 * 1024;

fn folder() -> PathBuf { crate::native::data_dir().join("yt-dlp") }

/// "2026.12.20" as numbers; anything else is not a version.
fn version(name: &str) -> Option<Vec<u32>> {
    let parts: Option<Vec<u32>> = name.trim().split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| p.len() >= 3 && p[0] >= 2020)
}
/// The versions in `folder`, newest first.
fn versions(folder: &Path) -> Vec<(Vec<u32>, PathBuf)> {
    let mut found: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten()
        .filter_map(|e| Some((version(e.file_name().to_str()?)?, e.path()))).filter(|(_, p)| p.join("yt-dlp.exe").is_file()).collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found
}
/// The newest yt-dlp fetched so far.
pub fn newest() -> Option<PathBuf> { versions(&folder()).into_iter().next().map(|(_, p)| p.join("yt-dlp.exe")) }

/// Whether to look for a newer one: every three days, or twice a day while songs can't be
/// found, which usually means YouTube changed something.
fn due(last: Option<u64>, now: u64, failing: bool) -> bool {
    let gap = if failing { 12 * 3600 } else { 3 * 86400 };
    last.is_none_or(|last| last > now || now - last >= gap)
}

/// Looks for a newer yt-dlp in the background, if it is time to.
pub fn refresh(failing: bool) {
    static RUNNING: Mutex<()> = Mutex::new(());
    if !cfg!(windows) || crate::update::BUILD == "dev" || !crate::update::AUTO.load(std::sync::atomic::Ordering::Relaxed) { return; }
    std::thread::spawn(move || {
        let Ok(_running) = RUNNING.try_lock() else { return };
        let stamp = crate::native::data_dir().join("yt-dlp-checked.txt");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        if !due(fs::read_to_string(&stamp).ok().and_then(|s| s.trim().parse().ok()), now, failing) { return; }
        let _ = crate::store::write(&stamp, now.to_string().as_bytes());
        // Older ones go now that nothing has just switched to a newer one.
        for (_, old) in versions(&folder()).into_iter().skip(1) { let _ = fs::remove_dir_all(old); }
        let current = crate::native::ytdlp_version(None);
        let result = fetch(RELEASES, &folder(), current.as_deref(), &|exe| crate::native::ytdlp_version(Some(exe)));
        crate::trace::log("yt-dlp.update", format_args!("{}", match result { Ok(Some(v)) => format!("now {v}"), Ok(None) => "up to date".into(), Err(e) => format!("failed: {e}") }));
    });
}

/// Fetches the newest release into `folder` unless `current` is at least as new. `try_out`
/// starts the program and says which version it reports.
fn fetch(releases: &str, folder: &Path, current: Option<&str>, try_out: &dyn Fn(&Path) -> Option<String>) -> Result<Option<String>, String> {
    use sha2::Digest;
    let client = reqwest::blocking::Client::builder().https_only(!cfg!(test)).connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(300)).user_agent("SkewPlay").build().map_err(|e| e.to_string())?;
    let get = |url: String| client.get(url).send().and_then(|r| r.error_for_status()).map_err(|e| e.to_string());
    // The "latest" page leads to the newest release, whose address ends in its version.
    let page = get(format!("{releases}/latest"))?;
    let tag = page.url().path_segments().and_then(|mut s| s.next_back()).unwrap_or_default().to_owned();
    let newest = version(&tag).ok_or("the newest release has no version")?;
    if current.and_then(version).is_some_and(|c| c >= newest) { return Ok(None); }
    let sums = get(format!("{releases}/download/{tag}/SHA2-256SUMS"))?.text().map_err(|e| e.to_string())?;
    let want = sums.lines().find_map(|l| l.split_once(char::is_whitespace).filter(|(_, name)| name.trim().trim_start_matches('*') == PACKAGE).map(|(sum, _)| sum.to_owned())).ok_or("no checksum for the package")?;
    let mut package = Vec::new();
    get(format!("{releases}/download/{tag}/{PACKAGE}"))?.take(MOST).read_to_end(&mut package).map_err(|e| e.to_string())?;
    if !format!("{:x}", sha2::Sha256::digest(&package)).eq_ignore_ascii_case(&want) { return Err("the package doesn't match its checksum".into()); }
    let fresh = folder.join("new");
    let _ = fs::remove_dir_all(&fresh);
    let result = unpack(&package, &fresh).and_then(|_| {
        let says = try_out(&fresh.join("yt-dlp.exe")).ok_or("the new version doesn't start")?;
        if version(&says) != Some(newest) { return Err(format!("the new version calls itself {}", says.trim())); }
        crate::store::replace(&fresh, &folder.join(&tag)).map_err(|e| e.to_string())
    });
    if result.is_err() { let _ = fs::remove_dir_all(&fresh); }
    result.map(|_| Some(tag))
}

fn unpack(package: &[u8], to: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).map_err(|e| e.to_string())?;
    let mut total = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        // Never outside the folder, whatever the names in the package say.
        let path = to.join(entry.enclosed_name().ok_or("unsafe name in the package")?);
        if entry.is_dir() { fs::create_dir_all(&path).map_err(|e| e.to_string())?; continue; }
        if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        total += std::io::copy(&mut (&mut entry).take(MOST), &mut fs::File::create(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if total > 4 * MOST { return Err("the package is far too large".into()); }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::Digest;
    use std::io::Write;

    fn package(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in files { zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap(); zip.write_all(body.as_bytes()).unwrap(); }
        zip.finish().unwrap().into_inner()
    }
    /// Answers like GitHub's releases: "latest" redirects to the tag, files hang off it.
    fn releases(tag: &'static str, package: Vec<u8>, sum: String) -> String {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.server_addr().to_ip().unwrap());
        std::thread::spawn(move || for request in server.incoming_requests() {
            let _ = match request.url().rsplit('/').next().unwrap() {
                "latest" => request.respond(tiny_http::Response::empty(302).with_header(format!("Location: /tag/{tag}").parse::<tiny_http::Header>().unwrap())),
                "SHA2-256SUMS" => request.respond(tiny_http::Response::from_string(format!("aa  yt-dlp.exe\n{sum}  yt-dlp_win.zip\n"))),
                "yt-dlp_win.zip" => request.respond(tiny_http::Response::from_data(package.clone())),
                _ => request.respond(tiny_http::Response::from_string("page")),
            };
        });
        base
    }
    #[test]
    fn new_versions_are_checked_tried_and_kept() {
        let dir = std::env::temp_dir().join(format!("skewplay-ytdlp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let good = package(&[("yt-dlp.exe", "2026.12.20"), ("_internal/python.dll", "x")]);
        let sum = |p: &[u8]| format!("{:x}", sha2::Sha256::digest(p));
        // Stands in for starting the program: it reports what its file says.
        let try_out = |exe: &Path| fs::read_to_string(exe).ok().filter(|v| v != "broken");
        let site = releases("2026.12.20", good.clone(), sum(&good));
        assert_eq!(fetch(&site, &dir, Some("2026.12.20\n"), &try_out), Ok(None), "already there");
        assert!(versions(&dir).is_empty());
        assert_eq!(fetch(&site, &dir, Some("2026.11.02"), &try_out), Ok(Some("2026.12.20".into())));
        assert!(dir.join("2026.12.20/_internal/python.dll").is_file() && !dir.join("new").exists());
        // Nothing below replaces it.
        let broken = package(&[("yt-dlp.exe", "broken")]);
        let escaping = package(&[("../../evil.exe", "x")]);
        for (package, sum, why) in [(good.clone(), "00".into(), "checksum"), (broken.clone(), sum(&broken), "start"), (good.clone(), sum(&good), "calls itself"), (escaping.clone(), sum(&escaping), "unsafe")] {
            let error = fetch(&releases("2027.01.05", package, sum), &dir, None, &try_out).unwrap_err();
            assert!(error.contains(why), "{error}");
            assert_eq!(versions(&dir).len(), 1);
            assert!(!dir.join("new").exists());
        }
        assert_eq!(versions(&dir)[0].1, dir.join("2026.12.20"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn checks_are_spaced_out() {
        assert!(due(None, 1_000_000, false));
        assert!(!due(Some(1_000_000), 1_000_000 + 3600, true));
        assert!(due(Some(1_000_000), 1_000_000 + 13 * 3600, true), "sooner when lookups fail");
        assert!(!due(Some(1_000_000), 1_000_000 + 13 * 3600, false));
        assert!(due(Some(1_000_000), 1_000_000 + 4 * 86400, false));
        assert!(due(Some(9_000_000), 1_000_000, false), "a clock that was set back");
    }
}
