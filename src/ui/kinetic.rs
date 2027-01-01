//! Moving lyrics: the line being sung fills the space as type that arrives word by word, in one
//! of a dozen styles, or in a new one every few lines.
//!
//! Every frame is worked out from the song's position alone, so jumping, pausing and changing
//! speed need no special care. With Animations off each line simply appears, whole and still.
use super::solid::{self, Brush, Kind, Mark, Page};
use super::words_wall::{self, Said, Slab};
use crate::theme;
use crate::vibe::Look;
use crate::{lyrics, singing::Singing, script::{self, Laid, Row}, theme::Paints, SkewPlay};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::{cell::RefCell, rc::Rc};

/// How lyrics are shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Style { Thread, Floating, Plain, Match, Mix, Burst, Clusters, Grid, Stretch, Layers, Wave, Tunnel, Ticker, Scatter, Haze, Drum, Cards, Stars, Signs, Flight, Wall }

impl Style {
    const LIST: [(Self, &'static str, &'static str); 21] = [
        (Self::Thread, "thread", "Text thread"), (Self::Floating, "floating", "Floating lines"),
        (Self::Plain, "plain", "Plain"), (Self::Match, "match", "Match the song"), (Self::Mix, "mix", "Mix of all"), (Self::Burst, "burst", "Newest biggest"),
        (Self::Clusters, "clusters", "Word clusters"), (Self::Grid, "grid", "Moving grid"),
        (Self::Stretch, "stretch", "Elastic type"), (Self::Layers, "layers", "Layered letters"),
        (Self::Wave, "wave", "Wave"), (Self::Tunnel, "tunnel", "Tunnel"),
        (Self::Ticker, "ticker", "Giant ticker"), (Self::Scatter, "scatter", "Scatter"),
        (Self::Haze, "haze", "Soft haze"), (Self::Drum, "drum", "Rolling drum"),
        (Self::Cards, "cards", "Colour cards"), (Self::Stars, "stars", "Constellation"),
        (Self::Signs, "signs", "Words and symbols"), (Self::Flight, "flight", "Fly through"),
        (Self::Wall, "wall", "Wall of words"),
    ];
    /// What `Mix` goes through, ordered so that neighbours look nothing alike.
    const TURNS: [Self; 15] = [Self::Burst, Self::Grid, Self::Wall, Self::Stars, Self::Flight, Self::Scatter, Self::Stretch, Self::Haze, Self::Cards, Self::Clusters, Self::Tunnel, Self::Layers, Self::Ticker, Self::Signs, Self::Wave];
    pub fn all() -> impl Iterator<Item = Self> { Self::LIST.into_iter().map(|l| l.0) }
    fn listed(self) -> &'static (Self, &'static str, &'static str) { Self::LIST.iter().find(|l| l.0 == self).unwrap_or(&Self::LIST[0]) }
    pub fn key(self) -> &'static str { self.listed().1 }
    pub fn name(self) -> &'static str { self.listed().2 }
    pub fn from_key(key: &str) -> Option<Self> { Self::all().find(|s| s.key() == key) }
    /// Drawn by this file, rather than as a list of lines.
    pub fn moves(self) -> bool { !matches!(self, Self::Thread | Self::Floating) }
    /// The style of one line of a song that looks like `look`.
    fn on(self, line: usize, look: &Look) -> Self {
        match self { Self::Mix => Self::TURNS[line / 2 % Self::TURNS.len()], Self::Match => look.plan.get(line).copied().unwrap_or(Self::Burst), style => style }
    }
}

/// The type moving lyrics are set in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Face { Match, Heavy, Poster, Slab, Serif, Brush, Groovy, Bubble, Future, Gothic, Clean }
impl Face {
    const LIST: [(Self, &'static str, &'static str); 11] = [
        (Self::Match, "match", "Match the song"), (Self::Heavy, "heavy", "Heavy"), (Self::Poster, "poster", "Poster capitals"), (Self::Slab, "slab", "Slab"),
        (Self::Serif, "serif", "Italic serif"), (Self::Brush, "brush", "Brush"), (Self::Groovy, "groovy", "Groovy"), (Self::Bubble, "bubble", "Bubble"),
        (Self::Future, "future", "Future"), (Self::Gothic, "gothic", "Gothic"), (Self::Clean, "clean", "Clean"),
    ];
    pub fn all() -> impl Iterator<Item = Self> { Self::LIST.into_iter().map(|l| l.0) }
    pub fn key(self) -> &'static str { Self::LIST.iter().find(|l| l.0 == self).unwrap_or(&Self::LIST[0]).1 }
    pub fn name(self) -> &'static str { Self::LIST.iter().find(|l| l.0 == self).unwrap_or(&Self::LIST[0]).2 }
    pub fn from_key(key: &str) -> Option<Self> { Self::all().find(|f| f.key() == key) }
    fn family(self) -> egui::FontFamily { if self == Self::Clean { theme::lyric() } else { egui::FontFamily::Name(self.key().into()) } }
    /// The line as it is set. Latin letters lock together best as capitals in a poster face.
    fn set(self, line: &str) -> String { if self == Self::Poster { line.to_uppercase() } else { line.to_owned() } }
    /// Room between rows, as a share of the height of a capital.
    fn lead(self) -> f32 { if self == Self::Poster { 0.13 } else { 0.36 } }
}

/// The size words are laid out at to be drawn out of focus.
const MIST: f32 = 13.;
/// The size the light of words is laid out at.
const LIGHT: f32 = 32.;
/// Seconds the last line takes to leave.
const LEAVE: f64 = 0.32;

/// The parts of a line that move on their own, and which letter of it each starts at: its words,
/// or a few letters at a time in writing without spaces.
pub(crate) fn words(line: &str) -> Vec<(usize, String)> {
    let letters: Vec<char> = line.chars().collect();
    let unspaced = |c: &char| matches!(*c as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0x0E00..=0x0E7F);
    // Marks, small letters and punctuation stay with what they follow.
    let clings = |c: char| matches!(c as u32, 0x0E30..=0x0E3A | 0x0E45..=0x0E4E | 0x3001..=0x3002 | 0x3005 | 0x300D | 0x300F | 0x3099..=0x309C | 0x30FC | 0xFF01 | 0xFF09 | 0xFF0C | 0xFF1F) || "ぁぃぅぇぉっゃゅょァィゥェォッャュョ".contains(c);
    let mut out = Vec::new();
    let mut from = 0;
    while from < letters.len() {
        if letters[from].is_whitespace() { from += 1; continue; }
        let to = (from..letters.len()).find(|&i| letters[i].is_whitespace()).unwrap_or(letters.len());
        let word = &letters[from..to];
        if word.len() > 5 && word.iter().filter(|c| unspaced(c)).count() * 2 > word.len() {
            while from < to {
                let mut end = (from + 4).min(to);
                while end < to && clings(letters[end]) { end += 1; }
                out.push((from, letters[from..end].iter().collect()));
                from = end;
            }
        } else { out.push((from, word.iter().collect())); }
        from = to;
    }
    out
}

/// Splits `widths` into at most `rows` runs of about the same width. Returns where each ends.
pub(crate) fn split(widths: &[f32], rows: usize) -> Vec<usize> {
    let rows = rows.clamp(1, widths.len().max(1));
    let mut ends = Vec::with_capacity(rows);
    let mut left: f32 = widths.iter().sum();
    let mut at = 0;
    for row in 0..rows {
        let after = rows - row - 1;
        let goal = left / (after + 1) as f32;
        let mut run = 0.;
        let from = at;
        while at < widths.len() - after && (at == from || run + widths[at] * 0.5 <= goal) { run += widths[at]; at += 1; }
        if after == 0 { at = widths.len(); }
        left -= run;
        ends.push(at);
    }
    ends
}

fn smooth(t: f32) -> f32 { let t = t.clamp(0., 1.); t * t * (3. - 2. * t) }
/// From 0 to 1 in half a second, a little past it on the way, as if on a spring.
fn spring(age: f32) -> f32 { if age <= 0. { 0. } else { 1. - (-9. * age).exp() * (11. * age).cos() } }
/// From 0 to 1, fast at first.
fn ease(t: f32) -> f32 { 1. - (1. - t.clamp(0., 1.)).powi(4) }
fn between(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn blend(a: Rect, b: Rect, t: f32) -> Rect { Rect::from_min_max(a.min + (b.min - a.min) * t, a.max + (b.max - a.max) * t) }
/// A number from -1 to 1 that is always the same for the same word.
fn chance(seed: usize) -> f32 {
    let mut n = (seed as u32).wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    n = (n ^ (n >> 15)).wrapping_mul(0x85EB_CA6B);
    n ^= n >> 13;
    (n % 2001) as f32 / 1000. - 1.
}

/// A word laid out once, large, ready to be drawn at any size, shape and angle.
struct Ink {
    /// Which word this is, among all that are shown.
    id: usize,
    laid: Laid,
    /// The letters without the empty room around them: from the left edge of the first to the
    /// right edge of the last, and from the top of a capital down to the line it stands on. A
    /// word that will be held has the room it needs to open up.
    cell: Rect,
    /// How wide each letter is now.
    widths: Vec<f32>,
    letters: usize,
    /// How hard each letter is sung.
    forces: Vec<f32>,
    /// How much light it gives off, and the letters of that.
    glow: f32,
    light: Option<Box<Ink>>,
    /// How far its letters reach below the line they stand on, as a share of its height.
    below: f32,
    /// Only the outline of its letters is drawn.
    rim: bool,
    text: String,
    font: egui::FontId,
    /// Its letters as pictures of the sizes it has been drawn at.
    rows: RefCell<Vec<(f32, Rc<Vec<Row>>)>>,
}
impl Ink {
    /// Width for a height of 1.
    fn shape(&self) -> f32 { self.cell.width() / self.cell.height().max(1.) }
    /// The letters as they are laid out, with pictures fit to be drawn at `scale` times that size.
    /// One picture for every size would be blurred where it is enlarged and rough where it is
    /// made much smaller.
    fn rows(&self, painter: &egui::Painter, scale: f32) -> Rc<Vec<Row>> {
        if self.rim && !script::needs(&self.text) {
            if let Some(known) = self.rows.borrow().iter().find(|r| r.0 < 0.) { return known.1.clone(); }
            let rows = Rc::new(Laid::rim(painter, &self.text, &self.font));
            self.rows.borrow_mut().push((-1., rows.clone()));
            return rows;
        }
        let size = if self.font.size < SIZES[0] { self.font.size } else { fit(self.font.size * scale, if script::needs(&self.text) { 3 } else { SIZES.len() }) };
        if let Some(known) = self.rows.borrow().iter().find(|r| r.0 == size) { return known.1.clone(); }
        if size == LIGHT {
            let rows = Rc::new(Laid::light(painter, &self.text, &self.font, f32::INFINITY));
            self.rows.borrow_mut().push((size, rows.clone()));
            return rows;
        }
        let mut rows = if size == self.font.size { self.laid.rows(painter.ctx()).into_owned() } else {
            let mut rows = Laid::new(painter, &self.text, &egui::FontId::new(size, self.font.family.clone()), f32::INFINITY).rows(painter.ctx()).into_owned();
            let k = self.font.size / size;
            let to = |r: Rect| Rect::from_min_max((r.min.to_vec2() * k).to_pos2(), (r.max.to_vec2() * k).to_pos2());
            for row in &mut rows {
                row.rect = to(row.rect);
                for q in &mut row.quads { q.rect = to(q.rect); }
                for c in &mut row.cells { c.from *= k; c.to *= k; }
            }
            rows
        };
        for row in &mut rows { row.soften(painter.ctx(), self.laid.joined()); }
        let rows = Rc::new(rows);
        self.rows.borrow_mut().push((size, rows.clone()));
        rows
    }
}

/// The sizes letters are drawn at. Those of scripts with thousands of letters stay with the first.
const SIZES: [f32; 5] = [40., 80., 160., 300., 480.];
/// The size to use for letters that are seen at `size`.
fn fit(size: f32, among: usize) -> f32 { let of = &SIZES[..among.clamp(1, SIZES.len())]; of.iter().copied().find(|s| *s >= size * 0.92).unwrap_or(of[of.len() - 1]) }

/// Turns, grows and moves whatever is drawn, around `pivot`.
#[derive(Clone, Copy)]
struct Turn { pivot: Pos2, grow: f32, angle: f32, shift: Vec2 }
impl Turn {
    const NONE: Self = Self { pivot: Pos2::ZERO, grow: 1., angle: 0., shift: Vec2::ZERO };
    fn grown(pivot: Pos2, grow: f32) -> Self { Self { pivot, grow, ..Self::NONE } }
    /// The same turn, moved as little as it takes for `what` to end up inside `room`, or in its
    /// middle where it is too large.
    fn kept_in(self, what: Rect, room: Rect) -> Self {
        let seen = Rect::from_points(&[what.left_top(), what.right_top(), what.left_bottom(), what.right_bottom()].map(|p| self.apply(p)));
        let nudge = |low: f32, high: f32, from: f32, to: f32| if high - low > to - from { (from + to - low - high) * 0.5 } else { (from - low).max(0.) + (to - high).min(0.) };
        Self { shift: self.shift + Vec2::new(nudge(seen.left(), seen.right(), room.left(), room.right()), nudge(seen.top(), seen.bottom(), room.top(), room.bottom())), ..self }
    }
    fn apply(&self, p: Pos2) -> Pos2 {
        let d = (p - self.pivot) * self.grow;
        let (sin, cos) = self.angle.sin_cos();
        self.pivot + Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos) + self.shift
    }
}

