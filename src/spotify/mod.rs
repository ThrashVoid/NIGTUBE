//! Spotify inside SkewPlay, with the mechanism of Spotifast (github.com/crmne/spotifast, MIT,
//! see THIRD-PARTY-NOTICES.md): the Web API shows the library and starts songs, and Spotify's
//! own player, Soloist, makes the sound, up to lossless. Songs never mix with other music.
//!
//! SkewPlay's queue leads. `plan` tells what comes next; the player gets those songs in one list,
//! so they follow each other without a gap, and is put right where the queue has changed since.
pub mod auth;
mod player;
pub mod web;

use crate::{hold::Hold, model::Track};
use player::{Exit, Launch, Running};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{sync::{atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst}, mpsc, Mutex, OnceLock}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

pub type Result<T> = std::result::Result<T, String>;

/// Where a key for the player comes from.
pub const KEYS: &str = "https://developer.spotify.com/dashboard/soloist";
/// Songs handed to the player at once; the rest follow one by one.
const LIST: usize = 300;
/// The player is closed after being out of use for this long.
const REST: Duration = Duration::from_secs(15 * 60);

/// Songs and episodes of Spotify's.
pub fn is(id: &str) -> bool { id.starts_with("spotify:") }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub client: String,
    /// 2 normal, 3 high, 4 very high, 5 lossless.
    pub quality: u8,
}
impl Default for Settings { fn default() -> Self { Self { client: String::new(), quality: 5 } } }
pub const QUALITIES: [(u8, &str); 4] = [(5, "Lossless"), (4, "Very high"), (3, "High"), (2, "Normal")];

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);
fn settings_file() -> std::path::PathBuf { crate::native::data_dir().join("spotify.json") }
pub fn settings() -> Settings {
    SETTINGS.hold().get_or_insert_with(|| std::fs::read(settings_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()).clone()
}
pub fn set_settings(new: Settings) {
    let old = settings();
    if old == new { return; }
    *SETTINGS.hold() = Some(new.clone());
    if !cfg!(test) { let _ = crate::store::write(&settings_file(), &serde_json::to_vec(&new).unwrap_or_default()); }
    // The player reads its quality as it starts.
    if old.quality != new.quality { restart(); }
}

fn http() -> Result<reqwest::blocking::Client> { crate::native::http() }
/// Spotify's servers, or a stand-in while testing a development build.
fn server(name: &str, real: &str) -> String {
    #[cfg(debug_assertions)]
    if let Ok(stand_in) = std::env::var(format!("SKEWPLAY_SPOTIFY_{}", name.to_uppercase())) { return stand_in; }
    let _ = name;
    real.to_owned()
}

/// Secrets live in Credential Manager. Elsewhere they last until SkewPlay closes.
#[cfg(windows)]
fn secret(name: &str) -> Option<String> { keyring::Entry::new("NIGTUBE-Rust", name).ok()?.get_password().ok().filter(|s| !s.is_empty()) }
#[cfg(windows)]
fn set_secret(name: &str, value: &str) -> Result<()> {
    let entry = keyring::Entry::new("NIGTUBE-Rust", name).map_err(|e| e.to_string())?;
    if value.is_empty() { let _ = entry.delete_credential(); return Ok(()); }
    entry.set_password(value).map_err(|e| format!("Windows couldn't keep the sign-in: {e}"))
}
#[cfg(not(windows))]
static SECRETS: Mutex<std::collections::BTreeMap<String, String>> = Mutex::new(std::collections::BTreeMap::new());
#[cfg(not(windows))]
fn secret(name: &str) -> Option<String> { SECRETS.hold().get(name).cloned().or_else(|| std::env::var(format!("SKEWPLAY_SECRET_{}", name.to_uppercase())).ok()).filter(|s| !s.is_empty()) }
#[cfg(not(windows))]
fn set_secret(name: &str, value: &str) -> Result<()> { SECRETS.hold().insert(name.into(), value.into()); Ok(()) }

/// The key for the player, as Spotify hands them out: one word of plain characters.
pub fn plausible_key(key: &str) -> bool { (8..=1200).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic()) }
static HAS_KEY: Mutex<Option<bool>> = Mutex::new(None);
pub fn has_key() -> bool { *HAS_KEY.hold().get_or_insert_with(|| secret("soloist").is_some()) }
/// Saves the key, or forgets it and the player's own sign-in with it.
pub fn set_key(key: &str) -> Result<()> {
    set_secret("soloist", key)?;
    *HAS_KEY.hold() = Some(!key.is_empty());
    if key.is_empty() {
        quit();
        std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(2)); let _ = std::fs::remove_dir_all(player::root().join("data")); });
    } else { restart(); }
    Ok(())
}

