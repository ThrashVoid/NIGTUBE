//! The wall of words: the whole song stands on one wall that is much larger than the window, a
//! few lines at a time as a block of type or as one long row, and the view travels along it.
//! This file says where everything stands and where the view is; `kinetic` draws it.
use super::kinetic::split;
use eframe::egui::{Pos2, Rect, Vec2};

/// A line of the song: its words, when each begins and ends, and the one that matters most.
pub(super) struct Said { pub line: usize, pub words: Vec<String>, pub times: Vec<(f64, f64)>, pub leads: Option<usize>, pub rtl: bool }
/// A word in its place on the wall.
#[derive(Clone, Debug)]
pub(super) struct Spot { pub line: usize, pub word: usize, pub text: String, pub rect: Rect, pub rim: bool, pub begin: f64, pub end: f64 }
/// What is seen at once, or a row that is followed from word to word.
#[derive(Clone, Debug)]
pub(super) struct Slab { pub spots: Vec<Spot>, pub rect: Rect, pub row: bool, pub begin: f64, pub end: f64 }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Set { Even, Full, Headline, Row }

/// A number from 0 to 1 that is always the same for the same place in a song.
fn chance(seed: usize) -> f32 {
    let mut n = (seed as u32).wrapping_mul(0x9E37_79B9) ^ 0x2545_F491;
    n = (n ^ (n >> 15)).wrapping_mul(0x85EB_CA6B);
    n ^= n >> 13;
    (n % 1001) as f32 / 1000.
}
fn smooth(t: f32) -> f32 { let t = t.clamp(0., 1.); t * t * (3. - 2. * t) }

/// Capitals, where that changes nothing about how many letters there are.
fn capitals(word: &str) -> String {
    let up = word.to_uppercase();
    if up.chars().count() == word.chars().count() { up } else { word.to_owned() }
}

/// Which lines stand together, and how they are set.
fn groups(said: &[Said]) -> Vec<(std::ops::Range<usize>, Set)> {
    let mut out: Vec<(std::ops::Range<usize>, Set)> = Vec::new();
    let mut from = 0;
    while from < said.len() {
        let n = out.len();
        let first = &said[from];
        let set = match [Set::Full, Set::Even, Set::Row, Set::Headline, Set::Even, Set::Row, Set::Full, Set::Headline][n % 8] {
            Set::Row if !(3..=11).contains(&first.words.len()) => Set::Even,
            Set::Headline if first.leads.is_none() || !(3..=10).contains(&first.words.len()) => Set::Full,
            set => set,
        };
        let most = match set { Set::Headline | Set::Row => 1, _ => 3 };
        let mut to = from + 1;
        let count = |s: &Said| s.words.iter().map(|w| w.chars().count() + 1).sum::<usize>();
        let mut words = first.words.len();
        let mut letters = count(first);
        while to < said.len() && to - from < most {
            let (last, next) = (&said[to - 1], &said[to]);
            words += next.words.len();
            letters += count(next);
            // A break, or something else in between, ends a block.
            if next.line != last.line + 1 || next.times[0].0 - last.times[last.times.len() - 1].1 > 5. || words > 14 || letters > 50 || next.times[next.times.len() - 1].1 - first.times[0].0 > 15. { break; }
            to += 1;
        }
        out.push((from..to, set));
        from = to;
    }
    out
}

