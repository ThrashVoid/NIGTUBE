//! New albums and singles of the artists someone follows, on YouTube Music and on Spotify.
//!
//! Each artist is looked at once a day, a few seconds apart, while SkewPlay runs. Spotify gives
//! the day of every release. YouTube Music only gives the year, so there a release is new when
//! it wasn't on the artist's page the last time.
use crate::{hold::Hold, model::{Kind, Track}, music, spotify, transfer::plain};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{atomic::{AtomicBool, Ordering::SeqCst}, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DAY: u64 = 86_400;
/// An artist is looked at again after this long, and the list of artists is read again.
const AGAIN: u64 = 20 * 3600;
/// Releases are shown for this long.
const SHOWN: u64 = 90 * DAY;
/// Releases can turn up with a date somewhat in the past.
const LATE: u64 = 14 * DAY;
/// After a problem, a service is left alone for this long.
const REST: u64 = 3600;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Release {
    /// The album, to open.
    pub album: Track,
    pub artist: String,
    /// "2026-12-18", or empty where the service doesn't say.
    pub day: String,
    /// When SkewPlay found it, in seconds.
    pub at: u64,
    pub seen: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Artist { name: String, checked: u64, known: BTreeSet<String> }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    on: bool,
    /// By their page: "UC…" or "spotify:artist:…".
    artists: BTreeMap<String, Artist>,
    /// When each service was last asked whom the person follows.
    listed: BTreeMap<String, u64>,
    found: Vec<Release>,
}
impl Default for Book { fn default() -> Self { Self { on: true, artists: BTreeMap::new(), listed: BTreeMap::new(), found: Vec::new() } } }

/// One album or single on an artist's page.
#[derive(Clone, Debug, Default)]
struct Record {
    album: Track,
    /// "2026-12-18", "2026" or nothing.
    date: String,
    /// The same record is often put up anew under another id; its name in its row stays.
    name: String,
}

/// The date of a moment, as "2026-12-18".
fn date(seconds: u64) -> String {
    // Days to a date, by Howard Hinnant's method.
    let z = (seconds / DAY) as i64 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}
/// "18 Dec" of "2026-12-18".
pub fn short(day: &str) -> Option<String> {
    let mut parts = day.split('-').skip(1).map(|p| p.parse::<usize>().ok());
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].get(parts.next()??.checked_sub(1)?)?;
    Some(format!("{} {month}", parts.next()??))
}
pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs()) }

impl Book {
    /// Whom the person follows now, on one service. Others are forgotten.
    fn follow(&mut self, spotify: bool, artists: Vec<Track>, now: u64) {
        let ids: BTreeMap<_, _> = artists.into_iter().map(|a| (a.id.trim_start_matches("browse:").to_owned(), a.title)).collect();
        self.artists.retain(|id, _| spotify::is(id) != spotify || ids.contains_key(id));
        for (id, name) in ids { self.artists.entry(id).or_default().name = name; }
        self.listed.insert(service(spotify).into(), now);
    }
    /// Everything from a service that the person has left.
    fn leave(&mut self, spotify: bool) -> bool {
        let before = self.artists.len() + self.found.len() + self.listed.len();
        self.artists.retain(|id, _| spotify::is(id) != spotify);
        self.found.retain(|r| r.album.is_spotify() != spotify);
        self.listed.remove(service(spotify));
        before != self.artists.len() + self.found.len() + self.listed.len()
    }
    /// Takes in what is on an artist's page now, and gives back what wasn't there before. The
    /// first look only remembers, apart from what Spotify dates within the last two weeks.
    fn learn(&mut self, id: &str, records: Vec<Record>, now: u64) -> Vec<Release> {
        let Some(artist) = self.artists.get_mut(id) else { return Vec::new() };
        let first = artist.checked == 0;
        let since = date((if first { now } else { artist.checked }).saturating_sub(LATE));
        let mut fresh = Vec::new();
        for r in records {
            let key = r.album.id.trim_start_matches("browse:").to_owned();
            let known = artist.known.contains(&key) || !r.name.is_empty() && artist.known.contains(&r.name);
            artist.known.insert(key);
            if !r.name.is_empty() { artist.known.insert(r.name); }
            let dated = r.date.len() == 10;
            // With a year alone, it can only be told from what was there before.
            let recent = if dated { r.date >= since } else { !first && r.date.len() == 4 && r.date.as_str() >= &since[..4] };
            if known || !recent { continue; }
            fresh.push(Release { artist: artist.name.clone(), day: if dated { r.date } else { String::new() }, album: r.album, at: now, seen: false });
        }
        artist.checked = now;
        // Someone who follows an artist on both services hears of a record once, and a record by
        // two followed artists counts once too.
        fresh.retain(|r| !self.found.iter().any(|f| f.album.id == r.album.id || f.album.is_spotify() != r.album.is_spotify() && plain(&f.album.title) == plain(&r.album.title) && plain(&f.artist) == plain(&r.artist)));
        self.found.extend(fresh.iter().cloned());
        self.found.retain(|r| r.at + SHOWN > now);
        self.found.sort_by(|a, b| b.at.cmp(&a.at).then(b.day.cmp(&a.day)));
        fresh
    }
    /// The artists of a service that are to be looked at, those waiting longest first.
    fn due(&self, spotify: bool, now: u64) -> Vec<String> {
        let mut due: Vec<_> = self.artists.iter().filter(|(id, a)| spotify::is(id) == spotify && a.checked + AGAIN <= now).collect();
        due.sort_by_key(|(_, a)| a.checked);
        due.into_iter().map(|(id, _)| id.clone()).collect()
    }
}
fn service(spotify: bool) -> &'static str { if spotify { "spotify" } else { "youtube" } }

