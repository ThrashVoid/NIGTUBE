//! Optional outside services: "Listening to NIGTUBE" on Discord, and Last.fm scrobbling.
//! Both stay off during a private session. They need app credentials baked in at build
//! time (see build.rs); without them the switches explain that they're unavailable.
use serde_json::{json, Value};

pub const DISCORD_APP_ID: &str = env!("NIGTUBE_DISCORD_APP_ID");
pub const LASTFM_KEY: &str = env!("NIGTUBE_LASTFM_KEY");
pub const LASTFM_SECRET: &str = env!("NIGTUBE_LASTFM_SECRET");

pub fn discord_available() -> bool { !DISCORD_APP_ID.is_empty() }
pub fn lastfm_available() -> bool { !LASTFM_KEY.is_empty() && !LASTFM_SECRET.is_empty() }

/// What Discord should show; `None` clears the status.
#[derive(Clone, Debug, PartialEq)]
pub struct Presence {
    pub title: String,
    pub artist: String,
    pub image: String,
    /// Unix seconds when the song (notionally) started and when it ends; 0 when paused.
    pub start: u64,
    pub end: u64,
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Discord RPC frame: little-endian opcode and length, then JSON.
pub fn frame(op: u32, body: &Value) -> Vec<u8> {
    let payload = body.to_string().into_bytes();
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);
    out
}

pub fn activity(p: Option<&Presence>, nonce: u64) -> Value {
    let activity = p.map(|p| {
        let mut a = json!({
            "type": 2,
            "details": clip(&p.title, 128),
            "state": clip(&format!("by {}", p.artist), 128),
            "assets": {"large_text": clip(&p.title, 128)},
        });
        if p.image.starts_with("https://") { a["assets"]["large_image"] = json!(p.image); }
        if p.start > 0 { a["timestamps"] = json!({"start": p.start * 1000, "end": p.end * 1000}); }
        a
    });
    json!({"cmd": "SET_ACTIVITY", "args": {"pid": std::process::id(), "activity": activity}, "nonce": nonce.to_string()})
}

/// Discord rejects fields shorter than 2 characters or longer than 128.
fn clip(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    while out.chars().count() < 2 { out.push(' '); }
    out
}

/// Last.fm request signature: sorted key+value pairs, then the secret, MD5 in hex.
pub fn lastfm_signature(params: &[(&str, String)], secret: &str) -> String {
    let mut sorted: Vec<_> = params.iter().filter(|(k, _)| *k != "format" && *k != "callback").collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let mut text = String::new();
    for (k, v) in sorted { text.push_str(k); text.push_str(v); }
    text.push_str(secret);
    md5_hex(text.as_bytes())
}

#[cfg(feature = "desktop")]
fn md5_hex(bytes: &[u8]) -> String {
    use md5::{Digest, Md5};
    Md5::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}
#[cfg(not(feature = "desktop"))]
fn md5_hex(_: &[u8]) -> String { String::new() }

/// When a play counts as a scrobble: songs over 30 s, after half their length or 4 minutes.
pub fn scrobble_after(duration: f64) -> Option<f64> {
    (duration > 30.).then(|| (duration / 2.).min(240.))
}

#[cfg(feature = "desktop")]
pub use desktop::*;

#[cfg(feature = "desktop")]
mod desktop {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::mpsc;
    use std::time::Duration;

    // Discord ---------------------------------------------------------------------------------