/// What the player is doing, for Settings and the Spotify page.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default] Off,
    Downloading(f32),
    Starting,
    /// It waits to be picked once in Spotify's own app.
    Pairing,
    Ready,
    Failed(String),
}
static STATUS: Mutex<Status> = Mutex::new(Status::Off);
pub fn status() -> Status { STATUS.hold().clone() }
fn set_status(new: Status) {
    let changed = { let mut s = STATUS.hold(); std::mem::replace(&mut *s, new.clone()) != new };
    if changed { crate::native::redraw(); }
}
/// The name the player goes by in Spotify's apps.
pub fn name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| match std::env::var("COMPUTERNAME") { Ok(pc) if !pc.trim().is_empty() => format!("SkewPlay on {}", pc.trim()), _ => "SkewPlay".into() })
}

/// What was asked for but isn't heard yet.
#[derive(Clone, Debug)]
struct Wanted { track: Track, before: String, from: f64, sent: bool }

/// The player as last heard from.
#[derive(Debug, Default)]
struct Live {
    wanted: Option<Wanted>,
    /// The song the player has, by its own name for it: Spotify may play another release of it.
    uri: String,
    track: Option<Track>,
    playing: bool,
    buffering: bool,
    position: f64,
    at: Option<Instant>,
    duration: f64,
    /// The tier and bit depth it plays in.
    quality: (String, u64),
    volume: Option<f32>,
    /// What the player goes on with: its id and name.
    next: Option<(String, String)>,
    /// A song already slipped in before that, to follow the queue.
    slipped: String,
    /// Another of the account's devices has taken over.
    away: bool,
    list: Vec<String>,
    /// The queue ended just now: what the player went on with is being stopped.
    over: Option<Instant>,
}
/// Songs to come, the current one first, and how the queue ends.
#[derive(Clone, Default)]
struct Plan { songs: Vec<Track>, again: bool, similar: bool }

/// What has to be done after something was heard.
#[derive(Debug, PartialEq)]
enum Then { Nothing, Show, Begin(Track), End, Tell(Value) }

impl Live {
    fn place(&self) -> f64 {
        let on = self.playing && !self.buffering;
        let p = self.position + self.at.filter(|_| on).map_or(0., |at| at.elapsed().as_secs_f64());
        if self.duration > 0. { p.min(self.duration) } else { p }
    }
    fn near_end(&self, fade: f64) -> bool { self.duration > 0. && self.place() > self.duration - 3. - fade }

