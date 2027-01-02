use crate::hold::Hold;
use crate::model::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufReader, Read, Seek, Write},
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
    /// A song shown but not loaded yet (the last one of the previous session), and where in it
    /// to start.
    resume: Mutex<Option<(String, f64)>>,
    /// A song that is to come in where friends hear it by the time it is ready, and its id.
    join: Mutex<Option<(String, Join)>>,
    /// The song that follows in the queue, as far as is known.
    coming: Mutex<Option<Track>>,
}
/// Tells where a song is to come in now, and whether it is to sound already.
pub type Join = Box<dyn Fn() -> (f64, bool) + Send>;
#[derive(Clone)]
struct ResolvedStream {
    url: String,
    headers: reqwest::header::HeaderMap,
    duration: f64,
    resolved: std::time::Instant,
    available_at: Option<f64>,
    /// How long the signed URL stays usable (from its `expire` parameter).
    ttl: Duration,
    /// Resolved by the direct player lookup rather than yt-dlp, with this visitor ID.
    direct: bool,
    visitor: String,
    /// The YouTube video id, so a URL the audio server refuses mid-song can be replaced.
    video: String,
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
#[cfg_attr(not(windows), allow(dead_code, reason = "sent only by the embedded player, on Windows"))]
enum Audio {
    Suspend,
    Play(Media, Track, u64, PreparedAudio),
    Toggle,
    Playing(bool),
    Stop,
    Volume,
    Seek(f64),
    Output(String),
    Effects(crate::audio::Effects),
    Crossfade(f32),
    Mixing(bool),
    /// Lossless songs go straight to the sound card.
    Exact(bool),
    Shape(crate::audio::Shape),
    /// Another speed than the person's own, and how much faster or slower still to catch up.
    Follow(Option<(f32, f32)>),
    /// A song on show, paused at a place in it. Nothing is loaded.
    Show(Track, f64, f64),
    Refresh,
}
pub(crate) fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_default()
        .join("NIGTUBE-Rust")
}
fn default_downloads_dir() -> PathBuf {
    // Linux names one only when the desktop has set it up.
    dirs::download_dir().or_else(|| dirs::home_dir().map(|h| h.join("Downloads"))).unwrap_or_else(data_dir)
}
/// Where downloads are saved: the folder chosen in Settings, while it exists, else the
/// computer's Downloads folder.
fn downloads_dir() -> PathBuf {
    if cfg!(test) { return default_downloads_dir(); }
    fs::read_to_string(data_dir().join("download-folder.txt")).ok()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| !p.as_os_str().is_empty() && p.is_dir())
        .unwrap_or_else(default_downloads_dir)
}
/// Saves downloads to `folder` from now on; `None` goes back to the Downloads folder.
pub fn set_download_folder(folder: Option<PathBuf>) {
    let file = data_dir().join("download-folder.txt");
    match &folder {
        Some(path) => { let _ = crate::store::write(&file, path.to_string_lossy().as_bytes()); }
        None => { let _ = fs::remove_file(&file); }
    }
    app().data.hold().folder = downloads_dir().to_string_lossy().into();
}
/// Whether downloads go to a folder chosen in Settings.
pub fn custom_download_folder() -> bool {
    downloads_dir() != default_downloads_dir()
}
/// The system folder picker, starting in `start`. Blocks until the person chooses or cancels, so
/// call it off the UI thread.
#[cfg(windows)]
fn pick(title: &str, start: &Path, pictures: bool) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::core::HSTRING;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            let options = dialog.GetOptions().ok()?;
            dialog.SetOptions(if pictures { options | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST } else { options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM }).ok()?;
            if pictures { let _ = dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: windows::core::w!("Pictures"), pszSpec: windows::core::w!("*.jpg;*.jpeg;*.png;*.webp") }]); }
            let _ = dialog.SetTitle(&HSTRING::from(title));
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start.as_os_str()), None) { let _ = dialog.SetFolder(&item); }
            dialog.Show(None).ok()?;
            let item = dialog.GetResult().ok()?;
            let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = name.to_string().ok();
            CoTaskMemFree(Some(name.0 as *const _));
            path.map(PathBuf::from)
        })();
        if started { CoUninitialize(); }
        result
    }
}
#[cfg(not(windows))]
fn pick(_title: &str, _start: &Path, _pictures: bool) -> Option<PathBuf> { None }
fn pick_folder(title: &str, start: &Path) -> Option<PathBuf> { pick(title, start, false) }
/// A picture for a song's cover, looked for beside the song first.
pub fn pick_picture(start: &Path) -> Option<PathBuf> { pick("Choose a cover", start, true) }
pub fn pick_download_folder() -> Option<PathBuf> { pick_folder("Choose where SkewPlay saves downloads", &downloads_dir()) }
pub fn pick_music_folder() -> Option<PathBuf> { pick_folder("Choose a folder with music", &music_dir().unwrap_or_default()) }
/// The computer's own Music folder.
pub fn music_dir() -> Option<PathBuf> { dirs::audio_dir().filter(|d| d.is_dir()) }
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
pub(crate) fn http() -> Result<reqwest::blocking::Client> {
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
                        "Sign-in cancelled. Return to SkewPlay.",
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
                "SkewPlay connected. You can close this tab and return to the app.",
            ));
            app().data.hold().connected = true;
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
    app().data.hold().connected = false;
    Ok(())
}
/// The account's playlists, as collections to open.
pub fn playlists() -> Result<Page> {
    if crate::music::has_browser_session() { return crate::music::playlists(); }
    if tokens().is_err() { return Err("Sign in to see your playlists.".into()); }
    let mut tracks = google_playlists()?;
    for t in &mut tracks { t.id = format!("browse:VL{}", t.id); }
    Ok(Page { tracks, ..Default::default() })
}
/// An album, playlist or artist, by its YouTube Music browse id.
pub fn collection(id: &str) -> Result<Page> {
    if crate::spotify::is(id) { return crate::spotify::web::browse(id); }
    crate::music::browse(id).or_else(|error| match id.strip_prefix("VL") {
        // A private playlist of an account connected through Google rather than YouTube Music.
        Some(list) if !crate::music::has_browser_session() && tokens().is_ok() => playlist(list.to_owned()).map(|tracks| Page { tracks, ..Default::default() }),
        _ => Err(error),
    })
}
/// Every item of a YouTube Data API list, following its pages.
fn google_list(route: &str, query: &[(&str, &str)]) -> Result<Vec<Value>> {
    let token = access_token()?;
    let (mut items, mut page) = (Vec::new(), String::new());
    for _ in 0..40 {
        let mut request = http()?.get(format!("https://www.googleapis.com/youtube/v3/{route}")).query(&[("part", "snippet"), ("maxResults", "50")]).query(query).bearer_auth(&token);
        if !page.is_empty() { request = request.query(&[("pageToken", &page)]); }
        let value: Value = request.send().and_then(|r| r.json()).map_err(|e| e.without_url().to_string())?;
        if let Some(error) = value.get("error") { return Err(error["message"].as_str().unwrap_or("YouTube request failed").into()); }
        items.extend(value["items"].as_array().cloned().unwrap_or_default());
        match value["nextPageToken"].as_str() { Some(next) => page = next.to_owned(), None => break }
    }
    Ok(items)
}
fn google_playlists() -> Result<Vec<Track>> {
    Ok(google_list("playlists", &[("mine", "true")])?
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
            ..Default::default()
        })
        .collect())
}
fn playlist(id: String) -> Result<Vec<Track>> {
    Ok(google_list("playlistItems", &[("playlistId", &id)])?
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
                ..Default::default()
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
                .map(|e| e.eq_ignore_ascii_case("mp3") || e.eq_ignore_ascii_case("m4a"))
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
                        ..Default::default()
                    },
                    status: "completed".into(),
                    progress: 100.,
                    file: p.to_string_lossy().into(),
                    ..Default::default()
                });
            }
        }
    }
    for job in &mut jobs{if job.track.id.is_empty()&&!job.file.is_empty(){job.track.id=format!("local:{}",job.file);}}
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
                crossfade: audio_config.crossfade,
                mixing: audio_config.mixing,
                exact: audio_config.exact,
                shape: audio_config.shape,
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
        resume: Mutex::new(None),
        join: Mutex::new(None),
        coming: Mutex::new(None),
    });
    APP.set(state.clone()).ok();
    let download_state = state.clone();
    std::thread::spawn(move || {
        for key in rx {
            let (state, id) = (download_state.clone(), key.clone());
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || process_download(state, key))).is_err() {
                *download_state.active_key.hold() = None;
                set_job(&download_state, &id, |j| { j.status = "failed".into(); j.error = "Something went wrong while saving this song. Retry to try again.".into(); });
                save_jobs(&download_state);
            }
        }
    });
    // A song that breaks the player must not end playback for good: start the player afresh.
    std::thread::spawn(move || while std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| audio_worker(state.clone(), &arx))).is_err() {
        let mut d = state.data.hold();
        d.playing = false;
        d.preparing = false;
        d.pending = None;
        d.error = "This song could not be played.".into();
        d.failed = d.failed.wrapping_add(1);
    });
    std::thread::spawn(|| { check_files(); crate::lyrics::store::trim(); });
}
/// The song that is loaded and where it is now, without a copy of everything else.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn place() -> (String, f64) { let d = snapshot(); (d.current.as_ref().map(|t| t.id.clone()).unwrap_or_default(), d.now()) }
/// The title and artist of the loaded song, if it isn't `other`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn names(other: &str) -> Option<(String, String)> {
    let d = app().data.hold();
    d.current.as_ref().filter(|t| t.id != other).map(|t| (crate::lyrics::clean(t).0, crate::presentation::artist(t)))
}
pub fn snapshot() -> Snapshot {
    let mut d = app().data.hold().clone();
    d.spotify = crate::spotify::active();
    if d.spotify { (d.position, d.position_at) = (if d.finished { d.duration } else { crate::spotify::place() }, Some(std::time::Instant::now())); }
    d
}
pub fn current() -> Option<Track> { app().data.hold().current.clone() }
pub fn redraw() { if let Some(window) = WINDOW.get() { window.request_repaint(); } }

