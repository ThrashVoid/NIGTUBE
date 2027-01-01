//! How friends' apps find and hear each other. The room's address is a key made from its code;
//! whoever is the host answers to it, and everyone else calls it. So a friend who takes the room
//! over is found at the same address as the host before.
use super::talk::{self, Hear, How, Now, Person, Tell};
use super::{code, Code, Do, News, Out, Seen};
use crate::hold::Hold;
use iroh::endpoint::{presets, Connection, QuicTransportConfig, RecvStream, RelayMode, SendStream};
use iroh::{Endpoint, EndpointAddr, RelayUrl, SecretKey};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};

const ALPN: &[u8] = b"skewplay/together/1";
const PEOPLE: usize = 32;
/// A connection is given up after this long without a word, and kept alive meanwhile.
const SILENCE: Duration = Duration::from_secs(9);
const ALIVE: Duration = Duration::from_secs(3);
/// How long a place is kept for a friend whose connection was lost.
const KEPT: Duration = Duration::from_secs(25);
/// Friends wait one after another before they take a room over, so that only one does.
const PATIENCE: Duration = Duration::from_secs(6);
const TURN: Duration = Duration::from_secs(8);
const ANSWER: Duration = Duration::from_secs(5);
/// How long one call to the room may take before the next: a host may have come in between.
const CALL: Duration = Duration::from_millis(2500);
/// How often a host nobody is with any more looks whether the room went on elsewhere, and how long.
const LOOK: Duration = Duration::from_secs(8);
const LOOKING: Duration = Duration::from_secs(90);

const NO_NET: &str = "Couldn't connect. Check your internet connection and try again.";
const NOBODY: &str = "Nobody is listening with this code right now. Ask your friend for a new one.";

pub(crate) struct Party { pub code: Arc<Mutex<Option<Code>>>, pub seen: Arc<Mutex<Seen>>, pub inbox: mpsc::UnboundedReceiver<Do>, pub out: Out, pub name: String }

#[derive(Clone)]
struct Way { room: SecretKey, pass: [u8; 32], relay: RelayUrl, me: SecretKey }
impl Way {
    async fn endpoint(&self, key: &SecretKey) -> Option<Endpoint> {
        let quiet = QuicTransportConfig::builder().max_idle_timeout(SILENCE.try_into().ok()).keep_alive_interval(ALIVE).default_path_max_idle_timeout(SILENCE).default_path_keep_alive_interval(ALIVE).build();
        // Only by way of the relay: no port is opened, which Windows would ask about, and nobody
        // learns where the others are. So little is said that the detour costs nothing.
        let mut builder = Endpoint::builder(presets::Minimal).clear_ip_transports().relay_mode(RelayMode::custom([self.relay.clone()])).secret_key(key.clone()).alpns(vec![ALPN.to_vec()]).transport_config(quiet);
        if self.relay.scheme() == "https" { builder = builder.proxy_from_env(); }
        builder.bind().await.ok()
    }
    /// Whether another app than this one answers as the room's host.
    async fn elsewhere(&self) -> bool {
        let Some(endpoint) = self.endpoint(&self.me).await else { return false };
        let answer = timeout(ANSWER + CALL, async {
            endpoint.online().await;
            let connection = endpoint.connect(self.address(), ALPN).await.ok()?;
            let (mut to, mut from) = connection.open_bi().await.ok()?;
            to.write_all(&talk::pack(&Tell::Hello { version: talk::VERSION, pass: self.pass, name: String::new() })).await.ok()?;
            let Hear::Welcome { people, .. } = talk::read::<Hear>(&mut from).await? else { return None };
            connection.close(0u32.into(), b"");
            people.first().map(|p| p.id != self.me.public().to_string())
        }).await;
        endpoint.close().await;
        answer.ok().flatten().unwrap_or(false)
    }
    fn address(&self) -> EndpointAddr { EndpointAddr::new(self.room.public()).with_relay_url(self.relay.clone()) }
}

/// What a friend's connection tells the host's loop.
enum Heard { Came { id: String, name: String, line: mpsc::Sender<Arc<Vec<u8>>>, serial: u64, connection: Connection }, Said(String, u64, Tell), Gone(String, u64) }
struct Guest { name: String, how: How, line: Option<mpsc::Sender<Arc<Vec<u8>>>>, connection: Option<Connection>, serial: u64, since: Instant, allowance: f32, refilled: Instant }

