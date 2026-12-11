//! Fast stream lookup through the public InnerTube player endpoint.
//!
//! yt-dlp costs a process start, a Node start and several page/player
//! requests (seconds) for every lookup. This asks the player endpoint once,
//! with no cookies or account data, using a client profile whose audio URLs
//! need no JavaScript signature handling. Anything unexpected returns an error
//! and the caller falls back to yt-dlp. Repeated failures pause this route for
//! a while so a service change does not add latency to every song.
//! Set `NIGTUBE_DIRECT_STREAMS=0` to always use yt-dlp.
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        OnceLock,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Client profiles whose audio URLs need no JavaScript signature handling,
/// tried in order. ANDROID_VR refuses some videos (e.g. some made-for-kids
/// and label content) that IOS serves, and the reverse also happens.
struct Profile {
    name: &'static str,
    id: &'static str,
    version: &'static str,
    user_agent: &'static str,
    device: fn() -> Value,
}
const PROFILES: [Profile; 2] = [
    Profile {
        name: "ANDROID_VR",
        id: "28",
        version: "1.62.27",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.62.27 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        device: || json!({"deviceMake": "Oculus", "deviceModel": "Quest 3", "androidSdkVersion": 32, "osName": "Android", "osVersion": "12L"}),
    },
    Profile {
        name: "IOS",
        id: "5",
        version: "20.10.4",
        user_agent: "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        device: || json!({"deviceMake": "Apple", "deviceModel": "iPhone16,2", "osName": "iPhone", "osVersion": "18.3.2.22D82"}),
    },
];
/// Upper bound for the whole direct lookup, so a slow network falls through
/// to yt-dlp instead of stacking per-profile timeouts.
const LOOKUP_BUDGET: Duration = Duration::from_millis(3500);
const FAILURES_BEFORE_PAUSE: u32 = 2;
const PAUSE_SECS: u64 = 600;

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
}
impl LookupError {
    fn route(message: impl Into<String>) -> Self {
        Self { message: message.into(), route: true }
    }
    fn track(message: impl Into<String>) -> Self {
        Self { message: message.into(), route: false }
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
    /// The media request must use the same client identity as the lookup.
    pub user_agent: &'static str,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub fn enabled() -> bool {
    std::env::var("NIGTUBE_DIRECT_STREAMS").map_or(true, |v| v != "0")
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
        .timeout(Duration::from_secs(3))
        .pool_idle_timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(CLIENT.get_or_init(|| client))
}

pub fn resolve(id: &str) -> Result<Stream, LookupError> {
    let started = std::time::Instant::now();
    let mut last = LookupError::route("no lookup attempted");
    let mut any_track_error = false;
    for profile in &PROFILES {
        if started.elapsed() >= LOOKUP_BUDGET {
            break;
        }
        match resolve_with(profile, id) {
            Ok(stream) => return Ok(stream),
            Err(error) => {
                crate::trace::log("stream.direct", format_args!("{} refused {id}: {error}", profile.name));
                any_track_error |= !error.route;
                last = error;
            }
        }
    }
    // The route only counts as broken when no profile gave a track-specific answer.
    if any_track_error {
        last.route = false;
    }
    Err(last)
}

fn resolve_with(profile: &Profile, id: &str) -> Result<Stream, LookupError> {
    let mut client = json!({"clientName": profile.name, "clientVersion": profile.version, "userAgent": profile.user_agent, "hl": "en", "gl": "US"});
    if let (Some(target), Value::Object(device)) = (client.as_object_mut(), (profile.device)()) {
        target.extend(device);
    }
    let body = json!({
        "context": {"client": client},
        "videoId": id,
        "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
        "contentCheckOk": true,
        "racyCheckOk": true
    });
    let response = http()
        .map_err(LookupError::route)?
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header(reqwest::header::USER_AGENT, profile.user_agent)
        .header("X-YouTube-Client-Name", profile.id)
        .header("X-YouTube-Client-Version", profile.version)
        .header("Origin", "https://www.youtube.com")
        .json(&body)
        .send()
        .map_err(|_| LookupError::route("player request failed"))?;
    if !response.status().is_success() {
        return Err(LookupError::route(format!("player HTTP {}", response.status().as_u16())));
    }
    let value: Value = response.json().map_err(|_| LookupError::route("unreadable player response"))?;
    parse(&value, id).map(|stream| Stream { user_agent: profile.user_agent, ..stream })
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
        return Err(if per_track && !bot_check { LookupError::track(message) } else { LookupError::route(message) });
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
    Ok(Stream { url, duration, user_agent: PROFILES[0].user_agent })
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
            assert!(parse(&route, "abcdefghijk").unwrap_err().route, "{route}");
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
    #[ignore = "contacts YouTube; datacenter addresses are usually refused"]
    fn live_direct_lookup() {
        let started = std::time::Instant::now();
        let stream = resolve("JGwWNGJdvx8").expect("direct lookup");
        println!("direct lookup {:?}, duration {}", started.elapsed(), stream.duration);
    }
}

