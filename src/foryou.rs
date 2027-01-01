//! The rows of Home that SkewPlay makes itself, from what the person plays. Some need nothing but
//! the listens on this computer; the new songs come from radios of the songs liked best.
use crate::matching::key;
use crate::model::{HomeShelf, Track};
use crate::similar::{blend, daily, spread, Mix};
use crate::taste::{Part, Taste};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Radios are asked for again after this many seconds.
pub const FRESH: i64 = 5 * 3600;
const SEEDS: usize = 6;
/// A row with fewer songs isn't worth its place.
const FEWEST: usize = 5;
const MOST: usize = 24;
pub const PICKED: &str = "Picked for you";

/// The radios that the last picks came from.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mixes { pub at: i64, pub all: Vec<Mix> }

/// The songs that say most about the person's taste, one of each artist, with how much they say.
/// They change a little from day to day, and with `turn` whenever new picks are asked for.
pub fn seeds(taste: &Taste, day: i64, turn: u64) -> Vec<(Track, f32)> {
    let mut all: Vec<(f32, &Track)> = taste.songs.values().filter(|h| h.now > 0. && !taste.refuses(&h.track)).map(|h| {
        let chance = (daily(&key(&h.track), day.wrapping_mul(1000).wrapping_add(turn as i64)) % 1000) as f32 / 1000.;
        (taste.liking(&h.track).max(0.01) * (0.55 + 0.9 * chance), &h.track)
    }).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    let mut seen = HashSet::new();
    all.into_iter().filter(|(_, t)| seen.insert(taste.lead(t).to_lowercase())).take(SEEDS).map(|(w, t)| (t.clone(), w)).collect()
}
/// Asks for the radios, a few at a time. Those that fail are left out.
pub fn gather(seeds: Vec<(Track, f32)>, radio: &(dyn Fn(&Track) -> Result<Vec<Track>, String> + Sync)) -> Vec<Mix> {
    let mut mixes = Vec::new();
    for some in seeds.chunks(3) {
        let found: Vec<_> = std::thread::scope(|s| {
            let asked: Vec<_> = some.iter().map(|(t, _)| s.spawn(move || radio(t))).collect();
            asked.into_iter().map(|a| a.join().unwrap_or_else(|_| Err(String::new()))).collect()
        });
        mixes.extend(some.iter().zip(found).filter_map(|((seed, weight), songs)| Some(Mix { seed: seed.clone(), weight: *weight, songs: songs.ok().filter(|s| !s.is_empty())? })));
    }
    mixes
}