/// Sets lines as rows of type around the point 0, 0. `shape` is how wide a word is for its height.
fn block(said: &[Said], set: Set, seed: usize, room: Vec2, shape: &dyn Fn(&Said, usize, &str) -> f32) -> Vec<Spot> {
    const GAP: f32 = 0.36;
    let unit = (room.y * 0.115).min(room.x * 0.075);
    let wide = room.x * 0.64;
    let spot = |s: &Said, n: usize, text: String| Spot { line: s.line, word: n, text, rect: Rect::ZERO, rim: false, begin: s.times[n].0, end: s.times[n].1 };
    let mut rows: Vec<(Vec<(Spot, f32)>, f32, bool, f32)> = Vec::new();
    let mut add = |s: &Said, words: std::ops::Range<usize>, up: bool, tall: Option<f32>, side: f32| {
        if words.is_empty() { return; }
        let shaped: Vec<(Spot, f32)> = words.map(|n| { let text = if up { capitals(&s.words[n]) } else { s.words[n].clone() }; let k = shape(s, n, &text).max(0.05); (spot(s, n, text), k) }).collect();
        let long = shaped.iter().map(|w| w.1 + GAP).sum::<f32>() - GAP;
        let tall = tall.unwrap_or_else(|| (wide * 0.9 / long).clamp(unit * 0.72, unit * 1.55)).min(wide / long);
        rows.push((shaped, tall, s.rtl, side));
    };
    for (i, s) in said.iter().enumerate() {
        let shapes: Vec<f32> = (0..s.words.len()).map(|n| shape(s, n, &s.words[n]) + GAP).collect();
        let fits = |unit: f32, shapes: &[f32]| ((shapes.iter().sum::<f32>() * unit / wide).ceil() as usize).max(1);
        match (set, s.leads) {
            (Set::Headline, Some(lead)) => {
                let small = unit * 0.78;
                let mut from = 0;
                for end in split(&shapes[..lead], fits(small, &shapes[..lead])) { add(s, from..end, false, Some(small), 0.); from = end; }
                add(s, lead..lead + 1, true, Some((wide / shape(s, lead, &capitals(&s.words[lead])).max(0.1)).min(unit * 2.5)), 0.);
                let rest = &shapes[lead + 1..];
                let mut from = lead + 1;
                for end in split(rest, fits(small, rest)) { add(s, from..lead + 1 + end, false, Some(small), 1.); from = lead + 1 + end; }
            }
            _ => {
                let full = set == Set::Full;
                let count = fits(if full { unit * 1.25 } else { unit }, &shapes);
                let mut from = 0;
                for (r, end) in split(&shapes, count).into_iter().enumerate() {
                    // Even rows hang a little to the left and the right of each other.
                    let side = if full { 0. } else { 0.5 + 0.35 * (chance(seed * 7 + i * 3 + r) - 0.5) };
                    add(s, from..end, full && (i + r + seed) % 2 == 0, if full { None } else { Some(unit) }, side);
                    from = end;
                }
            }
        }
    }
    let long = |r: &(Vec<(Spot, f32)>, f32, bool, f32)| (r.0.iter().map(|w| w.1 + GAP).sum::<f32>() - GAP) * r.1;
    let widest = rows.iter().map(long).fold(0., f32::max);
    let mut y = 0.;
    let mut out = Vec::new();
    for row in rows {
        let own = long(&row);
        let (words, tall, rtl, side) = row;
        let mut x = (widest - own) * if rtl { 1. - side } else { side };
        let order: Vec<(Spot, f32)> = if rtl { words.into_iter().rev().collect() } else { words };
        for (mut spot, k) in order {
            spot.rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(k * tall, tall));
            x += (k + GAP) * tall;
            out.push(spot);
        }
        y += tall * 1.52;
    }
    // All of it has to be seen at once.
    let whole = out.iter().fold(Rect::NOTHING, |a, s| a.union(s.rect));
    let k = (room.y * 0.68 / whole.height().max(1.)).min(room.x * 0.72 / whole.width().max(1.)).min(1.45);
    for s in &mut out { s.rect = Rect::from_center_size(((s.rect.center() - whole.center()) * k).to_pos2(), s.rect.size() * k); }
    out
}

/// One long row of large words, some larger than others.
fn row(s: &Said, seed: usize, room: Vec2, shape: &dyn Fn(&Said, usize, &str) -> f32) -> Vec<Spot> {
    let unit = (room.y * 0.20).min(room.x * 0.13);
    let mut x = 0.;
    let rim = (0..s.words.len()).filter(|&n| s.words[n].chars().count() > 2 && s.leads != Some(n)).max_by(|&a, &b| chance(seed * 31 + a).total_cmp(&chance(seed * 31 + b)));
    let mut out: Vec<Spot> = (0..s.words.len()).map(|n| {
        let mine = s.leads == Some(n);
        let text = if mine || Some(n) == rim { capitals(&s.words[n]) } else { s.words[n].clone() };
        let k = shape(s, n, &text).max(0.05);
        let tall = (unit * if mine { 1.2 } else { 0.82 + 0.3 * chance(seed * 13 + n) }).min(room.x * 0.7 / k);
        let rect = Rect::from_min_max(Pos2::new(x, -tall), Pos2::new(x + k * tall, 0.));
        x = rect.right() + unit * 0.42;
        Spot { line: s.line, word: n, text, rect, rim: Some(n) == rim, begin: s.times[n].0, end: s.times[n].1 }
    }).collect();
    if s.rtl { let to = x - unit * 0.42; for w in &mut out { w.rect = Rect::from_min_max(Pos2::new(to - w.rect.right(), w.rect.top()), Pos2::new(to - w.rect.left(), w.rect.bottom())); } }
    out
}

