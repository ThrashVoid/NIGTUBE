//! Lights that follow the album's colours: keyboards and other devices through Windows' Dynamic
//! Lighting or OpenRGB, WLED strips and Philips Hue lamps. Each kind has a thread of its own, so
//! a slow or missing one holds nothing up, and gets its own look back when this ends.
use crate::hold::Hold;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Brighter with every beat.
    pub pulse: bool,
    pub brightness: f32,
    pub windows: bool,
    pub openrgb: bool,
    /// Addresses of WLED strips.
    pub wled: Vec<String>,
    /// The Hue bridge's address and the room that follows; its key is kept by Windows.
    pub bridge: String,
    pub room: String,
}
impl Default for Settings {
    fn default() -> Self { Self { on: false, pulse: true, brightness: 1., windows: true, openrgb: true, wled: Vec::new(), bridge: String::new(), room: String::new() } }
}

type Color = [f32; 3];
/// The two colours lights go between, as strong as lights can show them.
type Pair = [Color; 2];
/// What the music looks like now.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scene { pair: Pair, pulse: bool, delay: f32 }

/// A screen's colour as a light shows it. Screens give a middle value far less than half the
/// light, lamps exactly half, so colours sent as they are come out pale.
fn lamp(c: Color) -> Color {
    let top = c.into_iter().fold(0.05, f32::max);
    c.map(|v| (v / top).clamp(0., 1.).powf(2.2))
}
fn mix(pair: &Pair, t: f32) -> Color { [0, 1, 2].map(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * t) }
fn bytes(c: Color) -> [u8; 3] { c.map(|v| (v.clamp(0., 1.) * 255.).round() as u8) }
/// One colour for each light of a row.
fn row(pair: &Pair, count: usize) -> impl Iterator<Item = [u8; 3]> + '_ { (0..count).map(move |i| bytes(mix(pair, if count > 1 { i as f32 / (count - 1) as f32 } else { 0. }))) }

/// How a kind of light is doing, for Settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status { #[default] Off, Waiting, Looking, Working(String), Failed(String) }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Windows, OpenRgb, Wled, Hue }

struct Orders { scene: Option<Scene>, settings: Settings, stop: bool }
struct Line { orders: Mutex<Orders>, news: Condvar, status: Mutex<Status> }

/// One kind of light, once it is reached.
trait Device: Sized {
    /// Fades by itself, and takes only the colours it should end at.
    const FADES: bool = false;
    /// `before`: the same lights, where the connection broke, with how they looked at first.
    fn open(settings: &Settings, before: Option<Self>) -> Result<Self, String>;
    /// `now` is this moment's look, `rest` what it comes to rest at, without beats and fades.
    fn show(&mut self, now: &Pair, rest: &Pair) -> Result<(), String>;
    /// About every second.
    fn keep(&mut self, now: &Pair) -> Result<(), String>;
    fn about(&self) -> String;
    /// Gives the lights back as they were.
    fn close(self);
}

const STEP: Duration = Duration::from_millis(33);
fn drive<D: Device>(line: &Line) {
    let say = |s: Status| *line.status.hold() = s;
    let (mut device, mut before): (Option<D>, Option<D>) = (None, None);
    let mut retry = Instant::now();
    let (mut at, mut last): (Option<Pair>, Option<(Pair, Pair)>) = (None, None);
    let (mut tick, mut kept) = (Instant::now(), Instant::now());
    loop {
        let (scene, settings, stop) = { let o = line.orders.hold(); (o.scene, o.settings.clone(), o.stop) };
        let Some(scene) = scene.filter(|_| !stop) else {
            if let Some(d) = device.take().or(before.take()) { d.close(); }
            say(if stop { Status::Off } else { Status::Waiting });
            if stop { return; }
            (at, last) = (None, None);
            let o = line.orders.hold();
            if o.scene.is_none() && !o.stop { drop(line.news.wait(o)); }
            tick = Instant::now();
            continue;
        };
        if device.is_none() && Instant::now() >= retry {
            if matches!(*line.status.hold(), Status::Off | Status::Waiting) { say(Status::Looking); }
            match D::open(&settings, before.take()) {
                Ok(d) => { say(Status::Working(d.about())); device = Some(d); last = None; }
                Err(e) => { crate::trace::log("lights", &e); say(Status::Failed(e)); retry = Instant::now() + Duration::from_secs(10); }
            }
        }
        let bright = settings.brightness.clamp(0.05, 1.);
        let want = scene.pair.map(|c| c.map(|v| v * bright));
        let passed = tick.elapsed().as_secs_f32().min(0.2);
        tick = Instant::now();
        let mut colors = at.filter(|_| !D::FADES).unwrap_or(want);
        let step = 1. - (-passed / 0.35).exp();
        for (c, w) in colors.iter_mut().flatten().zip(want.iter().flatten()) { *c += (w - *c) * step; if (w - *c).abs() < 0.002 { *c = *w; } }
        at = Some(colors);
        let pulsing = scene.pulse && settings.pulse && !D::FADES;
        let strength = if pulsing { 0.5 + 0.5 * crate::stress::beat(scene.delay).clamp(0., 1.) } else { 1. };
        let now = colors.map(|c| c.map(|v| v * strength));
        if let Some(d) = &mut device {
            let mut done = Ok(());
            if last.as_ref().is_none_or(|l| l.0.map(bytes) != now.map(bytes) || l.1 != want) { done = d.show(&now, &want); last = Some((now, want)); }
            if done.is_ok() && kept.elapsed() >= Duration::from_secs(1) { kept = Instant::now(); done = d.keep(&now); }
            if let Err(e) = done {
                crate::trace::log("lights", &e);
                say(Status::Looking);
                before = device.take();
                retry = Instant::now() + Duration::from_millis(300);
            }
        }
        let wait = if device.is_none() { retry.saturating_duration_since(Instant::now()).max(Duration::from_millis(50)) } else if pulsing || colors != want { STEP } else { Duration::from_secs(1) };
        let o = line.orders.hold();
        // Only waits when there is nothing new since it was read above.
        if !o.stop && o.scene == Some(scene) && o.settings == settings { drop(line.news.wait_timeout(o, wait)); }
    }
}

