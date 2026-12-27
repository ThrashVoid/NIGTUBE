//! Last.fm: tells it what is playing and, once enough of a song was heard, adds the song to the
//! person's listening history there. Songs heard offline wait in a file until Last.fm answers.
//!
//! Last.fm wants an API key and secret, which only a person with an account can make. They and
//! the session are kept in Windows Credential Manager and are never written to a log.
use crate::hold::Hold;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::{Path, PathBuf}, sync::{mpsc, Mutex, OnceLock}, time::Duration};

pub const NEW_KEY: &str = "https://www.last.fm/api/account/create";
const API: &str = "https://ws.audioscrobbler.com/2.0/";
/// The key and secret built into this copy, if any: set these when building.
const BUILT_IN: (&str, &str) = (
    match option_env!("SKEWPLAY_LASTFM_KEY") { Some(k) => k, None => "" },
    match option_env!("SKEWPLAY_LASTFM_SECRET") { Some(s) => s, None => "" },
);
/// Last.fm takes nothing older than two weeks.
const OLDEST: u64 = 14 * 86400;
const MOST_WAITING: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Heard {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub seconds: u64,
    /// When it began, in Unix seconds.
    pub at: u64,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Account { key: String, secret: String, session: String, name: String }

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default] Off,
    /// The browser is open for the person to allow SkewPlay.
    Waiting,
    Connected(String),
    Failed(String),
}
static STATE: Mutex<State> = Mutex::new(State::Off);
static ACCOUNT: Mutex<Option<Account>> = Mutex::new(None);
/// Goes up when a connection attempt is given up.
static ATTEMPT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn state() -> State { STATE.hold().clone() }
pub fn built_in() -> bool { !BUILT_IN.0.is_empty() && !BUILT_IN.1.is_empty() }
/// Keys and secrets are 32 hexadecimal digits.
pub fn plausible(key: &str) -> bool { key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()) }

/// What went wrong with a request.
#[derive(Debug, PartialEq)]
enum Trouble {
    /// No connection, or Last.fm is having a bad day: worth another try later.
    Later,
    /// The person took SkewPlay's permission away.
    Session,
    Refused(i64, String),
}
impl Trouble {
    fn words(self) -> String {
        match self {
            Self::Later => "Couldn't reach Last.fm. Try again in a while.".into(),
            Self::Session => "Last.fm no longer lets SkewPlay in. Connect it again.".into(),
            Self::Refused(10 | 13 | 26, _) => "Last.fm doesn't accept this API key and secret. Check both.".into(),
            Self::Refused(_, words) => format!("Last.fm says: {words}"),
        }
    }
}

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }
/// Last.fm's signature: names and values in order of name, then the secret, as MD5.
fn sign(fields: &[(String, String)], secret: &str) -> String {
    let mut sorted: Vec<_> = fields.iter().collect();
    sorted.sort();
    let mut text: String = sorted.into_iter().flat_map(|(k, v)| [k.as_str(), v.as_str()]).collect();
    text.push_str(secret);
    hex(&Md5::digest(text.as_bytes()))
}
fn call(api: &str, account: &Account, method: &str, fields: &[(String, String)]) -> Result<Value, Trouble> {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    let client = CLIENT.get_or_init(|| reqwest::blocking::Client::builder().user_agent("SkewPlay").timeout(Duration::from_secs(20)).build().unwrap_or_default());
    let mut all = fields.to_vec();
    all.push(("method".into(), method.into()));
    all.push(("api_key".into(), account.key.clone()));
    if method.starts_with("track.") { all.push(("sk".into(), account.session.clone())); }
    all.push(("api_sig".into(), sign(&all, &account.secret)));
    all.push(("format".into(), "json".into()));
    let answer: Value = client.post(api).form(&all).send().and_then(|r| r.json()).map_err(|_| Trouble::Later)?;
    match answer["error"].as_i64() {
        None => Ok(answer),
        // 8, 11, 16: something broke there; 29: too many requests.
        Some(8 | 11 | 16 | 29) => Err(Trouble::Later),
        Some(9) => Err(Trouble::Session),
        Some(code) => Err(Trouble::Refused(code, answer["message"].as_str().unwrap_or("no").to_owned())),
    }
}
fn describe(song: &Heard, end: &str) -> Vec<(String, String)> {
    let mut fields = vec![(format!("artist{end}"), song.artist.clone()), (format!("track{end}"), song.title.clone())];
    if !song.album.is_empty() { fields.push((format!("album{end}"), song.album.clone())); }
    if song.seconds > 0 { fields.push((format!("duration{end}"), song.seconds.to_string())); }
    fields
}

