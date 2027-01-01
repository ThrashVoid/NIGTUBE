//! What was listened to: every listen goes on a line of its own in a file for each year, and
//! months and years are added up from those lines. They stay on this computer.
use crate::hold::Hold;
use crate::model::Track;
use crate::{lyrics, presentation};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io::Write, path::{Path, PathBuf}, sync::Mutex, time::Instant};

/// One listen, or a part of a long one.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Listen {
    /// When it began, in Unix seconds.
    pub at: i64,
    /// How many minutes the clock on the wall was ahead of UTC.
    pub zone: i32,
    /// For how long the song was heard.
    pub seconds: f32,
    /// Enough of it was heard for a play. Of a listen in parts, only one says so.
    pub play: bool,
    pub track: Track,
}
impl Listen {
    /// Days since 1970 and the second of the day, by the clock on the wall.
    fn local(&self) -> (i64, i64) { let t = self.at + self.zone as i64 * 60; (t.div_euclid(86400), t.rem_euclid(86400)) }
}

/// Year, month (1 to 12) and day of a day since 1970.
pub fn date(day: i64) -> (i32, u32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let m = (5 * of_year + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 } as u32;
    ((year + era * 400 + (month <= 2) as i64) as i32, month, (of_year - (153 * m + 2) / 5 + 1) as u32)
}
/// The day since 1970 of a date.
pub fn day(year: i32, month: u32, day: u32) -> i64 {
    let y = year as i64 - (month <= 2) as i64;
    let era = y.div_euclid(400);
    let of_era = y.rem_euclid(400);
    let of_year = (153 * ((month as i64 + 9) % 12) + 2) / 5 + day as i64 - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}
pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// Now, in Unix seconds, and how many minutes the clock on the wall is ahead of UTC.
pub fn now() -> (i64, i32) {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    #[cfg(windows)]
    let zone = {
        use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
        let (here, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
        let minutes = |t: windows::Win32::Foundation::SYSTEMTIME| day(t.wYear as i32, t.wMonth as u32, t.wDay as u32) * 1440 + t.wHour as i64 * 60 + t.wMinute as i64;
        // A minute can begin between the two. Zones are whole quarters of an hour.
        ((minutes(here) - minutes(utc)) as f64 / 15.).round() as i32 * 15
    };
    #[cfg(not(windows))]
    let zone = 0;
    (at, zone)
}
pub fn today() -> (i32, u32, u32) { let (at, zone) = now(); date((at + zone as i64 * 60).div_euclid(86400)) }

/// A month, or with `month` 0 a whole year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Period { pub year: i32, pub month: u32 }
impl Period {
    pub fn name(self) -> String { if self.month == 0 { self.year.to_string() } else { format!("{} {}", MONTHS[self.month as usize - 1], self.year) } }
    pub fn step(self, by: i32) -> Self {
        if self.month == 0 { return Self { year: self.year + by, month: 0 }; }
        let months = self.year * 12 + self.month as i32 - 1 + by;
        Self { year: months.div_euclid(12), month: months.rem_euclid(12) as u32 + 1 }
    }
    /// Its first day, and how many it has.
    pub fn days(self) -> (i64, usize) {
        let first = day(self.year, self.month.max(1), 1);
        let next = self.step(1);
        (first, (day(next.year, next.month.max(1), 1) - first) as usize)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song { pub track: Track, pub seconds: f64, pub plays: u32 }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Artist { pub name: String, pub image: String, pub seconds: f64, pub plays: u32 }
/// What a month or a year was like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub seconds: f64,
    pub plays: u32,
    /// By plays, then by time.
    pub songs: Vec<Song>,
    /// By time.
    pub artists: Vec<Artist>,
    /// Seconds heard on each day, in each month of a year, and at each hour of the day.
    pub days: Vec<f64>,
    pub months: [f64; 12],
    pub hours: [f64; 24],
}
impl Summary {
    pub fn active(&self) -> usize { self.days.iter().filter(|d| **d > 0.).count() }
    /// The most days in a row with music.
    pub fn streak(&self) -> usize { self.days.split(|d| *d <= 0.).map(<[f64]>::len).max().unwrap_or(0) }
    /// The day of the period, from 0, with the most music.
    pub fn busiest(&self) -> Option<usize> { most(&self.days) }
    pub fn peak_hour(&self) -> Option<usize> { most(&self.hours) }
}
fn most(all: &[f64]) -> Option<usize> { all.iter().enumerate().filter(|(_, v)| **v > 0.).max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i) }

/// The artist a song counts for. A credit to several goes to the first ones of them who have
/// songs under that name alone, as "Coldplay" of "Coldplay, Beyoncé" does; "Simon & Garfunkel" or
/// "Tyler, The Creator" never have any under a part of their name, and stay whole.
pub fn lead<'a>(credit: &'a str, known: &std::collections::HashSet<String>) -> &'a str {
    let mut ends: Vec<usize> = [", ", " & ", " feat. ", " ft. ", " x ", " and "].iter().flat_map(|s| credit.match_indices(s).map(|(i, _)| i)).collect();
    ends.sort_unstable();
    ends.into_iter().rev().map(|i| &credit[..i]).find(|name| known.contains(&name.to_lowercase())).unwrap_or(credit)
}