struct Running { kind: Kind, line: Arc<Line>, thread: Option<JoinHandle<()>> }
/// The lights, as the window sees them.
#[derive(Default)]
pub struct Lights {
    pub settings: Settings,
    /// Off for previews, which touch no lights and save nothing.
    real: bool,
    unsaved: bool,
    running: Vec<Running>,
    /// Ended ones that are still giving their lights back.
    ending: Vec<Running>,
    scene: Option<Scene>,
    paused: Option<Instant>,
    /// What is being typed in Settings.
    pub strip: String,
    pub address: String,
    pub pairing: Pairing,
}
fn file() -> std::path::PathBuf { crate::native::data_dir().join("lights.json") }
/// Lights keep the last song's colours for this long after the music stops.
const LINGER: Duration = Duration::from_secs(300);
impl Lights {
    pub fn load(real: bool) -> Self {
        let settings: Settings = if real { std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() } else { Settings::default() };
        let mut lights = Self { address: settings.bridge.clone(), settings, real, ..Self::default() };
        lights.arrange();
        lights
    }
    /// Starts and ends kinds of lights as Settings says.
    fn arrange(&mut self) {
        let s = self.settings.clone();
        let wanted = |k: Kind| self.real && s.on && match k { Kind::Windows => s.windows && cfg!(windows), Kind::OpenRgb => s.openrgb, Kind::Wled => !s.wled.is_empty(), Kind::Hue => !s.bridge.is_empty() && !s.room.is_empty() };
        for kind in [Kind::Windows, Kind::OpenRgb, Kind::Wled, Kind::Hue] {
            // These two open what Settings names, so another name means opening anew.
            let same = |o: &Settings| match kind { Kind::Wled => o.wled == s.wled, Kind::Hue => (&o.bridge, &o.room) == (&s.bridge, &s.room), _ => true };
            let at = self.running.iter().position(|r| r.kind == kind);
            if let Some(i) = at {
                let line = self.running[i].line.clone();
                let mut o = line.orders.hold();
                if wanted(kind) && same(&o.settings) { o.settings = s.clone(); line.news.notify_all(); continue; }
                o.stop = true;
                line.news.notify_all();
                let old = self.running.remove(i);
                self.ending.push(old);
            }
            if !wanted(kind) { continue; }
            // The one before has to give its lights back first, or its look would be taken for theirs.
            let old = self.ending.iter_mut().rev().find(|r| r.kind == kind).and_then(|r| r.thread.take());
            let line = Arc::new(Line { orders: Mutex::new(Orders { scene: self.scene, settings: s.clone(), stop: false }), news: Condvar::new(), status: Mutex::default() });
            let ours = line.clone();
            let thread = std::thread::Builder::new().name("lights".into()).spawn(move || {
                if let Some(old) = old { let _ = old.join(); }
                match kind {
                    #[cfg(windows)]
                    Kind::Windows => drive::<dynamic::Lamps>(&ours),
                    #[cfg(not(windows))]
                    Kind::Windows => {}
                    Kind::OpenRgb => drive::<OpenRgb>(&ours),
                    Kind::Wled => drive::<Wled>(&ours),
                    Kind::Hue => drive::<Hue>(&ours),
                }
            }).ok();
            self.running.push(Running { kind, line, thread });
        }
        self.ending.retain(|r| r.thread.as_ref().is_some_and(|t| !t.is_finished()));
    }
    /// Settings changed: uses them at once. They are saved by `save`, not at each step of a slider.
    pub fn changed(&mut self) { self.arrange(); self.unsaved = true; }
    pub fn save(&mut self) {
        if std::mem::take(&mut self.unsaved) && self.real { if let Ok(text) = serde_json::to_vec(&self.settings) { let _ = crate::store::write(&file(), &text); } }
    }
    pub fn status(&self, kind: Kind) -> Status { self.running.iter().find(|r| r.kind == kind).map(|r| r.line.status.hold().clone()).unwrap_or_default() }
    /// What plays now: the cover's colours, if any song is on, whether it sounds, and whether
    /// its beats can be heard here, `delay` seconds late.
    pub fn follow(&mut self, colors: Option<[Color; 2]>, playing: bool, beats: bool, delay: f32) {
        if self.running.is_empty() && self.scene.is_none() && !self.settings.on { return; }
        if playing { self.paused = None; } else if self.paused.is_none() && self.scene.is_some() { self.paused = Some(Instant::now()); }
        let scene = match colors {
            // Nothing lights up before the first song plays.
            Some(pair) if playing || self.scene.is_some() && self.paused.is_some_and(|t| t.elapsed() < LINGER) => Some(Scene { pair: pair.map(lamp), pulse: playing && beats, delay }),
            _ => None,
        };
        if scene == self.scene { return; }
        self.scene = scene;
        for r in &self.running { r.line.orders.hold().scene = scene; r.line.news.notify_all(); }
    }
    /// Whether the window has to look again after a while, though nothing plays.
    pub fn lingers(&self) -> Option<Duration> { self.paused.filter(|_| self.scene.is_some()).map(|t| LINGER.saturating_sub(t.elapsed())) }
    /// Presses on the bridge's button are waited for on a thread, since it takes a while.
    pub fn pair(&mut self, done: impl Fn() + Send + 'static) {
        let address = self.address.trim().to_owned();
        let state = self.pairing.0.clone();
        *state.hold() = Linking::Waiting;
        std::thread::spawn(move || {
            let result = Hue::pair(&address).and_then(|(address, key)| { let rooms = Hue::rooms(&address, &key)?; keep_key(&key)?; Ok((address, rooms)) });
            *state.hold() = match result { Ok((address, rooms)) => Linking::Rooms(address, rooms), Err(e) => Linking::Failed(e) };
            done();
        });
    }
    /// The rooms of a bridge that is connected already.
    pub fn rooms(&mut self, done: impl Fn() + Send + 'static) {
        let (address, state) = (self.settings.bridge.clone(), self.pairing.0.clone());
        *state.hold() = Linking::Waiting;
        std::thread::spawn(move || {
            let result = saved_key().ok_or_else(|| FORGOTTEN.to_owned()).and_then(|key| Hue::rooms(&address, &key));
            *state.hold() = match result { Ok(rooms) => Linking::Rooms(address, rooms), Err(e) => Linking::Failed(e) };
            done();
        });
    }
    /// Asks Philips' page which bridges are in this home.
    pub fn search(&mut self, done: impl Fn() + Send + 'static) {
        let state = self.pairing.0.clone();
        *state.hold() = Linking::Waiting;
        std::thread::spawn(move || {
            *state.hold() = match Hue::search() { Ok(address) => Linking::Found(address), Err(e) => Linking::Failed(e) };
            done();
        });
    }
    pub fn forget_bridge(&mut self) {
        if let Ok(entry) = vault() { let _ = entry.delete_credential(); }
        (self.settings.bridge, self.settings.room, self.address) = Default::default();
        *self.pairing.0.hold() = Linking::Idle;
        self.changed();
        self.save();
    }
}
impl Lights {
    /// Gives the lights back before SkewPlay ends, unless they take too long.
    pub fn end(&mut self) {
        self.save();
        for r in &self.running { r.line.orders.hold().stop = true; r.line.news.notify_all(); }
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until && self.running.iter().chain(&self.ending).any(|r| r.thread.as_ref().is_some_and(|t| !t.is_finished())) { std::thread::sleep(Duration::from_millis(10)); }
    }
}
/// How connecting to a Hue bridge goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Linking { #[default] Idle, Waiting, Found(String), Rooms(String, Vec<(String, String)>), Failed(String) }
#[derive(Clone, Default)]
pub struct Pairing(Arc<Mutex<Linking>>);
impl Pairing { pub fn state(&self) -> Linking { self.0.hold().clone() } pub fn reset(&self) { *self.0.hold() = Linking::Idle; } }

