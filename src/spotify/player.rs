//! Spotify's own player, Soloist: fetched from Spotify by this computer (it may not be passed
//! on with SkewPlay), checked, kept current, and run out of sight for as long as it is needed.
use super::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::{Cursor, Read}, net::TcpStream, path::{Component, Path, PathBuf}, process::{Child, Command, Stdio}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use tungstenite::{Message, WebSocket};

const HOST: &str = "soloist-builds.spotifycdn.com";
const FILE: &str = "soloist_release_windows_x86_64.zip";
const EXE: &str = if cfg!(windows) { "soloist.exe" } else { "soloist" };
const LARGEST: usize = 80 << 20;
const LARGEST_OPEN: u64 = 160 << 20;
const DAY: u64 = 86_400;
/// Spotify's builds stop working this long after they were made.
const LIFE: u64 = 90 * DAY;

pub fn root() -> PathBuf { crate::native::data_dir().join("soloist") }
fn data() -> PathBuf { root().join("data") }
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() }

/// A build in the folder named after its checksum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Build { version: String, built: u64, checked: u64, digest: String }
impl Build {
    fn exe(&self, root: &Path) -> PathBuf { root.join(&self.digest).join(EXE) }
    fn lasts(&self, at: u64) -> bool { at < self.built.saturating_add(LIFE) && self.digest.len() == 64 && self.digest.bytes().all(|b| b.is_ascii_hexdigit()) }
    /// Looked for weekly, and daily in a build's last month.
    fn due(&self, at: u64) -> bool { at.saturating_sub(self.checked) >= if at.saturating_sub(self.built) >= 60 * DAY { DAY } else { 7 * DAY } }
}
/// The build a note names, if it still runs and its file is the one that was fetched.
fn noted(root: &Path, name: &str) -> Option<Build> {
    let build: Build = serde_json::from_slice(&fs::read(root.join(name)).ok()?).ok()?;
    (build.lasts(now()) && digest(&fs::read(build.exe(root)).ok()?) == build.digest).then_some(build)
}
fn note(root: &Path, name: &str, build: &Build) -> Result<()> {
    crate::store::write(&root.join(name), &serde_json::to_vec(build).unwrap_or_default()).map_err(|e| format!("The Spotify player couldn't be saved: {e}"))
}
fn digest(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

/// The player to run: the one here, or a new one from Spotify. `renew` replaces one that has
/// run out.
pub fn ready(renew: bool, progress: &dyn Fn(f32)) -> Result<PathBuf> {
    // A stand-in for tests.
    #[cfg(debug_assertions)]
    if let Some(exe) = std::env::var_os("SKEWPLAY_SOLOIST") { return Ok(exe.into()); }
    if !cfg!(all(windows, target_arch = "x86_64")) { return Err("Spotify's player for apps runs on 64-bit Windows here.".into()); }
    let root = root();
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let newer = noted(&root, "pending.json");
    if let Some(build) = newer.or_else(|| noted(&root, "current.json")).filter(|_| !renew) {
        note(&root, "current.json", &build)?;
        let _ = fs::remove_file(root.join("pending.json"));
        tidy(&root, &build.digest);
        if build.due(now()) { look_for_newer(root.clone(), build.clone()); }
        return Ok(build.exe(&root));
    }
    let build = fetch(&root, progress)?;
    note(&root, "current.json", &build)?;
    Ok(build.exe(&root))
}
/// Fetches a newer build beside the one in use, for the next start.
fn look_for_newer(root: PathBuf, mut build: Build) {
    std::thread::spawn(move || {
        let Ok(new) = fetch(&root, &|_| ()) else { return };
        if new.digest != build.digest && new.built > build.built { let _ = note(&root, "pending.json", &new); }
        build.checked = now();
        let _ = note(&root, "current.json", &build);
    });
}
/// Removes builds that are no longer used, and downloads that were cut off.
fn tidy(root: &Path, keep: &str) {
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let old = name != keep && name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit());
        if (old || name.starts_with("staging-")) && entry.file_type().is_ok_and(|t| t.is_dir()) { let _ = fs::remove_dir_all(entry.path()); }
    }
}

