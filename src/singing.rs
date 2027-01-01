//! When each letter of a line is sung, from the timing of its words where that is known and
//! estimated otherwise, and how far a word that is held is drawn out.
use crate::lyrics::Line;

/// Seconds an average letter takes to sing, for lines whose words have no times.
const LETTER: f64 = 0.085;

/// Seconds a line of `chars` letters is sung for, when only its start and the next one are known.
pub fn sung_for(start: f64, next: Option<f64>, chars: usize) -> f64 {
    let paced = chars as f64 * LETTER + 0.6;
    // A long time to the next line can mean slow singing or a pause: some of it is given to the
    // words, unless it is so long that it must be a pause.
    next.map_or(paced, |n| { let gap = n - start; if gap < paced { gap * 0.96 } else if gap > paced * 2.5 { paced * 1.2 } else { (gap * 0.72).max(paced) } }).max(0.3)
}

/// A word of a line, as letters from..to of its text, held for longer than it needs.
#[derive(Clone, Debug)]
struct Held { from: usize, to: usize, begin: f32, end: f32, wide: f32 }

/// A line's timing, in seconds from its start.
#[derive(Clone, Debug)]
pub struct Singing {
    /// When each letter begins, spaces included, and when the last one ends.
    at: Vec<f32>,
    pub length: f32,
    /// Its words came with times of their own.
    pub timed: bool,
    held: Vec<Held>,
}

fn vowel(c: char) -> bool { "aeiouyàáâãäåæèéêëìíîïòóôõöøùúûüýÿœаеёиоуыэюяіїєαεηιουωάέήίόύώ".contains(c.to_lowercase().next().unwrap_or(c)) }
/// Letters whose shape can be drawn out one by one.
fn alphabetic(c: char) -> bool { !crate::script::needs(c.encode_utf8(&mut [0; 4])) }

