//! What someone likes, learned on this computer from what they played, how often, when, and what
//! they skipped. Nothing of it is sent anywhere.
use crate::hold::Hold;
use crate::matching::key;
use crate::model::{Recent, Track};
use crate::stats::{self, Listen};
use crate::transfer::people;
use crate::{lyrics, presentation};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const DAY: f32 = 86_400.;
/// After this many days a play counts half.
const HALF: f32 = 45.;
/// What is heard for less than this was skipped.
const SKIP: f32 = 30.;

/// A quarter of the day, by the clock on the wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part(pub usize);
impl Part {
    pub fn of_hour(hour: i64) -> Self { Self(match hour { 5..=10 => 0, 11..=16 => 1, 17..=21 => 2, _ => 3 }) }
    pub fn at(at: i64, zone: i32) -> Self { Self::of_hour((at + zone as i64 * 60).rem_euclid(86_400) / 3600) }
    pub fn title(self) -> &'static str { ["For your mornings", "For your afternoons", "For your evenings", "For late at night"][self.0] }
}

/// What is known of one song.
#[derive(Clone, Debug, Default)]
pub struct Heard {
    pub track: Track,
    /// Plays, where old ones count less; all of them; those of the last 30 days.
    pub now: f32,
    pub ever: f32,
    pub month: f32,
    pub last: i64,
    pub skips: f32,
    /// Plays in each part of the day.
    pub parts: [f32; 4],
}
#[derive(Clone, Debug, Default)]
pub struct Taste {
    pub songs: HashMap<String, Heard>,
    /// From 0 to 1, by plain name.
    artists: HashMap<String, f32>,
    off: Off,
    off_artists: HashSet<String>,
}
impl Taste {
    pub fn learn(listens: &[Listen], recent: &[Recent], off: &Off, now: i64) -> Self {
        let mut taste = Self { off: off.clone(), ..Default::default() };
        let mut add = |track: &Track, at: i64, zone: i32, play: bool, skip: bool| {
            let heard = taste.songs.entry(key(track)).or_default();
            if heard.track.id.is_empty() || at >= heard.last { heard.track = track.clone(); heard.last = heard.last.max(at); }
            let days = (now - at).max(0) as f32 / DAY;
            let weight = 0.5_f32.powf(days / HALF);
            if skip { heard.skips += weight; }
            if play { heard.now += weight; heard.ever += 1.; heard.parts[Part::at(at, zone).0] += 1.; if days <= 30. { heard.month += 1.; } }
        };
        let mut counted = HashSet::new();
        for l in listens {
            counted.insert(key(&l.track));
            add(&l.track, l.at, l.zone, l.play, !l.play && l.seconds < SKIP);
        }
        // The history goes back further than the counts do, which began with a later version.
        let zone = listens.last().map_or_else(|| stats::now().1, |l| l.zone);
        for r in recent.iter().filter(|r| !counted.contains(&key(&r.track))) { add(&r.track, r.played_at as i64, zone, true, false); }
        let mut artists: HashMap<String, f32> = HashMap::new();
        for heard in taste.songs.values() {
            for (i, name) in people(&presentation::artist(&heard.track)).into_iter().enumerate() {
                // A guest says less than the one whose song it is.
                let part = if i == 0 { 1. } else { 0.5 };
                // Ten plays of one song say less than one play of ten.
                *artists.entry(name).or_default() += part * (heard.now.sqrt() - 0.5 * heard.skips);
            }
        }
        let most = artists.values().copied().fold(1., f32::max);
        taste.artists = artists.into_iter().filter(|(_, v)| *v > 0.).map(|(k, v)| (k, (v / most).sqrt())).collect();
        taste.off_artists = taste.off.artists();
        taste
    }
    pub fn set_off(&mut self, track: &Track, on: bool) {
        self.off.set(track, on);
        self.off_artists = self.off.artists();
    }
    pub fn is_empty(&self) -> bool { self.songs.is_empty() }
    pub fn heard(&self, track: &Track) -> Option<&Heard> { self.songs.get(&key(track)) }
    pub fn artist(&self, track: &Track) -> f32 {
        // An artist's own page says who it is in its title.
        let credit = if track.id.starts_with("browse:UC") || track.id.starts_with("browse:spotify:artist:") { track.title.clone() } else { presentation::artist(track) };
        people(&credit).iter().filter_map(|p| self.artists.get(p)).copied().fold(0., f32::max)
    }
    /// Whether it should never be suggested: turned down, or skipped again and again.
    pub fn refuses(&self, track: &Track) -> bool {
        if track.is_collection() { return false; }
        let key = key(track);
        self.off.songs.contains_key(&key)
            || self.songs.get(&key).is_some_and(|h| h.skips >= 2. && h.skips > h.now)
            || !self.off_artists.is_empty() && people(&presentation::artist(track)).first().is_some_and(|a| self.off_artists.contains(a))
    }
    /// From -1 to 1.
    pub fn liking(&self, track: &Track) -> f32 {
        if self.refuses(track) { return -1.; }
        let song = if track.is_collection() { None } else { self.heard(track) };
        let (plays, skips) = song.map_or((0., 0.), |h| (((1. + h.now).ln() / 11_f32.ln()).min(1.), h.skips / (h.now + h.skips + 1.)));
        0.6 * self.artist(track) + 0.4 * plays - 0.5 * skips
    }
    /// The name of a song's artist to say to people: "Coldplay" of "Coldplay, Beyoncé".
    pub fn lead(&self, track: &Track) -> String {
        let credit = presentation::artist(track);
        let known = self.songs.values().map(|h| presentation::artist(&h.track).to_lowercase()).collect();
        stats::lead(&credit, &known).to_owned()
    }
}