fn fetch(root: &Path, progress: &dyn Fn(f32)) -> Result<Build> {
    let failed = |e: String| format!("Spotify's player couldn't be downloaded. {e}");
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(300)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e| failed(e.to_string()))?;
    let mut response = client.get(format!("https://{HOST}/{FILE}")).send().map_err(|_| failed("Check your connection.".into()))?;
    if response.status() != reqwest::StatusCode::OK { return Err(failed(format!("Its server answered {}.", response.status().as_u16()))); }
    let total = response.content_length().unwrap_or(0) as usize;
    let mut bytes = Vec::new();
    let mut part = vec![0; 256 << 10];
    loop {
        let n = response.read(&mut part).map_err(|_| failed("The connection was lost.".into()))?;
        if n == 0 { break; }
        bytes.extend_from_slice(&part[..n]);
        if bytes.len() > LARGEST { return Err(failed("The file is far larger than it should be.".into())); }
        if total > 0 { progress(bytes.len() as f32 / total as f32); }
    }
    if total > 0 && bytes.len() != total { return Err(failed("The connection was lost.".into())); }
    let stage = root.join(format!("staging-{:016x}", rand::random::<u64>()));
    let result = install(root, &stage, &bytes);
    if result.is_err() { let _ = fs::remove_dir_all(&stage); }
    result.map_err(failed)
}
fn install(root: &Path, stage: &Path, archive: &[u8]) -> Result<Build> {
    unpack(archive, stage)?;
    let exe = stage.join(EXE);
    let digest = digest(&fs::read(&exe).map_err(|e| e.to_string())?);
    let (version, built) = version(&said(&exe)?, now())?;
    let home = root.join(&digest);
    if home.join(EXE).is_file() { let _ = fs::remove_dir_all(stage); } else {
        // Antivirus programs look at new files for a moment, and hold on to them meanwhile.
        let mut tries = 0;
        while let Err(e) = fs::rename(stage, &home) {
            tries += 1;
            if tries > 25 { return Err(format!("It couldn't be put in place: {e}")); }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(Build { version, built, checked: now(), digest })
}
/// Takes the player and its papers out of the archive, and nothing else.
fn unpack(archive: &[u8], to: &Path) -> Result<()> {
    let bad = |_| "Its archive is damaged.".to_string();
    let mut archive = zip::ZipArchive::new(Cursor::new(archive)).map_err(bad)?;
    if archive.len() > 64 { return Err("Its archive holds more than it should.".into()); }
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let (mut total, mut seen) = (0, Vec::new());
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(bad)?;
        let name = entry.name().to_owned();
        let path = Path::new(&name);
        if entry.is_symlink() || name.contains('\\') || !path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) { return Err("Its archive has a file that leads elsewhere.".into()); }
        let Some(file) = path.file_name().and_then(|f| f.to_str()).filter(|f| entry.is_file() && [EXE, "THIRD_PARTY_LICENSES.txt", "CHANGELOG.md"].contains(f)) else { continue };
        total += entry.size();
        if total > LARGEST_OPEN || seen.iter().any(|s| s == file) { return Err("Its archive holds more than it should.".into()); }
        seen.push(file.to_owned());
        let size = entry.size();
        let mut out = fs::File::create_new(to.join(file)).map_err(|e| e.to_string())?;
        if std::io::copy(&mut (&mut entry).take(size + 1), &mut out).map_err(|e| e.to_string())? != size { return Err("Its archive is damaged.".into()); }
    }
    if seen.iter().any(|s| s == EXE) { Ok(()) } else { Err("Its archive has no player in it.".into()) }
}
fn hidden(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; command.creation_flags(0x0800_0000); }
    command
}
/// What the player says about its version, if it answers within ten seconds.
fn said(exe: &Path) -> Result<String> {
    let mut child = hidden(exe).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("It doesn't start on this computer: {e}"))?;
    let started = Instant::now();
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if started.elapsed() > Duration::from_secs(10) { let _ = child.kill(); let _ = child.wait(); return Err("It doesn't answer.".into()); }
        std::thread::sleep(Duration::from_millis(30));
    }
    let mut words = String::new();
    if let Some(out) = child.stdout.take() { let _ = out.take(4096).read_to_string(&mut words); }
    Ok(words)
}
/// The version and build time in "soloist 1.2.3 build 1766000000 …".
fn version(said: &str, at: u64) -> Result<(String, u64)> {
    let words: Vec<_> = said.split_whitespace().collect();
    let built = words.iter().position(|w| *w == "build").and_then(|i| words.get(i + 1)?.parse::<u64>().ok());
    let (Some(&"soloist"), Some(version), Some(built)) = (words.first(), words.get(1), built) else { return Err("It isn't the player SkewPlay expects.".into()) };
    if built > at + DAY || at >= built.saturating_add(LIFE) { return Err("The build Spotify offers has run out. Check this computer's date, or try again later.".into()); }
    Ok(((*version).to_owned(), built))
}