fn vault() -> Result<keyring::Entry, String> { keyring::Entry::new("NIGTUBE-Rust", "lastfm").map_err(|e| e.to_string()) }
fn keep(account: Option<Account>) {
    if let Ok(vault) = vault() {
        let _ = match &account { Some(a) => serde_json::to_string(a).ok().map(|a| vault.set_password(&a)), None => Some(vault.delete_credential()) };
    }
    *ACCOUNT.hold() = account;
}
fn waiting_file() -> PathBuf { crate::native::data_dir().join("lastfm-waiting.json") }

/// Reads the saved connection, off the UI thread, and sends what is still waiting.
pub fn start() {
    std::thread::spawn(|| {
        let Some(account) = vault().ok().and_then(|v| v.get_password().ok()).and_then(|a| serde_json::from_str::<Account>(&a).ok()).filter(|a| !a.session.is_empty()) else { return };
        *STATE.hold() = State::Connected(account.name.clone());
        *ACCOUNT.hold() = Some(account);
        tell(News::Waiting);
    });
}
/// Opens Last.fm in the browser and waits up to five minutes for the person to allow SkewPlay.
pub fn connect(key: &str, secret: &str, done: impl Fn() + Send + 'static) {
    let (key, secret) = if built_in() { BUILT_IN } else { (key.trim(), secret.trim()) };
    let mut account = Account { key: key.to_owned(), secret: secret.to_owned(), ..Default::default() };
    let attempt = ATTEMPT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    *STATE.hold() = State::Waiting;
    std::thread::spawn(move || {
        let result = ask(API, &mut account, attempt);
        let mut state = STATE.hold();
        // Given up, or tried anew, in the meantime.
        if ATTEMPT.load(std::sync::atomic::Ordering::SeqCst) != attempt { return; }
        *state = match result {
            Ok(()) => { let name = account.name.clone(); keep(Some(account)); State::Connected(name) }
            Err(e) => State::Failed(e),
        };
        drop(state);
        done();
    });
}
fn ask(api: &str, account: &mut Account, attempt: u64) -> Result<(), String> {
    let answer = call(api, account, "auth.getToken", &[]).map_err(Trouble::words)?;
    let token = answer["token"].as_str().ok_or("Last.fm sent an answer SkewPlay can't read.")?.to_owned();
    let page = url::Url::parse_with_params("https://www.last.fm/api/auth/", [("api_key", account.key.as_str()), ("token", &token)]).map_err(|e| e.to_string())?;
    webbrowser::open(page.as_str()).map_err(|_| "Couldn't open the browser.")?;
    for _ in 0..100 {
        std::thread::sleep(Duration::from_secs(3));
        if ATTEMPT.load(std::sync::atomic::Ordering::SeqCst) != attempt { return Err(String::new()); }
        if session(api, account, &token)? { return Ok(()); }
    }
    Err("SkewPlay wasn't allowed on Last.fm in time. Try again.".into())
}
/// Turns an allowed token into a session; false while the person hasn't allowed it yet.
fn session(api: &str, account: &mut Account, token: &str) -> Result<bool, String> {
    match call(api, account, "auth.getSession", &[("token".into(), token.to_owned())]) {
        Ok(answer) => {
            account.session = answer["session"]["key"].as_str().ok_or("Last.fm sent an answer SkewPlay can't read.")?.to_owned();
            account.name = answer["session"]["name"].as_str().unwrap_or("your account").to_owned();
            Ok(true)
        }
        Err(Trouble::Refused(14, _) | Trouble::Later) => Ok(false),
        Err(e) => Err(e.words()),
    }
}
/// Stops waiting for the person to allow SkewPlay.
pub fn cancel() {
    ATTEMPT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    *STATE.hold() = State::Off;
}
/// Forgets the account, and the songs still waiting for it.
pub fn disconnect() {
    cancel();
    keep(None);
    let _ = std::fs::remove_file(waiting_file());
}

pub enum News {
    Playing(Heard),
    Heard(Heard),
    /// Only send what is waiting.
    Waiting,
}
/// Passes news on, in order, without making anyone wait.
pub fn tell(news: News) {
    if ACCOUNT.hold().is_none() { return; }
    static TO: OnceLock<mpsc::Sender<News>> = OnceLock::new();
    let to = TO.get_or_init(|| {
        let (to, from) = mpsc::channel();
        std::thread::spawn(move || for news in from {
            let Some(account) = ACCOUNT.hold().clone() else { continue };
            if deliver(API, &account, news, &waiting_file(), now()) == Err(Trouble::Session) {
                *ACCOUNT.hold() = None;
                *STATE.hold() = State::Failed(Trouble::Session.words());
            }
        });
        to
    });
    let _ = to.send(news);
}
pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

