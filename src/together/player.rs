//! What listening together does to this app's player: the host's tells the room what it plays and
//! does what friends ask for; a friend's goes along with the room's.
use super::sync::{Step, Steady};
use super::talk;
use super::{Ask, Code, How, News, Now, Person, Room, Rules};
use crate::model::Track;
use crate::queue::Queue;
use crate::transfer::{self, Side};
use crate::{lyrics, native, spotify, NoticeAction, Sleep, SkewPlay};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Songs of a list that are looked for elsewhere when they can't be played where they are from.
const LOOKED_FOR: usize = 25;
/// Searches at the same time.
const SEARCHES: usize = 3;

/// What is kept from one time to the next.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Kept { pub name: String, pub rules: Rules }
impl Kept {
    fn file() -> std::path::PathBuf { native::data_dir().join("together.json") }
    fn load() -> Self { std::fs::read(Self::file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
    fn save(&self) { let _ = crate::store::write(&Self::file(), &serde_json::to_vec(self).unwrap_or_default()); }
}

/// A song of the room as this app can play it.
#[derive(Clone, Debug, PartialEq)]
enum Find { Looking, Here(Track), Nowhere }
/// What its person was listening to before they joined friends.
struct Before { queue: Queue, song: Option<Track>, position: f64, length: f64 }

#[derive(Default)]
pub(crate) struct Together {
    pub open: bool,
    pub kept: Option<Kept>,
    /// The code being typed, and why the last room is over or was never reached.
    pub code: String,
    pub trouble: String,
    pub copied: Option<Instant>,
    pub room: Option<Joined>,
    before: Option<Before>,
    finds: HashMap<(bool, String), Find>,
    found: Option<(mpsc::Sender<((bool, String), Find)>, mpsc::Receiver<((bool, String), Find)>)>,
    /// What friends asked for, while a song of it is being looked for.
    asks: Vec<(Person, Ask)>,
    /// The next song of a room taken over, while it is being looked for.
    starting: Option<Track>,
    /// The speed given to the player, if it isn't the person's own.
    speed: Option<(f32, f32)>,
}
pub(crate) struct Joined {
    pub room: Room,
    news: mpsc::Receiver<News>,
    pub inside: bool,
    pub lost: bool,
    pub host: bool,
    ticked: Instant,
    since: Instant,
    // The host's side: what was last told.
    told: Now,
    told_at: Instant,
    told_queue: Option<u64>,
    // A friend's side: the song gone along with, and how that goes.
    song: String,
    queue: u64,
    steady: Steady,
    asked: Instant,
    failed: u64,
    gave_up: bool,
    how: How,
    late: Option<Instant>,
}

fn title(t: &Track) -> String { lyrics::clean(t).0 }
fn songs(n: usize) -> String { if n == 1 { "1 song".into() } else { format!("{n} songs") } }
/// Whether Spotify's songs can be played here.
fn on_spotify() -> bool { spotify::auth::signed_in() && spotify::has_key() }

impl Together {
    pub(crate) fn kept(&mut self) -> &mut Kept { self.kept.get_or_insert_with(Kept::load) }
    pub(crate) fn keep(&mut self) { if let Some(k) = &self.kept { k.save(); } }
    /// The song as this app can play it, looked for elsewhere if it has to be. `side`: the music
    /// it has to be from, since Spotify's songs and others can't share a queue.
    fn find(&mut self, song: &Track, side: Option<Side>, ctx: &egui::Context) -> Find {
        let from_spotify = song.is_spotify();
        let here = if from_spotify { on_spotify() } else { !talk::is_file(&song.id) };
        if here && side.is_none_or(|s| (s == Side::Spotify) == from_spotify) { return Find::Here(song.clone()); }
        let side = side.unwrap_or(Side::YouTube);
        if side == Side::Spotify && !on_spotify() || song.title.is_empty() { return Find::Nowhere; }
        let (tell, heard) = self.found.get_or_insert_with(mpsc::channel);
        let (tell, heard): (_, Vec<_>) = (tell.clone(), heard.try_iter().collect());
        for (key, found) in heard { self.finds.insert(key, found); }
        let key = (side == Side::Spotify, song.id.clone());
        if let Some(found) = self.finds.get(&key) { return found.clone(); }
        if self.finds.values().filter(|f| **f == Find::Looking).count() < SEARCHES {
            self.finds.insert(key.clone(), Find::Looking);
            let (song, ctx) = (song.clone(), ctx.clone());
            std::thread::spawn(move || {
                let look = || transfer::same_song(side, &song);
                let found = look().or_else(|_| { std::thread::sleep(Duration::from_secs(2)); look() });
                let _ = tell.send((key, found.ok().flatten().map_or(Find::Nowhere, Find::Here)));
                ctx.request_repaint();
            });
        }
        Find::Looking
    }
    pub(crate) fn speed(&mut self, speed: Option<(f32, f32)>) { if self.speed != speed { self.speed = speed; native::follow(speed); } }
}

impl SkewPlay {
    /// Whether the music is a friend's, whom this app follows.
    pub(crate) fn following(&self) -> bool { self.together.room.as_ref().is_some_and(|j| j.inside && !j.host) }
    /// The room's own music is not to be taken for this person's, and kept for next time.
    pub(crate) fn borrowed(&self) -> bool { self.together.before.is_some() }
    /// Who everyone follows.
    fn leader(&self) -> String { self.together.room.as_ref().and_then(|j| j.room.people().into_iter().find(|p| p.host)).map_or_else(|| "the host".into(), |p| p.name) }

    /// For a friend: asks the room for it, in place of this app's player. `false` when the music
    /// is this person's own to change.
    pub(crate) fn asks(&mut self, ask: Ask) -> bool {
        if !self.following() { return false; }
        let (lost, may) = self.together.room.as_ref().map_or((false, false), |j| (j.lost, j.room.may()));
        if lost { self.show_notice("The connection to your friends is being made again. Try that in a moment.", None); return true; }
        if !may { let name = self.leader(); self.show_notice(&format!("Only {name} changes the music in this room"), None); return true; }
        match &ask {
            Ask::Add(songs_, _) => { let what = if let [one] = songs_.as_slice() { format!("“{}”", title(one)) } else { songs(songs_.len()) }; self.show_notice(&format!("Added {what} for everyone"), Some(NoticeAction::Queue)); }
            Ask::Song(t) => self.show_notice(&format!("Playing “{}” for everyone", title(t)), None),
            Ask::List(l) => self.show_notice(&format!("Playing {} for everyone", songs(l.len())), None),
            Ask::Radio(t) => self.show_notice(&format!("Radio from “{}” for everyone", title(t)), None),
            _ => {}
        }
        if let Some(j) = &self.together.room { j.room.ask(talk::ask(ask)); }
        true
    }
    /// Play and pause by buttons outside the window, which a friend's app has to ask for too.
    pub(crate) fn set_playing(&mut self, on: bool) { if !self.asks(Ask::Play(on)) { native::set_playing(on); } }
    /// Whether the room's music is on, or about to be.
    pub(crate) fn room_plays(&self) -> bool { self.together.room.as_ref().is_some_and(|j| j.room.now().playing) }
    /// A friend picked a song: the one that plays is paused or goes on.
    pub(crate) fn asks_song(&mut self, track: &Track) -> bool {
        if !self.following() { return false; }
        let current = self.queue.current().is_some_and(|t| t.id == track.id) || self.snapshot.current.as_ref().is_some_and(|t| t.id == track.id);
        let on = !self.room_plays();
        self.asks(if current { Ask::Play(on) } else { Ask::Song(track.clone()) })
    }
    /// The order of the queue, and the speed, are the host's.
    pub(crate) fn hosts_own(&mut self, what: &str) -> bool {
        if !self.following() { return false; }
        let name = self.leader();
        self.show_notice(&format!("{name}'s player sets the {what} for everyone"), None);
        true
    }
    /// A friend plays a whole list, from the song at `first`.
    pub(crate) fn asks_list(&mut self, first: usize, shuffle: bool) -> bool {
        if !self.following() { return false; }
        let mut list: Vec<Track> = self.nav.view.songs().iter().skip(if shuffle { 0 } else { first }).filter(|t| !t.is_collection() && self.allowed(t)).cloned().collect();
        if shuffle { use rand::seq::SliceRandom; list.shuffle(&mut rand::thread_rng()); }
        list.truncate(talk::QUEUE);
        !list.is_empty() && self.asks(Ask::List(list))
    }
    /// What a friend did in the queue's list: put a song before or after another, or took one out.
    pub(crate) fn asks_queue(&mut self, to: Option<usize>, remove: Option<usize>) {
        let id = |me: &Self, i: usize| me.queue.tracks.get(i).map(|t| t.id.clone());
        if let Some((from, to)) = to.and_then(|to| self.queue_drag.take().map(|from| (from, to))).filter(|(from, to)| from != to) { if let (Some(a), Some(b)) = (id(self, from), id(self, to)) { self.asks(Ask::Move(a, b)); } }
        if let Some(id) = remove.and_then(|i| id(self, i)) { self.asks(Ask::Remove(id)); }
    }

    /// The name friends see: the one last used, or the account's first name.
    pub(crate) fn together_name(&mut self) -> String {
        let account = self.home_profile.split_whitespace().next().unwrap_or_default().to_owned();
        let kept = self.together.kept();
        if kept.name.is_empty() { kept.name = account; }
        kept.name.clone()
    }
    pub(crate) fn together_enter(&mut self, ctx: &egui::Context, code: Option<Code>) {
        let (name, rules) = (self.together_name(), self.together.kept().rules);
        self.together.keep();
        self.together.trouble.clear();
        // A room is closed for the time it is open, not for good.
        let rules = Rules { closed: false, ..rules };
        let (tell, news) = mpsc::channel();
        let ctx = ctx.clone();
        let hosting = code.is_none();
        let room = Room::enter(code, &name, rules, move |n| { let _ = tell.send(n); ctx.request_repaint(); });
        let now = Instant::now();
        self.together.room = Some(Joined {
            room, news, inside: false, lost: false, host: hosting, ticked: now, since: now, told: Now::default(), told_at: now, told_queue: None,
            song: String::new(), queue: 0, steady: Steady::default(), asked: now, failed: self.snapshot.failed, gave_up: false, how: How::Loading, late: None,
        });
    }
    /// Shows a room that isn't one, for a picture of the app.
    pub(crate) fn together_picture_room(&mut self, room: Room, lost: bool) {
        let (now, host, inside) = (Instant::now(), room.host(), room.inside());
        self.together.room = Some(Joined {
            room, news: mpsc::channel().1, inside, lost, host, ticked: now, since: now, told: Now::default(), told_at: now, told_queue: None,
            song: String::new(), queue: 0, steady: Steady::default(), asked: now, failed: 0, gave_up: false, how: How::Loading, late: None,
        });
    }
    /// Leaves the room, and goes back to this person's own music.
    pub(crate) fn together_leave(&mut self, end: bool) {
        if let Some(j) = &self.together.room { j.room.leave(end); }
        self.room_over("");
    }
    fn room_over(&mut self, why: &str) {
        let Some(joined) = self.together.room.take() else { return };
        self.together.asks.clear();
        self.together.starting = None;
        self.together.speed(None);
        native::shared(false);
        let inside = joined.inside;
        let back = self.together.before.take();
        let own = back.as_ref().is_some_and(|b| !b.queue.tracks.is_empty());
        if let Some(b) = back {
            self.queue = b.queue;
            native::show(b.song, b.position, b.length);
            self.snapshot = native::snapshot();
        }
        let own = if own { " Your own queue is back." } else { "" };
        if !inside { self.together.trouble = why.into(); }
        else if !why.is_empty() { self.together.trouble = why.into(); self.show_notice(&format!("{why}{own}"), None); }
        else if !own.is_empty() { self.show_notice(&format!("You left the room.{own}"), None); }
    }
    pub(crate) fn together_close(&mut self) { if let Some(j) = self.together.room.take() { j.room.close(); } }

    /// Everything about the room that is due. Once a frame, before the queue moves on.
    pub(crate) fn listen_together(&mut self, ctx: &egui::Context) {
        let Some(joined) = &self.together.room else { return };
        // Pictures have a room without a life.
        if self.preview_fixture.is_some() { return; }
        let news: Vec<News> = joined.news.try_iter().collect();
        for n in news { self.room_news(n); }
        let Some(joined) = &mut self.together.room else { return };
        if !joined.inside { return; }
        // The window may only be drawn now and then, but friends need to be kept up with.
        ctx.request_repaint_after(Duration::from_millis(120));
        if joined.ticked.elapsed() < Duration::from_millis(100) { return; }
        joined.ticked = Instant::now();
        self.snapshot = native::snapshot();
        if joined.host { self.lead(ctx) } else { self.follow(ctx) }
    }
    fn room_news(&mut self, news: News) {
        let Some(joined) = &mut self.together.room else { return };
        match news {
            News::In { host } => {
                let (inside, was_host) = (std::mem::replace(&mut joined.inside, true), std::mem::replace(&mut joined.host, host));
                joined.lost = false;
                (joined.told_queue, joined.told) = (None, Now::default());
                if host && inside && !was_host { self.take_over(); }
                if !host && (!inside || was_host) { self.go_along(); }
            }
            News::Lost => joined.lost = true,
            News::Came(name) => self.show_notice(&format!("{name} is listening with you"), None),
            News::Went(name) => self.show_notice(&format!("{name} left the room"), None),
            News::Did(what) => self.show_notice(&what, None),
            News::Asked(who, ask) => if self.together.asks.len() < 50 { self.together.asks.push((who, ask)); },
            News::Changed => joined.ticked = Instant::now() - Duration::from_secs(1),
            News::Over(why) => self.room_over(&why),
        }
    }
    /// From now on the music is a friend's. One's own waits.
    fn go_along(&mut self) {
        if self.together.before.is_none() {
            self.save_session(true);
            let s = &self.snapshot;
            self.together.before = Some(Before { queue: std::mem::take(&mut self.queue), song: s.current.clone().filter(|_| !s.finished), position: self.position(), length: s.duration });
        }
        self.queue = Queue::default();
        self.looped = Default::default();
        self.queue_drag = None;
        if let Some(j) = &mut self.together.room { (j.song, j.queue, j.gave_up, j.how) = (String::new(), 0, false, How::Loading); j.steady = Steady::default(); }
    }
    /// The host went, and everyone follows this app's player from here on.
    fn take_over(&mut self) {
        self.together.speed(Some((self.together.room.as_ref().map_or(1., |j| j.room.now().speed as f32), 1.)));
        // The song as it plays here stands in the queue from now on.
        if let (Some(at), Some(song)) = (self.queue.cursor, self.snapshot.current.clone()) { if let Some(t) = self.queue.tracks.get_mut(at) { *t = song; } }
        self.ended_seen = self.snapshot.ended;
        if self.snapshot.finished { self.skip(1); }
        self.show_notice("Everyone follows your player now", None);
    }

    /// The host's part: what plays, what comes, and what friends want.
    fn lead(&mut self, ctx: &egui::Context) {
        if let Some(track) = self.together.starting.take() { if self.queue.current().is_some_and(|t| t.id == track.id) { self.start(track); } }
        for (who, ask) in std::mem::take(&mut self.together.asks) { self.friend_asks(ctx, who, ask); }
        let delay = self.sound_delay() as f64 / 1000.;
        let (own, place) = (self.own_sound(), self.position());
        let fingerprint = self.queue.fingerprint();
        let s = &self.snapshot;
        // One that follows by itself is made ready while the song before still plays to its end.
        let coming = s.pending.as_ref().filter(|p| s.preparing && !(self.auto_started && s.playing && !s.finished) && s.current.as_ref().is_none_or(|c| c.id != p.id));
        let song = coming.or(s.current.as_ref()).map(talk::song);
        let early = s.playing && coming.is_none() && self.auto_started && self.queue.current().zip(s.current.as_ref()).is_some_and(|(next, now)| next.id != now.id);
        let fingerprint = fingerprint ^ early as u64;
        let Some(j) = &mut self.together.room else { return };
        let moving = coming.is_none() && s.playing && !s.waiting && !s.preparing && !s.finished;
        let now = talk::now(Now {
            playing: s.playing && !s.finished || s.preparing,
            moving,
            position: if coming.is_some() { 0. } else { (place - if moving { delay * s.speed() as f64 } else { 0. }).max(0.) },
            at: j.room.time(),
            speed: s.speed() as f64,
            length: if coming.is_some() || s.duration <= 0. { song.as_ref().map_or(0., crate::presentation::seconds) } else { s.duration },
            song,
        });
        native::shared(j.room.people().len() > 1);
        let same = |a: &Now, b: &Now| (a.song.as_ref().map(|t| &t.id), a.playing, a.moving, a.speed, a.length) == (b.song.as_ref().map(|t| &t.id), b.playing, b.moving, b.speed, b.length);
        let apart = (j.told.place(now.at) - now.position).abs();
        // Small steps of the place only now and then, so that friends aren't sent back and forth.
        if !same(&j.told, &now) || apart > if own { 0.3 } else { 0.6 } || apart > if own { 0.02 } else { 0.2 } && j.told_at.elapsed() > Duration::from_secs(2) {
            j.room.plays(now.clone());
            (j.told, j.told_at) = (now, Instant::now());
        }
        if j.told_queue != Some(fingerprint) {
            j.told_queue = Some(fingerprint);
            let songs: Vec<_> = self.queue.ahead().into_iter().skip(!early as usize).take(talk::QUEUE).collect();
            j.room.queued(songs);
        }
    }
    /// For the host of a room taken over: the queue has songs that only play elsewhere. The one
    /// that is to start is replaced, or waited for. `None` when it can't start yet, or never.
    pub(crate) fn song_to_start(&mut self, track: Track) -> Option<Track> {
        if self.together.room.as_ref().is_none_or(|j| !j.host) || self.preview_fixture.is_some() { return Some(track); }
        let ctx = self.tx.1.clone();
        match self.together.find(&track, None, &ctx) {
            Find::Here(t) => {
                if t.id != track.id { if let Some(place) = self.queue.cursor.and_then(|c| self.queue.tracks.get_mut(c)) { *place = t.clone(); } }
                Some(t)
            }
            Find::Looking => { self.together.starting = Some(track); None }
            Find::Nowhere => {
                self.show_notice(&format!("Skipped “{}”: it can't be played here", title(&track)), None);
                if let Some(at) = self.queue.cursor { self.queue.remove(at); }
                let next = self.queue.advance(false, false)?;
                self.song_to_start(next)
            }
        }
    }
    /// Does what a friend asks for, and tells everyone.
    fn friend_asks(&mut self, ctx: &egui::Context, who: Person, ask: Ask) {
        // Songs that can't be played here are looked for first, and the wish waits for them.
        let replaces = matches!(ask, Ask::List(_) | Ask::Radio(_));
        let side = self.queue.tracks.first().filter(|_| !replaces).map(Side::of);
        let mut looking = false;
        let mut lost = Vec::new();
        let mut fit = |me: &mut Self, t: &Track, side: Option<Side>| {
            if !me.allowed(t) { lost.push(title(t)); return None; }
            match me.together.find(t, side, ctx) { Find::Here(t) => Some(t), Find::Looking => { looking = true; None } Find::Nowhere => { lost.push(title(t)); None } }
        };
        let fitted = match &ask {
            Ask::Song(t) => fit(self, t, side).into_iter().collect::<Vec<_>>(),
            Ask::Radio(t) => fit(self, t, Some(Side::YouTube)).into_iter().collect(),
            Ask::Add(all, _) | Ask::List(all) => {
                let side = side.or_else(|| all.first().map(|t| if t.is_spotify() && on_spotify() { Side::Spotify } else { Side::YouTube }));
                let mut strange = 0;
                all.iter().filter_map(|t| {
                    if side.is_some_and(|s| s != Side::of(t)) || talk::is_file(&t.id) { strange += 1; if strange > LOOKED_FOR { return None; } }
                    fit(self, t, side)
                }).collect()
            }
            _ => Vec::new(),
        };
        if looking { self.together.asks.push((who, ask)); return; }
        let room_id = |t: &Track| talk::song(t).id;
        let at = |me: &Self, id: &str| me.queue.tracks.iter().position(|t| room_id(t) == id);
        let gone = || "wanted a song that isn't in the queue any more".to_owned();
        let missing = || format!("wanted {}, which {} can't play", lost.first().map_or_else(|| "a song".into(), |t| format!("“{t}”")), "the host");
        let did = match ask {
            Ask::Play(on) => {
                if on == (self.snapshot.playing && !self.snapshot.finished) { return; }
                if self.snapshot.current.is_none() && !on { return; }
                if self.snapshot.current.is_some() { native::set_playing(on); } else if self.queue.current().is_some() { let at = self.queue.cursor.unwrap_or(0); self.play_queued(at); } else if let Some(t) = self.featured() { self.play_selection(t); } else { return; }
                if on { "started the music".into() } else { "paused the music".to_owned() }
            }
            Ask::Next(id) => {
                // Two friends, one thought: the song is skipped once.
                let Some(current) = self.queue.current().or(self.snapshot.current.as_ref()).filter(|t| id.is_empty() || room_id(t) == id).cloned() else { return };
                self.skip(1);
                format!("skipped “{}”", title(&current))
            }
            Ask::Previous => { self.snapshot.position = self.position(); self.skip(-1); "went back".into() }
            Ask::Seek(to) => { self.seek(to); format!("went to {}", crate::fmt(to)) }
            Ask::Song(_) => match fitted.into_iter().next() {
                Some(t) => {
                    if let Some(at) = at(self, &room_id(&t)) { self.play_queued(at); } else {
                        if self.queue.tracks.is_empty() { self.queue.seed(vec![t.clone()], &t); } else { self.queue.add(t.clone(), true); self.queue.advance(false, false); }
                        self.picked();
                        self.start(t.clone());
                    }
                    format!("played “{}”", title(&t))
                }
                None => missing(),
            },
            Ask::List(_) => match fitted.first().cloned() {
                Some(first) => { let n = fitted.len(); self.queue.seed(fitted, &first); self.picked(); self.start(first); format!("played {}", songs(n)) }
                None => missing(),
            },
            Ask::Radio(_) => match fitted.into_iter().next() { Some(t) => { let name = title(&t); self.start_radio(t); format!("started a radio from “{name}”") } None => missing() },
            Ask::Add(_, next) => {
                let mut new: Vec<Track> = fitted.into_iter().filter(|t| at(self, &room_id(t)).is_none()).collect();
                let what = match new.as_slice() { [] if !lost.is_empty() => None, [] => Some("a song that is in the queue already".into()), [one] => Some(format!("“{}”", title(one))), all => Some(songs(all.len())) };
                if self.queue.tracks.is_empty() { if let Some(current) = self.snapshot.current.clone() { self.queue.seed(vec![current.clone()], &current); } }
                if next { new.reverse(); for t in new { self.queue.add(t, true); } } else { self.queue.extend(new); }
                native::warm(self.queue.upcoming());
                what.map_or_else(missing, |w| format!("added {w}"))
            }
            Ask::Queued(id) => match at(self, &id) { Some(i) => { let name = title(&self.queue.tracks[i]); self.play_queued(i); format!("played “{name}”") } None => gone() },
            Ask::Remove(id) => match at(self, &id).filter(|i| Some(*i) != self.queue.cursor) { Some(i) => { let name = title(&self.queue.tracks[i]); self.queue.remove(i); format!("took “{name}” off the queue") } None => gone() },
            Ask::Move(id, to) => match (at(self, &id), at(self, &to)) {
                // Someone who sees a shuffled queue moves songs in the order it is heard.
                (Some(from), Some(to)) if from != to => {
                    if self.queue.shuffle { let (id, to) = (self.queue.tracks[from].id.clone(), self.queue.tracks[to].id.clone()); self.unshuffle(); let find = |q: &Queue, id: &str| q.tracks.iter().position(|t| t.id == id); if let (Some(a), Some(b)) = (find(&self.queue, &id), find(&self.queue, &to)) { self.queue.reorder(a, b); } }
                    else { self.queue.reorder(from, to); }
                    format!("moved “{}”", title(self.queue.tracks.iter().find(|t| room_id(t) == id).unwrap_or(&Track::default())))
                }
                _ => return,
            },
        };
        native::warm(self.queue.upcoming());
        self.show_notice(&format!("{} {did}", who.name), None);
        if let Some(j) = &self.together.room { j.room.did(&who.id, &did); }
    }
    fn picked(&mut self) { self.auto_started = false; self.failures = 0; }
    /// Puts the queue in the order it would have played in, and turns shuffling off.
    fn unshuffle(&mut self) {
        let order = self.queue.ahead();
        let Some(first) = order.first().cloned() else { return };
        let repeat = self.queue.repeat;
        self.queue.seed(order, &first);
        (self.queue.shuffle, self.queue.repeat) = (false, repeat);
    }

    /// A friend's part: the room's song at the room's place.
    fn follow(&mut self, ctx: &egui::Context) {
        let Some(j) = &mut self.together.room else { return };
        let now = j.room.now();
        let version = j.room.queue_version();
        let id = now.song.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        if version != j.queue || self.queue.current().map(|t| t.id.as_str()).unwrap_or_default() != id {
            j.queue = version;
            let next = j.room.queue().1;
            self.queue = Queue::default();
            if let Some(song) = &now.song { let mut all = vec![song.clone()]; all.extend(next); self.queue.seed(all, song); }
        }
        // The next song is looked for, and made ready, while this one plays.
        if let Some(next) = self.queue.tracks.get(1).cloned().filter(|t| self.allowed(t)) {
            if let Find::Here(t) = self.together.find(&next, None, ctx) { if self.last_prefetch != t.id && !self.snapshot.preparing { native::warm(vec![t.clone()]); self.last_prefetch = t.id; } }
        }
        let how = self.keep_up(ctx, &now);
        let Some(j) = &mut self.together.room else { return };
        // Only what lasts is told.
        let late = if how == How::Hearing { j.late = None; false } else { j.late.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(700) };
        if how != j.how && (how == How::Hearing || how == How::Without || late) { j.how = how; j.room.how(how); }
    }
    fn keep_up(&mut self, ctx: &egui::Context, now: &Now) -> How {
        let quiet = |me: &Self| if me.snapshot.playing || me.snapshot.preparing { native::set_playing(false); };
        let Some(song) = now.song.clone() else { quiet(self); return How::Hearing };
        let fresh = self.together.room.as_ref().is_some_and(|j| j.song != song.id);
        if fresh && self.sleep == Some(Sleep::EndOfSong) && self.together.room.as_ref().is_some_and(|j| !j.song.is_empty()) {
            self.sleep = None;
            self.together_leave(false);
            return How::Hearing;
        }
        if !self.allowed(&song) {
            quiet(self);
            if fresh { if let Some(j) = &mut self.together.room { j.song = song.id.clone(); } self.show_notice(&format!("“{}” is marked explicit, so it stays silent here", title(&song)), None); }
            return How::Without;
        }
        let track = match self.together.find(&song, None, ctx) {
            Find::Here(t) => t,
            Find::Looking => { if fresh { quiet(self); } return How::Loading; }
            Find::Nowhere => {
                quiet(self);
                if fresh { if let Some(j) = &mut self.together.room { j.song = song.id.clone(); } self.show_notice(&format!("“{}” can't be played here. You'll be back with the next song.", title(&song)), None); }
                return How::Without;
            }
        };
        let (delay, own) = (self.sound_delay() as f64 / 1000., self.own_sound());
        let Some(j) = &mut self.together.room else { return How::Loading };
        if j.lost && fresh { return How::Loading; }
        let trim = if own { j.steady.trim() } else { 1. };
        self.together.speed(Some((now.speed as f32, trim)));
        let Some(j) = &mut self.together.room else { return How::Loading };
        let s = &self.snapshot;
        let time = j.since.elapsed().as_secs_f64();
        let begin = |j: &mut Joined| {
            if track.is_spotify() { spotify::plan(vec![track.clone()], false, false); }
            native::play_at(track.clone(), Box::new(j.room.place(delay + j.steady.lead().min(0.3))));
            j.steady.moved(time);
            j.asked = Instant::now();
        };
        if fresh {
            (j.song, j.gave_up, j.failed) = (song.id.clone(), false, s.failed);
            begin(j);
            return How::Loading;
        }
        if j.gave_up { quiet(self); return How::Without; }
        if s.failed != j.failed {
            (j.failed, j.gave_up) = (s.failed, true);
            self.show_notice(&format!("“{}” couldn't be played here. You'll be back with the next song.", title(&song)), None);
            return How::Without;
        }
        // The player needs a moment to do what it was told.
        if j.asked.elapsed() < Duration::from_millis(250) { return j.how; }
        let mine = s.current.as_ref().is_some_and(|t| t.id == track.id);
        if s.preparing {
            // The song before doesn't play on into the one the others hear.
            if own && now.moving && s.playing && !mine && j.asked.elapsed() > Duration::from_secs(1) { native::set_playing(false); }
            return How::Loading;
        }
        if !mine { if j.asked.elapsed() > Duration::from_secs(3) { begin(j); } return How::Loading; }
        let place = now.place(j.room.time());
        let to = place + if now.moving { delay * now.speed } else { 0. };
        let off = self.snapshot.now() - to;
        let end = if s.duration > 0. { s.duration } else { now.length };
        // This one may be a little shorter than the room's.
        let over = end > 0. && to > end - 0.4;
        if now.moving && !s.playing {
            if over { return How::Hearing; }
            if s.finished { begin(j); return How::Loading; }
            if off.abs() > 0.03 { native::seek(to + j.steady.lead().min(0.3)); }
            native::set_playing(true);
            j.steady.moved(time);
            j.asked = Instant::now();
            return How::Hearing;
        }
        if !now.moving {
            if s.playing { native::set_playing(false); j.asked = Instant::now(); }
            else if off.abs() > 0.25 && !s.finished && !over { native::seek(to); j.asked = Instant::now(); }
            return How::Hearing;
        }
        if s.waiting { j.steady.moved(time - 0.5); return How::Loading; }
        if over { return How::Hearing; }
        match j.steady.step(time, off, own) {
            Step::Stay => {}
            Step::Speed(trim) => self.together.speed(Some((now.speed as f32, trim))),
            Step::Jump(lead) => {
                native::seek(to + lead * now.speed);
                j.steady.moved(time);
                j.asked = Instant::now();
                self.together.speed(Some((now.speed as f32, 1.)));
            }
        }
        How::Hearing
    }
}
