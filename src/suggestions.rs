//! What is offered under the search field while someone types: words to search for, and songs,
//! artists and albums to go to at once. What the person knows comes from this computer without a
//! wait; the rest follows from the service.
use crate::matching::{key, Names, Wanted};
use crate::model::Track;
use std::{collections::{HashMap, HashSet}, time::{Duration, Instant}};

/// A pause in typing this long asks the service.
const PAUSE: Duration = Duration::from_millis(130);
const WORDS: usize = 5;
const THINGS: usize = 4;
const RECENT: usize = 20;
const SHOWN_RECENT: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Words { text: String, recent: bool },
    Thing(Track),
}
impl Item {
    fn same(&self, other: &Item) -> bool { match (self, other) { (Item::Words { text: a, .. }, Item::Words { text: b, .. }) => a.eq_ignore_ascii_case(b), (Item::Thing(a), Item::Thing(b)) => a.id == b.id, _ => false } }
}
pub type Answer = (Vec<String>, Vec<Track>);

pub struct Suggestions {
    pub items: Vec<Item>,
    pub selected: Option<usize>,
    pub open: bool,
    query: String,
    /// Which service is asked, so that its answers aren't shown for another.
    place: bool,
    local: Vec<Track>,
    remote: Answer,
    recent: Vec<String>,
    cache: HashMap<(bool, String), Answer>,
    generation: u64,
    edited: Instant,
    asked: Option<u64>,
    /// Requests under way. Two at most: the second one is for what was typed meanwhile.
    flights: Vec<(u64, bool, String)>,
}
impl Default for Suggestions {
    fn default() -> Self { Self { items: Vec::new(), selected: None, open: false, query: String::new(), place: false, local: Vec::new(), remote: Default::default(), recent: Vec::new(), cache: HashMap::new(), generation: 0, edited: Instant::now(), asked: None, flights: Vec::new() } }
}
impl Suggestions {
    /// The words searched for before, from the last time.
    pub fn with_recent(recent: Vec<String>) -> Self { Self { recent, ..Default::default() } }
    pub fn recent(&self) -> &[String] { &self.recent }
    /// The words in the field are now `query`. `local` is what fits them on this computer.
    pub fn edit(&mut self, query: &str, spotify: bool, local: Vec<Track>, now: Instant) {
        self.query = query.trim().to_owned();
        if std::mem::replace(&mut self.place, spotify) != spotify { self.remote = Default::default(); }
        self.local = local;
        self.generation = self.generation.wrapping_add(1);
        (self.edited, self.asked, self.selected, self.open) = (now, None, None, true);
        match self.cache.get(&(spotify, self.query.to_lowercase())) {
            Some(known) => { self.remote = known.clone(); self.asked = Some(self.generation); }
            // What came for fewer letters stays as long as it fits, so that the list doesn't blink.
            None => self.keep_fitting(),
        }
        self.rebuild();
    }
    fn keep_fitting(&mut self) {
        let wanted = Wanted::new(&self.query, true);
        let q = self.query.to_lowercase();
        if q.is_empty() { self.remote = Default::default(); return; }
        self.remote.0.retain(|t| t.to_lowercase().starts_with(&q));
        self.remote.1.retain(|t| wanted.fits(&Names::of(t)) >= 0.5);
    }
    fn rebuild(&mut self) {
        let q = self.query.to_lowercase();
        let before = self.selected.and_then(|i| self.items.get(i)).cloned();
        let mut items = Vec::new();
        if q.is_empty() {
            items.extend(self.recent.iter().take(SHOWN_RECENT).map(|t| Item::Words { text: t.clone(), recent: true }));
        } else {
            let mut seen = HashSet::new();
            // Searched for before and begun again: most likely meant again.
            let again = self.recent.iter().filter(|t| t.to_lowercase().starts_with(&q)).take(2).map(|t| (t, true));
            let words = again.chain(self.remote.0.iter().map(|t| (t, false))).filter(|(t, _)| !t.trim().is_empty() && seen.insert(t.trim().to_lowercase()));
            items.extend(words.take(WORDS).map(|(t, recent)| Item::Words { text: t.trim().into(), recent }));
            if items.is_empty() { items.push(Item::Words { text: self.query.clone(), recent: false }); }
            let mut seen = HashSet::new();
            let things = self.local.iter().take(2).chain(&self.remote.1).chain(self.local.iter().skip(2));
            items.extend(things.filter(|t| seen.insert(if t.is_collection() { t.id.clone() } else { key(t) })).take(THINGS).cloned().map(Item::Thing));
        }
        self.items = items;
        self.selected = before.and_then(|b| self.items.iter().position(|i| i.same(&b)));
    }
    /// What to ask the service now, and whether that is Spotify.
    pub fn request(&mut self, now: Instant, online: bool) -> Option<(u64, String, bool)> {
        if !online || !self.wanting() || now.saturating_duration_since(self.edited) < PAUSE { return None; }
        self.asked = Some(self.generation);
        self.flights.push((self.generation, self.place, self.query.clone()));
        Some((self.generation, self.query.clone(), self.place))
    }
    fn wanting(&self) -> bool { self.open && self.query.chars().count() >= 2 && self.flights.len() < 2 && self.asked != Some(self.generation) }
    /// How long until the typed words are looked up, if they still need to be.
    pub fn due(&self, now: Instant) -> Option<Duration> {
        self.wanting().then(|| (PAUSE + Duration::from_millis(5)).saturating_sub(now.saturating_duration_since(self.edited)).max(Duration::from_millis(10)))
    }
    pub fn receive(&mut self, generation: u64, result: Result<Answer, String>) {
        let Some(at) = self.flights.iter().position(|f| f.0 == generation) else { return };
        let (_, place, query) = self.flights.remove(at);
        let Ok(answer) = result else { return };
        if self.cache.len() >= 64 { self.cache.clear(); }
        self.cache.insert((place, query.to_lowercase()), answer.clone());
        if place != self.place || !self.query.to_lowercase().starts_with(&query.to_lowercase()) { return; }
        if generation == self.generation { self.remote = answer; }
        // The answer for fewer letters is better than none, until that for all of them is here.
        else if self.remote.0.is_empty() && self.remote.1.is_empty() { self.remote = answer; self.keep_fitting(); }
        else { return; }
        self.rebuild();
    }
    pub fn step(&mut self, back: bool) {
        let n = self.items.len();
        if n == 0 { return; }
        self.selected = match (self.selected, back) { (None, true) => Some(n - 1), (None, false) => Some(0), (Some(i), true) => i.checked_sub(1), (Some(i), false) => Some(i + 1).filter(|i| *i < n) };
    }
    pub fn chosen(&self) -> Option<Item> { self.selected.and_then(|i| self.items.get(i)).cloned() }
    pub fn remember(&mut self, query: &str) {
        let q = query.trim();
        self.open = false;
        if q.is_empty() { return; }
        self.recent.retain(|s| s.to_lowercase() != q.to_lowercase());
        self.recent.insert(0, q.into());
        self.recent.truncate(RECENT);
    }
    /// Takes one out of the words searched for before, or all of them.
    pub fn forget(&mut self, query: Option<&str>) {
        match query { Some(q) => self.recent.retain(|s| s != q), None => self.recent.clear() }
        self.selected = None;
        self.rebuild();
    }
    /// Another account gets answers of its own.
    pub fn clear_account(&mut self) {
        self.cache.clear();
        self.flights.clear();
        self.remote = Default::default();
        self.generation = self.generation.wrapping_add(1);
        (self.asked, self.open) = (None, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ms(n: u64) -> Duration { Duration::from_millis(n) }
    fn song(title: &str, artist: &str) -> Track { Track { id: format!("{title}{artist}"), title: title.into(), artist: artist.into(), ..Default::default() } }
    fn names(s: &Suggestions) -> Vec<String> { s.items.iter().map(|i| match i { Item::Words { text, .. } => text.clone(), Item::Thing(t) => format!("♪{}", t.title) }).collect() }
    #[test]
    fn a_pause_asks_and_two_requests_at_most_are_under_way() {
        let now = Instant::now();
        let mut s = Suggestions::default();
        s.edit("shape", false, vec![], now);
        assert!(s.request(now, true).is_none());
        let (first, ..) = s.request(now + ms(200), true).unwrap();
        s.edit("shape of", false, vec![], now);
        let (second, ..) = s.request(now + ms(200), true).unwrap();
        s.edit("shape of y", false, vec![], now);
        assert!(s.request(now + ms(200), true).is_none() && s.due(now).is_none());
        // The first answer shows what still fits; the next one is asked for.
        s.receive(first, Ok((vec!["shape".into(), "shape of you".into()], vec![song("Shape of You", "Ed Sheeran"), song("Shapes", "X")])));
        assert_eq!(names(&s), ["shape of you", "♪Shape of You"]);
        assert!(s.request(now + ms(200), true).is_some());
        s.receive(second, Ok((vec!["shape of my heart".into()], vec![])));
        assert_eq!(names(&s), ["shape of you", "♪Shape of You"]);
    }
    #[test]
    fn what_fits_stays_while_typing_goes_on() {
        let now = Instant::now();
        let mut s = Suggestions::default();
        s.edit("hal", false, vec![], now);
        let (g, ..) = s.request(now + ms(200), true).unwrap();
        s.receive(g, Ok((vec!["halo".into(), "halsey".into()], vec![song("Halo", "Beyoncé")])));
        s.step(false);
        s.edit("halo", false, vec![], now);
        assert_eq!(names(&s), ["halo", "♪Halo"]);
        assert!(s.chosen().is_none());
        // Typed back: known already.
        s.edit("hal", false, vec![], now);
        assert_eq!(names(&s).len(), 3);
        assert!(s.request(now + ms(200), true).is_none());
        // Beside Spotify its own answers count.
        s.edit("hal", true, vec![], now);
        assert_eq!(names(&s), ["hal"]);
        assert!(s.request(now + ms(200), true).unwrap().2);
    }
    #[test]
    fn own_songs_come_at_once_and_once() {
        let now = Instant::now();
        let mut s = Suggestions::default();
        s.edit("बर", false, vec![song("बरसात", "A")], now);
        assert_eq!(names(&s), ["बर", "♪बरसात"]);
        let (g, ..) = s.request(now + ms(200), true).unwrap();
        s.receive(g, Ok((vec!["बरसात".into(), " बरसात".into()], vec![Track { id: "other".into(), ..song("बरसात", "A") }])));
        assert_eq!(names(&s), ["बरसात", "♪बरसात"]);
    }
    #[test]
    fn searches_from_before_can_be_chosen_and_forgotten() {
        let mut s = Suggestions::with_recent(vec!["Faded".into()]);
        s.remember("Shape of You");
        s.remember("faded");
        s.edit("", false, vec![], Instant::now());
        assert_eq!(names(&s), ["faded", "Shape of You"]);
        s.step(true);
        assert_eq!(s.chosen(), Some(Item::Words { text: "Shape of You".into(), recent: true }));
        // Past the end is what was typed again.
        s.step(false);
        assert!(s.chosen().is_none());
        s.step(false);
        assert_eq!(s.selected, Some(0));
        s.forget(Some("faded"));
        assert_eq!(names(&s), ["Shape of You"]);
        s.forget(None);
        assert!(s.items.is_empty() && s.recent().is_empty());
    }
    #[test]
    fn a_closed_list_stays_closed() {
        let now = Instant::now();
        let mut s = Suggestions::default();
        s.edit("fade", false, vec![], now);
        let (g, ..) = s.request(now + ms(200), true).unwrap();
        s.open = false;
        s.receive(g, Ok((vec!["faded".into()], vec![])));
        assert!(!s.open);
    }
}
