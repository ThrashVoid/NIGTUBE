//! Moving a playlist from Spotify to YouTube Music, or back: its songs are looked up on the other
//! side, the person checks the ones that are in doubt, and a new private playlist is made of them.
//! The playlist it came from is only read. Spotify's rules let an app move a person's own
//! playlists and likes, so nobody else's are offered.
//!
//! One move at a time, off the UI thread. It goes on while its window is closed, and after a
//! problem from where it was.
use crate::{hold::Hold, model::Track, music, presentation, spotify};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::sync::{atomic::{AtomicU64, Ordering::SeqCst}, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side { #[default] Spotify, YouTube }
impl Side {
    pub fn name(self) -> &'static str { match self { Side::Spotify => "Spotify", Side::YouTube => "YouTube Music" } }
    pub fn other(self) -> Self { match self { Side::Spotify => Side::YouTube, Side::YouTube => Side::Spotify } }
    /// The side a playlist is on.
    pub fn of(list: &Track) -> Self { if list.is_spotify() { Side::Spotify } else { Side::YouTube } }
    pub fn ready(self) -> bool { match self { Side::Spotify => spotify::auth::signed_in(), Side::YouTube => music::has_browser_session() } }
    /// Songs added in one request.
    fn part(self) -> usize { match self { Side::Spotify => 100, Side::YouTube => 50 } }
}

/// What the account likes, which is a playlist on both sides in all but name.
const LIKED: [&str; 2] = ["browse:spotify:liked", "browse:VLLM"];
/// The playlists that can be moved from `side`: the person's own, and their likes.
pub fn lists(side: Side) -> Result<Vec<Track>, String> {
    let liked = |id: &str| Track { id: id.into(), title: "Liked songs".into(), artist: format!("From {}", side.name()), ..Default::default() };
    Ok(match side {
        Side::Spotify => std::iter::once(liked(LIKED[0])).chain(spotify::web::playlists_by_me()?).collect(),
        Side::YouTube => {
            // "VLPL…" are playlists people made; the others fill themselves.
            let mut page = music::playlists()?;
            let mut lists = vec![liked(LIKED[1])];
            loop {
                lists.extend(page.tracks.into_iter().filter(|t| t.id.starts_with("browse:VLPL")));
                match page.more { Some(token) if lists.len() < 1000 => page = music::more(&token, false)?, _ => break }
            }
            lists
        }
    })
}

/// What went wrong, and for how many seconds the service wants to be left alone.
#[derive(Debug, Clone, PartialEq)]
pub struct Trouble { pub message: String, pub wait: u64 }
impl From<String> for Trouble { fn from(message: String) -> Self { Self { message, wait: 0 } } }
impl From<spotify::web::Refused> for Trouble { fn from(e: spotify::web::Refused) -> Self { Self { message: e.message, wait: e.wait } } }
type Result2<T> = Result<T, Trouble>;

/// What a move asks of a service. The tests have services of their own.
trait Service: Send + Sync {
    /// A playlist's songs, and how many entries of it can't be moved.
    fn songs(&self, list: &str) -> Result2<(Vec<Track>, usize)>;
    fn find(&self, words: &str) -> Result2<Vec<Track>>;
    fn create(&self, name: &str) -> Result2<String>;
    fn add(&self, list: &str, songs: &[String]) -> Result2<()>;
    /// How many songs are in a playlist that was made here, if that can be known.
    fn count(&self, list: &str) -> Result2<Option<usize>>;
    /// Searches at once, and the rest between two of them.
    fn pace(&self) -> (usize, Duration);
}
struct Spotify;
impl Service for Spotify {
    fn songs(&self, list: &str) -> Result2<(Vec<Track>, usize)> { Ok(spotify::web::all_songs(Some(list).filter(|l| *l != LIKED[0]))?) }
    fn find(&self, words: &str) -> Result2<Vec<Track>> { Ok(spotify::web::find_songs(words)?) }
    fn create(&self, name: &str) -> Result2<String> { Ok(spotify::web::create_playlist(name, &[])?) }
    fn add(&self, list: &str, songs: &[String]) -> Result2<()> { Ok(spotify::web::add_songs(list, songs)?) }
    fn count(&self, list: &str) -> Result2<Option<usize>> { Ok(Some(spotify::web::count(list)?)) }
    fn pace(&self) -> (usize, Duration) { (1, Duration::from_millis(150)) }
}
struct YouTube;
impl Service for YouTube {
    fn songs(&self, list: &str) -> Result2<(Vec<Track>, usize)> {
        let mut page = music::browse(list.trim_start_matches("browse:"))?;
        let (mut songs, mut lost) = (Vec::new(), 0);
        loop {
            for t in page.tracks { if crate::downloadable(&t) { songs.push(t) } else { lost += 1 } }
            match page.more.take() { Some(token) => page = music::more(&token, false)?, None => return Ok((songs, lost)) }
        }
    }
    fn find(&self, words: &str) -> Result2<Vec<Track>> { Ok(music::search(words, crate::model::Kind::Songs)?.tracks.into_iter().filter(crate::downloadable).collect()) }
    fn create(&self, name: &str) -> Result2<String> { Ok(music::create_playlist(name, &[])?) }
    fn add(&self, list: &str, songs: &[String]) -> Result2<()> { Ok(music::add_to_playlist(list, songs)?) }
    // It leaves out songs that are there already, so adding them again does no harm.
    fn count(&self, _: &str) -> Result2<Option<usize>> { Ok(None) }
    fn pace(&self) -> (usize, Duration) { (3, Duration::from_millis(50)) }
}
fn service(side: Side) -> &'static dyn Service { match side { Side::Spotify => &Spotify, Side::YouTube => &YouTube } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Stage { #[default] Reading, Matching, Check, Saving, Done }

/// A song and what stands for it on the other side.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pair {
    pub song: Track,
    pub found: Option<Track>,
    /// Nothing speaks against it being the same recording.
    pub sure: bool,
    /// Goes into the new playlist.
    pub take: bool,
    looked: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub from: Track,
    pub to: Side,
    pub name: String,
    pub stage: Stage,
    pub songs: Vec<Pair>,
    /// Entries that can't be moved: files of the person's own, podcasts, songs that are gone.
    pub lost: usize,
    /// The new playlist, once it is made, and how many songs are in it.
    made: Option<String>,
    pub added: usize,
    /// What stopped it. `go` carries on.
    pub error: String,
    /// Why it stands still for a moment.
    pub waiting: String,
}
impl Job {
    pub fn looked(&self) -> usize { self.songs.iter().filter(|p| p.looked).count() }
    pub fn working(&self) -> bool { self.error.is_empty() && matches!(self.stage, Stage::Reading | Stage::Matching | Stage::Saving) }
    /// What goes into the new playlist, in order. YouTube Music takes a song only once.
    pub fn ids(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.songs.iter().filter(|p| p.take).filter_map(|p| Some(p.found.as_ref()?.id.clone())).filter(|id| self.to == Side::Spotify || seen.insert(id.clone())).collect()
    }
    /// The page of the new playlist.
    pub fn result(&self) -> Option<Track> {
        let id = self.made.as_ref()?;
        Some(Track { id: match self.to { Side::Spotify => format!("browse:{id}"), Side::YouTube => format!("browse:VL{id}") }, title: self.name.clone(), ..Default::default() })
    }
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
/// Counts moves and their continuations: work that belongs to an older one ends.
static RUN: AtomicU64 = AtomicU64::new(0);

pub fn job() -> MutexGuard<'static, Option<Job>> { JOB.hold() }
/// Ends whatever is under way and forgets it. A playlist that was made stays.
pub fn clear() { RUN.fetch_add(1, SeqCst); *job() = None; }

/// Starts to look up the songs of `from` on the other side.
pub fn start(from: Track, wake: impl Fn() + Send + Sync + 'static) {
    let to = Side::of(&from).other();
    RUN.fetch_add(1, SeqCst);
    *job() = Some(Job { name: from.title.clone(), from, to, ..Default::default() });
    go(wake);
}
/// Makes the playlist, once the songs are checked.
pub fn save(wake: impl Fn() + Send + Sync + 'static) {
    if let Some(job) = job().as_mut().filter(|j| j.stage == Stage::Check) { job.stage = Stage::Saving; }
    go(wake);
}
/// Carries on from where the move is.
pub fn go(wake: impl Fn() + Send + Sync + 'static) {
    let run = RUN.fetch_add(1, SeqCst) + 1;
    let (from, to) = {
        let mut job = job();
        let Some(job) = job.as_mut() else { return };
        (job.error, job.waiting) = Default::default();
        (Side::of(&job.from), job.to)
    };
    std::thread::spawn(move || carry_on(run, service(from), service(to), &wake));
}

/// Changes the move, unless it isn't this one any more.
fn change<R>(run: u64, wake: &dyn Fn(), with: impl FnOnce(&mut Job) -> R) -> Option<R> {
    let mut job = job();
    if RUN.load(SeqCst) != run { return None; }
    let done = with(job.as_mut()?);
    drop(job);
    wake();
    Some(done)
}
/// Asks again when a service only wants a moment, and says so meanwhile. `None`: called off.
fn patiently<T>(run: u64, wake: &dyn Fn(), ask: impl Fn() -> Result2<T>) -> Option<Result2<T>> {
    for turn in 0.. {
        match ask() {
            Err(e) if (1..=90).contains(&e.wait) && turn < 4 => {
                change(run, wake, |j| j.waiting = e.message)?;
                let until = std::time::Instant::now() + Duration::from_secs(e.wait);
                while std::time::Instant::now() < until {
                    if RUN.load(SeqCst) != run { return None; }
                    std::thread::sleep(Duration::from_millis(200));
                }
                change(run, wake, |j| j.waiting.clear())?;
            }
            done => return Some(done),
        }
    }
    None
}

fn carry_on(run: u64, from: &dyn Service, to: &dyn Service, wake: &(dyn Fn() + Send + Sync)) {
    if let Some(Err(e)) = steps(run, from, to, wake) { change(run, wake, |j| { j.error = e.message; j.waiting.clear(); }); }
}
/// `None` when the move was called off.
fn steps(run: u64, from: &dyn Service, to: &dyn Service, wake: &(dyn Fn() + Send + Sync)) -> Option<Result2<()>> {
    macro_rules! ok { ($asked:expr) => { match $asked { Ok(value) => value, Err(e) => return Some(Err(e)) } } }
    let (stage, list) = change(run, wake, |j| (j.stage, j.from.id.clone()))?;
    if stage == Stage::Reading {
        let (songs, lost) = ok!(patiently(run, wake, || from.songs(&list))?);
        if songs.is_empty() { return Some(Err("There are no songs in this playlist that can be moved.".to_owned().into())); }
        change(run, wake, |j| { j.songs = songs.into_iter().map(|song| Pair { song, ..Default::default() }).collect(); j.lost = lost; j.stage = Stage::Matching; })?;
    }
    if matches!(stage, Stage::Reading | Stage::Matching) {
        let left: Vec<(usize, Track)> = change(run, wake, |j| j.songs.iter().enumerate().filter(|(_, p)| !p.looked).map(|(i, p)| (i, p.song.clone())).collect())?;
        let (next, failed) = (std::sync::atomic::AtomicUsize::new(0), Mutex::new(None));
        let (workers, rest) = to.pace();
        std::thread::scope(|s| for _ in 0..workers { s.spawn(|| {
            while let Some((i, song)) = left.get(next.fetch_add(1, SeqCst)) {
                if failed.hold().is_some() { return; }
                match patiently(run, wake, || look_up(to, song)) {
                    None => return,
                    Some(Err(e)) => { failed.hold().get_or_insert(e); return; }
                    Some(Ok(found)) => {
                        let (found, sure) = found.map_or((None, false), |(t, sure)| (Some(t), sure));
                        if change(run, wake, |j| j.songs[*i] = Pair { song: song.clone(), found, sure, take: sure, looked: true }).is_none() { return; }
                    }
                }
                std::thread::sleep(rest);
            }
        }); });
        if let Some(e) = failed.hold().take() { return Some(Err(e)); }
        change(run, wake, |j| j.stage = Stage::Check)?;
    }
    if stage == Stage::Saving {
        let (name, made, mut added, songs, part) = change(run, wake, |j| (j.name.trim().to_owned(), j.made.clone(), j.added, j.ids(), j.to.part()))?;
        let list = match made {
            Some(list) => {
                // The last answer may have got lost after the songs had arrived.
                if let Some(there) = ok!(patiently(run, wake, || to.count(&list))?) { added = there.min(songs.len()); }
                list
            }
            None => {
                let list = ok!(patiently(run, wake, || to.create(&name))?);
                change(run, wake, |j| j.made = Some(list.clone()))?;
                list
            }
        };
        while added < songs.len() {
            let end = (added + part).min(songs.len());
            ok!(patiently(run, wake, || to.add(&list, &songs[added..end]))?);
            added = end;
            change(run, wake, |j| j.added = added)?;
        }
        change(run, wake, |j| { j.added = added; j.stage = Stage::Done; })?;
    }
    Some(Ok(()))
}

/// The same song on `side`, for someone who can't play it where it is from. Only one that is
/// surely it, or about as long, will do, as it has to keep time with the other one.
pub fn same_song(side: Side, song: &Track) -> Result<Option<Track>, String> {
    let found = look_up(service(side), song).map_err(|e| e.message)?;
    let apart = |t: &Track| (presentation::seconds(t) - presentation::seconds(song)).abs();
    Ok(found.filter(|(t, sure)| *sure || apart(t) <= 2.).map(|(t, _)| t))
}

/// The song on the other side that is most like this one, and whether that is beyond doubt.
fn look_up(to: &dyn Service, song: &Track) -> Result2<Option<(Track, bool)>> {
    let (title, artist) = named(song);
    let best = pick(song, to.find(format!("{title} {artist}").trim())?);
    if best.as_ref().is_some_and(|b| b.1) { return Ok(best); }
    // Fewer words find more: without guests, editions and further artists.
    let short = format!("{} {}", Name::of(&title).short, people(&artist).first().cloned().unwrap_or_default());
    let again = pick(song, to.find(short.trim())?);
    Ok(if best.is_none() || again.as_ref().is_some_and(|b| b.1) { again } else { best })
}

/// A song's title and artist. Videos carry both in their title ("Queen - Bohemian Rhapsody"), but
/// "Stressed Out - Tiësto Remix" is a title with its edition.
pub(crate) fn named(song: &Track) -> (String, String) {
    let edition = song.title.split_once(" - ").is_some_and(|(_, tail)| {
        let tail = format!(" {} ", plain(tail.split(['(', '[']).next().unwrap_or_default()));
        VERSIONS.iter().chain(&SAME).any(|w| tail.contains(&format!(" {w} ")))
    });
    if edition && !song.artist.is_empty() { (song.title.clone(), presentation::artist(&Track { title: String::new(), ..song.clone() })) } else { (crate::lyrics::clean(song).0, presentation::artist(song)) }
}

/// Lower-case words without accents and punctuation.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        match c {
            '\'' | '’' | '`' | '\u{300}'..='\u{36f}' => {}
            'à'..='å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'ç' | 'ć' | 'č' => out.push('c'),
            'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'ì'..='ï' | 'ī' | 'ı' => out.push('i'),
            'ñ' | 'ń' | 'ň' => out.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => out.push('o'),
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ś' | 'š' | 'ş' | 'ș' => out.push('s'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'ğ' => out.push('g'),
            'ł' => out.push('l'),
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            '&' | '+' => out.push_str(" and "),
            // Vowel signs of Hindi and other scripts don't count as letters, but words need them.
            c if c.is_alphanumeric() || (!c.is_ascii() && !c.is_whitespace() && !c.is_control() && ('\u{900}'..='\u{109f}').contains(&c)) => out.push(c),
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Words that make another recording of a song.
const VERSIONS: [&str; 19] = ["live", "remix", "mix", "acoustic", "instrumental", "karaoke", "cover", "sped up", "slowed", "reverb", "nightcore", "demo", "unplugged", "reprise", "orchestral", "lofi", "lo fi", "a cappella", "8d"];
/// Words that don't.
const SAME: [&str; 14] = ["original mix", "remaster", "remastered", "album version", "single version", "official", "explicit", "clean", "mono", "stereo", "bonus track", "deluxe", "lyrics", "lyric video"];
/// A title's parts: with and without what stands in brackets, and which recording it is.
#[derive(Debug, PartialEq)]
pub(crate) struct Name { pub full: String, pub short: String, pub versions: BTreeSet<&'static str> }
impl Name {
    pub fn of(title: &str) -> Self {
        // "Song (Live) - Remastered 2011" is "Song", "Live" and "Remastered 2011".
        let (mut base, mut extras, mut depth) = (String::new(), Vec::new(), 0);
        let (head, tails) = { let mut parts = title.split(" - "); (parts.next().unwrap_or_default().to_owned(), parts.map(str::to_owned).collect::<Vec<_>>()) };
        for c in head.chars() {
            match c {
                '(' | '[' | '{' | '（' | '【' => { if depth == 0 { extras.push(String::new()); } depth += 1; base.push(' '); }
                ')' | ']' | '}' | '）' | '】' if depth > 0 => depth -= 1,
                c if depth > 0 => extras.last_mut().unwrap().push(c),
                c => base.push(c),
            }
        }
        extras.extend(tails);
        let mut base = plain(&base);
        for guest in [" feat ", " ft ", " featuring "] { if let Some(i) = base.find(guest) { base.truncate(i); } }
        let (mut full, mut versions) = (base.clone(), BTreeSet::new());
        for extra in extras.iter().map(|e| plain(e)).filter(|e| !e.is_empty()) {
            let has = |words: &str| format!(" {extra} ").contains(&format!(" {words} "));
            if ["feat ", "ft ", "featuring ", "with ", "from ", "prod "].iter().any(|s| extra.starts_with(s)) { continue; }
            if !has("original mix") { versions.extend(VERSIONS.iter().copied().filter(|v| has(v))); }
            if SAME.iter().any(|s| has(s)) && !VERSIONS.iter().any(|v| has(v) && *v != "mix") { continue; }
            full.push(' ');
            full.push_str(&extra);
        }
        if base.is_empty() { base = full.trim().to_owned(); }
        if base.is_empty() { base = title.trim().to_lowercase(); }
        Self { full: if full.trim().is_empty() { base.clone() } else { full.trim().to_owned() }, short: base, versions }
    }
}
/// Everyone named as an artist.
pub(crate) fn people(artist: &str) -> Vec<String> {
    let mut words = artist.to_lowercase();
    for split in [" feat. ", " feat ", " ft. ", " ft ", " featuring ", " x ", " and ", " with ", "&", ";", "/", "•", "·"] { words = words.replace(split, ","); }
    words.split(',').map(plain).filter(|p| !p.is_empty()).collect()
}
/// How much two texts are alike, from 0 to 1, by the pairs of letters they share.
pub(crate) fn alike(a: &str, b: &str) -> f32 {
    if a == b { return if a.is_empty() { 0. } else { 1. }; }
    let pairs = |t: &str| { let c: Vec<char> = t.chars().filter(|c| !c.is_whitespace()).collect(); c.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>() };
    let (a, mut b) = (pairs(a), pairs(b));
    let all = a.len() + b.len();
    if all == 0 { return 0.; }
    let same = a.iter().filter(|p| b.iter().position(|q| q == *p).map(|i| b.swap_remove(i)).is_some()).count();
    2. * same as f32 / all as f32
}

/// The best of what a search found, and whether it is surely the same song.
pub(crate) fn pick(song: &Track, found: Vec<Track>) -> Option<(Track, bool)> {
    let (title, artist) = named(song);
    let (name, by) = (Name::of(&title), people(&artist));
    let length = presentation::seconds(song);
    found.into_iter().enumerate().filter_map(|(place, t)| {
        let (title, artist) = named(&t);
        let (other, others) = (Name::of(&title), people(&artist));
        let same_version = name.versions == other.versions;
        let full = alike(&name.full, &other.full);
        // A remix has to be the same remix; other additions may be missing on one side.
        let title = if name.versions.is_empty() && other.versions.is_empty() { full.max(alike(&name.short, &other.short) * 0.97) } else { full };
        let artist = by.iter().flat_map(|a| others.iter().map(move |b| alike(a, b))).fold(0_f32, f32::max);
        let seconds = presentation::seconds(&t);
        let apart = (length > 0. && seconds > 0.).then(|| (length - seconds).abs());
        let sure = same_version && title >= 0.85 && artist >= 0.8 && apart.is_none_or(|d| d <= 10.);
        let maybe = title >= 0.6 && artist >= 0.5 || title >= 0.85 && apart.is_some_and(|d| d <= 3.)
            // The same song with its title in another script.
            || artist >= 0.8 && apart.is_some_and(|d| d <= 1.) && name.short.is_ascii() != other.short.is_ascii();
        if !sure && !maybe { return None; }
        let close = match apart { None => 0.08, Some(d) if d <= 2. => 0.15, Some(d) if d <= 5. => 0.12, Some(d) if d <= 10. => 0.06, _ => 0. };
        let score = title * 0.5 + artist * 0.35 + close - if same_version { 0. } else { 0.25 } + if t.explicit == song.explicit { 0.02 } else { 0. } - place as f32 * 0.001;
        Some((t, sure, score + if sure { 10. } else { 0. }))
    }).max_by(|a, b| a.2.total_cmp(&b.2)).map(|(t, sure, _)| (t, sure))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    fn song(id: &str, title: &str, artist: &str, seconds: u32) -> Track { Track { id: id.into(), title: title.into(), artist: artist.into(), seconds, ..Default::default() } }
    fn on_spotify(title: &str, artist: &str, seconds: u32) -> Track { song("spotify:track:a", title, artist, seconds) }
    fn verdict(a: &Track, b: Track) -> Option<bool> { pick(a, vec![b]).map(|p| p.1) }

    #[test]
    fn the_same_song_is_known_under_other_spellings() {
        for (title, artist, other, by) in [
            ("Blinding Lights", "The Weeknd", "Blinding Lights", "The Weeknd"),
            ("Instant Crush (feat. Julian Casablancas)", "Daft Punk, Julian Casablancas", "Instant Crush", "Daft Punk"),
            ("Bohemian Rhapsody - Remastered 2011", "Queen", "Bohemian Rhapsody", "Queen"),
            ("Déjà Vu", "Beyoncé, JAY-Z", "Deja Vu (feat. JAY-Z)", "Beyoncé"),
            ("Don't Stop Me Now", "Queen", "Don’t Stop Me Now (Official Video)", "Queen"),
            ("Tum Hi Ho (From \"Aashiqui 2\")", "Mithoon, Arijit Singh", "Tum Hi Ho", "Arijit Singh & Mithoon"),
            ("Stressed Out (Tiësto Remix)", "Twenty One Pilots", "Stressed Out - Tiësto Remix", "Twenty One Pilots"),
            ("तुम ही हो", "अरिजीत सिंह", "तुम ही हो", "अरिजीत सिंह"),
            ("Bohemian Rhapsody", "Queen", "Queen - Bohemian Rhapsody (Official Video)", "Queen Official"),
            ("Dancing With Myself", "Billy Idol", "Dancing with Myself", "Billy Idol"),
        ] { assert_eq!(verdict(&on_spotify(title, artist, 240), song("aaaaaaaaaaa", other, by, 242)), Some(true), "{title} / {other}"); }
    }
    #[test]
    fn another_recording_is_never_taken_without_asking() {
        for (title, artist, other, by, seconds) in [
            ("Creep", "Radiohead", "Creep (Live)", "Radiohead", 240),
            ("Creep (Acoustic)", "Radiohead", "Creep", "Radiohead", 240),
            ("Creep", "Radiohead", "Creep (Karaoke Version)", "Radiohead", 240),
            ("Creep", "Radiohead", "Creep", "Scala & Kolacny Brothers", 240),
            ("Creep", "Radiohead", "Creep", "Radiohead", 300),
            ("Stressed Out (Tiësto Remix)", "Twenty One Pilots", "Stressed Out (Tomsize Remix)", "Twenty One Pilots", 240),
            ("Dancing With Myself", "Billy Idol", "Dancing With the Devil", "Billy Idol", 240),
            ("Midnight City", "M83", "Wait", "M83", 240),
        ] { assert_ne!(verdict(&on_spotify(title, artist, 240), song("aaaaaaaaaaa", other, by, seconds)), Some(true), "{title} / {other}"); }
    }
    #[test]
    fn the_right_one_is_picked_from_many_and_strangers_are_left_out() {
        let want = on_spotify("Creep", "Radiohead", 239);
        let found = vec![song("live0000000", "Creep (Live)", "Radiohead", 239), song("cover000000", "Creep", "Postmodern Jukebox", 239), song("right000000", "Creep", "Radiohead", 238)];
        assert_eq!(pick(&want, found).map(|p| (p.0.id, p.1)), Some(("right000000".into(), true)));
        assert!(pick(&want, vec![song("other000000", "Espresso", "Sabrina Carpenter", 175)]).is_none());
        // In another script only its length and artist speak for it, so the person decides.
        assert_eq!(verdict(&on_spotify("Lemon", "Kenshi Yonezu", 256), song("aaaaaaaaaaa", "レモン", "Kenshi Yonezu", 256)), Some(false));
    }
    #[test]
    fn titles_are_taken_apart() {
        assert_eq!(Name::of("(What's the Story) Morning Glory?").full, "morning glory whats the story");
        assert_eq!(Name::of("(Interlude)").short, "interlude");
        assert_eq!(Name::of("???").short, "???");
        assert!(Name::of("Live Forever").versions.is_empty() && Name::of("Opus (Original Mix)").versions.is_empty());
        assert_eq!(people("Tyler, The Creator & Kali Uchis"), ["tyler", "the creator", "kali uchis"]);
    }

    /// A service with a catalogue, which breaks down when told to.
    #[derive(Default)]
    struct Shop { list: Vec<Track>, catalogue: Vec<Track>, made: Mutex<Vec<String>>, created: AtomicUsize, searches: AtomicUsize, fail_search: AtomicUsize, fail_add: AtomicUsize, lose_answer: AtomicUsize, busy: AtomicUsize }
    fn hit(counter: &AtomicUsize) -> bool { counter.load(SeqCst) > 0 && counter.fetch_sub(1, SeqCst) == 1 }
    impl Service for Shop {
        fn songs(&self, _: &str) -> Result2<(Vec<Track>, usize)> { Ok((self.list.clone(), 1)) }
        fn find(&self, words: &str) -> Result2<Vec<Track>> {
            self.searches.fetch_add(1, SeqCst);
            if hit(&self.busy) { return Err(Trouble { message: "wait".into(), wait: 1 }); }
            if hit(&self.fail_search) { return Err("offline".to_owned().into()); }
            let words = plain(words);
            Ok(self.catalogue.iter().filter(|t| words.contains(&plain(&t.title))).cloned().collect())
        }
        fn create(&self, _: &str) -> Result2<String> { self.created.fetch_add(1, SeqCst); Ok("PLnew".into()) }
        fn add(&self, _: &str, songs: &[String]) -> Result2<()> {
            if hit(&self.fail_add) { return Err("offline".to_owned().into()); }
            self.made.hold().extend(songs.iter().cloned());
            if hit(&self.lose_answer) { return Err("timed out".to_owned().into()); }
            Ok(())
        }
        fn count(&self, _: &str) -> Result2<Option<usize>> { Ok(Some(self.made.hold().len())) }
        fn pace(&self) -> (usize, Duration) { (2, Duration::ZERO) }
    }
    /// The state is shared, so these run one after the other.
    static ONE: Mutex<()> = Mutex::new(());
    fn word(i: usize) -> String { ["ba", "ko", "mi", "tu", "re", "sa", "lo", "ni", "fe", "du"].map(str::to_owned)[i / 100 % 10].clone() + ["lar", "vin", "dos", "pem", "gur", "hat", "jol", "kes", "wim", "zub"][i / 10 % 10] + ["ax", "ep", "ig", "ok", "um", "af", "en", "il", "or", "ut"][i % 10] }
    fn shops(n: usize) -> (Shop, Shop) {
        let list: Vec<_> = (0..n).map(|i| song(&format!("spotify:track:{i}"), &word(i), "Someone", 200)).collect();
        let catalogue = (0..n).map(|i| song(&format!("yt{i}"), &word(i), "Someone", 201)).collect();
        (Shop { list, ..Default::default() }, Shop { catalogue, ..Default::default() })
    }
    fn begin(to: Side) { RUN.fetch_add(1, SeqCst); *job() = Some(Job { from: song("browse:spotify:playlist:p", "Mine", "", 0), name: "Mine".into(), to, ..Default::default() }); }
    fn work(from: &Shop, to: &Shop) -> Job {
        job().as_mut().unwrap().error.clear();
        carry_on(RUN.fetch_add(1, SeqCst) + 1, from, to, &|| ());
        job().clone().unwrap()
    }
    fn saving() { job().as_mut().unwrap().stage = Stage::Saving; }

    #[test]
    fn a_long_playlist_moves_whole_and_in_order() {
        let _one = ONE.hold();
        let (from, to) = shops(230);
        begin(Side::YouTube);
        let job1 = work(&from, &to);
        assert_eq!((job1.stage, job1.lost, job1.ids().len()), (Stage::Check, 1, 230), "{}", job1.error);
        assert_eq!(to.created.load(SeqCst), 0, "nothing is made before the person has checked");
        saving();
        assert_eq!(work(&from, &to).stage, Stage::Done);
        assert_eq!(*to.made.hold(), (0..230).map(|i| format!("yt{i}")).collect::<Vec<_>>());
    }
    #[test]
    fn after_a_problem_it_goes_on_where_it_was() {
        let _one = ONE.hold();
        let (from, to) = shops(260);
        to.fail_search.store(100, SeqCst);
        begin(Side::Spotify);
        let broken = work(&from, &to);
        assert_eq!((broken.stage, broken.error.as_str()), (Stage::Matching, "offline"));
        let before = broken.looked();
        assert!(before >= 90);
        assert_eq!(work(&from, &to).stage, Stage::Check);
        assert!(to.searches.load(SeqCst) <= 262, "what was found isn't looked up again");
        // The second part doesn't arrive, and of the third only the answer is lost.
        to.fail_add.store(2, SeqCst);
        saving();
        assert_eq!(work(&from, &to).added, 100);
        to.lose_answer.store(1, SeqCst);
        assert_eq!(work(&from, &to).stage, Stage::Saving);
        assert_eq!(work(&from, &to).stage, Stage::Done);
        assert_eq!((to.created.load(SeqCst), to.made.hold().len()), (1, 260), "one playlist, and no song twice");
    }
    #[test]
    fn it_waits_when_asked_to_and_ends_when_called_off() {
        let _one = ONE.hold();
        let (from, to) = shops(3);
        to.busy.store(1, SeqCst);
        begin(Side::YouTube);
        assert_eq!(work(&from, &to).stage, Stage::Check);
        begin(Side::YouTube);
        let old = RUN.load(SeqCst);
        clear();
        carry_on(old, &from, &to, &|| ());
        assert!(job().is_none());
    }
    #[test]
    fn a_song_named_twice_goes_to_youtube_once() {
        let pair = |id: &str| Pair { found: Some(song(id, "", "", 0)), take: true, ..Default::default() };
        let mut j = Job { to: Side::YouTube, songs: vec![pair("a"), pair("b"), pair("a"), Pair { take: false, ..pair("c") }], ..Default::default() };
        assert_eq!(j.ids(), ["a", "b"]);
        j.to = Side::Spotify;
        assert_eq!(j.ids(), ["a", "b", "a"]);
    }
}
