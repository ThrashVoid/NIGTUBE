//! The phone remote: a small web page on the home network that shows what plays and controls it.
//! Off until it is turned on in Settings. A phone is let in once, with the code Settings shows,
//! and keeps a key of its own from then on, which Settings can take back.
use crate::hold::Hold;
use crate::model::Track;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, Server};

/// The first of the ports that are tried. It stays the same, so that a bookmark keeps working.
const PORT: u16 = 47860;
/// How long a phone waits for news before it asks again.
const WAIT: Duration = Duration::from_secs(20);
/// How long the code lets phones in after Settings last showed it.
const CODE_LIVES: Duration = Duration::from_secs(120);
/// Wrong codes before nobody is let in for a while, and that while.
const TRIES: u32 = 5;
const LOCKED: Duration = Duration::from_secs(60);
const PHONES: usize = 20;
/// Requests answered at once; each waiting phone is one.
const AT_ONCE: usize = 40;
const COOKIE: &str = "skewplay";

/// What a phone asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Play(bool),
    Next,
    Previous,
    Seek(f64),
    /// To the line of the lyrics timed at this.
    Line(f64),
    Volume(f32),
    Shuffle(bool),
    Repeat(crate::queue::Repeat),
    Like(bool),
    /// The song of the queue with this id.
    Queued(String),
    /// A song that was searched for, with what else was found.
    Song(Track, Vec<Track>),
    Add(Track),
    /// Not asked for: a phone was let in.
    Paired(String),
}
/// A command for the window, and where its answer goes.
pub struct Ask(pub Command, pub mpsc::Sender<Result<(), String>>);

/// What plays, as the phone shows it.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Now {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub playing: bool,
    /// The sound isn't there yet, so the time stands still.
    pub waiting: bool,
    pub duration: f64,
    pub speed: f32,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: &'static str,
    /// `None` without an account that can like it.
    pub liked: Option<bool>,
    /// Seconds to add to the position to look a line of the lyrics up.
    pub shift: f64,
    pub accent: String,
    pub stage: String,
}

/// A phone that was let in. Of its key only the hash is kept.
#[derive(Clone, Serialize, Deserialize)]
struct Phone {
    name: String,
    key: String,
    #[serde(skip)]
    seen: Option<Instant>,
}
/// A phone as Settings lists it.
pub struct Listed { pub name: String, pub key: String, pub here: bool }

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved { on: bool, phones: Vec<Phone> }

struct Data {
    /// Changes whenever something does.
    version: u64,
    now: Now,
    position: f64,
    at: Instant,
    queue: (u64, Value),
    words: (u64, Value),
    /// Covers that are on this computer, by the name phones know them by. Only those of songs
    /// that were shown to a phone are ever given out.
    covers: HashMap<String, String>,
    found: Vec<Track>,
    clean: bool,
    spotify: bool,
    on: bool,
    phones: Vec<Phone>,
    code: String,
    code_until: Instant,
    wrong: u32,
    locked: Option<Instant>,
}
type Find = fn(&str, bool) -> Result<Vec<Track>, String>;
pub struct Shared {
    data: Mutex<Data>,
    news: Condvar,
    send: Box<dyn Fn(Ask) + Send + Sync>,
    find: Find,
    file: Option<PathBuf>,
    busy: AtomicUsize,
}
struct Running { stop: Arc<AtomicBool>, server: Arc<Server>, thread: std::thread::JoinHandle<()>, port: u16 }

static REMOTE: OnceLock<Arc<Shared>> = OnceLock::new();
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