/// How a time as the host or as a friend ended.
enum End {
    /// For good, and what to say about it.
    Done(String),
    /// Someone else is the room's host by now, or may be: to be looked for this long.
    Moved(Duration),
    Lost,
    /// The host left the room to someone: whether that is this person.
    Handed(bool),
}
type Call = (Connection, SendStream, RecvStream);

impl Party {
    fn news(&self, news: News) { (self.out)(news); }

    /// From entering the room to leaving it. Gives the reason, if there is something to say.
    pub async fn run(mut self, code: Option<Code>) -> String {
        let hosting = code.is_none();
        let code = match code {
            Some(code) => code,
            None => { let Some(place) = self.until_left(nearest()).await else { return String::new() }; match place { Some(place) => Code::new(place), None => return NO_NET.into() } }
        };
        let Some(relay) = code.place().and_then(|p| p.parse::<RelayUrl>().ok()) else { return "This code needs a newer SkewPlay. Update it in Settings, then try again.".into() };
        let made = code.clone();
        let Ok(keys) = tokio::task::spawn_blocking(move || made.keys()).await else { return NO_NET.into() };
        *self.code.hold() = Some(code);
        let way = Way { room: SecretKey::from_bytes(&keys.room), pass: keys.pass, relay, me: SecretKey::generate() };
        self.seen.hold().me = way.me.public().to_string();
        let mut people: HashMap<String, Guest> = HashMap::new();
        let mut banned = HashSet::new();
        let mut call = None;
        if !hosting {
            match self.call(&way, Duration::from_secs(13), false).await { Ok(c) => call = Some(c), Err(why) => return why }
        }
        loop {
            let end = match call.take() {
                Some(c) => self.follow(c).await,
                None => match self.hold_room(&way, &mut people, &mut banned, hosting && !self.seen.hold().inside).await { Ok(end) => end, Err(why) => return why },
            };
            let wait = match end {
                End::Done(why) => return why,
                End::Handed(true) => None,
                End::Moved(wait) => Some(wait),
                End::Lost | End::Handed(false) => {
                    // The place in the list says whose turn it is to go on with the room.
                    let s = self.seen.hold();
                    let turn = s.people.iter().filter(|p| !p.host && p.how != How::Away).position(|p| p.id == s.me).unwrap_or(9) as u32;
                    Some(PATIENCE + TURN * turn)
                }
            };
            if let Some(wait) = wait {
                if matches!(end, End::Lost) { self.news(News::Lost); }
                call = match self.call(&way, wait, true).await { Ok(c) => Some(c), Err(why) if why.is_empty() => return why, Err(_) => None };
            }
            if call.is_none() && !self.seen.hold().host {
                // This person's app goes on with the room: everyone who was in it is expected.
                let s = self.seen.hold();
                people = s.people.iter().filter(|p| !p.host && p.id != s.me).map(|p| (p.id.clone(), Guest { how: How::Away, name: p.name.clone(), line: None, connection: None, serial: 0, since: Instant::now(), allowance: 20., refilled: Instant::now() })).collect();
            }
        }
    }

    /// Waits for something, but not once the person leaves. What else they do meanwhile is kept or
    /// has no meaning yet.
    async fn until_left<T>(&mut self, work: impl Future<Output = T>) -> Option<T> {
        tokio::pin!(work);
        loop {
            tokio::select! {
                done = &mut work => return Some(done),
                what = self.inbox.recv() => match what {
                    None | Some(Do::Leave { .. }) => return None,
                    Some(Do::Now(now)) => { let mut s = self.seen.hold(); if s.host { s.now = talk::now(now); } }
                    Some(Do::Queue(songs)) => { let mut s = self.seen.hold(); if s.host { s.queue = talk::queue(songs); } }
                    Some(_) => {}
                }
            }
        }
    }