/// Puts the whole song on the wall. `room` is what can be seen of it at once.
pub(super) fn build(said: &[Said], room: Vec2, shape: &dyn Fn(&Said, usize, &str) -> f32) -> Vec<Slab> {
    let mut wall: Vec<Slab> = Vec::new();
    // Where the view is when it leaves the last one.
    let mut exit = Rect::ZERO;
    for (n, (range, set)) in groups(said).into_iter().enumerate() {
        let own = &said[range];
        let mut spots = if set == Set::Row { row(&own[0], n, room, shape) } else { block(own, set, n, room, shape) };
        let bounds = |spots: &[Spot]| spots.iter().fold(Rect::NOTHING, |a, s| a.union(s.rect));
        let rect = bounds(&spots);
        let (row, rtl) = (set == Set::Row, own[0].rtl);
        // What of it is seen first, and last.
        let part = |right: bool| if !row || rect.width() < room.x * 0.7 { rect } else if right { rect.with_min_x(rect.right() - room.x * 0.35) } else { rect.with_max_x(rect.left() + room.x * 0.35) };
        let (first, last) = (part(rtl), part(!rtl));
        let gap = Vec2::new(room.x * 0.07, room.y * 0.13);
        let off = (chance(n * 3 + 1) - 0.5) * 0.24;
        let beside = |right: bool| Vec2::new(if right { exit.right() + gap.x - rect.left() } else { exit.left() - gap.x - rect.right() }, exit.center().y + off * room.y - rect.center().y);
        let along = |down: bool| Vec2::new(exit.center().x + off * room.x - first.center().x, if down { exit.bottom() + gap.y - rect.top() } else { exit.top() - gap.y - rect.bottom() });
        let ways = [beside(!rtl), along(true), beside(!rtl), along(false), beside(rtl)];
        let free = |by: &Vec2| { let at = rect.translate(*by).expand2(gap * 0.6); wall.iter().rev().take(24).all(|s| !s.rect.intersects(at)) };
        let by = if n == 0 { -rect.center().to_vec2() } else {
            (0..ways.len()).map(|i| ways[(n - 1 + i) % ways.len()]).find(free).unwrap_or_else(|| {
                let far = wall.iter().map(|s| s.rect.right()).fold(f32::MIN, f32::max);
                Vec2::new(far + gap.x - rect.left(), exit.center().y - rect.center().y)
            })
        };
        for s in &mut spots { s.rect = s.rect.translate(by); }
        spots.sort_by(|a, b| a.begin.total_cmp(&b.begin));
        exit = last.translate(by);
        wall.push(Slab { begin: spots[0].begin, end: spots.iter().map(|s| s.end).fold(f64::MIN, f64::max), rect: rect.translate(by), row, spots });
    }
    wall
}

impl Slab {
    /// Where the view rests: in the middle of a block, and on the word being sung in a row.
    fn rest(&self, song: f64) -> Pos2 {
        if !self.row { return self.rect.center(); }
        let now = self.spots.iter().rposition(|s| s.begin <= song).unwrap_or(0);
        let (here, next) = (&self.spots[now], self.spots.get(now + 1));
        let x = next.map_or(here.rect.center().x, |next| {
            let t = ((song - here.begin) / (next.begin - here.begin).max(0.08)).clamp(0., 1.) as f32;
            here.rect.center().x + (next.rect.center().x - here.rect.center().x) * (smooth(t) * 0.8 + t * 0.2)
        });
        Pos2::new(x, self.rect.center().y)
    }
}