/// Home: the person's own rows, then the service's, those that suit them best first. Songs come
/// once.
pub fn lay(taste: &Taste, mixes: &[Mix], service: &[HomeShelf], now: i64, part: Part) -> Vec<HomeShelf> {
    let mut used: HashSet<String> = HashSet::new();
    let mut rows = Vec::new();
    let mut add = |title: String, songs: Vec<Track>, used: &mut HashSet<String>| -> bool {
        let songs: Vec<Track> = songs.into_iter().filter(|t| !used.contains(&key(t))).take(MOST).collect();
        if songs.len() < FEWEST { return false; }
        used.extend(songs.iter().map(key));
        rows.push(HomeShelf { title, tracks: songs });
        true
    };
    let pick = |score: &dyn Fn(&crate::taste::Heard) -> f32| -> Vec<Track> {
        let mut all: Vec<_> = taste.songs.values().filter(|h| !taste.refuses(&h.track)).map(|h| (score(h), h)).filter(|(s, _)| *s > 0.).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.last.cmp(&a.1.last)).then_with(|| a.1.track.id.cmp(&b.1.track.id)));
        all.into_iter().take(MOST * 2).map(|(_, h)| h.track.clone()).collect()
    };
    add(PICKED.into(), blend(mixes, taste), &mut used);
    add("On repeat".into(), pick(&|h| if h.month >= 3. { h.month } else { 0. }), &mut used);
    // Rows that start from one song each, of the artists liked best.
    let mut because: Vec<&Mix> = mixes.iter().collect();
    because.sort_by(|a, b| taste.artist(&b.seed).total_cmp(&taste.artist(&a.seed)).then(b.weight.total_cmp(&a.weight)));
    let mut because = because.into_iter().map(|m| {
        let known = HashSet::from([key(&m.seed)]);
        (format!("Because you play {}", taste.lead(&m.seed)), spread(crate::similar::choose(m.songs.clone(), taste, &known, crate::similar::Mood::Mixed), Vec::new()))
    });
    for (title, songs) in because.by_ref() { if add(title, songs, &mut used) { break; } }
    // Heard at this time of the day more than at others.
    add(part.title().into(), spread(pick(&|h| { let here = h.parts[part.0]; let all: f32 = h.parts.iter().sum(); if here >= 2. && here / all >= 0.4 && now - h.last < 45 * 86_400 { here * here / (all + 2.) } else { 0. } }), Vec::new()), &mut used);
    for (title, songs) in because.by_ref() { if add(title, songs, &mut used) { break; } }
    add("Forgotten favourites".into(), pick(&|h| if h.ever >= 4. && now - h.last > 45 * 86_400 { h.ever } else { 0. }), &mut used);

    // The service's rows keep their songs, apart from those that are above already.
    let mut others: Vec<(f32, HomeShelf)> = service.iter().enumerate().filter_map(|(place, shelf)| {
        let all = shelf.tracks.len();
        let tracks: Vec<Track> = shelf.tracks.iter().filter(|t| t.is_collection() || !used.contains(&key(t)) && !taste.refuses(t)).cloned().collect();
        if tracks.is_empty() || all >= FEWEST && tracks.len() < FEWEST.min(all) { return None; }
        let first = tracks.len().min(10);
        let liking = tracks.iter().take(first).map(|t| taste.liking(t).max(0.)).sum::<f32>() / first as f32;
        Some((1. / (place as f32 + 2.) + 1.5 * liking, HomeShelf { title: shelf.title.clone(), tracks }))
    }).collect();
    others.sort_by(|a, b| b.0.total_cmp(&a.0));
    rows.extend(others.into_iter().map(|(_, s)| s));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taste::{tests::{listen, song, NOW}, Off};
    fn taste() -> Taste {
        let mut all = Vec::new();
        for n in 0..8 { for d in 0..4 { all.push(listen(&song(&format!("Loved {n}"), &format!("Band {n}")), (n + d) as f32, true)); } }
        for n in 0..6 { for d in 0..5 { all.push(listen(&song(&format!("Old {n}"), "Yesterday"), 90. + d as f32, true)); } }
        Taste::learn(&all, &[], &Off::default(), NOW)
    }
    fn mixes(taste: &Taste) -> Vec<Mix> { gather(seeds(taste, 1, 0), &|t: &Track| Ok((0..25).map(|n| song(&format!("Like {} {n}", t.title), &format!("New band {n}"))).collect())) }

    #[test]
    fn rows_come_from_what_is_played() {
        let taste = taste();
        let mixes = mixes(&taste);
        assert_eq!(mixes.len(), SEEDS);
        let rows = lay(&taste, &mixes, &[], NOW, Part::at(NOW, 0));
        let titles: Vec<_> = rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles[..2], [PICKED, "On repeat"]);
        assert!(titles.iter().filter(|t| t.starts_with("Because you play Band")).count() >= 1 && titles.contains(&"Forgotten favourites"), "{titles:?}");
        let keys: Vec<_> = rows.iter().flat_map(|r| &r.tracks).map(key).collect();
        assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len(), "every song once");
        assert!(rows[0].tracks.iter().all(|t| t.title.starts_with("Like")));
    }
    #[test]
    fn the_services_rows_follow_by_how_well_they_suit() {
        let taste = taste();
        let shelf = |title: &str, artist: &str| HomeShelf { title: title.into(), tracks: (0..8).map(|n| song(&format!("{title} {n}"), artist)).collect() };
        let rows = lay(&taste, &[], &[shelf("Charts", "Star"), shelf("Mix", "Nobody"), shelf("More", "Band 1")], NOW, Part(0));
        let at = |t: &str| rows.iter().position(|r| r.title == t).unwrap();
        assert!(at("More") < at("Charts") && at("Charts") < at("Mix"));
        // Someone new sees the service's Home as it is.
        let same = lay(&Taste::default(), &[], &[shelf("Charts", "Star"), shelf("Mix", "Nobody")], NOW, Part(0));
        assert_eq!(same.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Charts", "Mix"]);
    }
    #[test]
    fn seeds_are_of_different_artists_and_change_with_the_day() {
        let taste = taste();
        let names = |day, turn| seeds(&taste, day, turn).into_iter().map(|(t, _)| t.title).collect::<Vec<_>>();
        let by: HashSet<_> = seeds(&taste, 1, 0).into_iter().map(|(t, _)| t.artist).collect();
        assert_eq!(by.len(), SEEDS);
        assert_eq!(names(1, 0), names(1, 0));
        assert!(names(1, 0) != names(2, 0) || names(1, 0) != names(1, 1));
    }
}