fn vault() -> Result<keyring::Entry, String> { keyring::Entry::new("NIGTUBE-Rust", "hue-bridge").map_err(|e| e.to_string()) }
fn saved_key() -> Option<String> { vault().ok()?.get_password().ok().filter(|k| !k.is_empty()) }
fn keep_key(key: &str) -> Result<(), String> { vault()?.set_password(key).map_err(|e| e.to_string()) }

/// Keyboards, mice, fans and more, through OpenRGB's server on this computer.
struct OpenRgb { link: TcpStream, version: u32, units: Vec<Unit> }
struct Unit { index: u32, name: String, leds: usize, way: Way, before: Saved, shown: Option<Pair> }
/// How a device takes colours.
#[derive(Clone, Debug, PartialEq)]
enum Way {
    /// At any moment, one for each light.
    Direct,
    /// One for each light, but perhaps kept in its memory, which wears out with every change.
    Stored,
    /// With its mode, which may be kept as well: the mode's number, its bytes and how many colours.
    Mode(u32, Vec<u8>, usize),
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Saved { mode: Option<(u32, Vec<u8>)>, colors: Vec<u8> }
/// Reads what OpenRGB says of a device.
struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> { let (a, b) = self.0.split_at_checked(n).ok_or("OpenRGB sent something SkewPlay can't read")?; self.0 = b; Ok(a) }
    fn short(&mut self) -> Result<usize, String> { self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize) }
    fn long(&mut self) -> Result<u32, String> { self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
    fn text(&mut self) -> Result<String, String> { let n = self.short()?; Ok(String::from_utf8_lossy(self.take(n)?).trim_end_matches('\0').to_owned()) }
}
/// The mode's name, its bytes, and how many colours are at their end.
type Mode = (String, Vec<u8>, usize);
fn unit(index: u32, data: &[u8], version: u32) -> Result<Option<Unit>, String> {
    let mut b = Bytes(data);
    b.take(8)?;
    let name = b.text()?;
    for _ in 0..if version >= 1 { 5 } else { 4 } { b.text()?; }
    let count = b.short()?;
    let active = b.long()?;
    let mut modes: Vec<Mode> = Vec::new();
    for _ in 0..count {
        let start = b.0;
        let name = b.text()?;
        b.take(if version >= 3 { 48 } else { 36 })?;
        let colors = b.short()?;
        b.take(colors * 4)?;
        modes.push((name, start[..start.len() - b.0.len()].to_vec(), colors));
    }
    for _ in 0..b.short()? { b.text()?; b.take(16)?; let matrix = b.short()?; b.take(matrix)?; }
    for _ in 0..b.short()? { b.text()?; b.take(4)?; }
    let leds = b.short()?;
    let colors = b.take(leds * 4)?.to_vec();
    let find = |want: &str| modes.iter().position(|m| m.0.eq_ignore_ascii_case(want));
    let way = if find("Direct").is_some() { Way::Direct } else if find("Custom").is_some() { Way::Stored } else if let Some(i) = find("Static").filter(|i| modes[*i].2 > 0) { Way::Mode(i as u32, modes[i].1.clone(), modes[i].2) } else { return Ok(None) };
    if leds == 0 && !matches!(way, Way::Mode(..)) { return Ok(None); }
    let before = Saved { mode: modes.get(active as usize).map(|m| (active, m.1.clone())), colors };
    Ok(Some(Unit { index, name, leds, way, before, shown: None }))
}
fn led(c: [u8; 3]) -> [u8; 4] { [c[0], c[1], c[2], 0] }
impl OpenRgb {
    const PORT: u16 = 6742;
    fn send(&mut self, device: u32, packet: u32, data: &[u8]) -> Result<(), String> {
        let mut all = Vec::with_capacity(16 + data.len());
        all.extend(b"ORGB");
        for n in [device, packet, data.len() as u32] { all.extend(n.to_le_bytes()); }
        all.extend(data);
        self.link.write_all(&all).map_err(|_| "OpenRGB was closed".to_string())
    }
    /// The next packet, with its number.
    fn next(&mut self) -> std::io::Result<(u32, Vec<u8>)> {
        let mut head = [0; 16];
        self.link.read_exact(&mut head)?;
        let n = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
        if &head[..4] != b"ORGB" || n(12) > 16 << 20 { return Err(std::io::ErrorKind::InvalidData.into()); }
        let mut data = vec![0; n(12) as usize];
        self.link.read_exact(&mut data)?;
        Ok((n(8), data))
    }
    fn ask(&mut self, device: u32, packet: u32, data: &[u8]) -> std::io::Result<Vec<u8>> {
        self.send(device, packet, data).map_err(std::io::Error::other)?;
        // It may also say that its list of devices changed, in between.
        for _ in 0..20 { let (id, data) = self.next()?; if id == packet { return Ok(data); } }
        Err(std::io::ErrorKind::InvalidData.into())
    }
    fn mode(&mut self, device: u32, mode: u32, data: &[u8]) -> Result<(), String> {
        let mut all = (data.len() as u32 + 8).to_le_bytes().to_vec();
        all.extend(mode.to_le_bytes());
        all.extend(data);
        self.send(device, 1101, &all)
    }
    fn colors(&mut self, device: u32, colors: &[u8]) -> Result<(), String> {
        let mut all = (colors.len() as u32 + 6).to_le_bytes().to_vec();
        all.extend(((colors.len() / 4) as u16).to_le_bytes());
        all.extend(colors);
        self.send(device, 1050, &all)
    }
    fn at(address: SocketAddr, before: Option<Self>) -> Result<Self, String> {
        let link = TcpStream::connect_timeout(&address, Duration::from_secs(2)).map_err(|_| "OpenRGB isn't running, or its SDK server is off".to_string())?;
        let _ = link.set_nodelay(true);
        let _ = link.set_write_timeout(Some(Duration::from_secs(2)));
        let _ = link.set_read_timeout(Some(Duration::from_secs(1)));
        let mut this = Self { link, version: 0, units: Vec::new() };
        // Old servers don't answer this at all. Nothing newer than 3 is needed here.
        this.version = match this.ask(0, 40, &3u32.to_le_bytes()) {
            Ok(v) if v.len() >= 4 => u32::from_le_bytes([v[0], v[1], v[2], v[3]]).min(3),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => 0,
            _ => return Err("What answers isn't OpenRGB".into()),
        };
        let _ = this.link.set_read_timeout(Some(Duration::from_secs(4)));
        this.send(0, 50, b"SkewPlay\0")?;
        let lost = |_| "OpenRGB doesn't answer".to_string();
        let count = Bytes(&this.ask(0, 0, &[]).map_err(lost)?).long()?;
        let old = before.map(|b| b.units).unwrap_or_default();
        for i in 0..count.min(256) {
            let version = this.version;
            let asked = version.to_le_bytes();
            let data = this.ask(i, 1, if version >= 1 { &asked[..] } else { &[] }).map_err(lost)?;
            let Ok(Some(mut unit)) = unit(i, &data, version) else { continue };
            // Its colours now may be SkewPlay's own.
            if let Some(o) = old.iter().find(|o| o.name == unit.name && o.leds == unit.leds) { unit.before = o.before.clone(); }
            this.units.push(unit);
        }
        if this.units.is_empty() { return Err("OpenRGB found no lights it can colour".into()); }
        for i in 0..this.units.len() {
            // Modes are told by their bytes, which came with the list.
            let (index, direct) = (this.units[i].index, !matches!(this.units[i].way, Way::Mode(..)));
            if direct { this.send(index, 1100, &[])?; }
        }
        Ok(this)
    }
}
impl Device for OpenRgb {
    fn open(_: &Settings, before: Option<Self>) -> Result<Self, String> { Self::at(([127, 0, 0, 1], Self::PORT).into(), before) }
    fn show(&mut self, now: &Pair, rest: &Pair) -> Result<(), String> {
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let (index, leds) = (u.index, u.leds);
            match u.way.clone() {
                Way::Direct => self.colors(index, &row(now, leds).flat_map(led).collect::<Vec<_>>())?,
                _ if u.shown.as_ref() == Some(rest) => continue,
                Way::Stored => self.colors(index, &row(rest, leds).flat_map(led).collect::<Vec<_>>())?,
                Way::Mode(mode, mut data, count) => {
                    let at = data.len() - count * 4;
                    data.truncate(at);
                    data.extend(row(rest, count).flat_map(led));
                    self.mode(index, mode, &data)?;
                }
            }
            self.units[i].shown = Some(*rest);
        }
        Ok(())
    }
    fn keep(&mut self, _: &Pair) -> Result<(), String> {
        // Only it speaks first: when it is closed, or its devices change.
        let _ = self.link.set_nonblocking(true);
        let heard = self.link.peek(&mut [0; 1]);
        let _ = self.link.set_nonblocking(false);
        match heard {
            Ok(0) => Err("OpenRGB was closed".into()),
            Ok(_) => match self.next() { Ok((100, _)) => Err("OpenRGB's devices changed".into()), Ok(_) => Ok(()), Err(e) => Err(e.to_string()) },
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
    fn about(&self) -> String { names(&self.units.iter().map(|u| u.name.as_str()).collect::<Vec<_>>()) }
    fn close(mut self) {
        for u in std::mem::take(&mut self.units) {
            if let Some((mode, data)) = &u.before.mode { if self.mode(u.index, *mode, data).is_err() { return; } }
            if !u.before.colors.is_empty() && self.colors(u.index, &u.before.colors).is_err() { return; }
        }
        // It drops what it hasn't read when a program hangs up at once.
        let _ = self.link.shutdown(std::net::Shutdown::Write);
        let _ = self.link.set_read_timeout(Some(Duration::from_millis(300)));
        let _ = self.link.read(&mut [0; 64]);
    }
}
/// "A, B and 2 more".
fn names(all: &[&str]) -> String {
    match all { [] => String::new(), [a] => a.to_string(), [a, b] => format!("{a} and {b}"), [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()) }
}

/// Strips and lamps run by WLED. They go back to their own look when nothing comes for a while.
struct Wled { socket: UdpSocket, strips: Vec<Strip> }
struct Strip { name: String, to: SocketAddr, leds: usize }
/// Seconds without news after which a strip goes back.
const ALONE: u8 = 3;
/// What was typed as an address, if it can be one: a name or number, and perhaps a port.
pub fn address(typed: &str) -> Option<String> {
    let typed = typed.trim().trim_start_matches("http://").trim_end_matches('/');
    let url = url::Url::parse(&format!("http://{typed}/")).ok()?;
    let fine = !typed.is_empty() && url.path() == "/" && url.username().is_empty() && url.password().is_none() && url.query().is_none() && url.fragment().is_none();
    fine.then(|| typed.to_lowercase())
}
/// For devices at home, which no proxy reaches.
fn home() -> reqwest::blocking::ClientBuilder { reqwest::blocking::Client::builder().no_proxy().connect_timeout(Duration::from_secs(3)).timeout(Duration::from_secs(6)).redirect(reqwest::redirect::Policy::none()) }
impl Strip {
    fn open(client: &reqwest::blocking::Client, typed: &str) -> Result<Self, String> {
        let lost = || format!("No WLED answers at {typed}");
        let answer = client.get(format!("http://{typed}/json/info")).send().map_err(|_| lost())?;
        let ip = answer.remote_addr().ok_or_else(lost)?.ip();
        let info: Value = answer.json().map_err(|_| lost())?;
        let leds = info["leds"]["count"].as_u64().filter(|n| *n > 0).ok_or_else(lost)? as usize;
        let port = info["udpport"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0).unwrap_or(21324);
        Ok(Self { name: info["name"].as_str().unwrap_or("WLED").into(), to: (ip, port).into(), leds: leds.min(8192) })
    }
}
/// The colours of a strip, in packets of 489 lights, as many as one holds.
fn strip(pair: &Pair, leds: usize) -> Vec<Vec<u8>> {
    let colors: Vec<[u8; 3]> = row(pair, leds).collect();
    colors.chunks(489).enumerate().map(|(i, part)| {
        let start = (i * 489) as u16;
        let mut packet = vec![4, ALONE, (start >> 8) as u8, start as u8];
        packet.extend(part.iter().flatten());
        packet
    }).collect()
}
impl Device for Wled {
    fn open(settings: &Settings, _: Option<Self>) -> Result<Self, String> {
        let client = home().build().map_err(|e| e.to_string())?;
        let found: Vec<Result<Strip, String>> = settings.wled.iter().map(|a| Strip::open(&client, a)).collect();
        let failed = found.iter().find_map(|f| f.as_ref().err().cloned());
        let strips: Vec<Strip> = found.into_iter().flatten().collect();
        if strips.is_empty() { return Err(failed.unwrap_or_default()); }
        let socket = UdpSocket::bind(if strips.iter().any(|s| s.to.is_ipv6()) { "[::]:0" } else { "0.0.0.0:0" }).map_err(|e| e.to_string())?;
        Ok(Self { socket, strips })
    }
    fn show(&mut self, now: &Pair, _: &Pair) -> Result<(), String> {
        // A strip that is off at the moment shouldn't hold up the others.
        for s in &self.strips { for packet in strip(now, s.leds) { let _ = self.socket.send_to(&packet, s.to); } }
        Ok(())
    }
    fn keep(&mut self, now: &Pair) -> Result<(), String> { self.show(now, now) }
    fn about(&self) -> String { names(&self.strips.iter().map(|s| s.name.as_str()).collect::<Vec<_>>()) }
    fn close(self) {}
}

/// The lamps of one room that are on. Their brightness is left alone.
struct Hue { client: reqwest::blocking::Client, base: String, lamps: Vec<(String, Value)>, room: String }
const FORGOTTEN: &str = "The Hue bridge doesn't know SkewPlay any more. Connect it again.";
impl Hue {
    /// Bridges show a certificate of their own that names no address, so it can't be checked.
    /// That is accepted only from an address inside the home.
    fn client(address: &str) -> Result<(reqwest::blocking::Client, String), String> {
        let wrong = "Type the bridge's address, such as 192.168.1.20";
        let at: SocketAddr = address.parse().or_else(|_| address.parse::<IpAddr>().map(|ip| (ip, 443).into())).map_err(|_| wrong.to_string())?;
        let inside = match at.ip() { IpAddr::V4(ip) => ip.is_private() || ip.is_link_local() || ip.is_loopback(), IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local() || ip.is_loopback() };
        if !inside { return Err(wrong.into()); }
        let client = home().danger_accept_invalid_certs(true).build().map_err(|e| e.to_string())?;
        // Plain only towards a stand-in in tests.
        Ok((client, format!("{}://{at}/api", if cfg!(test) { "http" } else { "https" })))
    }
    /// Its answer; errors come as a list with a number and words.
    fn read(answer: reqwest::Result<reqwest::blocking::Response>) -> Result<Value, (u64, String)> {
        let lost = |_| (0, "The Hue bridge doesn't answer at this address".to_string());
        let value: Value = answer.map_err(lost)?.json().map_err(lost)?;
        match value.as_array().and_then(|a| a.iter().find_map(|v| v.get("error"))) {
            Some(e) => { let n = e["type"].as_u64().unwrap_or(0); Err((n, if n == 1 { FORGOTTEN.into() } else { format!("The Hue bridge says: {}", e["description"].as_str().unwrap_or("something went wrong")) })) }
            None => Ok(value),
        }
    }
    fn search() -> Result<String, String> {
        let none = "No Hue bridge was found. Its address is in the Hue app, under the bridge's settings.";
        let client = reqwest::blocking::Client::builder().https_only(true).timeout(Duration::from_secs(10)).build().map_err(|e| e.to_string())?;
        let list: Value = client.get("https://discovery.meethue.com/").send().and_then(|r| r.error_for_status()).and_then(|r| r.json()).map_err(|_| none.to_string())?;
        list[0]["internalipaddress"].as_str().filter(|a| a.parse::<IpAddr>().is_ok()).map(str::to_owned).ok_or_else(|| none.into())
    }
    /// Waits until the button on the bridge is pressed, for half a minute.
    fn pair(address: &str) -> Result<(String, String), String> {
        let (client, base) = Self::client(address)?;
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            match Self::read(client.post(&base).json(&json!({"devicetype": "skewplay#computer"})).send()) {
                Ok(v) => return v[0]["success"]["username"].as_str().map(|k| (address.to_owned(), k.to_owned())).ok_or_else(|| "The Hue bridge gave no key".into()),
                Err((101, _)) if Instant::now() < until => std::thread::sleep(Duration::from_secs(1)),
                Err((101, _)) => return Err("The button on the bridge wasn't pressed in time".into()),
                Err((_, e)) => return Err(e),
            }
        }
    }
    /// The rooms and zones, by number and name.
    fn rooms(address: &str, key: &str) -> Result<Vec<(String, String)>, String> {
        let (client, base) = Self::client(address)?;
        let all = Self::read(client.get(format!("{base}/{key}/groups")).send()).map_err(|e| e.1)?;
        let mut rooms: Vec<(String, String)> = all.as_object().into_iter().flatten().filter(|(_, g)| matches!(g["type"].as_str(), Some("Room" | "Zone"))).map(|(id, g)| (id.clone(), g["name"].as_str().unwrap_or("Room").to_owned())).collect();
        rooms.sort_by(|a, b| a.1.cmp(&b.1));
        if rooms.is_empty() { Err("The Hue bridge has no rooms yet. Make one in the Hue app.".into()) } else { Ok(rooms) }
    }
    fn at(address: &str, key: &str, room: &str, before: Option<Self>) -> Result<Self, String> {
        let (client, base) = Self::client(address)?;
        let base = format!("{base}/{key}");
        let get = |what: String| Self::read(client.get(what).send()).map_err(|e| e.1);
        let group = get(format!("{base}/groups/{room}"))?;
        let all = get(format!("{base}/lights"))?;
        let old = before.map(|b| b.lamps).unwrap_or_default();
        let lamps: Vec<(String, Value)> = group["lights"].as_array().into_iter().flatten().filter_map(|id| {
            let id = id.as_str()?;
            let state = &all[id]["state"];
            if state["on"] != true || state["reachable"] == false || !state["xy"].is_array() { return None; }
            Some((id.to_owned(), old.iter().find(|o| o.0 == id).map_or_else(|| state.clone(), |o| o.1.clone())))
        }).collect();
        let room = group["name"].as_str().unwrap_or("The room").to_owned();
        if lamps.is_empty() { return Err(format!("No colour lamp is on in {room}")); }
        Ok(Self { client, base, lamps, room })
    }
    fn put(&self, lamp: &str, state: Value) -> Result<(), (u64, String)> { Self::read(self.client.put(format!("{}/lights/{lamp}/state", self.base)).json(&state).send()).map(|_| ()) }
}
/// A colour in the terms Hue lamps use, and never as dark as black.
fn xy(c: Color) -> [f64; 2] {
    let [r, g, b] = c.map(f64::from);
    let (x, y, z) = (0.4124 * r + 0.3576 * g + 0.1805 * b, 0.2126 * r + 0.7152 * g + 0.0722 * b, 0.0193 * r + 0.1192 * g + 0.9505 * b);
    let sum = x + y + z;
    if sum < 1e-4 { return [0.3127, 0.329]; }
    [x / sum, y / sum].map(|v| (v * 10000.).round() / 10000.)
}
impl Device for Hue {
    const FADES: bool = true;
    fn open(settings: &Settings, before: Option<Self>) -> Result<Self, String> { Self::at(&settings.bridge, &saved_key().ok_or(FORGOTTEN)?, &settings.room, before) }
    fn show(&mut self, _: &Pair, rest: &Pair) -> Result<(), String> {
        for (i, (id, _)) in self.lamps.iter().enumerate() {
            let t = if self.lamps.len() > 1 { i as f32 / (self.lamps.len() - 1) as f32 } else { 0. };
            match self.put(id, json!({"xy": xy(mix(rest, t)), "transitiontime": 10})) {
                // Switched off meanwhile (201), or one of several that can't be reached.
                Ok(()) | Err((2..=100 | 102.., _)) => {}
                Err((_, e)) => return Err(e),
            }
            // The bridge takes about ten a second.
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }
    fn keep(&mut self, _: &Pair) -> Result<(), String> { Ok(()) }
    fn about(&self) -> String { format!("{}, {} {}", self.room, self.lamps.len(), if self.lamps.len() == 1 { "lamp" } else { "lamps" }) }
    fn close(self) {
        for (id, was) in &self.lamps {
            let state = if was["colormode"] == "ct" { json!({"ct": was["ct"], "transitiontime": 10}) } else { json!({"xy": was["xy"], "transitiontime": 10}) };
            if matches!(self.put(id, state), Err((0, _))) { return; }
        }
    }
}

/// Devices that Windows itself lights. It lets a program do so while its window is in front.
#[cfg(windows)]
mod dynamic {
    use super::*;
    use windows::Devices::{Enumeration::DeviceInformation, Lights::LampArray};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    pub struct Lamps { boards: Vec<Board> }
    /// A device, with its lights from left to right.
    struct Board { lamps: LampArray, name: String, order: Vec<i32> }
    fn board(device: &DeviceInformation) -> windows::core::Result<Board> {
        let lamps = LampArray::FromIdAsync(&device.Id()?)?.get()?;
        let mut places = (0..lamps.LampCount()?).map(|i| Ok((lamps.GetLampInfo(i)?.Position()?.X, i))).collect::<windows::core::Result<Vec<_>>>()?;
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(Board { lamps, name: device.Name()?.to_string(), order: places.into_iter().map(|p| p.1).collect() })
    }
    impl Device for Lamps {
        fn open(_: &Settings, _: Option<Self>) -> Result<Self, String> {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            let found = LampArray::GetDeviceSelector().and_then(|s| DeviceInformation::FindAllAsyncAqsFilter(&s)).and_then(|f| f.get()).map_err(|_| "This version of Windows has no Dynamic Lighting".to_string())?;
            let boards: Vec<Board> = found.into_iter().filter_map(|d| board(&d).ok()).filter(|b| !b.order.is_empty()).collect();
            if boards.is_empty() { Err("Windows found no lights it controls".into()) } else { Ok(Self { boards }) }
        }
        fn show(&mut self, now: &Pair, _: &Pair) -> Result<(), String> {
            for b in &self.boards {
                let colors: Vec<windows::UI::Color> = row(now, b.order.len()).map(|[r, g, b]| windows::UI::Color { A: 255, R: r, G: g, B: b }).collect();
                b.lamps.SetColorsForIndices(&colors, &b.order).map_err(|_| "A light was unplugged".to_string())?;
            }
            Ok(())
        }
        // Windows takes the lights back while another window is in front.
        fn keep(&mut self, now: &Pair) -> Result<(), String> { self.show(now, now) }
        fn about(&self) -> String { names(&self.boards.iter().map(|b| b.name.as_str()).collect::<Vec<_>>()) }
        // Windows shows its own again once they are let go.
        fn close(self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc;
    const RED: Color = [1., 0., 0.];
    const BLUE: Color = [0., 0., 1.];

    #[test]
    fn colours_are_made_for_lamps() {
        assert_eq!(bytes(lamp([0.44, 0.22, 0.])), [255, 55, 0]);
        assert_eq!(bytes(lamp([0., 0., 0.])), [0, 0, 0]);
        assert_eq!(row(&[RED, BLUE], 3).collect::<Vec<_>>(), [[255, 0, 0], [128, 0, 128], [0, 0, 255]]);
        assert_eq!(row(&[RED, BLUE], 1).collect::<Vec<_>>(), [[255, 0, 0]]);
        assert_eq!(xy(RED), [0.6401, 0.33]);
        assert_eq!(xy([0.; 3]), [0.3127, 0.329]);
    }
    #[test]
    fn addresses_are_checked() {
        assert_eq!(address(" http://WLED-desk.local/ "), Some("wled-desk.local".into()));
        assert_eq!(address("192.168.1.30:8080"), Some("192.168.1.30:8080".into()));
        for wrong in ["", "a b", "host/path", "me@host", "host?x", "http://"] { assert_eq!(address(wrong), None, "{wrong}"); }
        for outside in ["8.8.8.8", "example.com", "https://192.168.1.2"] { assert!(Hue::client(outside).is_err(), "{outside}"); }
    }

    /// A device as OpenRGB describes it at version 3.
    fn described(name: &str, modes: &[(&str, usize)], leds: usize) -> Vec<u8> {
        fn text(b: &mut Vec<u8>, s: &str) { b.extend((s.len() as u16 + 1).to_le_bytes()); b.extend(s.as_bytes()); b.push(0); }
        let mut b = 5u32.to_le_bytes().to_vec();
        for s in [name, "Maker", "A device", "1.0", "123", "HID"] { text(&mut b, s); }
        b.extend((modes.len() as u16).to_le_bytes());
        b.extend(0u32.to_le_bytes());
        for (name, colors) in modes { text(&mut b, name); b.extend([7; 48]); b.extend((*colors as u16).to_le_bytes()); b.extend(vec![9; colors * 4]); }
        b.extend(1u16.to_le_bytes());
        text(&mut b, "Keys"); b.extend([1; 16]); b.extend(16u16.to_le_bytes()); b.extend([2; 16]);
        b.extend((leds as u16).to_le_bytes());
        for i in 0..leds { text(&mut b, &format!("Key {i}")); b.extend([0; 4]); }
        b.extend((leds as u16).to_le_bytes());
        b.extend(vec![3; leds * 4]);
        let mut all = (b.len() as u32 + 4).to_le_bytes().to_vec();
        all.extend(b);
        all
    }
    #[test]
    fn openrgb_gets_colours_and_its_own_look_back() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = server.local_addr().unwrap();
        let (tell, heard) = mpsc::channel::<(u32, u32, Vec<u8>)>();
        std::thread::spawn(move || {
            let (mut link, _) = server.accept().unwrap();
            let units = [described("Keyboard", &[("Rainbow", 0), ("Direct", 0)], 3), described("Mouse", &[("Static", 1)], 2), described("Fan", &[("Rainbow", 0)], 4)];
            loop {
                let mut head = [0; 16];
                if link.read_exact(&mut head).is_err() { return; }
                let n = |i: usize| u32::from_le_bytes(head[i..i + 4].try_into().unwrap());
                let mut data = vec![0; n(12) as usize];
                link.read_exact(&mut data).unwrap();
                let answer = match n(8) { 40 => 5u32.to_le_bytes().to_vec(), 0 => 3u32.to_le_bytes().to_vec(), 1 => { assert_eq!(data, 3u32.to_le_bytes()); units[n(4) as usize].clone() } _ => { tell.send((n(4), n(8), data)).unwrap(); continue } };
                // Its list may change at any time.
                let note = if n(8) == 0 { vec![(0, 100, vec![]), (0, 0, answer)] } else { vec![(n(4), n(8), answer)] };
                for (device, id, data) in note { link.write_all(b"ORGB").unwrap(); for v in [device, id, data.len() as u32] { link.write_all(&v.to_le_bytes()).unwrap(); } link.write_all(&data).unwrap(); }
            }
        });
        let next = || heard.recv_timeout(Duration::from_secs(5)).unwrap();
        let mut o = OpenRgb::at(at, None).unwrap();
        assert_eq!(o.about(), "Keyboard and Mouse");
        assert_eq!(next(), (0, 50, b"SkewPlay\0".to_vec()));
        assert_eq!(next(), (0, 1100, vec![]));
        let pair = [RED, BLUE];
        o.show(&pair, &pair).unwrap();
        assert_eq!(next(), (0, 1050, [&18u32.to_le_bytes()[..], &3u16.to_le_bytes(), &[255, 0, 0, 0, 128, 0, 128, 0, 0, 0, 255, 0]].concat()));
        let (device, id, mode) = next();
        assert_eq!((device, id, mode.len()), (1, 1101, 8 + 9 + 48 + 2 + 4));
        assert_eq!((&mode[..4], &mode[4..8], &mode[mode.len() - 4..]), (&(mode.len() as u32).to_le_bytes()[..], &[0; 4][..], &[255, 0, 0, 0][..]));
        // A beat reaches only what takes colours at any moment.
        o.show(&[[0.5, 0., 0.], BLUE], &pair).unwrap();
        o.keep(&pair).unwrap();
        o.close();
        assert_eq!(next().1, 1050);
        let (device, id, mode) = next();
        assert_eq!((device, id, &mode[10..17]), (0, 1101, &b"Rainbow"[..]));
        assert_eq!(next(), (0, 1050, [&18u32.to_le_bytes()[..], &3u16.to_le_bytes(), &[3; 12]].concat()));
        let (device, id, mode) = next();
        assert_eq!((device, id, &mode[mode.len() - 4..]), (1, 1101, &[9; 4][..]));
    }
    #[test]
    fn broken_answers_from_openrgb_are_refused() {
        let whole = described("Keyboard", &[("Direct", 2)], 3);
        assert!(unit(0, &whole, 3).unwrap().is_some());
        for n in 0..whole.len() { assert!(unit(0, &whole[..n], 3).is_err(), "{n}"); }
    }