    #[cfg(windows)]
    fn connect_ipc() -> Option<std::fs::File> {
        (0..10).find_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok())
    }
    #[cfg(unix)]
    fn connect_ipc() -> Option<std::os::unix::net::UnixStream> {
        let dirs = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().filter_map(|k| std::env::var(k).ok()).chain(["/tmp".to_string()]);
        let dirs: Vec<String> = dirs.collect();
        dirs.iter().flat_map(|d| (0..10).map(move |i| format!("{d}/discord-ipc-{i}"))).find_map(|p| std::os::unix::net::UnixStream::connect(p).ok())
    }

    fn read_frame(pipe: &mut impl Read) -> std::io::Result<(u32, Value)> {
        let mut head = [0u8; 8];
        pipe.read_exact(&mut head)?;
        let op = u32::from_le_bytes(head[..4].try_into().unwrap());
        let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
        let mut body = vec![0; len.min(1 << 20)];
        pipe.read_exact(&mut body)?;
        Ok((op, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    /// Sends status changes to the Discord app. Reconnects when Discord starts later.
    pub struct Discord { tx: mpsc::Sender<Option<Presence>> }

    impl Discord {
        pub fn start() -> Option<Self> {
            if !discord_available() { return None; }
            let (tx, rx) = mpsc::channel::<Option<Presence>>();
            std::thread::spawn(move || {
                let mut pipe = None;
                let mut wanted: Option<Presence> = None;
                let mut sent: Option<Option<Presence>> = None;
                let mut nonce = 0u64;
                let mut retry = std::time::Instant::now();
                loop {
                    match rx.recv_timeout(Duration::from_secs(5)) {
                        Ok(p) => wanted = p,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(_) => {}
                    }
                    while let Ok(p) = rx.try_recv() { wanted = p; }
                    if pipe.is_none() && retry.elapsed() > Duration::from_secs(15) && wanted.is_some() {
                        retry = std::time::Instant::now();
                        pipe = connect_ipc().and_then(|mut p| {
                            p.write_all(&frame(0, &json!({"v": 1, "client_id": DISCORD_APP_ID}))).ok()?;
                            read_frame(&mut p).ok()?;
                            Some(p)
                        });
                        sent = None;
                    }
                    let Some(p) = pipe.as_mut() else { continue };
                    if sent.as_ref() == Some(&wanted) { continue; }
                    nonce += 1;
                    let ok = p.write_all(&frame(1, &activity(wanted.as_ref(), nonce))).is_ok() && read_frame(p).is_ok();
                    if ok { sent = Some(wanted.clone()); } else { pipe = None; }
                }
            });
            Some(Self { tx })
        }
        pub fn set(&self, presence: Option<Presence>) { let _ = self.tx.send(presence); }
    }

    // Last.fm ---------------------------------------------------------------------------------

    const API: &str = "https://ws.audioscrobbler.com/2.0/";

    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new("NIGTUBE-Rust", "lastfm").map_err(|e| e.to_string())
    }
    /// The connected Last.fm user name, if any.
    pub fn lastfm_user() -> Option<String> {
        let saved: Value = serde_json::from_str(&entry().ok()?.get_password().ok()?).ok()?;
        saved["name"].as_str().map(str::to_owned)
    }
    fn lastfm_session() -> Option<String> {
        let saved: Value = serde_json::from_str(&entry().ok()?.get_password().ok()?).ok()?;
        saved["key"].as_str().map(str::to_owned)
    }
    pub fn lastfm_disconnect() {
        if let Ok(e) = entry() { let _ = e.delete_credential(); }
    }

    fn call(method: &str, mut params: Vec<(&str, String)>, post: bool) -> Result<Value, String> {
        params.push(("method", method.to_owned()));
        params.push(("api_key", LASTFM_KEY.to_owned()));
        let sig = lastfm_signature(&params, LASTFM_SECRET);
        params.push(("api_sig", sig));
        params.push(("format", "json".to_owned()));
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(20)).user_agent(concat!("NIGTUBE/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
        let response = if post { client.post(API).form(&params).send() } else { client.get(API).query(&params).send() }.map_err(|_| "Couldn't reach Last.fm.".to_string())?;
        let value: Value = response.json().map_err(|_| "Last.fm sent an unreadable answer.".to_string())?;
        if let Some(code) = value["error"].as_i64() {
            return Err(format!("{} (Last.fm error {code})", value["message"].as_str().unwrap_or("Last.fm refused the request")));
        }
        Ok(value)
    }

    /// Opens Last.fm's approval page in the browser and waits (up to 3 minutes) for the
    /// person to allow NIGTUBE. Returns the user name.
    pub fn lastfm_connect() -> Result<String, String> {
        if !lastfm_available() { return Err("Last.fm isn't available in this build.".into()); }
        let token = call("auth.getToken", vec![], false)?["token"].as_str().ok_or("Last.fm didn't return a token.")?.to_owned();
        webbrowser::open(&format!("https://www.last.fm/api/auth/?api_key={LASTFM_KEY}&token={token}")).map_err(|e| e.to_string())?;
        let started = std::time::Instant::now();
        while started.elapsed() < Duration::from_secs(180) {
            std::thread::sleep(Duration::from_secs(3));
            match call("auth.getSession", vec![("token", token.clone())], false) {
                Ok(v) => {
                    let name = v["session"]["name"].as_str().unwrap_or("").to_owned();
                    let key = v["session"]["key"].as_str().ok_or("Last.fm didn't return a session.")?;
                    entry()?.set_password(&json!({"name": name, "key": key}).to_string()).map_err(|e| e.to_string())?;
                    return Ok(name);
                }
                // 14: not authorised yet; keep waiting.
                Err(e) if e.contains("error 14") => continue,
                Err(e) => return Err(e),
            }
        }
        Err("Timed out waiting for you to allow NIGTUBE on Last.fm.".into())
    }

    /// Sends now-playing and scrobble updates on a background thread.
    pub enum Scrobble {
        NowPlaying { artist: String, title: String, duration: f64 },
        Played { artist: String, title: String, started: u64, duration: f64 },
    }
    pub fn lastfm_send(event: Scrobble) {
        if !lastfm_available() { return; }
        std::thread::spawn(move || {
            let Some(sk) = lastfm_session() else { return };
            let result = match event {
                Scrobble::NowPlaying { artist, title, duration } => call("track.updateNowPlaying", vec![("artist", artist), ("track", title), ("duration", (duration as u64).to_string()), ("sk", sk)], true),
                Scrobble::Played { artist, title, started, duration } => call("track.scrobble", vec![("artist", artist), ("track", title), ("timestamp", started.to_string()), ("duration", (duration as u64).to_string()), ("sk", sk)], true),
            };
            if let Err(e) = result { eprintln!("Last.fm: {e}"); }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discord_frames_and_activity() {
        let f = frame(1, &json!({"a": 1}));
        assert_eq!(&f[..4], &1u32.to_le_bytes());
        assert_eq!(u32::from_le_bytes(f[4..8].try_into().unwrap()) as usize, f.len() - 8);
        let p = Presence { title: "A".into(), artist: "Band".into(), image: "https://i.ytimg.com/x.jpg".into(), start: 100, end: 300 };
        let a = activity(Some(&p), 7);
        assert_eq!(a["args"]["activity"]["type"], 2);
        assert_eq!(a["args"]["activity"]["details"], "A ", "padded to Discord's 2-character minimum");
        assert_eq!(a["args"]["activity"]["timestamps"]["end"], 300_000);
        assert!(activity(None, 8)["args"]["activity"].is_null(), "None clears the status");
    }
    #[test]
    #[cfg(feature = "desktop")]
    fn lastfm_signature_matches_the_documented_scheme() {
        // md5("api_keyxxmethodauth.getSessiontokenyysecret")
        let sig = lastfm_signature(&[("method", "auth.getSession".into()), ("api_key", "xx".into()), ("token", "yy".into()), ("format", "json".into())], "secret");
        assert_eq!(sig, md5_hex(b"api_keyxxmethodauth.getSessiontokenyysecret"));
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
    }
    #[test]
    fn scrobble_threshold() {
        assert_eq!(scrobble_after(20.), None);
        assert_eq!(scrobble_after(200.), Some(100.));
        assert_eq!(scrobble_after(900.), Some(240.));
    }
}