static BOOK: Mutex<Option<Book>> = Mutex::new(None);
/// Found since the window last asked.
static NEWS: Mutex<Vec<Release>> = Mutex::new(Vec::new());
static ASKED: AtomicBool = AtomicBool::new(false);
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State { pub looking: bool, pub done: usize, pub of: usize, pub error: String }
static STATE: Mutex<State> = Mutex::new(State { looking: false, done: 0, of: 0, error: String::new() });

fn file() -> std::path::PathBuf { crate::native::data_dir().join("releases.json") }
fn book<R>(with: impl FnOnce(&mut Book) -> R) -> R {
    let mut book = BOOK.hold();
    with(book.get_or_insert_with(|| if cfg!(test) { Book::default() } else { std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }))
}
fn save() {
    if cfg!(test) { return; }
    let bytes = book(|b| serde_json::to_vec(b)).unwrap_or_default();
    let _ = crate::store::write(&file(), &bytes);
}

pub fn state() -> State { STATE.hold().clone() }
pub fn on() -> bool { book(|b| b.on) }
pub fn set_on(on: bool) { book(|b| b.on = on); save(); }
/// Releases of the last three months, newest first.
pub fn all() -> Vec<Release> { book(|b| b.found.clone()) }
pub fn unseen() -> usize { book(|b| b.found.iter().filter(|r| !r.seen).count()) }
pub fn mark_seen() { if unseen() > 0 { book(|b| for r in &mut b.found { r.seen = true; }); save(); } }
pub fn following() -> usize { book(|b| b.artists.len()) }
pub fn news() -> Vec<Release> { std::mem::take(&mut *NEWS.hold()) }
/// Looks at every artist now.
pub fn check() { STATE.hold().looking = true; ASKED.store(true, SeqCst); }
/// "New: Discovery by Daft Punk", or how many there are.
pub fn words(news: &[Release]) -> String {
    match news {
        [one] => format!("New from {}: {}", one.artist, one.album.title),
        [a, b] if a.artist != b.artist => format!("New from {} and {}", a.artist, b.artist),
        [first, ..] if news.iter().all(|r| r.artist == first.artist) => format!("{} new releases from {}", news.len(), first.artist),
        [first, ..] => format!("{} new releases, from {} and others", news.len(), first.artist),
        [] => String::new(),
    }
}

/// Keeps looking for as long as SkewPlay runs.
pub fn start(wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        // Starting up has more urgent things to ask the services.
        let mut next = Instant::now() + Duration::from_secs(45);
        let mut rest = BTreeMap::new();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let asked = ASKED.swap(false, SeqCst);
            if !asked && Instant::now() < next { continue; }
            round(asked, &mut rest, &wake);
            next = Instant::now() + Duration::from_secs(60);
        }
    });
}

/// One look at everything that is due; everything there is when the person asked for it.
fn round(asked: bool, rest: &mut BTreeMap<bool, u64>, wake: &dyn Fn()) {
    let mut left = false;
    for (spotify, ready) in [(false, music::has_browser_session()), (true, spotify::auth::signed_in())] { if !ready { left |= book(|b| b.leave(spotify)); } }
    if left { save(); }
    if !asked && !on() { return; }
    let (mut problems, mut looked) = (Vec::new(), asked);
    let mut fresh = Vec::new();
    for (spotify, ready) in [(false, music::has_browser_session()), (true, spotify::auth::signed_in())] {
        if !ready || !asked && rest.get(&spotify).is_some_and(|until| *until > now()) { continue; }
        looked = true;
        if let Err(e) = look(spotify, asked, &mut fresh, wake) { rest.insert(spotify, now() + e.1.max(REST)); problems.push(e.0); }
    }
    if !looked { return; }
    let quiet = { let mut state = STATE.hold(); let quiet = !state.looking; *state = State { error: problems.join(" "), ..Default::default() }; quiet };
    let some = !fresh.is_empty();
    NEWS.hold().extend(fresh);
    if some || !quiet { wake(); }
}