/// Draws `ink` so that its cell fills `rect`. `letter` may move, grow and tint each letter: it is
/// given the letter's number and where its middle would be. Letters that join are moved as one.
fn letters(painter: &Brush, ink: &Ink, rect: Rect, turn: Turn, letter: &dyn Fn(usize, Pos2) -> (Vec2, f32, Color32)) {
    if let Some(light) = ink.light.as_ref().filter(|l| painter.kind == Kind::Solid && l.glow > 0.01) { letters(&painter.of(Kind::Glow), light, rect, turn, letter); }
    let k = rect.size() / ink.cell.size().max(Vec2::splat(1.));
    // Letters that are sung hard rise from the line they stand on and push the others aside,
    // and the word stays where it is.
    let opened = script::opened(&ink.widths, &ink.forces, painter.rise * 0.4);
    let foot = ink.cell.bottom();
    let mut out = Vec::new();
    let whole = ink.laid.joined().then(|| (rect.center(), letter(ink.letters / 2, rect.center())));
    let lean = ink.forces.iter().copied().fold(0., f32::max) * 0.7;
    for row in ink.rows(&painter.painter, k.x.max(k.y) * turn.grow.min(1.)).iter() {
        let (to, usual) = (script::stretched(row, &opened, f32::INFINITY), script::stretched(row, &ink.widths, f32::INFINITY));
        let (l, r) = (row.rect.left(), row.rect.right());
        let aside = if ink.forces.is_empty() { 0. } else { (usual(l) + usual(r) - to(l) - to(r)) * 0.5 };
        for q in &row.quads {
            let at = |x: f32, y: f32| rect.min + (Pos2::new(to(x) + aside, y) - ink.cell.min) * k;
            let (from, end) = (at(q.rect.left(), q.rect.top()), at(q.rect.right(), q.rect.bottom()));
            let force: [f32; 2] = [q.left, q.right].map(|n| crate::stress::at(&ink.forces, n));
            // Letters keep their shape, and those that join rise together.
            let force = [if whole.is_none() { (force[0] + force[1]) * 0.5 } else { lean }; 2];
            let line = rect.top() + (foot - ink.cell.top()) * k.y;
            let own = from + (end - from) * 0.5;
            let (middle, (shift, grow, tint)) = whole.unwrap_or_else(|| (own, letter(q.left.min(q.right) as usize, own)));
            let put = |x: f32, y: f32, side: usize| turn.apply(middle + (Pos2::new(x, line + (y - line) * (1. + painter.rise * force[side])) - middle) * grow + shift);
            out.push(Mark { quad: q.clone(), at: [put(from.x, from.y, 0), put(end.x, from.y, 1), put(from.x, end.y, 0), put(end.x, end.y, 1)], tint, force });
        }
    }
    painter.word(ink.id, rect.height() * turn.grow, ink.glow, out);
}
fn fill(painter: &Brush, ink: &Ink, rect: Rect, turn: Turn, tint: Color32) { if tint.a() > 0 { letters(painter, ink, rect, turn, &|_, _| (Vec2::ZERO, 1., tint)); } }
/// `fill` out of focus. `mist` is the same word laid out very small: stretched to its place its
/// edges are soft already, and faint copies spread over a disc make them softer.
fn soft(painter: &Brush, mist: &Ink, rect: Rect, turn: Turn, radius: f32, tint: Color32) {
    const TAPS: usize = 22;
    let painter = &painter.of(Kind::Plain);
    // Laid over each other, this many copies add up to about the tint.
    let each = tint.gamma_multiply(1. - (1. - 0.93f32).powf(1. / (TAPS as f32 * 0.6)));
    for tap in 0..TAPS {
        let out = ((tap as f32 + 0.5) / TAPS as f32).sqrt() * radius;
        fill(painter, mist, rect.translate(Vec2::angled(tap as f32 * 2.399_963) * out), turn, each);
    }
}

/// Sets words of the given shapes (width for a height of 1) as rows that each fill `area`'s
/// width, choosing the number of rows that makes the letters largest while they still fit its
/// height. `lead` is the room between rows and `space` the one between words, both as a share of
/// the letters' height. Returns each word's place and row.
fn block(shapes: &[f32], space: f32, lead: f32, area: Rect, most_rows: usize) -> Vec<(Rect, usize)> {
    let mut best: (f32, Vec<(Rect, usize)>) = (f32::MIN, Vec::new());
    let widths: Vec<f32> = shapes.iter().map(|s| s + space).collect();
    for rows in 1..=most_rows.min(shapes.len()).max(1) {
        let mut from = 0;
        let mut set = Vec::new();
        for end in split(&widths, rows) {
            let run = widths[from..end].iter().sum::<f32>() - space;
            // A short row stops growing here, so one small word can't take the whole screen.
            set.push((from, end, (area.width() / run.max(0.01)).min(area.height() * 0.5)));
            from = end;
        }
        let tall: f32 = set.iter().map(|s| s.2).sum::<f32>() + set.windows(2).map(|w| w[0].2.min(w[1].2) * lead).sum::<f32>();
        let fit = (area.height() / tall.max(1.)).min(1.);
        let smallest = set.iter().map(|s| s.2).fold(f32::MAX, f32::min) * fit;
        let score = smallest + tall * fit * 0.12;
        if score <= best.0 { continue; }
        let mut y = area.center().y - tall * fit * 0.5;
        let mut out = Vec::new();
        for (row, &(f, e, k)) in set.iter().enumerate() {
            let k = k * fit;
            let run = (widths[f..e].iter().sum::<f32>() - space) * k;
            let mut x = area.center().x - run * 0.5;
            for shape in &shapes[f..e] {
                out.push((Rect::from_min_size(Pos2::new(x, y), Vec2::new(shape * k, k)), row));
                x += (shape + space) * k;
            }
            y += k + set.get(row + 1).map_or(0., |n| k.min(n.2 * fit) * lead);
        }
        best = (score, out);
    }
    best.1
}

fn mirrored(r: Rect, area: Rect) -> Rect { r.translate(Vec2::new(area.left() + area.right() - r.left() - r.right(), 0.)) }