pub fn add_up(listens: &[Listen], period: Period) -> Summary {
    let (first, count) = period.days();
    let mut all = Summary { days: vec![0.; count], ..Default::default() };
    let credits: Vec<String> = listens.iter().map(|l| presentation::artist(&l.track)).collect();
    let known: std::collections::HashSet<String> = credits.iter().map(|c| c.to_lowercase()).collect();
    let mut songs: HashMap<(String, String), Song> = HashMap::new();
    let mut artists: HashMap<String, Artist> = HashMap::new();
    for (listen, credit) in listens.iter().zip(&credits) {
        let (day, second) = listen.local();
        let Some(place) = usize::try_from(day - first).ok().filter(|d| *d < count) else { continue };
        let (seconds, plays) = (listen.seconds.max(0.) as f64, listen.play as u32);
        all.seconds += seconds;
        all.plays += plays;
        all.days[place] += seconds;
        all.months[date(day).1 as usize - 1] += seconds;
        all.hours[(second / 3600) as usize] += seconds;
        // The same song from two services is one song.
        let song = songs.entry((lyrics::clean(&listen.track).0.to_lowercase(), credit.to_lowercase())).or_default();
        song.seconds += seconds;
        song.plays += plays;
        song.track = listen.track.clone();
        let name = lead(credit, &known);
        if name.is_empty() { continue; }
        let artist = artists.entry(name.to_lowercase()).or_default();
        artist.seconds += seconds;
        artist.plays += plays;
        if artist.name.is_empty() { artist.name = name.to_owned(); }
    }
    all.songs = songs.into_values().collect();
    // Names settle what nothing else does, so that the order never changes by itself.
    all.songs.sort_by(|a, b| b.plays.cmp(&a.plays).then(b.seconds.total_cmp(&a.seconds)).then_with(|| a.track.id.cmp(&b.track.id)));
    // An artist looks like the cover of the song heard most.
    for song in &all.songs {
        let credit = presentation::artist(&song.track);
        if let Some(artist) = artists.get_mut(&lead(&credit, &known).to_lowercase()).filter(|a| a.image.is_empty()) { artist.image = song.track.image.clone(); }
    }
    all.artists = artists.into_values().collect();
    all.artists.sort_by(|a, b| b.seconds.total_cmp(&a.seconds).then_with(|| a.name.cmp(&b.name)));
    all
}

