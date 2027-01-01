//! Lyrics timed by hand: the song plays, and a key is tapped as each line, or each word, begins.
use crate::lyrics::{Line, Lyrics, Word, REVISION};

/// Where lyrics timed here say they are from. These are never replaced without being asked.
pub const SOURCE: &str = "You";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    /// The next line or word begins.
    Sung(f64),
    /// The singing stops for a while.
    Rest(f64),
}
impl Mark { pub fn at(self) -> f64 { match self { Mark::Sung(t) | Mark::Rest(t) => t } } }

#[derive(Clone, Default, Debug)]
pub struct Tap {
    /// The song these are the words of.
    pub id: String,
    pub text: String,
    pub by_word: bool,
    pub tapping: bool,
    lines: Vec<String>,
    /// Each thing to tap for: its line, and its bytes in it.
    units: Vec<(usize, std::ops::Range<usize>)>,
    marks: Vec<Mark>,
}
/// The words of a line, each with the space after it, so that together they spell it.
fn words(line: &str) -> Vec<std::ops::Range<usize>> {
    let mut all = Vec::new();
    let (mut from, mut space) = (0, false);
    for (i, c) in line.char_indices() {
        if space && !c.is_whitespace() { all.push(from..i); from = i; }
        space = c.is_whitespace();
    }
    if from < line.len() { all.push(from..line.len()); }
    all
}
impl Tap {
    pub fn new(id: &str, text: &str) -> Self { Self { id: id.into(), text: text.into(), ..Default::default() } }
    /// Gets everything ready for the first tap. `false` if there are no words.
    pub fn start(&mut self) -> bool {
        // "[Chorus]" and the like are not sung.
        self.lines = self.text.lines().map(str::trim).filter(|l| !l.is_empty() && !(l.starts_with('[') && l.ends_with(']'))).map(str::to_owned).collect();
        self.units = self.lines.iter().enumerate().flat_map(|(i, l)| if self.by_word { words(l).into_iter().map(|w| (i, w)).collect() } else { vec![(i, 0..l.len())] }).collect();
        self.marks.clear();
        self.tapping = !self.units.is_empty();
        self.tapping
    }
    pub fn count(&self) -> usize { self.units.len() }
    /// How many of them have been tapped.
    pub fn done(&self) -> usize { self.marks.iter().filter(|m| matches!(m, Mark::Sung(_))).count() }
    pub fn finished(&self) -> bool { self.tapping && self.done() == self.count() }
    pub fn line(&self, i: usize) -> Option<&str> { self.lines.get(i).map(String::as_str) }
    /// The line the next tap belongs to, and the bytes of it that were tapped before.
    pub fn next(&self) -> Option<(usize, usize)> { self.units.get(self.done()).map(|(line, part)| (*line, part.start)) }
    /// Whether the song is past the last tap, which it isn't for a moment after going back.
    pub fn open(&self, now: f64) -> bool { self.marks.last().is_none_or(|m| now > m.at() + 0.04) }
    pub fn tap(&mut self, now: f64) -> bool {
        let fits = self.tapping && self.done() < self.count() && self.open(now);
        if fits { self.marks.push(Mark::Sung(now.max(0.))); }
        fits
    }
    pub fn rest(&mut self, now: f64) -> bool {
        let fits = self.tapping && self.open(now) && matches!(self.marks.last(), Some(Mark::Sung(_)));
        if fits { self.marks.push(Mark::Rest(now)); }
        fits
    }
    /// Takes the last tap back, and says when it was.
    pub fn undo(&mut self) -> Option<f64> { self.marks.pop().map(Mark::at) }
    pub fn lyrics(&self, title: &str, artist: &str) -> Lyrics {
        let mut lines: Vec<Line> = Vec::new();
        let mut units = self.units.iter();
        let mut last = None;
        for (i, mark) in self.marks.iter().enumerate() {
            match *mark {
                Mark::Rest(time) => lines.push(Line { time, ..Default::default() }),
                Mark::Sung(time) => {
                    let Some((line, part)) = units.next() else { break };
                    if last != Some(*line) { lines.push(Line { time, text: self.lines[*line].clone(), ..Default::default() }); last = Some(*line); }
                    if self.by_word {
                        let text = self.lines[*line][part.clone()].to_owned();
                        // A word lasts until the next, but not through a pause between two lines.
                        let longest = 0.35 + 0.12 * text.trim().chars().count() as f64;
                        let same = units.clone().next().is_some_and(|u| u.0 == *line);
                        let end = match self.marks.get(i + 1).map(|m| m.at()) { Some(next) if same => next, Some(next) => next.min(time + longest), None => time + longest };
                        let whole = lines.last_mut().expect("its line was just added");
                        whole.words.push(Word { time, end, text });
                        whole.end = Some(end);
                    } else if let Some(Mark::Rest(stop)) = self.marks.get(i + 1) { if let Some(l) = lines.last_mut() { l.end = Some(*stop); } }
                }
            }
        }
        Lyrics { synced: !lines.is_empty(), plain: self.lines.join("\n"), lines, title: title.into(), artist: artist.into(), source: SOURCE.into(), revision: REVISION, ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_are_timed_as_they_are_tapped() {
        let mut t = Tap::new("a", "[Chorus]\nHello there\n\n  Once again \n");
        assert!(t.start() && t.count() == 2 && t.next() == Some((0, 0)));
        assert!(!t.rest(0.5), "nothing was sung yet");
        assert!(t.tap(1.) && !t.tap(1.01), "one press is one line");
        assert!(t.rest(3.) && !t.rest(4.));
        assert!(t.tap(6.) && t.finished() && !t.tap(7.));
        let l = t.lyrics("T", "A");
        assert_eq!(l.lines.iter().map(|l| (l.time, l.text.as_str(), l.end)).collect::<Vec<_>>(), [(1., "Hello there", Some(3.)), (3., "", None), (6., "Once again", None)]);
        assert!(l.synced && l.plain == "Hello there\nOnce again" && l.source == SOURCE);
        // Taken back, the song plays that part again.
        assert_eq!(t.undo(), Some(6.));
        assert!(!t.finished() && !t.tap(2.5) && t.tap(5.5));
    }
    #[test]
    fn words_spell_their_line() {
        let mut t = Tap { by_word: true, ..Tap::new("a", "Déjà  vu now\nYes") };
        assert!(t.start() && t.count() == 4);
        for at in [1., 1.5, 2., 9.] { assert!(t.tap(at)); }
        let l = t.lyrics("", "");
        assert_eq!(l.lines.len(), 2);
        assert_eq!(l.lines[0].words.iter().map(|w| w.text.as_str()).collect::<String>(), "Déjà  vu now");
        assert_eq!((l.lines[0].words[0].end, l.lines[0].words[1].end), (1.5, 2.));
        assert!(l.lines[0].end.unwrap() < 3., "the last word doesn't last until the next line");
        assert_eq!(l.lines[1].words.len(), 1);
        assert!(!Tap::new("a", " \n").start());
    }
}
