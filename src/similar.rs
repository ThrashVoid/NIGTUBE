//! Endless radio: what plays after the last song of the queue. YouTube Music says which songs go
//! together; what is known of the person's taste says which of them, and in which order.
use crate::matching::key;
use crate::model::Track;
use crate::taste::Taste;
use crate::transfer::people;
use crate::{music, presentation, transfer};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Whether the radio stays with what is known or looks for what is new.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mood { Familiar, #[default] Mixed, New }
impl Mood {
    pub const ALL: [Mood; 3] = [Mood::Familiar, Mood::Mixed, Mood::New];
    pub fn name(self) -> &'static str { match self { Mood::Familiar => "Familiar", Mood::Mixed => "Mixed", Mood::New => "New to me" } }
    pub fn about(self) -> &'static str { match self { Mood::Familiar => "Mostly songs and artists you play already", Mood::Mixed => "Some you know, some you don't", Mood::New => "Songs you haven't played before" } }
    pub fn from_name(name: &str) -> Self { Self::ALL.into_iter().find(|m| m.name() == name).unwrap_or_default() }
}
/// How many songs the radio adds at a time, and how few are left when it does.
pub const BATCH: usize = 20;
pub const LEFT: usize = 3;
/// An artist comes again after this many others at the earliest, where there are enough of them.
const APART: usize = 4;

fn artist(track: &Track) -> String { people(&presentation::artist(track)).first().cloned().unwrap_or_default() }

/// Puts songs in an order in which no artist comes twice in a row, staying as close as it can to
/// the order they have. `before` are the artists of the last songs, the latest last.
pub fn spread(songs: Vec<Track>, mut before: Vec<String>) -> Vec<Track> {
    let mut left: Vec<(String, Track)> = songs.into_iter().map(|t| (artist(&t), t)).collect();
    let mut out = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let recent = |a: &str, n: usize| before.iter().rev().take(n).any(|b| !b.is_empty() && b == a);
        // Someone who sings half of what is left has to come now, or would come twice in a row at the end.
        let most = left.iter().position(|(a, _)| !recent(a, 1) && { let n = left.iter().filter(|(b, _)| a == b).count(); n > 1 && 2 * n >= left.len() });
        let at = most.or_else(|| (1..=APART).rev().find_map(|n| left.iter().position(|(a, _)| !recent(a, n)))).unwrap_or(0);
        let (by, track) = left.remove(at);
        before.push(by);
        out.push(track);
    }
    out
}

/// The songs of a radio that fit best, best first. `known` holds the keys of the songs that were
/// played or queued lately.
pub fn choose(found: Vec<Track>, taste: &Taste, known: &HashSet<String>, mood: Mood) -> Vec<Track> {
    let count = found.len().max(1) as f32;
    let mut seen = HashSet::new();
    let mut scored: Vec<(f32, Track)> = found.into_iter().enumerate().filter_map(|(place, t)| {
        let key = key(&t);
        if t.is_collection() || known.contains(&key) || taste.refuses(&t) || !seen.insert(key) { return None; }
        // An hour of something is no song.
        if t.seconds > 900 { return None; }
        let heard = taste.heard(&t).map_or(0., |h| (h.now / 3.).min(1.));
        let fond = taste.artist(&t);
        let wish = match mood {
            Mood::Familiar => 0.7 * heard + 0.5 * fond,
            Mood::Mixed => 0.3 * taste.liking(&t),
            Mood::New => 0.15 * fond - 1.2 * heard,
        };
        Some((1. - place as f32 / count + wish, t))
    }).collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().map(|(_, t)| t).collect()
}

/// The same song on YouTube Music, for one from a file or from Spotify.
pub fn on_youtube(track: &Track) -> Result<Track, String> {
    if crate::downloadable(track) { return Ok(track.clone()); }
    let (title, by) = transfer::named(track);
    let found = music::search(&format!("{title} {by}"), crate::model::Kind::Songs)?.tracks;
    transfer::pick(track, found).map(|(t, _)| t).ok_or_else(|| "This song isn't on YouTube Music.".into())
}