    /// Takes in one event of the player's. `now` is the time in milliseconds.
    fn hear(&mut self, event: &Value, now: i64, plan: &Plan) -> Then {
        match event["type"].as_str().unwrap_or("") {
            "volume_changed" => { self.volume = event["volume"].as_f64().map(|v| v as f32 / 100.); return Then::Show; }
            "queue_changed" => {
                self.next = event["upcoming"].as_array().and_then(|u| u.first()).map(|e| (said(&e["item"]["uri"]), said(&e["item"]["decorations"]["identity"]["name"])));
                return self.keep_to(plan);
            }
            "playback_state" | "track_changed" | "playback_changed" | "position_sync" | "auth_state" | "device_changed" => {}
            _ => return Then::Nothing,
        }
        if self.wanted.is_none() && self.over.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) { return Then::Nothing; }
        if let Some(active) = event["is_active"].as_bool().filter(|_| self.wanted.is_none()) {
            self.away = !active;
            if self.away { self.stop_here(); self.playing = false; }
        }
        let status = event["status"].as_str();
        let ending = self.near_end(0.);
        let mut then = Then::Show;
        if event["item"].is_object() { match self.item(&event["item"], status, plan) { Some(t) => then = t, None => return Then::Nothing } }
        // Words about the song before the one that was asked for.
        else if self.wanted.is_some() && status != Some("playing") { return Then::Nothing; }
        if then != Then::Show { return then; }
        if let Some(tier) = event["audio_quality"]["tier"].as_str() { self.quality = (tier.into(), event["audio_quality"]["source_bit_depth"].as_u64().unwrap_or(0)); }
        if let Some(v) = event["volume"].as_f64() { self.volume = Some(v as f32 / 100.); }
        if let Some(status) = status {
            let was = self.playing;
            self.stop_here();
            self.playing = matches!(status, "playing" | "buffering");
            self.buffering = status == "buffering";
            // It stopped by itself at the end of its last song.
            if was && !self.playing && ending && self.wanted.is_none() { return Then::End; }
        }
        let p = &event["position"];
        if let Some(ms) = p["position_ms"].as_f64() {
            // How long ago that was; clocks that disagree say nothing.
            let late = p["timestamp_ms"].as_i64().map(|t| now - t).filter(|l| (0..10_000).contains(l)).unwrap_or(0) as f64;
            let moving = self.playing && !self.buffering && p["speed"].as_f64().unwrap_or(1.) > 0.;
            self.position = (ms + if moving { late } else { 0. }) / 1000.;
            self.at = Some(Instant::now());
        }
        then
    }
    fn stop_here(&mut self) { self.position = self.place(); self.at = Some(Instant::now()); }

    /// The player has this song now. `None` when that is about a song it is still leaving.
    fn item(&mut self, item: &Value, status: Option<&str>, plan: &Plan) -> Option<Then> {
        let uri = said(&item["uri"]);
        if uri.is_empty() { return Some(Then::Show); }
        let length = item["decorations"]["playback"]["duration_ms"].as_f64().unwrap_or(0.) / 1000.;
        if let Some(wanted) = &self.wanted {
            let on = matches!(status, Some("playing" | "buffering"));
            let changed = uri != wanted.before;
            // The same song again counts once the player was asked for it, and another song only
            // if it is a different release of this one.
            let here = if uri == wanted.track.id { changed || wanted.sent } else { changed && wanted.sent && (on || same(&wanted.track, &read(item))) };
            if !here { return None; }
            let wanted = self.wanted.take()?;
            self.begin(uri, wanted.track, length, wanted.from);
            // Its sound is still to come.
            (self.playing, self.buffering) = (true, true);
            return Some(Then::Show);
        }
        if uri == self.uri {
            if length > 0. { self.duration = length; }
            return Some(Then::Show);
        }
        let by_itself = self.near_end(FADE.load(SeqCst) as f64) && self.playing;
        let track = read(item);
        if !by_itself {
            // Picked in another of Spotify's apps, if it plays.
            if !matches!(status, Some("playing" | "buffering")) { return Some(if status.is_none() { Then::Tell(json!({"command": "get_state"})) } else { Then::Nothing }); }
            let track = plan.songs.iter().find(|t| t.id == uri).cloned().unwrap_or(track);
            self.begin(uri, track, length, 0.);
            return Some(Then::Show);
        }
        match plan.songs.get(1) {
            Some(next) if next.id == uri || same(next, &track) => { self.begin(uri, next.clone(), length, 0.); Some(Then::Show) }
            Some(next) => Some(Then::Begin(next.clone())),
            // Its list is over. It may go on with songs like these, if that is wanted.
            None if plan.similar && !plan.again && !self.list.contains(&uri) && !matches!(status, Some("paused" | "idle")) => { self.begin(uri, track, length, 0.); Some(Then::Show) }
            None => Some(Then::End),
        }
    }
    fn begin(&mut self, uri: String, track: Track, length: f64, from: f64) {
        self.duration = if length > 0. { length } else { track.seconds as f64 };
        (self.uri, self.track) = (uri, Some(track));
        (self.position, self.at) = (from, Some(Instant::now()));
        self.slipped.clear();
        (self.away, self.over) = (false, None);
    }
    /// Slips the queue's next song in, if the player means to go on with another.
    fn keep_to(&mut self, plan: &Plan) -> Then {
        if self.wanted.is_some() || self.track.is_none() || plan.again || plan.songs.first().map(|t| &t.id) != self.track.as_ref().map(|t| &t.id) { return Then::Nothing; }
        let Some(next) = plan.songs.get(1) else { return Then::Nothing };
        if self.slipped == next.id || self.next.as_ref().is_some_and(|(id, name)| *id == next.id || *name == next.title) { return Then::Nothing; }
        self.slipped.clone_from(&next.id);
        Then::Tell(json!({"command": "add_to_queue", "uri": next.id}))
    }
}
fn said(v: &Value) -> String { v.as_str().unwrap_or("").to_owned() }
/// Another release of the same song.
fn same(a: &Track, b: &Track) -> bool { a.title == b.title && a.artist.split(", ").next() == b.artist.split(", ").next() }
/// A song as the player describes it.
fn read(item: &Value) -> Track {
    let d = &item["decorations"];
    let covers = d["visual_identity"]["cover"].as_array().map(Vec::as_slice).unwrap_or_default();
    let cover = ["large", "default", "xlarge", "small"].iter().find_map(|size| covers.iter().find(|c| c["size"] == *size)).or(covers.first());
    let album = &d["parent"]["entity"]["decorations"]["identity"]["name"];
    let artists: Vec<_> = d["creators"].as_array().into_iter().flatten().filter_map(|c| c["entity"]["decorations"]["identity"]["name"].as_str()).collect();
    Track {
        id: said(&item["uri"]),
        title: said(&d["identity"]["name"]),
        artist: if artists.is_empty() { said(album) } else { artists.join(", ") },
        album: said(album),
        image: cover.map(|c| said(&c["url"])).unwrap_or_default(),
        seconds: (d["playback"]["duration_ms"].as_u64().unwrap_or(0) / 1000) as u32,
        ..Default::default()
    }
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);
static PLAN: Mutex<Plan> = Mutex::new(Plan { songs: Vec::new(), again: false, similar: false });
/// Spotify has the sound, rather than SkewPlay's own engine.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Counts what was asked for, so that an older answer can't undo something newer.
static ASKED: AtomicU64 = AtomicU64::new(0);