    /// Calls the room until it answers, or until `patience` has passed while there is a connection
    /// to the relay. With `again`, waits for that connection as long as it takes.
    async fn call(&mut self, way: &Way, patience: Duration, again: bool) -> Result<Call, String> {
        let hello = Tell::Hello { version: talk::VERSION, pass: way.pass, name: self.name.clone() };
        let work = async {
            let endpoint = loop {
                if let Some(e) = way.endpoint(&way.me).await {
                    if timeout(Duration::from_secs(10), e.online()).await.is_ok() { break e; }
                    e.close().await;
                }
                if !again { return Err(NO_NET.to_owned()); }
                sleep(Duration::from_secs(2)).await;
            };
            let started = Instant::now();
            loop {
                let attempt = async {
                    let connection = endpoint.connect(way.address(), ALPN).await.ok()?;
                    let (mut to, from) = connection.open_bi().await.ok()?;
                    to.write_all(&talk::pack(&hello)).await.ok()?;
                    Some((connection, to, from))
                };
                // One try at least, but not past the time: the next friend's turn counts on that.
                let left = if patience.is_zero() { CALL } else { CALL.min(patience.saturating_sub(started.elapsed())) };
                if let Ok(Some(call)) = timeout(left, attempt).await { return Ok((endpoint, call)); }
                if started.elapsed() >= patience { tokio::spawn(async move { endpoint.close().await }); return Err(NOBODY.to_owned()); }
                sleep(Duration::from_millis(400)).await;
            }
        };
        match self.until_left(work).await {
            None => Err(String::new()),
            Some(Err(why)) => Err(why),
            // The endpoint lives as long as the connection made with it.
            Some(Ok((endpoint, call))) => { let held = call.0.clone(); tokio::spawn(async move { held.closed().await; endpoint.close().await; }); Ok(call) }
        }
    }

    /// Time in the room as a friend: hears what plays, and asks for changes.
    async fn follow(&mut self, (connection, mut to, mut from): Call) -> End {
        let first = match timeout(ANSWER, talk::read::<Hear>(&mut from)).await { Ok(Some(first)) => first, _ => { connection.close(0u32.into(), b""); return End::Lost; } };
        match first {
            Hear::Welcome { rules, people, now, queue } => {
                let mut s = self.seen.hold();
                s.clock.forget();
                (s.rules, s.people, s.now, s.queue, s.host, s.inside) = (rules, talk::people(people), talk::now(now), talk::queue(queue), false, true);
                s.queue_version += 1;
            }
            Hear::Over(why) => { connection.close(0u32.into(), b""); return End::Done(why.chars().take(200).collect()); }
            _ => { connection.close(0u32.into(), b""); return End::Lost; }
        }
        // Reading on its own, so that a message is never left half read.
        let (pass, mut heard) = mpsc::channel(64);
        let reader = tokio::spawn(async move { while let Some(m) = talk::read::<Hear>(&mut from).await { if pass.send(m).await.is_err() { break; } } });
        // Watched here too: what a slept connection still had waiting can keep it alive in name only.
        let (mut asked, mut last) = (0u32, Instant::now());
        let mut ping = Box::pin(sleep(Duration::ZERO));
        // The song's place means nothing before the clock is known.
        let mut ready = false;
        let end = loop {
            let say = tokio::select! {
                _ = &mut ping => {
                    if last.elapsed() > SILENCE { break End::Lost; }
                    asked += 1;
                    ping = Box::pin(sleep(if asked < 8 { Duration::from_millis(120) } else { ALIVE }));
                    Some(Tell::Ping(self.seen.hold().clock.own()))
                }
                message = heard.recv() => {
                    let Some(message) = message else { break End::Lost };
                    last = Instant::now();
                    match message {
                        Hear::Pong(sent, there) => {
                            self.seen.hold().clock.heard(sent, there);
                            if !ready && asked >= 3 { ready = true; self.news(News::In { host: false }); }
                        }
                        Hear::Now(now) => { self.seen.hold().now = talk::now(now); if ready { self.news(News::Changed); } }
                        Hear::Queue(songs) => { { let mut s = self.seen.hold(); s.queue = talk::queue(songs); s.queue_version += 1; } if ready { self.news(News::Changed); } }
                        Hear::People(people) => self.list(talk::people(people)),
                        Hear::Rules(rules) => { self.seen.hold().rules = rules; self.news(News::Changed); }
                        Hear::Next(id) => break End::Handed(id == self.seen.hold().me),
                        Hear::Over(why) => break End::Done(why.chars().take(200).collect()),
                        Hear::Did(id, what) => {
                            let who = { let s = self.seen.hold(); s.people.iter().find(|p| p.id == id && id != s.me).map(|p| p.name.clone()) };
                            if let Some(who) = who { self.news(News::Did(format!("{who} {}", talk::deed(&what)))); }
                        }
                        Hear::Welcome { .. } => {}
                    }
                    None
                }
                what = self.inbox.recv() => match what {
                    None | Some(Do::Leave { .. }) => { let _ = to.write_all(&talk::pack(&Tell::Bye)).await; let _ = to.finish(); let _ = timeout(Duration::from_millis(600), connection.closed()).await; break End::Done(String::new()); }
                    Some(Do::Ask(ask)) => Some(Tell::Ask(ask)),
                    Some(Do::How(how)) => Some(Tell::How(how)),
                    #[cfg(test)]
                    Some(Do::Freeze(time)) => { std::thread::sleep(time); None }
                    Some(_) => None,
                },
            };
            if let Some(say) = say { if !matches!(timeout(SILENCE, to.write_all(&talk::pack(&say))).await, Ok(Ok(()))) { break End::Lost; } }
        };
        reader.abort();
        connection.close(0u32.into(), b"");
        end
    }

