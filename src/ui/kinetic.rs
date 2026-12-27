//! Moving lyrics: the line being sung fills the space as type that arrives word by word, in one
//! of a dozen styles, or in a new one every few lines.
//!
//! Every frame is worked out from the song's position alone, so jumping, pausing and changing
//! speed need no special care. With Animations off each line simply appears, whole and still.
use super::solid::{self, Brush, Kind, Mark, Page};
use crate::theme;
use crate::vibe::Look;
use crate::{lyrics, singing::Singing, script::{self, Laid, Row}, theme::Paints, SkewPlay};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::{cell::RefCell, rc::Rc};

/// How lyrics are shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Style { Thread, Floating, Plain, Match, Mix, Burst, Clusters, Grid, Stretch, Layers, Wave, Tunnel, Ticker, Scatter, Haze, Drum, Cards }

impl Style {
    const LIST: [(Self, &'static str, &'static str); 17] = [
        (Self::Thread, "thread", "Text thread"), (Self::Floating, "floating", "Floating lines"),
        (Self::Plain, "plain", "Plain"), (Self::Match, "match", "Match the song"), (Self::Mix, "mix", "Mix of all"), (Self::Burst, "burst", "Newest biggest"),
        (Self::Clusters, "clusters", "Word clusters"), (Self::Grid, "grid", "Moving grid"),
        (Self::Stretch, "stretch", "Elastic type"), (Self::Layers, "layers", "Layered letters"),
        (Self::Wave, "wave", "Wave"), (Self::Tunnel, "tunnel", "Tunnel"),
        (Self::Ticker, "ticker", "Giant ticker"), (Self::Scatter, "scatter", "Scatter"),
        (Self::Haze, "haze", "Soft haze"), (Self::Drum, "drum", "Rolling drum"),
        (Self::Cards, "cards", "Colour cards"),
    ];
    /// What `Mix` goes through, ordered so that neighbours look nothing alike.
    const TURNS: [Self; 11] = [Self::Burst, Self::Grid, Self::Scatter, Self::Stretch, Self::Haze, Self::Cards, Self::Clusters, Self::Tunnel, Self::Layers, Self::Ticker, Self::Wave];
    pub fn all() -> impl Iterator<Item = Self> { Self::LIST.into_iter().map(|l| l.0) }
    fn listed(self) -> &'static (Self, &'static str, &'static str) { Self::LIST.iter().find(|l| l.0 == self).unwrap_or(&Self::LIST[0]) }
    pub fn key(self) -> &'static str { self.listed().1 }
    pub fn name(self) -> &'static str { self.listed().2 }
    pub fn from_key(key: &str) -> Option<Self> { Self::all().find(|s| s.key() == key) }
    /// Drawn by this file, rather than as a list of lines.
    pub fn moves(self) -> bool { !matches!(self, Self::Thread | Self::Floating) }
    /// The style of one line of a song that looks like `look`.
    fn on(self, line: usize, look: &Look) -> Self {
        let turn = |turns: &[Self]| turns.get(line / 2 % turns.len().max(1)).copied().unwrap_or(Self::Burst);
        match self { Self::Mix => turn(&Self::TURNS), Self::Match => turn(&look.turns), style => style }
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
    fn family(self) -> egui::FontFamily { if self == Self::Clean { theme::strong() } else { egui::FontFamily::Name(self.key().into()) } }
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
    face: Face,
    paints: Paints,
    /// Which line of the song this is.
    index: usize,
    inks: Vec<Ink>,
    /// The words laid out very small, for `soft`.
    mist: Vec<Ink>,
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
            Style::Haze => self.haze(), Style::Cards => self.cards(), Style::Plain => self.plain(),
            Style::Thread | Style::Floating | Style::Match | Style::Mix | Style::Drum => {}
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
        let (left, right, reach) = (self.stage.left(), self.stage.right(), self.stage.width() * 0.09);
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
        let set = self.block(self.stage.shrink2(self.stage.size() * Vec2::new(0.1, 0.1)), 6);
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
        let stage = self.stage;
        let clip = self.painter.with_clip_rect(stage);
        let rows = 7;
        let pitch = stage.height() / rows as f32;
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
            let slide = if main {
                let t = ease(self.age(now) / 0.4);
                let look = if now == 0 { middle(0) } else { between(middle(now - 1), middle(now), t) };
                stage.width() * 0.5 - if self.still { wide * 0.5 } else { look } * k
            } else {
                let pace = if row % 2 == 0 { 1. } else { -1. } * (42. + 14. * far.abs() as f32);
                stage.width() * 0.5 + if self.still { 0. } else { self.song * pace } + row as f32 * wide * 0.37
            };
            let step = wide * k;
            let mut x = stage.left() + slide.rem_euclid(step) - step;
            let own = stage.left() + slide;
            while x < stage.right() {
                let here = main && (x - own).abs() < step * 0.5;
                for i in 0..shapes.len() {
                    let rect = Rect::from_min_size(Pos2::new(x + at[i] * k, y), Vec2::new(shapes[i] * tall * k, tall * k));
                    if rect.right() < stage.left() || rect.left() > stage.right() { continue; }
                    let (tint, a) = if here {
                        let on = smooth(self.age(i) / 0.12);
                        (theme::mix(self.paints.rest, self.lit(i), on), between(0.35, 1., on))
                    } else if main { (self.paints.rest, 0.16) } else {
                        let same = i == now && !self.still;
                        let tone = if row % 3 == 0 { self.paints.second } else { self.paints.first };
                        (tone, (0.30 - 0.055 * far.abs() as f32) * if same { 1.9 + hit } else { 1. })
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
        let set = self.block(self.stage.shrink2(self.stage.size() * Vec2::new(0.03, 0.14)), 3);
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
        let clip = self.painter.with_clip_rect(self.stage);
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
        let stage = self.stage;
        let clip = self.painter.with_clip_rect(stage);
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
            if rect.right() < stage.left() || rect.left() > stage.right() { continue; }
            let on = smooth(self.age(i) / 0.14 + 0.2);
            let tint = theme::mix(self.paints.first, self.lit(i), on);
            let pop = if self.age(i) > 0. { (-self.age(i) * 8.).exp() * 0.07 } else { 0. };
            self.pass(&clip, i, rect, Turn { shift: self.out.shift, ..Turn::grown(rect.center(), 1. + pop) }, self.shade(tint, between(0.20, 1., on)));
        }
        let small = stage.height() * 0.085;
        for (side, tone) in [(-1f32, self.paints.first), (1., self.paints.second)] {
            let y = stage.center().y + side * stage.height() * 0.42 - small * 0.5;
            let step = wide * small / tall + small;
            let mut x = stage.left() - step + (self.song * 70. * -side).rem_euclid(step);
            while x < stage.right() {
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
        let set = self.block(self.stage.shrink2(self.stage.size() * Vec2::new(0.09, 0.2)), 4);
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

    /// Solid colour sweeps in with each line, and the words are printed on it.
    fn cards(&self) {
        let sheets = [self.paints.first, Color32::from_rgb(20, 19, 23), theme::mix(self.paints.second, Color32::BLACK, 0.5), Color32::from_rgb(244, 241, 234)];
        let sheet = sheets[self.index % 4];
        let light = theme::luminance(sheet) > 0.18;
        let type_on = if light { Color32::from_rgb(14, 13, 16) } else { self.paints.text };
        let spot = if light { theme::mix(self.paints.second, Color32::BLACK, 0.4) } else { self.paints.first };
        let t = if self.still { 1. } else { ease(self.since / 0.32) };
        let s = self.stage.expand(10.);
        let seen = match self.index % 4 {
            0 => Rect::from_min_max(s.min, Pos2::new(between(s.left(), s.right(), t), s.bottom())),
            1 => Rect::from_min_max(Pos2::new(s.left(), between(s.bottom(), s.top(), t)), s.max),
            2 => Rect::from_min_max(Pos2::new(between(s.right(), s.left(), t), s.top()), s.max),
            _ => Rect::from_min_max(s.min, Pos2::new(s.right(), between(s.top(), s.bottom(), t))),
        };
        self.painter.sheet(seen, theme::radius::XL as f32, sheet.gamma_multiply(self.alpha));
        let clip = self.painter.with_clip_rect(seen);
        for (i, (rect, _)) in self.block(self.stage.shrink2(Vec2::splat(self.stage.height() * 0.07)), 5).iter().enumerate() {
            let age = self.age(i);
            if age <= 0. { continue; }
            // Printed from below its own line, like a sheet out of a press.
            let up = (1. - ease(age / 0.24)) * rect.height() * 1.3;
            let room = Rect::from_min_max(Pos2::new(s.left(), rect.top() - rect.height() * 0.25), Pos2::new(s.right(), rect.bottom() + rect.height() * 0.32));
            let tint = if i == self.now() && self.sounding() { spot } else { type_on };
            fill(&clip.with_clip_rect(room.intersect(seen)), &self.inks[i], rect.translate(Vec2::new(0., up)), Turn::NONE, tint.gamma_multiply(self.alpha));
        }
    }
}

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
    Ink { id: 0, cell: Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, foot)), laid, widths: widths.to_vec(), letters: s.chars().count(), forces: Vec::new(), glow: 0., light: None, below: ((own.bottom() - foot) / (foot - top).max(1.)).max(0.), text: s.to_owned(), font: font.clone(), rows: Default::default() }
}
/// The part of a line's letter widths that belongs to one of its words.
fn own<'a>(widths: &'a [f32], from: usize, word: &str) -> &'a [f32] { widths.get(from..(from + word.chars().count()).min(widths.len())).unwrap_or(&[]) }

impl SkewPlay {
    /// How this song looks where that is left to it.
    fn look(&mut self, lines: &[lyrics::Line]) -> Look {
        // Better lyrics can arrive while it plays, but it doesn't change its clothes for them.
        if self.song_look.as_ref().is_none_or(|l| l.0 != self.lyrics_key) { self.song_look = Some((self.lyrics_key.clone(), crate::vibe::of(&self.lyrics_key, lines))); }
        self.song_look.as_ref().map(|l| l.1.clone()).unwrap_or_else(|| crate::vibe::of("", lines))
    }
    /// Draws the lyrics into `area` in one of the moving styles. Without timed lyrics there is
    /// nothing to move with, so those are left to the floating view.
    pub(crate) fn moving_lyrics(&mut self, ui: &mut egui::Ui, area: Rect, style: Style) {
        let ready = self.snapshot.current.is_some() && !self.lyrics_loading && self.lyrics_error.is_empty()
            && self.lyrics.as_ref().is_some_and(|l| l.synced && !l.instrumental && !l.lines.is_empty());
        if !ready { return self.floating_lyrics(ui, area); }
        let ctx = ui.ctx().clone();
        let lines = self.lyrics.as_ref().map(|l| l.lines.clone()).unwrap_or_default();
        let song = self.lyrics_time();
        let active = lyrics::active_index(&lines, song);
        let animate = self.live;
        // With the screen to itself, light and shadows needn't end where the words do.
        let screen = ctx.content_rect();
        let mut painter = ui.painter_at(area);
        if area.width() > screen.width() * 0.9 { painter.set_clip_rect(screen); }
        let edge = (area.width() * 0.025).clamp(12., 40.);
        let stage = area.shrink2(Vec2::new(edge, (area.height() * 0.035).clamp(14., 36.)));
        let look = self.look(&lines);
        let face = match self.lyrics_face { Face::Match if style == Style::Plain => Face::Clean, Face::Match => look.face, face => face };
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
        let paints = if style == Style::Plain { theme::plain_paints() } else { self.lyric_paints() };
        self.feel(&lines, active, song, ui.input(|i| i.stable_dt).clamp(0., 0.05));
        let (page, past) = (Page::default(), Page::default());
        let shine = self.glow_lyrics;
        // Paused, or with Animations off, everything stands sharp.
        let shutter = if animate && self.snapshot.playing { solid::SHUTTER * self.snapshot.speed() } else { 0. };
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
            if animate && shine {
                for (n, (ink, mut light)) in inks.iter_mut().zip(set(Some(LIGHT))).enumerate() {
                    light.glow = glow(since, pace.begin(words[n].0), words.get(n + 1).map_or(pace.length, |w| pace.begin(w.0)));
                    ink.light = Some(Box::new(light));
                }
            }
            Line {
                painter: Brush::new(&painter, &page), stage, face, paints, index: i, begins: words.iter().map(|w| pace.begin(w.0)).collect(),
                rtl: Laid::new(&painter, &line.text, &egui::FontId::new(MIST, face.family()), f32::INFINITY).rtl(),
                mist: if style_on(i) == Style::Haze { set(Some(MIST)) } else { Vec::new() },
                inks, length: pace.length, from: words.iter().map(|w| w.0).collect(), pace,
                since, song: song as f32, still: !animate, alpha: 1., out: Turn::NONE,
            }
        };
        let deep = self.deep_lyrics;
        let finish = || solid::paint(&painter, stage, paints, deep, shine, page.take(), &past.take());
        if style == Style::Drum {
            self.drum(&Brush::new(&painter, &page), face, stage, &lines, active, song, paints);
            if shutter > 0. { self.drum(&Brush::new(&painter, &past), face, stage, &lines, active, song - shutter as f64, paints); }
            finish();
        } else if let Some(i) = active.filter(|&i| !empty(i)) {
            let line = make(i, stage);
            let since = song - lines[i].time;
            // The line before leaves as this one arrives.
            if animate && since < LEAVE && i > 0 && !empty(i - 1) {
                let last = make(i - 1, stage);
                let stays = style_on(i) == Style::Cards && style_on(i - 1) == Style::Cards;
                let start = (lines[i].time - lines[i - 1].time) as f32;
                show(last, style_on(i - 1), &past, shutter, &|last| if !stays {
                    let gone = smooth((last.since - start) / LEAVE as f32);
                    // Out of the way of the first word before it is gone.
                    last.alpha = 1. - smooth((last.since - start) / LEAVE as f32 * 1.9);
                    let way = [Vec2::new(0., -1.), Vec2::new(-1., 0.), Vec2::new(0., 1.), Vec2::new(1., 0.)][i % 4];
                    last.out = Turn { pivot: stage.center(), grow: 1. + gone * 0.18, angle: 0., shift: way * gone * stage.height() * 0.26 };
                });
                finish();
            }
            // Long after its last word a line fades, so an old one doesn't stand through a solo.
            show(line, style_on(i), &past, shutter, &|line| if animate { line.alpha = 1. - 0.75 * smooth((line.since - line.length - 3.5) / 1.5); });
            finish();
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
            let tall = (stage.width() * 0.94 / run).min(stage.height() * 0.17) * near;
            let y = stage.center().y + angle.sin() * radius * 0.94;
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
        assert!((0..60).all(|line| { let s = Style::Mix.on(line, &crate::vibe::of("a", &[])); s != Style::Mix && s.moves() }));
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
    fn springs_settle_and_turns_keep_their_middle() {
        assert_eq!((spring(-1.), spring(0.)), (0., 0.));
        assert!((spring(0.8) - 1.).abs() < 0.01 && (0..100).all(|i| spring(i as f32 * 0.01) < 1.15));
        let turn = Turn { pivot: Pos2::new(50., 20.), grow: 3., angle: 1., shift: Vec2::ZERO };
        assert_eq!(turn.apply(turn.pivot), turn.pivot);
        assert!((turn.apply(Pos2::new(51., 20.)) - turn.pivot).length() - 3. < 1e-3);
        assert!((0..500).all(|i| chance(i).abs() <= 1.));
    }
}
