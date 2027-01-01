//! Finds what someone means by the words they type: words in any order, unfinished ones, ones with
//! a slip, and songs in other writing by how they sound.
use crate::model::Track;
use crate::transfer::{people, plain, Name};

/// A word as it sounds, for names that everyone writes differently: "Tum Hi Ho", "tum hee ho".
fn sound(word: &str) -> String {
    let mut out = String::new();
    let mut rest = word;
    while let Some(c) = rest.chars().next() {
        let (taken, said) = [("aa", "a"), ("ee", "i"), ("oo", "u"), ("ph", "f"), ("ck", "k"), ("w", "v"), ("y", "i"), ("q", "k")].into_iter().find(|(from, _)| rest.starts_with(from)).unwrap_or((&rest[..c.len_utf8()], &rest[..c.len_utf8()]));
        if !out.ends_with(said) { out.push_str(said); }
        rest = &rest[taken.len()..];
    }
    out
}
/// Whether `a` becomes `b` with at most `most` letters wrong, missing, added or swapped.
fn near(a: &[char], b: &[char], most: usize) -> bool {
    if a.len().abs_diff(b.len()) > most { return false; }
    let (mut before, mut last): (Vec<usize>, Vec<usize>) = (Vec::new(), (0..=b.len()).collect());
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let mut least = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + usize::from(a[i - 1] != b[j - 1]));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] { least = least.min(before[j - 2] + 1); }
            row.push(least);
        }
        if row.iter().min().is_some_and(|m| *m > most) { return false; }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()] <= most
}

/// A word that was typed.
#[derive(Clone, Debug)]
struct Typed { word: String, letters: Vec<char>, sound: String, open: bool }
impl Typed {
    /// From 0 (another word) to 1 (this very word).
    fn fits(&self, word: &str, sounds: &str) -> f32 {
        if word == self.word { return 1.; }
        let n = self.letters.len();
        if word.starts_with(&self.word) { return if self.open { 0.94 } else if n >= 3 { 0.7 } else { 0. }; }
        if n < 3 { return 0.; }
        if sounds == self.sound { return 0.86; }
        if self.open && sounds.starts_with(&self.sound) { return 0.8; }
        // A slip: one letter in a short word, two in a long one. The first letter is rarely wrong.
        if n < 4 || !word.starts_with(self.letters[0]) { return 0.; }
        let most = if n >= 8 { 2 } else { 1 };
        let letters: Vec<char> = word.chars().collect();
        if near(&self.letters, &letters, most) { return 0.74; }
        if self.open && letters.len() > n && near(&self.letters, &letters[..n], 1) { return 0.62; }
        0.
    }
}