/// Gets the remote ready, and opens it if it was left on.
pub fn start(send: impl Fn(Ask) + Send + Sync + 'static) {
    let file = crate::native::data_dir().join("remote.json");
    let shared = REMOTE.get_or_init(|| Arc::new(Shared::new(Some(file), Box::new(send), search)));
    if shared.data.hold().on { let _ = open(); }
}
fn search(words: &str, spotify: bool) -> Result<Vec<Track>, String> {
    use crate::model::Kind::Songs;
    Ok(if spotify { crate::spotify::web::search(words, Songs) } else { crate::music::search(words, Songs) }?.tracks)
}
pub fn on() -> bool { RUNNING.hold().is_some() }
pub fn set(on: bool) -> Result<(), String> {
    let Some(shared) = REMOTE.get() else { return Ok(()) };
    if on { open()?; } else { close(); }
    shared.data.hold().on = on;
    shared.save();
    Ok(())
}
fn open() -> Result<(), String> {
    let Some(shared) = REMOTE.get() else { return Ok(()) };
    let mut running = RUNNING.hold();
    if running.is_some() { return Ok(()); }
    let listener = (PORT..PORT + 10).find_map(|p| TcpListener::bind((Ipv4Addr::UNSPECIFIED, p)).ok()).ok_or("Couldn't open the phone remote: its network ports are all in use.")?;
    *running = Some(run(shared.clone(), listener)?);
    Ok(())
}
fn close() {
    let Some(running) = RUNNING.hold().take() else { return };
    running.end(REMOTE.get());
}
fn run(shared: Arc<Shared>, listener: TcpListener) -> Result<Running, String> {
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let server = Arc::new(Server::from_listener(listener, None).map_err(|e| e.to_string())?);
    let stop = Arc::new(AtomicBool::new(false));
    let (inside, stopped) = (server.clone(), stop.clone());
    let thread = std::thread::spawn(move || {
        while let Ok(request) = inside.recv() {
            if stopped.load(Ordering::SeqCst) { break; }
            if shared.busy.fetch_add(1, Ordering::SeqCst) >= AT_ONCE {
                shared.busy.fetch_sub(1, Ordering::SeqCst);
                let _ = request.respond(Response::empty(503));
                continue;
            }
            let (shared, stopped) = (shared.clone(), stopped.clone());
            std::thread::spawn(move || {
                struct Done(Arc<Shared>);
                impl Drop for Done { fn drop(&mut self) { self.0.busy.fetch_sub(1, Ordering::SeqCst); } }
                let done = Done(shared);
                done.0.answer(request, &stopped);
            });
        }
    });
    Ok(Running { stop, server, thread, port })
}
impl Running {
    fn end(self, shared: Option<&Arc<Shared>>) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(shared) = shared { shared.change(|_| ()); }
        self.server.unblock();
        let _ = self.thread.join();
        drop(self.server);
        // tiny_http lets go of the port at its next visitor, and on Windows fails to be that itself.
        let _ = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.port)), Duration::from_millis(300));
    }
}

/// What Settings shows: the addresses to open, the best first, and the code.
pub struct Door { pub addresses: Vec<String>, pub code: String }
/// The way in, for as long as Settings shows it.
pub fn door() -> Option<Door> {
    let port = RUNNING.hold().as_ref()?.port;
    let code = REMOTE.get()?.code();
    // Asking Windows for its networks is too slow for every frame.
    static KNOWN: Mutex<Option<(Instant, Vec<Ipv4Addr>)>> = Mutex::new(None);
    let mut known = KNOWN.hold();
    if known.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(5)) { *known = Some((Instant::now(), addresses())); }
    let addresses = known.as_ref().map(|(_, a)| a.iter().map(|ip| format!("http://{ip}:{port}")).collect()).unwrap_or_default();
    Some(Door { addresses, code })
}
pub fn phones() -> Vec<Listed> {
    REMOTE.get().map(|s| s.data.hold().phones.iter().map(|p| Listed { name: p.name.clone(), key: p.key.clone(), here: p.seen.is_some_and(|t| t.elapsed() < WAIT + Duration::from_secs(10)) }).collect()).unwrap_or_default()
}
pub fn forget(key: &str) { if let Some(shared) = REMOTE.get() { shared.forget(key); } }
/// Something to show phones: a change to what they know, if it is one.
pub fn tell(now: Now, position: f64, clean: bool, spotify: bool) { if let Some(s) = REMOTE.get() { s.tell(now, position, clean, spotify); } }
pub fn tell_queue(tracks: &[Track], current: bool) { if let Some(s) = REMOTE.get() { s.tell_queue(tracks, current); } }
pub fn tell_words(words: Value) { if let Some(s) = REMOTE.get() { s.change(|d| { d.version += 1; d.words = (d.version, words); }); } }

