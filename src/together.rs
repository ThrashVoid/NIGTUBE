//! Listening together: friends, each with their own SkewPlay, hear the same song at the same time.
//! Everyone's app plays the song itself; only which song it is, its place and what people do with
//! it are shared, encrypted from app to app. One of them is the host, whose player everyone
//! follows. When the host goes, a friend's app takes the room over and the music goes on.
//!
//! Friends meet at a public relay, which passes on what it can't read. Nobody's network address is
//! shown to anyone else, no port is opened, and nothing of this runs outside a room.
mod clock;
pub mod code;
mod net;
pub mod talk;
#[cfg(test)]
mod tests;

pub use code::Code;
pub use talk::{Ask, How, Now, Person, Rules};
use crate::hold::Hold;
use crate::model::Track;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// What the window is told about.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// The room is there. `host`: this app's player is the one that is followed.
    In { host: bool },
    /// The connection is gone, and is being made again.
    Lost,
    /// Someone came or went, by name.
    Came(String),
    Went(String),
    /// A friend does something with the music: their name and what. Only the host hears of it.
    Asked(String, Ask),
    /// The song, its place or the queue changed.
    Changed,
    /// Left, ended or never reached. Empty when the person left themselves.
    Over(String),
}
/// What the window tells the room.
pub(crate) enum Do { Now(Now), Queue(Vec<Track>), Ask(Ask), How(How), Rules(Rules), Name(String), Remove(String), Leave { end: bool }, #[cfg(test)] Freeze(std::time::Duration) }

/// What is known of the room.
#[derive(Default)]
pub(crate) struct Seen {
    pub clock: clock::Clock,
    /// This person's id in the list of people.
    pub me: String,
    pub host: bool,
    pub inside: bool,
    pub people: Vec<Person>,
    pub rules: Rules,
    pub now: Now,
    pub queue: Vec<Track>,
    /// Changes with the queue.
    pub queue_version: u64,
}
pub struct Room { pub code: Arc<Mutex<Option<Code>>>, seen: Arc<Mutex<Seen>>, send: mpsc::UnboundedSender<Do> }
/// Tells the window.
type Out = Arc<dyn Fn(News) + Send + Sync>;

impl Room {
    /// Opens a room of one's own, or enters a friend's.
    pub fn enter(code: Option<Code>, name: &str, rules: Rules, out: impl Fn(News) + Send + Sync + 'static) -> Self {
        let (send, inbox) = mpsc::unbounded_channel();
        let room = Self { code: Arc::new(Mutex::new(code.clone())), seen: Default::default(), send };
        room.seen.hold().rules = rules;
        let party = net::Party { code: room.code.clone(), seen: room.seen.clone(), inbox, out: Arc::new(out), name: talk::name(name) };
        std::thread::Builder::new().name("together".into()).spawn(move || {
            let out = party.out.clone();
            match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => { let why = runtime.block_on(party.run(code)); out(News::Over(why)); runtime.shutdown_timeout(std::time::Duration::from_millis(500)); }
                Err(e) => out(News::Over(format!("Couldn't start listening together: {e}"))),
            }
        }).ok();
        room
    }
    pub fn host(&self) -> bool { self.seen.hold().host }
    pub fn inside(&self) -> bool { self.seen.hold().inside }
    pub fn people(&self) -> Vec<Person> { self.seen.hold().people.clone() }
    pub fn me(&self) -> String { self.seen.hold().me.clone() }
    pub fn rules(&self) -> Rules { self.seen.hold().rules }
    pub fn now(&self) -> Now { self.seen.hold().now.clone() }
    /// The songs after the one that plays, and a number that changes with them.
    pub fn queue(&self) -> (u64, Vec<Track>) { let s = self.seen.hold(); (s.queue_version, s.queue.clone()) }
    pub fn queue_version(&self) -> u64 { self.seen.hold().queue_version }
    /// Seconds on the clock everyone in the room shares.
    pub fn time(&self) -> f64 { self.seen.hold().clock.now() }
    /// Seconds to the host and back.
    pub fn trip(&self) -> Option<f64> { self.seen.hold().clock.trip() }
    /// Whether this person may change what plays.
    pub fn may(&self) -> bool { let s = self.seen.hold(); s.host || s.rules.shared }
    pub fn shown_code(&self) -> Option<String> { self.code.hold().as_ref().map(Code::shown) }

    fn tell(&self, what: Do) { let _ = self.send.send(what); }
    pub fn plays(&self, now: Now) { self.tell(Do::Now(now)); }
    pub fn queued(&self, songs: Vec<Track>) { self.tell(Do::Queue(songs)); }
    pub fn ask(&self, ask: Ask) { self.tell(Do::Ask(ask)); }
    pub fn how(&self, how: How) { self.tell(Do::How(how)); }
    pub fn set_rules(&self, rules: Rules) { self.seen.hold().rules = rules; self.tell(Do::Rules(rules)); }
    pub fn rename(&self, name: &str) { self.tell(Do::Name(talk::name(name))); }
    pub fn remove(&self, id: &str) { self.tell(Do::Remove(id.into())); }
    /// Leaves. A host's room goes on with a friend, unless it is to `end` for everyone.
    pub fn leave(&self, end: bool) { self.tell(Do::Leave { end }); }
}
