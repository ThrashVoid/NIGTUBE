//! Fast stream lookup through YouTube's own player service.
//!
//! yt-dlp costs a process start and several page and player requests (seconds) for every
//! lookup. This asks the player service once, with no cookies or account data, as a client
//! whose audio addresses need neither JavaScript nor extra tokens; yt-dlp uses the same one.
//! Anything unexpected returns an error and the caller falls back to yt-dlp. Repeated failures
//! pause this route for a while so a service change does not add latency to every song.
//!
//! YouTube wants a visitor ID with each request, a name it gives to anyone who asks. Some are
//! bad from the start: the lookup works, but the audio server refuses (403) every address it
//! gives, for good. With a good one everything works, and the odd refusal ("confirm you're not
//! a bot") is gone on the next try. So one good ID is kept, also for the next start, and a bad
//! one is replaced as soon as the audio server refuses it.
//! Set `SKEWPLAY_DIRECT_STREAMS=0` to always use yt-dlp.
use crate::hold::Hold;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const CLIENT: &str = "VISIONOS";
const CLIENT_ID: &str = "101";
const CLIENT_VERSION: &str = "1.02";
pub const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
/// Upper bound for the whole direct lookup, so a slow network falls through to yt-dlp.
const LOOKUP_BUDGET: Duration = Duration::from_millis(4000);
/// Tries per lookup, and after how many of them another visitor ID is used.
const TRIES: usize = 5;
const TRIES_PER_VISITOR: usize = 3;
const FAILURES_BEFORE_PAUSE: u32 = 2;
const PAUSE_SECS: u64 = 300;

static FAILURES: AtomicU32 = AtomicU32::new(0);
static PAUSED_UNTIL: AtomicU64 = AtomicU64::new(0);

/// A failed direct lookup. `route` is true when the failure says the direct
/// route itself is broken (HTTP errors, bot check, unexpected response shape)
/// rather than something about this one track (age restriction, login
/// required for this video, unplayable, no AAC format). Only route failures
/// count towards pausing the direct route.
#[derive(Debug, Clone, PartialEq)]
pub struct LookupError {
    pub message: String,
    pub route: bool,
    /// Asked to "confirm you're not a bot": usually gone on the next try.
    pub bot: bool,
}
impl LookupError {
    fn route(message: impl Into<String>) -> Self {
        Self { message: message.into(), route: true, bot: false }
    }
    fn track(message: impl Into<String>) -> Self {
        Self { message: message.into(), route: false, bot: false }
    }
}
impl std::fmt::Display for LookupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub url: String,
    pub duration: f64,
    /// How much louder than YouTube's target the song is, in dB.
    pub loudness: Option<f32>,
    /// The visitor ID it was looked up with.
    pub visitor: String,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub fn enabled() -> bool {
    std::env::var("SKEWPLAY_DIRECT_STREAMS").map_or(true, |v| v != "0")
        && PAUSED_UNTIL.load(Ordering::Relaxed) <= now()
}
pub fn note_success() {
    FAILURES.store(0, Ordering::Relaxed);
}
/// Record a failed direct lookup; track-specific failures do not count.
pub fn note_lookup_failure(error: &LookupError) {
    if error.route {
        note_failure();
    }
}
/// Record a failure of the direct route itself (lookup or stream refused).
pub fn note_failure() {
    if FAILURES.fetch_add(1, Ordering::Relaxed) + 1 >= FAILURES_BEFORE_PAUSE {
        FAILURES.store(0, Ordering::Relaxed);
        PAUSED_UNTIL.store(now() + PAUSE_SECS, Ordering::Relaxed);
        crate::trace::log("stream.direct", "paused after repeated failures; using yt-dlp");
    }
}

fn http() -> Result<&'static reqwest::blocking::Client, String> {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        // googlevideo URLs are IP-bound; resolve and stream over IPv4 like yt-dlp (--force-ipv4).
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(4))
        .pool_idle_timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(CLIENT.get_or_init(|| client))
}