/// What was typed, ready to be held against names.
#[derive(Clone, Debug, Default)]
pub struct Wanted { words: Vec<Typed>, whole: String, joined: String }
impl Wanted {
    /// `open`: the last word may not be finished yet.
    pub fn new(query: &str, open: bool) -> Self {
        let whole = readable(query);
        let count = whole.split(' ').filter(|w| !w.is_empty()).count();
        let open = open && !query.ends_with(char::is_whitespace);
        let words = whole.split(' ').filter(|w| !w.is_empty()).enumerate().map(|(i, w)| Typed { word: w.into(), letters: w.chars().collect(), sound: sound(w), open: open && i + 1 == count }).collect();
        Self { words, joined: whole.replace(' ', ""), whole }
    }
    pub fn is_empty(&self) -> bool { self.words.is_empty() }
    pub fn whole(&self) -> &str { &self.whole }
    /// How well a name fits, from 0 to 1. Every word has to be somewhere in it.
    pub fn fits(&self, name: &Names) -> f32 {
        let parts = self.parts(name);
        if parts.is_empty() || parts.contains(&0.) { return if self.in_one(name) { 0.84 } else { 0. }; }
        let mean = parts.iter().sum::<f32>() / parts.len() as f32;
        // The beginning of the title, or all of it, is what most people type.
        let head = if name.title == self.whole || name.artist == self.whole { 0.12 } else if name.title.starts_with(&self.whole) || name.artist.starts_with(&self.whole) { 0.06 } else { 0. };
        (mean * 0.88 + head).min(1.)
    }
    /// How many of the words are in it, from 0 to 1: what a service found can go by more than
    /// names, such as a line of the lyrics.
    pub fn covers(&self, name: &Names) -> f32 {
        let all = self.fits(name);
        if all > 0. || self.words.is_empty() { return all; }
        let parts = self.parts(name);
        0.6 * parts.iter().sum::<f32>() / parts.len() as f32
    }
    fn parts(&self, name: &Names) -> Vec<f32> {
        self.words.iter().map(|typed| name.words.iter().map(|(w, s, weight)| typed.fits(w, s) * weight).fold(0., f32::max)).collect()
    }
    /// "blackpink" and "black pink" are the same.
    fn in_one(&self, name: &Names) -> bool { self.joined.len() >= 5 && [&name.title, &name.artist].into_iter().any(|t| runs(t, &self.joined)) }
}
/// Whether `joined` stands in the text from the beginning of a word on, whatever spaces are between.
fn runs(text: &str, joined: &str) -> bool {
    std::iter::once(0).chain(text.match_indices(' ').map(|(i, _)| i + 1)).any(|from| {
        let mut letters = text[from..].chars().filter(|c| *c != ' ');
        joined.chars().all(|c| letters.next() == Some(c))
    })
}
/// Plain words, in Latin letters where the writing can be read.
fn readable(text: &str) -> String { crate::romanize::line(text).map_or_else(|| plain(text), |r| plain(&r)) }

/// A song's or an album's names, ready to be searched.
#[derive(Clone, Debug, Default)]
pub struct Names { title: String, artist: String, /** Word, its sound, and how much it counts. */ words: Vec<(String, String, f32)> }
impl Names {
    pub fn of(track: &Track) -> Self {
        let (title, artist) = crate::transfer::named(track);
        let mut all = Self { title: readable(&title), artist: if track.is_collection() && title == artist { String::new() } else { readable(&artist) }, ..Default::default() };
        let album = if track.is_collection() { String::new() } else { readable(&track.album) };
        for (text, weight) in [(&all.title, 1.), (&all.artist, 0.97), (&album, 0.8)] {
            for word in text.split(' ').filter(|w| !w.is_empty()) {
                if !all.words.iter().any(|(w, ..)| w == word) { all.words.push((word.into(), sound(word), weight)); }
            }
        }
        all
    }
    pub fn title(&self) -> &str { &self.title }
}

/// The same for a song from any service: its title without guests and editions, which recording it
/// is, and its first artist.
pub fn key(track: &Track) -> String {
    let (title, artist) = crate::transfer::named(track);
    let name = Name::of(&title);
    let versions: Vec<_> = name.versions.iter().copied().collect();
    format!("{}|{}|{}", name.short, versions.join(","), people(&artist).first().cloned().unwrap_or_default())
}
/// Another recording than the one everyone knows: live, karaoke, slowed and the like.
pub fn versions(title: &str) -> std::collections::BTreeSet<&'static str> { Name::of(title).versions }