/// Follows the music and says when a listen is over, or a part of a long one. Only time in which
/// the song really went on counts: no pauses, no jumps.
#[derive(Default)]
pub struct Follower {
    track: Option<Track>,
    length: f64,
    began: (i64, i32),
    /// Heard of the song so far, and how much of that is not written down yet.
    heard: f64,
    fresh: f64,
    counted: bool,
    play: bool,
    last: Option<(f64, Instant)>,
}
/// Less than this isn't worth a line.
const LEAST: f64 = 5.;
/// A long mix is written down in parts, so that little is lost if the computer goes off.
const PART: f64 = 300.;
impl Follower {
    /// `song` is the one in the player with its length, `position` where it is, `None` while it
    /// doesn't sound.
    pub fn follow(&mut self, song: Option<(&Track, f64)>, position: Option<f64>, speed: f64, at: Instant, now: (i64, i32)) -> Option<Listen> {
        let same = self.track.as_ref().map(|t| &t.id) == song.map(|(t, _)| &t.id);
        // Repeated: back at the start after it counted.
        let again = same && self.counted && position.is_some_and(|p| p < 5. && self.last.is_none_or(|(was, _)| was > p + 20.));
        let mut done = None;
        if !same || again {
            done = self.take(now);
            *self = Self { track: song.map(|(t, _)| t.clone()), began: now, ..Self::default() };
        }
        let Some((_, length)) = song else { return done };
        // The length can come after the start.
        if length > 0. { self.length = length; }
        let Some(position) = position else { self.last = None; return done };
        if let Some((was, then)) = self.last.filter(|(was, _)| position > *was) {
            let passed = at.saturating_duration_since(then).as_secs_f64().min((position - was) / speed.max(0.1));
            if self.fresh == 0. { self.began = now; }
            self.heard += passed;
            self.fresh += passed;
        }
        self.last = Some((position, at));
        // Half a song or four minutes; of a song of unknown length, half a minute.
        let enough = if self.length > 0. { (self.length / speed.max(0.1) / 2.).min(240.) } else { 30. };
        if !self.counted && self.heard >= enough.max(LEAST) { self.counted = true; self.play = true; }
        if done.is_none() && self.fresh >= PART { done = self.take(now); }
        done
    }
    /// What was heard since the last time, if it is enough to write down.
    pub fn take(&mut self, now: (i64, i32)) -> Option<Listen> {
        let track = self.track.clone()?;
        if self.fresh < LEAST && !self.play { return None; }
        let listen = Listen { at: self.began.0, zone: self.began.1, seconds: (self.fresh * 10.).round() as f32 / 10., play: self.play, track };
        self.fresh = 0.;
        self.play = false;
        self.began = now;
        Some(listen)
    }
}

fn folder() -> PathBuf {
    // Previews show the listens they are given.
    let args: Vec<String> = std::env::args().collect();
    if let Some(given) = args.iter().position(|a| a == "--preview-stats").and_then(|i| args.get(i + 1)) { return given.into(); }
    crate::native::data_dir().join("listening")
}
/// Goes up whenever something was written or forgotten.
static VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
pub fn version() -> u64 { VERSION.load(std::sync::atomic::Ordering::SeqCst) }
fn changed() { VERSION.fetch_add(1, std::sync::atomic::Ordering::SeqCst); }
/// One at a time at the files.
static FILES: Mutex<()> = Mutex::new(());

pub fn write(listen: &Listen) { let _held = FILES.hold(); if write_to(&folder(), listen).is_ok() { changed(); } }
fn write_to(folder: &Path, listen: &Listen) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let mut file = std::fs::OpenOptions::new().append(true).create(true).open(folder.join(format!("{}.jsonl", date(listen.local().0).0)))?;
    // The line starts with its own break: one that a power cut left unfinished spoils no other.
    file.write_all(format!("\n{}", serde_json::to_string(listen)?).as_bytes())
}
fn read_from(folder: &Path, year: i32) -> Vec<Listen> {
    std::fs::read(folder.join(format!("{year}.jsonl"))).map(|b| b.split(|b| *b == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).collect()).unwrap_or_default()
}
/// A year's listens. Reads a file, so not for the UI thread.
pub fn read(year: i32) -> Vec<Listen> { let _held = FILES.hold(); read_from(&folder(), year) }
/// The years with listens, in order.
pub fn years() -> Vec<i32> {
    let mut years: Vec<i32> = std::fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|f| f.file_name().to_str()?.strip_suffix(".jsonl")?.parse().ok()).collect();
    years.sort_unstable();
    years
}
/// Forgets every listen.
pub fn forget() {
    let _held = FILES.hold();
    for year in years() { let _ = std::fs::remove_file(folder().join(format!("{year}.jsonl"))); }
    changed();
}
/// Whether listens are written down: they are, unless the person turned it off.
pub fn on() -> bool { !folder().join("off").exists() }
pub fn turn(on: bool) {
    let off = folder().join("off");
    if on { let _ = std::fs::remove_file(off); } else { let _ = std::fs::create_dir_all(folder()); let _ = std::fs::write(off, ""); }
}