/// One line at one moment.
struct Line<'a> {
    painter: Brush<'a>,
    stage: Rect,
    /// What is there beyond the stage: the whole window, where nothing stands beside it. Words
    /// that have to be read stay on the stage; what runs behind and past them goes on to here.
    wide: Rect,
    face: Face,
    paints: Paints,
    /// Which line of the song this is.
    index: usize,
    inks: Vec<Ink>,
    /// The words laid out very small, for `soft`.
    mist: Vec<Ink>,
    /// The pictures that stand before words, and where each phrase of the line ends.
    signs: Vec<Option<Ink>>,
    ends: Vec<usize>,
    /// Seconds from the line's beginning to the next one's.
    until: f32,
    /// Seconds since the line began at which each word begins, and how long the line is sung.
    begins: Vec<f32>,
    length: f32,
    /// Which letter of the line each word starts at, and when each letter is sung.
    from: Vec<usize>,
    pace: Singing,
    /// Reads from right to left.
    rtl: bool,
    /// Seconds since the line began, and the song's own.
    since: f32,
    song: f32,
    /// Everything at once, not moving.
    still: bool,
    alpha: f32,
    /// How the whole line is turned, on its way out.
    out: Turn,
}
impl Line<'_> {
    fn show(&self, style: Style) {
        match style {
            Style::Burst => self.burst(), Style::Clusters => self.clusters(), Style::Grid => self.grid(),
            Style::Stretch => self.stretch(), Style::Layers => self.layers(), Style::Wave => self.wave(),
            Style::Tunnel => self.tunnel(), Style::Ticker => self.ticker(), Style::Scatter => self.scatter(),
            Style::Haze => self.haze(), Style::Cards => self.cards(), Style::Signs => self.signed(), Style::Plain | Style::Flight | Style::Wall => self.plain(),
            Style::Thread | Style::Floating | Style::Match | Style::Mix | Style::Drum | Style::Stars => {}
        }
    }
    fn age(&self, word: usize) -> f32 { if self.still { 1e3 } else { self.since - self.begins[word] } }
    /// The word being sung, or the last one that was.
    fn now(&self) -> usize { if self.still { 0 } else { self.begins.iter().rposition(|&b| self.since >= b).unwrap_or(0) } }
    fn sounding(&self) -> bool { !self.still && self.since < self.length }
    fn shapes(&self) -> Vec<f32> { self.inks.iter().map(Ink::shape).collect() }
    fn shade(&self, c: Color32, a: f32) -> Color32 { c.gamma_multiply((a * self.alpha).clamp(0., 1.)) }
    fn space(&self) -> f32 { 0.42 }
    /// Room between rows. Scripts with marks above and below their letters need more.
    fn lead(&self) -> f32 { if self.inks.iter().any(|i| i.laid.joined()) { 0.34 } else { self.face.lead() } }
    /// `block`, with the first word at the right in writing that starts there.
    fn place(&self, shapes: &[f32], lead: f32, area: Rect, rows: usize) -> Vec<(Rect, usize)> {
        let mut set = block(shapes, self.space(), lead, area, rows);
        if self.rtl { for (r, _) in &mut set { *r = mirrored(*r, area); } }
        set
    }
    fn block(&self, area: Rect, rows: usize) -> Vec<(Rect, usize)> { self.place(&self.shapes(), self.lead(), area, rows) }
    /// Rows in the middle of `area` whose letters are all of one size, the largest that fits.
    fn even(&self, area: Rect, most: usize) -> Vec<Rect> {
        let (shapes, space, lead) = (self.shapes(), 0.56, self.lead().max(0.42));
        let widths: Vec<f32> = shapes.iter().map(|s| s + space).collect();
        let mut best: (f32, Vec<(usize, usize, f32)>) = (0., Vec::new());
        for rows in 1..=most.min(shapes.len()).max(1) {
            let mut from = 0;
            let set: Vec<(usize, usize, f32)> = split(&widths, rows).into_iter().map(|end| { let run = widths[from..end].iter().sum::<f32>() - space; let row = (from, end, run); from = end; row }).collect();
            let wide = set.iter().map(|r| r.2).fold(0.01, f32::max);
            let tall = (area.width() / wide).min(area.height() / (rows as f32 + lead * (rows as f32 - 1.))).min(area.height() * 0.34);
            if tall > best.0 { best = (tall, set); }
        }
        let (tall, set) = best;
        let mut y = area.center().y - tall * (set.len() as f32 + lead * (set.len() as f32 - 1.)) * 0.5;
        let mut out = Vec::new();
        for (from, end, run) in set {
            let mut x = area.center().x - run * tall * 0.5;
            for shape in &shapes[from..end] {
                let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(shape * tall, tall));
                out.push(if self.rtl { mirrored(r, area) } else { r });
                x += (shape + space) * tall;
            }
            y += tall * (1. + lead);
        }
        out
    }
    /// Words one after another in a single endless row: where each starts, and how long it is.
    fn ribbon(&self, tall: f32, gap: f32) -> (Vec<f32>, f32) {
        let (mut at, mut wide) = (Vec::new(), 0.);
        for ink in &self.inks { at.push(wide); wide += ink.shape() * tall + gap; }
        if self.rtl { for (x, ink) in at.iter_mut().zip(&self.inks) { *x = wide - gap - *x - ink.shape() * tall; } }
        (at, wide)
    }
    /// The colour of a word: the cover's while it is sung, then white.
    fn lit(&self, word: usize) -> Color32 {
        if self.still || word != self.now() { return self.paints.text; }
        theme::mix(self.paints.first, self.paints.text, if self.sounding() { 0. } else { (self.since - self.length) * 3. })
    }
    fn draw(&self, word: usize, rect: Rect, turn: Turn, tint: Color32) { self.lay(&self.painter, word, rect, turn, tint); }
    fn lay(&self, brush: &Brush, word: usize, rect: Rect, turn: Turn, tint: Color32) {
        let out = self.out;
        if out.grow == 1. && out.shift == Vec2::ZERO { return fill(brush, &self.inks[word], rect, turn, tint); }
        let whole = Turn { pivot: turn.pivot, grow: turn.grow * out.grow, angle: turn.angle, shift: turn.shift * out.grow + out.shift + (turn.pivot - out.pivot) * (out.grow - 1.) };
        fill(brush, &self.inks[word], rect, whole, tint);
    }

    /// Draws a word of a row that runs from side to side: it fades out towards the edges.
    fn pass(&self, clip: &Brush, word: usize, rect: Rect, turn: Turn, tint: Color32) {
        let (left, right, reach) = (self.wide.left(), self.wide.right(), self.wide.width() * 0.05);
        letters(clip, &self.inks[word], rect, turn, &|_, at| (Vec2::ZERO, 1., tint.gamma_multiply(smooth((at.x - left).min(right - at.x) / reach))));
    }

    /// The line stands still, in white, and lights up letter by letter.
    fn plain(&self) {
        let set = self.even(self.stage.shrink2(self.stage.size() * Vec2::new(0.08, 0.14)), 4);
        let brush = Brush { rise: 0.10, depth: 0.08, ..self.painter.clone() };
        for (i, rect) in set.iter().enumerate() {
            let count = self.inks[i].letters.max(1) as f32;
            let reached = if self.still { f32::MAX } else { self.pace.reached(self.since) - self.from[i] as f32 };
            letters(&brush, &self.inks[i], *rect, self.out, &|n, _| {
                // Letters that join light up together.
                let on = if self.still { 1. } else if self.inks[i].laid.joined() { smooth(self.age(i) / 0.18) } else { smooth((reached - n as f32 + 0.4).min(count) * 0.8) };
                (Vec2::ZERO, 1., self.shade(theme::mix(self.paints.rest, self.paints.text, on), between(0.26, 1., on)))
            });
        }
    }

    /// Each new word takes the stage; the ones before it shrink into a pile above.
    fn burst(&self) {
        let count = self.now() + 1;
        let shapes = self.shapes();
        let (stage, lead) = (self.stage, self.lead());
        let set = |n: usize| -> Vec<Rect> {
            let k = (stage.width() / shapes[n - 1]).min(stage.height() * if n == 1 { 0.72 } else { 0.56 });
            let old = if n == 1 { Vec::new() } else {
                let room = stage.height() - k * (1. + lead);
                block(&shapes[..n - 1], self.space(), lead, Rect::from_min_size(stage.min, Vec2::new(stage.width(), room.min(stage.height() * 0.42))), 3)
            };
            let above = old.iter().map(|(r, _)| r.bottom()).fold(f32::MIN, f32::max) - old.iter().map(|(r, _)| r.top()).fold(f32::MAX, f32::min);
            let above = if old.is_empty() { 0. } else { above + k * lead * 0.8 };
            let top = stage.center().y - (above + k) * 0.5;
            let lift = old.iter().map(|(r, _)| r.top()).fold(f32::MAX, f32::min);
            // Rows of the pile start at the left, under one another.
            let mut out: Vec<Rect> = Vec::new();
            for (i, (r, row)) in old.iter().enumerate() {
                let first = old.iter().position(|o| o.1 == *row).unwrap_or(i);
                out.push(r.translate(Vec2::new(stage.left() - old[first].0.left(), top - lift)));
            }
            out.push(Rect::from_min_size(Pos2::new(stage.left(), top + above), Vec2::new(shapes[n - 1] * k, k)));
            if self.rtl { for r in &mut out { *r = mirrored(*r, stage); } }
            out
        };
        if self.still {
            for (i, (r, _)) in self.block(stage, 6).into_iter().enumerate() { self.draw(i, r, Turn::NONE, self.shade(self.paints.text, 1.)); }
            return;
        }
        let (new, age) = (set(count), self.age(count - 1));
        let old = if count > 1 { set(count - 1) } else { Vec::new() };
        for i in 0..count {
            if i + 1 == count {
                let from = Pos2::new(new[i].left(), new[i].bottom());
                let t = spring(age);
                let turn = Turn { pivot: from, grow: between(1.45, 1., t), angle: between(0.05, 0., t) * chance(self.index + i).signum(), shift: Vec2::new(0., between(stage.height() * 0.16, 0., t)) };
                self.draw(i, new[i], turn, self.shade(self.lit(i), smooth(age / 0.07)));
            } else {
                let tone = theme::mix(self.paints.first, self.paints.text, if i + 2 == count { smooth(age / 0.25) } else { 1. });
                self.draw(i, blend(old[i], new[i], spring(age).min(1.04)), Turn::NONE, self.shade(tone, between(1., 0.78, smooth(age / 0.3))));
            }
        }
    }

    /// Words lock into one tight block while the view leans in on each as it is sung.
    fn clusters(&self) {
        let set = self.block(self.stage.shrink2(self.stage.size() * Vec2::new(0.04, 0.05)), 6);
        let now = self.now();
        let spot = |i: usize| self.stage.center() + (set[i].0.center() - self.stage.center()) * 0.6;
        let t = ease(self.age(now) / 0.5);
        let look = if now == 0 { spot(0) } else { spot(now - 1) + (spot(now) - spot(now - 1)) * t };
        let closer = if self.still { 0. } else { smooth(1. - (self.since - self.length) / 0.7) };
        let lean = chance(self.index * 7 + 3) * 0.035;
        let view = Turn { pivot: look, grow: between(1., 1.10, closer) + 0.012 * self.since.min(6.), angle: if self.still { 0. } else { lean * closer }, shift: (self.stage.center() - look) * 0.45 * closer };
        let whole = set.iter().fold(Rect::NOTHING, |all, w| all.union(w.0));
        let view = if self.still { Turn::NONE } else { view.kept_in(whole, self.stage.shrink(self.stage.height() * 0.02)) };
        for (i, (rect, row)) in set.iter().enumerate() {
            let age = self.age(i);
            if age <= 0. { continue; }
            let from = [Vec2::new(-1., 0.), Vec2::new(0., 1.), Vec2::new(1., 0.), Vec2::new(0., -1.)][(row + i + self.index) % 4];
            let t = spring(age);
            let moved = rect.translate(from * rect.height() * 0.9 * (1. - t));
            let moved = Rect::from_center_size(moved.center(), moved.size() * between(0.7, 1., t));
            self.draw(i, moved, view, self.shade(self.lit(i), smooth(age / 0.08)));
        }
    }

    /// Rows of the line slide past each other; the one in the middle keeps the word being sung
    /// in sight.
    fn grid(&self) {
        let (stage, wide_to) = (self.stage, self.wide);
        let clip = self.painter.with_clip_rect(wide_to);
        let pitch = stage.height() / 7.;
        // Rows go on above and below until they are out of sight.
        let half = (wide_to.height() / pitch * 0.5).ceil() as usize + 1;
        let rows = 2 * half + 1;
        let tall = pitch / (1. + self.lead().max(0.2));
        let shapes = self.shapes();
        let gap = tall * 0.42;
        let (at, wide) = self.ribbon(tall, gap);
        let now = self.now();
        let middle = |i: usize| at[i] + shapes[i] * tall * 0.5;
        let hit = if self.still { 0. } else { (-self.age(now) * 5.).exp() };
        for row in 0..rows {
            let far = row as i32 - rows as i32 / 2;
            let main = far == 0;
            let clip = clip.of(if main { Kind::Solid } else { Kind::Flat });
            let k = if main { 1.75 } else { 1. };
            let y = stage.center().y + far as f32 * pitch + if main { 0. } else { far.signum() as f32 * pitch * 0.42 } - tall * k * 0.5;
            if y > wide_to.bottom() || y + tall * k < wide_to.top() { continue; }
            let slide = if main {
                let t = ease(self.age(now) / 0.4);
                let look = if now == 0 { middle(0) } else { between(middle(now - 1), middle(now), t) };
                stage.width() * 0.5 - if self.still { wide * 0.5 } else { look } * k
            } else {
                let pace = if row % 2 == 0 { 1. } else { -1. } * (42. + 14. * far.abs() as f32);
                stage.width() * 0.5 + if self.still { 0. } else { self.song * pace } + row as f32 * wide * 0.37
            };
            let step = wide * k;
            let mut x = wide_to.left() + (stage.left() - wide_to.left() + slide).rem_euclid(step) - step;
            let own = stage.left() + slide;
            while x < wide_to.right() {
                let here = main && (x - own).abs() < step * 0.5;
                for i in 0..shapes.len() {
                    let rect = Rect::from_min_size(Pos2::new(x + at[i] * k, y), Vec2::new(shapes[i] * tall * k, tall * k));
                    if rect.right() < wide_to.left() || rect.left() > wide_to.right() { continue; }
                    let (tint, a) = if here {
                        let on = smooth(self.age(i) / 0.12);
                        (theme::mix(self.paints.rest, self.lit(i), on), between(0.35, 1., on))
                    } else if main { (self.paints.rest, 0.16) } else {
                        let same = i == now && !self.still;
                        let tone = if row % 3 == 0 { self.paints.second } else { self.paints.first };
                        (tone, (0.30 - 0.05 * far.abs() as f32).max(0.08) * if same { 1.9 + hit } else { 1. })
                    };
                    self.pass(&clip, i, rect, Turn { shift: self.out.shift, ..Turn::NONE }, self.shade(tint, a));
                }
                x += step;
            }
        }
    }

    /// Rows fill the height; the one being sung swells while the others give way.
    fn stretch(&self) {
        let set = self.block(self.stage, 4);
        let rows = set.last().map_or(0, |r| r.1 + 1);
        let first = |row: usize| set.iter().position(|r| r.1 == row).unwrap_or(0);
        let wants: Vec<f32> = (0..rows).map(|row| {
            if self.still || rows == 1 { return 1.; }
            let rise = if row == 0 { 1. } else { spring(self.age(first(row)) * 0.8) };
            let fall = if row + 1 == rows { 0. } else { spring(self.age(first(row + 1)) * 0.8) };
            1. + 2.6 * (rise - fall).max(-0.12)
        }).collect();
        let gap = self.stage.height() * if self.inks.iter().any(|i| i.laid.joined()) { 0.06 } else if self.face == Face::Poster { 0.02 } else { 0.075 };
        let room = self.stage.height() - gap * (rows as f32 - 1.);
        // The last row keeps room for what hangs below it.
        let hang = set.iter().zip(&self.inks).filter(|(w, _)| w.1 + 1 == rows).map(|(_, ink)| ink.below).fold(0., f32::max);
        let total: f32 = wants.iter().sum::<f32>() + wants.last().unwrap_or(&0.) * hang;
        // Its rows leave little room between them.
        let brush = Brush { rise: 0.10, ..self.painter.clone() };
        let mut y = self.stage.top();
        for (row, want) in wants.iter().enumerate() {
            let tall = room * want / total;
            let own: Vec<usize> = (0..set.len()).filter(|&i| set[i].1 == row).collect();
            let (left, right) = own.iter().fold((f32::MAX, f32::MIN), |(l, r), &i| (l.min(set[i].0.left()), r.max(set[i].0.right())));
            let k = self.stage.width() / (right - left).max(1.);
            for &i in &own {
                let r = set[i].0;
                let cell = Rect::from_min_size(Pos2::new(self.stage.left() + (r.left() - left) * k, y), Vec2::new(r.width() * k, tall));
                let age = self.age(i);
                let on = smooth(age / 0.12);
                // The word snaps wide, then springs back into its cell.
                let pop = if self.still || age < 0. { 0. } else { (-age * 7.).exp() * (age * 16.).cos() * 0.10 };
                let tint = self.shade(theme::mix(self.paints.rest, self.lit(i), on), between(0.16, 1., on));
                self.lay(&brush, i, Rect::from_center_size(cell.center(), Vec2::new(cell.width() * (1. + pop), cell.height() * (1. - pop))), Turn::NONE, tint);
            }
            y += tall + gap;
        }
    }

    /// The words that are shown together where only a few fit, by the word that is sung.
    fn few(&self, most: f32) -> (usize, usize) {
        let shapes = self.shapes();
        let mut groups: Vec<(usize, usize, f32)> = Vec::new();
        for (i, s) in shapes.iter().enumerate() {
            match groups.last_mut() { Some(g) if g.2 + s + self.space() <= most => { g.1 = i + 1; g.2 += s + self.space(); } _ => groups.push((i, i + 1, *s)) }
        }
        let now = self.now();
        groups.into_iter().find(|g| (g.0..g.1).contains(&now)).map_or((0, shapes.len()), |g| (g.0, g.1))
    }

    /// A few words at a time, huge and much deeper than elsewhere, seen from a side that goes
    /// slowly around them.
    fn layers(&self) {
        let (from, to) = if self.still { (0, self.inks.len()) } else { self.few(8.) };
        let area = self.stage.shrink2(Vec2::new(self.stage.width() * 0.06, self.stage.height() * 0.11));
        let set = self.place(&self.shapes()[from..to], self.lead() * 1.2, area, if self.still { 5 } else { 3 });
        let around = if self.still { 1. } else { self.song * 0.55 + self.index as f32 };
        let brush = Brush { depth: 0.30, way: Vec2::new(around.cos() * 0.8, 0.55 + 0.45 * around.sin().abs()), ..self.painter.clone() };
        for (i, (rect, _)) in set.iter().enumerate() {
            let word = from + i;
            let age = self.age(word);
            if age <= 0. { continue; }
            // It lands first, and then grows its depth.
            let brush = Brush { depth: brush.depth * spring(age * 0.8), ..brush.clone() };
            let turn = Turn { grow: between(1.6, 1., spring(age)) * self.out.grow, ..Turn::NONE };
            fill(&brush, &self.inks[word], *rect, Turn { pivot: rect.center(), shift: self.out.shift, ..turn }, self.shade(self.paints.text, smooth(age / 0.1)));
        }
    }

    /// Letters ride a wave that rises under the word being sung.
    fn wave(&self) {
        let set = self.block(self.stage.shrink2(self.stage.size() * Vec2::new(0.03, 0.10)), 3);
        let now = self.now();
        for (i, (rect, row)) in set.iter().enumerate() {
            let age = self.age(i);
            let count = self.inks[i].letters.max(1) as f32;
            let share = if self.still { 1. } else { ((self.pace.reached(self.since) - self.from[i] as f32) / count).clamp(0., 1.) };
            let first = self.paints.first;
            let lit = self.lit(i);
            letters(&self.painter, &self.inks[i], *rect, self.out, &|n, at| {
                let phase = at.x / self.stage.width() * 7. - self.song * 3.6 + *row as f32;
                // The crest passes through the word, letter by letter.
                let crest = if self.still || i != now { 0. } else { (1. - ((n as f32 + 0.5) / count - share).abs() * 2.2).max(0.) * smooth(age / 0.1) * (1. - smooth((self.since - self.length) / 0.4)) };
                let sway = if self.still { 0. } else { phase.sin() * rect.height() * 0.07 };
                let on = if self.still { 1. } else if age < 0. { 0. } else if i == now { smooth((share * count - n as f32 + 1.) * 1.2) } else { 1. };
                let tone = theme::mix(theme::mix(self.paints.rest, lit, on), first, crest * 0.6);
                (Vec2::new(0., sway - crest * rect.height() * 0.30), 1. + crest * 0.22, self.shade(tone, between(0.30, 1., on)))
            });
        }
    }

    /// The word being sung flies out through the screen again and again behind itself.
    fn tunnel(&self) {
        let now = self.now();
        let (from, to) = if self.still { (0, self.inks.len()) } else { (now, now + 1) };
        let area = Rect::from_center_size(self.stage.center(), self.stage.size() * Vec2::new(0.6, 0.44));
        let set = self.place(&self.shapes()[from..to], self.lead(), area, if self.still { 4 } else { 2 });
        let clip = self.painter.with_clip_rect(self.wide);
        let age = self.age(from);
        let copies = 11;
        let flow = if self.still { 0. } else { self.song * 0.9 };
        let hit = if self.still { 0. } else { (-self.age(self.now()) * 4.).exp() };
        for n in 0..copies {
            let place = (n as f32 + flow.fract()) / copies as f32;
            let grow = 0.16 * (34f32).powf(place);
            let number = n as i64 - flow.floor() as i64;
            let tone = if number.rem_euclid(2) == 0 { self.paints.first } else { self.paints.second };
            let a = smooth(place * 5.) * smooth((1. - place) * 3.) * (0.26 + 0.20 * hit) * smooth(age / 0.2);
            let turn = Turn { pivot: self.stage.center(), grow, angle: if self.still { 0. } else { (place - 0.5) * 0.35 * (self.song * 0.23).sin() }, shift: Vec2::ZERO };
            // Leave the middle to the words themselves.
            let a = a * (1. - 0.75 * (1. - (grow.ln().abs() * 1.6).min(1.)));
            for (i, (rect, _)) in set.iter().enumerate() { fill(&clip.of(Kind::Flat), &self.inks[from + i], *rect, turn, self.shade(tone, a)); }
        }
        for (i, (rect, _)) in set.iter().enumerate() {
            let age = self.age(from + i);
            if age <= 0. { continue; }
            self.draw(from + i, *rect, Turn::grown(self.stage.center(), between(0.35, 1., spring(age))), self.shade(self.lit(from + i), smooth(age / 0.1)));
        }
    }

    /// One row as tall as the screen allows runs past, always at the word being sung.
    fn ticker(&self) {
        let (stage, wide_to) = (self.stage, self.wide);
        let clip = self.painter.with_clip_rect(wide_to);
        let shapes = self.shapes();
        if self.still { return self.burst(); }
        let tall = stage.height() * 0.42;
        let gap = tall * 0.30;
        let (at, wide) = self.ribbon(tall, gap);
        // A camera that glides through the words instead of stopping at each.
        let now = self.now();
        let middle = |i: usize| at[i] + shapes[i] * tall * 0.5;
        let end = self.begins.get(now + 1).copied().unwrap_or(self.length);
        let share = ((self.since - self.begins[now]) / (end - self.begins[now]).max(0.1)).clamp(0., 1.);
        let look = if now + 1 < shapes.len() { between(middle(now), middle(now + 1), smooth(share) * 0.75 + share * 0.25) } else { middle(now) + smooth(share) * gap };
        let start = between(stage.width() * 0.45, 0., ease(self.since / 0.5));
        let y = stage.center().y - tall * 0.5;
        for (i, shape) in shapes.iter().enumerate() {
            let x = stage.center().x - look + at[i] + start;
            let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(shape * tall, tall));
            if rect.right() < wide_to.left() || rect.left() > wide_to.right() { continue; }
            let on = smooth(self.age(i) / 0.14 + 0.2);
            let tint = theme::mix(self.paints.first, self.lit(i), on);
            let pop = if self.age(i) > 0. { (-self.age(i) * 8.).exp() * 0.07 } else { 0. };
            self.pass(&clip, i, rect, Turn { shift: self.out.shift, ..Turn::grown(rect.center(), 1. + pop) }, self.shade(tint, between(0.20, 1., on)));
        }
        let small = stage.height() * 0.085;
        for (side, tone) in [(-1f32, self.paints.first), (1., self.paints.second)] {
            let y = stage.center().y + side * stage.height() * 0.42 - small * 0.5;
            let step = wide * small / tall + small;
            let mut x = wide_to.left() - step + (self.song * 70. * -side).rem_euclid(step);
            while x < wide_to.right() {
                for (i, shape) in shapes.iter().enumerate() {
                    self.pass(&clip.of(Kind::Plain), i, Rect::from_min_size(Pos2::new(x + at[i] * small / tall, y), Vec2::new(shape * small, small)), Turn::NONE, self.shade(tone, if i == now { 0.8 } else { 0.32 }));
                }
                x += step;
            }
        }
    }

    /// Words are slammed down one by one, each at its own angle.
    fn scatter(&self) {
        let set = self.block(self.stage.shrink2(self.stage.size() * Vec2::new(0.07, 0.09)), 5);
        let now = self.now();
        let shake = if self.still { 0. } else { (-self.age(now) * 11.).exp() * self.stage.height() * 0.014 };
        let brush = Brush { alone: true, ..self.painter.clone() };
        let jolt = Vec2::new((self.song * 83.).sin(), (self.song * 97.).cos()) * shake;
        for (i, (rect, _)) in set.iter().enumerate() {
            let age = self.age(i);
            if age <= 0. { continue; }
            let seed = self.index * 31 + i;
            let angle = if self.still { 0. } else { chance(seed) * 0.13 };
            let off = Vec2::new(chance(seed + 500) * 0.10, chance(seed + 900) * 0.12) * rect.height();
            let t = ease(age / 0.2);
            let centre = rect.center() + if self.still { Vec2::ZERO } else { off };
            let place = Rect::from_center_size(centre, rect.size() * between(0.92, 1.06, chance(seed + 77) * 0.5 + 0.5));
            let turn = Turn { pivot: centre, grow: between(2.6, 1., t), angle: angle + (1. - t) * 0.35 * chance(seed + 5), shift: jolt };
            // Its shadow closes in as it lands.
            let under = Turn { shift: jolt + Vec2::new(0.06, 0.09) * rect.height() * (1. + 5. * (1. - t)), ..turn };
            self.lay(&brush.of(Kind::Plain), i, place, under, self.shade(Color32::BLACK, 0.45 * t));
            let tone = match (seed * 5) % 4 { 0 => self.paints.first, 1 if self.inks.len() > 3 => self.paints.second, _ => self.paints.text };
            self.lay(&brush, i, place, turn, self.shade(tone, smooth(age / 0.07)));
        }
    }

    /// Words come out of a mist, and sink back into it.
    fn haze(&self) {
        let set = self.block(self.stage.shrink2(self.stage.size() * Vec2::new(0.05, 0.1)), 4);
        let now = self.now();
        for (i, (rect, _)) in set.iter().enumerate() {
            let age = self.age(i);
            let t = if self.still { 1. } else { smooth((age + 0.12) / 0.7) };
            if t <= 0. { continue; }
            let drift = if self.still { Vec2::ZERO } else { Vec2::new((self.song * 0.5 + i as f32).sin() * 0.03, (self.song * 0.41 + i as f32 * 1.7).cos() * 0.035 + (1. - t) * 0.35) * rect.height() };
            let place = rect.translate(drift);
            let turn = Turn::grown(place.center(), between(1.12, 1., t));
            let glow = if self.still { 0. } else if i == now { smooth(age / 0.3) } else { 1. - smooth((self.since - self.begins.get(i + 1).copied().unwrap_or(self.length)) / 0.9) * 0.75 };
            soft(&self.painter, &self.mist[i], place, turn, rect.height() * 0.24, self.shade(self.paints.first, 0.5 * glow * t));
            if t < 1. { soft(&self.painter, &self.mist[i], place, turn, rect.height() * 0.30 * (1. - t), self.shade(self.paints.text, smooth(t * 2.) * (1. - t * t))); }
            fill(&self.painter, &self.inks[i], place, turn, self.shade(self.paints.text, smooth((t - 0.35) / 0.6)));
        }
    }

    /// A few words at a time in the middle, with little pictures of what they speak of. Letters
    /// come in as they are sung, and the phrase before rises and goes out word by word.
    fn signed(&self) {
        const SPACE: f32 = 0.46;
        let shapes = self.shapes();
        let sign = |i: usize| self.signs.get(i).and_then(Option::as_ref);
        // Wide pictures are made as large as tall ones, not as tall.
        let size = |ink: &Ink| { let k = 1.34 / ink.shape().max(1.); Vec2::new(ink.shape() * k, k) };
        let mut from = 0;
        let runs: Vec<(usize, usize, f32)> = self.ends.iter().map(|&end| {
            let run = (from..end).map(|i| shapes[i] + SPACE + sign(i).map_or(0., |s| size(s).x + SPACE * 0.75)).sum::<f32>() - SPACE;
            let own = (from, end, run);
            from = end;
            own
        }).collect();
        let count = runs.len() as f32;
        let widest = runs.iter().map(|r| r.2).fold(0.01, f32::max);
        let tall = (self.stage.width() * 0.92 / widest).min(self.stage.height() * if self.still { 0.8 / (count * 1.7).max(4.7) } else { 0.24 });
        let settled = theme::mix(self.paints.first, self.paints.text, 0.42);
        for (n, &(from, end, run)) in runs.iter().enumerate() {
            let begin = self.begins[from];
            if !self.still && self.since < begin - 0.12 { break; }
            // The next one pushes it up, a little before it is sung.
            let next = runs.get(n + 1).map_or(self.until, |r| self.begins[r.0]);
            let left = if self.still { -1. } else { self.since - next + 0.12 };
            if left > RISE + 0.12 { continue; }
            let up = ease(left / 0.42);
            let y = self.stage.center().y - tall * 0.5 + if self.still { (n as f32 - (count - 1.) * 0.5) * tall * 1.7 } else { -up * tall * 1.75 };
            let away = Turn { pivot: Pos2::new(self.stage.center().x, y + tall * 0.5), grow: 1. - 0.12 * up, ..Turn::NONE };
            let place = |r: Rect| if self.rtl { mirrored(r, self.stage) } else { r };
            let mut x = self.stage.center().x - run * tall * 0.5;
            for i in from..end {
                let age = self.age(i);
                let over = if self.still { 1. } else { smooth((self.since - self.begins.get(i + 1).copied().unwrap_or(self.length + 0.6)) / 0.35) };
                // The oldest words go out first.
                let gone = if left <= 0. { 1. } else { 1. - smooth((left - 0.10 - 0.30 * (i - from) as f32 / (end - from) as f32) / 0.36) };
                let old = if self.still { 1. } else { 1. - 0.35 * smooth((self.since - self.begins.get(i + 2).copied().unwrap_or(f32::MAX)) / 0.5) };
                let a = gone * old;
                if let Some(ink) = sign(i) {
                    let wide = size(ink) * tall;
                    let rect = place(Rect::from_min_size(Pos2::new(x, y + (tall - wide.y) * 0.5), wide));
                    x += wide.x + SPACE * 0.75 * tall;
                    // It is there a moment before its word.
                    let t = if self.still { 1. } else { spring(age + 0.10) };
                    let on = smooth((age + 0.10) / 0.12);
                    let tone = theme::mix(self.paints.text, theme::mix(self.paints.first, self.paints.text, 0.2), if self.still { 1. } else { smooth((age - 0.12) / 0.5) });
                    letters(&self.painter, ink, rect, self.leaving(away), &|_, _| (Vec2::ZERO, between(0.5, 1., t), self.shade(tone, on * a)));
                }
                let rect = place(Rect::from_min_size(Pos2::new(x, y), Vec2::new(shapes[i] * tall, tall)));
                x += (shapes[i] + SPACE) * tall;
                let reached = if self.still { f32::MAX } else { self.pace.reached(self.since) - self.from[i] as f32 };
                let joined = self.inks[i].laid.joined();
                let side = if self.rtl { -1. } else { 1. };
                letters(&self.painter, &self.inks[i], rect, self.leaving(away), &|n, _| {
                    // A letter is on its way in as the one before it is sung.
                    let t = if self.still { 1. } else if joined { ease((age + 0.05) / 0.25) } else { (age / 0.07).clamp(0., 1.).min(ease((reached - n as f32 + 1.) / 1.6)).max(smooth((age - 0.35) / 0.2)) };
                    let tone = theme::mix(self.paints.text, settled, over);
                    (Vec2::new(side * (1. - t) * 0.45, (1. - t) * 0.12) * tall, between(0.9, 1., t), self.shade(tone, smooth(t) * a * between(1., 0.85, over)))
                });
            }
        }
    }
    /// `turn`, on the way out along with the line.
    fn leaving(&self, turn: Turn) -> Turn {
        let out = self.out;
        Turn { grow: turn.grow * out.grow, shift: out.shift + (turn.pivot - out.pivot) * (out.grow - 1.), ..turn }
    }

    /// Solid colour sweeps in with each line, and the words are printed on it.
    fn cards(&self) {
        let sheet = sheet(self.paints, self.index);
        let light = light_sheet(sheet);
        let type_on = if light { Color32::from_rgb(14, 13, 16) } else { self.paints.text };
        let spot = if light { theme::mix(self.paints.second, Color32::BLACK, 0.4) } else { self.paints.first };
        let t = if self.still { 1. } else { ease(self.since / 0.32) };
        // It covers everything, or has round corners where something stands beside it.
        let all = self.wide == self.painter.painter.ctx().content_rect();
        let s = if all { self.wide } else { self.stage.expand(10.) };
        let seen = match self.index % 4 {
            0 => Rect::from_min_max(s.min, Pos2::new(between(s.left(), s.right(), t), s.bottom())),
            1 => Rect::from_min_max(Pos2::new(s.left(), between(s.bottom(), s.top(), t)), s.max),
            2 => Rect::from_min_max(Pos2::new(between(s.right(), s.left(), t), s.top()), s.max),
            _ => Rect::from_min_max(s.min, Pos2::new(s.right(), between(s.top(), s.bottom(), t))),
        };
        self.painter.sheet(seen, if all { 0. } else { theme::radius::XL as f32 }, sheet.gamma_multiply(self.alpha));
        let clip = self.painter.with_clip_rect(seen);
        for (i, (rect, _)) in self.block(self.stage.shrink2(Vec2::splat(self.stage.height() * 0.07)), 5).iter().enumerate() {
            let age = self.age(i);
            if age <= 0. { continue; }
            // Printed from below its own line, like a sheet out of a press.
            let up = (1. - ease(age / 0.24)) * rect.height() * 1.7;
            let room = Rect::from_min_max(Pos2::new(s.left(), rect.top() - rect.height() * 0.25), Pos2::new(s.right(), rect.bottom() + rect.height() * 0.62));
            let tint = if i == self.now() && self.sounding() { spot } else { type_on };
            fill(&clip.with_clip_rect(room.intersect(seen)), &self.inks[i], rect.translate(Vec2::new(0., up)), Turn::NONE, tint.gamma_multiply(self.alpha));
        }
    }
}