/// Songs the person doesn't want suggested, by key, with their first artist.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Off { pub songs: HashMap<String, String> }
impl Off {
    fn set(&mut self, track: &Track, on: bool) {
        if on { self.songs.insert(key(track), people(&presentation::artist(track)).first().cloned().unwrap_or_default()); } else { self.songs.remove(&key(track)); }
    }
    /// Someone who turns down three songs of an artist means the artist.
    fn artists(&self) -> HashSet<String> {
        let mut count: HashMap<&String, usize> = HashMap::new();
        for artist in self.songs.values() { *count.entry(artist).or_default() += 1; }
        count.into_iter().filter(|(a, n)| *n >= 3 && !a.is_empty()).map(|(a, _)| a.clone()).collect()
    }
}
static OFF: std::sync::Mutex<Option<Off>> = std::sync::Mutex::new(None);
fn off_file() -> std::path::PathBuf { crate::native::data_dir().join("not-suggested.json") }
pub fn off() -> Off { OFF.hold().get_or_insert_with(|| std::fs::read(off_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()).clone() }
pub fn refuse(track: &Track, on: bool) {
    let mut all = off();
    all.set(track, on);
    if let Ok(bytes) = serde_json::to_vec(&all) { let _ = crate::store::write(&off_file(), &bytes); }
    *OFF.hold() = Some(all);
}

/// The listens of the last two years. Reads files, so not for the UI thread.
pub fn read(recent: &[Recent]) -> Taste {
    let (year, ..) = stats::today();
    let mut listens = stats::read(year - 1);
    listens.extend(stats::read(year));
    Taste::learn(&listens, recent, &off(), stats::now().0)
}
pub fn name(track: &Track) -> String { lyrics::clean(track).0 }

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub const NOW: i64 = 1_798_797_600;
    pub fn song(title: &str, artist: &str) -> Track { Track { id: format!("{title}-{artist}"), title: title.into(), artist: artist.into(), seconds: 200, ..Default::default() } }
    pub fn listen(t: &Track, days: f32, play: bool) -> Listen { Listen { at: NOW - (days * DAY) as i64, zone: 0, seconds: if play { 190. } else { 9. }, play, track: t.clone() } }

    #[test]
    fn what_is_played_often_and_lately_is_liked_most() {
        let (a, b, c) = (song("A", "One"), song("B", "Two"), song("C", "Three"));
        let mut all: Vec<_> = (0..8).map(|d| listen(&a, d as f32, true)).collect();
        all.extend((0..8).map(|d| listen(&b, 400. + d as f32, true)));
        all.extend([listen(&c, 1., false), listen(&c, 2., false), listen(&c, 3., false)]);
        let taste = Taste::learn(&all, &[], &Off::default(), NOW);
        assert!(taste.liking(&a) > 0.8 && taste.liking(&b) < 0.3 && taste.liking(&b) > 0., "{} {}", taste.liking(&a), taste.liking(&b));
        assert!(taste.refuses(&c) && !taste.refuses(&b));
        // Another song by someone who is played a lot, also as a guest.
        assert!(taste.liking(&song("New", "Someone, One")) > 0.5);
        assert_eq!(taste.liking(&song("New", "Stranger")), 0.);
    }
    #[test]
    fn the_history_counts_where_nothing_was_counted() {
        let (a, b) = (song("A", "One"), song("B", "Two"));
        let recent: Vec<_> = [&a, &b].iter().map(|t| Recent { track: (*t).clone(), played_at: NOW as u64 - 50 }).collect();
        let taste = Taste::learn(&[listen(&a, 3., true)], &recent, &Off::default(), NOW);
        assert_eq!((taste.heard(&a).unwrap().ever, taste.heard(&b).unwrap().ever), (1., 1.));
    }
    #[test]
    fn what_was_turned_down_stays_away() {
        let mut off = Off::default();
        for t in ["A", "B", "C"] { off.songs.insert(key(&song(t, "Loud")), "loud".into()); }
        let taste = Taste::learn(&[], &[], &off, NOW);
        assert!(taste.refuses(&song("A", "Loud")) && taste.refuses(&song("Another", "Loud")) && !taste.refuses(&song("A", "Quiet")));
    }
    #[test]
    fn hours_go_to_their_part_of_the_day() {
        assert_eq!([6, 12, 18, 23, 3].map(|h| Part::of_hour(h).0), [0, 1, 2, 3, 3]);
        assert_eq!(Part::at(NOW, 330), Part::of_hour((10 * 60 + 330) / 60));
    }
}
