//! One search over YouTube Music, Spotify and the person's own music. Each place answers in its
//! own order; what fits the words best and what the person likes settle the order of all of them,
//! and a song that several places have is one row.
use crate::matching::{key, versions, Names, Wanted};
use crate::model::{Kind, Page, Track};
use crate::taste::Taste;
use crate::transfer::{people, pick, plain};
use crate::{music, spotify};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Where to look.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash, serde::Deserialize)]
pub enum Place { #[default] Everywhere, YouTube, Spotify, Files }
impl Place {
    pub fn name(self) -> &'static str { match self { Self::Everywhere => "Everywhere", Self::YouTube => "YouTube Music", Self::Spotify => "Spotify", Self::Files => "On this PC" } }
    pub fn of(track: &Track) -> Self { if track.is_spotify() { Self::Spotify } else if track.id.starts_with("file:") { Self::Files } else { Self::YouTube } }
}

/// What one place found.
#[derive(Clone, Default, Debug, serde::Deserialize)]
#[serde(default)]
pub struct Part {
    pub place: Place,
    pub songs: Vec<Track>,
    pub albums: Vec<Track>,
    pub artists: Vec<Track>,
    pub playlists: Vec<Track>,
    /// What the place itself thinks is meant.
    pub best: Option<Track>,
    /// "Did you mean".
    pub meant: Option<String>,
    /// The rest of the list, when only one kind was asked for.
    pub more: Option<String>,
}
/// What to show.
#[derive(Clone, Default, Debug)]
pub struct Found {
    pub best: Option<Track>,
    pub songs: Vec<Track>,
    pub albums: Vec<Track>,
    pub artists: Vec<Track>,
    pub playlists: Vec<Track>,
    /// The same song or album in other places, by the id of the one that is shown.
    pub also: HashMap<String, Vec<Track>>,
    pub meant: Option<String>,
    pub more: Option<String>,
    /// Places that didn't answer, and why.
    pub missing: Vec<(Place, String)>,
    /// How many answers are in this.
    parts: usize,
}
impl Found {
    pub fn is_empty(&self) -> bool { self.songs.is_empty() && self.albums.is_empty() && self.artists.is_empty() && self.playlists.is_empty() }
}

/// Own files sound best and need no connection; Spotify needs its own player.
fn rank(t: &Track) -> u8 { match Place::of(t) { Place::Files => 0, Place::Spotify => 2, _ => 1 } }

/// How well something fits: the words, where its place put it, and how much it is liked.
fn score(words: &Wanted, asked: &HashSet<&str>, taste: &Taste, place: usize, t: &Track) -> f32 {
    let fit = words.covers(&Names::of(t));
    // Karaoke and slowed versions of a song nobody asked for go behind the song itself.
    let other = if t.is_collection() { 0. } else if versions(&t.title).iter().any(|v| !v.split(' ').all(|w| asked.contains(w))) { 0.3 } else { 0. };
    0.42 * fit + 0.4 / (1. + 0.14 * place as f32) + 0.16 * taste.liking(t) - other
}

/// Puts the same things together and in order.
fn gather(lists: Vec<&[Track]>, same: &dyn Fn(&Track, &Track) -> bool, words: &Wanted, taste: &Taste, also: &mut HashMap<String, Vec<Track>>) -> Vec<Track> {
    let asked: HashSet<&str> = words.whole().split(' ').collect();
    let mut all: Vec<(f32, Vec<Track>)> = Vec::new();
    for list in lists {
        for (place, t) in list.iter().enumerate() {
            let score = score(words, &asked, taste, place, t);
            match all.iter_mut().find(|(_, kept)| kept.iter().any(|k| k.id == t.id || same(k, t))) {
                // In several places: a little surer.
                Some((best, kept)) => { if !kept.iter().any(|k| Place::of(k) == Place::of(t)) { kept.push(t.clone()); *best = best.max(score) + 0.03; } }
                None => all.push((score, vec![t.clone()])),
            }
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|(_, mut kept)| {
        kept.sort_by_key(rank);
        let first = kept.remove(0);
        if !kept.is_empty() { also.insert(first.id.clone(), kept); }
        first
    }).collect()
}
fn same_song(a: &Track, b: &Track) -> bool {
    // Clean and explicit are two songs to those who look for one of them.
    if Place::of(a) == Place::of(b) { return a.explicit == b.explicit && key(a) == key(b); }
    key(a) == key(b) || pick(a, vec![b.clone()]).is_some_and(|(_, sure)| sure)
}
/// An album's artist without the kind and the year beside it.
fn album_by(t: &Track) -> Vec<String> { t.artist.split(['•', '·']).filter(|p| !p.trim().is_empty() && !["album", "single", "ep"].contains(&p.trim().to_lowercase().as_str()) && p.trim().parse::<u32>().is_err()).flat_map(people).collect() }
fn same_album(a: &Track, b: &Track) -> bool { Place::of(a) != Place::of(b) && plain(&a.title) == plain(&b.title) && { let by = album_by(a); album_by(b).iter().any(|x| by.contains(x)) } }
fn same_artist(a: &Track, b: &Track) -> bool { Place::of(a) != Place::of(b) && plain(&a.title) == plain(&b.title) }

/// Everything that was found, as one answer.
pub fn merge(query: &str, parts: &[Part], taste: &Taste, clean: bool) -> Found {
    let words = Wanted::new(query, false);
    let allowed = |list: &[Track]| -> Vec<Track> { list.iter().filter(|t| !(clean && t.explicit)).cloned().collect() };
    let mut found = Found { meant: parts.iter().find_map(|p| p.meant.clone()), more: parts.iter().find_map(|p| p.more.clone()), ..Default::default() };
    let songs: Vec<_> = parts.iter().map(|p| allowed(&p.songs)).collect();
    let albums: Vec<_> = parts.iter().map(|p| allowed(&p.albums)).collect();
    found.songs = gather(songs.iter().map(Vec::as_slice).collect(), &same_song, &words, taste, &mut found.also);
    found.albums = gather(albums.iter().map(Vec::as_slice).collect(), &same_album, &words, taste, &mut found.also);
    found.artists = gather(parts.iter().map(|p| p.artists.as_slice()).collect(), &same_artist, &words, taste, &mut found.also);
    found.playlists = gather(parts.iter().map(|p| p.playlists.as_slice()).collect(), &|_, _| false, &words, taste, &mut found.also);
    found.best = best(&words, &found, parts, clean);
    found
}
/// The one thing that is most likely meant.
fn best(words: &Wanted, found: &Found, parts: &[Part], clean: bool) -> Option<Track> {
    let named = |t: &Track| Names::of(t).title() == words.whole();
    // Someone's whole name means them, unless the service knows a song better.
    let said = parts.iter().find_map(|p| p.best.as_ref()).filter(|t| !(clean && t.explicit));
    if let Some(said) = said {
        // The row that stands for it, so that it isn't shown twice.
        let same = |t: &&Track| t.id == said.id || !said.is_collection() && !t.is_collection() && same_song(t, said) || found.also.get(&t.id).is_some_and(|a| a.iter().any(|o| o.id == said.id));
        let row = found.songs.iter().chain(&found.albums).chain(&found.artists).chain(&found.playlists).find(same).cloned();
        if words.covers(&Names::of(said)) > 0.25 || row.is_some() { return Some(row.unwrap_or_else(|| said.clone())); }
    }
    found.artists.first().filter(|t| named(t))
        .or_else(|| found.songs.first().filter(|t| named(t) || words.fits(&Names::of(t)) > 0.8))
        .or_else(|| found.albums.first().filter(|t| named(t)))
        .or(found.songs.first()).or(found.artists.first()).or(found.albums.first()).or(found.playlists.first()).cloned()
}
/// A place that answers late adds to what is shown, without moving any of it.
pub fn add_late(shown: &mut Found, mut all: Found) {
    let settle = |old: &mut Vec<Track>, new: Vec<Track>, also: &mut HashMap<String, Vec<Track>>| {
        let have: HashSet<String> = old.iter().map(|t| t.id.clone()).collect();
        for t in new {
            if have.contains(&t.id) { continue; }
            // Now shown by another place's copy: it stays as it is, and the other one goes beside it.
            let others = also.get(&t.id).cloned().unwrap_or_default();
            if let Some(same) = others.iter().find(|o| have.contains(&o.id)) {
                let mut rest: Vec<Track> = others.iter().filter(|o| o.id != same.id).cloned().collect();
                rest.push(t.clone());
                also.insert(same.id.clone(), rest);
                also.remove(&t.id);
                continue;
            }
            old.push(t);
        }
    };
    let also = &mut all.also;
    settle(&mut shown.songs, std::mem::take(&mut all.songs), also);
    settle(&mut shown.albums, std::mem::take(&mut all.albums), also);
    settle(&mut shown.artists, std::mem::take(&mut all.artists), also);
    settle(&mut shown.playlists, std::mem::take(&mut all.playlists), also);
    shown.also = all.also;
    shown.best = shown.best.take().or(all.best);
    shown.meant = shown.meant.take().or(all.meant);
    shown.more = shown.more.take().or(all.more);
    shown.missing = all.missing;
}

/// A search as its page goes through it: the places asked, what came back, and what is shown.
#[derive(Clone, Default, Debug)]
pub struct Search {
    pub place: Place,
    /// All kinds at once.
    pub every: bool,
    pub waiting: Vec<Place>,
    pub parts: Vec<Part>,
    /// With part of the answers here, when to stop waiting for the rest.
    pub hold: Option<Instant>,
    /// What is on the page, once there is something.
    pub found: Option<Found>,
    pub missing: Vec<(Place, String)>,
}
/// How long the faster service waits for the slower one, and own songs for both.
const TOGETHER: Duration = Duration::from_millis(650);
const ALONE: Duration = Duration::from_millis(2500);
impl Search {
    pub fn new(place: Place, every: bool, waiting: Vec<Place>, own: Part, now: Instant) -> Self {
        let some = !own.songs.is_empty();
        Self { place, every, waiting, hold: some.then_some(now + ALONE), parts: if some { vec![own] } else { Vec::new() }, ..Default::default() }
    }
    /// A place has answered.
    pub fn answer(&mut self, place: Place, part: Result<Part, String>, now: Instant) {
        self.waiting.retain(|p| *p != place);
        match part {
            Ok(part) => { self.parts.push(part); let soon = now + TOGETHER; self.hold = Some(self.hold.map_or(soon, |h| h.min(soon))); }
            Err(why) => self.missing.push((place, why)),
        }
    }
    /// Brings what is shown up to date. Returns whether it has changed.
    pub fn settle(&mut self, query: &str, taste: &Taste, clean: bool, now: Instant) -> bool {
        if !self.waiting.is_empty() && self.hold.is_none_or(|h| now < h) { return false; }
        let known = self.parts.len() + self.missing.len();
        if self.found.as_ref().is_some_and(|f| f.parts == known) { return false; }
        let mut all = merge(query, &self.parts, taste, clean);
        (all.missing, all.parts) = (self.missing.clone(), known);
        match &mut self.found { Some(shown) => { add_late(shown, all); shown.parts = known; } None => self.found = Some(all) }
        true
    }
    /// How long until `settle` has something to do though nothing came.
    pub fn due(&self, now: Instant) -> Option<Duration> { self.hold.filter(|_| self.found.is_none() && !self.waiting.is_empty()).map(|h| h.saturating_duration_since(now)) }
}

fn only(place: Place, kind: Kind, page: Page) -> Part {
    let mut part = Part { place, more: page.more, ..Default::default() };
    *match kind { Kind::Songs => &mut part.songs, Kind::Albums => &mut part.albums, Kind::Artists => &mut part.artists, Kind::Playlists => &mut part.playlists } = page.tracks;
    part
}
/// Asks one place, for one kind or for all.
pub fn ask(place: Place, query: &str, kind: Option<Kind>) -> Result<Part, String> {
    match (place, kind) {
        (Place::Spotify, Some(kind)) => spotify::web::search(query, kind).map(|p| only(place, kind, p)),
        (Place::Spotify, None) => spotify::web::search_all(query).map(|[songs, albums, artists, playlists]| Part { place, songs, albums, artists, playlists, ..Default::default() }),
        (_, Some(kind)) => music::search(query, kind).map(|p| only(Place::YouTube, kind, p)),
        (_, None) => std::thread::scope(|s| {
            // The page with everything knows best what is meant, but holds three of each kind.
            let all = s.spawn(|| music::search_all(query));
            let lists: Vec<_> = Kind::ALL.into_iter().map(|k| (k, s.spawn(move || music::search(query, k)))).collect();
            let mut part = Part { place: Place::YouTube, ..Default::default() };
            let mut problem = None;
            for (kind, list) in lists {
                match list.join().unwrap_or_else(|_| Err("Search failed".into())) { Ok(page) => { let one = only(Place::YouTube, kind, page); part.songs.extend(one.songs); part.albums.extend(one.albums); part.artists.extend(one.artists); part.playlists.extend(one.playlists); } Err(e) => { problem.get_or_insert(e); } }
            }
            if let Ok(Ok((best, meant))) = all.join() { part.best = best; part.meant = meant; }
            match problem { Some(e) if part.songs.is_empty() && part.albums.is_empty() && part.artists.is_empty() && part.best.is_none() => Err(e), _ => Ok(part) }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: &str, title: &str, artist: &str, seconds: u32) -> Track { Track { id: id.into(), title: title.into(), artist: artist.into(), seconds, ..Default::default() } }
    fn ids(list: &[Track]) -> Vec<&str> { list.iter().map(|t| t.id.as_str()).collect() }
    fn youtube() -> Part {
        Part { place: Place::YouTube, songs: vec![t("k", "Halo (Karaoke Version)", "Sing It", 260), t("h", "Halo", "Beyoncé", 261), t("hv", "Halo", "Beyoncé", 262), t("l", "Halo (Live)", "Beyoncé", 300), t("o", "Halo", "Depeche Mode", 270)],
            artists: vec![t("browse:UCb", "Beyoncé", "Artist", 0)], albums: vec![t("browse:MPREi", "I AM...SASHA FIERCE", "Album • Beyoncé • 2008", 0)], ..Default::default() }
    }
    fn spotify() -> Part {
        Part { place: Place::Spotify, songs: vec![t("spotify:track:1", "Halo", "Beyoncé", 261), t("spotify:track:2", "Haloes", "New Band", 200)], artists: vec![t("browse:spotify:artist:1", "Beyoncé", "Artist", 0)], albums: vec![t("browse:spotify:album:1", "I AM...SASHA FIERCE", "Beyoncé · 2008", 0)], ..Default::default() }
    }

    #[test]
    fn a_song_from_several_places_is_one_row_and_the_song_itself_comes_first() {
        let found = merge("halo beyonce", &[youtube(), spotify()], &Taste::default(), false);
        assert_eq!(found.songs[0].id, "h");
        assert_eq!(ids(&found.also["h"]), ["spotify:track:1"]);
        assert!(!ids(&found.songs).contains(&"hv") && found.songs.iter().any(|t| t.id == "o") && found.songs.iter().any(|t| t.id == "l"));
        assert!(ids(&found.songs).iter().position(|i| *i == "k") > ids(&found.songs).iter().position(|i| *i == "h"));
        assert_eq!((found.artists.len(), found.albums.len()), (1, 1));
        assert_eq!(found.best.unwrap().id, "h");
        // Asked for, karaoke is what is meant.
        assert_eq!(merge("halo karaoke", &[youtube()], &Taste::default(), false).songs[0].id, "k");
    }
    #[test]
    fn own_files_stand_for_the_song() {
        let files = Part { place: Place::Files, songs: vec![t("file:halo.flac", "Halo", "Beyoncé", 261)], ..Default::default() };
        let found = merge("halo", &[files, youtube(), spotify()], &Taste::default(), false);
        let halo = found.songs.iter().find(|t| t.id == "file:halo.flac").unwrap();
        assert_eq!(ids(&found.also[&halo.id]), ["h", "spotify:track:1"]);
    }
    #[test]
    fn a_whole_name_means_the_artist_and_the_service_knows_best() {
        assert_eq!(merge("beyonce", &[youtube()], &Taste::default(), false).best.unwrap().id, "browse:UCb");
        // A line of the lyrics: no name has it, but the service says which song it is.
        let said = Part { best: Some(t("h", "Halo", "Beyoncé", 261)), ..youtube() };
        assert_eq!(merge("everywhere im looking now", &[said], &Taste::default(), false).best.unwrap().id, "h");
    }
    #[test]
    fn what_is_liked_comes_first_among_equals() {
        use crate::taste::{tests::{listen, NOW}, Off};
        let taste = Taste::learn(&(0..5).map(|d| listen(&t("x", "Precious", "Depeche Mode", 240), d as f32, true)).collect::<Vec<_>>(), &[], &Off::default(), NOW);
        assert_eq!(merge("halo", &[youtube()], &taste, false).songs[0].id, "o");
    }
    #[test]
    fn a_late_place_moves_nothing() {
        let taste = Taste::default();
        let mut shown = merge("halo", &[youtube()], &taste, false);
        let before = shown.clone();
        let files = Part { place: Place::Files, songs: vec![t("file:halo.flac", "Halo", "Beyoncé", 261)], ..Default::default() };
        add_late(&mut shown, merge("halo", &[youtube(), spotify(), files], &taste, false));
        assert_eq!(ids(&shown.songs)[..before.songs.len()], ids(&before.songs));
        assert!(ids(&shown.songs).contains(&"spotify:track:2") && !ids(&shown.songs).contains(&"file:halo.flac"));
        assert!(ids(&shown.also["h"]).contains(&"file:halo.flac") && ids(&shown.also["h"]).contains(&"spotify:track:1"));
        assert_eq!(shown.best.unwrap().id, before.best.unwrap().id);
    }
    #[test]
    fn explicit_songs_stay_out_when_asked() {
        let part = Part { songs: vec![Track { explicit: true, ..t("e", "Halo", "A", 1) }, t("c", "Halo", "A", 1)], ..Default::default() };
        assert_eq!(merge("halo", std::slice::from_ref(&part), &Taste::default(), false).songs.len(), 2);
        assert_eq!(ids(&merge("halo", &[part], &Taste::default(), true).songs), ["c"]);
    }
    #[test]
    fn the_faster_place_waits_a_little_for_the_slower_one() {
        let (now, taste) = (Instant::now(), Taste::default());
        let soon = now + Duration::from_millis(900);
        let mut s = Search::new(Place::Everywhere, true, vec![Place::YouTube, Place::Spotify], Part::default(), now);
        assert!(!s.settle("halo", &taste, false, soon) && s.due(now).is_none());
        s.answer(Place::YouTube, Ok(youtube()), now);
        assert!(!s.settle("halo", &taste, false, now));
        assert_eq!(s.due(now), Some(TOGETHER));
        assert!(s.settle("halo", &taste, false, soon) && !s.settle("halo", &taste, false, soon));
        s.answer(Place::Spotify, Err("No connection".into()), soon);
        assert!(s.settle("halo", &taste, false, soon));
        let found = s.found.unwrap();
        assert_eq!((found.missing.len(), found.songs.is_empty()), (1, false));
        // Own songs are there at once, but give the services time to come first.
        let own = Part { place: Place::Files, songs: vec![t("file:1", "Halo", "Beyoncé", 261)], ..Default::default() };
        let mut s = Search::new(Place::Everywhere, true, vec![Place::YouTube], own, now);
        assert!(!s.settle("halo", &taste, false, now) && s.settle("halo", &taste, false, now + ALONE));
    }
}