fn live<R>(f: impl FnOnce(&mut Live) -> R) -> R { f(LIVE.hold().get_or_insert_with(Default::default)) }
pub fn active() -> bool { ACTIVE.load(SeqCst) }
/// Where the song is now.
pub fn place() -> f64 { live(|l| l.wanted.as_ref().map_or_else(|| l.place(), |w| w.from)) }
/// "Lossless 24-bit", while that is known.
pub fn quality() -> Option<String> {
    let (tier, bits) = live(|l| l.quality.clone());
    let tier = match tier.as_str() { "lossless" => "Lossless", "very_high" => "Very high quality", "high" => "High quality", "normal" => "Normal quality", "low" => "Low quality", _ => return None };
    Some(if bits > 0 { format!("{tier} {bits}-bit") } else { tier.into() })
}

/// The songs to come, the current one first. `again` repeats it; `similar` lets Spotify go on
/// with songs like the last.
pub fn plan(songs: Vec<Track>, again: bool, similar: bool) {
    let before = std::mem::replace(&mut *PLAN.hold(), Plan { songs, again, similar }).again;
    if before != again { tell(json!({"command": "set_repeat_track", "enabled": again})); }
    let plan = PLAN.hold().clone();
    if let Then::Tell(command) = live(|l| l.keep_to(&plan)) { tell(command); }
}