/// Spotify takes over the sound: everything else falls silent, and the song is on its way.
pub fn spotify_begins(track: &Track) {
    let state = app();
    state.play_generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    state.native_race.store(0, std::sync::atomic::Ordering::SeqCst);
    *state.resume.hold() = None;
    #[cfg(windows)] if crate::embedded::active() { crate::embedded::leave(); }
    let _ = state.audio.send(Audio::Suspend);
    {
        let mut d = state.data.hold();
        if !track.id.is_empty() { d.current = Some(track.clone()); d.pending = Some(track.clone()); d.duration = track.seconds as f64; }
        (d.preparing, d.playing, d.waiting, d.finished) = (true, false, false, false);
        d.audio.loaded_track.clear();
        d.error.clear();
    }
    redraw();
}
pub fn spotify_shows(change: impl FnOnce(&mut Snapshot)) { change(&mut app().data.hold()); redraw(); }
pub fn spotify_failed(why: &str) {
    spotify_shows(|d| { (d.preparing, d.playing, d.waiting, d.pending) = (false, false, false, None); d.error = why.into(); d.failed = d.failed.wrapping_add(1); });
}
/// The volume was changed in another of Spotify's apps.
pub fn spotify_volume(v: f32) {
    if app().volume_edit.hold().elapsed() < Duration::from_millis(1500) || (app().data.hold().volume - v).abs() < 0.006 { return; }
    app().data.hold().volume = v;
    let _ = app().audio.send(Audio::Volume);
}
pub fn preferences() -> Value {
    fs::read(data_dir().join("appearance.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}
pub fn save_preferences(value: Value) {
    let _ = crate::store::write(&data_dir().join("appearance.json"), value.to_string().as_bytes());
}
fn save_jobs(state: &State) {
    if let Ok(data) = state.data.lock() {
        if let Ok(jobs) = serde_json::to_vec(&data.jobs) { let _ = crate::store::write(&data_dir().join("downloads.json"), &jobs); }
    }
}
pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
/// The version a yt-dlp reports: the one at `exe`, or the one in use. It gets a minute, since
/// Windows may scan a program it hasn't seen before.
pub(crate) fn ytdlp_version(exe: Option<&Path>) -> Option<String> {
    let mut child = match exe { Some(path) => command_at(path), None => command("yt-dlp.exe") }
        .args(["--ignore-config", "--version"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut said = String::new();
                child.stdout.take()?.read_to_string(&mut said).ok()?;
                return status.success().then_some(said);
            }
            Ok(None) if start.elapsed() < Duration::from_secs(60) => std::thread::sleep(Duration::from_millis(100)),
            _ => { let _ = child.kill(); let _ = child.wait(); return None; }
        }
    }
}
fn executable(name: &str) -> PathBuf {
    if name == "yt-dlp.exe" { if let Some(newer) = crate::ytdlp::newest() { return newer; } }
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
fn command(name: &str) -> Command { command_at(&executable(name)) }
fn command_at(program: &Path) -> Command {
    let mut c = Command::new(program);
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
pub fn enqueue(track: Track) -> Result<()> {
    if !valid_id(&track.id) {
        return Err("Select a song first".into());
    }
    let state = app();
    let key = format!("{}-{}", now(), rand::random::<u32>());
    {
        let mut data = state.data.hold();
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
        let mut data = state.data.hold();
        if let Some(j) = data.jobs.iter_mut().find(|j| {
            j.key == key && ["queued", "downloading", "converting"].contains(&j.status.as_str())
        }) {
            j.status = "cancelled".into();
        }
    }
    if let Some(c) = state.child.hold().as_mut() {
        let active = state.active_key.hold().as_ref() == Some(&key);
        if active {
            let _ = c.kill();
        }
    }
    save_jobs(state);
}
pub fn retry(key: String) -> Result<()> {
    let state=app();
    if state.active_key.hold().as_ref()==Some(&key){return Err("Cancellation is finishing. Retry shortly.".into());}
    {let mut data=state.data.hold();let job=data.jobs.iter_mut().find(|j|j.key==key).ok_or("Download not found")?;
     if !["failed","cancelled"].contains(&job.status.as_str())&&!job.missing{return Err("This download is already active or completed".into());}
     job.status="queued".into();job.progress=0.;job.error.clear();}
    save_jobs(state);state.downloads.send(key).map_err(|e|e.to_string())
}
fn set_job(state: &State, key: &str, change: impl FnOnce(&mut Job)) {
    if let Some(j) = state.data.hold().jobs.iter_mut().find(|j| j.key == key) { change(j); }
}
/// "Title - Artist [id].m4a", with characters Windows refuses in file names replaced.
fn download_name(track: &Track) -> String {
    let artist = if track.artist.trim().is_empty() { String::new() } else { format!(" - {}", track.artist.trim()) };
    let base: String = format!("{}{artist}", track.title.trim()).chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c })
        .collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let base: String = base.chars().take(150).collect();
    let base = base.trim_end_matches(['.', ' ']);
    let base = if base.is_empty() { "Song" } else { base };
    format!("{base} [{}].m4a", track.id)
}
/// Saves a resolved stream to `path` in 4 MiB ranges (one long request gets throttled),
/// reporting progress in percent and stopping when `cancelled` turns true.
fn save_stream(stream: &ResolvedStream, path: &Path, progress: &dyn Fn(f32), cancelled: &dyn Fn() -> bool) -> Result<()> {
    const CHUNK: u64 = 4 * 1024 * 1024;
    // Plain HTTP only for the local test server.
    let client = reqwest::blocking::Client::builder().default_headers(stream.headers.clone()).https_only(!cfg!(test)).no_gzip()
        .connect_timeout(Duration::from_secs(8)).timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
    let mut file = fs::File::create(path).map_err(|e| e.to_string())?;
    let (mut offset, mut total) = (0u64, None::<u64>);
    while total.is_none_or(|t| offset < t) {
        if cancelled() { return Err("Cancelled".into()); }
        let mut tries = 0;
        let mut response = loop {
            let r = client.get(&stream.url).header(reqwest::header::RANGE, format!("bytes={offset}-{}", offset + CHUNK - 1)).send();
            match r {
                Ok(r) if r.status().is_success() => break r,
                // An address from yt-dlp can refuse its first request for a moment.
                Ok(r) if r.status() == reqwest::StatusCode::FORBIDDEN && offset == 0 && tries == 0 && !stream.direct => { tries += 1; std::thread::sleep(Duration::from_secs(2)); }
                Ok(r) if r.status().is_server_error() && tries < 2 => { tries += 1; std::thread::sleep(Duration::from_secs(1)); }
                Ok(r) => return Err(format!("Audio server returned {}", r.status())),
                Err(_) if tries < 2 => { tries += 1; std::thread::sleep(Duration::from_secs(1)); }
                Err(e) => return Err(format!("Download connection: {}", e.without_url())),
            }
        };
        if total.is_none() {
            total = response.headers().get(reqwest::header::CONTENT_RANGE).and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit('/').next()).and_then(|v| v.parse().ok())
                .or_else(|| (response.status() == reqwest::StatusCode::OK).then(|| response.content_length()).flatten());
        }
        let before = offset;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            if cancelled() { return Err("Cancelled".into()); }
            let n = response.read(&mut buffer).map_err(|e| format!("Download interrupted: {e}"))?;
            if n == 0 { break; }
            file.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
            offset += n as u64;
            if let Some(t) = total { progress(offset as f32 / t.max(1) as f32 * 100.); }
        }
        if offset == before { break; }
        if response.status() == reqwest::StatusCode::OK { break; }
    }
    if offset == 0 { return Err("The audio server sent no data".into()); }
    if total.is_some_and(|t| offset < t) { return Err("Download ended early. Retry to continue.".into()); }
    file.flush().map_err(|e| e.to_string())
}
/// Puts the song's details and cover into its file. The song is saved without them if that fails.
fn add_tags(file: &Path, track: &Track) {
    // A download is one song; anything far larger isn't worth holding in memory.
    if fs::metadata(file).map_or(true, |m| m.len() > 256 * 1024 * 1024) { return; }
    let cover = cover_url(&track.image).and_then(|url| {
        let response = http().ok()?.get(url).send().ok()?.error_for_status().ok()?;
        crate::cover_loader::jpeg(&response.bytes().ok()?, 600)
    }).unwrap_or_default();
    let title = crate::lyrics::clean(track).0;
    let artist = crate::presentation::artist(track);
    let tags = crate::tags::Tags { title: &title, artist: &artist, album: &track.album, cover: &cover };
    let Some(tagged) = fs::read(file).ok().and_then(|bytes| crate::tags::tagged(&bytes, &tags)) else { return };
    let _ = crate::store::write(file, &tagged);
}
/// A cover's address at a size worth keeping.
fn cover_url(image: &str) -> Option<String> {
    if !image.starts_with("https://") { return None; }
    match image.rsplit_once('=') {
        Some((base, size)) if image.contains(".googleusercontent.com/") && size.starts_with(['w', 's']) => Some(format!("{base}=w600-h600-l90-rj")),
        _ => Some(image.into()),
    }
}
/// A song of the person's own got other names or another cover.
pub fn renamed(track: &Track) {
    let mut d = app().data.hold();
    let d = &mut *d;
    for song in [&mut d.current, &mut d.pending].into_iter().flatten() { if song.id == track.id { *song = track.clone(); } }
}
/// Takes a download off the list and its file, if any, off the computer: on Windows it goes to
/// the Recycle Bin. A song still being saved is stopped instead, with `cancel`.
pub fn delete(key: &str) -> Result<()> {
    let state = app();
    let job = state.data.hold().jobs.iter().find(|j| j.key == key).cloned().ok_or("Download not found")?;
    if ["queued", "downloading", "converting"].contains(&job.status.as_str()) { return Err("This song is still being saved".into()); }
    let file = Path::new(&job.file);
    if job.status == "completed" && !job.file.is_empty() && file.is_file() {
        recycle(file).map_err(|e| format!("Could not delete the file: {e}"))?;
    }
    state.data.hold().jobs.retain(|j| j.key != key);
    save_jobs(state);
    Ok(())
}
#[cfg(windows)]
fn recycle(file: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    // A list of paths, each ending in a zero, with one more at the end.
    let from: Vec<u16> = file.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: windows::core::PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    let result = unsafe { SHFileOperationW(&mut operation) };
    if result == 0 && !operation.fAnyOperationsAborted.as_bool() && !file.exists() { Ok(()) } else { Err(format!("Windows refused (code {result}). It may be open in another program.")) }
}
#[cfg(not(windows))]
fn recycle(file: &Path) -> Result<()> { fs::remove_file(file).map_err(|e| e.to_string()) }
#[cfg(test)]
pub(crate) fn check_decodes(file: &Path, at_least: f64) {
    let audio = prepare_audio(&Media::File(file.into())).expect("decode");
    assert!(audio.duration >= at_least, "duration {}", audio.duration);
    assert!(audio.first(48000).iter().any(|s| s.abs() > 0.01), "silent");
}
fn process_download(state: Arc<State>, key: String) {
    let job = state.data.hold().jobs.iter().find(|j| j.key == key).cloned();
    let Some(job) = job else { return };
    if job.status != "queued" { return; }
    let temp = data_dir().join("temporary").join(&key);
    *state.active_key.hold() = Some(key.clone());
    set_job(&state, &key, |j| { j.status = "downloading".into(); j.progress = 0.; });
    let cancelled = || state.data.hold().jobs.iter().any(|j| j.key == key && j.status == "cancelled");
    // The same lookup playback uses (direct, then yt-dlp, then the signed-in session), and
    // YouTube's own AAC audio saved as M4A: no ffmpeg or Node.js needed on this computer.
    let result = (|| -> Result<PathBuf> {
        fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
        let part = temp.join("audio.m4a");
        let mut stream = get_stream(&state, &job.track.id, None)?;
        let mut fetched = save_stream(&stream, &part, &|p| set_job(&state, &key, |j| if j.status == "downloading" { j.progress = p.min(99.); }), &cancelled);
        if matches!(&fetched, Err(e) if e.contains("403")) && !cancelled() {
            if stream.direct { crate::player_api::refused(&stream.visitor); }
            stream = get_stream_via(&state, &job.track.id, None, Some(&stream), !stream.direct)?;
            fetched = save_stream(&stream, &part, &|p| set_job(&state, &key, |j| if j.status == "downloading" { j.progress = p.min(99.); }), &cancelled);
        }
        fetched?;
        add_tags(&part, &job.track);
        // Copied beside the target first, so the folder never holds half a song under its name.
        let target = downloads_dir().join(download_name(&job.track));
        let partial = target.with_extension("m4a.part");
        fs::copy(&part, &partial).and_then(|_| crate::store::replace(&partial, &target)).map_err(|e| { let _ = fs::remove_file(&partial); e.to_string() })?;
        Ok(target)
    })();
    let _ = fs::remove_dir_all(&temp);
    {
        let mut data = state.data.hold();
        if let Some(j) = data.jobs.iter_mut().find(|j| j.key == key) {
            if j.status != "cancelled" {
                match result {
                    Ok(file) => {
                        j.file = file.to_string_lossy().into();
                        j.progress = 100.;
                        j.missing = false;
                        j.status = "completed".into()
                    }
                    Err(e) => {
                        j.status = "failed".into();
                        j.error = e
                    }
                }
            }
        }
    }
    *state.active_key.hold() = None;
    save_jobs(&state);
}
/// Plays with SkewPlay's own audio engine. The online (WebView2) player is only a fallback
/// for songs the engine cannot open, since keeping a browser page alive for every song costs
/// far more memory than the song itself.
pub fn play(track: Track, file: Option<String>) { crate::trace::play_requested(&track.id); play_route(track,file,false); }
/// The fallback: the song in the online player, with no race against the audio engine.
#[cfg(windows)]
fn play_embedded(state: &Arc<State>, track: Track) {
    state.play_generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    state.native_race.store(0, std::sync::atomic::Ordering::SeqCst);
    let mut d = state.data.hold();
    d.current = Some(track.clone()); d.pending = Some(track.clone()); d.preparing = true;
    d.playing = false; d.finished = false; d.position = 0.; d.duration = 0.; d.error.clear();
    crate::embedded::load(&track.id);
    let _ = state.audio.send(Audio::Suspend);
    crate::embedded::control("volume", (d.volume * 100.) as f64);
}
#[cfg_attr(not(windows), allow(unused_variables))]
fn play_route(track: Track, file: Option<String>, prefer_embed:bool) {
    if crate::spotify::is(&track.id) {
        let joined = app().join.hold().take().filter(|(id, _)| *id == track.id).map(|(_, at)| at().0);
        let from = joined.unwrap_or_else(|| app().resume.hold().as_ref().filter(|(id, _)| *id == track.id).map_or(0., |(_, at)| *at));
        crate::spotify::play(track, from);
        return;
    }
    crate::spotify::leave();
    #[cfg(windows)]{
        let local=file.is_some()||app().last_local.hold().as_ref().is_some_and(|(id,p)|id==&track.id&&p.exists())||app().data.hold().jobs.iter().any(|j|j.track.id==track.id&&j.status=="completed");
        if prefer_embed&&!local&&valid_id(&track.id)&&!crate::embedded::prefer_native(&track.id)&&!app().ready.hold().contains_key(&track.id){
            if !crate::embedded::available(){play_route(track,file,false);return;}
            let state=app().clone();
            let generation=state.play_generation.fetch_add(1,std::sync::atomic::Ordering::SeqCst)+1;
            state.native_race.store(generation,std::sync::atomic::Ordering::SeqCst);
            {
                let mut d=state.data.hold();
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
    { let mut resume = state.resume.hold(); if resume.as_ref().is_some_and(|(id, _)| *id != track.id) { *resume = None; } }
    { let mut join = state.join.hold(); if join.as_ref().is_some_and(|(id, _)| *id != track.id) { *join = None; } }
    {let d=state.data.hold();if d.preparing&&d.pending.as_ref().is_some_and(|t|t.id==track.id){return;}}
    let generation = state.play_generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    {
        let mut data = state.data.hold();
        data.pending = Some(track.clone());
        data.preparing = true;
        data.error.clear();
    }
    state.native_race.store(0,std::sync::atomic::Ordering::SeqCst);
    prepare_selection(state,track,file,generation);
}
fn start_prepared(state:&State,track:Track,generation:u64,media:Media,prepared:PreparedAudio){
    // Serialize the two ready notifications: only the current selection may win.
    let _data=state.data.hold();
    if state.play_generation.load(std::sync::atomic::Ordering::SeqCst)!=generation{return;}
    #[cfg(windows)] if crate::embedded::active(){crate::embedded::leave();}
    state.native_race.compare_exchange(generation,0,std::sync::atomic::Ordering::SeqCst,std::sync::atomic::Ordering::SeqCst).ok();
    let _=state.audio.send(Audio::Play(media,track,generation,prepared));
}
fn prepare_selection(state:Arc<State>,track:Track,file:Option<String>,generation:u64){
    std::thread::spawn(move || {
        // Join an existing preload instead of opening a second stream and decoder.
        let mut warming=state.warming.hold();
        while warming.contains(&track.id){
            if state.play_generation.load(std::sync::atomic::Ordering::SeqCst)!=generation{return;}
            warming=state.warm_ready.wait_timeout(warming,Duration::from_millis(50)).unwrap_or_else(|e|e.into_inner()).0;
        }
        drop(warming);
        if state.play_generation.load(std::sync::atomic::Ordering::SeqCst)!=generation{return;}
        if let Some((media, prepared)) = state.ready.hold().remove(&track.id) {
            if state.play_generation.load(std::sync::atomic::Ordering::SeqCst) == generation {
                start_prepared(&state,track,generation,media,prepared);
            }
            return;
        }
        let result = (|| -> Result<Media> {
            if let Some(file) = file.map(PathBuf::from).filter(|p| p.is_file()).or_else(|| local_file(&state, &track.id)) { return Ok(Media::File(file)); }
            // Without its file, a download plays online; a song that was only ever a file can't.
            if !valid_id(&track.id) { return Err("The local file was moved or deleted".into()); }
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
                state.streams.hold().remove(&track.id);
                let mut d = state.data.hold();
                if state.play_generation.load(std::sync::atomic::Ordering::SeqCst)!=generation{return;}
                state.native_race.compare_exchange(generation,0,std::sync::atomic::Ordering::SeqCst,std::sync::atomic::Ordering::SeqCst).ok();
                #[cfg(windows)] if crate::embedded::active(){return;}
                #[cfg(windows)]
                if valid_id(&track.id) && crate::embedded::available() && !crate::embedded::prefer_native(&track.id)
                    && !error.contains("cancelled") && !error.contains("local file") {
                    crate::trace::log("play.fallback", format_args!("{}: {error}; trying the online player", track.id));
                    drop(d);
                    play_embedded(&state, track);
                    return;
                }
                d.preparing = false;
                d.pending = None;
                d.error = error;
                d.failed = d.failed.wrapping_add(1);
            }
        }
    });
}
/// The song's saved file, if it was downloaded and the file is still there. A file that is gone
/// is marked, so its row says so and nothing waits for it again.
fn local_file(state: &State, id: &str) -> Option<PathBuf> {
    if let Some(path) = crate::files::path_of(id) { return path.is_file().then_some(path); }
    let last = state.last_local.hold().as_ref().filter(|(i, _)| i == id).map(|(_, p)| p.clone());
    if let Some(path) = last.filter(|p| p.is_file()) { return Some(path); }
    let mut d = state.data.hold();
    d.jobs.iter_mut().filter(|j| j.track.id == id && j.status == "completed").find_map(|j| {
        let path = PathBuf::from(&j.file);
        j.missing = !path.is_file();
        (!j.missing).then_some(path)
    })
}
/// Notes which saved files are still in place. Reads the disk, so call it off the UI thread.
pub fn check_files() {
    let state = app();
    let files: Vec<_> = state.data.hold().jobs.iter().filter(|j| j.status == "completed").map(|j| (j.key.clone(), j.file.clone())).collect();
    let found: std::collections::HashMap<_, _> = files.into_iter().map(|(key, file)| (key, Path::new(&file).is_file())).collect();
    for j in &mut state.data.hold().jobs { if let Some(there) = found.get(&j.key) { j.missing = !there; } }
}
static WINDOW: OnceLock<eframe::egui::Context> = OnceLock::new();
/// The window to redraw when playback or a download changes, so it needn't keep checking.
pub fn wake_with(ctx: eframe::egui::Context) { let _ = WINDOW.set(ctx); }
/// Everything shown that can change without the person doing something, except the position.
fn fingerprint(d: &Snapshot) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (d.playing, d.preparing, d.waiting, d.finished, d.connected, d.ended, d.failed).hash(&mut h);
    (&d.audio.quality, &d.audio.straight, &d.audio.note, d.audio.turned.to_bits()).hash(&mut h);
    (&d.error, &d.audio.error, &d.audio.active, &d.audio.loaded_track, d.audio.devices.len(), d.duration as u64).hash(&mut h);
    d.current.as_ref().map(|t| &t.id).hash(&mut h);
    d.pending.as_ref().map(|t| &t.id).hash(&mut h);
    for j in &d.jobs { (&j.status, j.progress as u32, j.missing).hash(&mut h); }
    h.finish()
}
static DEVICES_SHOWN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn uptime() -> u64 { static START: OnceLock<std::time::Instant> = OnceLock::new(); START.get_or_init(std::time::Instant::now).elapsed().as_secs() + 10 }
/// Called while the list of outputs is on screen: it is kept up to date only then.
pub fn devices_shown() { DEVICES_SHOWN.store(uptime(), std::sync::atomic::Ordering::Relaxed); }
pub fn clear_error() { app().data.hold().error.clear(); }
struct WarmGuard { state:Arc<State>, id:String }
impl WarmGuard {
    /// `None` if the song is being warmed up already.
    fn new(state: &Arc<State>, id: &str) -> Option<Self> { state.warming.hold().insert(id.to_owned()).then(|| Self { state: state.clone(), id: id.to_owned() }) }
}
impl Drop for WarmGuard {fn drop(&mut self){self.state.warming.hold().remove(&self.id);self.state.warm_ready.notify_all();}}
fn still_wanted(state:&State,id:&str,epoch:u64)->bool{
    epoch==state.warm_epoch.load(std::sync::atomic::Ordering::SeqCst)||state.data.hold().pending.as_ref().is_some_and(|t|t.id==id)
}
/// Resolve a track's stream URL in the background because the pointer is resting
/// on it, so a click can start from the cache. Does not touch the warm-up epoch,
/// so it never cancels queue preloading; at most two hints resolve at once.
pub fn hint(id: &str) {
    static RUNNING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    struct Slot;
    impl Drop for Slot { fn drop(&mut self) { RUNNING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); } }
    if !valid_id(id) || crate::trace::flag("--render-preview") { return; }
    let state = app().clone();
    if state.ready.hold().contains_key(id) || state.streams.hold().contains_key(id) { return; }
    if state.data.hold().jobs.iter().any(|j| j.track.id == id && j.playable()) { return; }
    if RUNNING.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 2 { RUNNING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); return; }
    let id = id.to_string();
    std::thread::spawn(move || {
        let _slot = Slot;
        crate::trace::log("hint", format_args!("resolving {id} on hover"));
        let _ = get_stream_quickly(&state, &id);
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
            let local=state.data.hold().jobs.iter().any(|j|j.track.id==track.id&&j.playable());
            if !local{let _=get_stream_quickly(&state,&track.id);}
        }});
    }
    for track in tracks.into_iter().take(2){
        let local=state.data.hold().jobs.iter().any(|j|j.track.id==track.id&&j.playable());
        if local||state.ready.hold().contains_key(&track.id){continue;}
        let Some(mut guard)=WarmGuard::new(&state,&track.id) else {continue};
        let state=state.clone();
        std::thread::spawn(move||{
            if !still_wanted(&state,&track.id,epoch){return;}
            let mut found=get_stream_quickly(&state,&track.id);
            if found.is_err(){
                // yt-dlp keeps the computer busy for seconds, so these take turns, and whoever
                // clicks the song meanwhile doesn't wait for its turn.
                static TURN:Mutex<()>=Mutex::new(());
                drop(guard);
                let _turn=TURN.hold();
                if !still_wanted(&state,&track.id,epoch){return;}
                found=get_stream_via(&state,&track.id,None,None,true);
                if state.ready.hold().contains_key(&track.id){return;}
                let Some(again)=WarmGuard::new(&state,&track.id) else {return};
                guard=again;
            }
            let _guard=guard;
            if let Ok(remote)=found{
                if !still_wanted(&state,&track.id,epoch){return;}
                if let Ok((media,prepared))=prepare_or_fallback(&state,&track.id,Media::Stream(remote),None){
                    if still_wanted(&state,&track.id,epoch){
                        let pending=state.data.hold().pending.as_ref().map(|t|t.id.clone());
                        let mut ready=state.ready.hold();
                        if ready.len()>=3{if let Some(key)=ready.keys().find(|k|Some(*k)!=pending.as_ref()).cloned(){ready.remove(&key);}}
                        ready.insert(track.id,(media,prepared));
                    }
                }
            }
        });
    }
}
/// Opens `media` and decodes its start. An address the audio server refuses, or one kept from
/// earlier that no longer works (it may be bound to another network), is looked up again.
fn prepare_or_fallback(state: &State, id: &str, mut media: Media, generation: Option<u64>) -> Result<(Media, PreparedAudio)> {
    const REFUSED: &str = "YouTube refused this song's audio (403). Try again in a moment, or sign in with Google.";
    let mut tries = 0;
    loop {
        let opened = { let _t = crate::trace::span("play.open_and_decode", id); prepare_audio(&media) };
        let error = match opened {
            Ok(prepared) => {
                if matches!(&media, Media::Stream(s) if s.direct) { crate::player_api::note_success(); }
                return Ok((media, prepared));
            }
            Err(error) => error,
        };
        let Media::Stream(previous) = &media else { return Err(error) };
        if cancelled(state, generation) { return Err(CANCELLED.into()); }
        let refused = error.contains("403");
        let kept = previous.resolved.elapsed() > Duration::from_secs(60);
        crate::trace::log("stream.retry", format_args!("{id}: {error}"));
        { let mut cache = state.streams.hold(); if cache.get(id).is_some_and(|s| s.resolved <= previous.resolved) { cache.remove(id); } }
        tries += 1;
        let next = match (previous.direct, refused) {
            // The visitor ID is a bad one. Another is quick to get; three in a row mean that
            // the quick lookup itself doesn't work any more.
            (true, true) => {
                crate::player_api::refused(&previous.visitor);
                if tries == 3 { crate::player_api::note_failure(); }
                get_stream_via(state, id, generation, Some(previous), tries >= 3)?
            }
            (false, true) if tries <= 4 => match SessionCookies::write() {
                // YouTube trusts the Google session more than an anonymous request.
                Some(cookies) if !kept => {
                    let stream = resolve_stream_profile(state, id, generation, Some(&cookies.0)).map_err(|e| if e == CANCELLED { e } else { REFUSED.into() })?;
                    state.streams.hold().insert(id.to_owned(), stream.clone());
                    stream
                }
                _ => get_stream_via(state, id, generation, Some(previous), true)?,
            },
            (_, true) => return Err(REFUSED.into()),
            // The connection failed: once more, with a new address.
            (direct, false) if tries == 1 && (direct || kept) => get_stream_via(state, id, generation, Some(previous), false)?,
            _ => return Err(error),
        };
        media = Media::Stream(next);
    }
}
const CANCELLED: &str = "Preparation cancelled";
/// Another song was chosen since the click with this number.
fn cancelled(state: &State, generation: Option<u64>) -> bool { generation.is_some_and(|g| g != state.play_generation.load(std::sync::atomic::Ordering::SeqCst)) }
/// The address kept for a song, if there is one newer than the one just `refused`.
fn kept_stream(state: &State, id: &str, refused: Option<&ResolvedStream>) -> Option<ResolvedStream> {
    let stream = state.streams.hold().get(id).filter(|s| s.fresh() && refused.is_none_or(|r| s.resolved > r.resolved)).cloned()?;
    crate::trace::log("stream.cache_hit", id);
    Some(stream)
}
/// Finds a song's audio, whatever it takes. `generation` is the click that waits for it, if any.
fn get_stream(state: &State, id: &str, generation: Option<u64>) -> Result<ResolvedStream> {
    get_stream_via(state, id, generation, None, false)
}
/// For songs that may never be played: only the quick lookup. yt-dlp would keep the computer
/// busy for seconds, just when a song that is wanted now may need it.
fn get_stream_quickly(state: &State, id: &str) -> Result<ResolvedStream> {
    if let Some(stream) = kept_stream(state, id, None) { return Ok(stream); }
    if !crate::player_api::enabled() { return Err("The quick lookup is paused".into()); }
    look_up(state, id, id, None, &|| resolve_direct(id))
}
/// `refused` is an address the audio server just rejected: only a newer one will do.
/// `thorough` skips the quick lookup.
fn get_stream_via(state: &State, id: &str, generation: Option<u64>, refused: Option<&ResolvedStream>, thorough: bool) -> Result<ResolvedStream> {
    if let Some(stream) = kept_stream(state, id, refused) { return Ok(stream); }
    if !thorough && crate::player_api::enabled() {
        let found = look_up(state, id, id, generation, &|| resolve_direct(id));
        if found.is_ok() || cancelled(state, generation) { return found; }
    }
    look_up(state, id, &format!("{id}#yt-dlp"), generation, &|| resolve_stream_ytdlp(state, id, generation))
}
/// Runs a lookup once for everyone who wants its result.
fn look_up(state: &State, id: &str, slot: &str, generation: Option<u64>, run: &dyn Fn() -> Result<ResolvedStream>) -> Result<ResolvedStream> {
    loop {
        let (flight, owner) = {
            let mut active = state.resolving.hold();
            match active.get(slot) {
                Some(flight) => (flight.clone(), false),
                None => {
                    let flight = Arc::new(Resolution { result: Mutex::new(None), ready: std::sync::Condvar::new() });
                    active.insert(slot.to_owned(), flight.clone());
                    (flight, true)
                }
            }
        };
        if owner {
            let result = run();
            if let Ok(stream) = &result {
                let mut cache = state.streams.hold();
                cache.retain(|_, s| s.fresh());
                cache.insert(id.to_owned(), stream.clone());
            }
            *flight.result.hold() = Some(result.clone());
            flight.ready.notify_all();
            state.resolving.hold().remove(slot);
            return result;
        }
        let mut result = flight.result.hold();
        let shared = loop {
            if cancelled(state, generation) { return Err(CANCELLED.into()); }
            if let Some(result) = &*result { break result.clone(); }
            result = flight.ready.wait_timeout(result, Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
        };
        // Whoever looked it up went on to another song. This one is still wanted here.
        if !matches!(&shared, Err(e) if e == CANCELLED) { return shared; }
    }
}
fn resolve_direct(id: &str) -> Result<ResolvedStream> {
    let _t = crate::trace::span("stream.resolve_direct", id);
    match crate::player_api::resolve(id) {
        Ok(found) => {
            let mut headers = reqwest::header::HeaderMap::new();
            headers.insert(reqwest::header::USER_AGENT, reqwest::header::HeaderValue::from_static(crate::player_api::USER_AGENT));
            let ttl = stream_ttl(&found.url, now());
            if let Some(loudness) = found.loudness.and_then(crate::levels::Loudness::from_youtube) { crate::levels::learn(id, loudness); }
            Ok(ResolvedStream { url: found.url, headers, duration: found.duration, resolved: std::time::Instant::now(), available_at: None, ttl, direct: true, visitor: found.visitor, video: id.to_owned() })
        }
        Err(error) => {
            crate::trace::log("stream.direct", format_args!("unavailable ({id}): {error}"));
            crate::player_api::note_lookup_failure(&error);
            Err(error.message)
        }
    }
}
fn resolve_stream_ytdlp(state: &State, id: &str, generation: Option<u64>) -> Result<ResolvedStream> {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    let _t = crate::trace::span("stream.resolve_ytdlp", id);
    // Where YouTube refuses anonymous lookups, it does so for every song: for a while the
    // signed-in session is used at once.
    static BOT_CHECKED: AtomicU64 = AtomicU64::new(0);
    let signed_in = |cookies: SessionCookies| resolve_stream_profile(state, id, generation, Some(&cookies.0)).map_err(|e| {
        if is_bot_check(&e) { "YouTube is still asking to confirm you're not a bot. Sign out and sign in with Google again, then retry.".into() } else { e }
    });
    if BOT_CHECKED.load(Relaxed) + 1800 > now() { if let Some(cookies) = SessionCookies::write() { return signed_in(cookies); } }
    match resolve_stream_profile(state, id, generation, None) {
        Err(e) if is_bot_check(&e) => {
            BOT_CHECKED.store(now(), Relaxed);
            let Some(cookies) = SessionCookies::write() else { return Err("YouTube asked to confirm you're not a bot. Sign in with Google, then play the song again.".into()) };
            crate::trace::log("stream.ytdlp", format_args!("bot check ({id}); retrying signed in"));
            signed_in(cookies)
        }
        result => result,
    }
}
fn resolve_stream_profile(state: &State, id: &str, generation: Option<u64>, cookies: Option<&Path>) -> Result<ResolvedStream> {
    let mut c = command("yt-dlp.exe");
    c.args(["--ignore-config", "--force-ipv4", "--no-playlist", "--no-warnings", "--skip-download", "--dump-single-json", "--socket-timeout", "8", "--retries", "0", "--extractor-retries", "0", "--js-runtimes"])
        .arg(format!("node:{}", executable("node.exe").display()));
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
        let unwanted = cancelled(state, generation);
        if unwanted || start.elapsed() > Duration::from_secs(25) {
            let _ = child.kill(); let _ = child.wait();
            let _ = stdout.join(); let _ = stderr.join();
            return Err(if unwanted { CANCELLED } else { "Finding this song took too long. Try again." }.into());
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? { break status; }
        std::thread::sleep(Duration::from_millis(30));
    };
    let bytes = stdout.join().unwrap_or_default();
    let error = stderr.join().unwrap_or_default();
    if !status.success() && !is_bot_check(&String::from_utf8_lossy(&error)) { crate::ytdlp::refresh(true); }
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
    Ok(ResolvedStream { url, headers, duration: info["duration"].as_f64().unwrap_or(0.), resolved: std::time::Instant::now(), available_at:info["available_at"].as_f64(), ttl, direct: false, visitor: String::new(), video: id.to_owned() })
}
/// The online player's place in the song. Its page hears of the place only now and then, so what
/// it tells is right or late, never early: the furthest report counts, and lets go slowly.
/// `expected` is where the song should be, going by the reports before.
#[cfg_attr(not(windows),allow(dead_code))]
fn steady(expected:Option<f64>,told:f64)->f64{
    match expected{Some(e) if (e-told).abs()<0.8=>told.max(e-0.01),_=>told}
}
#[cfg(windows)]
pub fn embedded_event(v:Value){
    if !crate::embedded::active(){return;}
    let args:Vec<String>=if crate::trace::flag("--online-check"){std::env::args().collect()}else{Vec::new()};
    let checking=!args.is_empty()&&app().data.hold().current.as_ref().is_some_and(|t|t.title=="Embedded player check"&&Some(t.id.as_str())==v["id"].as_str());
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
    let mut d=app().data.hold();if !crate::embedded::active(){return;}if d.current.as_ref().map(|t|t.id.as_str())!=v["id"].as_str(){return;}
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
    if let Some(error)=v["error"].as_u64(){d.error=match error{101|150=>"This song’s owner has disabled embedded playback. Choose another recording or play a local copy.".into(),100=>"This recording is unavailable. Choose another result.".into(),_=>format!("Online player error {error}. Try another recording.")};d.preparing=false;d.playing=false;d.pending=None;d.failed=d.failed.wrapping_add(1);return;}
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
    let played=d.playing;
    d.playing=state==1;d.preparing=state==3||state == -1;
    if let Some(p)=v["position"].as_f64().filter(|p|p.is_finite()&&*p>=0.){
        let now=std::time::Instant::now();
        let expected=d.position_at.filter(|_|played&&d.playing).map(|at|d.position+now.duration_since(at).as_secs_f64()*d.audio.shape.speed as f64);
        (d.position,d.position_at)=(steady(expected,p),Some(now));
    }
    if let Some(t)=v["duration"].as_f64().filter(|t|t.is_finite()&&*t>0.){d.duration=t;}
    if !args.iter().any(|a|a=="--online-check")&&app().volume_edit.hold().elapsed()>Duration::from_millis(400){
        if let Some(percent)=v["volume"].as_f64().filter(|v|v.is_finite()&&*v>=0.&&*v<=100.){let gain=percent as f32/100.;if (d.volume-gain).abs()>0.005{d.volume=gain;let _=app().audio.send(Audio::Volume);}}
    }
}
/// Shows the song the last session ended with, paused where it was. Playing it starts it there.
pub fn restore(track: Track, position: f64, duration: f64) {
    let state = app();
    *state.resume.hold() = Some((track.id.clone(), position));
    let mut d = state.data.hold();
    d.position = position;
    d.duration = duration;
    d.current = Some(track);
}
/// Plays a song that comes in wherever `at` says once it is ready.
pub fn play_at(track: Track, at: Join) {
    *app().resume.hold() = None;
    *app().join.hold() = Some((track.id.clone(), at));
    play(track, None);
}
/// Takes what plays off the player and shows another song, paused, as `restore` does.
pub fn show(track: Option<Track>, position: f64, duration: f64) {
    crate::spotify::leave();
    #[cfg(windows)] if crate::embedded::active() { crate::embedded::leave(); }
    *app().join.hold() = None;
    let _ = app().audio.send(Audio::Stop);
    if let Some(track) = track { let _ = app().audio.send(Audio::Show(track, position, duration)); }
}
/// The speed of the friends one listens with, and how much faster or slower still, to catch up
/// with them or wait for them. Not kept: `None` goes back to the person's own.
pub fn follow(speed: Option<(f32, f32)>) {
    #[cfg(windows)] crate::embedded::speed(speed.map_or_else(|| audio_preferences().shape.speed, |s| s.0));
    let _ = app().audio.send(Audio::Follow(speed));
}
/// The restored song, if it still waits to be loaded.
fn waiting() -> Option<Track> {
    let id = app().resume.hold().as_ref().map(|(id, _)| id.clone())?;
    app().data.hold().current.clone().filter(|t| t.id == id)
}
/// Seconds each song fades into the next.
pub fn crossfade(seconds: f32) {
    spotify_fades(|a| a.crossfade = seconds);
    let _ = app().audio.send(Audio::Crossfade(seconds));
}
/// Whether songs go over into each other on the beat.
pub fn mixing(on: bool) {
    spotify_fades(|a| a.mixing = on);
    let _ = app().audio.send(Audio::Mixing(on));
}
/// Whether lossless songs go straight to the sound card, at their own rate.
pub fn exact(on: bool) { let _ = app().audio.send(Audio::Exact(on)); }
/// Spotify's player fades its songs itself, as it was told when it started.
fn spotify_fades(change: impl FnOnce(&mut crate::audio::Status)) {
    let differs = { let mut d = app().data.hold(); let was = (d.audio.crossfade, d.audio.mixing); change(&mut d.audio); let is = (d.audio.crossfade, d.audio.mixing); crate::audio::elsewhere(was.0, was.1) != crate::audio::elsewhere(is.0, is.1) || was.1 != is.1 };
    if differs { crate::spotify::restart_soon(); }
}
/// The song that will play after this one, so that it can be listened to ahead.
pub fn coming(track: Option<Track>) { *app().coming.hold() = track.filter(|t| !t.is_spotify()); }
/// The speed songs play at, and whether they are brought to the same volume.
pub fn shape(mut shape: crate::audio::Shape) {
    shape.sanitize();
    #[cfg(windows)] crate::embedded::speed(shape.speed);
    // Spotify's player levels the volume itself, as it was told when it started.
    if shape.even != app().data.hold().audio.shape.even { app().data.hold().audio.shape.even = shape.even; crate::spotify::restart(); }
    let _ = app().audio.send(Audio::Shape(shape));
}
pub fn set_playing(value:bool){if let Some(t)=waiting(){if value{play(t,None);}return;}if on_spotify(){crate::spotify::set_playing(value);return;}#[cfg(windows)]if crate::embedded::active(){crate::embedded::control(if value{"play"}else{"pause"},0.);return;}if value{let s=snapshot();if s.finished{if let Some(t)=s.current{play(t,None);return;}}}let _=app().audio.send(Audio::Playing(value));}
/// Takes a Spotify song off the player, for signing out.
pub fn leave_spotify() { if on_spotify() { crate::spotify::leave(); let _ = app().audio.send(Audio::Stop); } }
/// The song on show is Spotify's, and nothing else is on its way.
fn on_spotify() -> bool {
    let d = app().data.hold();
    d.pending.as_ref().or(d.current.as_ref()).is_some_and(|t| crate::spotify::is(&t.id))
}
#[cfg(any(windows, test))]
pub fn stop(){crate::spotify::leave();#[cfg(windows)]if crate::embedded::active(){crate::embedded::leave();}let _=app().audio.send(Audio::Stop);}
pub fn toggle() {
    #[cfg(windows)]if crate::embedded::active(){crate::embedded::control("toggle",0.);return;}
    if let Some(t)=waiting(){if !snapshot().preparing{play(t,None);}return;}
    let s=snapshot();
    if on_spotify(){crate::spotify::set_playing(!s.playing&&!s.preparing);return;}
    if s.finished{if let Some(t)=s.current{play(t,None);return;}}
    let _ = app().audio.send(Audio::Toggle);
}
pub fn volume(v: f32) {
    let v=if v.is_finite(){v.clamp(0.,1.)}else{0.};
    app().data.hold().volume=v;
    *app().volume_edit.hold()=std::time::Instant::now();
    #[cfg(windows)]if crate::embedded::active(){crate::embedded::control("volume",(v*100.) as f64);}
    crate::spotify::volume(v);
    let _ = app().audio.send(Audio::Volume);
}
pub fn seek(v: f64) {
    #[cfg(windows)]if crate::embedded::active(){crate::embedded::control("seek",v);return;}
    if waiting().is_some() {
        if let Some((_, at)) = app().resume.hold().as_mut() { *at = v.max(0.); }
        app().data.hold().position = v.max(0.);
        return;
    }
    if on_spotify() { crate::spotify::seek(v); return; }
    let _ = app().audio.send(Audio::Seek(v.max(0.)));
}
pub fn folder() {
    let _ = Command::new("explorer.exe").arg(downloads_dir()).spawn();
}
pub fn reveal(file: String) {
    let p = PathBuf::from(file);
    if p.is_file() {
        // Explorer wants the quotes around the path alone, not around the whole argument.
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn(); }
    }
}
pub fn audio_preferences() -> crate::audio::Settings {
    let mut c: crate::audio::Settings = fs::read(data_dir().join("audio.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    c.effects.sanitize();
    c.shape.sanitize();
    c.crossfade = if c.crossfade.is_finite() { c.crossfade.clamp(0., crate::audio::MAX_CROSSFADE) } else { 0. };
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
fn default_output() -> Option<rodio::cpal::Device> {
    use rodio::cpal::traits::HostTrait;
    rodio::cpal::default_host().default_output_device()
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
/// The song that is loaded into the output already, to go over to from the one that plays.
struct Coming { song: Song, track: Track, local: bool }
static SHARED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Whether friends follow this player.
pub fn shared(on: bool) { SHARED.store(on, std::sync::atomic::Ordering::Relaxed); }
/// How this song goes over into `next`.
fn plan_mix(config: &crate::audio::Settings, song: &Song, next: Option<&Track>) -> Option<crate::mix::Plan> {
    use crate::mix::Style;
    let album = next.is_some_and(|n| !n.album.is_empty() && n.id != song.track.id && (&n.album, &n.artist) == (&song.track.album, &song.track.artist));
    let style = match config.mixing { true if album => Style::Follow, true => Style::Smooth, false => Style::Fade(config.crossfade as f64) };
    let (mut tail, head) = if style == Style::Smooth { (crate::study::ends(&song.track.id).tail.flatten(), next.and_then(|n| crate::study::ends(&n.id).head.flatten())) } else { (None, None) };
    // Friends can't go along with a song that bends its tempo to meet another's beat.
    if SHARED.load(std::sync::atomic::Ordering::Relaxed) { if let Some(tail) = &mut tail { tail.beat = None; } }
    crate::mix::plan(style, song.duration, tail.as_ref(), head.as_ref())
}
/// The song's sound, if it can be had without looking for its address first.
fn media_at_hand(state: &State, id: &str) -> Option<Media> {
    if let Some((media, _)) = state.ready.hold().get(id) { return Some(media.clone()); }
    local_file(state, id).map(Media::File).or_else(|| state.streams.hold().get(id).filter(|s| s.fresh()).cloned().map(Media::Stream))
}
/// Has a song listened to, as far as that wasn't done before.
fn study(state: &Arc<State>, id: &str, media: Option<Media>, what: crate::study::What) {
    use crate::study::{self, What};
    let known = match what { What::Loudness => crate::levels::known(id).is_some(), What::Head => study::ends(id).head.is_some(), What::Tail => study::ends(id).tail.is_some() };
    if known || id.is_empty() { return; }
    let Some(media) = media.or_else(|| media_at_hand(state, id)) else { return };
    let song = id.to_owned();
    study::ask(id, what, move || match &media {
        Media::File(path) => {
            if what == What::Loudness {
                if crate::levels::known(&song).is_some() || study::stated(&song, path) { return Ok(()); }
                // First roughly, which takes no time, then all of it.
                let (mut decoder, length) = open_song(&media)?;
                let _ = study::sample(&song, &mut *decoder, length, 4.);
            } else if study::ends(&song).head.is_some() { return Ok(()); }
            let (decoder, length) = open_song(&media)?;
            study::whole(&song, decoder, length)
        }
        Media::Stream(stream) => {
            let mut decoder = crate::stream_audio::Decoder::new(Box::new(Ranged::new(stream)?), None, stream.duration, None)?;
            let length = decoder.duration();
            if what == What::Loudness { study::sample(&song, &mut decoder, length, 7.) } else { study::end(&song, what, Box::new(decoder), length) }
        }
    });
}
/// A song on a server, of which only the parts that are read are fetched.
struct Ranged { client: RangeClient, url: reqwest::Url, size: u64, at: u64, block: Vec<u8>, from: u64 }
impl Ranged {
    const BLOCK: u64 = 192 * 1024;
    fn new(stream: &ResolvedStream) -> Result<Self> {
        let url = stream.url.parse().map_err(|_| "Invalid stream URL")?;
        let mut new = Self { client: RangeClient { client: audio_client()?, headers: stream.headers.clone() }, url, size: u64::MAX, at: 0, block: Vec::new(), from: 0 };
        new.fetch().map_err(|e| e.to_string())?;
        Ok(new)
    }
    fn fetch(&mut self) -> std::io::Result<()> {
        let range = format!("bytes={}-{}", self.at, self.at + Self::BLOCK - 1);
        let (size, block) = stream_runtime().block_on(async {
            let response = self.client.request(&self.url, range).await?.error_for_status()?;
            let size = response.headers().get(reqwest::header::CONTENT_RANGE).and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit('/').next()).and_then(|v| v.parse().ok());
            // Without ranges it would be the whole song.
            if size.is_none() { return Ok((None, Default::default())); }
            Ok::<_, reqwest::Error>((size, response.bytes().await?))
        }).map_err(|e| std::io::Error::other(e.without_url()))?;
        (self.size, self.block, self.from) = (size.ok_or_else(|| std::io::Error::other("the server sends no parts"))?, block.into(), self.at);
        Ok(())
    }
}
impl Read for Ranged {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.at >= self.size { return Ok(0); }
        if !(self.from..self.from + self.block.len() as u64).contains(&self.at) { self.fetch()?; }
        let here = self.block.get((self.at - self.from) as usize..).unwrap_or_default();
        let bytes = here.len().min(out.len());
        out[..bytes].copy_from_slice(&here[..bytes]);
        self.at += bytes as u64;
        Ok(bytes)
    }
}
impl Seek for Ranged {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        let to = match to { std::io::SeekFrom::Start(at) => Some(at), std::io::SeekFrom::Current(by) => self.at.checked_add_signed(by), std::io::SeekFrom::End(by) => self.size.checked_add_signed(by) };
        self.at = to.ok_or(std::io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}
/// What a song needs to go to the sound card just as it is, if it is one to do that with.
fn needs(config: &crate::audio::Settings, quality: Option<&crate::audio::Quality>) -> Option<crate::exact::Want> {
    if !config.exact || !cfg!(windows) { return None; }
    quality.filter(|q| q.lossless).map(|q| crate::exact::Want { rate: q.rate, bits: q.bits.min(24) })
}
/// An output that refused songs like this one.
struct Refused { want: crate::exact::Want, device: String, why: crate::exact::Refusal }
/// How sound gets to the sound card.
enum Way { Shared(rodio::OutputStream), Exact(crate::exact::Output) }
impl Way {
    fn mixer(&self) -> &rodio::mixer::Mixer { match self { Way::Shared(s) => s.mixer(), Way::Exact(s) => s.mixer() } }
    fn sink(&self) -> rodio::Sink { connect(self.mixer(), self.rate()) }
    fn rate(&self) -> u32 { match self { Way::Shared(s) => s.config().sample_rate(), Way::Exact(s) => s.want.rate } }
}
/// What a sink plays, known from the start to have two channels at the output's rate, as all songs
/// do that come from a `Deck`. Left to find out, the output takes a song's first moment for mono
/// sound of another rate.
struct Stereo { sound: rodio::queue::SourcesQueueOutput, rate: u32 }
impl Iterator for Stereo { type Item = f32; fn next(&mut self) -> Option<f32> { self.sound.next() } }
impl rodio::Source for Stereo {
    fn current_span_len(&self) -> Option<usize> { None }
    fn channels(&self) -> u16 { 2 }
    fn sample_rate(&self) -> u32 { self.rate }
    fn total_duration(&self) -> Option<Duration> { None }
}
fn connect(mixer: &rodio::mixer::Mixer, rate: u32) -> rodio::Sink {
    let (sink, sound) = rodio::Sink::new();
    mixer.add(Stereo { sound, rate });
    sink
}
/// The output songs sound from.
struct AudioRoute {
    sink: rodio::Sink,
    way: Way,
    /// The device's id on the list, and when it was opened.
    id: String,
    since: std::time::Instant,
    device: rodio::cpal::Device,
    failed: Arc<std::sync::atomic::AtomicBool>,
    /// The way to the songs that sound.
    line: Arc<crate::mix::Line<crate::feed::Listener>>,
}
/// The song that is loaded: where its sound comes from, and where in it the listener is.
struct Song { track: Track, media: Media, /** Its loudness was known when it began, or has been told since. */ levelled: bool, feed: crate::feed::Feed, clock: Arc<crate::tempo::Clock>, duration: f64, quality: Option<crate::audio::Quality> }
impl Song {
    fn new(track: &Track, media: Media, prepared: PreparedAudio) -> Self { Self { track: track.clone(), media, levelled: false, feed: prepared.feed, clock: Default::default(), duration: prepared.duration, quality: prepared.quality } }
    /// Seconds into the song. After a jump that is the new place at once.
    fn position(&self) -> f64 {
        let (moves, place) = self.feed.moved();
        if self.clock.moves() == moves { self.clock.position() } else { place }
    }
    /// The position, and when the song was there.
    fn reading(&self) -> (f64, std::time::Instant) {
        let now = std::time::Instant::now();
        let (moves, place) = self.feed.moved();
        if self.clock.moves() != moves { return (place, now); }
        let (position, ago) = self.clock.reading();
        (position, now.checked_sub(Duration::from_secs_f64(ago)).unwrap_or(now))
    }
    fn jump(&self, to: f64) { self.feed.jump(if self.duration > 0. { to.min(self.duration) } else { to }); }
    /// Its sound is still on the way.
    fn waiting(&self) -> bool { self.clock.waiting() || self.clock.moves() != self.feed.moved().0 }
    /// Notes how loud the song turned out, for the next time it plays.
    fn remember_loudness(&self) { if let Some(loudness) = self.clock.heard() { crate::levels::learn(&self.track.id, loudness); } }
    /// Its sound on the way to the output with this sample rate.
    fn source(&mut self, rate: u32, chain: &Chain) -> crate::tempo::SongSource<crate::feed::Listener> {
        self.clock = Default::default();
        let known = crate::levels::known(&self.track.id);
        self.levelled = known.is_some();
        crate::tempo::SongSource::new(self.feed.listen(), rate, chain.control.clone(), self.clock.clone(), known)
    }
}
/// What every song passes through on its way to the output.
struct Chain { fx: Arc<Mutex<crate::audio::Effects>>, control: Arc<crate::tempo::Control> }
/// Range requests for one song's audio.
struct RangeClient { client: reqwest::Client, headers: reqwest::header::HeaderMap }
impl RangeClient {
    async fn request(&self, url: &reqwest::Url, range: String) -> std::result::Result<reqwest::Response, reqwest::Error> {
        let mut response = self.client.get(url.clone()).headers(self.headers.clone()).header(reqwest::header::RANGE, range).send().await?;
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
    fn create() -> Self { Self { client: audio_client().unwrap_or_default(), headers: Default::default() } }
    async fn get(&self, url: &Self::Url) -> std::result::Result<Self::Response, Self::Error> {
        self.request(url, "bytes=0-".into()).await
    }
    async fn get_range(&self, url: &Self::Url, start: u64, end: Option<u64>) -> std::result::Result<Self::Response, Self::Error> {
        self.request(url, format!("bytes={start}-{}", end.map(|n| n.to_string()).unwrap_or_default())).await
    }
}
/// The connection pool songs are fetched with. Setting one up reads the system's certificates,
/// which takes a moment, so it is done once.
fn audio_client() -> Result<reqwest::Client> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() { return Ok(client.clone()); }
    // Media byte ranges must never be transparently decompressed. Plain HTTP only for tests.
    let client = reqwest::Client::builder().https_only(!cfg!(test)).no_gzip()
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .connect_timeout(Duration::from_secs(5)).read_timeout(Duration::from_secs(10)).build().map_err(|e| e.to_string())?;
    Ok(CLIENT.get_or_init(|| client).clone())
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
/// A song's file, its size, and what breaks off waiting for more of it.
type Opened = (Box<dyn crate::stream_audio::File>, Option<u64>, Option<crate::feed::Breaker>);
fn media_reader(media: &Media) -> Result<Opened> {
    match media {
        Media::File(path) => {
            let file = fs::File::open(path).map_err(|e| e.to_string())?;
            let size = file.metadata().ok().map(|m| m.len());
            Ok((Box::new(file), size, None))
        }
        Media::Stream(remote) => {
            // Try immediately. Some fresh URLs need a short server warm-up; retry
            // that specific early response once, rather than delaying every song.
            use stream_download::{http::HttpStream, storage::temp::TempStorageProvider, Settings, StreamDownload};
            let client = audio_client()?;
            let reader = stream_runtime().block_on(async {
                let url: reqwest::Url = remote.url.parse().map_err(|_| "Invalid stream URL")?;
                let request = || HttpStream::new(RangeClient { client: client.clone(), headers: remote.headers.clone() }, url.clone());
                let mut attempt = request().await;
                let forbidden = matches!(&attempt, Err(stream_download::http::HttpStreamError::ResponseFailure(e)) if e.response().status() == reqwest::StatusCode::FORBIDDEN);
                // Addresses from the quick lookup work at once or never.
                if forbidden && !remote.direct {
                    if let Some(delay) = stream_retry_delay(remote.available_at, SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64(), remote.resolved.elapsed()) {
                        tokio::time::sleep(delay).await;
                        attempt = request().await;
                    }
                }
                let stream = attempt.map_err(|e| match e {
                    stream_download::http::HttpStreamError::FetchFailure(e) => format!("Audio connection: {}", e.without_url()),
                    stream_download::http::HttpStreamError::ResponseFailure(e) => format!("Audio server returned {}. Try playing it again.", e.response().status()),
                })?;
                StreamDownload::from_stream(stream, TempStorageProvider::default(),
                    Settings::default().prefetch_bytes(32 * 1024).retry_timeout(Duration::from_millis(if cfg!(test) { 300 } else { 3000 }))).await
                    .map_err(|_| "Could not buffer this audio stream. Try again.".to_string())
            })?;
            let (size, download) = (reader.content_length(), reader.cancellation_token());
            Ok((Box::new(reader), size, Some(Arc::new(move || download.cancel()))))
        }
    }
}
/// Length of an M4A file from its own boxes: `moov/mvhd`, or, when that is zero (fragmented
/// files), the sum of the segment index. The decoder does not report it for fragmented M4A.
pub(crate) fn m4a_duration(path: &Path) -> Option<f64> {
    let mut file = fs::File::open(path).ok()?;
    let end = file.metadata().ok()?.len();
    let read = |file: &mut fs::File, at: u64, len: usize| -> Option<Vec<u8>> {
        let mut b = vec![0; len]; file.seek(std::io::SeekFrom::Start(at)).ok()?; file.read_exact(&mut b).ok()?; Some(b)
    };
    let be32 = |b: &[u8], i: usize| -> Option<u64> { Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as u64) };
    let be64 = |b: &[u8], i: usize| -> Option<u64> { Some(u64::from_be_bytes(b.get(i..i + 8)?.try_into().ok()?)) };
    // Top-level boxes: (type, body start, body length), stopping at the first media data.
    let mut boxes = Vec::new();
    let mut at = 0;
    while at + 8 <= end && boxes.len() < 64 {
        let head = read(&mut file, at, 16.min((end - at) as usize))?;
        let (mut size, mut header) = (be32(&head, 0)?, 8);
        if size == 1 { size = be64(&head, 8)?; header = 16; } else if size == 0 { size = end - at; }
        if size < header { return None; }
        let kind = head[4..8].to_vec();
        if kind == b"moof" || kind == b"mdat" { break; }
        boxes.push((kind, at + header, size - header));
        at += size;
    }
    let body = |file: &mut fs::File, kind: &[u8]| -> Option<Vec<u8>> {
        let (_, start, len) = boxes.iter().find(|(k, _, l)| k == kind && *l <= 1 << 20)?;
        read(file, *start, *len as usize)
    };
    if let Some(moov) = body(&mut file, b"moov") {
        let mut i = 0;
        while i + 8 <= moov.len() {
            let size = be32(&moov, i)? as usize;
            if size < 8 { break; }
            if &moov[i + 4..i + 8] == b"mvhd" {
                let v = &moov[i + 8..];
                let (scale, length) = if v.first() == Some(&1) { (be32(v, 20)?, be64(v, 24)?) } else { (be32(v, 12)?, be32(v, 16)?) };
                if scale > 0 && length > 0 { return Some(length as f64 / scale as f64); }
                break;
            }
            i += size;
        }
    }
    let sidx = body(&mut file, b"sidx")?;
    let scale = be32(&sidx, 8)?;
    let refs_at = if sidx.first() == Some(&1) { 30 } else { 22 };
    let count = u16::from_be_bytes(sidx.get(refs_at..refs_at + 2)?.try_into().ok()?) as usize;
    let total: u64 = (0..count).map(|n| be32(&sidx, refs_at + 2 + n * 12 + 4)).sum::<Option<u64>>()?;
    (scale > 0 && total > 0).then(|| total as f64 / scale as f64)
}
/// A song that can sound at once: its start is decoded already.
struct PreparedAudio { feed: crate::feed::Feed, duration: f64, quality: Option<crate::audio::Quality> }
#[cfg(test)]
impl PreparedAudio {
    /// The next samples, however long they take to come.
    fn first(&self, samples: usize) -> Vec<f32> {
        use crate::feed::{Got, Supply};
        let (mut out, mut listener) = (Vec::new(), self.feed.listen());
        while out.len() < samples { match listener.read(&mut out) { Got::End => break, Got::Waiting => std::thread::sleep(Duration::from_millis(1)), _ => {} } }
        assert_eq!(self.feed.error(), None);
        out
    }
}
fn prepare_audio(media: &Media) -> Result<PreparedAudio> {
    prepare_with(media, |stream| get_stream_via(app(), &stream.video, None, Some(stream), !stream.direct))
}
/// `renew` finds another address for a song when its own doesn't work any more.
fn prepare_with(media: &Media, renew: impl Fn(&ResolvedStream) -> Result<ResolvedStream> + Send + 'static) -> Result<PreparedAudio> {
    let (mut decoder, duration) = open_song(media)?;
    if let Media::Stream(stream) = media { decoder = crate::feel::listened(decoder, &stream.video); }
    let reopen = match media {
        // Songs get cut off: the network goes away for a moment, or the address runs out during
        // a long pause. Then the same address is tried first, and after that a new one.
        Media::Stream(stream) => {
            let stream = Mutex::new(stream.clone());
            Some(Box::new(move || {
                let mut stream = stream.hold();
                open_song(&Media::Stream(stream.clone())).or_else(|e| {
                    if stream.video.is_empty() { return Err(e); }
                    *stream = renew(&stream)?;
                    open_song(&Media::Stream(stream.clone()))
                }).map(|(decoder, _)| decoder)
            }) as crate::feed::Reopen)
        }
        Media::File(_) => None,
    };
    let quality = match media { Media::File(path) => crate::quality::of(path), Media::Stream(_) => None };
    Ok(PreparedAudio { feed: crate::feed::Feed::new(decoder, reopen), duration, quality })
}
/// A file's sound, and its length in seconds, 0 if unknown.
pub fn sound_of(path: &Path) -> Result<(Box<dyn crate::feed::Decode>, f64)> { open_song(&Media::File(path.into())) }
/// Opens a song and decodes its first moment. Also returns its length in seconds, 0 if unknown.
fn open_song(media: &Media) -> Result<(Box<dyn crate::feed::Decode>, f64)> {
    use rodio::Source;
    if let Media::Stream(remote) = media {
        let (reader, size, breaker) = media_reader(media)?;
        match crate::stream_audio::Decoder::new(reader, size, remote.duration, breaker) {
            Ok(decoder) => { let duration = decoder.duration(); return Ok((Box::new(decoder), duration)); }
            // Some files have to be read from the end first.
            Err(e) => crate::trace::log("play.open_and_decode", format_args!("not playable from its start: {e}")),
        }
    }
    let (reader, size, breaker) = media_reader(media)?;
    let mut builder = rodio::Decoder::builder().with_data(BufReader::new(reader)).with_seekable(size.is_some());
    if let Some(size) = size { builder = builder.with_byte_len(size); }
    let m4a = match media { Media::Stream(_) => true, Media::File(p) => p.extension().is_some_and(|e| e.eq_ignore_ascii_case("m4a") || e.eq_ignore_ascii_case("mp4")) };
    if m4a { builder = builder.with_hint("m4a"); }
    let source = builder.build().map_err(|e| e.to_string())?;
    // Fragmented M4A reports a length of zero: treat that as unknown.
    let duration = source.total_duration().map(|d| d.as_secs_f64()).filter(|d| *d > 0.)
        .unwrap_or_else(|| match media { Media::Stream(r) => r.duration, Media::File(p) => if m4a { m4a_duration(p).unwrap_or(0.) } else { 0. } });
    Ok((Box::new(FileDecoder { source, breaker }), duration))
}
/// Plays a file the way songs are played, with nothing set that changes its sound.
#[cfg(test)]
pub(crate) fn sound_to(mixer: &rodio::mixer::Mixer, path: &Path, rate: u32) -> rodio::Sink {
    let prepared = prepare_with(&Media::File(path.into()), |_| Err("none".into())).unwrap();
    let chain = Chain { fx: Default::default(), control: Arc::new(crate::tempo::Control::new(crate::audio::Shape { even: false, ..Default::default() })) };
    let mut song = Song::new(&Track::default(), Media::File(path.into()), prepared);
    let sink = connect(mixer, rate);
    let deck = crate::mix::Deck::new(song.source(rate, &chain), Default::default());
    sink.append(crate::audio::FxSource::new(deck, chain.fx.clone()));
    sink
}
/// Whether another app could be heard on this output now.
#[cfg(all(test, windows))]
pub(crate) fn takes(info: &crate::audio::Device) -> Result<()> { AudioRoute::open(info, default_output().ok_or("no output")?, 1.).map(|_| ()) }
/// Decodes the start and the middle of a file; its length.
#[cfg(test)]
pub(crate) fn play_through(path: &Path) -> Result<f64> {
    let (mut song, length) = open_song(&Media::File(path.into()))?;
    let mut out = Vec::new();
    for at in [0., length / 2.] {
        if at > 0. { song.seek(at)?; }
        out.clear();
        while out.len() < 8000 { if !song.read(&mut out)? { return Err(format!("ends at {at}")); } }
        if out.iter().all(|s| s.abs() < 0.01) { return Err(format!("silent at {at}")); }
    }
    Ok(length)
}
/// Any file rodio can play.
struct FileDecoder<R: Read + Seek> { source: rodio::Decoder<R>, breaker: Option<crate::feed::Breaker> }
impl<R: Read + Seek + Send> crate::feed::Decode for FileDecoder<R> {
    fn channels(&self) -> usize { rodio::Source::channels(&self.source) as usize }
    fn rate(&self) -> u32 { rodio::Source::sample_rate(&self.source) }
    fn read(&mut self, out: &mut Vec<f32>) -> Result<bool> {
        let (before, samples) = (out.len(), 2048 * self.channels());
        out.extend(self.source.by_ref().take(samples));
        Ok(out.len() > before)
    }
    fn seek(&mut self, to: f64) -> Result<()> { rodio::Source::try_seek(&mut self.source, Duration::from_secs_f64(to.max(0.))).map_err(|e| e.to_string()) }
    fn breaker(&self) -> Option<crate::feed::Breaker> { self.breaker.clone() }
}
impl AudioRoute {
    /// What it was opened for, if the sound goes straight to the card.
    fn exact(&self) -> Option<crate::exact::Want> { match &self.way { Way::Exact(s) => Some(s.want), Way::Shared(_) => None } }
    fn new(way: Way, info: &crate::audio::Device, device: rodio::cpal::Device, volume: f32, failed: Arc<std::sync::atomic::AtomicBool>) -> Self {
        let sink = way.sink();
        sink.set_volume(if crate::trace::flag("--online-check"){0.}else{volume});
        Self { sink, way, id: info.id.clone(), since: std::time::Instant::now(), device, failed, line: Default::default() }
    }
    fn straight(info: &crate::audio::Device, device: rodio::cpal::Device, volume: f32, want: crate::exact::Want) -> std::result::Result<Self, crate::exact::Refusal> {
        let failed: Arc<std::sync::atomic::AtomicBool> = Default::default();
        crate::exact::Output::open(info, want, failed.clone()).map(|out| Self::new(Way::Exact(out), info, device, volume, failed))
    }
    fn open(info: &crate::audio::Device, device: rodio::cpal::Device, volume: f32) -> Result<Self> {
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
        Ok(Self::new(Way::Shared(stream), info, device, volume, failed))
    }
    /// Lets `song` sound here from where it is, in place of the one before, whose output is
    /// returned: it goes quiet when that is dropped.
    fn play(&mut self, song: &mut Song, playing: bool, volume: f32, chain: &Chain) -> rodio::Sink {
        let sink = self.way.sink();
        sink.set_volume(volume);
        if !playing { sink.pause(); }
        self.line = Default::default();
        let deck = crate::mix::Deck::new(song.source(self.way.rate(), chain), self.line.clone());
        sink.append(crate::audio::FxSource::new(deck, chain.fx.clone()));
        std::mem::replace(&mut self.sink, sink)
    }
    /// Has `song` follow the one that plays, as planned.
    fn follow(&self, song: &mut Song, plan: crate::mix::Plan, chain: &Chain) {
        if plan.start > 0.03 || song.feed.moved().0 > 0 { song.feed.jump(plan.start); }
        self.line.follow(song.source(self.way.rate(), chain), plan);
    }
    /// Goes on with a song that had ended or was cut off, or that sounded from another output.
    fn resume(&mut self, song: &mut Song, playing: bool, volume: f32, chain: &Chain) -> rodio::Sink {
        song.jump(song.position());
        self.play(song, playing, volume, chain)
    }
}
/// Everything that has to do with sound, in one place. Nothing here waits for a song: those
/// come ready to play, and decode themselves (see `Feed`).
fn audio_worker(state: Arc<State>, rx: &mpsc::Receiver<Audio>) {
    use std::sync::atomic::Ordering;
    let mut config = audio_preferences();
    let chain = Chain { fx: Arc::new(Mutex::new(config.effects.clone())), control: Arc::new(crate::tempo::Control::new(config.shape)) };
    #[cfg(windows)] crate::embedded::speed(config.shape.speed);
    let mut route: Option<AudioRoute> = None;
    let mut song: Option<Song> = None;
    let mut wanted = false;
    let mut checked = std::time::Instant::now() - Duration::from_secs(2);
    let mut dirty: Option<std::time::Instant> = None;
    let mut follow: Option<(f32, f32)> = None;
    let mut shown = 0;
    // Whether this song has already asked for the next one, ahead of its end.
    let mut asked = false;
    let mut coming: Option<Coming> = None;
    let mut studied = std::time::Instant::now();
    // The output that refused to be had straight, and since when nothing plays: then others get it back.
    let mut refused: Option<Refused> = None;
    let mut rest: Option<std::time::Instant> = None;
    const REST: Duration = Duration::from_secs(2);
    let loud = |v: f32| if crate::trace::flag("--online-check") { 0. } else { v };
    loop {
        let mut force = false;
        // What a file needs, if the output in use hasn't refused it.
        let suits = |config: &crate::audio::Settings, refused: &Option<Refused>, quality: Option<&crate::audio::Quality>| needs(config, quality).filter(|w| !refused.as_ref().is_some_and(|r| r.want == *w));
        // Commands arrive at once; in between, only a playing song needs watching closely.
        let watch = wanted || state.data.hold().preparing;
        let command = rx.recv_timeout(Duration::from_millis(if coming.is_some() { 15 } else if watch { 50 } else { 200 }));
        // The song that was to follow can be heard: from here on it is the one that plays.
        if route.as_ref().is_some_and(|r| r.line.begun()) { if let Some(next) = coming.take() {
            if let Some(song) = &song { song.remember_loudness(); }
            crate::trace::play_audible(&next.track.id, if next.local { "local file, mixed in" } else { "native stream, mixed in" });
            let mut d = state.data.hold();
            d.duration = next.song.duration;
            d.finished = false;
            d.audio.loaded_track = next.track.id.clone();
            d.audio.error.clear();
            d.current = Some(next.track);
            (song, asked) = (Some(next.song), false);
        } }
        match command {
            Ok(Audio::Suspend) => {
                if let Some(song) = song.take() { song.remember_loudness(); }
                if let Some(r) = &route { r.sink.stop(); }
                (wanted, coming) = (false, None);
                // Another player takes over, and needs the output now.
                rest = std::time::Instant::now().checked_sub(REST * 2).or(rest);
            }
            Ok(Audio::Play(media, track, generation, prepared)) => {
                if generation != state.play_generation.load(Ordering::SeqCst) { continue; }
                let local = matches!(&media, Media::File(_));
                *state.last_local.hold() = match &media { Media::File(p) => Some((track.id.clone(), p.clone())), Media::Stream(_) => None };
                let mut next = Song::new(&track, media, prepared);
                if config.shape.even { study(&state, &track.id, Some(next.media.clone()), crate::study::What::Loudness); }
                // The song before asked for this one ahead of its end: it takes over as planned.
                if refused.as_ref().is_some_and(|r| matches!(r.why, crate::exact::Refusal::Now(_))) { refused = None; }
                let other = route.as_ref().is_some_and(|r| r.exact() != suits(&config, &refused, next.quality.as_ref()));
                let plan = song.as_ref().filter(|_| asked && wanted && follow.is_none() && !other).and_then(|song| plan_mix(&config, song, Some(&track)));
                if let (Some(plan), Some(r)) = (plan, route.as_ref().filter(|r| !r.sink.empty())) {
                    crate::trace::log("mix", format_args!("{} follows: {plan:?}", track.id));
                    r.follow(&mut next, plan, &chain);
                    let mut d = state.data.hold();
                    (d.preparing, d.pending) = (false, None);
                    d.audio.error.clear();
                    coming = Some(Coming { song: next, track, local });
                    continue;
                }
                coming = None;
                // The restored song goes on where it was left.
                if let Some((_, at)) = state.resume.hold().take().filter(|(id, at)| *id == track.id && *at > 0.) { next.jump(at); }
                // With friends it comes in where they hear it.
                let join = state.join.hold().take().filter(|(id, _)| *id == track.id).map(|(_, at)| at());
                if let Some((at, _)) = join { if at > 0. { next.jump(at); } }
                let sounds = join.is_none_or(|j| j.1);
                let before = song.take();
                if let Some(song) = &before { song.remember_loudness(); }
                {
                    let mut d = state.data.hold();
                    d.duration = next.duration;
                    d.current = Some(track);
                    (d.finished, d.pending) = (false, None);
                    d.audio.loaded_track = next.track.id.clone();
                    d.audio.error.clear();
                }
                if other && sounds {
                    // It needs the output another way, which is opened below.
                    if let Some(r) = &route { r.sink.stop(); }
                } else if let Some(r) = &mut route {
                    drop(r.play(&mut next, sounds, loud(config.volume), &chain));
                    crate::trace::play_audible(&next.track.id, if local { "local file" } else { "native stream" });
                    state.data.hold().preparing = false;
                } else { force = true; }
                (song, wanted, asked) = (Some(next), sounds, false);
            }
            Ok(Audio::Stop) => {
                state.play_generation.fetch_add(1, Ordering::SeqCst);
                if let Some(song) = song.take() { song.remember_loudness(); }
                if let Some(r) = &route { r.sink.stop(); }
                (wanted, coming) = (false, None);
                *state.resume.hold() = None;
                let mut d = state.data.hold();
                (d.position, d.duration, d.pending, d.current, d.preparing, d.finished) = (0., 0., None, None, false, false);
                d.audio.loaded_track.clear();
            }
            Ok(command @ (Audio::Playing(_) | Audio::Toggle)) => {
                wanted = match command { Audio::Playing(value) => value, _ => !wanted };
                if let Some(r) = &mut route {
                    match &mut song {
                        // It ended here, or was cut off: go on from where it is.
                        // It sounds once the output is as it needs it, below.
                        Some(song) if wanted && r.exact() != suits(&config, &refused, song.quality.as_ref()) => state.data.hold().error.clear(),
                        Some(song) if wanted && r.sink.empty() => { state.data.hold().error.clear(); drop(r.resume(song, true, loud(config.volume), &chain)); }
                        _ if wanted => r.sink.play(),
                        _ => r.sink.pause(),
                    }
                }
            }
            Ok(Audio::Volume) => {
                // Apply the latest slider value, never an older queued drag event.
                let v=state.data.hold().volume;
                config.volume = v;
                if let Some(r) = &route { r.sink.set_volume(loud(v)); }
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Seek(v)) => if let Some(song) = &mut song {
                // What is left of the song before this one goes at once.
                if let Some(r) = &route { r.line.settle(); }
                song.jump(v);
                asked = false;
                if let Some(r) = route.as_mut().filter(|r| r.sink.empty()) {
                    drop(r.resume(song, wanted, loud(config.volume), &chain));
                    state.data.hold().finished = false;
                }
            },
            Ok(Audio::Output(id)) => {
                config.output = id;
                (force, refused) = (true, None);
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Effects(e)) => {
                *chain.fx.hold() = e.clone();
                config.effects = e.clone();
                state.data.hold().audio.effects = e;
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Crossfade(seconds)) => {
                config.crossfade = seconds.clamp(0., crate::audio::MAX_CROSSFADE);
                state.data.hold().audio.crossfade = config.crossfade;
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Mixing(on)) => {
                config.mixing = on;
                state.data.hold().audio.mixing = on;
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Exact(on)) => {
                (config.exact, refused) = (on, None);
                state.data.hold().audio.exact = on;
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Shape(shape)) => {
                // While following friends the speed is theirs, and the person's own is kept.
                config.shape = crate::audio::Shape { speed: if follow.is_some() { config.shape.speed } else { shape.speed }, ..shape };
                let (speed, trim) = follow.unwrap_or((config.shape.speed, 1.));
                chain.control.set(crate::audio::Shape { speed: speed * trim, ..config.shape });
                state.data.hold().audio.shape = crate::audio::Shape { speed, ..config.shape };
                dirty = Some(std::time::Instant::now());
            }
            Ok(Audio::Follow(new)) => {
                follow = new;
                let (speed, trim) = follow.unwrap_or((config.shape.speed, 1.));
                chain.control.set(crate::audio::Shape { speed: speed * trim, ..config.shape });
                state.data.hold().audio.shape.speed = speed;
            }
            Ok(Audio::Show(track, position, duration)) => restore(track, position, duration),
            Ok(Audio::Refresh) => (force, refused) = (true, None),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => (),
        }
        let failed = route
            .as_ref()
            .map(|r| r.failed.load(Ordering::Relaxed))
            .unwrap_or(false);
        // One that is lost again at once is not asked for a second time.
        if failed { if let Some((r, want)) = route.as_ref().filter(|r| r.since.elapsed() < Duration::from_secs(5)).and_then(|r| Some((r, r.exact()?))) {
            refused = Some(Refused { want, device: r.id.clone(), why: crate::exact::Refusal::Now("This output broke off in exact mode.".into()) });
        } }
        if wanted { rest = None; }
        let resting = !wanted && rest.get_or_insert_with(std::time::Instant::now).elapsed() > REST;
        let straight = if wanted { song.as_ref().and_then(|s| suits(&config, &refused, s.quality.as_ref())) } else if resting || !config.exact { None } else { route.as_ref().and_then(|r| r.exact()) };
        let switch = route.as_ref().is_some_and(|r| r.exact() != straight);
        // Listing every output is slow, so usually only the default one is compared.
        let listing = DEVICES_SHOWN.load(Ordering::Relaxed) + 2 >= uptime();
        let due = checked.elapsed() > Duration::from_secs(if listing { 1 } else if wanted { 2 } else { 10 });
        if due { checked = std::time::Instant::now(); }
        let settled = !force && !failed && !switch && !listing && config.output.is_empty()
            && due && route.as_ref().is_some_and(|r| default_output().is_some_and(|d| same_device(&r.device, &d)));
        if force || failed || switch || (due && !settled) {
            checked = std::time::Instant::now();
            let devices = output_devices();
            let target = if config.output.is_empty() {
                devices.iter().find(|(d, _)| d.is_default)
            } else {
                devices.iter().find(|(d, _)| d.id == config.output)
            };
            {
                let mut d = state.data.hold();
                d.audio.devices = devices.iter().map(|(info, _)| info.clone()).collect();
                d.audio.selected = config.output.clone();
            }
            let changed = match (route.as_ref(), target) {
                (Some(r), Some((_, dev))) => !same_device(&r.device, dev),
                (None, None) => false,
                _ => true,
            };
            if changed { refused = None; }
            if force || failed || changed || switch || route.is_none() {
                if let Some(r) = &route { r.sink.pause(); }
                // An output that one has to itself can't be opened twice.
                if straight.is_some() || route.as_ref().is_some_and(|r| r.exact().is_some()) { drop(route.take()); }
                let opened=target.ok_or_else(||if config.output.is_empty(){"Windows has no available default output.".to_string()}else{"The selected output is disconnected. Select another device or System default.".to_string()})
                    .and_then(|(info,dev)|{
                        if let Some(want) = straight {
                            match AudioRoute::straight(info, dev.clone(), config.volume, want) {
                                Ok(r) => return Ok((info.name.clone(), r)),
                                Err(why) => {
                                    crate::trace::log("exact", format_args!("{want:?} refused: {}", why.says()));
                                    refused = Some(Refused { want, device: info.id.clone(), why });
                                }
                            }
                        }
                        AudioRoute::open(info, dev.clone(),config.volume).map(|r|(info.name.clone(),r))
                    });
                let mut d = state.data.hold();
                match opened {
                    Ok((name, mut new)) => {
                        // The song goes on where the old output left it; it needn't be opened again.
                        if let Some(song) = &mut song {
                            // One that has ended stays ended.
                            if !d.finished { drop(new.resume(song, wanted, loud(config.volume), &chain)); }
                            if let Some(next) = &mut coming { if let Some(plan) = plan_mix(&config, song, Some(&next.track)) { new.follow(&mut next.song, plan, &chain); } }
                            if d.preparing && d.pending.is_none() { crate::trace::play_audible(&song.track.id, "native"); d.preparing = false; }
                        }
                        d.audio.active = name;
                        d.audio.format = match &new.way {
                            Way::Shared(s) => format!("{} Hz · {} channels", s.config().sample_rate(), s.config().channel_count()),
                            Way::Exact(s) => format!("{}-bit · {}", s.kind.bits().min(24), crate::audio::khz(s.want.rate)),
                        };
                        d.audio.error.clear();
                        route = Some(new);
                    }
                    Err(e) => {
                        route = None;
                        d.audio.active.clear();
                        d.audio.format.clear();
                        d.audio.error = e;
                        if song.is_some() && d.pending.is_none() { d.preparing = false; }
                    }
                }
            }
        }
        // How loud it is may turn out while it plays.
        if let Some(song) = song.as_mut().filter(|s| !s.levelled && config.shape.even) {
            if let Some(loudness) = crate::levels::known(&song.track.id) { song.clock.tell(loudness); song.levelled = true; }
        }
        // Where the song goes over into the next one, if it does (with friends, their host's player says), and what has to be known for it.
        let mut leaves = None;
        if let Some(song) = song.as_ref().filter(|_| wanted && !asked && coming.is_none() && follow.is_none()) {
            use crate::study::What;
            let (left, next) = ((song.duration - song.position()) / config.shape.speed as f64, state.coming.hold().clone());
            if studied.elapsed() > Duration::from_secs(1) {
                studied = std::time::Instant::now();
                if config.shape.even { if let Some(next) = &next { study(&state, &next.id, None, What::Loudness); } }
                if config.mixing && left < 90. {
                    study(&state, &song.track.id, Some(song.media.clone()), What::Tail);
                    if let Some(next) = &next { study(&state, &next.id, None, What::Head); }
                }
            }
            // A song that needs the output another way begins when this one is over.
            let alike = left >= 90. || route.as_ref().is_none_or(|r| r.exact() == next.as_ref().and_then(|n| suits(&config, &refused, local_file(&state, &n.id).and_then(|p| crate::quality::of(&p)).as_ref())));
            if left < 90. && alike { leaves = plan_mix(&config, song, next.as_ref()).map(|plan| {
                // One that is ready needs only a moment.
                let ready = next.is_some_and(|n| {
                    let opened = state.ready.hold().contains_key(&n.id);
                    opened || crate::files::path_of(&n.id).is_some() || state.data.hold().jobs.iter().any(|j| j.track.id == n.id && j.playable())
                });
                plan.from.min(song.duration) - if ready { 1.2 } else { 8. } * config.shape.speed as f64
            }); }
        }
        {
            let mut d = state.data.hold();
            let spotify = crate::spotify::active();
            #[cfg(windows)] let online=spotify||crate::embedded::active();
            #[cfg(not(windows))] let online=spotify;
            if let Some(r) = &route { d.audio.applied_volume = r.sink.volume(); }
            d.audio.quality = song.as_ref().and_then(|s| s.quality.clone()).unwrap_or_default();
            let exact = route.as_ref().and_then(|r| match &r.way { Way::Exact(s) => Some(s), Way::Shared(_) => None });
            d.audio.straight = exact.is_some();
            d.audio.turned = exact.map_or(1., |s| s.turned());
            d.audio.note = refused.as_ref().filter(|r| config.exact && route.as_ref().is_some_and(|o| o.id == r.device) && song.as_ref().is_some_and(|s| needs(&config, s.quality.as_ref()) == Some(r.want))).map(|r| r.why.says().to_owned()).unwrap_or_default();
            match &song {
                _ if spotify => {}
                _ if online => d.waiting = false,
                // With nothing loaded there may still be a song on show from the last session.
                None => (d.playing, d.waiting) = (false, false),
                Some(song) => {
                    let (pos, at) = song.reading();
                    if let Some(r) = &route {
                        if !d.preparing && leaves.is_some_and(|at| pos >= at) {
                            asked = true;
                            d.ended = d.ended.wrapping_add(1);
                        }
                        if r.sink.empty() && wanted {
                            song.remember_loudness();
                            (wanted, asked) = (false, false);
                            match song.feed.error() {
                                // Cut off, and out of reach for a while. It stays where it is.
                                Some(_) => d.error = "The connection to this song was lost. Press Play to go on.".into(),
                                None => {
                                    d.finished = true;
                                    if !d.preparing { d.ended = d.ended.wrapping_add(1); }
                                }
                            }
                        }
                    }
                    d.playing = wanted && route.as_ref().is_some_and(|r| !r.sink.is_paused() && !r.sink.empty());
                    d.waiting = d.playing && song.waiting();
                    (d.position, d.position_at) = (pos, Some(at));
                }
            }
            let now = fingerprint(&d);
            if now != shown {
                shown = now;
                if let Some(window) = WINDOW.get() { window.request_repaint(); }
            }
        }
        if dirty
            .map(|t| t.elapsed() > Duration::from_millis(400))
            .unwrap_or(false)
        {
            let _ = crate::store::write(
                &data_dir().join("audio.json"),
                &serde_json::to_vec(&config).unwrap_or_default(),
            );
            dirty = None;
        }
    }
}
#[cfg(test)]
mod tests {
    /// Lossless songs take the sound card for themselves, and give it back.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs a virtual sound card, see .github/workflows/sound.yml"]
    fn exact_output_comes_and_goes() {
        use super::*;
        use std::sync::atomic::Ordering::SeqCst;
        let _commands = crate::embedded::test_commands();
        init();
        let file = |name: &str, rate: u32, secs: u32| {
            let path = std::env::temp_dir().join(format!("skewplay-{name}.wav"));
            let bytes = rate * secs * 6;
            let mut wav = Vec::new();
            wav.extend(b"RIFF"); wav.extend((36 + bytes).to_le_bytes()); wav.extend(b"WAVEfmt "); wav.extend(16u32.to_le_bytes());
            wav.extend(1u16.to_le_bytes()); wav.extend(2u16.to_le_bytes()); wav.extend(rate.to_le_bytes()); wav.extend((rate * 6).to_le_bytes());
            wav.extend(6u16.to_le_bytes()); wav.extend(24u16.to_le_bytes()); wav.extend(b"data"); wav.extend(bytes.to_le_bytes());
            for i in 0..rate * secs { let v = ((i as f32 * 0.05).sin() * 2e6) as i32; for _ in 0..2 { wav.extend(&v.to_le_bytes()[..3]); } }
            fs::write(&path, wav).unwrap();
            path
        };
        let play = |path: &Path| {
            let media = Media::File(path.into());
            let track = Track { id: format!("file:{}", path.display()), title: "Test".into(), ..Default::default() };
            let generation = app().play_generation.fetch_add(1, SeqCst) + 1;
            { let mut d = app().data.hold(); d.current = Some(track.clone()); d.pending = Some(track.clone()); d.preparing = true; }
            start_prepared(app(), track.clone(), generation, media.clone(), prepare_audio(&media).unwrap());
            track.id
        };
        let until = |what: &str, is: &dyn Fn(&Snapshot) -> bool| {
            let t = std::time::Instant::now();
            while !is(&snapshot()) { assert!(t.elapsed() < Duration::from_secs(6), "{what}: {:?} at {}", snapshot().audio, snapshot().position); std::thread::sleep(Duration::from_millis(10)); }
            println!("{what}: after {:?}, {} at {:.2}", t.elapsed(), snapshot().audio.format, snapshot().position);
        };
        let free = || takes(&crate::audio::Device { is_default: true, ..Default::default() }).is_ok();
        let (a, b, c) = (file("a", 48_000, 12), file("b", 44_100, 12), file("c", 44_100, 2));
        let _ = app().audio.send(Audio::Exact(false));
        let id = play(&a);
        until("as always", &|s| s.playing && !s.preparing && s.audio.loaded_track == id && !s.audio.straight && s.position > 0.3);
        assert_eq!(snapshot().audio.quality.label().unwrap(), "WAV · 24-bit · 48 kHz");
        exact(true);
        until("switched on while it plays", &|s| s.playing && s.audio.straight);
        let at = snapshot().position;
        until("goes on", &|s| s.position > at + 0.5);
        assert!(!free() && snapshot().position < at + 2.);
        let id = play(&b);
        until("a song of another rate", &|s| s.playing && s.audio.loaded_track == id && s.audio.straight && s.audio.format.contains("44.1") && s.position > 0.3 && s.position < 2.);
        let _ = app().audio.send(Audio::Playing(false));
        until("paused", &|s| !s.playing);
        let at = snapshot().position;
        until("given back", &|s| !s.audio.straight);
        assert!(free() && (snapshot().position - at).abs() < 0.1);
        let _ = app().audio.send(Audio::Playing(true));
        until("played again", &|s| s.playing && s.audio.straight && s.position > at + 0.3);
        assert!(snapshot().position < at + 2.);
        let _ = app().audio.send(Audio::Seek(10.));
        until("moved", &|s| s.position > 10.2);
        let id = play(&c);
        until("the last one", &|s| s.audio.loaded_track == id && s.audio.straight && s.playing);
        until("is over", &|s| s.finished);
        until("and the output free", &|s| !s.audio.straight);
        assert!(free());
        let id = play(&a);
        until("once more", &|s| s.audio.loaded_track == id && s.audio.straight && s.playing);
        let _ = app().audio.send(Audio::Suspend);
        until("another player takes over", &|s| !s.audio.straight);
        assert!(free());
        exact(false);
        for f in [a, b, c] { let _ = fs::remove_file(f); }
    }
    #[cfg(windows)]
    #[test]
    #[ignore = "verifies competing playback routes with generated silent audio"]
    fn startup_race_and_preloaded_selection() {
        use super::*;
        use std::sync::atomic::Ordering::SeqCst;
        let commands=crate::embedded::test_commands();
        init();
        let path=std::env::temp_dir().join(format!("skewplay-race-{}.wav",std::process::id()));
        let bytes=48000u32*2*5;
        let mut wav=Vec::new();wav.extend(b"RIFF");wav.extend((36+bytes).to_le_bytes());wav.extend(b"WAVEfmt ");wav.extend(16u32.to_le_bytes());wav.extend(1u16.to_le_bytes());wav.extend(1u16.to_le_bytes());wav.extend(48000u32.to_le_bytes());wav.extend(96000u32.to_le_bytes());wav.extend(2u16.to_le_bytes());wav.extend(16u16.to_le_bytes());wav.extend(b"data");wav.extend(bytes.to_le_bytes());wav.resize(44+bytes as usize,0);fs::write(&path,wav).unwrap();
        let media=Media::File(path.clone());let track=favourites()[0].clone();
        let generation=app().play_generation.fetch_add(1,SeqCst)+1;
        app().native_race.store(generation,SeqCst);
        {let mut d=app().data.hold();d.current=Some(track.clone());d.pending=Some(track.clone());d.preparing=true;}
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
        {let mut d=app().data.hold();d.current=Some(second.clone());d.pending=Some(second.clone());d.preparing=true;}
        crate::embedded::load(&second.id);
        embedded_event(json!({"id":second.id,"state":1,"position":0.,"duration":100.}));
        assert_ne!(app().play_generation.load(SeqCst),generation);
        start_prepared(app(),second,generation,media.clone(),prepare_audio(&media).unwrap());
        assert!(crate::embedded::active(),"losing decoder must not stop the winner");
        crate::embedded::leave();
        // Ready songs bypass the embedded startup even when WebView is available.
        let third=favourites()[2].clone();app().ready.hold().insert(third.id.clone(),(media.clone(),prepare_audio(&media).unwrap()));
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
        let base=std::env::temp_dir().join(format!("skewplay-handoff-{}",std::process::id()));let first=base.with_extension("first.wav");let second=base.with_extension("second.wav");wav(&first);wav(&second);
        init();let tracks=favourites();
        let media=Media::File(first.clone());let prepared=prepare_audio(&media).unwrap();let state=app().clone();let id=tracks[0].id.clone();
        state.warming.hold().insert(id.clone());
        let preload=std::thread::spawn(move||{let _guard=WarmGuard{state:state.clone(),id:id.clone()};std::thread::sleep(Duration::from_millis(250));assert!(still_wanted(&state,&id,0));state.ready.hold().insert(id,(media,prepared));});
        let started=std::time::Instant::now();play(tracks[0].clone(),Some(base.with_extension("must-not-open.wav").to_string_lossy().into()));warm(Vec::new());
        wait_for(|s|s.playing&&s.audio.loaded_track==tracks[0].id);preload.join().unwrap();assert!(started.elapsed()<Duration::from_secs(2));assert!(snapshot().error.is_empty());
        let original=snapshot().volume;
        for percent in [0.,50.,100.]{let gain=crate::audio::volume_from_percent(percent);volume(gain);wait_for(|s|(s.audio.applied_volume-gain).abs()<0.00001);}
        volume(original);wait_for(|s|(s.audio.applied_volume-original).abs()<0.00001);
        let before=snapshot().position;let generation=app().play_generation.fetch_add(1,std::sync::atomic::Ordering::SeqCst)+1;
        {let mut s=app().data.hold();s.preparing=true;s.pending=Some(tracks[1].clone());}
        assert_eq!(app().play_generation.load(std::sync::atomic::Ordering::SeqCst),generation);wait_for(|s|{assert!(s.playing&&s.current.as_ref().is_some_and(|t|t.id==tracks[0].id),"{s:?}");s.position>before+0.15});
        // A song that was only ever a file, which is gone.
        play(Track{id:"gone".into(),..tracks[2].clone()},Some(base.with_extension("missing.wav").to_string_lossy().into()));wait_for(|s|!s.preparing&&!s.error.is_empty());let failed=snapshot();assert!(failed.playing);assert_eq!(failed.current.unwrap().id,tracks[0].id);assert!(failed.pending.is_none());
        play(tracks[1].clone(),Some(second.to_string_lossy().into()));wait_for(|s|s.playing&&!s.preparing&&s.current.as_ref().is_some_and(|t|t.id==tracks[1].id));
        let ended=snapshot().ended;seek(15.8);wait_for(|s|s.ended>ended);std::thread::sleep(Duration::from_millis(150));assert_eq!(snapshot().ended,ended+1);assert!(snapshot().finished);
        toggle();wait_for(|s|s.playing&&!s.finished);
        stop();wait_for(|s|s.current.is_none());let _=fs::remove_file(first);let _=fs::remove_file(second);
    }

    use super::*;
    #[test]
    fn late_reports_of_the_place_are_evened_out() {
        // The page asks four times a second, and what it knows is up to a quarter second old.
        let (mut place, mut last) = (None, 0.);
        for i in 0..200 {
            let real = 10. + i as f64 * 0.25;
            let told = real - [0.02, 0.21, 0.14, 0.08, 0.24, 0.17][i % 6];
            place = Some(steady(place.map(|p: f64| p + real - last), told));
            last = real;
            if i > 6 { let late = real - place.unwrap(); assert!((0.0..0.09).contains(&late), "{late} late at {real}"); }
        }
        assert_eq!(steady(Some(50.), 20.), 20., "a jump counts at once");
        assert_eq!(steady(None, 20.), 20.);
    }
    #[test]
    #[ignore = "plays SKEWPLAY_CLICKS and prints when each second of it is shown, to compare with a recording"]
    fn shown_seconds() {
        let file = std::env::var("SKEWPLAY_CLICKS").unwrap();
        init();
        play(favourites()[0].clone(), Some(file));
        // Like the window: the player is asked five times a second, and time is added in between.
        let (mut asked, mut s, mut next) = (std::time::Instant::now(), snapshot(), 1.);
        while next < 20. {
            if asked.elapsed() > Duration::from_millis(200) { (s, asked) = (snapshot(), std::time::Instant::now()); }
            let shown = s.now();
            if shown >= next {
                println!("SHOWN {next} {:.4}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());
                next += 1.;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        stop();
    }
    #[test]
    #[ignore = "opens the real output with quiet generated tones"]
    fn songs_fade_into_each_other_and_resume_where_they_were() {
        let wait = |what: &str, check: &dyn Fn(&Snapshot) -> bool| { let t = std::time::Instant::now(); loop { let s = snapshot(); if check(&s) { return s; } assert!(t.elapsed() < Duration::from_secs(12), "{what}: {s:?}"); std::thread::sleep(Duration::from_millis(10)); } };
        let tone = |name: &str, hz: f32| {
            let path = std::env::temp_dir().join(format!("skewplay-{name}-{}.wav", std::process::id()));
            let samples: Vec<u8> = (0..48000 * 24).flat_map(|i| (((i as f32 * hz * std::f32::consts::TAU / 48000.).sin() * 8000.) as i16).to_le_bytes()).collect();
            let mut wav = Vec::new();
            wav.extend(b"RIFF"); wav.extend((36 + samples.len() as u32).to_le_bytes()); wav.extend(b"WAVEfmt "); wav.extend(16u32.to_le_bytes()); wav.extend(1u16.to_le_bytes()); wav.extend(1u16.to_le_bytes());
            wav.extend(48000u32.to_le_bytes()); wav.extend(96000u32.to_le_bytes()); wav.extend(2u16.to_le_bytes()); wav.extend(16u16.to_le_bytes()); wav.extend(b"data"); wav.extend((samples.len() as u32).to_le_bytes()); wav.extend(samples);
            fs::write(&path, wav).unwrap();
            path
        };
        let (low, high) = (tone("low", 440.), tone("high", 1320.));
        init();
        let songs = favourites();
        // The last session's song waits, paused, where it was; seeking moves that place.
        restore(songs[0].clone(), 9., 24.);
        std::thread::sleep(Duration::from_millis(500));
        let s = snapshot();
        assert!(!s.playing && s.position == 9. && s.current.as_ref().unwrap().id == songs[0].id, "{s:?}");
        seek(15.);
        *app().last_local.hold() = Some((songs[0].id.clone(), low.clone()));
        toggle();
        let s = wait("resumed", &|s| s.playing);
        assert!((14.9..16.5).contains(&s.position), "resumed at {}", s.position);
        // Near its end it asks for the next song, which fades in while it still plays.
        crossfade(4.);
        let ended = snapshot().ended;
        let s = wait("asks early", &|s| s.ended > ended);
        assert!(s.playing && !s.finished && s.position < 20., "asked at {}", s.position);
        play(songs[1].clone(), Some(high.to_string_lossy().into()));
        wait("next song", &|s| s.playing && s.current.as_ref().is_some_and(|t| t.id == songs[1].id));
        std::thread::sleep(Duration::from_secs(6));
        let s = snapshot();
        assert_eq!(s.ended, ended + 1, "the end of the faded song isn't counted twice");
        assert!(s.playing && s.position > 5. && (s.audio.applied_volume - s.volume).abs() < 1e-4, "{s:?}");
        crossfade(0.);
        stop();
        for path in [low, high] { let _ = fs::remove_file(path); }
    }
    #[test]
    #[ignore = "plays two generated songs, 40 seconds in all, through the real output: record it to hear the mix"]
    fn songs_are_mixed_on_the_beat_and_equally_loud() {
        use crate::beats::tests::{Band, RATE};
        let songs: Vec<(Track, PathBuf)> = [("one", 120., 1.6f32), ("two", 125., 0.35)].map(|(name, bpm, gain)| {
            let path = std::env::temp_dir().join(format!("skewplay-{name}-{}.wav", std::process::id()));
            let samples: Vec<u8> = Band { bpm, start: 0.4, bars: 22, drums: true, tune: true, key: 110. }.play().iter().chain(&vec![0.; RATE as usize * 4]).flat_map(|v| (((v * gain).clamp(-1., 1.) * 32767.) as i16).to_le_bytes()).collect();
            let mut wav = Vec::new();
            wav.extend(b"RIFF"); wav.extend((36 + samples.len() as u32).to_le_bytes()); wav.extend(b"WAVEfmt "); wav.extend(16u32.to_le_bytes()); wav.extend(1u16.to_le_bytes()); wav.extend(2u16.to_le_bytes());
            wav.extend(RATE.to_le_bytes()); wav.extend((RATE * 4).to_le_bytes()); wav.extend(4u16.to_le_bytes()); wav.extend(16u16.to_le_bytes()); wav.extend(b"data"); wav.extend((samples.len() as u32).to_le_bytes()); wav.extend(samples);
            fs::write(&path, wav).unwrap();
            (Track { id: format!("file:{}", path.display()), title: name.into(), ..Default::default() }, path)
        }).into();
        let wait = |what: &str, secs: u64, check: &dyn Fn(&Snapshot) -> bool| { let t = std::time::Instant::now(); loop { let s = snapshot(); if check(&s) { return s; } assert!(t.elapsed() < Duration::from_secs(secs), "{what}: {s:?}"); std::thread::sleep(Duration::from_millis(10)); } };
        init();
        volume(1.);
        mixing(true);
        coming(Some(songs[1].0.clone()));
        play(songs[0].0.clone(), None);
        wait("plays", 3, &|s| s.playing);
        seek(26.);
        let ended = snapshot().ended;
        let s = wait("asks for the next song", 25, &|s| s.ended > ended);
        assert!(s.playing && !s.finished, "{s:?}");
        play(songs[1].0.clone(), None);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(snapshot().current.unwrap().id, songs[0].0.id, "the first song stays on show until the next one sounds");
        let s = wait("goes over", 5, &|s| s.current.as_ref().is_some_and(|t| t.id == songs[1].0.id));
        println!("went over at {:?}, {:.2} s into the next song; ends {:?}", std::time::SystemTime::now(), s.position, crate::study::ends(&songs[1].0.id));
        assert!(s.playing && s.position < 1.2 && s.audio.loaded_track == songs[1].0.id && !s.preparing);
        std::thread::sleep(Duration::from_secs(12));
        let s = snapshot();
        assert!(s.playing && (11. ..14.5).contains(&s.position) && s.ended == ended + 1, "{s:?}");
        // A jump at once, and then to the end, which nothing follows.
        seek(5.);
        wait("jumps", 2, &|s| (5. ..6.).contains(&s.position));
        coming(None);
        seek(45.);
        wait("ends", 6, &|s| s.finished);
        stop();
        mixing(false);
        for (_, path) in songs { let _ = fs::remove_file(path); }
    }
    #[test]
    fn the_ends_of_a_song_on_a_server_are_heard_without_all_of_it() {
        let fetched = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = fetched.clone();
        let stream = test_stream(range_server(PIECES.to_vec(), move |_| { count.fetch_add(1, std::sync::atomic::Ordering::SeqCst); Act::Whole }));
        let mut far = crate::stream_audio::Decoder::new(Box::new(Ranged::new(&stream).unwrap()), None, 0., None).unwrap();
        let whole = whole_song();
        use crate::feed::Decode;
        let (length, channels, rate) = (far.duration(), far.channels(), far.rate() as f64);
        for at in [length - 5., 2.] {
            far.seek(at).unwrap();
            let mut sound = Vec::new();
            while sound.len() < 20_000 && far.read(&mut sound).unwrap() {}
            let from = (at * rate).round() as usize * channels;
            assert!(sound.iter().zip(&whole[from..]).all(|(a, b)| (a - b).abs() < 1e-4), "another place than {at}");
        }
        assert!(fetched.load(std::sync::atomic::Ordering::SeqCst) < 8);
        // A server that refuses, or sends everything, is left alone.
        assert!(Ranged::new(&test_stream(range_server(PIECES.to_vec(), |_| Act::Refuse))).is_err());
    }
    #[test]
    #[ignore = "downloads a real song as M4A and decodes the saved file"]
    fn online_download_saves_a_playable_m4a() {
        init();
        let state = app();
        let stream = get_stream(state, "JGwWNGJdvx8", None).expect("resolve public audio");
        let path = std::env::temp_dir().join(format!("skewplay-download-{}.m4a", std::process::id()));
        let last = std::sync::Mutex::new(0f32);
        let started = std::time::Instant::now();
        save_stream(&stream, &path, &|p| *last.hold() = p, &|| false).expect("save stream");
        let size = fs::metadata(&path).unwrap().len();
        assert!(size > 1_000_000, "a whole song, got {size} bytes");
        assert!(*last.hold() > 99.);
        let audio = prepare_audio(&Media::File(path.clone())).expect("decode saved M4A");
        assert!(audio.duration > 200., "duration {}", audio.duration);
        for place in [0., 120.] { audio.feed.jump(place); assert!(audio.first(48000).iter().any(|s| s.abs() > 0.01), "silent at {place}"); }
        println!("saved {size} bytes in {:?}; duration {:.0}s", started.elapsed(), audio.duration);
        let _ = fs::remove_file(&path);
    }
    /// How the server below treats a request: it answers, but breaks off (at once, or a moment
    /// later) or falls silent after so many bytes, or it refuses.
    enum Act { Whole, Cut(usize), CutLater(usize), Hang(usize), Refuse }
    /// Serves `bytes` over HTTP with byte ranges, like the audio servers do. `act` decides what
    /// happens to each request, by its number.
    fn range_server(bytes: Vec<u8>, act: impl Fn(usize) -> Act + Send + Sync + 'static) -> String {
        use std::io::{BufRead, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (bytes, act) = (Arc::new(bytes), Arc::new(act));
        std::thread::spawn(move || for (number, stream) in listener.incoming().flatten().enumerate() {
            let (bytes, act) = (bytes.clone(), act.clone());
            std::thread::spawn(move || {
                let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                let mut range = None;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" { break; }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        let (a, b) = v.trim().split_once('-').unwrap();
                        range = Some((a.parse::<usize>().unwrap(), b.parse::<usize>().ok()));
                    }
                }
                let mut out = stream;
                let total = bytes.len();
                let (a, b) = range.map(|(a, b)| (a, b.unwrap_or(total - 1).min(total - 1))).unwrap_or((0, total - 1));
                let body = &bytes[a..=b];
                let act = act(number);
                if matches!(act, Act::Refuse) { let _ = write!(out, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); return; }
                let _ = write!(out, "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {a}-{b}/{total}\r\nConnection: close\r\n\r\n", body.len());
                match act {
                    Act::Cut(after) => { let _ = out.write_all(&body[..after.min(body.len())]); }
                    Act::CutLater(after) => {
                        for piece in body[..after.min(body.len())].chunks(1400) { let _ = out.write_all(piece); std::thread::sleep(Duration::from_millis(2)); }
                        std::thread::sleep(Duration::from_millis(900));
                    }
                    Act::Hang(after) => { let _ = out.write_all(&body[..after.min(body.len())]); std::thread::sleep(Duration::from_secs(20)); }
                    _ => { let _ = out.write_all(body); }
                }
            });
        });
        format!("http://{addr}/audio")
    }
    fn test_stream(url: String) -> ResolvedStream {
        ResolvedStream { url, headers: Default::default(), duration: 0., resolved: std::time::Instant::now(), available_at: None, ttl: Duration::from_secs(60), direct: true, visitor: String::new(), video: String::new() }
    }
    const PIECES: &[u8] = include_bytes!("../tests/fixtures/pieces.m4a");
    /// The song in `PIECES` as it sounds when nothing goes wrong.
    fn whole_song() -> Vec<f32> {
        use crate::feed::Decode;
        let mut decoder = crate::stream_audio::Decoder::new(Box::new(std::io::Cursor::new(PIECES)), Some(PIECES.len() as u64), 0., None).unwrap();
        let mut sound = Vec::new();
        while decoder.read(&mut sound).unwrap() {}
        sound
    }
    #[test]
    fn a_song_survives_a_bad_connection() {
        // Every answer breaks off, and one falls silent.
        let url = range_server(PIECES.to_vec(), |n| if n == 1 { Act::Hang(9_000) } else { Act::Cut(34_000) });
        let audio = prepare_audio(&Media::Stream(test_stream(url))).expect("open");
        let sound = audio.first(usize::MAX);
        let whole = whole_song();
        assert_eq!(sound.len(), whole.len());
        // To within the noise the decoder makes up itself (it starts over where a song is reopened).
        assert!(sound.iter().zip(&whole).all(|(a, b)| (a - b).abs() < 1e-2), "something else came out");
    }
    #[test]
    fn a_refused_song_goes_on_from_a_new_address_or_says_so() {
        let whole = whole_song();
        // The address stops working part-way. A newer one is at hand.
        let refusing = || range_server(PIECES.to_vec(), |n| if n == 0 { Act::CutLater(40_000) } else { Act::Refuse });
        let old = ResolvedStream { video: "a-test-song".into(), ..test_stream(refusing()) };
        let new = test_stream(range_server(PIECES.to_vec(), |_| Act::Whole));
        let sound = prepare_with(&Media::Stream(old), move |_| Ok(new.clone())).expect("open").first(usize::MAX);
        assert!(sound.len() == whole.len() && sound.iter().zip(&whole).all(|(a, b)| (a - b).abs() < 1e-2), "{} of {} samples", sound.len(), whole.len());
        // No other address: what arrived plays, and then it is an error rather than the end.
        let audio = prepare_audio(&Media::Stream(test_stream(refusing()))).expect("open");
        let (mut heard, mut listener) = (Vec::new(), audio.feed.listen());
        loop { match crate::feed::Supply::read(&mut listener, &mut heard) { crate::feed::Got::End => break, crate::feed::Got::Waiting => std::thread::sleep(Duration::from_millis(1)), _ => {} } }
        assert!(heard.len() > whole.len() / 4 && heard.len() < whole.len() * 3 / 4, "{} of {} samples", heard.len(), whole.len());
        assert!(audio.feed.error().is_some_and(|e| e.contains("403")), "{:?}", audio.feed.error());
    }
    #[test]
    #[ignore = "needs SKEWPLAY_TEST_M4A, a DASH-style M4A (ffmpeg -movflags +dash+global_sidx)"]
    fn download_saves_ranges_into_a_playable_m4a() {
        let bytes = fs::read(std::env::var("SKEWPLAY_TEST_M4A").expect("SKEWPLAY_TEST_M4A")).expect("read SKEWPLAY_TEST_M4A");
        let stream = test_stream(range_server(bytes.clone(), |_| Act::Whole));
        let path = std::env::temp_dir().join(format!("skewplay-range-{}.m4a", std::process::id()));
        let seen = Mutex::new(Vec::new());
        save_stream(&stream, &path, &|p| seen.hold().push(p), &|| false).expect("save");
        assert_eq!(fs::read(&path).unwrap(), bytes, "saved file matches byte for byte");
        let seen = seen.into_inner().unwrap();
        assert!(seen.windows(2).all(|w| w[0] <= w[1]) && *seen.last().unwrap() >= 99.9);
        let audio = prepare_audio(&Media::File(path.clone())).expect("decode saved M4A");
        assert!((audio.duration - 240.).abs() < 2., "duration {}", audio.duration);
        for place in [0., 200.] { audio.feed.jump(place); assert_eq!(audio.first(48000).len(), 48000 / 2048 * 2048 + 2048, "at {place}"); }
        // Cancelling stops the download.
        let cancelled = save_stream(&stream, &path, &|_| {}, &|| true);
        assert_eq!(cancelled, Err("Cancelled".into()));
        let _ = fs::remove_file(&path);
    }
    #[test]
    fn download_names_are_safe_on_windows() {
        let track = Track { id: "abcdefghijk".into(), title: "AC/DC: Back in Black?  ".into(), artist: "AC/DC".into(), image: String::new(), ..Default::default() };
        assert_eq!(download_name(&track), "AC DC Back in Black - AC DC [abcdefghijk].m4a");
        let blank = Track { id: "abcdefghijk".into(), title: "...".into(), artist: String::new(), image: String::new(), ..Default::default() };
        assert_eq!(download_name(&blank), "Song [abcdefghijk].m4a");
    }
    #[test]
    #[ignore = "plays real songs from YouTube, without an output"]
    fn online_songs_start_and_jump() {
        init();
        for id in ["JGwWNGJdvx8", "4NRXx6U8ABQ", "fLexgOxsZu0"] {
            let started = std::time::Instant::now();
            let stream = get_stream(app(), id, None).expect("resolve public audio");
            let found = started.elapsed();
            let (_, audio) = prepare_or_fallback(app(), id, Media::Stream(stream), None).expect("open audio");
            assert!(audio.duration > 100. && !audio.first(4096).is_empty());
            let first = started.elapsed();
            // Forwards past what has arrived, further back, and forwards again.
            for place in [audio.duration * 0.8, 30., 90.] {
                let asked = std::time::Instant::now();
                audio.feed.jump(place);
                assert!(asked.elapsed() < Duration::from_millis(20), "a jump waited");
                assert!(audio.first(48000).iter().any(|s| s.abs() > 0.001), "silent at {place}");
                println!("  to {place:.0} s: {:?}", asked.elapsed());
            }
            println!("{id}: found after {found:?}, first sound after {first:?}");
        }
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
            std::env::temp_dir().join(format!("skewplay-audio-test-{}.wav", std::process::id()));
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
        let chain = Chain { fx: Default::default(), control: Arc::new(crate::tempo::Control::new(Default::default())) };
        let mut song = Song::new(&Track::default(), Media::File(path.clone()), prepare_audio(&Media::File(path.clone())).unwrap());
        song.jump(2.);
        let mut first = AudioRoute::open(&devices[default].0, devices[default].1.clone(), 0.).expect("open exact Windows default");
        drop(first.play(&mut song, false, 0., &chain));
        assert!(first.sink.is_paused() && song.position() == 2.);
        let mut next = AudioRoute::open(&devices[second].0, devices[second].1.clone(), 0.).expect("open selected output");
        drop(next.resume(&mut song, false, 0., &chain));
        assert!(next.sink.is_paused() && song.position() == 2.);
        next.sink.play();
        std::thread::sleep(Duration::from_millis(600));
        assert!(song.position() > 2.1, "audio clock advances: {}", song.position());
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
    app().data.hold().connected=true;
    Ok(())
}
pub fn connect_music_browser(raw: String) -> Result<()> {
    let result = crate::music::connect_browser(&raw);
    if result.is_ok() {
        app().data.hold().connected = true;
    }
    result
}

pub fn history() -> Vec<Recent> {
    fs::read(data_dir().join("recent.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
/// What was playing when SkewPlay was last open.
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
pub struct LastPlayed { pub id: String, pub position: f64, pub duration: f64 }
fn read_json<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    fs::read(data_dir().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
pub fn last_session() -> (crate::queue::Queue, LastPlayed) { (read_json("queue.json"), read_json("last-played.json")) }
pub fn save_queue(queue: &crate::queue::Queue) {
    if let Ok(queue) = serde_json::to_vec(queue) { let _ = crate::store::write(&data_dir().join("queue.json"), &queue); }
}
pub fn save_last_played(last: &LastPlayed) {
    if let Ok(last) = serde_json::to_vec(last) { let _ = crate::store::write(&data_dir().join("last-played.json"), &last); }
}
pub fn save_history(history: &[Recent]) {
    if let Ok(history) = serde_json::to_vec(history) { let _ = crate::store::write(&data_dir().join("recent.json"), &history); }
}
#[cfg(test)]
mod session_cookie_tests {
    use super::*;
    #[test]
    fn writes_youtube_cookie_file_and_removes_it() {
        let dir = std::env::temp_dir().join(format!("skewplay-cookie-test-{}", std::process::id()));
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