/// The colour of a card.
fn sheet(paints: Paints, line: usize) -> Color32 {
    [paints.first, Color32::from_rgb(20, 19, 23), theme::mix(paints.second, Color32::BLACK, 0.5), Color32::from_rgb(244, 241, 234)][line % 4]
}
fn light_sheet(sheet: Color32) -> bool { theme::luminance(sheet) > 0.18 }

/// Words of a constellation: this many share a sky before the next one takes over.
const SKY: usize = 15;
/// Seconds before its word that a star starts to show and the line sets out for it, at most.
const AHEAD: f64 = 0.5;
/// Which lines share a sky, by how many words each has. Lines without any belong to none, and
/// `apart` tells that a line has nothing to do with the one before it.
fn skies(counts: &[usize], apart: &dyn Fn(usize) -> bool) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<(std::ops::Range<usize>, usize)> = Vec::new();
    for (i, &count) in counts.iter().enumerate().filter(|c| *c.1 > 0) {
        match out.last_mut() {
            Some((range, sum)) if range.end == i && *sum + count <= SKY && !apart(i) => { range.end = i + 1; *sum += count; }
            _ => out.push((i..i + 1, count)),
        }
    }
    out.into_iter().map(|o| o.0).collect()
}
/// Whether the way from `a` to `b` leads through `r`.
fn crosses(a: Pos2, b: Pos2, r: Rect) -> bool {
    let (d, mut from, mut to) = (b - a, 0f32, 1f32);
    for (start, way, low, high) in [(a.x, d.x, r.left(), r.right()), (a.y, d.y, r.top(), r.bottom())] {
        if way.abs() < 1e-4 { if start < low || start > high { return false; } continue; }
        let (x, y) = ((low - start) / way, (high - start) / way);
        from = from.max(x.min(y));
        to = to.min(x.max(y));
    }
    from <= to
}
/// Scatters stars over `stage`, each a stretch away from the one before it, with its word above
/// or below it. `words` are the sizes of the words and `stars` the radii of their stars. Of many
/// places tried, the one is taken where the word covers nothing and no line runs through it.
fn constellation(words: &[Vec2], stars: &[f32], stage: Rect, seed: usize) -> Vec<(Pos2, Rect)> {
    let mut out: Vec<(Pos2, Rect)> = Vec::new();
    let reach = (stage.width() * stage.height()).sqrt();
    for (i, (&size, &r)) in words.iter().zip(stars).enumerate() {
        let mut best = (f32::MAX, (stage.center(), Rect::from_center_size(stage.center(), size)));
        for n in 0..900 {
            // Close by first, and anywhere at all where that is full.
            let near = n < 120;
            if !near && best.0 < 2. { break; }
            let luck = |salt: usize| chance(seed * 7919 + i * 613 + n * 31 + salt) * 0.5 + 0.5;
            let from = out.last().map(|o| o.0);
            let at = match from {
                Some(from) if near => from + Vec2::angled(luck(1) * std::f32::consts::TAU) * Vec2::new(1.25, 0.8) * reach * between(0.17, 0.42, luck(2)),
                None if near => stage.min + stage.size() * Vec2::new(between(0.12, 0.5, luck(1)), between(0.2, 0.8, luck(2))),
                _ => stage.min + stage.size() * Vec2::new(luck(1), luck(2)),
            };
            let side = if n % 2 == 0 { 1. } else { -1. };
            let (rim, hang) = (r * 1.4, r * 1.75 + size.y * 1.12);
            let (above, below) = if side > 0. { (rim, hang) } else { (hang, rim) };
            let at = Pos2::new(at.x.clamp(stage.left() + rim, (stage.right() - rim).max(stage.left() + rim)), at.y.clamp(stage.top() + above, (stage.bottom() - below).max(stage.top() + above)));
            let middle = at + Vec2::new((luck(3) - 0.5) * size.x * 0.3, side * (r * 1.75 + size.y * 0.62));
            let word = Rect::from_center_size(middle, size);
            let word = word.translate(Vec2::new((stage.left() - word.left()).max(0.) + (stage.right() - word.right()).min(0.), 0.));
            let star = Rect::from_center_size(at, Vec2::splat(r * 2.8));
            let own = word.union(star);
            let mut bad = 0.;
            let room = own.expand(size.y * 0.35);
            for (j, (other, their)) in out.iter().enumerate() {
                let theirs = their.union(Rect::from_center_size(*other, Vec2::splat(stars[j] * 2.8)));
                if room.intersects(theirs) { let both = room.intersect(theirs); bad += 6. + 30. * both.area() / own.area().min(theirs.area()).max(1.); }
                if from.is_some_and(|from| crosses(from, at, *their)) { bad += 2.2; }
                if j + 1 < out.len() && from.is_some_and(|from| crosses(from, at, Rect::from_center_size(*other, Vec2::splat(stars[j] * 2.2)))) { bad += 2.5; }
                if j > 0 && crosses(out[j - 1].0, *other, word.expand(size.y * 0.1)) { bad += 2.2; }
                // Lines may cross, but a web of few crossings is the clearer one.
                if let (Some(from), true) = (from, j > 0 && j + 1 < out.len()) { if meet(from, at, out[j - 1].0, *other) { bad += 0.5; } }
            }
            if from.is_some_and(|from| crosses(from, at, word)) { bad += 2.; }
            // Nor straight back along the line that led here.
            if let (Some(from), true) = (from, i > 1) { if (at - from).normalized().dot((out[i - 2].0 - from).normalized()) > 0.95 { bad += 2.5; } }
            bad += luck(4) * 0.4;
            if bad < best.0 { best = (bad, (at, word)); }
        }
        out.push(best.1);
    }
    out
}
/// Whether two lines cross.
fn meet(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let side = |p: Pos2, q: Pos2, r: Pos2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x) > 0.;
    side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
}
/// The word of a line that is the largest in its sky, if any: one that is held or comes back
/// throughout the song, but no short one. Each is its letters, how long it is sung, and how often.
fn leading(words: &[(usize, f32, usize)]) -> Option<usize> {
    let worth = |w: &(usize, f32, usize)| w.1.min(2.) + 0.12 * w.2.min(10) as f32 + 0.03 * w.0.min(10) as f32;
    if words.len() < 2 { return None; }
    (0..words.len()).filter(|&i| words[i].0 >= 4).max_by(|&a, &b| worth(&words[a]).total_cmp(&worth(&words[b])))
}