/// Songs that can be searched at once, as the person types.
#[derive(Clone, Debug, Default)]
pub struct Index { pub all: Vec<(Track, Names)> }
impl Index {
    pub fn new(tracks: impl IntoIterator<Item = Track>) -> Self { Self { all: tracks.into_iter().map(|t| { let names = Names::of(&t); (t, names) }).collect() } }
    /// The best of them first; what fits equally well keeps its order.
    pub fn find(&self, wanted: &Wanted, most: usize, liking: impl Fn(&Track) -> f32) -> Vec<(Track, f32)> {
        if wanted.is_empty() { return Vec::new(); }
        let mut found: Vec<(usize, f32, f32)> = self.all.iter().enumerate().filter_map(|(i, (_, n))| { let fit = wanted.fits(n); (fit >= 0.5).then_some((i, fit, fit)) }).collect();
        for hit in &mut found { hit.1 += 0.15 * liking(&self.all[hit.0].0); }
        found.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        found.into_iter().take(most).map(|(i, _, fit)| (self.all[i].0.clone(), fit)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(title: &str, artist: &str) -> Track { Track { id: format!("{title}{artist}"), title: title.into(), artist: artist.into(), ..Default::default() } }
    fn fit(query: &str, title: &str, artist: &str) -> f32 { Wanted::new(query, true).fits(&Names::of(&song(title, artist))) }

    #[test]
    fn songs_are_found_by_what_people_really_type() {
        for (query, title, artist) in [
            ("blinding lights", "Blinding Lights", "The Weeknd"), ("weeknd blind", "Blinding Lights", "The Weeknd"), ("blindng lights", "Blinding Lights", "The Weeknd"),
            ("bilnding", "Blinding Lights", "The Weeknd"), ("beyonce halo", "Halo", "Beyoncé"), ("dont stop me now", "Don't Stop Me Now", "Queen"),
            ("blackpink", "How You Like That", "BLACK PINK"), ("tum hee ho", "Tum Hi Ho", "Arijit Singh"), ("kesaria", "Kesariya", "Arijit Singh"),
            ("tum hi ho", "तुम ही हो", "Arijit Singh"), ("तुम ही हो", "Tum Hi Ho", "Arijit Singh"), ("bohemian rapsody", "Bohemian Rhapsody", "Queen"),
            ("shape of y", "Shape of You", "Ed Sheeran"),
        ] { assert!(fit(query, title, artist) >= 0.5, "{query} finds {title}: {}", fit(query, title, artist)); }
        for (query, title) in [("blue", "Blinding Lights"), ("halo", "Hello"), ("love story", "Love Me"), ("xy", "Xylophone Song Yes"), ("one", "Ode")] {
            let found = fit(query, title, "Somebody");
            assert!(found == 0. || query == "xy", "{query} is not {title}: {found}");
        }
    }
    #[test]
    fn closer_names_come_first() {
        let index = Index::new([song("Hello Goodbye", "The Beatles"), song("Say Hello", "Someone"), song("Hello", "Adele"), song("Othello", "Nobody")]);
        let found: Vec<_> = index.find(&Wanted::new("hello", true), 9, |_| 0.).into_iter().map(|(t, _)| t.title).collect();
        assert_eq!(found, ["Hello", "Hello Goodbye", "Say Hello"]);
        // What someone plays a lot comes first among those that fit about as well.
        let found = index.find(&Wanted::new("hel", true), 9, |t| if t.artist == "Someone" { 1. } else { 0. });
        assert_eq!(found[0].0.title, "Say Hello");
    }
    #[test]
    fn a_song_has_one_key_everywhere() {
        let key = |t: &str, a: &str| super::key(&song(t, a));
        assert_eq!(key("Stay (feat. Justin Bieber)", "The Kid LAROI"), key("Stay", "The Kid LAROI, Justin Bieber"));
        assert_eq!(key("Queen - Bohemian Rhapsody (Official Video)", "Queen Official"), key("Bohemian Rhapsody - Remastered 2011", "Queen"));
        assert_ne!(key("Hello (Live)", "Adele"), key("Hello", "Adele"));
    }
    #[test]
    #[ignore = "a measurement"]
    fn speed_with_many_songs() {
        let index = Index::new((0..50_000).map(|n| song(&format!("Golden {n} hours of {}", n % 977), &format!("Band number {}", n % 1500))));
        for query in ["g", "golden ho", "bnad numbr 12", "nothing at all"] { let t = std::time::Instant::now(); let n = index.find(&Wanted::new(query, true), 9, |_| 0.).len(); println!("{query}: {n} in {:?}", t.elapsed()); }
    }
}