/// Plays a song of the plan, and what follows it there.
pub fn play(track: Track, from: f64) {
    let asked = ASKED.fetch_add(1, SeqCst) + 1;
    let (songs, again) = {
        let mut plan = PLAN.hold();
        match plan.songs.iter().position(|t| t.id == track.id) { Some(i) => { plan.songs.drain(..i); } None => plan.songs = vec![track.clone()] }
        (plan.songs.iter().take(LIST).map(|t| t.id.clone()).collect::<Vec<_>>(), plan.again)
    };
    let was = ACTIVE.swap(true, SeqCst);
    crate::native::spotify_begins(&track);
    let next = live(|l| {
        // What the player goes on with anyway needs no request, and starts at once.
        let next = was && !l.away && !again && from == 0. && l.wanted.is_none() && l.uri != track.id && l.next.as_ref().is_some_and(|(id, _)| *id == track.id);
        l.wanted = Some(Wanted { track, before: l.uri.clone(), from, sent: next });
        if !next { l.list.clone_from(&songs); }
        l.playing = false;
        next
    });
    if next && status() == Status::Ready { tell(json!({"command": "skip_next"})); tell(json!({"command": "play"})); watch(asked); return; }
    wake();
    std::thread::spawn(move || {
        match start(&songs, from, again, asked) {
            Ok(()) => watch(asked),
            Err(e) if ASKED.load(SeqCst) == asked => { live(|l| l.wanted = None); crate::native::spotify_failed(&e); }
            Err(_) => {}
        }
    });
}
/// Says so if a song that was asked for doesn't come.
fn watch(asked: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(12));
        if ASKED.load(SeqCst) != asked || live(|l| l.wanted.take()).is_none() { return; }
        crate::native::spotify_failed("Spotify didn't start this song. Try again, or pick another.");
    });
}
fn start(songs: &[String], from: f64, again: bool, asked: u64) -> Result<()> {
    let current = || ASKED.load(SeqCst) == asked;
    let began = Instant::now();
    loop {
        if !current() { return Err(String::new()); }
        match status() {
            Status::Ready => break,
            Status::Failed(why) => return Err(why),
            Status::Pairing if began.elapsed() > Duration::from_secs(4) => return Err(format!("Open the Spotify app on this computer once, and pick “{}” from its devices. Then play the song again.", name())),
            Status::Off if !has_key() => return Err("Spotify needs its player set up first. Open Spotify in the menu.".into()),
            Status::Downloading(_) if began.elapsed() < Duration::from_secs(300) => {}
            _ if began.elapsed() > Duration::from_secs(75) => return Err("Spotify's player didn't start. Try again.".into()),
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    tell(json!({"command": "set_shuffle", "enabled": false}));
    static DEVICE: Mutex<String> = Mutex::new(String::new());
    let mut device = DEVICE.hold().clone();
    let mut last = None;
    // A player that has just signed in takes a moment to be known to the Web API.
    for attempt in 0..6 {
        if !current() { return Err(String::new()); }
        if device.is_empty() { device = web::device(name())?.unwrap_or_default(); }
        if device.is_empty() {
            tell(json!({"command": "activate"}));
            std::thread::sleep(Duration::from_millis(400 + 300 * attempt));
            continue;
        }
        match web::play(&device, songs, from) {
            Ok(()) => {
                DEVICE.hold().clone_from(&device);
                live(|l| if let Some(w) = &mut l.wanted { w.sent = true; });
                tell(json!({"command": "set_repeat_track", "enabled": again}));
                tell(json!({"command": "get_state"}));
                return Ok(());
            }
            // The player got a new id.
            Err(e) if e.status == 404 => { device.clear(); last = Some(e); std::thread::sleep(Duration::from_millis(400)); }
            Err(e) => return Err(e.into()),
        }
    }
    if let Some(e) = last { crate::trace::log("spotify", format_args!("the Web API doesn't see the player: {}", e.status)); }
    // The player itself can still start the song; the queue then follows one by one.
    live(|l| if let Some(w) = &mut l.wanted { w.sent = true; });
    tell(json!({"command": "play", "uri": songs[0]}));
    if from > 0. { tell(json!({"command": "seek", "position_ms": (from * 1000.) as u64})); }
    Ok(())
}
/// Starts a whole album or playlist whose songs Spotify doesn't list to apps.
pub fn play_whole(uri: &str) {
    let asked = ASKED.fetch_add(1, SeqCst) + 1;
    let uri = uri.trim_start_matches("browse:").to_owned();
    *PLAN.hold() = Plan { similar: true, ..Default::default() };
    ACTIVE.store(true, SeqCst);
    crate::native::spotify_begins(&Track::default());
    live(|l| { l.wanted = None; l.uri.clear(); l.list.clear(); });
    wake();
    std::thread::spawn(move || {
        let began = Instant::now();
        while status() != Status::Ready {
            if ASKED.load(SeqCst) != asked { return; }
            let why = match status() { Status::Failed(why) => Some(why), Status::Pairing if began.elapsed() > Duration::from_secs(4) => Some(format!("Pick “{}” in the Spotify app first.", name())), _ if began.elapsed() > Duration::from_secs(75) => Some("Spotify's player didn't start. Try again.".into()), _ => None };
            if let Some(why) = why { crate::native::spotify_failed(&why); return; }
            std::thread::sleep(Duration::from_millis(60));
        }
        tell(json!({"command": "play", "uri": uri}));
        std::thread::sleep(Duration::from_secs(12));
        if ASKED.load(SeqCst) == asked && live(|l| l.uri.is_empty()) { crate::native::spotify_failed("Spotify didn't start this. Try again in a moment."); }
    });
}

pub fn set_playing(on: bool) {
    if !on {
        // One still on its way must not start after all.
        if live(|l| { l.stop_here(); l.playing = false; l.wanted.is_some() }) { ASKED.fetch_add(1, SeqCst); live(|l| l.wanted = None); crate::native::spotify_shows(|d| { d.preparing = false; d.pending = None; }); }
        tell(json!({"command": "pause"}));
        show();
        return;
    }
    let gone = !active() || status() != Status::Ready || live(|l| l.away || l.track.is_none());
    let Some(track) = crate::native::current().filter(|t| is(&t.id)) else { return };
    let now = crate::native::snapshot();
    if now.finished { play(track, 0.); return; }
    if gone || live(|l| l.track.as_ref().map(|t| &t.id) != Some(&track.id)) { play(track, now.position); return; }
    live(|l| { l.at = Some(Instant::now()); l.playing = true; });
    tell(json!({"command": "play"}));
    show();
}
pub fn seek(to: f64) {
    let to = to.max(0.);
    live(|l| { if let Some(w) = &mut l.wanted { w.from = to; } (l.position, l.at) = (to, Some(Instant::now())); });
    tell(json!({"command": "seek", "position_ms": (to * 1000.) as u64}));
    show();
}
pub fn volume(v: f32) { tell(json!({"command": "set_volume", "volume": (v * 100.).round() as u32})); }
/// Other music takes over: Spotify falls silent, and its player rests.
pub fn leave() {
    ASKED.fetch_add(1, SeqCst);
    if !ACTIVE.swap(false, SeqCst) { return; }
    live(|l| { l.stop_here(); l.playing = false; l.wanted = None; });
    tell(json!({"command": "pause"}));
}

/// Hands what is known to the rest of SkewPlay.
fn show() {
    if !active() { return; }
    let edited = live(|l| (l.track.clone(), l.playing, l.buffering, l.duration, l.volume.take(), l.wanted.is_some()));
    let (track, playing, buffering, duration, volume, waiting) = edited;
    if let Some(v) = volume { crate::native::spotify_volume(v); }
    if waiting { return; }
    let Some(track) = track else { return };
    crate::native::spotify_shows(|d| {
        d.audio.loaded_track.clone_from(&track.id);
        if d.current.as_ref().map(|t| &t.id) != Some(&track.id) { d.current = Some(track); }
        (d.playing, d.waiting, d.preparing, d.pending) = (playing, buffering, false, None);
        d.duration = duration;
        if playing { d.finished = false; d.error.clear(); }
    });
}

enum Do { Tell(Value), Restart, Quit }
static ENGINE: Mutex<Option<mpsc::Sender<Do>>> = Mutex::new(None);
fn tell(command: Value) {
    let mut command = command;
    command["type"] = "command".into();
    if let Some(engine) = &*ENGINE.hold() { let _ = engine.send(Do::Tell(command)); }
}
/// Starts the player again with new settings, once they have been left alone for a moment.
pub fn restart_soon() {
    static ASKED: AtomicU32 = AtomicU32::new(0);
    let asked = ASKED.fetch_add(1, SeqCst) + 1;
    std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(700)); if ASKED.load(SeqCst) == asked { restart(); } });
}
pub fn restart() { if let Some(engine) = &*ENGINE.hold() { let _ = engine.send(Do::Restart); } }
/// Closes the player.
pub fn quit() { if let Some(engine) = &*ENGINE.hold() { let _ = engine.send(Do::Quit); } }
/// Has the player ready before it is asked for a song.
pub fn wake() {
    if !has_key() { return; }
    let mut engine = ENGINE.hold();
    if engine.is_some() { return; }
    let (tx, rx) = mpsc::channel();
    *engine = Some(tx);
    set_status(Status::Starting);
    std::thread::spawn(move || {
        let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&rx))).unwrap_or_else(|_| Status::Failed("Spotify's player had a problem. Try again.".into()));
        // The status first, so nobody waits for a player that is gone.
        let mut engine = ENGINE.hold();
        set_status(end);
        *engine = None;
        drop(engine);
        if active() { live(|l| { l.stop_here(); l.playing = false; l.away = true; }); show(); }
    });
}

