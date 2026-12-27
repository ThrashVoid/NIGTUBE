//! "Listening to SkewPlay" on Discord. Talks to the Discord app on this computer over its local
//! pipe; nothing goes over the network from here. Discord shows an application's name, so it
//! needs an application ID, which only a person with a Discord account can make.
use crate::hold::Hold;
use serde_json::{json, Value};
use std::{io::{Read, Write}, sync::{mpsc, Mutex, OnceLock}, time::{Duration, Instant}};

/// The ID built into this copy, if any: set SKEWPLAY_DISCORD_APP_ID when building.
pub const BUILT_IN: &str = match option_env!("SKEWPLAY_DISCORD_APP_ID") { Some(id) => id, None => "" };
pub const NEW_APP: &str = "https://discord.com/developers/applications";
/// Discord takes five changes in twenty seconds.
const PACE: Duration = Duration::from_secs(4);
const RETRY: Duration = Duration::from_secs(15);

/// The song Discord should show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Presence {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub image: String,
    /// When the song started and will end, in Unix seconds, going by where it is now.
    pub start: i64,
    pub end: i64,
}
impl Presence {
    /// The same but for the odd second that rounding moves the times.
    fn like(&self, other: &Self) -> bool {
        (self.start - other.start).abs() <= 2 && (self.end - other.end).abs() <= 2 && Self { start: 0, end: 0, ..self.clone() } == Self { start: 0, end: 0, ..other.clone() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State { #[default] Off, Looking, Connected, Refused(String) }
static STATE: Mutex<State> = Mutex::new(State::Off);
pub fn state() -> State { STATE.hold().clone() }

/// IDs are long numbers.
pub fn plausible(id: &str) -> bool { (15..=22).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) }

/// Shows `song` under the application `id`, or nothing. Without an ID the connection is closed.
pub fn show(id: &str, song: Option<Presence>) {
    static LAST: Mutex<Option<(String, Option<Presence>)>> = Mutex::new(None);
    static TO: OnceLock<mpsc::Sender<(String, Option<Presence>)>> = OnceLock::new();
    let mut last = LAST.hold();
    let same = match &*last {
        None => id.is_empty(),
        Some((i, s)) => i == id && match (s, &song) { (None, None) => true, (Some(a), Some(b)) => a.like(b), _ => false },
    };
    if same { return; }
    let to = TO.get_or_init(|| {
        let (to, from) = mpsc::channel();
        std::thread::spawn(move || work(from, connect, |s| *STATE.hold() = s, PACE, RETRY));
        to
    });
    let _ = to.send((id.to_owned(), song.clone()));
    *last = Some((id.to_owned(), song));
}

trait Pipe: Read + Write {}
impl<T: Read + Write> Pipe for T {}

#[cfg(windows)]
fn connect() -> Option<Box<dyn Pipe>> {
    (0..10).find_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok()).map(|p| Box::new(p) as _)
}
#[cfg(unix)]
fn connect() -> Option<Box<dyn Pipe>> {
    let folder = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    (0..10).find_map(|i| std::os::unix::net::UnixStream::connect(format!("{folder}/discord-ipc-{i}")).ok()).map(|p| Box::new(p) as _)
}

fn send(pipe: &mut dyn Pipe, kind: u32, body: &Value) -> std::io::Result<()> {
    let body = body.to_string();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&kind.to_le_bytes());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(body.as_bytes());
    pipe.write_all(&frame)
}
/// The next answer. `Err` with words when Discord says no, without when the line is dead.
fn answer(pipe: &mut dyn Pipe) -> Result<Value, Option<String>> {
    loop {
        let mut head = [0; 8];
        pipe.read_exact(&mut head).map_err(|_| None)?;
        let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let (kind, size) = (number(0), number(4) as usize);
        if size > 1 << 20 { return Err(None); }
        let mut body = vec![0; size];
        pipe.read_exact(&mut body).map_err(|_| None)?;
        let body: Value = serde_json::from_slice(&body).unwrap_or_default();
        let said = |v: &Value| Some(v.as_str().unwrap_or("Discord refused the connection").to_owned());
        match kind {
            1 if body["evt"] == "ERROR" => return Err(said(&body["data"]["message"])),
            1 => return Ok(body),
            2 => return Err(said(&body["message"])),
            3 => send(pipe, 4, &body).map_err(|_| None)?,
            _ => {}
        }
    }
}

fn activity(song: Option<&Presence>, nonce: u64) -> Value {
    // Discord refuses words shorter than 2 characters or longer than 128.
    let fit = |s: &str| { let s: String = s.chars().take(128).collect(); format!("{s:\u{2800}<2}") };
    let activity = song.map(|s| {
        // 2 is "Listening to".
        let mut a = json!({"type": 2, "details": fit(&s.title), "assets": {}});
        if !s.artist.is_empty() { a["state"] = json!(fit(&s.artist)); }
        if !s.album.is_empty() { a["assets"]["large_text"] = json!(fit(&s.album)); }
        if s.image.starts_with("https://") && s.image.len() <= 256 { a["assets"]["large_image"] = json!(s.image); }
        if s.end > s.start { a["timestamps"] = json!({"start": s.start * 1000, "end": s.end * 1000}); }
        a
    });
    json!({"cmd": "SET_ACTIVITY", "args": {"pid": std::process::id(), "activity": activity}, "nonce": nonce.to_string()})
}

fn work(from: mpsc::Receiver<(String, Option<Presence>)>, connect: impl Fn() -> Option<Box<dyn Pipe>>, tell: impl Fn(State), pace: Duration, retry: Duration) {
    let (mut id, mut song) = (String::new(), None::<Presence>);
    let mut pipe: Option<Box<dyn Pipe>> = None;
    // What Discord shows, once it is known.
    let mut shown: Option<Option<Presence>> = None;
    let (mut nonce, mut next) = (0, Instant::now());
    // An ID Discord doesn't know isn't tried again.
    let mut refused = false;
    loop {
        let idle = id.is_empty() || refused || shown.as_ref() == Some(&song);
        let news = if idle { from.recv().map_err(|_| true) } else {
            from.recv_timeout(next.saturating_duration_since(Instant::now())).map_err(|e| e == mpsc::RecvTimeoutError::Disconnected)
        };
        match news {
            Err(true) => return,
            Err(false) => {}
            Ok((new, wanted)) => {
                if new != id {
                    // Closing the line takes the song off the profile.
                    (pipe, shown, refused, next) = (None, None, false, Instant::now());
                    tell(if new.is_empty() { State::Off } else { State::Looking });
                    id = new;
                }
                song = wanted;
                continue;
            }
        }
        let mut line = match pipe.take() {
            Some(line) => line,
            None => {
                let Some(mut line) = connect() else { tell(State::Looking); next = Instant::now() + retry; continue };
                let hello = send(&mut *line, 0, &json!({"v": 1, "client_id": id})).map_err(|_| None).and_then(|_| answer(&mut *line));
                match hello {
                    Ok(_) => tell(State::Connected),
                    Err(Some(why)) => { tell(State::Refused(why)); refused = true; continue; }
                    Err(None) => { tell(State::Looking); next = Instant::now() + retry; continue; }
                }
                line
            }
        };
        nonce += 1;
        match send(&mut *line, 1, &activity(song.as_ref(), nonce)).map_err(|_| None).and_then(|_| answer(&mut *line)) {
            // A song it won't show is left out; the next one may do.
            Ok(_) | Err(Some(_)) => { shown = Some(song.clone()); pipe = Some(line); next = Instant::now() + pace; }
            Err(None) => { shown = None; tell(State::Looking); next = Instant::now() + retry; }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(title: &str) -> Presence { Presence { title: title.into(), artist: "Band".into(), image: "https://i.ytimg.com/x.jpg".into(), start: 100, end: 300, ..Default::default() } }

    #[test]
    fn a_song_fits_what_discord_takes() {
        let a = &activity(Some(&Presence { album: "x".repeat(200), ..song("A") }), 7)["args"]["activity"];
        assert_eq!((a["type"].as_u64(), a["state"].as_str()), (Some(2), Some("Band")));
        assert_eq!(a["details"].as_str().unwrap().chars().count(), 2);
        assert_eq!(a["assets"]["large_text"].as_str().unwrap().len(), 128);
        assert_eq!(a["timestamps"]["end"], 300_000);
        assert!(activity(None, 8)["args"]["activity"].is_null());
        // A cover inside a file on this computer stays here.
        assert!(activity(Some(&Presence { image: "file-cover:/x".into(), ..song("Song") }), 7)["args"]["activity"]["assets"]["large_image"].is_null());
        assert!(song("A").like(&Presence { start: 101, end: 299, ..song("A") }));
        assert!(!song("A").like(&Presence { start: 140, end: 340, ..song("A") }), "after a jump");
    }
    #[test]
    fn ids_are_numbers() { assert!(plausible("1234567890123456789") && !plausible("12") && !plausible("12345678901234567x")); }

    /// Plays Discord on the other end of a line, noting what it hears.
    #[cfg(unix)]
    #[test]
    fn songs_reach_discord_and_go_again() {
        use std::os::unix::net::UnixStream;
        let (lines, waiting) = mpsc::channel::<UnixStream>();
        let (heard, hear) = mpsc::channel::<(u32, Value)>();
        std::thread::spawn(move || for mut line in waiting {
            let heard = heard.clone();
            std::thread::spawn(move || loop {
                let mut head = [0; 8];
                if line.read_exact(&mut head).is_err() { let _ = heard.send((99, Value::Null)); return; }
                let kind = u32::from_le_bytes(head[..4].try_into().unwrap());
                let mut body = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
                line.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                if body["client_id"] == "bad" { send(&mut line, 2, &json!({"code": 4000, "message": "Invalid Client ID"})).unwrap(); let _ = heard.send((kind, body)); return; }
                // A ping first, which must be answered and not taken for the answer.
                if kind == 1 { send(&mut line, 3, &json!({"ping": 1})).unwrap(); }
                if kind != 4 { send(&mut line, 1, &json!({"evt": "READY"})).unwrap(); }
                let _ = heard.send((kind, body));
            });
        });
        let (to, from) = mpsc::channel();
        let (told, states) = mpsc::channel();
        let short = Duration::from_millis(30);
        let first = std::sync::atomic::AtomicBool::new(true);
        std::thread::spawn(move || work(from, move || {
            // Discord isn't running at first.
            if first.swap(false, std::sync::atomic::Ordering::SeqCst) { return None; }
            let (a, b) = UnixStream::pair().ok()?;
            lines.send(b).ok()?;
            Some(Box::new(a) as _)
        }, move |s| { let _ = told.send(s); }, short, short));
        let next = || hear.recv_timeout(Duration::from_secs(5)).unwrap();
        to.send(("123".into(), Some(song("One")))).unwrap();
        assert_eq!(next().1["client_id"], "123");
        assert_eq!(next().1["args"]["activity"]["details"], "One");
        assert_eq!(next(), (4, json!({"ping": 1})));
        to.send(("123".into(), None)).unwrap();
        assert!(next().1["args"]["activity"].is_null());
        assert_eq!(next().0, 4);
        to.send((String::new(), None)).unwrap();
        assert_eq!(next().0, 99, "turned off, the line is closed");
        to.send(("bad".into(), Some(song("Two")))).unwrap();
        assert_eq!(next().1["client_id"], "bad");
        std::thread::sleep(short * 4);
        let states: Vec<State> = states.try_iter().collect();
        assert_eq!(states, [State::Looking, State::Looking, State::Connected, State::Off, State::Looking, State::Refused("Invalid Client ID".into())]);
        assert!(hear.try_recv().is_err(), "an ID Discord refused isn't tried again");
    }
}