    /// Keeps the list of people, and says who came and went.
    fn list(&self, people: Vec<Person>) {
        let before = std::mem::replace(&mut self.seen.hold().people, people.clone());
        let me = self.seen.hold().me.clone();
        for p in people.iter().filter(|p| p.id != me && !before.iter().any(|b| b.id == p.id)) { self.news(News::Came(p.name.clone())); }
        for p in before.iter().filter(|p| p.id != me && !people.iter().any(|b| b.id == p.id)) { self.news(News::Went(p.name.clone())); }
        self.news(News::Changed);
    }

    /// Time as the host: lets friends in, tells them what plays, and hears what they ask for.
    /// With `first`, there has to be a connection before anyone is told there is a room.
    async fn hold_room(&mut self, way: &Way, guests: &mut HashMap<String, Guest>, banned: &mut HashSet<String>, first: bool) -> Result<End, String> {
        let Some(endpoint) = way.endpoint(&way.room).await else { return Err(NO_NET.into()) };
        if first {
            match self.until_left(timeout(Duration::from_secs(12), endpoint.online())).await { None => { endpoint.close().await; return Err(String::new()); } Some(Err(_)) => { endpoint.close().await; return Err(NO_NET.into()); } Some(Ok(())) => {} }
        }
        let new;
        {
            let mut s = self.seen.hold();
            new = !(s.host && s.inside);
            // The place in the song goes over to this computer's clock.
            if !s.host { let (now, own) = (s.clock.now(), s.clock.own()); s.now.at += own - now; s.clock.forget(); }
            (s.host, s.inside) = (true, true);
            s.people = people(&s.me, &self.name, guests);
        }
        self.news(if new { News::In { host: true } } else { News::Changed });
        let (said, mut heard) = mpsc::channel(256);
        let accepting = tokio::spawn({
            let (endpoint, pass) = (endpoint.clone(), way.pass);
            async move {
                let mut serial = 1;
                while let Some(incoming) = endpoint.accept().await {
                    serial += 1;
                    let (said, serial) = (said.clone(), serial);
                    tokio::spawn(async move { if let Ok(connection) = incoming.await { listen(connection, pass, serial, said).await; } });
                }
            }
        });
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        // Everyone can be gone because this computer was: then a friend has the room by now.
        let mut alone = Some(Instant::now()).filter(|_| !guests.is_empty());
        let mut looked = Instant::now();
        let mut ticked = Instant::now();
        let (found, mut elsewhere) = mpsc::channel(1);
        let end = loop {
            let mut listed = false;
            tokio::select! {
                message = heard.recv() => match message {
                    None => break End::Lost,
                    Some(Heard::Came { id, name, line, serial, connection }) => {
                        let rules = self.seen.hold().rules;
                        // This very app, looking who answers.
                        if id == self.seen.hold().me {
                            let _ = line.try_send(Arc::new(talk::pack(&Hear::Welcome { rules, people: self.seen.hold().people.clone(), now: Now::default(), queue: Vec::new() })));
                            continue;
                        }
                        let back = guests.contains_key(&id);
                        let no = if banned.contains(&id) { Some("The host removed you from this room.") } else if back { None } else if rules.closed { Some("This room is closed to new people. Ask your friend to open it.") } else if guests.len() + 1 >= PEOPLE { Some("This room is full.") } else { None };
                        if let Some(no) = no { let _ = line.try_send(Arc::new(talk::pack(&Hear::Over(no.into())))); continue; }
                        let welcome = { let s = self.seen.hold(); Hear::Welcome { rules, people: s.people.clone(), now: s.now.clone(), queue: s.queue.clone() } };
                        let _ = line.try_send(Arc::new(talk::pack(&welcome)));
                        // The time in line is kept, which decides who goes on with the room.
                        let since = guests.get(&id).map_or_else(Instant::now, |g| g.since);
                        if let Some(old) = guests.insert(id, Guest { name: talk::name(&name), how: How::Loading, line: Some(line), connection: Some(connection), serial, since, allowance: 20., refilled: Instant::now() }).and_then(|g| g.connection) { old.close(0u32.into(), b""); }
                        (listed, alone) = (true, None);
                    }
                    Some(Heard::Gone(id, serial)) => if let Some(g) = guests.get_mut(&id).filter(|g| g.serial == serial) {
                        (g.line, g.connection, g.how, g.refilled) = (None, None, How::Away, Instant::now());
                        listed = true;
                        // Most likely it was this connection that broke. Coming back to the room's address
                        // would take it from the friend who has it by now, so that is asked first.
                        if guests.values().all(|g| g.line.is_none()) { break End::Moved(Duration::ZERO); }
                    },
                    Some(Heard::Said(id, serial, tell)) => {
                        let Some(g) = guests.get_mut(&id).filter(|g| g.serial == serial) else { continue };
                        // Nobody clicks faster than this for long.
                        g.allowance = (g.allowance + g.refilled.elapsed().as_secs_f32() * 8.).min(40.) - 1.;
                        g.refilled = Instant::now();
                        if g.allowance < -40. { if let Some(c) = &g.connection { c.close(0u32.into(), b""); } }
                        if g.allowance < 0. { continue; }
                        match tell {
                            Tell::Ping(sent) => { let now = self.seen.hold().clock.own(); if let Some(line) = &g.line { let _ = line.try_send(Arc::new(talk::pack(&Hear::Pong(sent, now)))); } }
                            Tell::Ask(ask) => if self.seen.hold().rules.shared { let who = Person { id: id.clone(), name: g.name.clone(), host: false, how: g.how }; self.news(News::Asked(who, talk::ask(ask))); },
                            Tell::How(how) => { listed = g.how != how; g.how = how; }
                            Tell::Bye => { if let Some(c) = guests.remove(&id).and_then(|g| g.connection) { c.close(0u32.into(), b""); } listed = true; }
                            Tell::Hello { .. } => {}
                        }
                    }
                },
                what = self.inbox.recv() => match what {
                    None | Some(Do::Leave { .. }) => {
                        let end = !matches!(what, Some(Do::Leave { end: false }));
                        let next = guests.iter().filter(|(_, g)| g.line.is_some()).min_by_key(|(_, g)| g.since).map(|(id, _)| id.clone()).filter(|_| !end);
                        say(guests, &next.map_or_else(|| Hear::Over(format!("{} ended the room.", self.name)), Hear::Next));
                        // Until each has hung up, which they do once they have heard it.
                        let open: Vec<_> = guests.values().filter_map(|g| g.connection.clone()).collect();
                        let _ = timeout(Duration::from_secs(1), async { for c in open { c.closed().await; } }).await;
                        break End::Done(String::new());
                    }
                    Some(Do::Now(now)) => { let now = talk::now(now); self.seen.hold().now = now.clone(); say(guests, &Hear::Now(now)); }
                    Some(Do::Queue(songs)) => { let songs = talk::queue(songs); { let mut s = self.seen.hold(); s.queue = songs.clone(); s.queue_version += 1; } say(guests, &Hear::Queue(songs)); }
                    Some(Do::Rules(rules)) => { self.seen.hold().rules = rules; say(guests, &Hear::Rules(rules)); }
                    Some(Do::Did(id, what)) => say(guests, &Hear::Did(id, what)),
                    Some(Do::Remove(id)) => if let Some(g) = guests.remove(&id) {
                        if let Some(line) = &g.line { let _ = line.try_send(Arc::new(talk::pack(&Hear::Over("The host removed you from this room.".into())))); }
                        banned.insert(id);
                        listed = true;
                    },
                    Some(Do::Ask(_) | Do::How(_)) => {}
                    #[cfg(test)]
                    Some(Do::Freeze(time)) => std::thread::sleep(time),
                },
                _ = elsewhere.recv() => if alone.is_some() { break End::Moved(PATIENCE); },
                _ = tick.tick() => {
                    // The computer slept, or hung: the same goes for that.
                    if ticked.elapsed() > SILENCE && !guests.is_empty() { break End::Moved(Duration::ZERO); }
                    ticked = Instant::now();
                    if alone.is_some_and(|a| a.elapsed() < LOOKING) && looked.elapsed() >= LOOK {
                        looked = Instant::now();
                        let (way, found) = (way.clone(), found.clone());
                        tokio::spawn(async move { if way.elsewhere().await { let _ = found.try_send(()); } });
                    }
                    for g in guests.values() { if g.refilled.elapsed() > SILENCE { if let Some(c) = &g.connection { c.close(0u32.into(), b""); } } }
                    let before = guests.len();
                    guests.retain(|_, g| g.line.is_some() || g.refilled.elapsed() < KEPT);
                    listed = guests.len() != before;
                }
            }
            if listed {
                let people = people(&self.seen.hold().me, &self.name, guests);
                say(guests, &Hear::People(people.clone()));
                self.list(people);
            }
        };
        accepting.abort();
        for g in guests.values_mut() { if let Some(c) = g.connection.take() { c.close(0u32.into(), b""); } g.line = None; }
        let _ = timeout(Duration::from_secs(2), endpoint.close()).await;
        Ok(end)
    }
}