/// Puts the quality and the volume levelling into the player's own settings, which it reads as
/// it starts. Everything else in them stays.
fn write_settings(data: &Path, launch: &Launch) {
    let settings = data.join("settings");
    let _ = fs::create_dir_all(&settings);
    let users = fs::read_dir(settings.join("Users")).into_iter().flatten().flatten().map(|u| u.path().join("prefs")).filter(|p| p.is_file());
    for path in std::iter::once(settings.join("prefs")).chain(users) {
        let old = fs::read_to_string(&path).unwrap_or_default();
        let new = with_settings(&old, launch.quality, launch.even, launch.fade, launch.mixing);
        if new != old { let _ = crate::store::write(&path, new.as_bytes()); }
    }
}
fn with_settings(old: &str, quality: u8, even: bool, fade: f32, mixing: bool) -> String {
    let ours = [("audio.play_bitrate_enumeration", quality.to_string()), ("audio.play_bitrate_non_metered_enumeration", quality.to_string()), ("audio.normalize_v2", even.to_string()),
        // In thousandths of a second. "Automix" mixes on the beat where Spotify has prepared a playlist for it.
        ("audio.crossfade_v2", (fade >= 1.).to_string()), ("audio.crossfade.time_v2", ((fade.max(1.) * 1000.).round() as u32).to_string()), ("audio.automix", mixing.to_string())];
    let kept = old.lines().filter(|l| !ours.iter().any(|(k, _)| l.strip_prefix(k).is_some_and(|rest| rest.starts_with('='))));
    kept.map(str::to_owned).chain(ours.iter().map(|(k, v)| format!("{k}={v}"))).map(|l| l + "\n").collect()
}

/// How a run of the player ended by itself.
#[derive(Debug, PartialEq)]
pub enum Exit { Expired, Failed }

/// The player while it runs. It ends with this, and with SkewPlay however that ends.
pub struct Running { child: Child, socket: WebSocket<TcpStream>, _job: Option<Job> }
pub struct Launch<'a> { pub name: &'a str, pub key: &'a str, pub volume: f32, pub quality: u8, pub even: bool, /** Seconds songs fade into each other. */ pub fade: f32, pub mixing: bool }

impl Running {
    /// Starts the player and connects to it. Its command line holds the key, and what it prints
    /// can name the account, so neither is ever logged.
    pub fn start(exe: &Path, launch: &Launch) -> std::result::Result<Self, Exit> {
        let data = data();
        let _ = fs::create_dir_all(&data);
        for old in ["ws.port", "ws.addr"] { let _ = fs::remove_file(data.join(old)); }
        write_settings(&data, launch);
        let child = hidden(exe)
            .args(["--device-name", launch.name, "--api-key", launch.key, "--ws", "127.0.0.1:0", "--cache-size", "512", "--integrator-name", "SkewPlay"])
            .args(["--initial-volume", &((launch.volume * 100.).round() as u32).min(100).to_string()])
            .arg("--data-dir").arg(&data).arg("--cache-dir").arg(data.join("cache"))
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .spawn().map_err(|_| Exit::Failed)?;
        let job = Job::holding(&child);
        let mut child = Reaped(Some(child));
        let started = Instant::now();
        let port = loop {
            if let Some(exit) = child.ended() { return Err(exit); }
            if let Some(port) = fs::read_to_string(data.join("ws.port")).ok().and_then(|p| p.trim().parse::<u16>().ok()).filter(|p| *p != 0) { break port; }
            if started.elapsed() > Duration::from_secs(20) { return Err(Exit::Failed); }
            std::thread::sleep(Duration::from_millis(40));
        };
        if fs::read_to_string(data.join("ws.addr")).is_ok_and(|a| a.trim() != "127.0.0.1") { return Err(Exit::Failed); }
        let socket = connect(port).map_err(|_| child.ended().unwrap_or(Exit::Failed))?;
        Ok(Self { child: child.0.take().ok_or(Exit::Failed)?, socket, _job: job })
    }
    pub fn tell(&mut self, command: serde_json::Value) -> std::result::Result<(), Exit> {
        self.socket.send(Message::text(command.to_string())).map_err(|_| self.why())
    }
    /// The next thing it says, waiting no longer than `wait`.
    pub fn hear(&mut self, wait: Duration) -> std::result::Result<Option<serde_json::Value>, Exit> {
        let _ = self.socket.get_ref().set_read_timeout(Some(wait));
        match self.socket.read() {
            Ok(Message::Text(words)) => Ok(serde_json::from_str(&words).ok()),
            Ok(Message::Close(_)) => Err(self.why()),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
            Err(_) => Err(self.why()),
        }
    }
    /// The connection is gone, mostly because the player is: gives its exit a moment to show.
    fn why(&mut self) -> Exit {
        for _ in 0..20 {
            if let Some(exit) = ended(&mut self.child) { return exit; }
            std::thread::sleep(Duration::from_millis(50));
        }
        Exit::Failed
    }
}
impl Drop for Running { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }

struct Reaped(Option<Child>);
impl Reaped { fn ended(&mut self) -> Option<Exit> { self.0.as_mut().and_then(ended) } }
impl Drop for Reaped { fn drop(&mut self) { if let Some(child) = &mut self.0 { let _ = child.kill(); let _ = child.wait(); } } }
fn ended(child: &mut Child) -> Option<Exit> {
    child.try_wait().ok().flatten().map(|status| if status.code() == Some(10) { Exit::Expired } else { Exit::Failed })
}

fn connect(port: u16) -> Result<WebSocket<TcpStream>> {
    let stream = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    tungstenite::client(format!("ws://127.0.0.1:{port}/"), stream).map(|(socket, _)| socket).map_err(|e| e.to_string())
}

/// Windows ends the player when SkewPlay's hold on this is gone, even after a crash.
#[cfg(windows)]
struct Job(windows::Win32::Foundation::HANDLE);
#[cfg(windows)]
unsafe impl Send for Job {}
#[cfg(windows)]
impl Job {
    fn holding(child: &Child) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};
        unsafe {
            let job = Self(CreateJobObjectW(None, None).ok()?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const limits).cast(), std::mem::size_of_val(&limits) as u32).ok()?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
            Some(job)
        }
    }
}
#[cfg(windows)]
impl Drop for Job { fn drop(&mut self) { unsafe { let _ = windows::Win32::Foundation::CloseHandle(self.0); } } }
#[cfg(not(windows))]
struct Job;
#[cfg(not(windows))]
impl Job { fn holding(_: &Child) -> Option<Self> { None } }

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, words) in files { zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap(); zip.write_all(words.as_bytes()).unwrap(); }
        zip.finish().unwrap().into_inner()
    }
    fn folder() -> PathBuf { std::env::temp_dir().join(format!("skewplay-soloist-{:x}", rand::random::<u64>())) }
    #[test]
    fn only_the_player_and_its_papers_are_unpacked() {
        let to = folder();
        unpack(&zipped(&[(&format!("soloist/{EXE}"), "player"), ("soloist/CHANGELOG.md", "new"), ("soloist/other.dll", "no")]), &to).unwrap();
        assert_eq!(fs::read_to_string(to.join(EXE)).unwrap(), "player");
        assert!(to.join("CHANGELOG.md").is_file() && !to.join("other.dll").exists());
        fs::remove_dir_all(&to).unwrap();
        for bad in [zipped(&[(&format!("../{EXE}"), "x")]), zipped(&[(EXE, "a"), (&format!("b/{EXE}"), "b")]), zipped(&[("readme", "x")]), b"not a zip".to_vec()] {
            assert!(unpack(&bad, &to).is_err());
            let _ = fs::remove_dir_all(&to);
        }
    }
    #[test]
    fn builds_run_out_after_ninety_days() {
        assert_eq!(version("soloist 1.4.0 build 1000000 abc", 1_000_100), Ok(("1.4.0".into(), 1_000_000)));
        assert!(version("soloist 1.4.0 build 1000000", 1_000_000 + LIFE).is_err());
        assert!(version("something else", 0).is_err());
        let build = Build { version: "1".into(), built: 1_000_000, checked: 1_000_000, digest: "a".repeat(64) };
        assert!(build.lasts(1_000_000 + LIFE - 1) && !build.lasts(1_000_000 + LIFE));
        assert!(!build.due(1_000_000 + 6 * DAY) && build.due(1_000_000 + 7 * DAY));
        assert!(Build { checked: 1_000_000 + 60 * DAY, ..build }.due(1_000_000 + 61 * DAY));
    }
    #[test]
    fn its_other_settings_are_kept() {
        let new = with_settings("a.b=1\naudio.normalize_v2=true\naudio.normalize_v2_other=x\n", 5, false, 0., false);
        assert_eq!(new, "a.b=1\naudio.normalize_v2_other=x\naudio.play_bitrate_enumeration=5\naudio.play_bitrate_non_metered_enumeration=5\naudio.normalize_v2=false\naudio.crossfade_v2=false\naudio.crossfade.time_v2=1000\naudio.automix=false\n");
        assert_eq!(with_settings(&new, 5, false, 0., false), new);
        let mixed = with_settings(&new, 5, true, 6., true);
        assert!(mixed.contains("audio.crossfade_v2=true\naudio.crossfade.time_v2=6000\naudio.automix=true\n") && mixed.lines().count() == new.lines().count(), "{mixed}");
    }
}