fn look(spotify: bool, asked: bool, fresh: &mut Vec<Release>, wake: &dyn Fn()) -> Result<(), (String, u64)> {
    let plainly = |e: String| (e, 0);
    if asked || book(|b| b.listed.get(service(spotify)).is_none_or(|t| t + AGAIN <= now())) {
        let mut page = if spotify { spotify::web::library(Kind::Artists) } else { music::library(Kind::Artists) }.map_err(plainly)?;
        let mut artists = Vec::new();
        loop {
            let id = if spotify { "browse:spotify:artist:" } else { "browse:UC" };
            artists.extend(page.tracks.into_iter().filter(|t| t.id.starts_with(id)));
            match page.more { Some(token) if artists.len() < 2000 => page = music::more(&token, false).map_err(plainly)?, _ => break }
        }
        book(|b| b.follow(spotify, artists, now()));
        save();
    }
    let due = book(|b| b.due(spotify, if asked { u64::MAX } else { now() }));
    if due.is_empty() { return Ok(()); }
    { let mut state = STATE.hold(); state.looking = true; state.of += due.len(); }
    wake();
    let (mut failures, mut result) = (0, Ok(()));
    for (i, id) in due.iter().enumerate() {
        if !asked && !on() || !(if spotify { spotify::auth::signed_in() } else { music::has_browser_session() }) { break; }
        match if spotify { on_spotify(id) } else { on_youtube(id) } {
            Ok(records) => { failures = 0; fresh.extend(book(|b| b.learn(id, records, now()))); }
            // One page can be broken; several in a row are the connection or the service.
            Err(e) => { failures += 1; if e.1 > 0 || failures >= 3 { result = Err(e); break; } }
        }
        STATE.hold().done += 1;
        if i % 10 == 9 { save(); }
        wake();
        std::thread::sleep(Duration::from_millis(if asked { 300 } else { 2500 }));
    }
    save();
    result
}

fn on_spotify(id: &str) -> Result<Vec<Record>, (String, u64)> {
    let found = spotify::web::records(id).map_err(|e| (e.message, e.wait))?;
    Ok(found.into_iter().map(|(album, date)| Record { album, date, name: String::new() }).collect())
}
fn on_youtube(id: &str) -> Result<Vec<Record>, (String, u64)> { music::browse(id).map(|page| records_on(&page)).map_err(|e| (e, 0)) }
/// The albums and singles on an artist's page, whatever the language of its headings.
fn records_on(page: &crate::model::Page) -> Vec<Record> {
    page.shelves.iter().flat_map(|shelf| shelf.tracks.iter().map(move |t| (&shelf.title, t))).filter(|(_, t)| t.id.starts_with("browse:MPRE")).map(|(row, t)| {
        // "Single • 2026", or only the year.
        let date = t.artist.split(|c: char| !c.is_ascii_digit()).find(|w| w.len() == 4 && (w.starts_with("19") || w.starts_with("20"))).unwrap_or("").to_owned();
        Record { album: t.clone(), name: format!("{}|{}|{date}", plain(row), plain(&t.title)), date }
    }).collect()
}