fn deliver(api: &str, account: &Account, news: News, file: &Path, now: u64) -> Result<(), Trouble> {
    let mut waiting: Vec<Heard> = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let save = |waiting: &[Heard]| {
        if waiting.is_empty() { let _ = std::fs::remove_file(file); }
        else if let Ok(bytes) = serde_json::to_vec(waiting) { let _ = crate::store::write(file, &bytes); }
    };
    let mut playing = Ok(());
    match news {
        News::Playing(song) => playing = call(api, account, "track.updateNowPlaying", &describe(&song, "")).map(|_| ()),
        News::Heard(song) => { waiting.push(song); save(&waiting); }
        News::Waiting => {}
    }
    // Nothing gets through now, so what waits goes on waiting.
    if matches!(playing, Err(Trouble::Later | Trouble::Session)) { return playing; }
    waiting.retain(|s| s.at + OLDEST > now);
    if waiting.len() > MOST_WAITING { waiting.drain(..waiting.len() - MOST_WAITING); }
    // Fifty at a time, the most Last.fm takes.
    while !waiting.is_empty() {
        let some = waiting.len().min(50);
        let fields: Vec<_> = waiting[..some].iter().enumerate().flat_map(|(i, s)| {
            let mut fields = describe(s, &format!("[{i}]"));
            fields.push((format!("timestamp[{i}]"), s.at.to_string()));
            fields
        }).collect();
        match call(api, account, "track.scrobble", &fields) {
            Err(e @ (Trouble::Later | Trouble::Session)) => { save(&waiting); return Err(e); }
            // Refused for good, or taken.
            _ => { waiting.drain(..some); save(&waiting); }
        }
    }
    Ok(())
}

/// Follows a song and says when enough of it was heard: half, or four minutes, of songs longer
/// than half a minute. Jumping ahead doesn't count as hearing.
#[derive(Default)]
pub struct Listening {
    song: Option<(String, Heard)>,
    heard: f64,
    counted: bool,
    /// Where the song was, and when that was.
    last: Option<(f64, std::time::Instant)>,
}
impl Listening {
    /// `song` is the one playing now, with its id; `position` where it is, `None` while paused.
    pub fn follow(&mut self, song: Option<(&str, Heard)>, position: Option<f64>, at: std::time::Instant) -> Vec<News> {
        let mut news = Vec::new();
        let Some((id, about)) = song else { *self = Self::default(); return news };
        let Some(position) = position else { self.last = None; return news };
        // Repeated: back at the start after it counted.
        let again = self.counted && position < 5. && self.last.is_none_or(|(was, _)| was > position + 20.);
        if again || self.song.as_ref().is_none_or(|(i, _)| i != id) {
            *self = Self { song: Some((id.to_owned(), about.clone())), ..Self::default() };
            news.push(News::Playing(about.clone()));
        }
        if let Some((was, then)) = self.last {
            let passed = at.saturating_duration_since(then).as_secs_f64();
            // By the clock, and only as far as the song itself moved on.
            if position > was { self.heard += passed.min(position - was); }
        }
        self.last = Some((position, at));
        let Some((_, song)) = &mut self.song else { return news };
        // The length can come after the start.
        if about.seconds > 0 { song.seconds = about.seconds; }
        let length = song.seconds as f64;
        if !self.counted && length > 30. && self.heard >= (length / 2.).min(240.) {
            self.counted = true;
            news.push(News::Heard(song.clone()));
        }
        news
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn song(title: &str, at: u64) -> Heard { Heard { artist: "Band".into(), title: title.into(), album: "Record".into(), seconds: 200, at } }
    fn account() -> Account { Account { key: "k".into(), secret: "s".into(), session: "sess".into(), name: "me".into() } }

    #[test]
    fn signatures_follow_last_fms_rule() {
        let fields = [("method", "auth.getSession"), ("api_key", "xx"), ("token", "yy")].map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(sign(&fields, "secret"), hex(&Md5::digest(b"api_keyxxmethodauth.getSessiontokenyysecret")));
        assert_eq!(hex(&Md5::digest(b"")), "d41d8cd98f00b204e9800998ecf8427e");
    }

    /// Plays a song in steps of a second; returns what was told, as "playing" and "heard".
    fn play(l: &mut Listening, clock: &mut Instant, from: f64, to: f64) -> Vec<&'static str> {
        let mut told = Vec::new();
        let mut position = from;
        while position <= to {
            for n in l.follow(Some(("id", song("One", 5))), Some(position), *clock) { told.push(match n { News::Playing(_) => "playing", News::Heard(_) => "heard", News::Waiting => "" }); }
            position += 1.;
            *clock += Duration::from_secs(1);
        }
        told
    }
    #[test]
    fn half_a_song_counts_once_and_again_when_repeated() {
        let (mut l, mut clock) = (Listening::default(), Instant::now());
        assert_eq!(play(&mut l, &mut clock, 0., 95.), ["playing"]);
        assert_eq!(play(&mut l, &mut clock, 96., 199.), ["heard"]);
        assert_eq!(play(&mut l, &mut clock, 0., 120.), ["playing", "heard"]);
    }
    #[test]
    fn jumps_and_pauses_are_not_heard() {
        let (mut l, mut clock) = (Listening::default(), Instant::now());
        assert_eq!(play(&mut l, &mut clock, 0., 10.), ["playing"]);
        assert!(play(&mut l, &mut clock, 150., 199.).is_empty(), "a jump past the middle");
        l.follow(Some(("id", song("One", 5))), None, clock);
        clock += Duration::from_secs(900);
        assert!(play(&mut l, &mut clock, 190., 199.).is_empty(), "a long pause");
        // Back to the start before it counted: still the same listen.
        assert_eq!(play(&mut l, &mut clock, 0., 60.), ["heard"]);
    }
    #[test]
    fn short_songs_and_long_ones() {
        let heard_after = |seconds: u64| {
            let (mut l, start) = (Listening::default(), Instant::now());
            (0..900).find(|&t| l.follow(Some(("x", Heard { seconds, ..song("One", 5) })), Some(t as f64), start + Duration::from_secs(t)).iter().any(|n| matches!(n, News::Heard(_))))
        };
        assert_eq!((heard_after(25), heard_after(100), heard_after(3000)), (None, Some(50), Some(240)));
    }