/// A word of a constellation, and its star.
struct Star { line: usize, ink: Ink, begin: f64, end: f64, at: Pos2, rect: Rect, r: f32, leads: bool }
struct Sky { stars: Vec<Star>, from: f64, until: f64 }

/// The light of a word sung from `begin` to `end`: it flares up, and dies away slowly.
fn glow(since: f32, begin: f32, end: f32) -> f32 {
    if since < begin { return 0.; }
    smooth((since - begin) / 0.09) * (1. + 0.5 * (-(since - begin) * 6.).exp()) * (1. - smooth((since - end) / 0.8))
}

/// Draws a line as it is now, and on `past` as it was `shutter` seconds ago. `at` sets what
/// else depends on the time.
fn show<'a>(mut line: Line<'a>, style: Style, past: &'a Page, shutter: f32, at: &dyn Fn(&mut Line<'a>)) {
    if line.inks.is_empty() { return; }
    at(&mut line);
    line.show(style);
    if shutter <= 0. { return; }
    line.since -= shutter;
    line.song -= shutter;
    at(&mut line);
    line.painter = Brush::new(&line.painter.painter, past);
    line.show(style);
}

/// The font moving lyrics are drawn from. Letters are drawn once, large, and scaled from there;
/// scripts with thousands of letters use a smaller size, to keep the font texture small.
fn font_for(text: &str, face: Face) -> egui::FontId {
    egui::FontId::new(if script::needs(text) { SIZES[1] } else { SIZES[2] }, face.family())
}
/// `widths` are those of the letters now, and `widest` when the word has opened up.
fn ink(painter: &egui::Painter, s: &str, font: &egui::FontId, widths: &[f32], widest: &[f32]) -> Ink {
    let lay = |s: &str| Laid::new(painter, s, font, f32::INFINITY);
    let bounds = |g: &Laid| g.rows(painter.ctx()).iter().flat_map(|r| &r.quads).fold(Rect::NOTHING, |b, q| b.union(q.rect));
    let laid = lay(s);
    let own = bounds(&laid);
    let own = if own.is_positive() { own } else { Rect::from_min_size(Pos2::ZERO, Vec2::splat(font.size * 0.5)) };
    let (top, foot) = laid.stands(font.size).unwrap_or_else(|| { let tall = bounds(&lay("H")); if tall.is_positive() { (tall.top(), tall.bottom()) } else { (own.top(), own.bottom()) } });
    let (mut left, mut right) = (own.left(), own.right());
    if let Some(row) = laid.rows(painter.ctx()).first().filter(|_| !widest.is_empty()) { let to = script::stretched(row, widest, f32::INFINITY); (left, right) = (to(left), to(right)); }
    Ink { id: 0, cell: Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, foot)), laid, widths: widths.to_vec(), letters: s.chars().count(), forces: Vec::new(), glow: 0., light: None, below: ((own.bottom() - foot) / (foot - top).max(1.)).max(0.), rim: false, text: s.to_owned(), font: font.clone(), rows: Default::default() }
}
/// What goes on from line to line.
enum Scene { None, Sky(Vec<Sky>), Flight(Vec<Flier>), Wall(std::sync::Arc<Vec<Slab>>, Vec<Brick>) }
/// A word on the wall, by its slab and its number there, and the letters of it that have been sung.
struct Brick { slab: usize, spot: usize, ink: Ink, mist: Ink, reached: f32 }
/// A word on the way that the view flies along. `place` is its number on that way.
struct Flier { ink: Ink, sign: Option<Ink>, place: f32, begin: f64, end: f64, tall: f32, side: f32 }

/// How far along the way the view is: at each word as it is sung, and in between it lingers
/// before it takes off for the next one. `stops` are the numbers of the words and their times.
fn travelled(stops: &[(f32, f64)], song: f64) -> f32 {
    let Some(next) = stops.iter().position(|s| s.1 > song) else {
        return stops.last().map_or(0., |s| s.0 + 0.10 * (1. - (-(song - s.1) as f32).exp()));
    };
    let (to, at) = stops[next];
    let (from, since) = if next == 0 { (to - 1., f64::MIN) } else { stops[next - 1] };
    let gap = (at - since) as f32;
    let drift = 0.10 * (1. - (-((song - since) as f32)).exp());
    let dash = gap.min(0.40);
    let t = smooth(1. - (at - song) as f32 / dash);
    from + drift + (to - from - drift) * t
}
/// How large something is that is `far` words away: 1 where words are sung, and less and less
/// with the distance.
fn nearness(far: f32) -> f32 { 1. / (1. + 0.72 * far).max(0.12) }

fn draw_flight(brush: &Brush, flight: &[Flier], stage: Rect, song: f64, paints: Paints, alpha: f32) {
    let stops: Vec<(f32, f64)> = flight.iter().map(|f| (f.place, f.begin)).collect();
    let view = travelled(&stops, song);
    let speed = (view - travelled(&stops, song - 0.05)).max(0.);
    // Where the way comes from, and how far below it words pass.
    let (gate, deep) = (Pos2::new(stage.center().x, stage.top() + stage.height() * 0.13), stage.height() * 0.40);
    // Specks that rush by and show how fast it goes.
    let middle = Pos2::new(stage.center().x, stage.top() + stage.height() * 0.36);
    let reach = stage.size().length() * 0.10;
    let specks = (0..46).filter_map(|n| {
        let way = Vec2::angled((chance(n * 5 + 1) + 1.) * std::f32::consts::PI);
        let depth = (chance(n * 5 + 2) * 0.5 + 0.5 - view * 0.16 - song as f32 * 0.012).rem_euclid(1.) + 0.10;
        let at = |depth: f32| middle + way * reach * between(0.7, 1.5, chance(n * 5 + 3) * 0.5 + 0.5) / depth.max(0.05);
        let (head, tail) = (at(depth), at(depth + 0.004 + speed * 0.10));
        if !stage.expand(40.).contains(head) { return None; }
        let a = alpha * smooth((1.1 - depth) * 4.) * between(0.16, 0.6, (speed * 4.).min(1.));
        Some(egui::Shape::line_segment([tail, head], egui::Stroke::new(between(1., 2., 1. - depth), theme::mix(paints.text, paints.first, 0.35).gamma_multiply(a))))
    }).collect::<Vec<_>>();
    brush.shapes(specks.into_iter());
    for word in flight.iter().rev() {
        let far = word.place - view;
        // Far ahead it is still in the dark, and behind the view it is gone.
        if !(-1.15..4.6).contains(&far) { continue; }
        let near = nearness(far);
        let ahead = smooth((song - word.begin) as f32 / 0.10 + 0.6);
        let rests = 1. - 0.7 * smooth((song - word.end - 3.) as f32 / 1.5);
        let a = alpha * rests * smooth((4.6 - far) / 3.4) * smooth((far + 1.15) / 0.6);
        let tall = word.tall * near;
        let wide = word.ink.shape() * tall;
        let picture = word.sign.as_ref().map(|s| { let k = 1.15 * tall / s.shape().max(1.); Vec2::new(s.shape() * k, k) });
        let whole = wide + picture.map_or(0., |p| p.x + 0.3 * tall);
        let at = Pos2::new(gate.x + word.side * stage.width() * near, gate.y + deep * near);
        let left = at.x - whole * 0.5;
        let tint = theme::mix(theme::mix(paints.text, paints.first, (far * 0.4).clamp(0., 0.65)), paints.text, ahead).gamma_multiply(a);
        let own = Brush { depth: 0.08, rise: 0.16, ..brush.clone() };
        let rtl = word.ink.laid.rtl();
        fill(&own, &word.ink, Rect::from_min_size(Pos2::new(if rtl { left + whole - wide } else { left }, at.y - tall * 0.5), Vec2::new(wide, tall)), Turn::NONE, tint);
        if let (Some(sign), Some(size)) = (&word.sign, picture) {
            let x = if rtl { left } else { left + whole - size.x };
            fill(&own, sign, Rect::from_min_size(Pos2::new(x, at.y - size.y * 0.5), size), Turn::NONE, theme::mix(paints.text, paints.first, 0.75).gamma_multiply(a));
        }
    }
}

/// What can be seen of the wall. What is sung lights up, what is still to come is faint, and
/// what stands beside it is out of focus.
fn draw_wall(brush: &Brush, wall: &[Slab], bricks: &[Brick], stage: Rect, song: f64, paints: Paints, alpha: f32) {
    if wall.is_empty() { return; }
    let view = words_wall::view(wall, song);
    let to = |r: Rect| Rect::from_min_max(stage.center() + (r.min - view.at) * view.zoom, stage.center() + (r.max - view.at) * view.zoom);
    let (screen, foot) = (brush.painter.clip_rect(), stage.height() * 0.07);
    for brick in bricks {
        let (slab, spot) = (&wall[brick.slab], &wall[brick.slab].spots[brick.spot]);
        let rect = to(spot.rect);
        if !rect.expand(rect.height() * 0.5).intersects(screen) { continue; }
        let focus = if brick.slab == view.slab { view.come } else if brick.slab + 1 == view.slab { 1. - view.come } else { 0. };
        // An old block doesn't shine through a solo.
        let focus = focus * (1. - 0.7 * smooth((song - slab.end - 3.) as f32 / 1.5));
        let sharp = smooth(focus * 1.7);
        // What is written at the foot of the window keeps its place.
        let low = |y: f32| smooth((stage.bottom() + foot * 0.6 - y) / foot);
        let age = (song - spot.begin) as f32;
        let turn = Turn { shift: Vec2::new(0., rect.height() * 0.13 * (1. - ease(age / 0.32))), ..Turn::NONE };
        let faint = 0.13 * alpha;
        if sharp < 0.99 {
            letters(&brush.of(Kind::Plain), &brick.mist, rect, turn, &|_, at| (Vec2::ZERO, 1., paints.text.gamma_multiply(faint * (1. - sharp) * low(at.y))));
        }
        if sharp > 0.01 {
            let count = brick.ink.letters.max(1) as f32;
            let own = Brush { depth: 0.06, rise: 0.12, kind: if spot.rim { Kind::Flat } else { Kind::Solid }, ..brush.clone() };
            letters(&own, &brick.ink, rect, turn, &|n, at| {
                let on = if age <= 0. { 0. } else if brick.ink.laid.joined() { smooth(age / 0.18) } else { smooth((brick.reached - n as f32 + 0.6).min(count) * 0.8) };
                (Vec2::ZERO, 1., theme::mix(paints.rest, paints.text, on).gamma_multiply(sharp * low(at.y) * between(faint, alpha, on * focus.max(0.13))))
            });
        }
    }
}

