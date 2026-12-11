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

const CLIENT_NAME: &str = "ANDROID_VR";
const CLIENT_ID: &str = "28";
const CLIENT_VERSION: &str = "1.62.27";
pub const USER_AGENT: &str = "com.google.android.apps.youtube.vr.oculus/1.62.27 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";
const FAILURES_BEFORE_PAUSE: u32 = 2;
const PAUSE_SECS: u64 = 600;

static FAILURES: AtomicU32 = AtomicU32::new(0);
static PAUSED_UNTIL: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub url: String,
    pub duration: f64,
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
        .user_agent(USER_AGENT)
        .https_only(true)
        // googlevideo URLs are IP-bound; resolve and stream over IPv4 like yt-dlp (--force-ipv4).
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(6))
        .pool_idle_timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(CLIENT.get_or_init(|| client))
}

pub fn resolve(id: &str) -> Result<Stream, String> {
    let body = json!({
        "context": {"client": {
            "clientName": CLIENT_NAME, "clientVersion": CLIENT_VERSION,
            "deviceMake": "Oculus", "deviceModel": "Quest 3", "androidSdkVersion": 32,
            "userAgent": USER_AGENT, "osName": "Android", "osVersion": "12L",
            "hl": "en", "gl": "US"
        }},
        "videoId": id,
        "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
        "contentCheckOk": true,
        "racyCheckOk": true
    });
    let response = http()?
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("X-YouTube-Client-Name", CLIENT_ID)
        .header("X-YouTube-Client-Version", CLIENT_VERSION)
        .header("Origin", "https://www.youtube.com")
        .json(&body)
        .send()
        .map_err(|_| "player request failed".to_string())?;
    if !response.status().is_success() {
        return Err(format!("player HTTP {}", response.status().as_u16()));
    }
    let value: Value = response.json().map_err(|_| "unreadable player response".to_string())?;
    parse(&value, id)
}

/// Pick the best progressive-download AAC (audio/mp4) format with a direct URL.
pub fn parse(value: &Value, id: &str) -> Result<Stream, String> {
    let status = value.pointer("/playabilityStatus/status").and_then(Value::as_str).unwrap_or("");
    if status != "OK" {
        return Err(format!("playability {status}"));
    }
    if value.pointer("/videoDetails/videoId").and_then(Value::as_str).is_some_and(|v| v != id) {
        return Err("player returned another video".into());
    }
    let formats = value.pointer("/streamingData/adaptiveFormats").and_then(Value::as_array).ok_or("no adaptive formats")?;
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
        .ok_or("no direct AAC audio format")?;
    let (_, url, format) = best;
    let duration = format["approxDurationMs"]
        .as_str()
        .and_then(|ms| ms.parse::<f64>().ok())
        .map(|ms| ms / 1000.)
        .or_else(|| value.pointer("/videoDetails/lengthSeconds").and_then(Value::as_str).and_then(|s| s.parse().ok()))
        .unwrap_or(0.);
    Ok(Stream { url, duration })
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
    #[ignore = "contacts YouTube; datacenter addresses are usually refused"]
    fn live_direct_lookup() {
        let started = std::time::Instant::now();
        let stream = resolve("JGwWNGJdvx8").expect("direct lookup");
        println!("direct lookup {:?}, duration {}", started.elapsed(), stream.duration);
    }
}