    /// A stand-in for Last.fm: gives each request to `answer`, which says what to send back.
    fn pretend(answer: impl Fn(std::collections::HashMap<String, String>) -> Value + Send + 'static) -> String {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", server.server_addr().to_ip().unwrap());
        std::thread::spawn(move || for mut request in server.incoming_requests() {
            let mut body = String::new();
            request.as_reader().read_to_string(&mut body).unwrap();
            let fields: std::collections::HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
            // Signed over everything but the format and the signature.
            let signed: Vec<_> = fields.iter().filter(|(k, _)| !["format", "api_sig"].contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
            assert_eq!(fields["api_sig"], sign(&signed, "s"));
            let _ = request.respond(tiny_http::Response::from_string(answer(fields).to_string()));
        });
        address
    }
    #[test]
    fn songs_wait_until_last_fm_takes_them() {
        let file = std::env::temp_dir().join(format!("skewplay-lastfm-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let day = 86400;
        // Nobody answers there.
        for (title, at) in [("Old", day), ("One", 20 * day), ("Two", 20 * day + 300)] {
            assert_eq!(deliver("http://127.0.0.1:9/", &account(), News::Heard(song(title, at)), &file, at), Err(Trouble::Later));
        }
        let (to, sent) = mpsc::channel();
        let api = pretend(move |f| { to.send(f).unwrap(); serde_json::json!({"scrobbles": {}}) });
        assert_eq!(deliver(&api, &account(), News::Playing(song("Three", 0)), &file, 20 * day), Ok(()));
        let playing = sent.recv().unwrap();
        assert_eq!((playing["method"].as_str(), playing["track"].as_str(), playing["sk"].as_str(), playing["duration"].as_str()), ("track.updateNowPlaying", "Three", "sess", "200"));
        let heard = sent.recv().unwrap();
        assert_eq!((heard["method"].as_str(), heard["track[0]"].as_str(), heard["track[1]"].as_str()), ("track.scrobble", "One", "Two"));
        assert_eq!(heard["timestamp[1]"], (20 * day + 300).to_string());
        assert!(!heard.contains_key("track[2]"), "two weeks is too old");
        assert!(!file.exists());
    }
    #[test]
    fn a_withdrawn_permission_keeps_the_songs() {
        let file = std::env::temp_dir().join(format!("skewplay-lastfm-no-{}.json", std::process::id()));
        let api = pretend(|_| serde_json::json!({"error": 9, "message": "Invalid session key"}));
        assert_eq!(deliver(&api, &account(), News::Heard(song("One", 100)), &file, 200), Err(Trouble::Session));
        assert!(std::fs::read_to_string(&file).unwrap().contains("One"));
        std::fs::remove_file(&file).unwrap();
    }
    #[test]
    fn connecting_waits_for_permission() {
        let count = std::sync::atomic::AtomicU32::new(0);
        let api = pretend(move |f| match (f["method"].as_str(), count.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) {
            ("auth.getSession", 0) => serde_json::json!({"error": 14, "message": "This token has not been authorized"}),
            ("auth.getSession", 1) => serde_json::json!({"session": {"name": "someone", "key": "abc"}}),
            _ => serde_json::json!({"error": 10, "message": "Invalid API key"}),
        });
        let mut a = Account { session: String::new(), ..account() };
        assert_eq!(session(&api, &mut a, "t"), Ok(false));
        assert_eq!(session(&api, &mut a, "t"), Ok(true));
        assert_eq!((a.name.as_str(), a.session.as_str()), ("someone", "abc"));
        assert!(session(&api, &mut a, "t").unwrap_err().contains("API key"));
    }
}