/// A picture as a word of one letter, whose cell is just what can be seen of it.
fn sign_ink(painter: &egui::Painter, sign: char, size: f32) -> Ink {
    let mut ink = ink(painter, &sign.to_string(), &egui::FontId::new(size, egui::FontFamily::Name(crate::signs::FAMILY.into())), &[], &[]);
    let seen = ink.laid.rows(painter.ctx()).iter().flat_map(|r| &r.quads).fold(Rect::NOTHING, |b, q| b.union(q.rect));
    if seen.is_positive() { ink.cell = seen; }
    ink.below = 0.;
    ink
}
/// Where the phrases of a line end: a few words each, about as long as one another.
fn phrases(shapes: &[f32]) -> Vec<usize> {
    if shapes.is_empty() { return Vec::new(); }
    let widths: Vec<f32> = shapes.iter().map(|s| s + 0.5).collect();
    let wide: f32 = widths.iter().sum();
    split(&widths, ((shapes.len() as f32 / 4.).ceil()).max((wide / 15.).ceil()).max(1.) as usize)
}
/// Seconds a phrase takes to rise out of sight after the next one began.
const RISE: f32 = 0.75;
/// The part of a line's letter widths that belongs to one of its words.
fn own<'a>(widths: &'a [f32], from: usize, word: &str) -> &'a [f32] { widths.get(from..(from + word.chars().count()).min(widths.len())).unwrap_or(&[]) }

/// Every word is a star, and a line runs from each to the next as the song goes on. What has
/// been sung stays in the sky, pale, until the next sky takes over.
fn draw_web(brush: &Brush, web: &[Sky], song: f64, paints: Paints, still: Option<usize>, shine: bool, alpha: f32) {
    let (mut back, mut front) = (Vec::new(), Vec::new());
    let mut last: Option<(Pos2, f64, f32)> = None;
    let pale = theme::mix(paints.first, paints.text, 0.55);
    for sky in web {
        let count = sky.stars.len() as f32;
        let ended = sky.stars.last().map_or(0., |s| s.end);
        // Through a long break it steps back.
        let rests = if still.is_some() { 1. } else { 1. - 0.7 * smooth((song - ended - 3.5) as f32 / 1.5) };
        for (i, star) in sky.stars.iter().enumerate() {
            let age = (song - star.begin) as f32;
            let (on, over, gone) = match still {
                Some(line) => (if star.line <= line { 1. } else { 0. }, if star.line < line { 1. } else { 0. }, 0.),
                // The oldest leave first.
                None => (smooth(age / 0.12), smooth((song - star.end.max(star.begin + 0.12)) as f32 / 0.45), smooth(((song - sky.until) as f32 + 0.45 - 0.5 * i as f32 / count) / 0.5)),
            };
            let a = alpha * rests * (1. - gone);
            let before = last.filter(|_| i > 0 || sky.from < f64::MAX);
            last = Some((star.at, star.begin, star.r * 0.62));
            if a <= 0. { continue; }
            let float = |p: Pos2, seed: usize| if still.is_some() { p } else { p + Vec2::new((song as f32 * 0.55 + seed as f32 * 1.9).sin(), (song as f32 * 0.43 + seed as f32 * 2.7).cos()) * star.rect.height().min(60.) * 0.05 };
            let drift = float(star.at, star.ink.id) - star.at;
            // It sets out in time to arrive with the voice.
            let ahead = before.map_or(AHEAD, |b| (star.begin - b.1).clamp(0.08, AHEAD)) as f32;
            let comes = if still.is_some() { on } else { smooth(age / ahead + 1.) };
            if let Some((from, _, r)) = before.filter(|_| comes > 0.) {
                let way = star.at + drift - from;
                let long = way.length().max(1.);
                let (start, end) = (from + way * (r * 1.2 / long).min(0.4), from + way * (comes * (1. - (star.r * 0.75 / long).min(0.4))));
                // The line over from the sky before goes with it.
                let a = if i == 0 { a * (1. - smooth((song - sky.from - 0.1) as f32 / 0.5)) } else { a };
                if (end - start).dot(way) > 0. {
                    let fresh = on * (1. - over);
                    let wide = (star.rect.height() * if star.leads { 0.018 } else { 0.034 }).clamp(1., 2.6);
                    back.push(egui::Shape::line_segment([start, end], egui::Stroke::new(wide, theme::mix(pale, paints.first, (1. - on).max(fresh)).gamma_multiply(a * between(0.42, 0.85, (1. - on).max(fresh))))));
                }
            }
            let at = star.at + drift;
            let waits = i == 0 && before.is_none() && age < 0. && still.is_none();
            let small = if waits { 0.30 + 0.08 * (song as f32 * 2.4).sin() } else { 0.26 * comes };
            let r = star.r * if on <= 0. { small } else { between(0.26, 1., if still.is_some() { 1. } else { spring(age) }) * between(1., 0.62, over) };
            if r > 0.3 {
                if shine { front.extend(solid::shine(at, r * 3.2, paints.first, a * between(0.30, 0.62, on) * (1. - over))); }
                front.push(solid::star(at, r, theme::mix(paints.first, pale, over).gamma_multiply(a * between(1., 0.8, over))));
                // A thin ring goes out from it and stays while its word lasts.
                if !star.leads && on > 0. && over < 1. { front.push(egui::Shape::circle_stroke(at, star.r * between(0.7, 1.42, if still.is_some() { 1. } else { ease(age / 0.3) }), egui::Stroke::new((star.r * 0.07).clamp(1., 2.4), paints.first.gamma_multiply(a * on * (1. - over) * 0.9)))); }
            }
            if on <= 0. { continue; }
            let settled = between(1., if star.leads { 0.68 } else { 0.8 }, over);
            let turn = Turn { shift: drift, ..Turn::grown(star.at, settled * between(0.84, 1., if still.is_some() { 1. } else { spring(age) })) };
            let tint = theme::mix(theme::mix(paints.text, paints.first, if star.leads { 0.28 } else { 0. }), pale, over);
            fill(&Brush { depth: 0.07, rise: 0.2, ..brush.clone() }, &star.ink, star.rect, turn, tint.gamma_multiply(a * on * between(1., 0.62, over)));
        }
    }
    brush.shapes(back.into_iter().chain(front));
}