/// The view at a moment: what it looks at, how near it is, which slab it is at, and how much of
/// the way to that one it has come.
#[derive(Clone, Copy, Debug)]
pub(super) struct View { pub at: Pos2, pub zoom: f32, pub slab: usize, pub come: f32 }
pub(super) fn view(wall: &[Slab], song: f64) -> View {
    // It takes off a little before the first word of the next slab, but lets the last one finish.
    let leaves = |n: usize| if n == 0 { f64::MIN } else { (wall[n].begin - 0.55).max(wall[n - 1].end - 0.12).max(wall[n - 1].begin + 0.1).min(wall[n].begin - 0.08) };
    let slab = (0..wall.len()).rev().find(|&n| leaves(n) <= song).unwrap_or(0);
    let near = |n: usize| 1. + 0.045 * (1. - (-((song - wall[n].begin).max(0.) as f32) / 5.).exp());
    if slab == 0 { return View { at: wall[0].rest(song), zoom: near(0), slab, come: 1. }; }
    let from = leaves(slab);
    let come = smooth(((song - from) / (wall[slab].begin + 0.16 - from)) as f32);
    let (a, b) = (wall[slab - 1].rest(song), wall[slab].rest(song));
    View { at: a + (b - a) * come, zoom: (near(slab - 1) + (near(slab) - near(slab - 1)) * come) * (1. - 0.13 * (come * std::f32::consts::PI).sin()), slab, come }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOM: Vec2 = Vec2::new(1500., 820.);
    fn song(rtl: bool) -> Vec<Said> {
        (0..40).filter(|i| i % 11 != 10).map(|i| {
            let words: Vec<String> = (0..2 + i * 7 % 9).map(|n| ["you", "got", "electric", "me", "thinking", "now"][(i + n) % 6].to_owned()).collect();
            let times = (0..words.len()).map(|n| (i as f64 * 4. + n as f64 * 0.35, i as f64 * 4. + n as f64 * 0.35 + 0.35)).collect();
            Said { line: i, leads: words.iter().position(|w| w.len() > 6), words, times, rtl }
        }).collect()
    }
    fn shape(_: &Said, _: usize, word: &str) -> f32 { word.chars().count() as f32 * 0.8 }
    #[test]
    fn every_word_has_a_place_of_its_own() {
        for rtl in [false, true] {
            let said = song(rtl);
            let wall = build(&said, ROOM, &shape);
            assert_eq!(wall.iter().map(|s| s.spots.len()).sum::<usize>(), said.iter().map(|s| s.words.len()).sum::<usize>());
            for (n, slab) in wall.iter().enumerate() {
                for (i, a) in slab.spots.iter().enumerate() {
                    assert!(slab.rect.expand(1.).contains_rect(a.rect));
                    assert!(slab.spots[i + 1..].iter().all(|b| !a.rect.shrink(1.).intersects(b.rect)), "{a:?}");
                }
                assert!(slab.row || slab.rect.width() < ROOM.x * 0.8 && slab.rect.height() < ROOM.y * 0.8, "{:?}", slab.rect);
                assert!(wall[n + 1..].iter().all(|b| !slab.rect.intersects(b.rect)), "{n}");
            }
            // Both kinds, and hollow words, come up.
            assert!(wall.iter().any(|s| s.row) && wall.iter().any(|s| !s.row) && wall.iter().any(|s| s.spots.iter().any(|w| w.rim)));
        }
    }
    #[test]
    fn the_view_sees_every_word_as_it_is_sung_and_never_jumps() {
        let wall = build(&song(false), ROOM, &shape);
        for slab in &wall { for w in &slab.spots {
            let v = view(&wall, w.begin + 0.17);
            let seen = Rect::from_center_size(v.at, ROOM / v.zoom);
            assert!(seen.contains(w.rect.center()), "{w:?} from {v:?}");
        } }
        let mut last = view(&wall, -1.);
        for step in 0..160 * 240 {
            let now = view(&wall, step as f64 / 240. - 1.);
            assert!((now.at - last.at).length() < 90. && (now.zoom - last.zoom).abs() < 0.03, "{step}: {last:?} {now:?}");
            last = now;
        }
    }
}