impl Singing {
    pub fn of(line: &Line, next: Option<f64>) -> Self {
        let text: Vec<char> = line.text.chars().collect();
        let count = text.iter().filter(|c| !c.is_whitespace()).count();
        let spelled = line.words.iter().map(|w| w.text.chars().filter(|c| !c.is_whitespace()).count()).sum::<usize>();
        let timed = count > 0 && spelled == count;
        // Begin and end of every letter that isn't a space.
        let mut spans: Vec<(f32, f32)> = Vec::with_capacity(count);
        if timed {
            for w in &line.words {
                let n = w.text.chars().filter(|c| !c.is_whitespace()).count();
                let (from, long) = ((w.time - line.time) as f32, (w.end - w.time).max(0.02) as f32);
                // Singing goes forward, whatever a file says.
                let floor = spans.last().map_or(0., |s| s.0);
                for i in 0..n { spans.push(((from + long * i as f32 / n as f32).max(floor), (from + long * (i + 1) as f32 / n as f32).max(floor))); }
            }
        } else {
            let length = match line.end { Some(end) if end - line.time > 0.3 => { let known = end - line.time; known.min(sung_for(line.time, None, text.len()) * 2.5) * 0.97 } _ => sung_for(line.time, next, text.len()) };
            let each = length / (text.len() + 1).max(1) as f64;
            for (i, _) in text.iter().enumerate().filter(|(_, c)| !c.is_whitespace()) { spans.push(((i as f64 * each) as f32, ((i + 1) as f64 * each) as f32)); }
        }
        let mut spans_left = spans.iter().copied();
        let (mut at, mut last) = (Vec::with_capacity(text.len() + 1), 0.);
        for c in &text {
            if c.is_whitespace() { at.push(last); } else { let (from, to) = spans_left.next().unwrap_or((last, last)); at.push(from); last = to; }
        }
        at.push(last);
        let length = spans.iter().map(|s| s.1).fold(0.3, f32::max);
        // Words that take much longer than this line's usual pace are held.
        let mut own: Vec<f32> = spans.iter().map(|(a, b)| b - a).collect();
        own.sort_by(f32::total_cmp);
        let usual = own.get(own.len() / 2).copied().unwrap_or(0.1).clamp(0.05, 0.16);
        let mut held = Vec::new();
        let mut from = 0;
        while from < text.len() {
            if text[from].is_whitespace() { from += 1; continue; }
            let to = (from..text.len()).find(|&i| text[i].is_whitespace()).unwrap_or(text.len());
            let run = repeated(&text[from..to]);
            if timed {
                // In writing without spaces a syllable is held, not the whole line.
                for (a, b) in syllables(line, &text, from, to) {
                    let (begin, end) = (at[a], (a..b).last().map_or(at[a], |i| if i + 1 < to { at[i + 1] } else { ends(&spans, &text, i) }));
                    let needs = (usual * (b - a) as f32).max(0.22);
                    let long = end - begin;
                    if long >= 0.8 && long >= needs * 1.8 { held.push(Held { from: a, to: b, begin, end, wide: (0.30 * (long / needs).log2()).clamp(0.25, 1.) }); }
                }
            } else if let Some(run) = run {
                held.push(Held { from, to, begin: at[from + run.0], end: at[from + run.1].max(at[from + run.0] + 0.3), wide: 0.35 });
            }
            from = to;
        }
        Self { at, length, timed, held }
    }
    /// When letter `index` begins.
    pub fn begin(&self, index: usize) -> f32 { self.at[index.min(self.at.len() - 1)] }
    /// How many letters have been sung `since` seconds after the line's start, with the one being
    /// sung as a part of 1.
    pub fn reached(&self, since: f32) -> f32 {
        if since >= self.length { return self.at.len() as f32; }
        let i = self.at.partition_point(|&t| t <= since);
        if i == 0 { return 0.; }
        if i >= self.at.len() { return self.at.len() as f32; }
        let (from, to) = (self.at[i - 1], self.at[i]);
        (i - 1) as f32 + ((since - from) / (to - from).max(1e-3)).clamp(0., 1.)
    }
    /// How wide each letter of `text` is drawn at that moment, or empty when none is stretched. A
    /// held word opens at its vowel while it is sung; `ease` lets go of it, from 1 to 0.
    pub fn widths(&self, text: &str, since: f32, ease: f32) -> Vec<f32> { self.stretch(text, |h| {
        let t = ((since - h.begin) / (h.end - h.begin).max(0.1)).clamp(0., 1.);
        // Quick at first, then on and on for as long as the voice does.
        (t * (1.6 - 0.6 * t)).min(1.) * ease
    }) }
    /// The same with every held word at its widest.
    pub fn widest(&self, text: &str) -> Vec<f32> { self.stretch(text, |_| 1.) }
    fn stretch(&self, text: &str, share: impl Fn(&Held) -> f32) -> Vec<f32> {
        if self.held.is_empty() { return Vec::new(); }
        let text: Vec<char> = text.chars().collect();
        let mut out = vec![1.; text.len()];
        for h in &self.held {
            let share = share(h);
            if share <= 0. || h.to > text.len() { continue; }
            let word = &text[h.from..h.to];
            // The vowel takes most of the extra room. What would pull it out of shape goes to the
            // letters around it, a little to each.
            let (a, b) = if word.iter().all(|c| alphabetic(*c)) { longest(word) } else { (0, word.len()) };
            let extra = h.wide * share * word.len() as f32;
            let (own, others) = ((b - a).max(1) as f32, (word.len() - (b - a)) as f32);
            let more = (extra / own).min(1.3 * share);
            let rest = if others > 0. { ((extra - more * own) / others).clamp(0., 0.35 * share) } else { 0. };
            for (i, w) in out[h.from..h.to].iter_mut().enumerate() { *w = 1. + if (a..b).contains(&i) { more } else { rest }; }
        }
        out
    }
    /// Whether the word at letter `from` is held at that moment.
    pub fn holding(&self, from: usize, since: f32) -> bool { self.held.iter().any(|h| (h.from..h.to).contains(&from) && since >= h.begin && since < h.end) }
    /// Whether any of the letters `from..to` are held at some time.
    pub fn held(&self, from: usize, to: usize) -> bool { self.held.iter().any(|h| h.from < to && h.to > from) }
    #[cfg(test)]
    fn holds(&self) -> bool { !self.held.is_empty() }
}