/// This computer's addresses on home networks, the likeliest first.
fn addresses() -> Vec<Ipv4Addr> {
    // Which one leads to the internet. Nothing is sent: this only asks for the way there.
    let way = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect("192.0.2.1:9")?; s.local_addr() }).ok().map(|a| a.ip());
    let all = if_addrs::get_if_addrs().unwrap_or_default();
    ranked(all.into_iter().filter(|i| i.is_oper_up()).map(|i| (i.name.clone(), i.ip())).collect(), way)
}
fn ranked(all: Vec<(String, IpAddr)>, way: Option<IpAddr>) -> Vec<Ipv4Addr> {
    let mut good: Vec<_> = all.into_iter().filter_map(|(name, ip)| {
        let IpAddr::V4(v4) = ip else { return None };
        if !v4.is_private() { return None; }
        let name = name.to_lowercase();
        // Made by virtual machines and VPNs: no phone is there.
        let made = ["vethernet", "virtual", "vmware", "vbox", "docker", "wsl", "hyper-v", "vpn", "tun", "tap", "wireguard", "nordlynx", "zerotier", "tailscale"].iter().any(|n| name.contains(n));
        let wifi = ["wi-fi", "wifi", "wlan", "wireless"].iter().any(|n| name.contains(n));
        Some(((made, way != Some(ip), !wifi), v4))
    }).collect();
    good.sort_by_key(|g| g.0);
    good.into_iter().map(|g| g.1).collect()
}

fn random_bytes() -> [u8; 32] {
    use rand::RngCore;
    let mut bytes = [0; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes
}
fn new_code() -> String {
    use rand::Rng;
    format!("{:06}", rand::rngs::OsRng.gen_range(0..1_000_000))
}
fn hash(text: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect()
}
/// Compares without telling by its time how much was right.
fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0 }
/// The phone's kind, from what its browser says of itself.
fn kind(agent: &str) -> &'static str {
    [("iPhone", "iPhone"), ("iPad", "iPad"), ("Android", "Android phone"), ("Windows", "Windows PC"), ("Macintosh", "Mac or iPad")].iter().find(|(has, _)| agent.contains(has)).map_or("Browser", |k| k.1)
}
/// Phones are at home: nothing from the internet is answered.
fn at_home(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.to_ipv4_mapped().is_some_and(|v4| at_home(v4.into())),
    }
}
fn header<'a>(request: &'a Request, name: &'static str) -> &'a str { request.headers().iter().find(|h| h.field.equiv(name)).map_or("", |h| h.value.as_str()) }
/// Whether a request was made to this computer's address, by this page. Another site can point
/// its own name at this computer, but not put a bare address there.
fn own(host: &str, origin: &str) -> bool {
    let bare = host.rsplit_once(':').map_or(host, |h| h.0);
    bare.parse::<Ipv4Addr>().is_ok() && (origin.is_empty() || origin.strip_prefix("http://") == Some(host))
}
fn cookie(all: &str) -> Option<&str> { all.split(';').find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('=')) }
fn set_cookie(key: &str) -> String { format!("{COOKIE}={key}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Strict") }