struct Visitor {
    id: Option<String>,
    /// The one kept from last time was looked at already.
    looked: bool,
    /// When getting one failed last. Those who waited for it then needn't all try as well.
    failed: Option<Instant>,
}
static VISITOR: Mutex<Visitor> = Mutex::new(Visitor { id: None, looked: false, failed: None });
fn visitor_file() -> PathBuf { crate::native::data_dir().join("visitor.txt") }
/// Looks like a visitor ID, rather than whatever else a file or an answer may hold.
fn plausible(id: &str) -> bool { (10..=2000).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"%-_=+/.".contains(&b)) }
/// The visitor ID to use. Whoever comes while a new one is fetched waits for that one.
fn visitor() -> Result<String, LookupError> {
    let mut held = VISITOR.hold();
    if let Some(id) = &held.id { return Ok(id.clone()); }
    if !std::mem::replace(&mut held.looked, true) {
        if let Some(id) = std::fs::read_to_string(visitor_file()).ok().filter(|id| plausible(id)) { held.id = Some(id.clone()); return Ok(id); }
    }
    if held.failed.is_some_and(|at| at.elapsed() < Duration::from_secs(2)) { return Err(LookupError::route("no visitor ID")); }
    let new = new_visitor();
    (held.id, held.failed) = match &new { Ok(id) => (Some(id.clone()), None), Err(_) => (None, Some(Instant::now())) };
    new
}
fn new_visitor() -> Result<String, LookupError> {
    let body = json!({"context": {"client": {"clientName": "WEB", "clientVersion": "2.20260708.00.00", "hl": "en", "gl": "US"}}});
    let value = send("visitor_id", "1", "2.20260708.00.00", None, &body)?;
    let id = value.pointer("/responseContext/visitorData").and_then(Value::as_str).filter(|id| plausible(id)).ok_or_else(|| LookupError::route("no visitor ID"))?.to_owned();
    crate::trace::log("stream.direct", "got a new visitor ID");
    let _ = crate::store::write(&visitor_file(), id.as_bytes());
    Ok(id)
}
/// The audio server refused an address this visitor ID got: it won't be used again.
pub fn refused(visitor: &str) {
    let mut held = VISITOR.hold();
    if held.id.as_deref() == Some(visitor) {
        crate::trace::log("stream.direct", "visitor ID refused; getting another");
        held.id = None;
        let _ = std::fs::remove_file(visitor_file());
    }
}

fn send(service: &str, client: &str, version: &str, visitor: Option<&str>, body: &Value) -> Result<Value, LookupError> {
    let mut request = http()
        .map_err(LookupError::route)?
        .post(format!("https://www.youtube.com/youtubei/v1/{service}?prettyPrint=false"))
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header("X-YouTube-Client-Name", client)
        .header("X-YouTube-Client-Version", version)
        .header("Origin", "https://www.youtube.com")
        .json(body);
    if let Some(visitor) = visitor { request = request.header("X-Goog-Visitor-Id", visitor); }
    let response = request.send().map_err(|_| LookupError::route(format!("{service} request failed")))?;
    if !response.status().is_success() {
        return Err(LookupError::route(format!("{service} HTTP {}", response.status().as_u16())));
    }
    response.json().map_err(|_| LookupError::route(format!("unreadable {service} response")))
}