/// Shown instead of what was really found, for pictures of the page.
pub fn pretend(found: Vec<Release>, artists: usize) {
    let artists = (0..artists).map(|i| (format!("UC{i}"), Artist::default())).collect();
    *BOOK.hold() = Some(Book { found, artists, ..Default::default() });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{HomeShelf, Page};
    const NOW: u64 = 1_798_797_600; // 1 January 2027, 10:00
    fn album(id: &str, title: &str, line: &str) -> Track { Track { id: format!("browse:{id}"), title: title.into(), artist: line.into(), ..Default::default() } }
    fn dated(id: &str, title: &str, day: &str) -> Record { Record { album: album(&format!("spotify:album:{id}"), title, ""), date: day.into(), name: String::new() } }
    fn page(albums: &[(&str, &str, &str)]) -> Vec<Record> { records_on(&Page { shelves: vec![HomeShelf { title: "Albums".into(), tracks: albums.iter().map(|(i, t, l)| album(i, t, l)).collect() }], ..Default::default() }) }
    fn titles(r: &[Release]) -> Vec<&str> { r.iter().map(|r| r.album.title.as_str()).collect() }
    fn following(id: &str) -> Book { let mut b = Book::default(); b.follow(spotify::is(id), vec![Track { id: format!("browse:{id}"), title: "Muse".into(), ..Default::default() }], NOW); b }

    #[test]
    fn days_are_told() {
        assert_eq!((date(0).as_str(), date(NOW).as_str(), date(951_782_400).as_str()), ("1970-01-01", "2027-01-01", "2000-02-29"));
        assert_eq!((short("2026-12-08").as_deref(), short("2026"), short("2026-13-01")), (Some("8 Dec"), None, None));
    }
    #[test]
    fn on_youtube_the_first_look_only_remembers() {
        let mut b = following("UC1");
        assert!(b.learn("UC1", page(&[("MPREb_1", "Old", "Album • 2019"), ("MPREb_2", "Latest", "2026")]), NOW).is_empty());
        let later = page(&[("MPREb_3", "Brand new", "Single • 2027"), ("MPREb_1", "Old", "Album • 2019"), ("MPREb_4", "Found again", "Album • 2004"), ("MPREb_9", "Latest", "2026"), ("MPREb_5", "No year", "")]);
        assert_eq!(titles(&b.learn("UC1", later.clone(), NOW + DAY)), ["Brand new"], "neither old records nor one put up anew");
        assert!(b.learn("UC1", later, NOW + 2 * DAY).is_empty(), "told once");
        assert_eq!(b.found.len(), 1);
    }
    #[test]
    fn an_album_named_like_its_single_counts_too() {
        let row = |title: &str, id: &str| HomeShelf { title: title.into(), tracks: vec![album(id, "Honey", "2027")] };
        let mut b = following("UC1");
        b.learn("UC1", records_on(&Page { shelves: vec![row("Singles", "MPREb_1")], ..Default::default() }), NOW);
        assert_eq!(b.learn("UC1", records_on(&Page { shelves: vec![row("Albums", "MPREb_2"), row("Singles", "MPREb_1")], ..Default::default() }), NOW + DAY).len(), 1);
    }
    #[test]
    fn a_record_of_late_december_found_in_january_is_new() {
        let mut b = following("UC1");
        b.learn("UC1", page(&[("MPREb_1", "Old", "2019")]), NOW - 2 * DAY);
        assert_eq!(b.learn("UC1", page(&[("MPREb_2", "Christmas", "Single • 2026")]), NOW).len(), 1);
    }
    #[test]
    fn spotify_says_the_day() {
        let id = "spotify:artist:m";
        let mut b = following(id);
        let first = vec![dated("1", "Ancient", "1999-10-04"), dated("2", "Last week", "2026-12-25"), dated("3", "Year only", "2026")];
        assert_eq!(titles(&b.learn(id, first, NOW)), ["Last week"]);
        // After two months away, what came out meanwhile is new, and what is merely unknown isn't.
        let later = vec![dated("4", "Meanwhile", "2027-01-20"), dated("5", "Reissue", "2001-06-01"), dated("2", "Last week", "2026-12-25")];
        assert_eq!(titles(&b.learn(id, later, NOW + 60 * DAY)), ["Meanwhile"]);
        assert_eq!(b.found[0].day, "2027-01-20");
    }
    #[test]
    fn followed_on_both_services_it_is_told_once() {
        let mut b = following("UC1");
        b.follow(true, vec![Track { id: "browse:spotify:artist:m".into(), title: "MUSE".into(), ..Default::default() }], NOW);
        b.learn("UC1", Vec::new(), NOW);
        assert_eq!(b.learn("spotify:artist:m", vec![dated("1", "Will of the People", "2026-12-30")], NOW).len(), 1);
        assert!(b.learn("UC1", page(&[("MPREb_1", "Will Of The People", "Album • 2026")]), NOW + DAY).is_empty());
    }
    #[test]
    fn artists_come_and_go_and_signing_out_forgets() {
        let mut b = following("UC1");
        b.follow(true, vec![Track { id: "browse:spotify:artist:m".into(), title: "Muse".into(), ..Default::default() }], NOW);
        assert_eq!((b.due(false, NOW).len(), b.due(true, NOW).len()), (1, 1));
        b.learn("UC1", Vec::new(), NOW);
        assert!(b.due(false, NOW + 3600).is_empty() && b.due(false, NOW + DAY).len() == 1);
        b.learn("spotify:artist:m", vec![dated("1", "New", "2026-12-31")], NOW);
        assert!(b.leave(true) && b.found.is_empty() && b.artists.len() == 1 && !b.leave(true));
        b.follow(false, Vec::new(), NOW);
        assert!(b.artists.is_empty());
    }
    #[test]
    fn news_fit_in_a_line() {
        let r = |artist: &str, title: &str| Release { artist: artist.into(), album: album("x", title, ""), ..Default::default() };
        assert_eq!(words(&[r("Muse", "A")]), "New from Muse: A");
        assert_eq!(words(&[r("Muse", "A"), r("Muse", "B")]), "2 new releases from Muse");
        assert_eq!(words(&[r("Muse", "A"), r("Lorde", "B")]), "New from Muse and Lorde");
        assert_eq!(words(&[r("Muse", "A"), r("Lorde", "B"), r("M83", "C")]), "3 new releases, from Muse and others");
    }
}