/// "3 h 20 min", "45 min".
pub fn time(seconds: f64) -> String {
    let minutes = (seconds / 60.).round() as u64;
    match (minutes / 60, minutes % 60) { (0, m) => format!("{m} min"), (h, 0) => format!("{} h", count(h)), (h, m) if h < 100 => format!("{h} h {m} min"), (h, _) => format!("{} h", count(h)) }
}
/// "1,284"
pub fn count(n: u64) -> String {
    let digits = n.to_string();
    digits.char_indices().flat_map(|(i, c)| (i > 0 && (digits.len() - i) % 3 == 0).then_some(',').into_iter().chain([c])).collect()
}
pub fn counted(n: u64, one: &str, many: &str) -> String { if n == 1 { format!("1 {one}") } else { format!("{} {many}", count(n)) } }

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn track(id: &str, title: &str, artist: &str) -> Track { Track { id: id.into(), title: title.into(), artist: artist.into(), image: format!("{id}.jpg"), ..Default::default() } }
    fn listen(when: (i32, u32, u32, i64), seconds: f32, t: &Track) -> Listen { Listen { at: day(when.0, when.1, when.2) * 86400 + when.3 * 3600 - 330 * 60, zone: 330, seconds, play: seconds >= 60., track: t.clone() } }

    #[test]
    fn dates_go_both_ways() {
        for (d, when) in [(0, (1970, 1, 1)), (20_819, (2027, 1, 1)), (11_016, (2000, 2, 29)), (-1, (1969, 12, 31))] { assert_eq!((date(d), day(when.0, when.1, when.2)), (when, d)); }
        for d in 10_000..30_000 { let (y, m, n) = date(d); assert_eq!(day(y, m, n), d); }
        assert_eq!(Period { year: 2028, month: 2 }.days().1, 29);
        assert_eq!((Period { year: 2027, month: 0 }.days().1, Period { year: 2027, month: 12 }.days().1), (365, 31));
        assert_eq!((Period { year: 2027, month: 1 }.step(-1), Period { year: 2027, month: 0 }.step(1)), (Period { year: 2026, month: 12 }, Period { year: 2028, month: 0 }));
    }

    /// Plays a song in steps of a second.
    fn play(f: &mut Follower, clock: &mut Instant, t: &Track, length: f64, from: f64, to: f64) -> Vec<Listen> {
        let mut done = Vec::new();
        let mut at = from;
        while at <= to { done.extend(f.follow(Some((t, length)), Some(at), 1., *clock, (1000, 0))); at += 1.; *clock += Duration::from_secs(1); }
        done
    }
    #[test]
    fn listens_are_as_long_as_the_music_was_heard() {
        let (mut f, mut clock) = (Follower::default(), Instant::now());
        let (one, two) = (track("1", "One", "A"), track("2", "Two", "A"));
        assert!(play(&mut f, &mut clock, &one, 200., 0., 120.).is_empty());
        // A pause and a jump are not heard.
        f.follow(Some((&one, 200.)), None, 1., clock, (1000, 0));
        clock += Duration::from_secs(900);
        assert!(play(&mut f, &mut clock, &one, 200., 190., 200.).is_empty());
        let done = play(&mut f, &mut clock, &two, 200., 0., 3.);
        assert_eq!(done.iter().map(|l| (l.track.id.as_str(), l.seconds, l.play)).collect::<Vec<_>>(), [("1", 130., true)]);
        // Three seconds of the other are nothing.
        assert_eq!(f.follow(None, None, 1., clock, (1000, 0)), None);
    }
    #[test]
    fn a_repeated_song_is_two_plays_and_a_long_mix_is_one() {
        let (mut f, mut clock) = (Follower::default(), Instant::now());
        let one = track("1", "One", "A");
        play(&mut f, &mut clock, &one, 200., 0., 199.);
        assert_eq!(play(&mut f, &mut clock, &one, 200., 0., 150.).iter().filter(|l| l.play).count(), 1);
        assert!(f.take((0, 0)).is_some_and(|l| l.play && l.seconds == 150.));
        assert_eq!(f.take((0, 0)), None);
        let mut f = Follower::default();
        let mut parts = play(&mut f, &mut clock, &one, 3600., 0., 3600.);
        parts.extend(f.take((0, 0)));
        assert_eq!((parts.len(), parts.iter().filter(|l| l.play).count(), parts.iter().map(|l| l.seconds).sum::<f32>()), (12, 1, 3600.));
    }
    #[test]
    fn at_double_speed_time_is_what_the_clock_says() {
        let (mut f, mut clock) = (Follower::default(), Instant::now());
        let one = track("1", "One", "A");
        for i in 0..=50 { f.follow(Some((&one, 200.)), Some(i as f64 * 2.), 2., clock, (0, 0)); clock += Duration::from_secs(1); }
        assert_eq!(f.take((0, 0)).map(|l| (l.seconds, l.play)), Some((50., true)));
    }

    #[test]
    fn a_month_and_a_year_add_up() {
        let (a, b) = (track("1", "Yellow", "Coldplay"), track("2", "Hymn", "Coldplay, Beyoncé"));
        let (again, duo) = (Track { id: "spotify:track:9".into(), ..a.clone() }, track("3", "The Boxer", "Simon & Garfunkel"));
        let all = [listen((2027, 1, 1, 0), 200., &a), listen((2027, 1, 2, 23), 100., &again), listen((2027, 1, 3, 23), 250., &b), listen((2027, 1, 5, 9), 30., &duo), listen((2027, 2, 1, 9), 400., &duo), listen((2026, 12, 31, 9), 400., &duo)];
        let month = add_up(&all, Period { year: 2027, month: 1 });
        assert_eq!((month.seconds, month.plays, month.active(), month.streak(), month.busiest(), month.peak_hour()), (580., 3, 4, 3, Some(2), Some(23)));
        assert_eq!(month.songs.iter().map(|s| (s.track.title.as_str(), s.plays, s.seconds)).collect::<Vec<_>>(), [("Yellow", 2, 300.), ("Hymn", 1, 250.), ("The Boxer", 0, 30.)]);
        assert_eq!(month.artists.iter().map(|s| (s.name.as_str(), s.seconds)).collect::<Vec<_>>(), [("Coldplay", 550.), ("Simon & Garfunkel", 30.)]);
        assert_eq!(month.artists[0].image, "1.jpg");
        let year = add_up(&all, Period { year: 2027, month: 0 });
        assert_eq!((year.seconds, year.months[0], year.months[1], year.days.len()), (980., 580., 400., 365));
        assert_eq!(add_up(&[], Period { year: 2027, month: 1 }).busiest(), None);
    }
    #[test]
    fn a_torn_line_spoils_no_other() {
        let dir = std::env::temp_dir().join(format!("skewplay-stats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let one = listen((2027, 1, 1, 0), 200., &track("1", "Yellow \"live\"\n", "Coldplay"));
        write_to(&dir, &one).unwrap();
        let file = dir.join("2027.jsonl");
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str("\n{\"at\":17987");
        std::fs::write(&file, text).unwrap();
        write_to(&dir, &one).unwrap();
        assert_eq!(read_from(&dir, 2027), [one.clone(), one]);
        // Listens go by the day it was there and then: this one began in 2026 by UTC.
        assert!(read_from(&dir, 2026).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn numbers_read_well() {
        assert_eq!([time(20.), time(3600.), time(12_000.), time(4_500_000.)], ["0 min", "1 h", "3 h 20 min", "1,250 h"]);
        assert_eq!([counted(1, "song", "songs"), counted(1234, "song", "songs")], ["1 song", "1,234 songs"]);
    }
}