/// Seconds before a song's end at which the player now running begins the next one.
static FADE: AtomicU32 = AtomicU32::new(0);
fn fade(audio: &crate::audio::Status) -> f32 {
    let fade = crate::audio::elsewhere(audio.crossfade, audio.mixing);
    FADE.store(fade.ceil() as u32, SeqCst);
    fade
}
/// Runs the player until it isn't needed, starting it again when it fails.
fn run(rx: &mpsc::Receiver<Do>) -> Status {
    let (mut failures, mut renew) = (0, false);
    loop {
        set_status(Status::Starting);
        let exe = match player::ready(renew, &|p| set_status(Status::Downloading(p))) { Ok(exe) => exe, Err(e) => return Status::Failed(e) };
        set_status(Status::Starting);
        let Some(key) = secret("soloist") else { return Status::Off };
        let now = crate::native::snapshot();
        let began = Instant::now();
        let end = Running::start(&exe, &Launch { name: name(), key: &key, volume: now.volume, quality: settings().quality, even: now.audio.shape.even, fade: fade(&now.audio), mixing: now.audio.mixing }).and_then(|player| attend(player, rx));
        match end {
            Ok(Close::Rest) => return Status::Off,
            Ok(Close::Again) => {
                failures = 0;
                resume();
            }
            Err(Exit::Expired) if !renew => renew = true,
            Err(Exit::Expired) => return Status::Failed("Spotify's player has run out, and there is no newer one yet. Try again later.".into()),
            Err(Exit::Failed) => {
                if began.elapsed() > Duration::from_secs(300) { failures = 0; }
                failures += 1;
                if failures > 3 { return Status::Failed("Spotify's player keeps closing. Check that its key is right and hasn't been replaced on Spotify's page.".into()); }
                std::thread::sleep(Duration::from_secs([2, 10, 30][failures - 1]));
                resume();
            }
        }
    }
}
/// The song that played goes on once the player is back.
fn resume() {
    let (track, from) = live(|l| { let on = l.playing && l.wanted.is_none(); l.stop_here(); l.uri.clear(); l.next = None; (l.track.clone().filter(|_| on), l.position) });
    if let Some(track) = track.filter(|_| active()) { std::thread::spawn(move || play(track, from)); }
}

