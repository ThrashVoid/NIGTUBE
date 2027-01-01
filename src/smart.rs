//! Playlists that fill themselves: each is a rule about mood, speed and how often songs are
//! played, and holds the songs that fit it at the moment. The songs are those the person has on
//! this computer, has listened to, or likes.
use crate::{feel::{self, Feel, Mood}, files, hold::Hold, lyrics, model::{Recent, Track}, presentation, stats};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::{Arc, Mutex}};

/// The slowest and fastest speed a rule can ask for.
pub const SLOW: f32 = 60.;
pub const FAST: f32 = 190.;
const DAY: i64 = 86_400;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Plays { #[default] Any, Most, Forgotten, Never }
impl Plays {
    pub const ALL: [Plays; 4] = [Plays::Any, Plays::Most, Plays::Forgotten, Plays::Never];
    pub fn name(self) -> &'static str { match self { Self::Any => "Any plays", Self::Most => "Most played", Self::Forgotten => "Forgotten", Self::Never => "Never played" } }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place { #[default] All, Here, Online }
impl Place {
    pub const ALL: [Place; 3] = [Place::All, Place::Here, Place::Online];
    pub fn name(self) -> &'static str { match self { Self::All => "All my music", Self::Here => "On this PC", Self::Online => "Streamed" } }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order { #[default] Best, Mix, Most, Speed }
impl Order {
    pub const ALL: [Order; 4] = [Order::Best, Order::Mix, Order::Most, Order::Speed];
    pub fn name(self) -> &'static str { match self { Self::Best => "Best match first", Self::Mix => "A new mix each day", Self::Most => "Most played first", Self::Speed => "Slow to fast" } }
}
/// How many songs a list can hold; 0 is all of them.
pub const SIZES: [usize; 4] = [25, 50, 100, 0];

/// A rule and its name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    pub id: u64,
    pub name: String,
    pub mood: Option<Mood>,
    /// Beats a minute from and to; at both ends of the scale, any speed fits.
    pub slow: f32,
    pub fast: f32,
    pub plays: Plays,
    /// For the most played: within so many days, 0 for ever. For the forgotten: not heard for so many.
    pub days: u32,
    pub place: Place,
    pub order: Order,
    pub size: usize,
    /// Songs the person took out, by `key`.
    pub out: Vec<String>,
    /// Which of the ready-made ones it is.
    pub ready: String,
}
impl Default for List {
    fn default() -> Self { Self { id: 0, name: String::new(), mood: None, slow: SLOW, fast: FAST, plays: Plays::Any, days: 30, place: Place::All, order: Order::Best, size: 50, out: Vec::new(), ready: String::new() } }
}
impl List {
    pub fn any_speed(&self) -> bool { self.slow <= SLOW && self.fast >= FAST }
    fn speed(&self) -> Option<String> {
        if self.any_speed() { return None; }
        Some(if self.slow <= SLOW { format!("up to {:.0} BPM", self.fast) } else if self.fast >= FAST { format!("from {:.0} BPM", self.slow) } else { format!("{:.0} to {:.0} BPM", self.slow, self.fast) })
    }
    fn times(&self) -> Option<String> {
        Some(match self.plays {
            Plays::Any => return None,
            Plays::Most => match self.days { 0 => "most played ever".into(), 365 => "most played this past year".into(), d => format!("most played in {d} days") },
            Plays::Forgotten => match self.days { 365 => "not heard for a year".into(), d => format!("not heard for {d} days") },
            Plays::Never => "not played yet".into(),
        })
    }
    /// The rule in words: "Calm · up to 90 BPM".
    pub fn words(&self) -> String {
        let place = (self.place != Place::All).then(|| self.place.name().to_lowercase().replace("pc", "PC"));
        let all: Vec<String> = [self.mood.map(|m| m.name().to_lowercase()), self.speed(), self.times(), place].into_iter().flatten().collect();
        let all = if all.is_empty() { "all my music".into() } else { all.join(" · ") };
        all[..1].to_uppercase() + &all[1..]
    }
}
/// The lists everyone starts with.
pub fn ready() -> Vec<List> {
    let list = |ready: &str, name: &str| List { ready: ready.into(), name: name.into(), ..Default::default() };
    let mood = |ready: &str, name: &str, mood| List { mood: Some(mood), order: Order::Mix, ..list(ready, name) };
    vec![
        List { plays: Plays::Most, days: 30, size: 25, ..list("repeat", "On repeat") },
        List { plays: Plays::Forgotten, days: 90, ..list("forgotten", "Forgotten favorites") },
        mood("happy", "Good mood", Mood::Happy),
        mood("intense", "Full power", Mood::Intense),
        mood("calm", "Wind down", Mood::Calm),
        mood("moody", "Rainy day", Mood::Moody),
        List { slow: 150., fast: 180., order: Order::Mix, ..list("run", "Running pace") },
        List { plays: Plays::Never, order: Order::Mix, ..list("never", "Never played") },
    ]
}

/// A song that lists can hold, with what is known about it.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub track: Track,
    pub feel: Option<Feel>,
    /// When it was played, in Unix seconds.
    pub plays: Vec<i64>,
    /// When it was last heard at all, 0 if never.
    pub last: i64,
    /// On this computer.
    pub here: bool,
    /// Its energy and gladness, measured half by themselves and half against the other songs.
    #[serde(skip)]
    spot: Option<Feel>,
}
/// One name for a song, whichever service it comes from.
pub fn key(track: &Track) -> String { format!("{}\n{}", lyrics::clean(track).0.to_lowercase(), presentation::artist(track).to_lowercase()) }

/// What songs there are besides the listening stats.
#[derive(Clone, Default)]
pub struct Sources { pub files: Arc<Vec<files::Song>>, pub saved: Vec<Track>, pub recent: Vec<Recent>, pub liked: Arc<Vec<Track>> }
/// Brings all songs together. Reads files, so not for the UI thread.
pub fn gather(from: &Sources) -> Vec<Known> {
    let listens: Vec<_> = stats::years().into_iter().flat_map(stats::read).collect();
    together(from, &listens, &feel::all())
}
fn together(from: &Sources, listens: &[stats::Listen], feels: &HashMap<String, Feel>) -> Vec<Known> {
    let mut all: Vec<(u8, Known)> = Vec::new();
    let (mut places, mut keys) = (HashMap::<String, usize>::new(), HashMap::<String, String>::new());
    // The best copy plays: a file first, then a download, then YouTube Music, then Spotify.
    let mut add = |track: &Track, rank: u8, then: &dyn Fn(&mut Known)| {
        if track.id.is_empty() || track.is_collection() { return; }
        let key = keys.entry(track.id.clone()).or_insert_with(|| key(track)).clone();
        let at = *places.entry(key).or_insert_with(|| { all.push((rank, Known { track: track.clone(), ..Default::default() })); all.len() - 1 });
        let (old, song) = &mut all[at];
        if rank < *old { *old = rank; song.track = track.clone(); }
        if rank < 2 { song.here = true; }
        if let Some(feel) = feels.get(&track.id).filter(|f| f.secs > 0. && song.feel.is_none_or(|old| old.secs < f.secs)) { song.feel = Some(*feel); }
        then(song);
    };
    let online = |t: &Track| if t.id.starts_with("file:") { 9 } else if t.is_spotify() { 4 } else { 3 };
    for song in from.files.iter() { add(&song.track, 0, &|_| {}); }
    for track in &from.saved { add(track, 1, &|_| {}); }
    // A file that isn't there any more can't be played, but its plays still count for a copy.
    for listen in listens { add(&listen.track, online(&listen.track), &|s| { s.last = s.last.max(listen.at); if listen.play { s.plays.push(listen.at); } }); }
    for recent in &from.recent { add(&recent.track, online(&recent.track), &|s| s.last = s.last.max(recent.played_at as i64)); }
    for track in from.liked.iter() { add(track, online(track), &|_| {}); }
    let mut all: Vec<Known> = all.into_iter().filter(|(rank, _)| *rank < 9).map(|(_, s)| s).collect();
    place(&mut all);
    all
}
/// Measures the songs against each other, once there are enough to compare.
pub fn place(all: &mut [Known]) {
    let sorted = |of: fn(&Feel) -> f32| { let mut v: Vec<f32> = all.iter().filter_map(|s| s.feel.as_ref().map(of)).collect(); v.sort_by(f32::total_cmp); v };
    let (energy, glad) = (sorted(|f| f.energy), sorted(|f| f.glad));
    let weight = ((energy.len() as f32 - 20.) / 60.).clamp(0., 0.5);
    let blend = |all: &[f32], v: f32| {
        let rank = (all.partition_point(|x| *x < v) + all.partition_point(|x| *x <= v)) as f32 / 2. / all.len().max(1) as f32;
        v + (rank - v) * weight
    };
    for song in all { song.spot = song.feel.map(|f| Feel { energy: blend(&energy, f.energy), glad: blend(&glad, f.glad), ..f }); }
}

/// The songs that fit a rule, at most as many as it holds, and how many fit in all.
pub fn pick(list: &List, all: &[Known], now: i64, allowed: impl Fn(&Track) -> bool) -> (Vec<Track>, usize) {
    let out: HashSet<&str> = list.out.iter().map(String::as_str).collect();
    let since = now - list.days as i64 * DAY;
    let played = |s: &Known| if list.plays == Plays::Most && list.days > 0 { s.plays.iter().filter(|at| **at >= since).count() } else { s.plays.len() };
    let fits = |s: &&Known| {
        (match list.place { Place::All => true, Place::Here => s.here, Place::Online => !s.here })
            && list.mood.is_none_or(|m| s.spot.is_some_and(|f| f.mood() == m))
            && (list.any_speed() || s.feel.is_some_and(|f| f.bpm > 0. && f.bpm.round() >= list.slow && f.bpm.round() <= list.fast))
            && match list.plays {
                Plays::Any => true,
                Plays::Most => played(s) >= 2,
                Plays::Forgotten => s.plays.len() >= 3 && s.last < since,
                Plays::Never => s.plays.is_empty() && s.last == 0,
            }
            && allowed(&s.track) && (out.is_empty() || !out.contains(key(&s.track).as_str()))
    };
    let mut found: Vec<(u64, &Known)> = all.iter().filter(fits).map(|s| (chance(&s.track.id, list.id, now.div_euclid(DAY)), s)).collect();
    let many = |a: &Known, b: &Known| played(b).cmp(&played(a)).then(b.last.cmp(&a.last)).then_with(|| a.track.id.cmp(&b.track.id));
    let mood = |s: &Known| list.mood.and_then(|m| s.spot.map(|f| f.fits(m))).unwrap_or(0.);
    match list.order {
        Order::Mix => found.sort_by_key(|(chance, _)| *chance),
        Order::Most => found.sort_by(|a, b| many(a.1, b.1)),
        Order::Speed => found.sort_by(|a, b| { let bpm = |s: &Known| s.feel.map_or(f32::MAX, |f| if f.bpm > 0. { f.bpm } else { f32::MAX }); bpm(a.1).total_cmp(&bpm(b.1)).then_with(|| many(a.1, b.1)) }),
        Order::Best => found.sort_by(|a, b| mood(b.1).total_cmp(&mood(a.1)).then_with(|| many(a.1, b.1))),
    }
    let count = found.len();
    if list.size > 0 { found.truncate(list.size); }
    if list.order == Order::Mix { spread(&mut found); }
    (found.into_iter().map(|(_, s)| s.track.clone()).collect(), count)
}
/// A number that is the same all day for a song in a list, and another one tomorrow.
fn chance(id: &str, list: u64, day: i64) -> u64 {
    let h = id.bytes().fold(0xcbf2_9ce4_8422_2325u64 ^ list.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (day as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93), |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let h = (h ^ h >> 33).wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^ h >> 33
}
/// Keeps songs of one artist apart where others can stand between them.
fn spread(songs: &mut [(u64, &Known)]) {
    let names: HashMap<String, String> = songs.iter().map(|(_, s)| (s.track.id.clone(), presentation::artist(&s.track).to_lowercase())).collect();
    for i in 1..songs.len() {
        let last = &names[&songs[i - 1].1.track.id];
        if let Some(j) = (i..songs.len()).find(|j| names[&songs[*j].1.track.id] != *last) { songs[i..=j].rotate_right(1); }
    }
}

/// The lists as they are kept.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Book { pub lists: Vec<List>, last: u64 }
fn file() -> PathBuf { crate::native::data_dir().join("smart-playlists.json") }
impl Book {
    pub fn load() -> Self {
        let book: Option<Self> = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok());
        match book { Some(book) => book, None => Self::new() }
    }
    pub fn new() -> Self { let mut book = Self::default(); book.restore(); book }
    /// Brings back the ready-made lists that were deleted.
    pub fn restore(&mut self) { for list in ready() { if !self.lists.iter().any(|l| l.ready == list.ready) { self.put(list); } } }
    pub fn lacks_ready(&self) -> bool { ready().iter().any(|r| !self.lists.iter().any(|l| l.ready == r.ready)) }
    /// Adds a list, or changes the one with its id. Returns the id.
    pub fn put(&mut self, mut list: List) -> u64 {
        if let Some(old) = self.lists.iter_mut().find(|l| l.id == list.id && list.id != 0) { let id = list.id; *old = list; return id; }
        self.last = self.last.max(self.lists.iter().map(|l| l.id).max().unwrap_or(0)) + 1;
        list.id = self.last;
        self.lists.push(list);
        self.last
    }
    pub fn remove(&mut self, id: u64) { self.lists.retain(|l| l.id != id); }
    pub fn get(&self, id: u64) -> Option<&List> { self.lists.iter().find(|l| l.id == id) }
    /// Writes the lists down on another thread, always the newest last.
    pub fn save(&self) {
        static WAITING: Mutex<Option<Book>> = Mutex::new(None);
        static WRITING: Mutex<()> = Mutex::new(());
        *WAITING.hold() = Some(self.clone());
        std::thread::spawn(|| {
            let _one = WRITING.hold();
            let Some(book) = WAITING.hold().take() else { return };
            if let Ok(bytes) = serde_json::to_vec_pretty(&book) { let _ = crate::store::write(&file(), &bytes); }
        });
    }
}

/// The account's liked songs, asked for once a day, so that those never played turn up too.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Liked { at: i64, account: String, tracks: Vec<Track> }
/// Without an account (`None`), what was kept of an earlier one goes.
pub fn liked(account: Option<&str>) -> Arc<Vec<Track>> {
    let file = crate::native::data_dir().join("liked-songs.json");
    let Some(account) = account else { let _ = std::fs::remove_file(&file); return Default::default() };
    let kept: Liked = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let now = stats::now().0;
    if kept.account == account && (0..DAY).contains(&(now - kept.at)) { return Arc::new(kept.tracks); }
    let Ok(page) = crate::native::collection("VLLM") else { return if kept.account == account { Arc::new(kept.tracks) } else { Default::default() } };
    let (mut tracks, mut next) = (page.tracks, page.more);
    // No more than anyone has, should the list go in a circle.
    for _ in 0..100 {
        let Some(token) = next.take() else { break };
        let Ok(more) = crate::music::more(&token, false) else { break };
        tracks.extend(more.tracks);
        next = more.more.filter(|t| *t != token);
    }
    tracks.retain(|t| !t.is_collection());
    let liked = Liked { at: now, account: account.to_owned(), tracks };
    if let Ok(bytes) = serde_json::to_vec(&liked) { let _ = crate::store::write(&file, &bytes); }
    Arc::new(liked.tracks)
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_800_000_000;
    fn song(id: &str, artist: &str) -> Track { Track { id: id.into(), title: format!("Title {id}"), artist: artist.into(), ..Default::default() } }
    fn known(id: &str, artist: &str, feel: (f32, f32, f32), plays: &[i64]) -> Known {
        let plays: Vec<i64> = plays.iter().map(|d| NOW - d * DAY).collect();
        Known { track: song(id, artist), feel: Some(Feel { bpm: feel.0, energy: feel.1, glad: feel.2, secs: 60. }), last: plays.iter().copied().max().unwrap_or(0), plays, ..Default::default() }
    }
    fn ids(list: &List, all: &[Known]) -> Vec<String> { pick(list, all, NOW, |_| true).0.into_iter().map(|t| t.id).collect() }
    fn pool() -> Vec<Known> {
        let mut all = vec![
            known("glad", "A", (124., 0.8, 0.8), &[1, 2, 3, 200]),
            known("wild", "B", (168., 0.9, 0.2), &[40, 50]),
            known("still", "C", (72., 0.2, 0.7), &[120, 130, 140]),
            known("dark", "A", (0., 0.2, 0.2), &[]),
        ];
        all.push(Known { track: song("unheard", "D"), here: true, ..Default::default() });
        place(&mut all);
        all
    }
    #[test]
    fn moods_and_speeds_find_their_songs() {
        let all = pool();
        for (mood, id) in Mood::ALL.into_iter().zip(["glad", "wild", "still", "dark"]) { assert_eq!(ids(&List { mood: Some(mood), ..Default::default() }, &all), [id]); }
        assert_eq!(ids(&List { slow: 120., order: Order::Speed, ..Default::default() }, &all), ["glad", "wild"]);
        // Without a beat or unheard, a song fits no speed, but still a list of everything.
        assert_eq!(ids(&List { fast: 100., ..Default::default() }, &all), ["still"]);
        assert_eq!(ids(&List::default(), &all).len(), 5);
        assert_eq!(ids(&List { place: Place::Here, ..Default::default() }, &all), ["unheard"]);
    }
    #[test]
    fn plays_are_counted_in_their_time() {
        let all = pool();
        assert_eq!(ids(&List { plays: Plays::Most, days: 30, ..Default::default() }, &all), ["glad"]);
        assert_eq!(ids(&List { plays: Plays::Most, days: 0, ..Default::default() }, &all), ["glad", "still", "wild"]);
        assert_eq!(ids(&List { plays: Plays::Forgotten, days: 90, ..Default::default() }, &all), ["still"]);
        let mut never = ids(&List { plays: Plays::Never, ..Default::default() }, &all);
        never.sort();
        assert_eq!(never, ["dark", "unheard"]);
    }
    #[test]
    fn a_mix_changes_each_day_and_keeps_artists_apart() {
        let mut all: Vec<Known> = (0..40).map(|i| known(&format!("s{i}"), if i % 2 == 0 { "Even" } else { "Odd" }, (100., 0.5, 0.5), &[])).collect();
        place(&mut all);
        let list = List { id: 3, order: Order::Mix, size: 0, ..Default::default() };
        let (today, count) = pick(&list, &all, NOW, |_| true);
        assert_eq!((today.len(), count), (40, 40));
        assert_eq!(today, pick(&list, &all, NOW, |_| true).0);
        assert_ne!(today, pick(&list, &all, NOW + DAY, |_| true).0);
        assert!(today.windows(2).filter(|w| w[0].artist == w[1].artist).count() < 8);
        assert_eq!(pick(&List { size: 25, ..list }, &all, NOW, |_| true), (pick(&List { size: 25, id: 3, order: Order::Mix, ..Default::default() }, &all, NOW, |_| true).0, 40));
    }
    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn one_song_from_two_places_is_one_song() {
        let file = Track { id: "file:/a.mp3".into(), ..song("x", "A") };
        let gone = Track { id: "file:/gone.mp3".into(), title: "Gone".into(), ..song("y", "B") };
        let mut owned = files::Song::default();
        owned.track = file;
        let from = Sources { files: Arc::new(vec![owned]), liked: Arc::new(vec![song("x", "A"), song("z", "C")]), ..Default::default() };
        let listen = |track: &Track, at| stats::Listen { at, play: true, track: track.clone(), ..Default::default() };
        let feels = HashMap::from([("x".to_owned(), Feel { bpm: 99., secs: 60., ..Default::default() })]);
        let all = together(&from, &[listen(&song("x", "A"), 5), listen(&song("x", "A"), 9), listen(&gone, 7)], &feels);
        assert_eq!(all.iter().map(|s| s.track.id.as_str()).collect::<Vec<_>>(), ["file:/a.mp3", "z"]);
        assert_eq!((all[0].plays.len(), all[0].last, all[0].here, all[0].feel.map(|f| f.bpm)), (2, 9, true, Some(99.)));
    }
    #[test]
    fn what_was_taken_out_stays_out() {
        let all = pool();
        let list = List { out: vec![key(&all[0].track)], ..Default::default() };
        assert!(!ids(&list, &all).contains(&"glad".to_owned()));
        assert_eq!(pick(&List::default(), &all, NOW, |t| t.id == "wild").0.len(), 1, "explicit songs can be kept away");
    }
    #[test]
    fn ready_made_lists_come_back_and_ids_stay_unique() {
        let mut book = Book::new();
        let first = book.lists[0].id;
        let mine = book.put(List { name: "Mine".into(), ..Default::default() });
        book.remove(mine);
        assert_ne!(book.put(List::default()), mine, "a page that still shows the old one must not turn into another");
        book.remove(first);
        assert!(book.lacks_ready());
        book.restore();
        assert!(!book.lacks_ready() && book.lists.iter().map(|l| l.id).collect::<HashSet<_>>().len() == book.lists.len());
        let text = serde_json::to_string(&book).unwrap();
        assert_eq!(serde_json::from_str::<Book>(&text).unwrap().lists, book.lists);
    }
    #[test]
    fn a_rule_says_what_it_is() {
        assert_eq!(List::default().words(), "All my music");
        assert_eq!(List { mood: Some(Mood::Calm), fast: 90., place: Place::Here, ..Default::default() }.words(), "Calm · up to 90 BPM · on this PC");
        assert_eq!(ready()[0].words(), "Most played in 30 days");
    }
}