impl SkewPlay {
    /// How this song looks where that is left to it.
    pub(crate) fn look(&mut self, lines: &[lyrics::Line]) -> std::sync::Arc<Look> {
        let known = self.song_look.as_ref().filter(|l| l.0 == self.lyrics_key);
        if let Some((_, look)) = known.filter(|l| l.1.text == crate::vibe::print(lines)) { return look.clone(); }
        let (title, explicit) = self.snapshot.current.as_ref().map_or_else(Default::default, |t| (lyrics::clean(t).0, t.explicit));
        let song = crate::vibe::Song { id: &self.lyrics_key, title: &title, explicit };
        // Better lyrics can arrive while it plays, but it doesn't change its clothes for them.
        let look = std::sync::Arc::new(known.map_or_else(|| crate::vibe::of(song, lines), |l| crate::vibe::again(&l.1, song, lines)));
        self.song_look = Some((self.lyrics_key.clone(), look.clone()));
        look
    }
    /// Draws the lyrics into `area` in one of the moving styles. Without timed lyrics there is
    /// nothing to move with, so those are left to the floating view.
    pub(crate) fn moving_lyrics(&mut self, ui: &mut egui::Ui, area: Rect, style: Style) {
        let ready = self.snapshot.current.is_some() && !self.lyrics_loading && self.lyrics_error.is_empty()
            && self.lyrics.as_ref().is_some_and(|l| l.synced && !l.instrumental && !l.lines.is_empty());
        if !ready { self.light_sheet = false; return self.floating_lyrics(ui, area); }
        let ctx = ui.ctx().clone();
        let lines = self.lyrics.as_ref().map(|l| l.lines.clone()).unwrap_or_default();
        let song = self.lyrics_time();
        let active = lyrics::active_index(&lines, song);
        let animate = self.live;
        // With the screen to itself, light and shadows needn't end where the words do.
        let screen = ctx.content_rect();
        let mut painter = ui.painter_at(area);
        let wide = if area.width() > screen.width() * 0.85 { screen } else { area };
        painter.set_clip_rect(wide);
        let edge = (area.width() * 0.025).clamp(12., 40.);
        let stage = area.shrink2(Vec2::new(edge, (area.height() * 0.035).clamp(14., 36.)));
        let look = self.look(&lines);
        let face = match self.lyrics_face { Face::Match if style == Style::Flight => Face::Heavy, Face::Match if matches!(style, Style::Plain | Style::Stars | Style::Signs | Style::Wall) => Face::Clean, Face::Match => look.face, face => face };
        let style_on = |i: usize| style.on(i, &look);

        let pictures = ctx.fonts(|f| f.font_image_size());
        let empty = |i: usize| lines[i].text.trim().is_empty();
        // Letters new to the font texture can make it grow, which moves every letter in it. So
        // the next lines' are added before anything is drawn, which also saves time at their start.
        for i in active.map_or(0..2, |a| a.saturating_sub(1)..a + 3) {
            if let Some(line) = lines.get(i) { for (_, word) in words(&line.text) {
                let word = face.set(&word);
                ink(&painter, &word, &font_for(&word, face), &[], &[]);
                if self.glow_lyrics { Laid::light(&painter, &word, &egui::FontId::new(LIGHT, face.family()), f32::INFINITY); }
                if style_on(i) == Style::Haze { ink(&painter, &word, &egui::FontId::new(MIST, face.family()), &[], &[]); }
            } }
        }
        // Each line has the colours of its part of the song. What shows several lines goes over from
        // one part's to the next one's.
        let own_paints = |app: &Self, i: usize| if style == Style::Plain { theme::plain_paints() } else { app.part_paints(&look, i) };
        let paints = match active {
            Some(i) if i > 0 && animate && look.part(i) != look.part(i - 1) => own_paints(self, i - 1).towards(own_paints(self, i), smooth(((song - lines[i].time) / 0.6) as f32)),
            _ => own_paints(self, active.unwrap_or(0)),
        };
        self.feel(&lines, active, song, ui.input(|i| i.stable_dt).clamp(0., 0.05));
        self.light_sheet = active.is_some_and(|i| style_on(i) == Style::Cards && !lines[i].text.trim().is_empty() && light_sheet(sheet(own_paints(self, i), i)));
        let (page, past) = (Page::default(), Page::default());
        let shine = self.glow_lyrics;
        // Paused, or with Animations off, everything stands sharp.
        let shutter = if animate && self.snapshot.playing { solid::SHUTTER * self.snapshot.speed() } else { 0. };
        let still = if animate { None } else { active };
        // Styles that go on from line to line, instead of starting afresh with each.
        let scene = |i: usize| {
            let of = style_on(i);
            let mine = |n: usize| style_on(n) == of;
            match of {
                Style::Stars => Scene::Sky(self.web(&painter, face, stage, &lines, &mine, song, still)),
                Style::Wall if animate => { let (wall, bricks) = self.word_wall(&painter, face, stage, &lines, &mine, song); Scene::Wall(wall, bricks) }
                Style::Flight if animate => Scene::Flight(self.flight(&painter, face, stage, &lines, &mine, i, song)),
                _ => Scene::None,
            }
        };
        let draw = |scene: &Scene, alpha: f32| match scene {
            Scene::None => {}
            Scene::Sky(web) => {
                draw_web(&Brush::new(&painter, &page), web, song, paints, still, shine, alpha);
                if shutter > 0. { draw_web(&Brush::new(&painter, &past), web, song - shutter as f64, paints, still, false, alpha); }
            }
            Scene::Wall(wall, bricks) => {
                draw_wall(&Brush::new(&painter, &page), wall, bricks, stage, song, paints, alpha);
                if shutter > 0. { draw_wall(&Brush::new(&painter, &past), wall, bricks, stage, song - shutter as f64, paints, alpha); }
            }
            Scene::Flight(flight) => {
                draw_flight(&Brush::new(&painter, &page), flight, stage, song, paints, alpha);
                if shutter > 0. { draw_flight(&Brush::new(&painter, &past), flight, stage, song - shutter as f64, paints, alpha); }
            }
        };
        let here = scene(active.unwrap_or(0));
        let since = active.map_or(f64::MAX, |i| song - lines[i].time);
        let before = active.filter(|&i| animate && since < LEAVE && i > 0 && style_on(i - 1) != style_on(i)).map_or(Scene::None, |i| scene(i - 1));
        let fading = 1. - smooth((since / LEAVE) as f32 * 1.6);
        // The pictures before the words of a line, which light up along with them.
        let signs = |i: usize, ends: &[usize], inks: &[Ink]| -> Vec<Option<Ink>> {
            let parts = words(&lines[i].text);
            let mut from = 0;
            let found: Vec<Option<char>> = ends.iter().flat_map(|&end| { let own: Vec<&str> = parts[from..end].iter().map(|w| w.1.as_str()).collect(); from = end; crate::signs::phrase(&own) }).collect();
            found.into_iter().enumerate().map(|(n, sign)| sign.map(|sign| {
                let set = |size: f32| sign_ink(&painter, sign, size);
                Ink { id: i * 1000 + 500 + n, light: inks[n].light.as_ref().map(|l| Box::new(Ink { glow: l.glow * 0.7, ..set(LIGHT) })), ..set(SIZES[2]) }
            })).collect()
        };
        let make = |i: usize, stage: Rect| {
            let line = &lines[i];
            let words = words(&line.text);
            let pace = Singing::of(line, lines.get(i + 1).map(|n| n.time));
            let since = (song - line.time) as f32;
            // Held words open up as they are sung, into room that is kept for them.
            let (now, most) = if animate { (pace.widths(&line.text, since, 1.), pace.widest(&line.text)) } else { Default::default() };
            let set = |size: Option<f32>| -> Vec<Ink> { words.iter().enumerate().map(|(n, (from, word))| {
                let text = face.set(word);
                let font = size.map_or_else(|| font_for(&text, face), |size| egui::FontId::new(size, face.family()));
                Ink { id: i * 1000 + n, forces: self.stressed.word(i, *from, word.chars().count()), ..ink(&painter, &text, &font, own(&now, *from, word), own(&most, *from, word)) }
            }).collect() };
            let mut inks = set(None);
            // Print on a card gives off no light.
            if animate && shine && style_on(i) != Style::Cards {
                for (n, (ink, mut light)) in inks.iter_mut().zip(set(Some(LIGHT))).enumerate() {
                    light.glow = glow(since, pace.begin(words[n].0), words.get(n + 1).map_or(pace.length, |w| pace.begin(w.0)));
                    ink.light = Some(Box::new(light));
                }
            }
            let ends = if style_on(i) == Style::Signs { phrases(&inks.iter().map(Ink::shape).collect::<Vec<_>>()) } else { Vec::new() };
            Line {
                painter: Brush::new(&painter, &page), stage, wide, face, paints: own_paints(self, i), index: i, begins: words.iter().map(|w| pace.begin(w.0)).collect(),
                rtl: Laid::new(&painter, &line.text, &egui::FontId::new(MIST, face.family()), f32::INFINITY).rtl(),
                signs: signs(i, &ends, &inks), ends, until: lines.get(i + 1).map_or(f32::MAX, |n| (n.time - line.time) as f32),
                mist: if style_on(i) == Style::Haze { set(Some(MIST)) } else { Vec::new() },
                inks, length: pace.length, from: words.iter().map(|w| w.0).collect(), pace,
                since, song: song as f32, still: !animate, alpha: 1., out: Turn::NONE,
            }
        };
        let deep = self.deep_lyrics;
        let finish_in = |paints: Paints| solid::paint(&painter, stage, paints, deep, shine, page.take(), &past.take());
        let finish = || finish_in(paints);
        if style == Style::Drum {
            self.drum(&Brush::new(&painter, &page), face, stage, &lines, active, song, paints);
            if shutter > 0. { self.drum(&Brush::new(&painter, &past), face, stage, &lines, active, song - shutter as f64, paints); }
            finish();
        } else if !matches!(here, Scene::None) {
            draw(&before, fading);
            finish();
            if let Some(i) = active.filter(|&i| animate && since < LEAVE && i > 0 && !empty(i - 1) && style_on(i - 1) != style_on(i) && matches!(before, Scene::None)) {
                show(make(i - 1, stage), style_on(i - 1), &past, shutter, &|last| last.alpha = fading);
                finish_in(own_paints(self, i - 1));
            }
            draw(&here, 1.);
            finish();
            let response = ui.interact(stage, egui::Id::new(("moving-lyrics", &self.lyrics_key)), egui::Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, active.map_or("", |i| lines[i].text.as_str())));
        } else if let Some(i) = active.filter(|&i| !empty(i)) {
            let line = make(i, stage);
            draw(&before, fading);
            finish();
            // The line before leaves as this one arrives.
            let rises = i > 0 && style_on(i - 1) == Style::Signs && style_on(i) == Style::Signs;
            if animate && since < if rises { RISE as f64 } else { LEAVE } && i > 0 && !empty(i - 1) && matches!(before, Scene::None) {
                let last = make(i - 1, stage);
                let stays = rises || style_on(i) == Style::Cards && style_on(i - 1) == Style::Cards;
                let start = (lines[i].time - lines[i - 1].time) as f32;
                show(last, style_on(i - 1), &past, shutter, &|last| if !stays {
                    let gone = smooth((last.since - start) / LEAVE as f32);
                    // Out of the way of the first word before it is gone.
                    last.alpha = 1. - smooth((last.since - start) / LEAVE as f32 * 3.);
                    let way = [Vec2::new(0., -1.), Vec2::new(-1., 0.), Vec2::new(0., 1.), Vec2::new(1., 0.)][i % 4];
                    last.out = Turn { pivot: stage.center(), grow: 1. + gone * 0.18, angle: 0., shift: way * gone * stage.height() * 0.26 };
                });
                finish_in(own_paints(self, i - 1));
            }
            // Long after its last word a line fades, so an old one doesn't stand through a solo.
            show(line, style_on(i), &past, shutter, &|line| if animate { line.alpha = 1. - 0.75 * smooth((line.since - line.length - 3.5) / 1.5); });
            finish_in(own_paints(self, i));
            let response = ui.interact(stage, egui::Id::new(("moving-lyrics", &self.lyrics_key)), egui::Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &lines[i].text));
        } else {
            // Before the words start, and in breaks: three dots that breathe.
            let r = (stage.width() * 0.012).clamp(7., 16.);
            for dot in 0..3 {
                let swell = if animate { (song * 2.4 - dot as f64 * 0.5).sin() as f32 * 0.5 + 0.5 } else { 0.5 };
                painter.circle_filled(stage.center() + Vec2::new((dot as f32 - 1.) * r * 4., 0.), r * (1. + 0.35 * swell), theme::mix(paints.rest, paints.first, swell));
            }
        }
        // Letters drawn for the first time made their texture grow: what was placed before that
        // points at the wrong part of it.
        if ctx.fonts(|f| f.font_image_size()) != pictures { ctx.request_discard("new letters in the lyrics"); }
        if animate && self.snapshot.playing { ctx.request_repaint(); } else { self.wake_for_next_line(&ctx, &lines, active, song); }
    }

    /// The skies that can be seen now, with every word in its place.
    #[allow(clippy::too_many_arguments)]
    fn web(&self, painter: &egui::Painter, face: Face, stage: Rect, lines: &[lyrics::Line], mine: &dyn Fn(usize) -> bool, song: f64, still: Option<usize>) -> Vec<Sky> {
        let parts: Vec<Vec<(usize, String)>> = lines.iter().enumerate().map(|(i, l)| if mine(i) { words(&l.text) } else { Vec::new() }).collect();
        let counts: Vec<usize> = parts.iter().map(Vec::len).collect();
        let ranges = skies(&counts, &|i| i > 0 && lines[i].time - lines[i - 1].time > 9.);
        let bare = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let live = still.is_none();
        let mut out = Vec::new();
        for (n, range) in ranges.iter().enumerate() {
            let (from, until) = (lines[range.start].time, ranges.get(n + 1).map_or(f64::MAX, |r| lines[r.start].time));
            // The first one is there from the start, as a star that waits.
            if until + 0.7 < song || from - AHEAD > song && n > 0 { continue; }
            if !live && !still.is_some_and(|i| range.contains(&i)) { continue; }
            let total: usize = counts[range.clone()].iter().sum();
            let unit = (stage.width() * stage.height()).sqrt() * 0.062 * (11. / total.max(8) as f32).sqrt().min(1.);
            let mut stars = Vec::new();
            for i in range.clone() {
                let line = &lines[i];
                let pace = Singing::of(line, lines.get(i + 1).map(|n| n.time));
                let since = (song - line.time) as f32;
                let (now, most) = if live { (pace.widths(&line.text, since, 1.), pace.widest(&line.text)) } else { Default::default() };
                let ends = |n: usize| parts[i].get(n + 1).map_or(pace.length, |w| pace.begin(w.0));
                let heard: Vec<(usize, f32, usize)> = parts[i].iter().enumerate().map(|(n, (at, w))| {
                    let plain = bare(w);
                    (plain.chars().count(), ends(n) - pace.begin(*at), if plain.chars().count() < 4 { 0 } else { parts.iter().flatten().filter(|p| p.1.len() < w.len() + 3 && bare(&p.1) == plain).count() })
                }).collect();
                let leads = leading(&heard);
                for (n, (at, w)) in parts[i].iter().enumerate() {
                    let text = face.set(w);
                    let set = |size: egui::FontId| Ink { id: i * 1000 + n, forces: self.stressed.word(i, *at, w.chars().count()), ..ink(painter, &text, &size, own(&now, *at, w), own(&most, *at, w)) };
                    let mut ink = set(font_for(&text, face));
                    if live && self.glow_lyrics {
                        let mut light = set(egui::FontId::new(LIGHT, face.family()));
                        light.glow = glow(since, pace.begin(*at), ends(n)) * if leads == Some(n) { 0.6 } else { 1. };
                        ink.light = Some(Box::new(light));
                    }
                    let leads = leads == Some(n);
                    stars.push(Star { line: i, ink, begin: line.time + pace.begin(*at) as f64, end: line.time + ends(n) as f64, at: Pos2::ZERO, rect: Rect::ZERO, r: unit * if leads { 0.62 } else { 0.36 }, leads });
                }
            }
            let sizes: Vec<Vec2> = stars.iter().map(|s| { let tall = (unit * if s.leads { 1.9 } else { 1. }).min(stage.width() * 0.6 / s.ink.shape().max(0.1)); Vec2::new(s.ink.shape() * tall, tall) }).collect();
            let radii: Vec<f32> = stars.iter().map(|s| s.r).collect();
            // Finding the places takes a while, so they are kept as long as nothing changes size.
            let key = egui::Id::new((range.start, total, stage.min.x.to_bits(), stage.min.y.to_bits(), sizes.iter().map(|s| (s.x.round() as i32, s.y.round() as i32)).collect::<Vec<_>>()));
            type Places = std::sync::Arc<Vec<(egui::Id, Vec<(Pos2, Rect)>)>>;
            let kept = egui::Id::new("lyric-constellations");
            let known: Places = painter.ctx().data(|d| d.get_temp(kept)).unwrap_or_default();
            let places = known.iter().find(|k| k.0 == key).map(|k| k.1.clone()).unwrap_or_else(|| {
                let new = constellation(&sizes, &radii, stage, range.start + 1);
                let all: Places = known.iter().rev().take(3).rev().cloned().chain([(key, new.clone())]).collect::<Vec<_>>().into();
                painter.ctx().data_mut(|d| d.insert_temp(kept, all));
                new
            });
            for (star, (at, rect)) in stars.iter_mut().zip(places) { (star.at, star.rect) = (at, rect); }
            out.push(Sky { stars, from, until });
        }
        out
    }

    /// The whole song on its wall, and the words of it that are near the view.
    fn word_wall(&self, painter: &egui::Painter, face: Face, stage: Rect, lines: &[lyrics::Line], mine: &dyn Fn(usize) -> bool, song: f64) -> (std::sync::Arc<Vec<Slab>>, Vec<Brick>) {
        let pace = |i: usize| Singing::of(&lines[i], lines.get(i + 1).map(|n| n.time));
        // Finding the places takes a while, so they are kept as long as nothing changes.
        let own_lines: Vec<usize> = (0..lines.len()).filter(|&i| mine(i) && !lines[i].text.trim().is_empty()).collect();
        let key = egui::Id::new((&self.lyrics_key, face.key(), stage.width().round() as i32, stage.height().round() as i32, own_lines.iter().map(|&i| (i, lines[i].time.to_bits(), &lines[i].text)).collect::<Vec<_>>()));
        let kept = egui::Id::new("lyric-wall");
        type Kept = Option<(egui::Id, std::sync::Arc<Vec<Slab>>)>;
        let known: Kept = painter.ctx().data(|d| d.get_temp(kept)).unwrap_or_default();
        let wall = known.filter(|k| k.0 == key).map(|k| k.1).unwrap_or_else(|| {
            let bare = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).count();
            let said: Vec<(Said, Vec<usize>, Vec<f32>)> = own_lines.iter().map(|&i| {
                let (pace, parts) = (pace(i), words(&lines[i].text));
                let times: Vec<(f64, f64)> = parts.iter().enumerate().map(|(n, w)| (lines[i].time + pace.begin(w.0) as f64, lines[i].time + parts.get(n + 1).map_or(pace.length, |w| pace.begin(w.0)) as f64)).collect();
                let heard: Vec<(usize, f32, usize)> = parts.iter().zip(&times).map(|(w, t)| (bare(&w.1), (t.1 - t.0) as f32, 0)).collect();
                let rtl = Laid::new(painter, &lines[i].text, &egui::FontId::new(MIST, face.family()), f32::INFINITY).rtl();
                (Said { line: i, times, leads: leading(&heard), rtl, words: parts.iter().map(|w| face.set(&w.1)).collect() }, parts.iter().map(|w| w.0).collect(), pace.widest(&lines[i].text))
            }).collect();
            let shape = |s: &Said, n: usize, text: &str| {
                let Ok(at) = own_lines.binary_search(&s.line) else { return 1. };
                ink(painter, text, &egui::FontId::new(SIZES[0], face.family()), &[], own(&said[at].2, said[at].1[n], &s.words[n])).shape()
            };
            let lines: Vec<Said> = said.iter().map(|(s, ..)| Said { line: s.line, words: s.words.clone(), times: s.times.clone(), leads: s.leads, rtl: s.rtl }).collect();
            let new = std::sync::Arc::new(words_wall::build(&lines, stage.size(), &shape));
            painter.ctx().data_mut(|d| d.insert_temp::<Kept>(kept, Some((key, new.clone()))));
            new
        });
        let mut out = Vec::new();
        if wall.is_empty() { return (wall, out); }
        let view = words_wall::view(&wall, song);
        let seen = Rect::from_center_size(view.at, stage.size() * 1.5);
        for (n, slab) in wall.iter().enumerate().filter(|(_, s)| s.rect.intersects(seen)) {
            // Words of one line mostly follow each other.
            let mut line: Option<(usize, Singing, Vec<usize>, Vec<f32>, Vec<f32>)> = None;
            for (m, spot) in slab.spots.iter().enumerate().filter(|(_, s)| s.rect.intersects(seen)) {
                let i = spot.line;
                if line.as_ref().is_none_or(|l| l.0 != i) {
                    let pace = pace(i);
                    let (now, most) = (pace.widths(&lines[i].text, (song - lines[i].time) as f32, 1.), pace.widest(&lines[i].text));
                    line = Some((i, pace, words(&lines[i].text).into_iter().map(|w| w.0).collect(), now, most));
                }
                let Some((_, pace, starts, now, most)) = &line else { continue };
                let from = starts[spot.word];
                let count = spot.text.chars().count();
                let set = |size: egui::FontId| Ink { id: i * 1000 + spot.word, forces: self.stressed.word(i, from, count), ..ink(painter, &spot.text, &size, own(now, from, &spot.text), own(most, from, &spot.text)) };
                let since = (song - lines[i].time) as f32;
                let mut body = set(font_for(&spot.text, face));
                body.rim = spot.rim;
                if self.glow_lyrics { body.light = Some(Box::new(Ink { glow: glow(since, (spot.begin - lines[i].time) as f32, (spot.end - lines[i].time) as f32) * 0.8, ..set(egui::FontId::new(LIGHT, face.family())) })); }
                out.push(Brick { slab: n, spot: m, ink: body, mist: set(egui::FontId::new(LIGHT, face.family())), reached: pace.reached(since) - from as f32 });
            }
        }
        (wall, out)
    }

    /// The words that can be seen on the way from the line that is sung, `active`, onwards.
    #[allow(clippy::too_many_arguments)]
    fn flight(&self, painter: &egui::Painter, face: Face, stage: Rect, lines: &[lyrics::Line], mine: &dyn Fn(usize) -> bool, active: usize, song: f64) -> Vec<Flier> {
        let parts: Vec<Vec<(usize, String)>> = lines.iter().map(|l| words(&l.text)).collect();
        // Words change sides, also from one line to the next.
        let first = (0..active).rev().take_while(|&i| mine(i)).take(8).last().unwrap_or(active);
        let count = |to: usize| parts[..to].iter().map(Vec::len).sum::<usize>();
        let now = count(active);
        let mut place = count(first);
        let mut out: Vec<Flier> = Vec::new();
        for i in (first..lines.len()).take_while(|&i| mine(i)) {
            // Enough of them ahead already.
            if i > active && out.iter().filter(|f| f.begin > song).count() > 6 { break; }
            let line = &lines[i];
            let pace = Singing::of(line, lines.get(i + 1).map(|n| n.time));
            let since = (song - line.time) as f32;
            let (sung, most) = (pace.widths(&line.text, since, 1.), pace.widest(&line.text));
            let signs = crate::signs::each(&parts[i].iter().map(|w| w.1.as_str()).collect::<Vec<_>>());
            for (n, (at, w)) in parts[i].iter().enumerate() {
                let (from, to) = (pace.begin(*at), parts[i].get(n + 1).map_or(pace.length, |w| pace.begin(w.0)));
                place += 1;
                if place + 3 < now || since > to + 6. && i < active { continue; }
                let text = face.set(w);
                let set = |size: egui::FontId| Ink { id: i * 1000 + n, forces: self.stressed.word(i, *at, w.chars().count()), ..ink(painter, &text, &size, own(&sung, *at, w), own(&most, *at, w)) };
                let mut ink = set(font_for(&text, face));
                if self.glow_lyrics { ink.light = Some(Box::new(Ink { glow: glow(since, from, to) * 0.8, ..set(egui::FontId::new(LIGHT, face.family())) })); }
                let sign = signs[n].map(|c| Ink { id: i * 1000 + 500 + n, ..sign_ink(painter, c, SIZES[2]) });
                let long = ink.shape() + if sign.is_some() { 1.5 } else { 0. };
                let tall = (stage.height() * 0.155).min(stage.width() * 0.74 / long.max(0.1));
                // Long words stay near the middle.
                let side = (0.5 - long * tall / stage.width() * 0.5 - 0.04).clamp(0., 0.075) * if place % 2 == 0 { 1. } else { -1. };
                out.push(Flier { ink, sign, place: place as f32, begin: line.time + from as f64, end: line.time + to as f64, tall, side });
            }
        }
        out
    }

    /// Lines on a drum that rolls the one being sung to the front.
    fn drum(&self, brush: &Brush, face: Face, stage: Rect, lines: &[lyrics::Line], active: Option<usize>, song: f64, paints: Paints) {
        let painter = &brush.painter;
        let now = active.unwrap_or(0);
        let since = (song - lines[now].time) as f32;
        let at = now as f32 - if self.live && active.is_some() { 1. - spring(since * 0.85) } else { 0. };
        let radius = stage.height() * 0.5;
        for i in now.saturating_sub(5)..(now + 6).min(lines.len()) {
            let angle = (i as f32 - at) * 0.40;
            if angle.abs() > 1.45 { continue; }
            let line = &lines[i];
            let parts = words(&line.text);
            if parts.is_empty() { continue; }
            let pace = Singing::of(line, lines.get(i + 1).map(|n| n.time));
            let (now, most) = if self.live { (pace.widths(&line.text, (song - line.time) as f32, 1.), pace.widest(&line.text)) } else { Default::default() };
            let mut inks: Vec<(Ink, f32)> = parts.iter().enumerate().map(|(n, (from, w))| { let text = face.set(w); (Ink { id: i * 1000 + n, forces: self.stressed.word(i, *from, w.chars().count()), ..ink(painter, &text, &font_for(&text, face), own(&now, *from, w), own(&most, *from, w)) }, pace.begin(*from)) }).collect();
            if self.live && self.glow_lyrics && Some(i) == active { for n in 0..inks.len() {
                let end = inks.get(n + 1).map_or(pace.length, |w| w.1);
                let (from, w) = &parts[n];
                let text = face.set(w);
                let mut light = ink(painter, &text, &egui::FontId::new(LIGHT, face.family()), own(&now, *from, w), own(&most, *from, w));
                light.forces = inks[n].0.forces.clone();
                light.glow = glow((song - line.time) as f32, inks[n].1, end);
                inks[n].0.light = Some(Box::new(light));
            } }
            if inks[0].0.laid.rtl() { inks.reverse(); }
            let run: f32 = inks.iter().map(|w| w.0.shape() + 0.34).sum::<f32>() - 0.34;
            // Lines at the front are nearer, so larger, and those at the back lie flat.
            let near = 0.62 + 0.38 * angle.cos();
            let tall = (stage.width() * 0.98 / run).min(stage.height() * 0.19) * near;
            let y = stage.center().y + angle.sin() * radius * 1.06;
            let mut x = stage.center().x - run * tall * 0.5;
            for (word, begin) in &inks {
                let age = (song - line.time) as f32 - begin;
                let on = if Some(i) != active { 0. } else if self.live { smooth(age / 0.14) } else { 1. };
                let flat = tall * angle.cos();
                let rect = Rect::from_min_size(Pos2::new(x, y - flat * 0.5), Vec2::new(word.shape() * tall, flat));
                let tone = theme::mix(if i % 2 == 0 { paints.first } else { paints.second }, paints.text, on);
                fill(brush, word, rect, Turn::NONE, tone.gamma_multiply(between(0.42 * angle.cos().powi(2), 1., on)));
                x += (word.shape() + 0.34) * tall;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_come_back_from_their_saved_names() {
        for s in Style::all() { assert_eq!(Style::from_key(s.key()), Some(s)); }
        assert_eq!(Style::from_key("something new"), None);
        for f in Face::all() { assert_eq!(Face::from_key(f.key()), Some(f)); }
        assert!((0..60).all(|line| { let s = Style::Mix.on(line, &crate::vibe::of(Default::default(), &[])); s != Style::Mix && s.moves() }));
    }

    #[test]
    fn writing_without_spaces_is_split_and_words_are_not() {
        assert_eq!(words("  Hold the  golden hour "), [(2, "Hold".into()), (7, "the".into()), (12, "golden".into()), (19, "hour".to_string())]);
        assert_eq!(words("extraordinary").len(), 1);
        let parts = words("君の名前を呼んでいる");
        assert!(parts.len() > 1);
        assert_eq!(parts.iter().map(|p| p.1.as_str()).collect::<String>(), "君の名前を呼んでいる");
        // Marks are never left without their letter.
        assert!(words("ฉันรักเธอที่สุดในโลก").iter().all(|w| !('\u{e31}'..='\u{e3a}').contains(&w.1.chars().next().unwrap())));
    }

    #[test]
    fn every_word_lands_in_one_row() {
        for n in 1..14 {
            let widths: Vec<f32> = (0..n).map(|i| 20. + (i * 37 % 90) as f32).collect();
            for rows in 1..8 {
                let ends = split(&widths, rows);
                assert_eq!(ends.len(), rows.min(n));
                assert_eq!(*ends.last().unwrap(), n);
                assert!(ends[0] > 0 && ends.windows(2).all(|w| w[0] < w[1]), "{n} words, {rows} rows: {ends:?}");
            }
        }
    }

    #[test]
    fn a_block_stays_inside_its_space() {
        let area = Rect::from_min_size(Pos2::new(30., 40.), Vec2::new(700., 480.));
        for n in 1..16 {
            let shapes: Vec<f32> = (0..n).map(|i| 0.6 + (i * 53 % 26) as f32 / 8.).collect();
            let set = block(&shapes, 0.34, 0.3, area, 6);
            assert_eq!(set.len(), n);
            for (r, _) in &set { assert!(area.expand(0.1).contains_rect(*r), "{n}: {r:?}"); }
            // Words of a row stand side by side, and rows under one another.
            for (i, (a, row)) in set.iter().enumerate() {
                for (b, other) in &set[i + 1..] { assert!(if row == other { b.left() > a.right() } else { b.top() > a.bottom() }, "{n}: {a:?} {b:?}"); }
            }
        }
    }

    #[test]
    fn a_turn_can_be_kept_inside_its_space() {
        let room = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 600.));
        let what = Rect::from_min_size(Pos2::new(100., 60.), Vec2::new(800., 480.));
        for (x, y) in [(300., 0.), (-300., 200.), (0., -250.), (0., 0.)] {
            let turn = Turn { pivot: Pos2::new(200., 100.), grow: 1.1, angle: 0.03, shift: Vec2::new(x, y) }.kept_in(what, room);
            for corner in [what.left_top(), what.right_top(), what.left_bottom(), what.right_bottom()] { assert!(room.expand(0.1).contains(turn.apply(corner)), "{x} {y}"); }
        }
    }
    #[test]
    fn letters_are_drawn_from_pictures_of_about_their_size() {
        assert_eq!((fit(10., 5), fit(82., 5), fit(120., 5), fit(900., 5), fit(900., 3)), (40., 80., 160., 480., 160.));
    }
    #[test]
    fn words_glow_while_they_are_sung() {
        assert_eq!((glow(0.9, 1., 2.), glow(4., 1., 2.)), (0., 0.));
        assert!(glow(1.12, 1., 2.) > glow(1.8, 1., 2.) && glow(1.8, 1., 2.) > 0.95 && glow(2.4, 1., 2.) < 0.6);
    }
    #[test]
    fn phrases_are_short_and_hold_every_word() {
        assert_eq!(phrases(&[]), [0; 0]);
        for n in 1..20 {
            let ends = phrases(&vec![2.; n]);
            assert!(*ends.last().unwrap() == n && ends[0] <= 5 && ends.windows(2).all(|w| w[0] < w[1] && w[1] - w[0] <= 5), "{n}: {ends:?}");
        }
    }
    #[test]
    fn the_view_is_at_each_word_as_it_is_sung() {
        let stops = [(3., 10.), (4., 10.2), (5., 12.), (6., 12.4)];
        for (place, at) in stops { assert!((travelled(&stops, at) - place).abs() < 1e-3, "{place}"); }
        let way: Vec<f32> = (0..500).map(|n| travelled(&stops, 9. + n as f64 * 0.01)).collect();
        assert!(way.windows(2).all(|w| w[1] >= w[0] - 1e-4 && w[1] - w[0] < 0.2));
        // It lingers at a word that is held.
        assert!(travelled(&stops, 11.5) < 4.15 && (way[0] - 2.1).abs() < 0.01);
        assert!(nearness(0.) == 1. && nearness(1.) < 0.6 && nearness(-1.) > 3.);
    }
    #[test]
    fn a_sky_is_full_after_some_lines_and_ends_at_breaks() {
        assert_eq!(skies(&[5, 6, 4, 3, 0, 4, 30, 2, 2], &|i| i == 8), [0..3, 3..4, 5..6, 6..7, 7..8, 8..9]);
        assert!(skies(&[0, 0], &|_| false).is_empty());
    }
    #[test]
    fn stars_and_their_words_stay_apart_and_inside() {
        for (w, h) in [(1800., 1000.), (900., 620.), (520., 700.)] {
            let stage = Rect::from_min_size(Pos2::new(40., 30.), Vec2::new(w, h));
            let unit = (w * h).sqrt() * 0.062 * (11f32 / 15.).sqrt();
            let mut through = 0;
            for seed in 0..40 {
                let sizes: Vec<Vec2> = (0..15).map(|i| { let tall = unit * if i % 6 == 2 { 1.9 } else { 1. }; Vec2::new(tall * (0.9 + (i * 53 % 26) as f32 / 9.), tall) }).collect();
                let radii: Vec<f32> = (0..15).map(|i| unit * if i % 6 == 2 { 0.62 } else { 0.36 }).collect();
                let set = constellation(&sizes, &radii, stage, seed);
                assert_eq!(set.len(), 15);
                assert!(set.iter().all(|(at, r)| stage.expand(1.).contains(*at) && stage.expand(1.).contains_rect(*r)), "{w} {seed}");
                let hidden = set.iter().enumerate().map(|(i, a)| set[i + 1..].iter().filter(|b| a.1.intersects(b.1)).count()).sum::<usize>();
                assert!(hidden == 0, "{w}x{h}, {seed}: {hidden} words on others");
                let covered = set.iter().enumerate().map(|(i, a)| set.iter().enumerate().filter(|(j, b)| i != *j && b.1.contains(a.0)).count()).sum::<usize>();
                assert!(covered == 0, "{w}x{h}, {seed}: {covered} stars on words");
                through += set.windows(2).map(|w| set.iter().filter(|b| b.0 != w[0].0 && b.0 != w[1].0 && crosses(w[0].0, w[1].0, b.1)).count()).sum::<usize>();
            }
            // Of 560 lines, few run through a word.
            assert!(through < 40, "{w}x{h}: {through}");
        }
    }
    #[test]
    fn lines_know_what_they_run_through() {
        let r = Rect::from_min_size(Pos2::new(10., 10.), Vec2::splat(10.));
        assert!(crosses(Pos2::ZERO, Pos2::new(30., 30.), r) && crosses(Pos2::new(15., 0.), Pos2::new(15., 40.), r));
        assert!(!crosses(Pos2::ZERO, Pos2::new(9., 9.), r) && !crosses(Pos2::ZERO, Pos2::new(40., 5.), r));
    }
    #[test]
    fn the_word_that_leads_a_line_is_held_or_comes_back() {
        assert_eq!(leading(&[(2, 0.9, 0), (7, 0.5, 8), (5, 0.4, 1)]), Some(1));
        assert_eq!(leading(&[(4, 0.3, 1), (4, 1.6, 1)]), Some(1));
        assert_eq!((leading(&[(2, 3., 0), (3, 1., 0)]), leading(&[(8, 3., 2)])), (None, None));
    }
    #[test]
    fn springs_settle_and_turns_keep_their_middle() {
        assert_eq!((spring(-1.), spring(0.)), (0., 0.));
        assert!((spring(0.8) - 1.).abs() < 0.01 && (0..100).all(|i| spring(i as f32 * 0.01) < 1.15));
        let turn = Turn { pivot: Pos2::new(50., 20.), grow: 3., angle: 1., shift: Vec2::ZERO };
        assert_eq!(turn.apply(turn.pivot), turn.pivot);
        assert!((turn.apply(Pos2::new(51., 20.)) - turn.pivot).length() - 3. < 1e-3);
        assert!((0..500).all(|i| chance(i).abs() <= 1.));
    }
}