pub fn resolve(id: &str) -> Result<Stream, LookupError> {
    persist(&mut visitor, &|visitor| ask(id, visitor), &refused, LOOKUP_BUDGET)
}
/// Tries again while YouTube asks to confirm it's not talking to a bot, in the end with another
/// visitor ID. Any other answer is final.
fn persist(visitor: &mut dyn FnMut() -> Result<String, LookupError>, ask: &dyn Fn(&str) -> Result<Stream, LookupError>, refuse: &dyn Fn(&str), budget: Duration) -> Result<Stream, LookupError> {
    let started = Instant::now();
    let mut tried = 0;
    loop {
        let name = visitor()?;
        let result = ask(&name);
        tried += 1;
        match result {
            Ok(stream) => return Ok(Stream { visitor: name, ..stream }),
            Err(error) if error.bot && tried < TRIES && started.elapsed() < budget => {
                crate::trace::log("stream.direct", format_args!("{error}; trying again"));
                if tried == TRIES_PER_VISITOR { refuse(&name); }
            }
            Err(error) => return Err(error),
        }
    }
}
fn ask(id: &str, visitor: &str) -> Result<Stream, LookupError> {
    let body = json!({
        "context": {"client": {
            "clientName": CLIENT, "clientVersion": CLIENT_VERSION, "userAgent": USER_AGENT, "hl": "en", "gl": "US",
            "deviceMake": "Apple", "deviceModel": "RealityDevice17,1", "osName": "visionOS", "osVersion": "26.5.23O471",
            "visitorData": visitor
        }},
        "videoId": id,
        "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
        "contentCheckOk": true,
        "racyCheckOk": true
    });
    parse(&send("player", CLIENT_ID, CLIENT_VERSION, Some(visitor), &body)?, id)
}