/// What a radio goes on with. It starts from the first of `seeds` and takes the next ones too
/// while too little that is new comes back, so that it never runs dry.
pub fn go_on(seeds: &[Track], last: &[Track], taste: &Taste, known: &HashSet<String>, mood: Mood, radio: &dyn Fn(&Track) -> Result<Vec<Track>, String>) -> Result<Vec<Track>, String> {
    let (mut all, mut problem) = (Vec::new(), None);
    let mut best = Vec::new();
    for seed in seeds.iter().take(4) {
        match radio(seed) { Ok(songs) => all.extend(songs), Err(e) => { problem.get_or_insert(e); } }
        best = choose(all.clone(), taste, known, mood);
        if best.len() >= BATCH { break; }
    }
    if best.is_empty() { return Err(problem.unwrap_or_else(|| "No more songs like these were found.".into())); }
    // The best of it, mixed through: a few further down keep it from being the same every time.
    best.truncate(BATCH);
    Ok(spread(best, last.iter().map(artist).collect()))
}
/// A radio over the network.
pub fn online(seed: &Track) -> Result<Vec<Track>, String> { music::radio(&on_youtube(seed)?.id) }

/// Without a connection: the person's own songs, those by the same artist and the best liked first.
pub fn from_files(seed: &Track, files: &[Track], taste: &Taste, known: &HashSet<String>) -> Vec<Track> {
    let by: HashSet<String> = people(&presentation::artist(seed)).into_iter().collect();
    let mut order: Vec<(f32, &Track)> = files.iter().filter(|t| !known.contains(&key(t)) && !taste.refuses(t)).enumerate().map(|(i, t)| {
        let same = people(&presentation::artist(t)).iter().any(|a| by.contains(a));
        // Chance between equals, but the same while the seed is.
        let chance = (daily(&format!("{}{}", seed.id, t.id), i as i64) % 1000) as f32 / 1000.;
        (if same { 0.6 } else { 0. } + taste.liking(t) + 0.5 * chance, t)
    }).collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    spread(order.into_iter().take(BATCH).map(|(_, t)| t.clone()).collect(), vec![artist(seed)])
}

/// A number that stays the same all day.
pub fn daily(word: &str, day: i64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (word, day).hash(&mut h);
    h.finish()
}