enum Close { Rest, Again }
/// Passes words between SkewPlay and the running player.
fn attend(mut player: Running, rx: &mpsc::Receiver<Do>) -> std::result::Result<Close, Exit> {
    // What was meant for a player that is gone.
    let mut waiting: Vec<Value> = Vec::new();
    player.tell(json!({"type": "command", "command": "get_auth_state"}))?;
    let mut used = Instant::now();
    let mut asked = Instant::now();
    let mut paired = false;
    loop {
        // The newest place of a slider is enough.
        let mut commands: Vec<Value> = Vec::new();
        loop {
            match rx.try_recv() {
                Ok(Do::Tell(c)) => {
                    if commands.last().is_some_and(|l| l["command"] == c["command"] && matches!(c["command"].as_str(), Some("set_volume" | "seek"))) { commands.pop(); }
                    commands.push(c);
                }
                Ok(Do::Restart) => return Ok(Close::Again),
                Ok(Do::Quit) | Err(mpsc::TryRecvError::Disconnected) => return Ok(Close::Rest),
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if paired { for c in waiting.drain(..).chain(commands) { player.tell(c)?; } } else { waiting.extend(commands); let extra = waiting.len().saturating_sub(16); waiting.drain(..extra); }
        if active() { used = Instant::now(); } else if used.elapsed() > REST { return Ok(Close::Rest); }
        if asked.elapsed() > Duration::from_secs(30) {
            asked = Instant::now();
            player.tell(json!({"type": "command", "command": if paired { "get_state" } else { "get_auth_state" }}))?;
        }
        if active() && live(|l| l.wanted.is_none() && l.playing && l.next.is_some() && l.duration > 0. && l.place() > l.duration - 0.1) {
            // The queue got shorter than the player's list: stop before its next song is heard.
            let ends = { let plan = PLAN.hold(); plan.songs.len() == 1 && !plan.similar && !plan.again };
            if ends { player.tell(json!({"type": "command", "command": "pause"}))?; end(); }
        }
        let Some(event) = player.hear(Duration::from_millis(if active() { 20 } else { 120 }))? else { continue };
        if let Some(on) = event["logged_in"].as_bool() {
            if on && !paired { player.tell(json!({"type": "command", "command": "get_state"}))?; }
            paired = on;
            set_status(if on { Status::Ready } else { Status::Pairing });
        }
        if active() { heard(&event); }
    }
}
fn heard(event: &Value) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
    let plan = PLAN.hold().clone();
    match live(|l| l.hear(event, now, &plan)) {
        Then::Nothing => {}
        Then::Show => {
            // The plan moves on with the player, so its next event finds the right one.
            if let Some(id) = live(|l| l.track.as_ref().filter(|_| l.wanted.is_none()).map(|t| t.id.clone())) {
                let mut plan = PLAN.hold();
                if plan.songs.get(1).is_some_and(|t| t.id == id) && plan.songs[0].id != id { plan.songs.remove(0); }
            }
            show();
        }
        Then::Tell(command) => tell(command),
        Then::Begin(track) => play(track, 0.),
        Then::End => { tell(json!({"command": "pause"})); end(); }
    }
}
/// The last song of the queue has ended.
fn end() {
    live(|l| { l.playing = false; (l.position, l.at) = (l.duration, None); l.over = Some(Instant::now()); });
    crate::native::spotify_shows(|d| { d.playing = false; d.waiting = false; if !d.finished { d.finished = true; d.ended = d.ended.wrapping_add(1); } });
}

#[cfg(test)]
mod tests;