/// When letter `i` ends.
fn ends(spans: &[(f32, f32)], text: &[char], i: usize) -> f32 { spans[text[..i].iter().filter(|c| !c.is_whitespace()).count()].1 }
/// The parts of letters `from..to` that were timed on their own, where the writing has no
/// spaces; otherwise the word as a whole.
fn syllables(line: &Line, text: &[char], from: usize, to: usize) -> Vec<(usize, usize)> {
    let unspaced = |c: &char| matches!(*c as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0x0E00..=0x0E7F);
    if text[from..to].iter().filter(|c| unspaced(c)).count() * 2 <= to - from { return vec![(from, to)]; }
    let skipped = text[..from].iter().filter(|c| !c.is_whitespace()).count();
    let mut at = 0;
    line.words.iter().filter_map(|w| {
        let n = w.text.chars().filter(|c| !c.is_whitespace()).count();
        at += n;
        (n > 0 && at - n >= skipped && at - skipped <= to - from).then(|| (from + at - n - skipped, from + at - skipped))
    }).collect()
}
/// The longest run of one letter written out three times or more, as in "loooose".
fn repeated(word: &[char]) -> Option<(usize, usize)> {
    let (mut best, mut from) = ((0, 0), 0);
    for i in 1..=word.len() {
        if i == word.len() || word[i].to_lowercase().ne(word[from].to_lowercase()) {
            if i - from >= 3 && word[from].is_alphabetic() && i - from > best.1 - best.0 { best = (from, i); }
            from = i;
        }
    }
    (best.1 > 0).then_some(best)
}
/// The letters a singer dwells on: those written out, or the last group of vowels.
fn longest(word: &[char]) -> (usize, usize) {
    if let Some(run) = repeated(word) { return run; }
    // "love" is held on its "o": an "e" at the end is silent when there is another vowel.
    let end = word.iter().rposition(|c| c.is_alphabetic()).map_or(word.len(), |i| i + 1);
    let silent = end > 2 && word[end - 1].eq_ignore_ascii_case(&'e') && !vowel(word[end - 2]) && word[..end - 1].iter().any(|c| vowel(*c));
    let Some(last) = word[..if silent { end - 1 } else { end }].iter().rposition(|c| vowel(*c)) else { return (0, word.len()) };
    let first = word[..last].iter().rposition(|c| !vowel(*c)).map_or(0, |i| i + 1);
    (first, last + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::Word;
    fn line(words: &[(&str, f64, f64)]) -> Line {
        Line { time: 10., text: words.iter().map(|w| w.0).collect::<String>().trim().into(), words: words.iter().map(|w| Word { text: w.0.into(), time: w.1, end: w.2 }).collect(), end: None }
    }
    #[test]
    fn letters_follow_their_words() {
        let p = Singing::of(&line(&[("Hold ", 10., 10.4), ("on", 11., 11.4)]), None);
        assert_eq!((p.begin(0), p.begin(5)), (0., 1.));
        assert!((p.reached(0.2) - 2.).abs() < 0.01 && p.reached(0.8) <= 5. && p.reached(1.) == 5. && p.reached(9.) == 8.);
        assert!(!p.holds() && p.widths("Hold on", 1., 1.).is_empty());
    }
    #[test]
    fn a_held_word_opens_at_its_vowel_while_it_is_sung() {
        let p = Singing::of(&line(&[("Don't ", 10., 10.3), ("let ", 10.3, 10.6), ("me ", 10.6, 10.8), ("lose", 10.8, 13.4)]), None);
        let text = "Don't let me lose";
        assert!(p.widths(text, 0.5, 1.).iter().all(|w| *w == 1.));
        let (some, all) = (p.widths(text, 1.4, 1.), p.widest(text));
        assert!(some[14] > 1. && some[14] < all[14] && some[14] > some[13] && some[12] == 1., "{some:?}");
        assert!(all[14] <= 2.3 && all[13] <= 1.36);
    }
    #[test]
    fn letters_written_out_are_held_without_word_times() {
        let p = Singing::of(&Line { time: 0., text: "you make me loooose it".into(), ..Default::default() }, Some(4.));
        assert!(p.holds());
        let wide: Vec<usize> = p.widest("you make me loooose it").iter().enumerate().filter(|w| *w.1 > 1.).map(|w| w.0).collect();
        assert_eq!(wide, [13, 14, 15, 16]);
    }
    #[test]
    fn times_that_dont_spell_the_line_are_left_out() {
        let mut l = line(&[("Hold ", 10., 10.4), ("on", 11., 11.4)]);
        l.text = "Hold on tight".into();
        assert!(Singing::of(&l, Some(14.)).length > 1.6);
        assert!(Singing::of(&Line::default(), None).reached(0.1) <= 1.);
    }
    #[test]
    fn long_gaps_are_not_all_singing() {
        assert!(sung_for(10., Some(50.), 20) < 3.);
        let l = Line { time: 5., end: Some(7.), text: "four words of it".into(), ..Default::default() };
        assert!((Singing::of(&l, Some(20.)).length - 1.94).abs() < 0.2);
    }
}