/// A radio and the song it came from.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mix { pub seed: Track, pub weight: f32, pub songs: Vec<Track> }
/// Songs that several radios agree on come first: that is how one is found that fits the whole of
/// someone's taste, not one song of it.
pub fn blend(mixes: &[Mix], taste: &Taste) -> Vec<Track> {
    let mut score: HashMap<String, (f32, usize, &Track)> = HashMap::new();
    let mut order = 0;
    for mix in mixes {
        let own = key(&mix.seed);
        for (place, t) in mix.songs.iter().enumerate() {
            let key = key(t);
            if key == own || t.is_collection() || t.seconds > 900 || taste.refuses(t) { continue; }
            order += 1;
            let entry = score.entry(key).or_insert((0., order, t));
            entry.0 += mix.weight / (place as f32 + 6.).sqrt();
        }
    }
    let mut all: Vec<(f32, usize, &Track)> = score.into_values().map(|(s, order, t)| {
        // New songs are the point; one that is known well already has its own row.
        let heard = taste.heard(t).map_or(0., |h| (h.now / 2.).min(1.));
        (s * (1. + 0.7 * taste.artist(t)) * (1. - 0.85 * heard), order, t)
    }).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    // Two songs of one artist at most among the first thirty.
    let mut by: HashMap<String, usize> = HashMap::new();
    let songs = all.into_iter().filter(|(_, _, t)| { let n = by.entry(artist(t)).or_default(); *n += 1; *n <= 2 }).take(30).map(|(.., t)| t.clone()).collect();
    spread(songs, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taste::{tests::{listen, song, NOW}, Off};
    fn titles(t: &[Track]) -> Vec<&str> { t.iter().map(|t| t.title.as_str()).collect() }

    #[test]
    fn a_radio_leaves_out_what_was_just_heard_or_turned_down() {
        let skipped = song("Skipped", "X");
        let taste = Taste::learn(&[listen(&skipped, 1., false), listen(&skipped, 1., false), listen(&skipped, 2., false)], &[], &Off::default(), NOW);
        let known = HashSet::from([key(&song("Known", "Y"))]);
        let long = Track { seconds: 3600, ..song("Mixtape", "Z") };
        let found = choose(vec![song("Known", "Y"), skipped, song("Good", "A"), long, song("Good (feat. B)", "A")], &taste, &known, Mood::Mixed);
        assert_eq!(titles(&found), ["Good"]);
    }
    #[test]
    fn its_mood_says_how_much_is_known() {
        let old = song("Old friend", "A");
        let taste = Taste::learn(&(0..6).map(|d| listen(&old, d as f32, true)).collect::<Vec<_>>(), &[], &Off::default(), NOW);
        let found = || vec![song("One", "B"), song("Two", "C"), old.clone(), song("Three", "D")];
        assert_eq!(choose(found(), &taste, &HashSet::new(), Mood::Familiar)[0].title, "Old friend");
        assert_eq!(choose(found(), &taste, &HashSet::new(), Mood::New).last().unwrap().title, "Old friend");
    }
    #[test]
    fn artists_are_spread() {
        let songs = ["A", "A", "A", "B", "C", "D"].iter().enumerate().map(|(i, a)| song(&i.to_string(), a)).collect();
        let out = spread(songs, vec!["a".into()]);
        assert_eq!(out.len(), 6);
        assert_ne!(out[0].artist, "A");
        assert!(out.windows(2).filter(|w| w[0].artist == w[1].artist).count() <= 1, "{:?}", out.iter().map(|t| &t.artist).collect::<Vec<_>>());
    }
    #[test]
    fn it_never_runs_dry() {
        // The first song's radio only has what was played already, the second one's has more.
        let (a, b) = (song("A", "A"), song("B", "B"));
        let known: HashSet<_> = [key(&a), key(&b)].into();
        let radio = |seed: &Track| -> Result<Vec<Track>, String> { if seed.title == "A" { Ok(vec![song("B", "B")]) } else { Ok((0..30).map(|n| song(&format!("New {n}"), &format!("Band {n}"))).collect()) } };
        let found = go_on(&[a.clone(), b.clone()], &[a.clone()], &Taste::default(), &known, Mood::Mixed, &radio).unwrap();
        assert_eq!(found.len(), BATCH);
        assert!(go_on(&[a], &[], &Taste::default(), &known, Mood::Mixed, &radio).is_err());
    }
    #[test]
    fn own_songs_go_on_without_a_connection() {
        let files: Vec<_> = (0..40).map(|n| song(&format!("S{n}"), if n % 10 == 0 { "Same" } else { "Other" })).collect();
        let found = from_files(&song("Seed", "Same"), &files, &Taste::default(), &HashSet::from([key(&files[0])]));
        assert!(found.len() == BATCH && found.iter().filter(|t| t.artist == "Same").count() >= 2 && !titles(&found).contains(&"S0"));
    }
    #[test]
    fn songs_that_several_radios_share_come_first() {
        let mix = |seed: &str, songs: &[&str]| Mix { seed: song(seed, seed), weight: 1., songs: songs.iter().map(|s| song(s, s)).collect() };
        let mixes = [mix("X", &["a", "b", "shared"]), mix("Y", &["c", "d", "shared"]), mix("Z", &["e", "shared", "X"])];
        let found = blend(&mixes, &Taste::default());
        assert_eq!(found[0].title, "shared");
        assert_eq!(found.len(), 7);
    }
}