/// Everyone in the room, the host first and then by how long they are there.
fn people(me: &str, name: &str, guests: &HashMap<String, Guest>) -> Vec<Person> {
    let mut all: Vec<_> = guests.iter().collect();
    all.sort_by_key(|(id, g)| (g.since, (*id).clone()));
    std::iter::once(Person { id: me.into(), name: name.into(), host: true, how: How::Hearing }).chain(all.into_iter().map(|(id, g)| Person { id: id.clone(), name: g.name.clone(), host: false, how: g.how })).collect()
}
/// Tells everyone. A friend who doesn't take anything in any more is let go, and can come back.
fn say(guests: &mut HashMap<String, Guest>, what: &Hear) {
    let packed = Arc::new(talk::pack(what));
    for g in guests.values() { if g.line.as_ref().is_some_and(|l| l.try_send(packed.clone()).is_err()) { if let Some(c) = &g.connection { c.close(0u32.into(), b""); } } }
}
/// A friend's connection, at the host: checks that they know the code, then passes on what is said.
async fn listen(connection: Connection, pass: [u8; 32], serial: u64, said: mpsc::Sender<Heard>) {
    let Ok(Some((mut to, mut from, hello))) = timeout(ANSWER, async { let (to, mut from) = connection.accept_bi().await.ok()?; let hello = talk::read::<Tell>(&mut from).await?; Some((to, from, hello)) }).await else { connection.close(0u32.into(), b""); return };
    let Tell::Hello { version, pass: theirs, name } = hello else { connection.close(0u32.into(), b""); return };
    let right = theirs.iter().zip(pass).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
    if !right || version != talk::VERSION {
        if right { let _ = to.write_all(&talk::pack(&Hear::Over(if version > talk::VERSION { "Your friend's SkewPlay is older than yours. Ask them to update it." } else { "Your friend's SkewPlay is newer than yours. Update it in Settings." }.into()))).await; let _ = to.finish(); let _ = timeout(Duration::from_secs(2), connection.closed()).await; }
        connection.close(0u32.into(), b"");
        return;
    }
    let id = connection.remote_id().to_string();
    let (line, mut lines) = mpsc::channel::<Arc<Vec<u8>>>(64);
    if said.send(Heard::Came { id: id.clone(), name, line, serial, connection: connection.clone() }).await.is_err() { return; }
    let writing = async {
        while let Some(words) = lines.recv().await { if !matches!(timeout(SILENCE, to.write_all(&words)).await, Ok(Ok(()))) { return; } }
        // Nothing more will be said: what was, still arrives.
        let _ = to.finish();
        let _ = timeout(Duration::from_secs(2), connection.closed()).await;
    };
    let reading = async { while let Some(tell) = talk::read::<Tell>(&mut from).await { if said.send(Heard::Said(id.clone(), serial, tell)).await.is_err() { return; } } };
    tokio::select! { _ = writing => {}, _ = reading => {} }
    connection.close(0u32.into(), b"");
    let _ = said.send(Heard::Gone(id, serial)).await;
}

/// The meeting point that answers first, which is the closest.
async fn nearest() -> Option<char> {
    let places = code::places();
    if let [(only, _)] = places.as_slice() { return Some(*only); }
    let client = reqwest::Client::builder().timeout(Duration::from_secs(8)).build().ok()?;
    let (found, mut answers) = mpsc::channel(places.len());
    for (letter, address) in places {
        let (client, found) = (client.clone(), found.clone());
        tokio::spawn(async move { if client.get(format!("{}/ping", address.trim_end_matches('/'))).send().await.is_ok_and(|r| r.status().is_success()) { let _ = found.send(letter).await; } });
    }
    drop(found);
    answers.recv().await
}