    /// A little web server that answers with `answer`, and tells what was asked.
    fn web(answer: impl Fn(&str, &str, &str) -> Value + Send + 'static) -> (SocketAddr, mpsc::Receiver<(String, String)>) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let at = server.server_addr().to_ip().unwrap();
        let (tell, heard) = mpsc::channel();
        std::thread::spawn(move || for mut r in server.incoming_requests() {
            let mut body = String::new();
            let _ = r.as_reader().read_to_string(&mut body);
            let (method, url) = (r.method().to_string(), r.url().to_owned());
            let value = answer(&method, &url, &body);
            if method == "PUT" { let _ = tell.send((url, body)); }
            let _ = r.respond(tiny_http::Response::from_string(value.to_string()));
        });
        (at, heard)
    }
    #[test]
    fn wled_strips_get_every_light_in_packets() {
        let strip = UdpSocket::bind("127.0.0.1:0").unwrap();
        strip.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let port = strip.local_addr().unwrap().port();
        let (at, _) = web(move |_, url, _| { assert_eq!(url, "/json/info"); json!({"name": "Desk", "udpport": port, "leds": {"count": 500}}) });
        let settings = Settings { wled: vec!["127.0.0.1:1".into(), at.to_string()], ..Default::default() };
        let mut w = Wled::open(&settings, None).unwrap();
        assert_eq!(w.about(), "Desk");
        w.show(&[RED, BLUE], &[RED, BLUE]).unwrap();
        let mut packet = [0; 2000];
        let n = strip.recv(&mut packet).unwrap();
        assert_eq!((n, &packet[..7]), (4 + 489 * 3, &[4, ALONE, 0, 0, 255, 0, 0][..]));
        let n = strip.recv(&mut packet).unwrap();
        assert_eq!((n, &packet[..4], &packet[n - 3..n]), (4 + 11 * 3, &[4, ALONE, 1, 233][..], &[0, 0, 255][..]));
        assert!(Wled::open(&Settings { wled: vec!["127.0.0.1:1".into()], ..Default::default() }, None).is_err());
    }
    #[test]
    fn hue_waits_for_the_button_and_lights_only_lamps_that_are_on() {
        let tries = std::sync::atomic::AtomicU32::new(0);
        let (at, heard) = web(move |method, url, _| match (method, url) {
            ("POST", "/api") => if tries.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 { json!([{"error": {"type": 101, "description": "link button not pressed"}}]) } else { json!([{"success": {"username": "key"}}]) },
            ("GET", "/api/key/groups") => json!({"1": {"name": "Study", "type": "Room"}, "2": {"name": "TV", "type": "Entertainment"}}),
            ("GET", "/api/key/groups/1") => json!({"name": "Study", "lights": ["1", "2", "3", "4"]}),
            ("GET", "/api/key/lights") => json!({
                "1": {"state": {"on": true, "reachable": true, "xy": [0.1, 0.2], "ct": 300, "colormode": "ct"}},
                "2": {"state": {"on": false, "reachable": true, "xy": [0.1, 0.2], "colormode": "xy"}},
                "3": {"state": {"on": true, "reachable": true, "bri": 200}},
                "4": {"state": {"on": true, "reachable": true, "xy": [0.3, 0.4], "colormode": "xy"}}}),
            ("PUT", "/api/key/lights/1/state" | "/api/key/lights/4/state") => json!([{"success": {}}]),
            _ => json!([{"error": {"type": 1, "description": "unauthorized user"}}]),
        });
        let at = at.to_string();
        let (address, key) = Hue::pair(&at).unwrap();
        assert_eq!((&address, key.as_str()), (&at, "key"));
        assert_eq!(Hue::rooms(&at, &key).unwrap(), [("1".to_string(), "Study".to_string())]);
        assert_eq!(Hue::rooms(&at, "old").unwrap_err(), FORGOTTEN);
        let mut h = Hue::at(&at, &key, "1", None).unwrap();
        assert_eq!(h.about(), "Study, 2 lamps");
        h.show(&[RED, BLUE], &[RED, BLUE]).unwrap();
        h.close();
        let said: Vec<(String, Value)> = heard.try_iter().map(|(u, b)| (u, serde_json::from_str(&b).unwrap())).collect();
        let to = |n: u8| format!("/api/key/lights/{n}/state");
        assert_eq!(said, [(to(1), json!({"xy": [0.6401, 0.33], "transitiontime": 10})), (to(4), json!({"xy": [0.15, 0.06], "transitiontime": 10})), (to(1), json!({"ct": 300, "transitiontime": 10})), (to(4), json!({"xy": [0.3, 0.4], "transitiontime": 10}))]);
    }

    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    struct Fake(u32);
    impl Device for Fake {
        fn open(_: &Settings, before: Option<Self>) -> Result<Self, String> { SEEN.hold().push(format!("open {}", before.is_some())); Ok(Self(0)) }
        fn show(&mut self, now: &Pair, _: &Pair) -> Result<(), String> {
            self.0 += 1;
            SEEN.hold().push(format!("{:?}", bytes(now[0])));
            // The connection breaks once.
            if SEEN.hold().len() == 3 { Err("gone".into()) } else { Ok(()) }
        }
        fn keep(&mut self, _: &Pair) -> Result<(), String> { Ok(()) }
        fn about(&self) -> String { "Fake".into() }
        fn close(self) { SEEN.hold().push("close".into()); }
    }
    #[test]
    fn lights_fade_come_back_and_are_given_back() {
        let line = Arc::new(Line { orders: Mutex::new(Orders { scene: None, settings: Settings { pulse: false, ..Default::default() }, stop: false }), news: Condvar::new(), status: Mutex::default() });
        let ours = line.clone();
        let thread = std::thread::spawn(move || drive::<Fake>(&ours));
        let tell = |scene: Option<Scene>, stop: bool| { let mut o = line.orders.hold(); (o.scene, o.stop) = (scene, stop); line.news.notify_all(); };
        let wait = |what: &str| { let until = Instant::now() + Duration::from_secs(10); while !SEEN.hold().iter().any(|s| s == what) { assert!(Instant::now() < until, "{what}: {:?}", SEEN.hold()); std::thread::sleep(Duration::from_millis(5)); } };
        std::thread::sleep(Duration::from_millis(50));
        assert!(SEEN.hold().is_empty(), "nothing lights up before a song plays");
        tell(Some(Scene { pair: [RED, BLUE], pulse: false, delay: 0. }), false);
        wait("[255, 0, 0]");
        tell(Some(Scene { pair: [BLUE, BLUE], pulse: false, delay: 0. }), false);
        wait("open true");
        wait("[0, 0, 255]");
        assert_eq!(*line.status.hold(), Status::Working("Fake".into()));
        let seen = SEEN.hold().clone();
        assert!(seen.len() > 12, "fades in steps: {seen:?}");
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(SEEN.hold().len(), seen.len(), "rests once the colours are there");
        tell(None, false);
        wait("close");
        tell(None, true);
        thread.join().unwrap();
        assert_eq!(SEEN.hold().iter().filter(|s| *s == "close").count(), 1);
    }
}