struct Reply { status: u16, kind: &'static str, body: Vec<u8>, cookie: Option<String>, keep: bool }
impl Reply {
    fn json(value: Value) -> Self { Self { status: 200, kind: "application/json", body: value.to_string().into_bytes(), cookie: None, keep: false } }
    fn error(status: u16, why: &str) -> Self { Self { status, ..Self::json(json!({"error": why})) } }
    fn file(kind: &'static str, body: &[u8]) -> Self { Self { kind, body: body.to_vec(), ..Self::json(Value::Null) } }
    fn kept(self) -> Self { Self { keep: true, ..self } }
}

impl Shared {
    fn new(file: Option<PathBuf>, send: Box<dyn Fn(Ask) + Send + Sync>, find: Find) -> Self {
        let saved: Saved = file.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let now = Instant::now();
        // A phone that knows the numbers of an earlier run must not take them for these.
        let version = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_millis() as u64);
        Self {
            data: Mutex::new(Data {
                version, now: Now::default(), position: 0., at: now, queue: (0, json!([])), words: (0, Value::Null), covers: HashMap::new(), found: Vec::new(),
                clean: false, spotify: false, on: saved.on, phones: saved.phones, code: String::new(), code_until: now, wrong: 0, locked: None,
            }),
            news: Condvar::new(), send, find, file, busy: AtomicUsize::new(0),
        }
    }
    fn change(&self, change: impl FnOnce(&mut Data)) { change(&mut self.data.hold()); self.news.notify_all(); }
    fn save(&self) {
        let Some(file) = &self.file else { return };
        let saved = { let d = self.data.hold(); Saved { on: d.on, phones: d.phones.clone() } };
        if let Ok(bytes) = serde_json::to_vec(&saved) { let _ = crate::store::write(file, &bytes); }
    }
    fn forget(&self, key: &str) {
        self.change(|d| d.phones.retain(|p| p.key != key));
        self.save();
    }
    fn code(&self) -> String {
        let mut d = self.data.hold();
        if d.code.is_empty() || Instant::now() > d.code_until { d.code = new_code(); }
        d.code_until = Instant::now() + CODE_LIVES;
        d.code.clone()
    }
    fn tell(&self, now: Now, position: f64, clean: bool, spotify: bool) {
        let mut d = self.data.hold();
        (d.clean, d.spotify) = (clean, spotify);
        // Where the song would be if it had simply gone on.
        if d.now == now && (position - d.place()).abs() < 0.5 { return; }
        d.version += 1;
        (d.now, d.position, d.at) = (now, position, Instant::now());
        drop(d);
        self.news.notify_all();
    }
    /// The songs that play from here on. With `current`, the first is the one that plays now.
    fn tell_queue(&self, tracks: &[Track], current: bool) {
        self.change(|d| {
            if d.covers.len() > 1000 { d.covers.clear(); }
            let songs: Vec<_> = tracks.iter().map(|t| d.song(t)).collect();
            d.version += 1;
            d.queue = (d.version, json!({"songs": songs, "current": current}));
        });
    }
    /// Lets a phone in that knows the code.
    fn pair(&self, code: &str, agent: &str) -> Result<String, Reply> {
        let name = kind(agent);
        let key = {
            let mut d = self.data.hold();
            let now = Instant::now();
            if d.locked.is_some_and(|until| now < until) { return Err(Reply::error(429, "Too many wrong codes. Wait a minute, then try the code SkewPlay shows now.")); }
            if d.code.is_empty() || now > d.code_until { return Err(Reply::error(403, "Open Settings, Phone remote in SkewPlay on your PC, and use the code it shows.")); }
            if !same(&d.code, code) {
                d.wrong += 1;
                if d.wrong >= TRIES { (d.wrong, d.locked, d.code) = (0, Some(now + LOCKED), new_code()); }
                return Err(Reply::error(403, "That isn't the code SkewPlay shows."));
            }
            use base64::Engine;
            let key = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes());
            // Each code lets one phone in.
            (d.wrong, d.code) = (0, new_code());
            if d.phones.len() >= PHONES { d.phones.remove(0); }
            d.phones.push(Phone { name: name.into(), key: hash(&key), seen: Some(now) });
            key
        };
        self.save();
        (self.send)(Ask(Command::Paired(name.into()), mpsc::channel().0));
        Ok(key)
    }
    /// Whether a phone with this key was let in.
    fn knows(&self, key: &str) -> bool {
        let key = hash(key);
        let mut d = self.data.hold();
        let Some(phone) = d.phones.iter_mut().find(|p| same(&p.key, &key)) else { return false };
        phone.seen = Some(Instant::now());
        true
    }
    fn answer(&self, mut request: Request, stop: &AtomicBool) {
        let reply = if request.remote_addr().is_none_or(|a| !at_home(a.ip())) || !own(header(&request, "Host"), header(&request, "Origin")) { Reply::error(403, "Open SkewPlay's remote at the address its Settings show.") } else { self.route(&mut request, stop) };
        let mut response = Response::from_data(reply.body).with_status_code(reply.status);
        let mut add = |name: &str, value: &str| if let Ok(h) = Header::from_bytes(name, value) { response.add_header(h); };
        add("Content-Type", reply.kind);
        add("Cache-Control", if reply.keep { "private, max-age=604800" } else { "no-store" });
        add("X-Content-Type-Options", "nosniff");
        add("Referrer-Policy", "no-referrer");
        add("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; connect-src 'self'; img-src 'self' https:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'");
        if let Some(cookie) = &reply.cookie { add("Set-Cookie", cookie); }
        let _ = request.respond(response);
    }
    fn route(&self, request: &mut Request, stop: &AtomicBool) -> Reply {
        let Ok(url) = url::Url::parse("http://remote").and_then(|base| base.join(request.url())) else { return Reply::error(400, "Not an address") };
        let path = url.path().to_owned();
        let asked = |name: &str| url.query_pairs().find(|q| q.0 == name).map(|q| q.1.into_owned()).unwrap_or_default();
        let get = *request.method() == Method::Get;
        let key = cookie(header(request, "Cookie")).unwrap_or_default().to_owned();
        // The page itself holds nothing of anyone's.
        match (get, path.as_str()) {
            (true, "/") => return Reply { cookie: (!key.is_empty() && self.knows(&key)).then(|| set_cookie(&key)), ..Reply::file("text/html; charset=utf-8", include_bytes!("remote/page.html")) },
            (true, "/app.js") => return Reply::file("text/javascript; charset=utf-8", include_bytes!("remote/app.js")),
            (true, "/style.css") => return Reply::file("text/css; charset=utf-8", include_bytes!("remote/style.css")),
            (true, "/regular.ttf") => return Reply::file("font/ttf", include_bytes!("../assets/fonts/Figtree-Regular.ttf")).kept(),
            (true, "/semibold.ttf") => return Reply::file("font/ttf", include_bytes!("../assets/fonts/Figtree-SemiBold.ttf")).kept(),
            (true, "/icon.png") => return Reply::file("image/png", include_bytes!("../assets/skewplay-logo.png")).kept(),
            _ => {}
        }
        let mut body = Vec::new();
        if *request.method() == Method::Post {
            let _ = std::io::Read::read_to_end(&mut std::io::Read::take(request.as_reader(), 4096), &mut body);
        } else if !get { return Reply::error(405, "Not something the remote does"); }
        let body: Value = serde_json::from_slice(&body).unwrap_or_default();
        if !get && path == "/pair" {
            return match self.pair(body["code"].as_str().unwrap_or_default(), header(request, "User-Agent")) {
                Ok(key) => Reply { cookie: Some(set_cookie(&key)), ..Reply::json(json!({})) },
                Err(reply) => reply,
            };
        }
        if !self.knows(&key) { return Reply::error(401, "This phone isn't paired yet."); }
        match (get, path.as_str()) {
            (true, "/state") => {
                let known = asked("v").parse().unwrap_or(0);
                let until = Instant::now() + WAIT;
                let mut d = self.data.hold();
                while d.version == known && !stop.load(Ordering::SeqCst) && d.phones.iter().any(|p| p.key == hash(&key)) {
                    let Some(left) = until.checked_duration_since(Instant::now()).filter(|l| !l.is_zero()) else { break };
                    d = self.news.wait_timeout(d, left).unwrap_or_else(|e| e.into_inner()).0;
                }
                if stop.load(Ordering::SeqCst) { return Reply::error(503, "The phone remote was turned off."); }
                if !d.phones.iter().any(|p| p.key == hash(&key)) { return Reply::error(401, "This phone was removed."); }
                Reply::json(json!({"v": d.version, "now": d.now, "position": d.place(), "queue": d.queue.0, "words": d.words.0}))
            }
            (true, "/queue") => Reply::json(self.data.hold().queue.1.clone()),
            (true, "/words") => Reply::json(self.data.hold().words.1.clone()),
            (true, "/search") => {
                let words = asked("q").trim().chars().take(200).collect::<String>();
                if words.is_empty() { return Reply::json(json!([])); }
                let (clean, spotify) = { let d = self.data.hold(); (d.clean, d.spotify) };
                match (self.find)(&words, spotify) {
                    Ok(mut songs) => {
                        songs.retain(|t| !t.is_collection() && !(clean && t.explicit));
                        songs.truncate(40);
                        let mut d = self.data.hold();
                        let shown: Vec<_> = songs.iter().map(|t| d.song(t)).collect();
                        // Kept to be played by their ids, also once a later search is on the way.
                        d.found.retain(|t| !songs.iter().any(|s| s.id == t.id));
                        d.found.splice(0..0, songs);
                        d.found.truncate(200);
                        Reply::json(json!(shown))
                    }
                    Err(e) => Reply::error(502, &e),
                }
            }
            (true, p) if p.starts_with("/cover/") => {
                let uri = self.data.hold().covers.get(&p[7..]).cloned();
                match uri.and_then(|u| crate::files::cover(&u)) {
                    Some(bytes) => Reply::file(if bytes.starts_with(b"\x89PNG") { "image/png" } else if bytes.starts_with(b"RIFF") { "image/webp" } else { "image/jpeg" }, &bytes).kept(),
                    None => Reply::error(404, "No such cover"),
                }
            }
            (false, "/do") => {
                let Some(command) = self.command(&body) else { return Reply::error(400, "Not something the remote does") };
                let (answer, answered) = mpsc::channel();
                (self.send)(Ask(command, answer));
                match answered.recv_timeout(Duration::from_secs(4)) {
                    Ok(Ok(())) => Reply::json(json!({})),
                    Ok(Err(why)) => Reply::error(409, &why),
                    Err(_) => Reply::error(504, "SkewPlay isn't answering."),
                }
            }
            _ => Reply::error(404, "Not here"),
        }
    }
    fn command(&self, body: &Value) -> Option<Command> {
        let value = &body["value"];
        let number = || value.as_f64().filter(|v| v.is_finite());
        // The songs found together, as far as the phone still shows them.
        let song = || {
            let ids: Vec<_> = body["among"].as_array().map(|a| a.iter().filter_map(Value::as_str).take(40).collect()).unwrap_or_default();
            let d = self.data.hold();
            let track = d.found.iter().find(|t| Some(t.id.as_str()) == value.as_str())?.clone();
            Some((track, ids.iter().filter_map(|id| d.found.iter().find(|t| t.id == **id)).cloned().collect::<Vec<_>>()))
        };
        Some(match body["what"].as_str()? {
            "play" => Command::Play(value.as_bool()?),
            "next" => Command::Next,
            "previous" => Command::Previous,
            "seek" => Command::Seek(number()?),
            "line" => Command::Line(number()?),
            "volume" => Command::Volume(number()?.clamp(0., 100.) as f32),
            "shuffle" => Command::Shuffle(value.as_bool()?),
            "repeat" => { use crate::queue::Repeat::*; Command::Repeat([Off, All, One].into_iter().find(|r| Some(repeat(*r)) == value.as_str())?) }
            "like" => Command::Like(value.as_bool()?),
            "queued" => Command::Queued(value.as_str()?.into()),
            "song" => { let (track, among) = song()?; Command::Song(track, among) }
            "add" => Command::Add(song()?.0),
            _ => return None,
        })
    }
}
pub fn repeat(r: crate::queue::Repeat) -> &'static str { use crate::queue::Repeat::*; match r { Off => "off", All => "all", One => "one" } }

impl Data {
    fn place(&self) -> f64 {
        let on = if self.now.playing && !self.now.waiting { self.at.elapsed().as_secs_f64() * self.now.speed as f64 } else { 0. };
        let now = self.position + on;
        if self.now.duration > 0. { now.min(self.now.duration) } else { now }
    }
    /// A song as a list on the phone shows it.
    fn song(&mut self, t: &Track) -> Value {
        json!({"id": t.id, "title": crate::lyrics::clean(t).0, "artist": crate::presentation::artist(t), "cover": self.cover(&t.image), "length": crate::presentation::duration(t)})
    }
    /// Where a phone gets a cover: where it is on the internet, or from here if it is in a file.
    fn cover(&mut self, image: &str) -> String {
        if !image.starts_with(crate::files::COVER) { return if image.starts_with("https://") { image.into() } else { String::new() }; }
        let name = hash(image)[..24].to_owned();
        self.covers.insert(name.clone(), image.into());
        format!("/cover/{name}")
    }
}
/// The address of a cover for phones, as `Now` wants it.
pub fn cover(image: &str) -> String { REMOTE.get().map(|s| s.data.hold().cover(image)).unwrap_or_default() }

#[cfg(test)]
mod tests;