/// Pick the best progressive-download AAC (audio/mp4) format with a direct URL.
pub fn parse(value: &Value, id: &str) -> Result<Stream, LookupError> {
    let status = value.pointer("/playabilityStatus/status").and_then(Value::as_str).unwrap_or("");
    if status != "OK" {
        let reason = value.pointer("/playabilityStatus/reason").and_then(Value::as_str).unwrap_or("");
        let message = format!("playability {status}");
        // A bot check ("Sign in to confirm you're not a bot") refuses every
        // track; age/login/unplayable statuses are about this video only.
        let bot_check = reason.to_ascii_lowercase().contains("bot");
        let per_track = matches!(status, "LOGIN_REQUIRED" | "AGE_CHECK_REQUIRED" | "AGE_VERIFICATION_REQUIRED" | "CONTENT_CHECK_REQUIRED" | "UNPLAYABLE" | "ERROR" | "LIVE_STREAM_OFFLINE");
        return Err(if per_track && !bot_check { LookupError::track(message) } else { LookupError { bot: bot_check, ..LookupError::route(message) } });
    }
    if value.pointer("/videoDetails/videoId").and_then(Value::as_str).is_some_and(|v| v != id) {
        return Err(LookupError::route("player returned another video"));
    }
    let formats = value
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
        .ok_or_else(|| LookupError::route("no adaptive formats"))?;
    let best = formats
        .iter()
        .filter(|f| f["mimeType"].as_str().is_some_and(|m| m.starts_with("audio/mp4")))
        .filter(|f| f.get("signatureCipher").is_none() && f.get("cipher").is_none())
        .filter_map(|f| {
            let url = f["url"].as_str()?;
            let parsed = url::Url::parse(url).ok()?;
            (parsed.scheme() == "https" && parsed.host_str().is_some_and(|h| h.ends_with(".googlevideo.com")))
                .then(|| (f["bitrate"].as_u64().unwrap_or(0), url.to_owned(), f))
        })
        .max_by_key(|(bitrate, _, _)| *bitrate)
        .ok_or_else(|| LookupError::track("no direct AAC audio format"))?;
    let (_, url, format) = best;
    let duration = format["approxDurationMs"]
        .as_str()
        .and_then(|ms| ms.parse::<f64>().ok())
        .map(|ms| ms / 1000.)
        .or_else(|| value.pointer("/videoDetails/lengthSeconds").and_then(Value::as_str).and_then(|s| s.parse().ok()))
        .unwrap_or(0.);
    let loudness = format["loudnessDb"].as_f64().or_else(|| value.pointer("/playerConfig/audioConfig/loudnessDb")?.as_f64()).map(|db| db as f32);
    Ok(Stream { url, duration, loudness, visitor: String::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn response(formats: Value) -> Value {
        json!({"playabilityStatus":{"status":"OK"},"videoDetails":{"videoId":"abcdefghijk","lengthSeconds":"201"},"streamingData":{"adaptiveFormats":formats}})
    }
    #[test]
    fn picks_highest_bitrate_direct_aac() {
        let value = response(json!([
            {"itag":251,"mimeType":"audio/webm; codecs=\"opus\"","bitrate":160000,"url":"https://rr1---sn-a.googlevideo.com/videoplayback?itag=251"},
            {"itag":139,"mimeType":"audio/mp4; codecs=\"mp4a.40.5\"","bitrate":48000,"url":"https://rr1---sn-a.googlevideo.com/videoplayback?itag=139"},
            {"itag":140,"mimeType":"audio/mp4; codecs=\"mp4a.40.2\"","bitrate":130000,"approxDurationMs":"200967","url":"https://rr1---sn-a.googlevideo.com/videoplayback?itag=140"},
            {"itag":141,"mimeType":"audio/mp4; codecs=\"mp4a.40.2\"","bitrate":260000,"signatureCipher":"s=abc&url=https%3A%2F%2Fexample"}
        ]));
        let stream = parse(&value, "abcdefghijk").unwrap();
        assert!(stream.url.ends_with("itag=140"));
        assert!((stream.duration - 200.967).abs() < 0.001);
        assert_eq!(stream.loudness, None);
        let mut value = value;
        value["playerConfig"] = json!({"audioConfig": {"loudnessDb": 3.5}});
        assert_eq!(parse(&value, "abcdefghijk").unwrap().loudness, Some(3.5));
        value["streamingData"]["adaptiveFormats"][2]["loudnessDb"] = json!(4.25);
        assert_eq!(parse(&value, "abcdefghijk").unwrap().loudness, Some(4.25), "the format's own figure is the exact one");
    }
    #[test]
    fn rejects_unplayable_foreign_hosts_and_other_videos() {
        assert!(parse(&json!({"playabilityStatus":{"status":"LOGIN_REQUIRED"}}), "abcdefghijk").is_err());
        let foreign = response(json!([{"mimeType":"audio/mp4","bitrate":1,"url":"https://evil.example.com/a"}]));
        assert!(parse(&foreign, "abcdefghijk").is_err());
        let plain = response(json!([{"mimeType":"audio/mp4","bitrate":1,"url":"http://rr1.googlevideo.com/a"}]));
        assert!(parse(&plain, "abcdefghijk").is_err());
        let ok = response(json!([{"mimeType":"audio/mp4","bitrate":1,"url":"https://rr1.googlevideo.com/a"}]));
        assert!(parse(&ok, "zzzzzzzzzzz").is_err());
        assert_eq!(parse(&ok, "abcdefghijk").unwrap().duration, 201.);
    }
    #[test]
    fn track_specific_failures_do_not_count_against_the_route() {
        let status = |status: &str, reason: &str| json!({"playabilityStatus":{"status":status,"reason":reason}});
        for track in [
            status("LOGIN_REQUIRED", "Sign in to confirm your age"),
            status("LOGIN_REQUIRED", "This video is private"),
            status("UNPLAYABLE", "Video unavailable"),
            status("AGE_CHECK_REQUIRED", ""),
        ] {
            assert!(!parse(&track, "abcdefghijk").unwrap_err().route, "{track}");
        }
        let opus_only = response(json!([{"mimeType":"audio/webm; codecs=\"opus\"","bitrate":1,"url":"https://rr1.googlevideo.com/a"}]));
        assert!(!parse(&opus_only, "abcdefghijk").unwrap_err().route, "no AAC is per track");
        for route in [
            status("LOGIN_REQUIRED", "Sign in to confirm you\u{2019}re not a bot"),
            status("LOGIN_REQUIRED", "Sign in to confirm you're not a bot. This helps protect our community."),
            json!({}),
            json!({"playabilityStatus":{"status":"OK"},"videoDetails":{"videoId":"abcdefghijk"}}),
        ] {
            let error = parse(&route, "abcdefghijk").unwrap_err();
            assert!(error.route && error.bot == route.to_string().contains("not a bot"), "{route}");
        }
        let other = response(json!([{"mimeType":"audio/mp4","bitrate":1,"url":"https://rr1.googlevideo.com/a"}]));
        assert!(parse(&other, "zzzzzzzzzzz").unwrap_err().route);
    }
    #[test]
    fn only_route_failures_trip_the_breaker() {
        // The only test touching the global breaker state.
        FAILURES.store(0, Ordering::Relaxed);
        PAUSED_UNTIL.store(0, Ordering::Relaxed);
        for _ in 0..10 {
            note_lookup_failure(&LookupError::track("playability UNPLAYABLE"));
        }
        assert_eq!(PAUSED_UNTIL.load(Ordering::Relaxed), 0, "track failures paused the direct route");
        note_lookup_failure(&LookupError::route("player HTTP 403"));
        assert_eq!(PAUSED_UNTIL.load(Ordering::Relaxed), 0);
        note_lookup_failure(&LookupError::route("player HTTP 403"));
        assert!(PAUSED_UNTIL.load(Ordering::Relaxed) > now(), "route failures must pause it");
        PAUSED_UNTIL.store(0, Ordering::Relaxed);
        FAILURES.store(0, Ordering::Relaxed);
    }
    #[test]
    fn a_bot_check_is_tried_again_and_then_with_another_visitor() {
        use std::cell::RefCell;
        let stream = Stream { url: "u".into(), duration: 1., loudness: None, visitor: String::new() };
        let bot = || Err(LookupError { bot: true, ..LookupError::route("playability LOGIN_REQUIRED") });
        // Runs a lookup in which `answer` sees the visitor and how many came before.
        let run = |budget: u64, answer: &dyn Fn(&str, usize) -> Result<Stream, LookupError>| {
            let (names, asked, refused) = (RefCell::new(vec!["third", "second", "first"]), RefCell::new(Vec::new()), RefCell::new(Vec::new()));
            let result = persist(&mut || Ok(names.borrow().last().unwrap().to_string()), &|v| { let n = asked.borrow().len(); asked.borrow_mut().push(v.to_owned()); answer(v, n) },
                &|v| { refused.borrow_mut().push(v.to_owned()); names.borrow_mut().pop(); }, Duration::from_secs(budget));
            (result.map(|s| s.visitor).map_err(|e| e.bot), asked.into_inner(), refused.into_inner())
        };
        assert_eq!(run(9, &|_, _| Ok(stream.clone())), (Ok("first".into()), vec!["first".into()], vec![]));
        assert_eq!(run(9, &|_, n| if n < 2 { bot() } else { Ok(stream.clone()) }), (Ok("first".into()), vec!["first".into(); 3], vec![]), "the same visitor, right away");
        let (result, asked, refused) = run(9, &|v, _| if v == "first" { bot() } else { Ok(stream.clone()) });
        assert_eq!((result, asked.len(), refused), (Ok("second".into()), 4, vec!["first".to_string()]));
        assert_eq!(run(9, &|_, _| bot()).1.len(), TRIES, "not forever");
        assert_eq!(run(0, &|_, _| bot()).1.len(), 1, "nor for longer than there is time");
        // Anything else is an answer.
        for error in [LookupError::track("playability UNPLAYABLE"), LookupError::route("player HTTP 500")] {
            let (result, asked, refused) = run(9, &|_, _| Err(error.clone()));
            assert_eq!((result, asked.len(), refused.len()), (Err(false), 1, 0));
        }
    }
    #[test]
    fn visitor_ids_are_told_from_other_text() {
        assert!(plausible("CgtEUXZfN1o3TjA2dyisvarKBjIKCgJJThIEGgAgPA%3D%3D"));
        for bad in ["", "short", "two words in here", "<html>not found</html>", "line\nbreak-line-break"] { assert!(!plausible(bad), "{bad}"); }
    }
    #[test]
    #[ignore = "contacts YouTube"]
    fn live_direct_lookup() {
        for id in ["JGwWNGJdvx8", "4NRXx6U8ABQ", "kJQP7kiw5Fk"] {
            let started = std::time::Instant::now();
            let stream = resolve(id).expect("direct lookup");
            assert!(stream.duration > 100. && plausible(&stream.visitor));
            println!("{id}: {:?}, {} s, {:?} dB", started.elapsed(), stream.duration, stream.loudness);
        }
    }
}

