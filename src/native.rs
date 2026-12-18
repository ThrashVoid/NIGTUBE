use crate::model::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Seek},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
type Result<T> = std::result::Result<T, String>;
static APP: OnceLock<Arc<State>> = OnceLock::new();
struct State {
    data: Mutex<Snapshot>,
    downloads: mpsc::Sender<String>,
    audio: mpsc::Sender<Audio>,
    child: Mutex<Option<Child>>,
    play_generation: std::sync::atomic::AtomicU64,
    native_race: std::sync::atomic::AtomicU64,
    streams: Mutex<std::collections::HashMap<String, ResolvedStream>>,
    resolving: Mutex<std::collections::HashMap<String, Arc<Resolution>>>,
    warm_epoch: std::sync::atomic::AtomicU64,
    warming: Mutex<std::collections::HashSet<String>>,
    warm_ready: std::sync::Condvar,
    ready: Mutex<std::collections::HashMap<String, (Media, PreparedAudio)>>,
    active_key: Mutex<Option<String>>,
    last_local: Mutex<Option<(String,PathBuf)>>,
    volume_edit:Mutex<std::time::Instant>,
    /// Generation of a song started by an automatic transition (crossfade or gapless):
    /// the worker holds it until the current song is about to end.
    transition_generation: std::sync::atomic::AtomicU64,
}
/// Crossfade length in milliseconds; 0 means gapless (the next song is queued right behind).
static CROSSFADE_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Set just before `play_route` when the play is an automatic transition.
static NEXT_IS_TRANSITION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_crossfade(seconds: f32) {
    CROSSFADE_MS.store((seconds.clamp(0., 12.) * 1000.) as u32, std::sync::atomic::Ordering::Relaxed);
}
fn crossfade_seconds() -> f64 {
    CROSSFADE_MS.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1000.
}
/// Starts preparing `track` to follow the current song: it begins `crossfade` seconds before
/// the current one ends, or (gapless) straight after its last sample.
pub fn play_transition(track: Track) {
    crate::trace::play_requested(&track.id);
    NEXT_IS_TRANSITION.store(true, std::sync::atomic::Ordering::SeqCst);
    play_route(track, None, false);
}
#[derive(Clone)]
struct ResolvedStream {
    url: String,
    headers: reqwest::header::HeaderMap,
    duration: f64,
    resolved: std::time::Instant,
    available_at: Option<f64>,
    /// How long the signed URL stays usable (from its `expire` parameter).
    ttl: Duration,
    /// Resolved by the direct player lookup rather than yt-dlp.
    direct: bool,
}
impl ResolvedStream {
    fn fresh(&self) -> bool { self.resolved.elapsed() < self.ttl }
}
/// Stream URLs carry an `expire` Unix time (normally ~6 h ahead). Reuse a URL
/// until two minutes before then instead of a fixed 15 minutes, so replays and
/// queue revisits skip the resolver. Unknown expiry keeps the old 15 minutes.
fn stream_ttl(url: &str, now: u64) -> Duration {
    let expire = url::Url::parse(url).ok().and_then(|u| u.query_pairs().find(|(k, _)| k == "expire").and_then(|(_, v)| v.parse::<u64>().ok()));
    match expire {
        Some(at) => Duration::from_secs(at.saturating_sub(now).saturating_sub(120).min(6 * 3600)),
        None => Duration::from_secs(900),
    }
}
#[cfg(test)] mod stream_ttl_tests { use super::*;
 #[test] fn follows_url_expiry_with_margin_and_cap() {
  assert_eq!(stream_ttl("https://rr1.googlevideo.com/videoplayback?expire=100000&itag=140", 1000), Duration::from_secs(6 * 3600));
  assert_eq!(stream_ttl("https://rr1.googlevideo.com/videoplayback?expire=4720&itag=140", 1000), Duration::from_secs(3600));
  assert_eq!(stream_ttl("https://rr1.googlevideo.com/videoplayback?expire=1100", 1000), Duration::ZERO);
  assert_eq!(stream_ttl("https://rr1.googlevideo.com/videoplayback?itag=140", 1000), Duration::from_secs(900));
 }
}
#[derive(Clone)]
enum Media { File(PathBuf), Stream(ResolvedStream) }
struct Resolution { result: Mutex<Option<Result<ResolvedStream>>>, ready: std::sync::Condvar }
enum Audio {
    Preparing(u64),
    Suspend,
    Play(Media, Track, u64, PreparedAudio),
    Toggle,
    Playing(bool),
    Stop,
    Volume,
    Seek(f64),
    Output(String),
    Effects(crate::audio::Effects),
    Refresh,
}
pub(crate) fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_default()
        .join("NIGTUBE-Rust")
}
fn covers_dir() -> PathBuf { data_dir().join("covers") }
static COVERS: Mutex<Option<std::collections::HashMap<String, String>>> = Mutex::new(None);
fn load_cover_index() {
    let mut map = std::collections::HashMap::new();
    for entry in fs::read_dir(covers_dir()).into_iter().flatten().flatten() {
        let p = entry.path();
        if let Some(id) = p.file_stem().and_then(|s| s.to_str()) { map.insert(id.to_owned(), format!("file://{}", p.to_string_lossy().replace('\\', "/"))); }
    }
    *COVERS.lock().unwrap() = Some(map);
}
/// A `file://` URI of the saved cover of a downloaded song, if there is one.
pub fn cached_cover(id: &str) -> Option<String> {
    COVERS.lock().ok()?.as_ref()?.get(id).cloned()
}
/// Saves a downloaded song's cover next to NIGTUBE's data, for offline use.
fn cache_cover(track: &Track) {
    if !valid_id(&track.id) || !track.image.starts_with("https://") { return; }
    let Ok(client) = http() else { return };
    let Ok(response) = client.get(&track.image).send() else { return };
    if !response.status().is_success() { return; }
    let Ok(bytes) = response.bytes() else { return };
    let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "png" } else if bytes.starts_with(b"RIFF") { "webp" } else { "jpg" };
    let _ = fs::create_dir_all(covers_dir());
    let path = covers_dir().join(format!("{}.{ext}", track.id));
    if fs::write(&path, &bytes).is_ok() {
        if let Ok(mut covers) = COVERS.lock() {
            covers.get_or_insert_with(Default::default).insert(track.id.clone(), format!("file://{}", path.to_string_lossy().replace('\\', "/")));
        }
    }
}
/// Deletes a finished download's MP3 and forgets it.
pub fn delete_download(key: String) -> std::result::Result<(), String> {
    let state = app();
    let file = {
        let data = state.data.lock().unwrap();
        data.jobs.iter().find(|j| j.key == key).map(|j| j.file.clone())
    };
    if let Some(file) = file.filter(|f| !f.is_empty()) {
        match fs::remove_file(&file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Couldn't delete the file: {e}")),
        }
    }
    state.data.lock().unwrap().jobs.retain(|j| j.key != key);
    save_jobs(state);
    Ok(())
}
fn downloads_dir() -> PathBuf {
    dirs::download_dir().unwrap_or_else(data_dir)
}
fn credential() -> Result<keyring::Entry> {
    keyring::Entry::new("NIGTUBE-Rust", "google-oauth").map_err(|e| e.to_string())
}
fn tokens() -> Result<Value> {
    let text = credential()?
        .get_password()
        .map_err(|_| "Sign in with Google first".to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}
fn save_tokens(value: &Value) -> Result<()> {
    credential()?
        .set_password(&value.to_string())
        .map_err(|e| e.to_string())
}
/// Shared keep-alive client for Google OAuth and YouTube Data API requests.
fn http() -> Result<reqwest::blocking::Client> {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() { return Ok(client.clone()); }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(CLIENT.get_or_init(|| client).clone())
}
#[cfg(google_oauth)]
const OAUTH_CLIENT: &str = include_str!(concat!(env!("OUT_DIR"), "/oauth-client.json"));
#[cfg(not(google_oauth))]
const OAUTH_CLIENT: &str = "";
/// True when this build embeds a plausible Desktop OAuth client.
pub fn google_sign_in_available() -> bool {
    crate::oauth_config::plausible(OAUTH_CLIENT).is_some()
}
fn client() -> Result<(String, String)> {
    crate::oauth_config::plausible(OAUTH_CLIENT)
        .ok_or_else(|| crate::GOOGLE_UNAVAILABLE.to_string())
}
fn exchange(fields: &[(&str, String)]) -> Result<Value> {
    let (client_id, client_secret) = client()?;
    let mut form = vec![("client_id", client_id), ("client_secret", client_secret)];
    form.extend_from_slice(fields);
    let response = http()?
        .post("https://oauth2.googleapis.com/token")
        .form(&form)
        .send()
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err("Google authorisation failed. Sign in again.".into());
    }
    let mut value: Value = response.json().map_err(|e| e.to_string())?;
    value["expires_at"] = json!(now() + value["expires_in"].as_u64().unwrap_or(3600));
    Ok(value)
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub(crate) fn access_token() -> Result<String> {
    let mut value = tokens()?;
    if now() + 60 >= value["expires_at"].as_u64().unwrap_or(0) {
        let refresh = value["refresh_token"]
            .as_str()
            .ok_or("Sign in again")?
            .to_string();
        let mut updated = exchange(&[
            ("grant_type", "refresh_token".into()),
            ("refresh_token", refresh.clone()),
        ])?;
        if updated.get("refresh_token").is_none() {
            updated["refresh_token"] = json!(refresh)
        }
        save_tokens(&updated)?;
        value = updated
    }
    Ok(value["access_token"]
        .as_str()
        .ok_or("No Google access token")?
        .to_string())
}
pub fn login() -> Result<()> {
    login_with_scope()
}
fn login_with_scope() -> Result<()> {
    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
    let address = server.server_addr().to_string();
    let redirect = format!("http://{address}/callback");
    let mut random = [0u8; 48];
    rand::thread_rng().fill_bytes(&mut random);
    let verifier = URL_SAFE_NO_PAD.encode(random);
    rand::thread_rng().fill_bytes(&mut random);
    let state = URL_SAFE_NO_PAD.encode(random);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let (client_id, _) = client()?;
    let mut url = reqwest::Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
    url.query_pairs_mut().extend_pairs([
        ("client_id", client_id.as_str()),
        ("redirect_uri", &redirect),
        ("response_type", "code"),
        ("scope", "https://www.googleapis.com/auth/youtube.readonly"),
        ("access_type", "offline"),
        ("prompt", "select_account consent"),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    webbrowser::open(url.as_str()).map_err(|e| e.to_string())?;
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_secs(180) {
        if let Some(request) = server
            .recv_timeout(Duration::from_millis(400))
            .map_err(|e| e.to_string())?
        {
            let url = reqwest::Url::parse(&format!("http://localhost{}", request.url()))
                .map_err(|e| e.to_string())?;
            let fields: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
            if url.path() != "/callback" || fields.get("state") != Some(&state) {
                let _ = request.respond(
                    tiny_http::Response::from_string("Invalid callback").with_status_code(400),
                );
                continue;
            }
            let code = match fields.get("code") {
                Some(code) => code.clone(),
                None => {
                    let _ = request.respond(tiny_http::Response::from_string(
                        "Sign-in cancelled. Return to NIGTUBE.",
                    ));
                    return Err("Google sign-in was cancelled".into());
                }
            };
            let value = exchange(&[
                ("grant_type", "authorization_code".into()),
                ("code", code),
                ("code_verifier", verifier),
                ("redirect_uri", redirect),
            ])?;
            save_tokens(&value)?;
            crate::music::clear_browser_session();
            let _ = request.respond(tiny_http::Response::from_string(
                "NIGTUBE connected. You can close this tab and return to the app.",
            ));
            app().data.lock().unwrap().connected = true;
            return Ok(());
        }
    }
    Err("Sign-in timed out. Try again.".into())
}
pub fn disconnect() -> Result<()> {
    if let Ok(v) = tokens() {
        let token = v["refresh_token"]
            .as_str()
            .or(v["access_token"].as_str())
            .unwrap_or("");
        let _ = http()?
            .post("https://oauth2.googleapis.com/revoke")
            .form(&[("token", token)])
            .send();
    }
    let _ = credential()?.delete_credential();
    crate::music::clear_browser_session();
    app().data.lock().unwrap().connected = false;
    Ok(())
}
pub fn search(query: String, playlist: bool) -> Result<Vec<Track>> {
    if crate::music::has_browser_session() {
        return crate::music::search(&query, playlist);
    }
    let route = if playlist { "playlists" } else { "search" };
    let mut url =
        reqwest::Url::parse(&format!("https://www.googleapis.com/youtube/v3/{route}")).unwrap();
    url.query_pairs_mut()
        .append_pair("part", "snippet")
        .append_pair("maxResults", "30");
    if playlist {
        url.query_pairs_mut().append_pair("mine", "true");
    } else {
        url.query_pairs_mut()
            .append_pair("q", &query)
            .append_pair("type", "video")
            .append_pair("videoCategoryId", "10");
    }
    let response = http()?
        .get(url)
        .bearer_auth(access_token()?)
        .send()
        .map_err(|e| e.to_string())?;
    let ok = response.status().is_success();
    let value: Value = response.json().map_err(|e| e.to_string())?;
    if !ok {
        return Err(value["error"]["message"]
            .as_str()
            .unwrap_or("YouTube request failed")
            .into());
    }
    Ok(value["items"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .map(|v| Track {
            id: v["id"]["videoId"]
                .as_str()
                .or(v["id"].as_str())
                .unwrap_or("")
                .to_string(),
            title: v["snippet"]["title"]
                .as_str()
                .unwrap_or("")
                .replace("&amp;", "&")
                .replace("&#39;", "'"),
            artist: v["snippet"]["channelTitle"]
                .as_str()
                .unwrap_or("")
                .to_string(),
            image: v["snippet"]["thumbnails"]["medium"]["url"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        })
        .collect())
}
pub fn playlist(id: String) -> Result<Vec<Track>> {
    if crate::music::has_browser_session() {
        return crate::music::browse(&format!("VL{id}"));
    }
    let response = http()?
        .get("https://www.googleapis.com/youtube/v3/playlistItems")
        .query(&[
            ("part", "snippet"),
            ("maxResults", "50"),
            ("playlistId", &id),
        ])
        .bearer_auth(access_token()?)
        .send()
        .map_err(|e| e.to_string())?;
    let value: Value = response.json().map_err(|e| e.to_string())?;
    if let Some(error) = value.get("error") {
        return Err(error["message"]
            .as_str()
            .unwrap_or("Playlist unavailable")
            .into());
    }
    Ok(value["items"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|v| {
            Some(Track {
                id: v["snippet"]["resourceId"]["videoId"].as_str()?.into(),
                title: v["snippet"]["title"].as_str()?.into(),
                artist: v["snippet"]["videoOwnerChannelTitle"]
                    .as_str()
                    .unwrap_or("")
                    .into(),
                image: v["snippet"]["thumbnails"]["medium"]["url"]
                    .as_str()
                    .unwrap_or("")
                    .into(),
            })
        })
        .collect())
}
fn app() -> &'static Arc<State> {
    APP.get().expect("native runtime initialised")
}
pub fn init() {
    let _ = fs::create_dir_all(data_dir());
    let (tx, rx) = mpsc::channel();
    let (atx, arx) = mpsc::channel();
    let mut jobs: Vec<Job> = fs::read(data_dir().join("downloads.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    for j in &mut jobs {
        if ["queued", "downloading", "converting"].contains(&j.status.as_str()) {
            j.status = "failed".into();
            j.error = "Interrupted. Retry to continue.".into()
        }
    }
    if let Ok(entries) = fs::read_dir(downloads_dir()) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("mp3"))
                .unwrap_or(false)
                && !jobs.iter().any(|j| Path::new(&j.file) == p)
            {
                let stem = p
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let id = stem
                    .rsplit_once('[')
                    .map(|(_, r)| r.trim_end_matches(']').to_string())
                    .filter(|id| valid_id(id))
                    .unwrap_or_default();
                let title = stem
                    .rsplit_once('[')
                    .map(|(t, _)| t.trim().to_string())
                    .unwrap_or(stem);
                jobs.push(Job {
                    key: format!("local-{}", jobs.len()),
                    track: Track {
                        id: id.clone(),
                        title,
                        artist: "On this computer".into(),
                        image: if id.is_empty() {
                            String::new()
                        } else {
                            format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")
                        },
                    },
                    status: "completed".into(),
                    progress: 100.,
                    file: p.to_string_lossy().into(),
                    error: String::new(),
                });
            }
        }
    }
    for job in &mut jobs{if job.track.id.is_empty()&&!job.file.is_empty(){job.track.id=format!("local:{}",job.file);}}
    // Covers of downloaded songs are kept on disk so the Downloads page looks right offline.
    load_cover_index();
    let missing: Vec<Track> = jobs.iter().filter(|j| j.status == "completed" && cached_cover(&j.track.id).is_none() && j.track.image.starts_with("https://")).map(|j| j.track.clone()).collect();
    if !missing.is_empty() { std::thread::spawn(move || for t in missing { cache_cover(&t); }); }
    let audio_config = audio_preferences();
    let state = Arc::new(State {
        data: Mutex::new(Snapshot {
            jobs,
            folder: downloads_dir().to_string_lossy().into(),
            connected: tokens().is_ok() || crate::music::has_browser_session(),
            volume: audio_config.volume,
            audio: crate::audio::Status {
                selected: audio_config.output,
                effects: audio_config.effects,
                ..Default::default()
            },
            ..Default::default()
        }),
        downloads: tx,
        audio: atx,
        child: Mutex::new(None),
        play_generation: std::sync::atomic::AtomicU64::new(0),
        native_race: std::sync::atomic::AtomicU64::new(0),
        streams: Mutex::new(std::collections::HashMap::new()),
        resolving: Mutex::new(std::collections::HashMap::new()),
        warm_epoch: std::sync::atomic::AtomicU64::new(0),
        warming: Mutex::new(std::collections::HashSet::new()),
        warm_ready: std::sync::Condvar::new(),
        ready: Mutex::new(std::collections::HashMap::new()),
        active_key: Mutex::new(None),
        last_local: Mutex::new(None),
        volume_edit:Mutex::new(std::time::Instant::now()-Duration::from_secs(1)),
        transition_generation: std::sync::atomic::AtomicU64::new(0),
    });
    APP.set(state.clone()).ok();
    let download_state = state.clone();
    std::thread::spawn(move || {
        for key in rx {
            process_download(download_state.clone(), key)
        }
    });
    std::thread::spawn(move || audio_worker(state, arx));
}
pub fn snapshot() -> Snapshot {
    app().data.lock().unwrap().clone()
}
pub fn preferences() -> Value {
    fs::read(data_dir().join("appearance.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}
pub fn save_preferences(value: Value) {
    let _ = fs::write(data_dir().join("appearance.json"), value.to_string());
}
fn save_jobs(state: &State) {
    if let Ok(data) = state.data.lock() {
        let _ = fs::write(
            data_dir().join("downloads.json"),
            serde_json::to_vec(&data.jobs).unwrap_or_default(),
        );
    }
}
pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
fn executable(name: &str) -> PathBuf {
    let base = std::env::current_exe()
        .unwrap_or_default()
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf();
    for p in [
        base.join("tools").join(name),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tools")
            .join(name),
        dirs::data_local_dir()
            .unwrap_or_default()
            .join("Microsoft/WinGet/Links")
            .join(name),
        PathBuf::from("C:/Program Files/nodejs").join(name),
    ] {
        if p.exists() {
            return p;
        }
    }
    PathBuf::from(name)
}
fn command(name: &str) -> Command {
    let mut c = Command::new(executable(name));
    // yt-dlp otherwise prints in the console code page, and its messages
    // (curly quotes included) arrive garbled when read as UTF-8.
    c.env("PYTHONIOENCODING", "utf-8");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
/// The signed-in session as a Netscape cookie file for one yt-dlp run. It is
/// written to the app's private data folder and removed when dropped.
struct SessionCookies(PathBuf);
impl SessionCookies {
    fn write() -> Option<Self> {
        let header = crate::music::session_cookie_header()?;
        Self::write_header(&header, &data_dir().join("run"))
    }
    fn write_header(header: &str, dir: &Path) -> Option<Self> {
        let expires = now() + 3600;
        let mut text = String::from("# Netscape HTTP Cookie File\n");
        let mut count = 0;
        for part in header.split(';') {
            let Some((name, value)) = part.trim().split_once('=') else { continue };
            if name.is_empty() || name.contains(['\t', '\r', '\n', ' ']) || value.contains(['\t', '\r', '\n']) { continue; }
            text.push_str(&format!(".youtube.com\tTRUE\t/\tTRUE\t{expires}\t{name}\t{value}\n"));
            count += 1;
        }
        if count == 0 { return None; }
        std::fs::create_dir_all(dir).ok()?;
        let mut nonce = [0u8; 8];
        rand::thread_rng().fill_bytes(&mut nonce);
        let path = dir.join(format!("session-{}.txt", nonce.iter().map(|b| format!("{b:02x}")).collect::<String>()));
        std::fs::write(&path, text).ok()?;
        Some(Self(path))
    }
}
impl Drop for SessionCookies {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
}
/// YouTube's "Sign in to confirm you're not a bot" refusal.
fn is_bot_check(error: &str) -> bool {
    error.contains("not a bot") || error.contains("Sign in to confirm")
}
fn download_command(id: &str, dir: &Path) -> Command {
    let mut c = command("yt-dlp.exe");
    c.env("TEMP", dir).env("TMP", dir);
    c.current_dir(dir)
        .args([
            "--ignore-config",
            "--no-cache-dir",
            "--no-playlist",
            "--newline",
            "--progress",
            "--progress-template",
            "download:PROGRESS:%(progress._percent_str)s",
            "--windows-filenames",
            "--trim-filenames",
            "160",
            "--socket-timeout",
            "20",
            "--retries",
            "1",
            "--js-runtimes",
        ])
        .arg(format!("node:{}", executable("node.exe").display()))
        .args(["--ffmpeg-location"])
        .arg(executable("ffmpeg.exe").parent().unwrap_or(Path::new(".")))
        .args([
            "-f",
            "bestaudio",
            "-x",
            "--audio-format",
            "mp3",
            "--audio-quality",
            "0",
            "-o",
            "%(title)s [%(id)s].%(ext)s",
            "--print",
            "after_move:FILE:%(filepath)s",
            "--",
        ])
        .arg(format!("https://www.youtube.com/watch?v={id}"));
    c
}
pub fn enqueue(track: Track) -> Result<()> {
    if !valid_id(&track.id) {
        return Err("Select a song first".into());
    }
    let state = app();
    let key = format!("{}-{}", now(), rand::random::<u32>());
    {
        let mut data = state.data.lock().unwrap();
        if data.jobs.iter().any(|j| {
            j.track.id == track.id
                && ["queued", "downloading", "converting"].contains(&j.status.as_str())
        }) {
            return Ok(());
        }
        data.jobs.insert(
            0,
            Job {
                key: key.clone(),
                track,
                status: "queued".into(),
                ..Default::default()
            },
        );
    }
    save_jobs(state);
    state.downloads.send(key).map_err(|e| e.to_string())
}
pub fn cancel(key: String) {
    let state = app();
    {
        let mut data = state.data.lock().unwrap();
        if let Some(j) = data.jobs.iter_mut().find(|j| {
            j.key == key && ["queued", "downloading", "converting"].contains(&j.status.as_str())
        }) {
            j.status = "cancelled".into();
        }
    }
    if let Some(c) = state.child.lock().unwrap().as_mut() {
        let active = state.active_key.lock().unwrap().as_ref() == Some(&key);
        if active {
            let _ = c.kill();
        }
    }
    save_jobs(state);
}
pub fn retry(key: String) -> Result<()> {
    let state=app();
    if state.active_key.lock().unwrap().as_ref()==Some(&key){return Err("Cancellation is finishing. Retry shortly.".into());}
    {let mut data=state.data.lock().unwrap();let job=data.jobs.iter_mut().find(|j|j.key==key).ok_or("Download not found")?;
     if !["failed","cancelled"].contains(&job.status.as_str()){return Err("This download is already active or completed".into());}
     job.status="queued".into();job.progress=0.;job.error.clear();}
    save_jobs(state);state.downloads.send(key).map_err(|e|e.to_string())
}
fn process_download(state: Arc<State>, key: String) {
    let job = {
        state
            .data
            .lock()
            .unwrap()
            .jobs
            .iter()
            .find(|j| j.key == key)
            .cloned()
    };
    let Some(job) = job else { return };
    if job.status != "queued" { return; }
    let temp = data_dir().join("temporary").join(&key);
    let result = (|| -> Result<PathBuf> {
        fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
        let log = temp.join("error.log");
        let mut c = download_command(&job.track.id, &temp);
        c.stdout(Stdio::piped())
            .stderr(fs::File::create(&log).map_err(|e| e.to_string())?);
        let mut child = c
            .spawn()
            .map_err(|e| format!("Downloader could not start: {e}"))?;
        let stdout = child.stdout.take().unwrap();
        *state.child.lock().unwrap() = Some(child);
        *state.active_key.lock().unwrap() = Some(key.clone());
        if let Some(j) = state
            .data
            .lock()
            .unwrap()
            .jobs
            .iter_mut()
            .find(|j| j.key == key)
        {
            j.status = "downloading".into()
        }
        let mut output = None;
        for line in BufReader::new(stdout)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Some(s) = line.strip_prefix("FILE:") {
                output = Some(PathBuf::from(s.trim()));
            }
            if let Some(s) = line.strip_prefix("PROGRESS:") {
                if let Ok(p) = s.trim().trim_end_matches('%').parse::<f32>() {
                    if let Some(j) = state
                        .data
                        .lock()
                        .unwrap()
                        .jobs
                        .iter_mut()
                        .find(|j| j.key == key)
                    {
                        j.progress = p.min(99.);
                        if p >= 100. && j.status != "cancelled" {
                            j.status = "converting".into();
                        }
                    }
                }
            }
        }
        let status = state
            .child
            .lock()
            .unwrap()
            .take()
            .unwrap()
            .wait()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(fs::read_to_string(log)
                .unwrap_or_else(|_| "Download failed".into())
                .chars()
                .take(1200)
                .collect());
        }
        let source = output.ok_or("No MP3 produced")?;
        let source = if source.is_absolute() {
            source
        } else {
            temp.join(source)
        };
        if source.extension().and_then(|e| e.to_str()) != Some("mp3") {
            return Err("Audio conversion did not produce MP3".into());
        }
        let target = downloads_dir().join(source.file_name().ok_or("Invalid filename")?);
        fs::copy(source, &target).map_err(|e| e.to_string())?;
        Ok(target)
    })();
    {
        let mut data = state.data.lock().unwrap();
        if let Some(j) = data.jobs.iter_mut().find(|j| j.key == key) {
            if j.status != "cancelled" {
                match result {
                    Ok(file) => {
                        j.file = file.to_string_lossy().into();
                        j.progress = 100.;
                        j.status = "completed".into();
                        let track = j.track.clone();
                        std::thread::spawn(move || cache_cover(&track));
                    }
                    Err(e) => {
                        j.status = "failed".into();
                        j.error = e
                    }
                }
            }
        }
    }
    *state.active_key.lock().unwrap() = None;
    save_jobs(&state);
}
pub fn play(track: Track, file: Option<String>) { crate::trace::play_requested(&track.id); play_route(track,file,true); }
#[cfg_attr(not(windows), allow(unused_variables))]
fn play_route(track: Track, file: Option<String>, prefer_embed:bool) {
    let transition = NEXT_IS_TRANSITION.swap(false, std::sync::atomic::Ordering::SeqCst);
    #[cfg(windows)]{
        let local=file.is_some()||app().last_local.lock().unwrap().as_ref().is_some_and(|(id,p)|id==&track.id&&p.exists())||app().data.lock().unwrap().jobs.iter().any(|j|j.track.id==track.id&&j.status=="completed");
        if prefer_embed&&!local&&valid_id(&track.id)&&!crate::embedded::prefer_native(&track.id)&&!app().ready.lock().unwrap().contains_key(&track.id){
            if !crate::embedded::available(){play_route(track,file,false);return;}
            let state=app().clone();
            let generation=state.play_generation.fetch_add(1,std::sync::atomic::Ordering::SeqCst)+1;
            state.native_race.store(generation,std::sync::atomic::Ordering::SeqCst);
            {
                let mut d=state.data.lock().unwrap();
                d.current=Some(track.clone());d.pending=Some(track.clone());d.preparing=true;
                d.playing=false;d.finished=false;d.position=0.;d.duration=0.;d.error.clear();
                crate::embedded::load(&track.id);
                let _=state.audio.send(Audio::Suspend);
                crate::embedded::control("volume",(d.volume*100.) as f64);
            }
            prepare_selection(state,track,file,generation);
            return;
        }
        if crate::embedded::active(){crate::embedded::leave();}
    }
    let state = app().clone();
    {let d=state.data.lock().unwrap();if d.preparing&&d.pending.as_ref().is_some_and(|t|t.id==track.id){return;}}
    let generation = state.play_generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    state.transition_generation.store(if transition { generation } else { 0 }, std::sync::atomic::Ordering::SeqCst);
    {
        let mut data = state.data.lock().unwrap();
        data.pending = Some(track.clone());
        data.preparing = true;
        data.error.clear();
    }
    let _ = state.audio.send(Audio::Preparing(generation));
    state.native_race.store(0,std::sync::atomic::Ordering::SeqCst);
    prepare_selection(state,track,file,generation);
}
fn start_prepared(state:&State,track:Track,generation:u64,media:Media,prepared:PreparedAudio){
    // Serialize the two ready notifications: only the current selection may win.
    let _data=state.data.lock().unwrap();
    if state.play_generation.load(std::sync::atomic::Ordering::SeqCst)!=generation{return;}
    #[cfg(windows)] if crate::embedded::active(){crate::embedded::leave();}
    state.native_race.compare_exchange(generation,0,std::sync::atomic::Ordering::SeqCst,std::sync::atomic::Ordering::SeqCst).ok();
    let _=state.audio.send(Audio::Play(media,track,generation,prepared));
}
fn prepare_selection(state:Arc<State>,track:Track,file:Option<String>,generation:u64){
    std::thread::spawn(move || {
        // Join an existing preload instead of opening a second stream and decoder.
        let mut warming=state.warming.lock().unwrap();
        while warming.contains(&track.id){
            if state.play_generation.load(std::sync::atomic::Ordering::SeqCst)!=generation{return;}
            warming=state.warm_ready.wait_timeout(warming,Duration::from_millis(50)).unwrap().0;
        }
        drop(warming);
        if state.play_generation.load(std::sync::atomic::Ordering::SeqCst)!=generation{return;}
        if let Some((media, prepared)) = state.ready.lock().unwrap().remove(&track.id) {
            if state.play_generation.load(std::sync::atomic::Ordering::SeqCst) == generation {
                start_prepared(&state,track,generation,media,prepared);
            }
            return;
        }
        let result = (|| -> Result<Media> {
            let local = file.or_else(||state.last_local.lock().unwrap().as_ref().filter(|(id,_)|id==&track.id).map(|(_,p)|p.to_string_lossy().into())).or_else(||state.data.lock().unwrap().jobs.iter().find(|j|j.track.id==track.id&&j.status=="completed").map(|j|j.file.clone()));
            if let Some(file) = local {
                let p = PathBuf::from(file);
                if p.exists() {
                    return Ok(Media::File(p));
                }
                return Err("The local file was moved or deleted".into());
            }
            if !valid_id(&track.id) {
                return Err("Invalid track".into());
            }
            let dir = data_dir().join("playback").join(&track.id);
            if let Some(file) = fs::read_dir(&dir).ok().into_iter().flatten()
                .flatten()
                .find(|e| e.path().extension().and_then(|x| x.to_str()) == Some("mp3"))
            {
                return Ok(Media::File(file.path()));
            }
            get_stream(&state, &track.id, Some(generation)).map(Media::Stream)
        })();
        if state.play_generation.load(std::sync::atomic::Ordering::SeqCst) != generation {
            return;
        }
        let result = result.and_then(|media| prepare_or_fallback(&state, &track.id, media, Some(generation)));
        if state.play_generation.load(std::sync::atomic::Ordering::SeqCst) != generation { return; }
        match result {
            Ok((file, source)) => {
                start_prepared(&state,track,generation,file,source);
            }
            Err(error) => {
                state.streams.lock().unwrap().remove(&track.id);
                let mut d = state.data.lock().unwrap();
                if state.play_generation.load(std::sync::atomic::Ordering::SeqCst)!=generation{return;}
                state.native_race.compare_exchange(generation,0,std::sync::atomic::Ordering::SeqCst,std::sync::atomic::Ordering::SeqCst).ok();
                #[cfg(windows)] if crate::embedded::active(){return;}
                d.preparing = false;
                d.pending = None;
                d.error = error;
            }
        }
    });
}
struct WarmGuard { state:Arc<State>, id:String }
impl Drop for WarmGuard {fn drop(&mut self){self.state.warming.lock().unwrap().remove(&self.id);self.state.warm_ready.notify_all();}}
fn still_wanted(state:&State,id:&str,epoch:u64)->bool{
    epoch==state.warm_epoch.load(std::sync::atomic::Ordering::SeqCst)||state.data.lock().unwrap().pending.as_ref().is_some_and(|t|t.id==id)
}
/// Resolve a track's stream URL in the background because the pointer is resting
/// on it, so a click can start from the cache. Does not touch the warm-up epoch,
/// so it never cancels queue preloading; at most two hints resolve at once.
pub fn hint(id: &str) {
    static RUNNING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    struct Slot;
    impl Drop for Slot { fn drop(&mut self) { RUNNING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); } }
    if !valid_id(id) || std::env::args().any(|a| a == "--render-preview") { return; }
    let state = app().clone();
    if state.ready.lock().unwrap().contains_key(id) || state.streams.lock().unwrap().contains_key(id) { return; }
    if state.data.lock().unwrap().jobs.iter().any(|j| j.track.id == id && j.status == "completed") { return; }
    if RUNNING.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 2 { RUNNING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); return; }
    let id = id.to_string();
    std::thread::spawn(move || {
        let _slot = Slot;
        crate::trace::log("hint", format_args!("resolving {id} on hover"));
        let _ = get_stream(&state, &id, None);
    });
}
pub fn warm(tracks: Vec<Track>) {
    let state=app().clone();
    let epoch=state.warm_epoch.fetch_add(1,std::sync::atomic::Ordering::SeqCst)+1;
    let tracks:Vec<_>=tracks.into_iter().filter(|t|valid_id(&t.id)).take(6).collect();
    crate::trace::log("warm", format_args!("{} upcoming/visible tracks", tracks.len()));
    // Resolve the other visible choices without buffering their audio. Two
    // bounded workers share the same in-flight resolver as foreground playback.
    for lane in 0..2{
        let extra:Vec<_>=tracks.iter().skip(2+lane).step_by(2).cloned().collect();
        if extra.is_empty(){continue;}
        let state=state.clone();
        std::thread::spawn(move||{for track in extra{
            if !still_wanted(&state,&track.id,epoch){break;}
            let local=state.data.lock().unwrap().jobs.iter().any(|j|j.track.id==track.id&&j.status=="completed");
            if !local{let _=get_stream(&state,&track.id,None);}
        }});
    }
    for track in tracks.into_iter().take(2){
        let local=state.data.lock().unwrap().jobs.iter().any(|j|j.track.id==track.id&&j.status=="completed");
        if local||state.ready.lock().unwrap().contains_key(&track.id){continue;}
        if !state.warming.lock().unwrap().insert(track.id.clone()){continue;}
        let state=state.clone();
        std::thread::spawn(move||{
            let _guard=WarmGuard{state:state.clone(),id:track.id.clone()};
            if !still_wanted(&state,&track.id,epoch){return;}
            if let Ok(remote)=get_stream(&state,&track.id,None){
                if !still_wanted(&state,&track.id,epoch){return;}
                if let Ok((media,prepared))=prepare_or_fallback(&state,&track.id,Media::Stream(remote),None){
                    if still_wanted(&state,&track.id,epoch){
                        let pending=state.data.lock().unwrap().pending.as_ref().map(|t|t.id.clone());
                        let mut ready=state.ready.lock().unwrap();
                        if ready.len()>=3{if let Some(key)=ready.keys().find(|k|Some(*k)!=pending.as_ref()).cloned(){ready.remove(&key);}}
                        ready.insert(track.id,(media,prepared));
                    }
                }
            }
        });
    }
}
/// Open and decode the start of `media`. If the audio server refuses a URL
/// that came from the direct lookup, or one reused from the cache (it may be
/// bound to an earlier network address), resolve it again once: direct URLs
/// fall back to yt-dlp, cached URLs get a fresh lookup.
fn prepare_or_fallback(state: &State, id: &str, media: Media, generation: Option<u64>) -> Result<(Media, PreparedAudio)> {
    let opened = { let _t = crate::trace::span("play.open_and_decode", id); prepare_audio(&media) };
    let error = match (opened, &media) {
        (Ok(prepared), Media::Stream(s)) => { if s.direct { crate::player_api::note_success(); } return Ok((media, prepared)); }
        (Ok(prepared), _) => return Ok((media, prepared)),
        (Err(error), _) => error,
    };
    let Media::Stream(previous) = &media else { return Err(error) };
    let reused = previous.resolved.elapsed() > Duration::from_secs(60);
    if !previous.direct && !reused { return Err(error); }
    crate::trace::log("stream.retry", format_args!("{id}: {error}; resolving again"));
    if previous.direct { crate::player_api::note_failure(); }
    // Drop the refused URL, unless a concurrent retry already replaced it.
    { let mut cache = state.streams.lock().unwrap(); if cache.get(id).is_some_and(|s| s.resolved <= previous.resolved) { cache.remove(id); } }
    if generation.is_some_and(|g| g != state.play_generation.load(std::sync::atomic::Ordering::SeqCst)) { return Err("Preparation cancelled".into()); }
    // Through the shared in-flight resolver, so a warm-up and playback that
    // both hit the refused URL resolve it once.
    let stream = get_stream_via(state, id, generation, Some(previous))?;
    let media = Media::Stream(stream);
    let _t = crate::trace::span("play.open_and_decode", format_args!("{id}, retry"));
    prepare_audio(&media).map(|prepared| (media, prepared))
}
fn get_stream(state: &State, id: &str, generation: Option<u64>) -> Result<ResolvedStream> {
    get_stream_via(state, id, generation, None)
}
/// In-flight slot for a lookup: replacing a refused direct URL goes through
/// yt-dlp in its own slot, so it never joins a direct lookup.
fn resolution_slot(id: &str, refused: Option<&ResolvedStream>) -> (String, bool) {
    let ytdlp_only = refused.is_some_and(|r| r.direct);
    (if ytdlp_only { format!("{id}#yt-dlp") } else { id.to_owned() }, ytdlp_only)
}
/// Resolve `id` once for all concurrent callers. `refused` is a stream the
/// audio server just rejected: only a newer cached stream is accepted.
fn get_stream_via(state: &State, id: &str, generation: Option<u64>, refused: Option<&ResolvedStream>) -> Result<ResolvedStream> {
    let newer = |s: &ResolvedStream| refused.is_none_or(|r| s.resolved > r.resolved);
    if let Some(stream) = state.streams.lock().unwrap().get(id).filter(|s| s.fresh() && newer(s)).cloned() { crate::trace::log("stream.cache_hit", id); return Ok(stream); }
    let (slot, ytdlp_only) = resolution_slot(id, refused);
    let (flight, owner) = {
        let mut active = state.resolving.lock().unwrap();
        if let Some(flight) = active.get(&slot) { (flight.clone(), false) }
        else {
            let flight = Arc::new(Resolution { result: Mutex::new(None), ready: std::sync::Condvar::new() });
            active.insert(slot.clone(), flight.clone()); (flight, true)
        }
    };
    if owner {
        let result = if ytdlp_only { resolve_stream_ytdlp(state, id, generation) } else { resolve_stream(state, id, generation) };
        if let Ok(stream) = &result {
            let mut cache = state.streams.lock().unwrap();
            cache.retain(|_, s| s.fresh());
            cache.insert(id.to_owned(), stream.clone());
        }
        *flight.result.lock().unwrap() = Some(result.clone());
        flight.ready.notify_all();
        state.resolving.lock().unwrap().remove(&slot);
        result
    } else {
        let mut result = flight.result.lock().unwrap();
        loop {
            if generation.is_some_and(|g| g != state.play_generation.load(std::sync::atomic::Ordering::SeqCst)) { return Err("Preparation cancelled".into()); }
            if let Some(result) = &*result { return result.clone(); }
            result = flight.ready.wait_timeout(result, Duration::from_millis(100)).unwrap().0;
        }
    }
}
fn resolve_stream(state:&State,id:&str,generation:Option<u64>)->Result<ResolvedStream>{
    if crate::player_api::enabled() {
        let lookup = crate::trace::span("stream.resolve_direct", id);
        match crate::player_api::resolve(id) {
            Ok(found) => {
                let mut headers = reqwest::header::HeaderMap::new();
                headers.insert(reqwest::header::USER_AGENT, reqwest::header::HeaderValue::from_static(found.user_agent));
                let ttl = stream_ttl(&found.url, now());
                return Ok(ResolvedStream { url: found.url, headers, duration: found.duration, resolved: std::time::Instant::now(), available_at: None, ttl, direct: true });
            }
            Err(error) => {
                drop(lookup);
                crate::trace::log("stream.direct", format_args!("unavailable ({id}): {error}; using yt-dlp"));
                crate::player_api::note_lookup_failure(&error);
            }
        }
    }
    if generation.is_some_and(|g| g != state.play_generation.load(std::sync::atomic::Ordering::SeqCst)) { return Err("Preparation cancelled".into()); }
    resolve_stream_ytdlp(state, id, generation)
}
fn resolve_stream_ytdlp(state:&State,id:&str,generation:Option<u64>)->Result<ResolvedStream>{
    let _t = crate::trace::span("stream.resolve_ytdlp", id);
    let result = match resolve_stream_profile(state,id,generation,true,None){
        Err(e) if e.contains("Requested format is not available")||e.contains("No direct audio stream is available")=>resolve_stream_profile(state,id,generation,false,None),
        result=>result,
    };
    match result {
        // YouTube refuses some anonymous lookups; the signed-in session gets through.
        Err(e) if is_bot_check(&e) => match SessionCookies::write() {
            Some(cookies) => {
                crate::trace::log("stream.ytdlp", format_args!("bot check ({id}); retrying signed in"));
                resolve_stream_profile(state, id, generation, false, Some(&cookies.0)).map_err(|e| {
                    if is_bot_check(&e) { "YouTube is still asking to confirm you're not a bot. Sign out and sign in with Google again, then retry.".into() } else { e }
                })
            }
            None => Err("YouTube asked to confirm you're not a bot. Sign in with Google, then play the song again.".into()),
        },
        result => result,
    }
}
fn resolve_stream_profile(state: &State, id: &str, generation: Option<u64>, fast:bool, cookies:Option<&Path>) -> Result<ResolvedStream> {
    let mut c = command("yt-dlp.exe");
    c.args(["--ignore-config", "--force-ipv4", "--no-playlist", "--no-warnings", "--skip-download", "--dump-single-json", "--socket-timeout", "8", "--retries", "0", "--extractor-retries", "0", "--js-runtimes"])
        .arg(format!("node:{}", executable("node.exe").display()));
    if fast{c.args(["--extractor-args","youtube:player_client=visionos;player_skip=initial_data"]);}
    if let Some(path) = cookies { c.arg("--cookies").arg(path); }
    c.args(["-f", "bestaudio[ext=m4a][protocol=https]/bestaudio[ext=mp4][protocol=https]", "--"])
        .arg(format!("https://www.youtube.com/watch?v={id}"))
        .stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("Audio resolver: {e}"))?;
    let mut out = child.stdout.take().unwrap(); let mut err = child.stderr.take().unwrap();
    let stdout = std::thread::spawn(move || { let mut b = Vec::new(); let _ = out.read_to_end(&mut b); b });
    let stderr = std::thread::spawn(move || { let mut b = Vec::new(); let _ = err.read_to_end(&mut b); b });
    let start = std::time::Instant::now();
    let status = loop {
        if generation.is_some_and(|g| state.play_generation.load(std::sync::atomic::Ordering::SeqCst) != g) || start.elapsed() > Duration::from_secs(25) {
            let _ = child.kill(); let _ = child.wait();
            let _ = stdout.join(); let _ = stderr.join();
            return Err("Audio preparation cancelled or timed out. Try again.".into());
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? { break status; }
        std::thread::sleep(Duration::from_millis(30));
    };
    let bytes = stdout.join().unwrap_or_default();
    let error = stderr.join().unwrap_or_default();
    if !status.success() { return Err(format!("Could not start this stream: {}", String::from_utf8_lossy(&error).chars().take(500).collect::<String>())); }
    let info: Value = serde_json::from_slice(&bytes).map_err(|_| "The audio resolver returned invalid metadata")?;
    let url = info["url"].as_str().ok_or("No direct audio stream is available for this song")?.to_owned();
    let parsed = url::Url::parse(&url).map_err(|_| "Invalid audio URL")?;
    if parsed.scheme() != "https" || !parsed.host_str().is_some_and(|h| h.ends_with(".googlevideo.com")) { return Err("Unexpected audio stream host".into()); }
    let mut headers = reqwest::header::HeaderMap::new();
    if let Some(values) = info["http_headers"].as_object() {
        for (name, value) in values {
            if let (Ok(name), Some(value)) = (reqwest::header::HeaderName::from_bytes(name.as_bytes()), value.as_str()) {
                if let Ok(value) = value.parse() { headers.insert(name, value); }
            }
        }
    }
    let ttl = stream_ttl(&url, now());
    Ok(ResolvedStream { url, headers, duration: info["duration"].as_f64().unwrap_or(0.), resolved: std::time::Instant::now(), available_at:info["available_at"].as_f64(), ttl, direct: false })
}
#[cfg(windows)]
pub fn embedded_event(v:Value){
    if !crate::embedded::active(){return;}
    let args:Vec<_>=std::env::args().collect();
    let checking=app().data.lock().unwrap().current.as_ref().is_some_and(|t|t.title=="Embedded player check"&&Some(t.id.as_str())==v["id"].as_str());
    if let Some(path)=args.iter().position(|a|a=="--online-check").and_then(|i|args.get(i+1)).filter(|_|checking){
        static PHASE:std::sync::atomic::AtomicU8=std::sync::atomic::AtomicU8::new(0);
        let phase=PHASE.load(std::sync::atomic::Ordering::Relaxed);let state=v["state"].as_i64().unwrap_or(-1);let pos=v["position"].as_f64().unwrap_or(0.);
        let complete=phase==2&&state==1&&pos>=30.;
        let _=std::fs::write(path,json!({"player":v,"phase":phase,"complete":complete}).to_string());
        if phase==0&&state==1&&pos>0.25{PHASE.store(1,std::sync::atomic::Ordering::Relaxed);set_playing(false);}
        if phase==1&&state==2{PHASE.store(2,std::sync::atomic::Ordering::Relaxed);seek(30.);set_playing(true);}
        if complete{stop();return;}
    }
    if !crate::embedded::active(){return;}
    let mut d=app().data.lock().unwrap();if !crate::embedded::active(){return;}if d.current.as_ref().map(|t|t.id.as_str())!=v["id"].as_str(){return;}
    if v["error"].as_u64().is_some_and(|code|matches!(code,5|101|150|153)) {
        if let Some(track)=&d.current{crate::embedded::remember_native(&track.id);}
        let generation=app().play_generation.load(std::sync::atomic::Ordering::SeqCst);
        if app().native_race.load(std::sync::atomic::Ordering::SeqCst)==generation{
            crate::embedded::leave();
            d.preparing=true;d.playing=false;
            return;
        }
        let track=d.current.clone(); d.preparing=false; d.pending=None;
        drop(d);
        if let Some(track)=track {crate::embedded::remember_native(&track.id);play_route(track,None,false);}
        return;
    }
    if let Some(error)=v["error"].as_u64(){d.error=match error{101|150=>"This song’s owner has disabled embedded playback. Choose another recording or play a local copy.".into(),100=>"This recording is unavailable. Choose another result.".into(),_=>format!("Online player error {error}. Try another recording.")};d.preparing=false;d.playing=false;d.pending=None;return;}
    if v["blocked"].as_bool()==Some(true){d.error="Click Play inside the video to start playback.".into();d.preparing=false;d.playing=false;return;}
    let state=v["state"].as_i64().unwrap_or(-1);
    if state==0&&!d.finished&&!d.preparing{d.ended=d.ended.wrapping_add(1);d.finished=true;}
    if state==1{
        let generation=app().play_generation.load(std::sync::atomic::Ordering::SeqCst);
        if app().native_race.compare_exchange(generation,0,std::sync::atomic::Ordering::SeqCst,std::sync::atomic::Ordering::SeqCst).is_ok(){
            app().play_generation.fetch_add(1,std::sync::atomic::Ordering::SeqCst);
        }
        d.finished=false;d.pending=None;d.error.clear();
        if let Some(t)=&d.current{crate::trace::play_audible(&t.id,"embedded player");}
    }
    d.playing=state==1;d.preparing=state==3||state == -1;
    if let Some(p)=v["position"].as_f64().filter(|p|p.is_finite()&&*p>=0.){d.position=p;}
    if let Some(t)=v["duration"].as_f64().filter(|t|t.is_finite()&&*t>0.){d.duration=t;}
    if !args.iter().any(|a|a=="--online-check")&&app().volume_edit.lock().unwrap().elapsed()>Duration::from_millis(400){
        if let Some(percent)=v["volume"].as_f64().filter(|v|v.is_finite()&&*v>=0.&&*v<=100.){let gain=percent as f32/100.;if (d.volume-gain).abs()>0.005{d.volume=gain;let _=app().audio.send(Audio::Volume);}}
    }
}
pub fn set_playing(value:bool){#[cfg(windows)]if crate::embedded::active(){crate::embedded::control(if value{"play"}else{"pause"},0.);return;}if value{let s=snapshot();if s.finished{if let Some(t)=s.current{play(t,None);return;}}}let _=app().audio.send(Audio::Playing(value));}
pub fn stop(){#[cfg(windows)]if crate::embedded::active(){crate::embedded::leave();}let _=app().audio.send(Audio::Stop);}
pub fn toggle() {
    #[cfg(windows)]if crate::embedded::active(){crate::embedded::control("toggle",0.);return;}
    let s=snapshot();if s.finished{if let Some(t)=s.current{play(t,None);return;}}
    let _ = app().audio.send(Audio::Toggle);
}
pub fn volume(v: f32) {
    let v=if v.is_finite(){v.clamp(0.,1.)}else{0.};
    app().data.lock().unwrap().volume=v;
    *app().volume_edit.lock().unwrap()=std::time::Instant::now();
    #[cfg(windows)]if crate::embedded::active(){crate::embedded::control("volume",(v*100.) as f64);}
    let _ = app().audio.send(Audio::Volume);
}
pub fn seek(v: f64) {
    #[cfg(windows)]if crate::embedded::active(){crate::embedded::control("seek",v);return;}
    let _ = app().audio.send(Audio::Seek(v.max(0.)));
}
pub fn folder() {
    let _ = Command::new("explorer.exe").arg(downloads_dir()).spawn();
}
pub fn reveal(file: String) {
    let p = PathBuf::from(file);
    if p.parent() == Some(downloads_dir().as_path()) {
        let _ = Command::new("explorer.exe")
            .arg(format!("/select,{}", p.display()))
            .spawn();
    }
}
pub fn audio_preferences() -> crate::audio::Settings {
    let mut c: crate::audio::Settings = fs::read(data_dir().join("audio.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    c.effects.sanitize();
    c.volume = if c.volume.is_finite() {
        c.volume.clamp(0., 1.)
    } else {
        0.8
    };
    c
}
pub fn output(id: String) {
    let _ = app().audio.send(Audio::Output(id));
}
pub fn effects(mut fx: crate::audio::Effects) {
    fx.sanitize();
    let _ = app().audio.send(Audio::Effects(fx));
}
pub fn refresh_outputs() {
    let _ = app().audio.send(Audio::Refresh);
}
fn same_device(a: &rodio::cpal::Device, b: &rodio::cpal::Device) -> bool {
    #[cfg(target_os = "windows")]
    {
        match (a.as_inner(), b.as_inner()) {
            (
                rodio::cpal::platform::DeviceInner::Wasapi(a),
                rodio::cpal::platform::DeviceInner::Wasapi(b),
            ) => a == b,
            #[allow(unreachable_patterns)]
            _ => false,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        use rodio::cpal::traits::DeviceTrait;
        a.name().ok() == b.name().ok()
    }
}
fn output_devices() -> Vec<(crate::audio::Device, rodio::cpal::Device)> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let host = rodio::cpal::default_host();
    let default = host.default_output_device();
    let mut counts = std::collections::HashMap::new();
    host.output_devices()
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|device| {
            let name = device.name().ok()?;
            let count = counts.entry(name.clone()).or_insert(0usize);
            *count += 1;
            let id = format!("{}:{}:{}", name.len(), name, *count);
            let label = if *count > 1 {
                format!("{name} ({count})")
            } else {
                name
            };
            let is_default = default
                .as_ref()
                .map(|d| same_device(d, &device))
                .unwrap_or(false);
            Some((
                crate::audio::Device {
                    id,
                    name: label,
                    is_default,
                },
                device,
            ))
        })
        .collect()
}
struct AudioRoute {
    sink: rodio::Sink,
    /// The previous song while it fades out: its sink, when the fade began, and its length.
    fading: Option<(rodio::Sink, std::time::Instant, f64)>,
    _stream: rodio::OutputStream,
    device: rodio::cpal::Device,
    failed: Arc<std::sync::atomic::AtomicBool>,
}
trait MediaReader: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> MediaReader for T {}
struct RangeClient(reqwest::Client);
impl RangeClient {
    async fn request(&self, url: &reqwest::Url, range: String) -> std::result::Result<reqwest::Response, reqwest::Error> {
        let mut response = self.0.get(url.clone()).header(reqwest::header::RANGE, range).send().await?;
        // Googlevideo supports byte ranges but may omit Accept-Ranges. Advertise
        // support to the spool only after the server proves it with a valid 206.
        if response.status() == reqwest::StatusCode::PARTIAL_CONTENT && response.headers().contains_key(reqwest::header::CONTENT_RANGE) {
            response.headers_mut().insert(reqwest::header::ACCEPT_RANGES, reqwest::header::HeaderValue::from_static("bytes"));
        }
        Ok(response)
    }
}
impl stream_download::http::Client for RangeClient {
    type Url = reqwest::Url;
    type Headers = reqwest::header::HeaderMap;
    type Response = reqwest::Response;
    type Error = reqwest::Error;
    fn create() -> Self { Self(reqwest::Client::builder().no_gzip().build().unwrap_or_default()) }
    async fn get(&self, url: &Self::Url) -> std::result::Result<Self::Response, Self::Error> {
        self.request(url, "bytes=0-".into()).await
    }
    async fn get_range(&self, url: &Self::Url, start: u64, end: Option<u64>) -> std::result::Result<Self::Response, Self::Error> {
        self.request(url, format!("bytes={start}-{}", end.map(|n| n.to_string()).unwrap_or_default())).await
    }
}
fn stream_runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("Audio stream runtime"))
}
fn stream_retry_delay(available_at:Option<f64>,now:f64,age:Duration)->Option<Duration>{
    if let Some(at)=available_at.filter(|v|v.is_finite()){
        if at>now{return Some(Duration::from_secs_f64((at-now).min(30.))+Duration::from_millis(100));}
    }
    if age<Duration::from_secs(2){Some(Duration::from_millis(250))}else{None}
}
#[cfg(test)]mod retry_delay_tests{use super::*;
 #[test]fn follows_reported_availability_without_an_extra_five_seconds(){assert_eq!(stream_retry_delay(Some(102.),100.,Duration::ZERO),Some(Duration::from_millis(2100)));assert_eq!(stream_retry_delay(Some(99.),100.,Duration::ZERO),Some(Duration::from_millis(250)));assert_eq!(stream_retry_delay(Some(99.),100.,Duration::from_secs(10)),None);}
}
fn media_reader(media: &Media) -> Result<(Box<dyn MediaReader>, Option<u64>)> {
    match media {
        Media::File(path) => {
            let file = fs::File::open(path).map_err(|e| e.to_string())?;
            let size = file.metadata().ok().map(|m| m.len());
            Ok((Box::new(file), size))
        }
        Media::Stream(remote) => {
            // Try immediately. Some fresh URLs need a short server warm-up; retry
            // that specific early response once, rather than delaying every song.
            use stream_download::{http::HttpStream, storage::temp::TempStorageProvider, Settings, StreamDownload};
            let reader = stream_runtime().block_on(async {
                // Media byte ranges must never be transparently decompressed.
                let client = reqwest::Client::builder().default_headers(remote.headers.clone()).https_only(true).no_gzip()
                    .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
                    .connect_timeout(Duration::from_secs(5)).read_timeout(Duration::from_secs(10)).build().map_err(|e| e.to_string())?;
                let url:reqwest::Url=remote.url.parse().map_err(|_|"Invalid stream URL")?;
                let mut attempt=HttpStream::new(RangeClient(client.clone()),url.clone()).await;
                let forbidden=matches!(&attempt,Err(stream_download::http::HttpStreamError::ResponseFailure(e)) if e.response().status()==reqwest::StatusCode::FORBIDDEN);
                if forbidden{if let Some(delay)=stream_retry_delay(remote.available_at,SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64(),remote.resolved.elapsed()){
                    tokio::time::sleep(delay).await;attempt=HttpStream::new(RangeClient(client),url).await;
                }}
                let stream=attempt.map_err(|e| match e {
                        stream_download::http::HttpStreamError::FetchFailure(e) => format!("Audio connection: {}", e.without_url()),
                        stream_download::http::HttpStreamError::ResponseFailure(e) => format!("Audio server returned {}. Try playing it again.", e.response().status()),
                    })?;
                StreamDownload::from_stream(stream, TempStorageProvider::default(),
                    Settings::default().prefetch_bytes(32 * 1024).retry_timeout(Duration::from_secs(3))).await
                    .map_err(|_| "Could not buffer this audio stream. Try again.".to_string())
            })?;
            let size = reader.content_length();
            Ok((Box::new(reader), size))
        }
    }
}
struct PreparedAudio { source: Box<dyn rodio::Source<Item=f32>+Send>, duration: f64 }
fn prepare_audio(file: &Media) -> Result<PreparedAudio> {
    use rodio::Source;
    if let Media::Stream(remote)=file{
        let (reader,size)=media_reader(file)?;
        if let Ok(source)=crate::stream_audio::Decoder::new(reader,size,remote.duration){
            let duration=source.total_duration().map(|d|d.as_secs_f64()).unwrap_or(remote.duration);
            return Ok(PreparedAudio{source:Box::new(source),duration});
        }
        // Non-progressive MP4 files keep the existing fully seekable fallback.
    }
    let (reader, size) = media_reader(file)?;
    let mut builder = rodio::Decoder::builder().with_data(BufReader::new(reader)).with_seekable(size.is_some());
    if let Some(size) = size { builder = builder.with_byte_len(size); }
    if matches!(file, Media::Stream(_)) { builder = builder.with_hint("m4a"); }
    let source = builder.build().map_err(|e| e.to_string())?;
    let duration = source.total_duration().map(|d| d.as_secs_f64())
        .unwrap_or_else(|| match file { Media::Stream(r) => r.duration, _ => 0. });
    Ok(PreparedAudio { source:Box::new(source), duration })
}
impl AudioRoute {
    fn open(device: rodio::cpal::Device, volume: f32) -> Result<Self> {
        let failed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let signal = failed.clone();
        // Fallback is restricted to formats on this device, never other outputs.
        let mut stream = rodio::OutputStreamBuilder::from_device(device.clone())
            .map_err(|e| e.to_string())?
            .with_error_callback(move |_| {
                signal.store(true, std::sync::atomic::Ordering::Relaxed);
            })
            .open_stream_or_fallback()
            .map_err(|e| e.to_string())?;
        stream.log_on_drop(false);
        let sink = rodio::Sink::connect_new(stream.mixer());
        sink.set_volume(if std::env::args().any(|a|a=="--online-check"){0.}else{volume});
        Ok(Self {
            sink,
            fading: None,
            _stream: stream,
            device,
            failed,
        })
    }
    fn load(
        &self,
        file: &Media,
        pos: f64,
        playing: bool,
        fx: Arc<Mutex<crate::audio::Effects>>,
    ) -> Result<f64> {
        self.load_prepared(prepare_audio(file)?, pos, playing, fx)
    }
    /// Starts `prepared` on a second sink at silence and fades between the two over `fade`
    /// seconds, with equal-power curves so the loudness stays even.
    fn crossfade_to(&mut self, prepared: PreparedAudio, fade: f64, volume: f32, fx: Arc<Mutex<crate::audio::Effects>>) -> Result<f64> {
        self.end_fade(volume);
        let PreparedAudio { source, duration } = prepared;
        let next = rodio::Sink::connect_new(self._stream.mixer());
        next.set_volume(0.);
        next.append(crate::audio::FxSource::new(source, fx));
        next.play();
        let previous = std::mem::replace(&mut self.sink, next);
        self.fading = Some((previous, std::time::Instant::now(), fade.max(0.05)));
        Ok(duration)
    }
    /// Queues `prepared` right behind the current song on the same sink: no gap at all.
    fn queue_next(&self, prepared: PreparedAudio, fx: Arc<Mutex<crate::audio::Effects>>) -> f64 {
        let PreparedAudio { source, duration } = prepared;
        self.sink.append(crate::audio::FxSource::new(source, fx));
        duration
    }
    /// Advances a running crossfade; `volume` is the player volume.
    fn fade_tick(&mut self, volume: f32) {
        let Some((previous, start, fade)) = &self.fading else { return };
        let t = (start.elapsed().as_secs_f64() / fade).clamp(0., 1.) as f32;
        let quarter = std::f32::consts::FRAC_PI_2;
        previous.set_volume(volume * (t * quarter).cos());
        self.sink.set_volume(volume * (t * quarter).sin());
        if t >= 1. || previous.empty() { self.end_fade(volume); }
    }
    /// Ends any fade at once: the old song stops, the new one plays at full volume.
    fn end_fade(&mut self, volume: f32) {
        if let Some((previous, _, _)) = self.fading.take() {
            previous.stop();
            self.sink.set_volume(volume);
        }
    }
    fn load_prepared(&self, prepared: PreparedAudio, pos: f64, playing: bool, fx: Arc<Mutex<crate::audio::Effects>>) -> Result<f64> {
        let PreparedAudio { source, duration } = prepared;
        self.sink.pause();
        self.sink.stop();
        self.sink.append(crate::audio::FxSource::new(source, fx));
        if pos > 0. {
            self.sink
                .try_seek(Duration::from_secs_f64(pos))
                .map_err(|e| e.to_string())?;
        }
        if playing {
            self.sink.play();
        } else {
            self.sink.pause();
        }
        Ok(duration)
    }
}
fn audio_worker(state: Arc<State>, rx: mpsc::Receiver<Audio>) {
    use std::sync::atomic::Ordering;
    let mut config = audio_preferences();
    let fx = Arc::new(Mutex::new(config.effects.clone()));
    let mut route: Option<AudioRoute> = None;
    let mut file: Option<Media> = None;
    let mut pos = 0.;
    let mut wanted = false;
    let mut pending_track = String::new();
    let mut pending_ready: Option<PreparedAudio> = None;
    let mut checked = std::time::Instant::now() - Duration::from_secs(2);
    let mut dirty: Option<std::time::Instant> = None;
    // An automatic next song waiting for the current one to near its end (crossfade).
    let mut held: Option<(Media, Track, u64, PreparedAudio)> = None;
    // A next song queued behind the current one on the same sink (gapless): track, media,
    // duration, generation, and the sink's queue length when it was added.
    let mut queued: Option<(Track, Media, f64, u64, usize)> = None;
    loop {
        let mut force = false;
        let message = rx.recv_timeout(Duration::from_millis(50));
        // Anything the person does ends a running crossfade straight away.
        if let (Ok(m), Some(r)) = (&message, route.as_mut()) {
            let automatic = matches!(m, Audio::Play(_, _, g, _) if *g == state.transition_generation.load(Ordering::SeqCst));
            if !automatic && matches!(m, Audio::Play(..) | Audio::Stop | Audio::Suspend | Audio::Seek(_) | Audio::Toggle | Audio::Playing(_)) {
                r.end_fade(config.volume);
            }
        }
        match message {
            Ok(Audio::Suspend)=>{if let Some(r)=&route{r.sink.stop();}file=None;wanted=false;pending_ready=None;pos=0.;}
            Ok(Audio::Preparing(generation)) => {
                if generation != state.play_generation.load(Ordering::SeqCst) { continue; }
                // Keep the existing sink alive until the replacement decoder is ready.
                pending_ready = None;
            }
            Ok(Audio::Play(path, track, generation, prepared)) => {
                if generation != state.play_generation.load(Ordering::SeqCst) { continue; }
                if state.transition_generation.compare_exchange(generation, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                    // An automatic next song while the current one still plays: crossfade it in
                    // near the end, or queue it gaplessly right behind.
                    if let Some(r) = route.as_ref().filter(|r| wanted && file.is_some() && !r.sink.empty() && !r.sink.is_paused()) {
                        state.data.lock().unwrap().preparing = false;
                        if crossfade_seconds() < 0.05 {
                            let length = r.sink.len();
                            let duration = r.queue_next(prepared, fx.clone());
                            queued = Some((track, path, duration, generation, length + 1));
                        } else {
                            held = Some((path, track, generation, prepared));
                        }
                        continue;
                    }
                }
                held = None;
                queued = None;
                pending_track = track.id.clone();
                *state.last_local.lock().unwrap()=match &path{Media::File(p)=>Some((track.id.clone(),p.clone())),_=>None};
                file = Some(path);
                pos = 0.;
                wanted = true;
                if let Some(r) = &route {
                    match r.load_prepared(prepared, 0., true, fx.clone()) {
                        Ok(duration) => {
                            if generation != state.play_generation.load(Ordering::SeqCst) { r.sink.stop(); continue; }
                            crate::trace::play_audible(&track.id, if matches!(file, Some(Media::File(_))) {"local file"} else {"native stream"});
                            let mut d = state.data.lock().unwrap();
                            d.duration = duration;
                            d.current = Some(track);
                            d.finished = false;
                            d.pending = None;
                            d.audio.loaded_track = pending_track.clone();
                            d.audio.error.clear();
                            d.preparing = false;
                        }
                        Err(e) => {
                            wanted = false;
                            state.data.lock().unwrap().audio.error = format!("Playback: {e}");
                            let mut d = state.data.lock().unwrap();
                            d.preparing = false;
                            if matches!(file, Some(Media::Stream(_))) { state.streams.lock().unwrap().remove(&track.id); }
                        }
                    }
                } else {
                    { let mut d=state.data.lock().unwrap();d.current=Some(track);d.finished=false;d.pending=None; }
                    pending_ready = Some(prepared);
                    force = true;
                }
            }
            Ok(Audio::Stop) => {
                held = None;
                queued = None;
                state.play_generation.fetch_add(1,Ordering::SeqCst);
                if let Some(r)=&route{r.sink.stop();}wanted=false;file=None;pending_ready=None;pos=0.;
                let mut d=state.data.lock().unwrap();d.pending=None;d.preparing=false;d.current=None;d.finished=false;d.duration=0.;d.audio.loaded_track.clear();
            }
            Ok(Audio::Playing(value)) => {wanted=value;if let Some(r)=&route{if wanted{r.sink.play();}else{r.sink.pause();}}}
            Ok(Audio::Toggle) => {
                wanted = !wanted;
                if let Some(r) = &route {
                    if wanted {
                        r.sink.play();
                    } else {
                        r.sink.pause();
                    }
                }
            }
            Ok(Audio::Volume) => {
                // Apply the latest slider value, never an older queued drag event.
                let v=state.data.lock().unwrap().volume;
                config.volume = v;
                if let Some(r) = &route {
                    r.sink.set_volume(if std::env::args().any(|a|a=="--online-check"){0.}else{v});
                }
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Seek(v)) => {
                if let Some(r) = &route {
                    match r.sink.try_seek(Duration::from_secs_f64(v)) {
                        Ok(()) => pos = v,
                        Err(e) => state.data.lock().unwrap().audio.error = format!("Seek: {e}"),
                    }
                } else {
                    pos = v;
                }
            }
            Ok(Audio::Output(id)) => {
                config.output = id;
                force = true;
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Effects(e)) => {
                *fx.lock().unwrap() = e.clone();
                config.effects = e.clone();
                state.data.lock().unwrap().audio.effects = e;
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Refresh) => force = true,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => (),
        }
        let failed = route
            .as_ref()
            .map(|r| r.failed.load(Ordering::Relaxed))
            .unwrap_or(false);
        if force || failed || checked.elapsed() > Duration::from_secs(1) {
            checked = std::time::Instant::now();
            let devices = output_devices();
            let target = if config.output.is_empty() {
                devices.iter().find(|(d, _)| d.is_default)
            } else {
                devices.iter().find(|(d, _)| d.id == config.output)
            };
            {
                let mut d = state.data.lock().unwrap();
                d.audio.devices = devices.iter().map(|(info, _)| info.clone()).collect();
                d.audio.selected = config.output.clone();
            }
            let changed = match (route.as_ref(), target) {
                (Some(r), Some((_, dev))) => !same_device(&r.device, dev),
                (None, None) => false,
                _ => true,
            };
            if force || failed || changed || route.is_none() {
                if let Some(r) = &route {
                    pos = r.sink.get_pos().as_secs_f64();
                    r.sink.pause();
                }
                let opened=target.ok_or_else(||if config.output.is_empty(){"Windows has no available default output.".to_string()}else{"The selected output is disconnected. Select another device or System default.".to_string()})
                    .and_then(|(info,dev)|AudioRoute::open(dev.clone(),config.volume).map(|r|(info.name.clone(),r)));
                match opened {
                    Ok((name, new)) => {
                        let mut duration = None;
                        let result = if let Some(path) = file.as_ref() {
                            match pending_ready.take() {
                                Some(prepared) => new.load_prepared(prepared, pos, wanted, fx.clone()),
                                None => new.load(path, pos, wanted, fx.clone()),
                            }
                                .map(|d| duration = Some(d))
                        } else {
                            Ok(())
                        };
                        match result {
                            Ok(()) => {
                                let format = format!(
                                    "{} Hz · {} channels",
                                    new._stream.config().sample_rate(),
                                    new._stream.config().channel_count()
                                );
                                route = Some(new);
                                let mut d = state.data.lock().unwrap();
                                d.audio.active = name;
                                if file.is_some() {
                                    crate::trace::play_audible(&pending_track, "native");
                                    d.audio.loaded_track = pending_track.clone();
                                    d.preparing = false;
                                }
                                d.audio.format = format;
                                d.audio.error.clear();
                                if let Some(duration) = duration {
                                    d.duration = duration;
                                }
                            }
                            Err(e) => {
                                route = None;
                                state.data.lock().unwrap().audio.error =
                                    format!("Could not resume audio: {e}");
                                state.data.lock().unwrap().preparing = false;
                            }
                        }
                    }
                    Err(e) => {
                        route = None;
                        let mut d = state.data.lock().unwrap();
                        d.audio.active.clear();
                        d.audio.format.clear();
                        d.audio.error = e;
                        d.preparing = false;
                    }
                }
            }
        }
        // Transitions: start a held crossfade when the current song is close enough to its end,
        // and notice when a gaplessly queued song has taken over.
        let generation_now = state.play_generation.load(Ordering::SeqCst);
        if held.as_ref().is_some_and(|h| h.2 != generation_now) { held = None; }
        if queued.as_ref().is_some_and(|q| q.3 != generation_now) { queued = None; }
        if let Some(r) = route.as_mut() {
            let adopt = |track: Track, duration: f64, local: bool| {
                crate::trace::play_audible(&track.id, if local { "local file" } else { "native stream" });
                let mut d = state.data.lock().unwrap();
                d.audio.loaded_track = track.id.clone();
                d.duration = duration;
                d.current = Some(track);
                d.finished = false;
                d.pending = None;
                d.preparing = false;
                d.position = 0.;
            };
            if held.is_some() && !r.sink.is_paused() {
                let remaining = (state.data.lock().unwrap().duration - r.sink.get_pos().as_secs_f64()).max(0.);
                let fade = crossfade_seconds();
                if r.sink.empty() || remaining <= fade {
                    let (path, track, _, prepared) = held.take().unwrap();
                    let local = matches!(path, Media::File(_));
                    *state.last_local.lock().unwrap() = match &path { Media::File(p) => Some((track.id.clone(), p.clone())), _ => None };
                    pending_track = track.id.clone();
                    file = Some(path);
                    pos = 0.;
                    wanted = true;
                    let volume = if std::env::args().any(|a| a == "--online-check") { 0. } else { config.volume };
                    match r.crossfade_to(prepared, if r.sink.empty() { 0.05 } else { fade.min(remaining) }, volume, fx.clone()) {
                        Ok(duration) => adopt(track, duration, local),
                        Err(e) => state.data.lock().unwrap().audio.error = format!("Playback: {e}"),
                    }
                }
            }
            if queued.as_ref().is_some_and(|q| r.sink.len() < q.4) {
                let (track, path, duration, _, _) = queued.take().unwrap();
                let local = matches!(path, Media::File(_));
                *state.last_local.lock().unwrap() = match &path { Media::File(p) => Some((track.id.clone(), p.clone())), _ => None };
                pending_track = track.id.clone();
                file = Some(path);
                adopt(track, duration, local);
            }
            r.fade_tick(if std::env::args().any(|a| a == "--online-check") { 0. } else { config.volume });
        }
        {
            let mut d = state.data.lock().unwrap();
            #[cfg(windows)] let online=crate::embedded::active();
            #[cfg(not(windows))] let online=false;
            if !online {
            if let Some(r) = &route {
                d.audio.applied_volume=r.sink.volume();
                pos = r.sink.get_pos().as_secs_f64();
                let next_on_the_way = d.preparing && state.transition_generation.load(Ordering::SeqCst) == generation_now && generation_now != 0;
                if r.sink.empty() && wanted && file.is_some() && !next_on_the_way {
                    wanted = false;
                    d.finished=true;
                    if !d.preparing { d.ended=d.ended.wrapping_add(1); }
                }
                d.playing = wanted && !r.sink.is_paused() && !r.sink.empty();
            } else {
                d.playing = false;
            }
            d.position = pos;
            }
        }
        if dirty
            .map(|t| t.elapsed() > Duration::from_millis(400))
            .unwrap_or(false)
        {
            let _ = fs::write(
                data_dir().join("audio.json"),
                serde_json::to_vec(&config).unwrap_or_default(),
            );
            dirty = None;
        }
    }
}
#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    #[ignore = "verifies competing playback routes with generated silent audio"]
    fn startup_race_and_preloaded_selection() {
        use super::*;
        use std::sync::atomic::Ordering::SeqCst;
        let commands=crate::embedded::test_commands();
        init();
        let path=std::env::temp_dir().join(format!("nigtube-race-{}.wav",std::process::id()));
        let bytes=48000u32*2*5;
        let mut wav=Vec::new();wav.extend(b"RIFF");wav.extend((36+bytes).to_le_bytes());wav.extend(b"WAVEfmt ");wav.extend(16u32.to_le_bytes());wav.extend(1u16.to_le_bytes());wav.extend(1u16.to_le_bytes());wav.extend(48000u32.to_le_bytes());wav.extend(96000u32.to_le_bytes());wav.extend(2u16.to_le_bytes());wav.extend(16u16.to_le_bytes());wav.extend(b"data");wav.extend(bytes.to_le_bytes());wav.resize(44+bytes as usize,0);fs::write(&path,wav).unwrap();
        let media=Media::File(path.clone());let track=favourites()[0].clone();
        let generation=app().play_generation.fetch_add(1,SeqCst)+1;
        app().native_race.store(generation,SeqCst);
        {let mut d=app().data.lock().unwrap();d.current=Some(track.clone());d.pending=Some(track.clone());d.preparing=true;}
        crate::embedded::load(&track.id);
        embedded_event(json!({"id":track.id,"error":150}));
        assert!(!crate::embedded::active());assert_eq!(app().play_generation.load(SeqCst),generation);
        assert!(snapshot().preparing,"rejection must keep parallel preparation alive");
        start_prepared(app(),track.clone(),generation,media.clone(),prepare_audio(&media).unwrap());
        let wait=|id:&str|{let t=std::time::Instant::now();while !snapshot().playing||snapshot().preparing||snapshot().audio.loaded_track!=id{assert!(t.elapsed()<Duration::from_secs(5));std::thread::sleep(Duration::from_millis(10));}};
        wait(&track.id);
        // An embedded winner invalidates its pending native decoder.
        let second=favourites()[1].clone();let generation=app().play_generation.fetch_add(1,SeqCst)+1;
        app().native_race.store(generation,SeqCst);
        {let mut d=app().data.lock().unwrap();d.current=Some(second.clone());d.pending=Some(second.clone());d.preparing=true;}
        crate::embedded::load(&second.id);
        embedded_event(json!({"id":second.id,"state":1,"position":0.,"duration":100.}));
        assert_ne!(app().play_generation.load(SeqCst),generation);
        start_prepared(app(),second,generation,media.clone(),prepare_audio(&media).unwrap());
        assert!(crate::embedded::active(),"losing decoder must not stop the winner");
        crate::embedded::leave();
        // Ready songs bypass the embedded startup even when WebView is available.
        let third=favourites()[2].clone();app().ready.lock().unwrap().insert(third.id.clone(),(media.clone(),prepare_audio(&media).unwrap()));
        let started=std::time::Instant::now();play(third.clone(),None);wait(&third.id);
        assert!(!crate::embedded::active());assert!(started.elapsed()<Duration::from_millis(500));
        println!("preloaded selection playing in {:?}; rejection handoff and single winner verified",started.elapsed());
        stop();let _=fs::remove_file(path);drop(commands);
    }
    #[test]
    #[ignore = "opens the real output with generated silent WAV audio"]
    fn pending_handoff_keeps_audio_and_failed_selection_preserves_current() {
        use super::*;
        fn wait_for(check:impl Fn(&Snapshot)->bool){let started=std::time::Instant::now();loop{let s=snapshot();if check(&s){return;}assert!(started.elapsed()<Duration::from_secs(6),"audio state timeout: {:?}",s);std::thread::sleep(Duration::from_millis(30));}}
        fn wav(path:&Path){let frames=22050u32*16;let bytes=frames*2;let mut data=Vec::new();data.extend(b"RIFF");data.extend((36+bytes).to_le_bytes());data.extend(b"WAVEfmt ");data.extend(16u32.to_le_bytes());data.extend(1u16.to_le_bytes());data.extend(1u16.to_le_bytes());data.extend(22050u32.to_le_bytes());data.extend(44100u32.to_le_bytes());data.extend(2u16.to_le_bytes());data.extend(16u16.to_le_bytes());data.extend(b"data");data.extend(bytes.to_le_bytes());data.resize(data.len()+bytes as usize,0);fs::write(path,data).unwrap();}
        let base=std::env::temp_dir().join(format!("nigtube-handoff-{}",std::process::id()));let first=base.with_extension("first.wav");let second=base.with_extension("second.wav");wav(&first);wav(&second);
        init();let tracks=favourites();
        let media=Media::File(first.clone());let prepared=prepare_audio(&media).unwrap();let state=app().clone();let id=tracks[0].id.clone();
        state.warming.lock().unwrap().insert(id.clone());
        let preload=std::thread::spawn(move||{let _guard=WarmGuard{state:state.clone(),id:id.clone()};std::thread::sleep(Duration::from_millis(250));assert!(still_wanted(&state,&id,0));state.ready.lock().unwrap().insert(id,(media,prepared));});
        let started=std::time::Instant::now();play(tracks[0].clone(),Some(base.with_extension("must-not-open.wav").to_string_lossy().into()));warm(Vec::new());
        wait_for(|s|s.playing&&s.audio.loaded_track==tracks[0].id);preload.join().unwrap();assert!(started.elapsed()<Duration::from_secs(2));assert!(snapshot().error.is_empty());
        let original=snapshot().volume;
        for percent in [0.,50.,100.]{let gain=crate::audio::volume_from_percent(percent);volume(gain);wait_for(|s|(s.audio.applied_volume-gain).abs()<0.00001);}
        volume(original);wait_for(|s|(s.audio.applied_volume-original).abs()<0.00001);
        let before=snapshot().position;let generation=app().play_generation.fetch_add(1,std::sync::atomic::Ordering::SeqCst)+1;
        {let mut s=app().data.lock().unwrap();s.preparing=true;s.pending=Some(tracks[1].clone());}
        app().audio.send(Audio::Preparing(generation)).unwrap();std::thread::sleep(Duration::from_millis(350));let during=snapshot();assert!(during.playing);assert_eq!(during.current.unwrap().id,tracks[0].id);assert!(during.position>before+0.15);
        play(tracks[2].clone(),Some(base.with_extension("missing.wav").to_string_lossy().into()));wait_for(|s|!s.preparing&&!s.error.is_empty());let failed=snapshot();assert!(failed.playing);assert_eq!(failed.current.unwrap().id,tracks[0].id);assert!(failed.pending.is_none());
        play(tracks[1].clone(),Some(second.to_string_lossy().into()));wait_for(|s|s.playing&&!s.preparing&&s.current.as_ref().is_some_and(|t|t.id==tracks[1].id));
        let ended=snapshot().ended;seek(15.8);wait_for(|s|s.ended>ended);std::thread::sleep(Duration::from_millis(150));assert_eq!(snapshot().ended,ended+1);assert!(snapshot().finished);
        toggle();wait_for(|s|s.playing&&!s.finished);
        stop();wait_for(|s|s.current.is_none());let _=fs::remove_file(first);let _=fs::remove_file(second);
    }

    use super::*;
    #[test]
    #[ignore = "resolves and buffers a real online audio stream without opening a sink"]
    fn online_stream_decodes_and_seeks_without_mp3_conversion() {
        use rodio::Source;
        init();
        let state = app();
        let generation = state.play_generation.load(std::sync::atomic::Ordering::SeqCst);
        let started = std::time::Instant::now();
        let remote = resolve_stream(state, "JGwWNGJdvx8", Some(generation)).expect("resolve public audio");
        let resolved = started.elapsed();
        let media = Media::Stream(remote);
        let (reader, size) = media_reader(&media).expect("stream connection");
        let connected = started.elapsed();
        let mut decoder=crate::stream_audio::Decoder::new(reader,size,264.).expect("progressive streaming decoder");
        assert!(decoder.next().is_some(), "first decoded sample");
        let first = started.elapsed();
        decoder.try_seek(Duration::from_secs(30)).expect("seek online stream");
        assert!(decoder.next().is_some(), "decoded sample after seek");
        decoder.try_seek(Duration::from_secs(1)).expect("seek backwards");assert!(decoder.next().is_some());
        drop(decoder);
        let warm_start = std::time::Instant::now();
        let (reader, size) = media_reader(&media).expect("warm stream connection");
        let mut warm=crate::stream_audio::Decoder::new(reader,size,264.).expect("warm progressive decoder");
        assert!(warm.next().is_some());
        println!("resolver={resolved:?}; connected={connected:?}; first sample={first:?}; warm={:?}; seek verified; bytes={size:?}", warm_start.elapsed());
    }
    #[test]
    #[ignore="measures cold lookup and decoding for two public songs without opening a sink"]
    fn fast_lookup_starts_two_other_songs(){
        init();
        for id in ["4NRXx6U8ABQ","fLexgOxsZu0"]{let started=std::time::Instant::now();let remote=resolve_stream(app(),id,None).expect("resolve audio");let resolved=started.elapsed();let source=prepare_audio(&Media::Stream(remote)).expect("prepare audio");assert!(source.duration>0.);assert!(source.source.take(16).count()>0);println!("track={id}; resolve={resolved:?}; first_samples={:?}",started.elapsed());}
    }
    #[test]
    #[ignore = "opens real Windows outputs with silent audio"]
    fn hardware_routes_preserve_seek_and_pause() {
        let devices = output_devices();
        assert!(!devices.is_empty(), "No active Windows outputs");
        let default = devices
            .iter()
            .position(|(d, _)| d.is_default)
            .expect("Windows default output");
        let second = if devices.len() > 1 {
            (default + 1) % devices.len()
        } else {
            default
        };
        let path =
            std::env::temp_dir().join(format!("nigtube-audio-test-{}.wav", std::process::id()));
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let _cleanup = Cleanup(path.clone());
        let bytes = 48000u32 * 4 * 10;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&48000u32.to_le_bytes());
        wav.extend_from_slice(&(48000u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&bytes.to_le_bytes());
        wav.resize(44 + bytes as usize, 0);
        fs::write(&path, wav).unwrap();
        let fx = Arc::new(Mutex::new(crate::audio::Effects::default()));
        let first =
            AudioRoute::open(devices[default].1.clone(), 0.).expect("open exact Windows default");
        first
            .load(&Media::File(path.clone()), 2., false, fx.clone())
            .expect("paused seek on default");
        assert!(first.sink.is_paused());
        assert!(first.sink.get_pos().as_secs_f64() >= 1.99);
        let next = AudioRoute::open(devices[second].1.clone(), 0.).expect("open selected output");
        next.load(&Media::File(path.clone()), first.sink.get_pos().as_secs_f64(), false, fx)
            .expect("preserve position on selected output");
        assert!(next.sink.is_paused());
        assert!(next.sink.get_pos().as_secs_f64() >= 1.99);
        next.sink.play();
        std::thread::sleep(Duration::from_millis(350));
        assert!(
            next.sink.get_pos().as_secs_f64() > 2.1,
            "audio clock advances"
        );
        println!("Verified exact-device routing and preserved seek/pause: {} → {} ({} available outputs)",devices[default].0.name,devices[second].0.name,devices.len());
        drop(next);
        drop(first);
    }
    #[test]
    fn accepts_only_video_ids() {
        assert!(valid_id("JGwWNGJdvx8"));
        assert!(!valid_id("../../foo"));
        assert!(!valid_id("https://evil"));
    }
    #[test]
    fn download_folder_is_not_cache() {
        assert_ne!(downloads_dir(), data_dir());
    }
    #[test]
    #[ignore = "downloads and converts an audio file"]
    fn downloads_mp3_to_windows_downloads() {
        init();
        enqueue(favourites()[0].clone()).unwrap();
        let started = std::time::Instant::now();
        loop {
            let snapshot = snapshot();
            let job = &snapshot.jobs[0];
            if job.status == "completed" {
                let file = Path::new(&job.file);
                assert_eq!(file.parent(), Some(downloads_dir().as_path()));
                assert_eq!(file.extension().and_then(|e| e.to_str()), Some("mp3"));
                assert!(fs::metadata(file).unwrap().len() > 100_000);
                println!(
                    "Verified MP3 saved to Downloads ({} bytes)",
                    fs::metadata(file).unwrap().len()
                );
                break;
            }
            assert_ne!(job.status, "failed", "{}", job.error);
            assert!(
                started.elapsed() < Duration::from_secs(120),
                "Download timeout"
            );
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}

pub fn restore_music_connection()->Result<()>{
    crate::music::home()?;
    app().data.lock().unwrap().connected=true;
    Ok(())
}
pub fn connect_music_browser(raw: String) -> Result<()> {
    let result = crate::music::connect_browser(&raw);
    if result.is_ok() {
        app().data.lock().unwrap().connected = true;
    }
    result
}

pub fn history() -> Vec<Recent> {
    fs::read(data_dir().join("recent.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
pub fn save_history(history: &[Recent]) {
    let _ = fs::write(
        data_dir().join("recent.json"),
        serde_json::to_vec(history).unwrap_or_default(),
    );
}
#[cfg(test)]
mod session_cookie_tests {
    use super::*;
    #[test]
    fn writes_youtube_cookie_file_and_removes_it() {
        let dir = std::env::temp_dir().join(format!("nigtube-cookie-test-{}", std::process::id()));
        let file = SessionCookies::write_header("SAPISID=abc/1; __Secure-3PAPISID=x=y; bad\tname=1; PREF=f6=40; novalue", &dir).unwrap();
        let path = file.0.clone();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# Netscape HTTP Cookie File\n"));
        assert!(text.contains(".youtube.com\tTRUE\t/\tTRUE\t"));
        assert!(text.contains("\tSAPISID\tabc/1\n"));
        assert!(text.contains("\t__Secure-3PAPISID\tx=y\n"));
        assert!(text.contains("\tPREF\tf6=40\n"));
        assert!(!text.contains("bad"));
        assert_eq!(text.lines().count(), 4);
        drop(file);
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }
    #[test]
    fn empty_header_writes_nothing() {
        assert!(SessionCookies::write_header("  ; novalue", &std::env::temp_dir()).is_none());
    }
    #[test]
    fn spots_the_bot_check() {
        assert!(is_bot_check("Could not start this stream: ERROR: [youtube] h-zuG75Ds-w: Sign in to confirm you\u{2019}re not a bot. This helps protect our community."));
        assert!(!is_bot_check("Could not start this stream: ERROR: Video unavailable"));
    }
}
