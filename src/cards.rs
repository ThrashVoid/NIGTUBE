//! Lyric cards: a few lines of a song as a picture or a short film to share. The same drawing
//! code shows a card in the window and makes what is saved (see `studio`), so it only depends
//! on the card and the time. Words are drawn by egui, and what they stand on by one shader
//! (`cards/back.frag`).
use crate::hold::Hold;
use crate::living::Picture;
use crate::palette::Palette;
use crate::{lyrics::Line, script::{self, Laid}, singing::Singing, theme};
use eframe::{egui::{self, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, TextureHandle, Vec2}, glow::{self, HasContext}};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Design { Poster, Print, Glow, Page, Record, Film }
impl Design {
    pub const ALL: [Self; 6] = [Self::Poster, Self::Print, Self::Glow, Self::Page, Self::Record, Self::Film];
    pub fn key(self) -> &'static str { match self { Self::Poster => "poster", Self::Print => "print", Self::Glow => "glow", Self::Page => "page", Self::Record => "record", Self::Film => "film" } }
    pub fn name(self) -> &'static str { match self { Self::Poster => "Poster", Self::Print => "Print", Self::Glow => "Glow", Self::Page => "Page", Self::Record => "Record", Self::Film => "Film still" } }
    pub fn from_key(key: &str) -> Option<Self> { Self::ALL.into_iter().find(|d| d.key() == key) }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form { Story, Post, Square, Wide }
impl Form {
    pub const ALL: [Self; 4] = [Self::Story, Self::Post, Self::Square, Self::Wide];
    pub fn key(self) -> &'static str { match self { Self::Story => "story", Self::Post => "post", Self::Square => "square", Self::Wide => "wide" } }
    pub fn name(self) -> &'static str { match self { Self::Story => "Story", Self::Post => "Post", Self::Square => "Square", Self::Wide => "Wide" } }
    pub fn from_key(key: &str) -> Option<Self> { Self::ALL.into_iter().find(|f| f.key() == key) }
    /// In pixels, as the places they are shared in show them.
    pub fn size(self) -> [u32; 2] { match self { Self::Story => [1080, 1920], Self::Post => [1080, 1350], Self::Square => [1080, 1080], Self::Wide => [1920, 1080] } }
    /// Apps put their own buttons over the head and the foot of a story.
    fn margins(self) -> (f32, f32) { if self == Self::Story { (0.125, 0.15) } else { (0., 0.) } }
}

/// A card's three colours. What is printed in `ink` can be read on `back`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Inks { pub back: Color32, pub ink: Color32, pub pop: Color32 }
/// How many ways to colour a card there are.
pub const TINTS: usize = 4;
fn contrast(a: Color32, b: Color32) -> f32 { let (a, b) = (theme::luminance(a) + 0.05, theme::luminance(b) + 0.05); if a > b { a / b } else { b / a } }
/// `c` made lighter or darker, as the ink is, until it stands out from `on`.
fn apart(c: Color32, on: Color32, ink: Color32, least: f32) -> Color32 {
    let to = if theme::luminance(ink) < theme::luminance(on) { Color32::from_rgb(14, 12, 18) } else { Color32::from_rgb(255, 252, 244) };
    (0..=10).map(|n| theme::mix(c, to, n as f32 * 0.1)).find(|c| contrast(*c, on) >= least).unwrap_or(to)
}
/// Hue, saturation and value as colour pickers show them, each from 0 to 1.
#[derive(Clone, Copy)]
struct Hsv { h: f32, s: f32, v: f32 }
impl Hsv {
    fn of([r, g, b]: [f32; 3]) -> Self {
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let d = most - least;
        let h = if d < 1e-5 { 0. } else if most == r { ((g - b) / d).rem_euclid(6.) } else if most == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
        Self { h: h / 6., s: if most > 0. { d / most } else { 0. }, v: most }
    }
    fn colour(self) -> Color32 {
        let part = |n: f32| { let k = (n + self.h * 6.).rem_euclid(6.); ((self.v - self.v * self.s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u8 };
        Color32::from_rgb(part(5.), part(3.), part(1.))
    }
}
impl Inks {
    pub fn of(p: &Palette, tint: usize, design: Design) -> Self {
        let hsv = |c: [f32; 3]| Hsv::of(c.map(|v| v.clamp(0., 1.)));
        let set = |c: Hsv, s: f32, v: f32| Hsv { h: c.h, s: if c.s < 0.12 { c.s * 0.6 } else { s }, v }.colour();
        let (a, b) = (hsv(p.primary), hsv(p.secondary));
        // A second colour that is almost the first is turned away from it.
        let near = |x: Hsv, y: Hsv| { let d = (x.h - y.h).abs(); d.min(1. - d) < 0.07 };
        let c = p.third.map(hsv).unwrap_or(b);
        let b = if !near(a, b) { b } else if !near(a, c) { c } else { Hsv { h: (b.h + 0.42).fract(), ..b } };
        let (cream, night) = (Color32::from_rgb(250, 244, 230), Color32::from_rgb(20, 17, 24));
        // These two are printed on paper: dark ink, paper, bright ink.
        if matches!(design, Design::Print | Design::Page) {
            let (dark, bright) = match tint { 0 => (b, a), 1 => (a, b), 2 => (a, a), _ => (Hsv { s: 0., ..a }, a) };
            let sheet = match tint { 0 => cream, 1 => Color32::from_rgb(244, 240, 236), 2 => set(a, 0.10, 0.98), _ => Color32::from_rgb(247, 246, 242) };
            return Self { back: set(dark, 0.78, 0.34), ink: sheet, pop: if bright.s < 0.12 { Color32::from_rgb(255, 196, 40) } else { set(bright, 0.74, 0.98) } };
        }
        // White words on moving colours: the cover's own, the night, or one colour alone.
        if design == Design::Glow { let back = match tint { 0 => set(a, 0.8, 0.5), 1 => set(a, 0.75, 0.10), 2 => set(a, 0.82, 0.50), _ => set(b, 0.82, 0.42) }; return Self { back, ink: Color32::WHITE, pop: set(if tint == 3 { a } else { b }, 0.55, 1.) }; }
        match tint {
            0 => { let back = set(a, 0.80, 0.90); let ink = if contrast(night, back) > contrast(cream, back) * 0.85 { night } else { cream }; Self { back, ink, pop: if ink == night { cream } else { apart(set(b, 0.55, 1.), back, cream, 2.2) } } }
            1 => { let back = set(a, 0.70, 0.13); Self { back, ink: cream, pop: apart(set(a, 0.72, 1.), back, cream, 4.5) } }
            2 => { let back = cream; Self { back, ink: night, pop: apart(set(a, 0.85, 0.88), back, night, 3.) } }
            _ => { let back = set(b, 0.74, if b.s < 0.12 { 0.25 } else { 0.62 }); let ink = if contrast(cream, back) > 3.4 { cream } else { night }; Self { back, ink, pop: apart(set(a, 0.60, 1.), back, ink, 2.2) } }
        }
    }
}

/// A part of the words that moves on its own, and when it is sung, in seconds of the film.
#[derive(Clone, Debug)]
pub struct Word { pub text: String, pub line: usize, /** It follows the one before without a space. */ glued: bool, pub from: f32, pub to: f32 }
/// Seconds before the first word, and after the last.
const LEAD: f32 = 0.7;
const REST: f32 = 2.2;
/// A film is never longer than this.
pub const LONGEST: f32 = 24.;

/// The words of a few lines that follow each other, and how long their film is. `next` is when
/// the line after them begins, and `pace` how fast the song plays.
pub fn time(lines: &[Line], next: Option<f64>, synced: bool) -> (Vec<Word>, f32) {
    let mut out: Vec<Word> = Vec::new();
    let begin = lines.first().map_or(0., |l| l.time);
    let mut floor = LEAD;
    for (n, line) in lines.iter().enumerate() {
        let words = crate::ui::kinetic::words(&line.text);
        let after = lines.get(n + 1).map(|l| l.time).or(next);
        let sung = Singing::of(line, after.filter(|_| synced));
        // Words without times follow each other at an even pace.
        let start = if synced { LEAD + (line.time - begin) as f32 } else { floor };
        let letters: Vec<char> = line.text.chars().collect();
        for (i, (at, text)) in words.iter().enumerate() {
            let from = (start + sung.begin(*at)).max(floor);
            let to = words.get(i + 1).map_or(sung.length, |w| sung.begin(w.0)) + start;
            out.push(Word { text: text.clone(), line: n, glued: *at > 0 && i > 0 && !letters[at - 1].is_whitespace(), from, to: to.max(from + 0.08) });
            floor = from;
        }
        floor = out.last().map_or(floor, |w| w.to);
    }
    let long = out.last().map_or(LEAD, |w| w.to) + REST;
    // Long pauses would make a film nobody waits for: then all of it is sung faster.
    if long > LONGEST { let share = (LONGEST - REST - LEAD) / (long - REST - LEAD); for w in &mut out { w.from = LEAD + (w.from - LEAD) * share; w.to = LEAD + (w.to - LEAD) * share; } }
    (out, long.clamp(4., LONGEST))
}

/// The song a card is from.
pub struct Song { pub id: String, pub title: String, pub artist: String, pub palette: Palette, pub cover: Option<Arc<Picture>>, pub small: Option<egui::ColorImage> }
#[derive(Clone)]
pub struct Card { pub design: Design, pub form: Form, pub tint: usize, /** Says what made it. */ pub signed: bool, pub words: Arc<Vec<Word>>, pub lines: usize, pub length: f32, pub song: Arc<Song> }

/// The time at which a card is a picture: everything has been sung.
pub const PICTURE: f32 = 1000.;

/// A song's small cover as a texture of one egui context, and what draws the grounds.
pub struct Art { small: Option<TextureHandle>, logo: TextureHandle, ground: Arc<Mutex<Option<Ground>>> }
impl Art {
    pub fn new(ctx: &egui::Context, song: &Song, ground: Arc<Mutex<Option<Ground>>>) -> Self {
        Self { small: song.small.as_ref().map(|c| ctx.load_texture("card-cover", c.clone(), egui::TextureOptions::LINEAR)), logo: crate::brand::texture(ctx), ground }
    }
}

// ---- Setting words ----

struct Setting { family: FontFamily, capitals: bool, /** Room between rows, between words, and more between two lines, as parts of a capital's height. */ lead: f32, gap: f32, apart: f32, /** The rows all become as wide as the widest. */ fill: bool, /** Where short rows stand: 0 left, 0.5 in the middle. */ align: f32, /** The tallest a capital gets. */ most: f32 }
struct Placed { word: usize, laid: Laid, /** Where its picture begins. */ at: Pos2, /** Its capitals, from top to foot. */ cell: Rect, size: f32 }
/// The top and the foot of a capital in a face, as parts of its size.
fn capital(p: &Painter, family: &FontFamily) -> (f32, f32) {
    const SIZE: f32 = 100.;
    let laid = Laid::new(p, "H", &FontId::new(SIZE, family.clone()), f32::INFINITY);
    let r = laid.rows(p.ctx()).iter().flat_map(|r| r.quads.iter().map(|q| q.rect)).fold(Rect::NOTHING, Rect::union);
    if r.is_positive() { (r.top() / SIZE, r.bottom() / SIZE) } else { (0.2, 0.9) }
}
/// Sets words as large as they fit into `area`. Where a line ends, a row ends. They begin at the
/// area's top; the second value is how tall they are.
fn set(p: &Painter, words: &[Word], area: Rect, s: &Setting) -> (Vec<Placed>, f32) {
    const TRY: f32 = 64.;
    if words.is_empty() { return (Vec::new(), 0.); }
    let (top, foot) = capital(p, &s.family);
    let tall = foot - top;
    let texts: Vec<String> = words.iter().map(|w| if s.capitals { w.text.to_uppercase() } else { w.text.clone() }).collect();
    let font = FontId::new(TRY, s.family.clone());
    let wide: Vec<f32> = texts.iter().map(|t| Laid::new(p, t, &font, f32::INFINITY).size().x / TRY).collect();
    let rtl = texts.iter().any(|t| Laid::new(p, t, &font, f32::INFINITY).rtl());
    let gap = |i: usize, first: bool| if first || words[i].glued { 0. } else { s.gap * tall };
    let row_width = |from: usize, to: usize| (from..to).map(|i| wide[i] + gap(i, i == from)).sum::<f32>();
    let count = words.last().map_or(1, |w| w.line + 1);
    let lines: Vec<(usize, usize)> = (0..count).filter_map(|n| { let from = words.iter().position(|w| w.line == n)?; Some((from, words.iter().rposition(|w| w.line == n)? + 1)) }).collect();
    let widest = wide.iter().copied().fold(0., f32::max).max(0.01);
    let longest = lines.iter().map(|l| row_width(l.0, l.1)).fold(widest, f32::max);
    // Every width that rows could have is tried; the one that lets the words be largest stays.
    #[allow(clippy::type_complexity)]
    let mut best: Option<(f32, Vec<(usize, usize, f32)>, f32, Vec<usize>, f32)> = None;
    for n in (0..48).rev() {
        let limit = widest * (longest / widest).powf(n as f32 / 47.) * 1.0005;
        let mut rows = Vec::new();
        let mut ends = Vec::new();
        for &(from, to) in &lines {
            let (mut need, mut at, mut run) = (1, from, 0.);
            while at < to { let w = wide[at] + gap(at, run == 0.); if run > 0. && run + w > limit { need += 1; run = wide[at]; } else { run += w; } at += 1; }
            let mut start = from;
            for end in crate::ui::kinetic::split(&wide[from..to], need) { rows.push((start, from + end, row_width(start, from + end))); start = from + end; }
            ends.push(rows.len());
        }
        let most = s.most / tall;
        let wider = rows.iter().map(|r| r.2).fold(0.01, f32::max);
        // A short row may be larger than the others, but not by so much that they look lost.
        let base = (area.width() / wider).min(most);
        let sizes: Vec<f32> = rows.iter().map(|r| if s.fill { (area.width() / r.2).min(base * 2.7).min(most) } else { base }).collect();
        let high = |k: f32| sizes.iter().map(|z| z * k * tall).sum::<f32>() + sizes.windows(2).map(|z| s.lead * tall * k * if s.fill { base } else { z[0] }).sum::<f32>() + (lines.len() - 1) as f32 * s.apart * tall * k * base;
        let k = (area.height() / high(1.)).min(1.);
        let score = if s.fill { rows.iter().zip(&sizes).map(|(r, z)| r.2 * z * z * k * k * tall).sum::<f32>() * if k < 0.999 { 0.5 + 0.5 * k } else { 1. } } else { base * k };
        if best.as_ref().is_none_or(|b| score > b.0 * 1.002) { let rows = rows.iter().zip(&sizes).map(|(r, z)| (r.0, r.1, z * k)).collect(); best = Some((score, rows, high(k), ends, base * k * tall * s.apart)); }
    }
    let Some((_, rows, high, ends, more)) = best else { return (Vec::new(), 0.) };
    let lead = s.lead * tall * if s.fill { rows.iter().map(|r| r.2).fold(f32::INFINITY, f32::min) } else { rows[0].2 };
    let mut y = area.top();
    let mut out = Vec::with_capacity(words.len());
    for (n, (from, to, size)) in rows.into_iter().enumerate() {
        if n > 0 && ends.contains(&n) { y += more; }
        let font = FontId::new(size, s.family.clone());
        let laid: Vec<Laid> = (from..to).map(|i| Laid::new(p, &texts[i], &font, f32::INFINITY)).collect();
        let space = |i: usize| gap(i, i == from) * size;
        let all: f32 = laid.iter().zip(from..).map(|(l, i)| l.size().x + space(i)).sum();
        let mut x = area.left() + (area.width() - all) * if rtl && s.align == 0. { 1. } else { s.align };
        if rtl { x += all; }
        for (laid, i) in laid.into_iter().zip(from..) {
            let w = laid.size().x;
            if rtl { x -= space(i) + w; } else { x += space(i); }
            let (t, f) = laid.stands(size).unwrap_or((top * size, foot * size));
            // Other writing stands on the same line as capitals would.
            let high = tall * size;
            out.push(Placed { word: i, at: Pos2::new(x, y + high - f), cell: Rect::from_min_max(Pos2::new(x, y + (high - f + t).min(0.)), Pos2::new(x + w, y + high)), size, laid });
            if !rtl { x += w; }
        }
        y += tall * size + lead;
    }
    (out, high.min(area.height()))
}
fn smooth(t: f32) -> f32 { let t = t.clamp(0., 1.); t * t * (3. - 2. * t) }
fn ease(t: f32) -> f32 { 1. - (1. - t.clamp(0., 1.)).powi(4) }
/// Paints a word whose letters go from one colour to another as it is sung.
fn sweep(p: &Painter, w: &Placed, by: Vec2, word: &Word, t: f32, before: Color32, after: Color32) {
    let letters = word.text.chars().count().max(1) as f32;
    let reached = (t - word.from) / (word.to - word.from).clamp(0.12, 1.6) * (letters + 1.2);
    let whole = w.laid.joined();
    script::paint(p, &w.laid, w.at + by, &[], 0., |letter| before.lerp_to_gamma(after, smooth(if whole { reached / (letters + 1.2) } else { (reached - letter) / 1.2 })));
}
fn still(p: &Painter, w: &Placed, by: Vec2, colour: Color32) { script::paint(p, &w.laid, w.at + by, &[], 0., |_| colour); }
/// The word that matters most: one with feeling, or the longest.
fn key_word(words: &[Word]) -> usize {
    let score = |w: &Word| { let n = w.text.chars().filter(|c| c.is_alphabetic()).count() as f32; n + if crate::vibe::bare(&w.text).iter().any(|b| crate::vibe::feels(b)) { 7. } else { 0. } };
    (0..words.len()).max_by(|a, b| score(&words[*a]).total_cmp(&score(&words[*b]))).unwrap_or(0)
}

// ---- The designs ----

/// Draws a card into `r`, `t` seconds into its film. `round` is how round its corners are.
pub fn paint(p: &Painter, r: Rect, card: &Card, art: &Art, t: f32, round: f32) {
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    // A 360th of the shorter side.
    let u = r.width().min(r.height()) / 360.;
    let inks = Inks::of(&card.song.palette, card.tint, card.design);
    // A picture is taken at a moment that looks good.
    let moved = if t >= PICTURE { 2.6 } else { t };
    let (head, foot) = card.form.margins();
    let inner = Rect::from_min_max(Pos2::new(r.left(), r.top() + r.height() * head), Pos2::new(r.right(), r.bottom() - r.height() * foot));
    let wide = card.form == Form::Wide;
    let at = |q: Rect| { let k = 1. / (360. * u); [(q.center().x - r.left()) * k, (q.center().y - r.top()) * k, q.width() * 0.5 * k, q.height() * 0.5 * k] };
    let ground = |place: [f32; 4], count: f32| back(p, r, card, art, &inks, moved, round, place, count);
    match card.design {
        Design::Poster => {
            ground([0.; 4], 1.);
            let inner = inner.shrink(26. * u);
            let area = Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.bottom() - 58. * u));
            let (words, high) = set(p, &card.words, area, &Setting { family: FontFamily::Name("poster".into()), capitals: true, lead: 0.14, gap: 0.26, apart: 0., fill: true, align: 0., most: 150. * u });
            let key = key_word(&card.words);
            let used = words.iter().map(|w| w.cell.right() - area.left()).fold(0., f32::max).clamp(area.width() * 0.6, area.width());
            let side = (area.width() - used) * 0.5;
            let down = Vec2::new(side, (area.height() - high).max(0.) * if matches!(card.form, Form::Story | Form::Wide) { 0.5 } else { 0. });
            for w in &words {
                let word = &card.words[w.word];
                let on = ease((t - word.from + 0.06) / 0.42);
                if on <= 0. { continue; }
                // Each word comes up from behind the edge of its row.
                let cell = w.cell.translate(down);
                let hang = w.size * 0.24;
                let window = p.with_clip_rect(Rect::from_min_max(Pos2::new(cell.left() - w.size * 0.1, cell.top() - w.size * 0.25), Pos2::new(cell.right() + w.size * 0.1, cell.bottom() + if on < 1. { u } else { hang })).intersect(p.clip_rect()));
                still(&window, w, down + Vec2::new(0., (1. - on) * (cell.height() + w.size * 0.1)), if w.word == key { inks.pop } else { inks.ink });
            }
            signature(p, Rect::from_min_max(Pos2::new(inner.left() + side, inner.bottom() - 36. * u), Pos2::new(inner.right() - side, inner.bottom())), card, art, inks.ink, u, 0.);
        }
        Design::Print => {
            let rim = 20. * u;
            // A picture may go under an app's buttons; words may not.
            let sheet = Rect::from_min_max(Pos2::new(r.left() + rim, r.top() + rim), Pos2::new(r.right() - rim, if card.form == Form::Story { inner.bottom() } else { r.bottom() - rim }));
            let (photo, area) = if wide {
                let photo = Rect::from_min_size(sheet.min, Vec2::splat(sheet.height()));
                (photo, Rect::from_min_max(Pos2::new(photo.right() + 22. * u, sheet.top() + 4. * u), Pos2::new(sheet.right(), sheet.bottom() - 54. * u)))
            } else {
                let share = match card.form { Form::Square => 0.47, Form::Post => 0.56, _ => 0.60 };
                let photo = Rect::from_min_max(sheet.min, Pos2::new(sheet.right(), sheet.top() + sheet.height() * share));
                (photo, Rect::from_min_max(Pos2::new(sheet.left(), photo.bottom() + 16. * u), Pos2::new(sheet.right(), sheet.bottom() - 48. * u)))
            };
            ground(at(photo), 1.);
            let (words, high) = set(p, &card.words, area, &Setting { family: FontFamily::Name("heavy".into()), capitals: false, lead: 0.42, gap: 0.34, apart: 0.55, fill: false, align: 0., most: 52. * u });
            let down = Vec2::new(0., if wide { (area.height() - high) * 0.5 } else { 0. });
            let shake = (moved * 6.).floor() as usize;
            for w in &words {
                let word = &card.words[w.word];
                // The bright plate has all the words from the start, a little beside the dark one,
                // which prints each as it is sung.
                let off = Vec2::new(1.9 + 0.35 * chance(shake * 2), 1.5 + 0.35 * chance(shake * 2 + 1)) * u;
                still(p, w, down + off, inks.pop);
                let on = smooth((t - word.from + 0.03) / 0.10);
                if on > 0. { still(p, w, down, inks.back.gamma_multiply(on)); }
            }
            signature(p, Rect::from_min_max(Pos2::new(area.left(), sheet.bottom() - 32. * u), sheet.max), card, art, inks.back, u, 0.);
        }
        Design::Glow => {
            ground([0.; 4], [0.14, 0.80, 0.72, 0.72][card.tint % TINTS]);
            let inner = inner.shrink2(Vec2::new(30., 30.) * u);
            let side = if card.form == Form::Square { 52. } else { 64. } * u;
            let area = Rect::from_min_max(Pos2::new(inner.left(), inner.top()), Pos2::new(inner.right(), inner.bottom() - side - 24. * u)).shrink2(Vec2::new(if wide { 50. * u } else { 0. }, 0.));
            let (words, high) = set(p, &card.words, area, &Setting { family: theme::lyric(), capitals: false, lead: 0.72, gap: 0.38, apart: 0.55, fill: false, align: 0., most: 34. * u });
            let down = Vec2::new(0., (area.height() - high) * if card.form == Form::Story { 0.5 } else { 0.42 });
            for w in &words {
                let word = &card.words[w.word];
                let lit = smooth((t - word.from) / (word.to - word.from).clamp(0.25, 0.9));
                if lit > 0. {
                    // Its light fades a little once it has been sung.
                    let strength = 0.56 - 0.34 * smooth((t - word.to) / 1.4) * if t >= PICTURE { 0.5 } else { 1. };
                    let text = word.text.as_str();
                    let rows = Laid::light(p, text, &FontId::new(w.size, theme::lyric()), f32::INFINITY);
                    script::paint_rows(p, &rows, w.at + down, &[], 0., script::Swell { forces: &[], most: 0. }, |_| theme::mix(Color32::WHITE, inks.pop, 0.35).gamma_multiply(lit * strength));
                }
                // Words rise a hair as they are sung, and stay up.
                sweep(p, w, down - Vec2::new(0., 1.6 * u * ease(lit)), word, t, Color32::from_white_alpha(92), Color32::WHITE);
            }
            signature(p, Rect::from_min_max(Pos2::new(area.left(), inner.bottom() - side), Pos2::new(area.right(), inner.bottom())), card, art, Color32::WHITE, u, 1.);
        }
        Design::Page => {
            let inner = inner.shrink2(Vec2::new(32., 30.) * u);
            let (photo, area) = if wide {
                let side = inner.height() * 0.66;
                (Rect::from_center_size(Pos2::new(inner.left() + side * 0.5 + 22. * u, inner.center().y - 4. * u), Vec2::splat(side)), Rect::from_min_max(Pos2::new(inner.left() + side + 74. * u, inner.top()), Pos2::new(inner.right(), inner.bottom() - 46. * u)))
            } else {
                let side = match card.form { Form::Square => 104., Form::Post => 146., _ => 196. } * u;
                let photo = Rect::from_min_size(inner.min + Vec2::new(12., if card.form == Form::Story { -22. } else { 16. }) * u, Vec2::splat(side));
                (photo, Rect::from_min_max(Pos2::new(inner.left(), photo.bottom() + if card.form == Form::Square { 30. } else { 46. } * u), Pos2::new(inner.right(), inner.bottom() - 58. * u)))
            };
            ground(at(photo), 1.);
            let (words, high) = set(p, &card.words, area, &Setting { family: FontFamily::Name("serif".into()), capitals: false, lead: 0.95, gap: 0.36, apart: 0.55, fill: false, align: 0., most: 30. * u });
            let down = Vec2::new(0., if wide { (area.height() - high) * 0.5 } else { 0. });
            // Ink that words can be read through.
            marker(p, card, &words, down, t, apart_up(inks.pop));
            for w in &words { still(p, w, down, Color32::from_rgb(34, 29, 30)); }
            signature(p, Rect::from_min_max(Pos2::new(area.left(), inner.bottom() - 32. * u), inner.max), card, art, Color32::from_rgb(70, 60, 58), u, 2.);
        }
        Design::Record => {
            let inner = inner.shrink2(Vec2::new(30., 30.) * u);
            let (photo, area) = if wide {
                let side = inner.height() * 0.74;
                (Rect::from_min_size(Pos2::new(inner.left(), inner.center().y - side * 0.5), Vec2::splat(side)), Rect::from_min_max(Pos2::new(inner.left() + side * 1.42 + 30. * u, inner.top() + 20. * u), Pos2::new(inner.right(), inner.bottom() - 46. * u)))
            } else {
                let side = match card.form { Form::Square => 138., Form::Post => 196., _ => 218. } * u;
                let photo = Rect::from_min_size(inner.min + Vec2::new(0., if card.form == Form::Story { -34. * u } else { 0. }), Vec2::splat(side));
                (photo, Rect::from_min_max(Pos2::new(inner.left(), photo.bottom() + if card.form == Form::Square { 24. } else { 36. } * u), Pos2::new(inner.right(), inner.bottom() - 56. * u)))
            };
            // The record comes out of its sleeve as the film begins.
            ground(at(photo), 0.10 + 0.68 * if t >= PICTURE { 1. } else { ease(t / 1.5) });
            let (words, high) = set(p, &card.words, area, &Setting { family: theme::lyric(), capitals: false, lead: 0.66, gap: 0.38, apart: 0.55, fill: false, align: 0., most: 30. * u });
            let down = Vec2::new(0., if wide { (area.height() - high) * 0.5 } else { 0. });
            for w in &words { sweep(p, w, down, &card.words[w.word], t, theme::mix(inks.back, inks.ink, 0.34), inks.ink); }
            let y = if wide { (area.top() + high + down.y + 24. * u).min(inner.bottom() - 32. * u) } else { inner.bottom() - 32. * u };
            signature(p, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 32. * u)), card, art, inks.ink, u, 2.);
        }
        Design::Film => {
            let count = card.lines.max(1);
            ground([0.; 4], count as f32);
            let high = r.height() / count as f32;
            let small = Setting { family: theme::lyric(), capitals: false, lead: 0.62, gap: 0.38, apart: 0.55, fill: false, align: 0.5, most: if count == 1 { 21. } else { 15. } * u };
            for n in 0..count {
                let frame = Rect::from_min_size(Pos2::new(r.left(), r.top() + n as f32 * high), Vec2::new(r.width(), high));
                let words: Vec<Word> = card.words.iter().filter(|w| w.line == n).map(|w| Word { line: 0, ..w.clone() }).collect();
                let Some(first) = words.first() else { continue };
                // Under the last words of a story an app has its own buttons.
                let foot = if n + 1 == count { r.height() * foot } else { 0. } + 20. * u;
                let area = Rect::from_min_max(Pos2::new(frame.left() + 26. * u, frame.top() + high * 0.4), Pos2::new(frame.right() - 26. * u, frame.bottom() - foot));
                let (set, tall) = set(p, &words, area, &small);
                let on = smooth((t - first.from + 0.10) / 0.16);
                let down = Vec2::new(0., area.height() - tall - 3. * u);
                for w in &set {
                    for (x, y) in [(0., 1.1), (0.8, 0.8), (-0.8, 0.8), (0., -0.7), (1., 0.), (-1., 0.)] { still(p, w, down + Vec2::new(x, y) * u * 0.9, Color32::from_black_alpha((120. * on) as u8)); }
                    still(p, w, down, Color32::from_rgb(252, 234, 168).gamma_multiply(on));
                }
            }
            let top = inner.top() + 22. * u;
            signature(p, Rect::from_min_size(Pos2::new(r.left() + 22. * u, top), Vec2::new(r.width() - 44. * u, 32. * u)), card, art, Color32::from_rgb(252, 248, 238), u, 2.);
        }
    }
}
/// A marker's colour: light enough for dark words.
fn apart_up(c: Color32) -> Color32 { (0..8).map(|n| theme::mix(c, Color32::WHITE, n as f32 * 0.1)).find(|c| theme::luminance(*c) > 0.36).unwrap_or(c) }
/// A number from -1 to 1 that is always the same for the same seed.
fn chance(seed: usize) -> f32 { let n = (seed as u32).wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995; let n = (n ^ (n >> 15)).wrapping_mul(0x85EB_CA6B); (n ^ (n >> 13)) as f32 / u32::MAX as f32 * 2. - 1. }

/// Strokes of a marker behind the words, drawn as they are sung: one for every row, with an
/// uneven edge, and darker where the pen was set down and lifted.
fn marker(p: &Painter, card: &Card, words: &[Placed], down: Vec2, t: f32, colour: Color32) {
    let mut rows: Vec<&[Placed]> = Vec::new();
    let mut from = 0;
    for i in 1..=words.len() { if i == words.len() || (words[i].cell.bottom() - words[from].cell.bottom()).abs() > 1. { rows.push(&words[from..i]); from = i; } }
    for (n, row) in rows.iter().enumerate() {
        let rtl = row.len() > 1 && row[1].cell.left() < row[0].cell.left();
        let size = row[0].size;
        let all = row.iter().fold(Rect::NOTHING, |r, w| r.union(w.cell)).translate(down);
        // How far the pen is: with the word that is being sung.
        let mut reach = 0f32;
        for w in *row {
            let word = &card.words[w.word];
            let part = smooth((t - word.from) / (word.to - word.from).clamp(0.10, 1.4));
            if part <= 0. { break; }
            let (a, b) = if rtl { (all.right() - w.cell.right() - down.x, all.right() - w.cell.left() - down.x) } else { (w.cell.left() + down.x - all.left(), w.cell.right() + down.x - all.left()) };
            reach = reach.max(a + (b - a) * part);
        }
        if reach <= 0. { continue; }
        let over = size * 0.14;
        let long = (all.width() + 2. * over) * (reach / all.width()).min(1.);
        let (top, bottom) = (all.top() - size * 0.10, all.bottom() + size * 0.15);
        let tilt = size * 0.05 * chance(n * 7 + 3);
        let ink = Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 178);
        let deep = Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 222);
        let mut mesh = egui::Mesh::default();
        let steps = ((long / (size * 0.16)) as usize).clamp(2, 160);
        for i in 0..=steps {
            let along = i as f32 / steps as f32 * long;
            let x = if rtl { all.right() + over - along } else { all.left() - over + along };
            let lift = tilt * (along / all.width() - 0.5);
            let rough = |k: usize| size * 0.016 * chance(n * 971 + k + (along / (size * 0.16)).round() as usize * 2);
            // The pen's tip is cut at a slant.
            let slant = size * 0.07 * if rtl { -1. } else { 1. };
            let c = if along < size * 0.13 || (long - along < size * 0.10 && reach >= all.width() * 0.995) { deep } else { ink };
            mesh.colored_vertex(Pos2::new(x + slant, top + lift + rough(0)), c);
            mesh.colored_vertex(Pos2::new(x - slant, bottom + lift + rough(1)), c);
            if i > 0 { let k = i as u32 * 2; mesh.add_triangle(k - 2, k - 1, k); mesh.add_triangle(k - 1, k, k + 1); }
        }
        p.add(egui::Shape::mesh(mesh));
    }
}

/// The song's name and who sings it, with its cover where `kind` is 0 (small) or 1 (larger), and
/// what made the card at the other end.
fn signature(p: &Painter, r: Rect, card: &Card, art: &Art, ink: Color32, u: f32, kind: f32) {
    let large = kind == 1.;
    let side = if large { r.height() } else { 32. * u };
    let mut left = r.left();
    if let Some(small) = art.small.as_ref().filter(|_| kind < 2.) {
        let place = Rect::from_min_size(Pos2::new(left, r.center().y - side * 0.5), Vec2::splat(side));
        if large { theme::art_shadow(p, place, 9. * u, 14. * u); }
        egui::Image::from_texture(small).corner_radius(if large { 8. * u } else { 4. * u }).paint_at(&overlay(p, place), place);
        left = place.right() + if large { 13. } else { 10. } * u;
    }
    let mut right = r.right();
    if card.signed {
        let font = FontId::new(9.5 * u, theme::strong());
        let soft = ink.gamma_multiply(0.72);
        let words = p.layout_no_wrap("SkewPlay".into(), font, soft);
        let at = Pos2::new(right - words.size().x, r.center().y - words.size().y * 0.5);
        let logo = Rect::from_center_size(Pos2::new(at.x - 9.5 * u, r.center().y), Vec2::splat(13. * u));
        p.image(art.logo.id(), logo, Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)), Color32::WHITE.gamma_multiply(0.95));
        p.galley(at, words, soft);
        right = logo.left() - 12. * u;
    }
    let (big, little) = if large { (16. * u, 12.5 * u) } else { (12.5 * u, 10.5 * u) };
    let room = (right - left).max(20. * u);
    theme::paint_line(p, Pos2::new(left, r.center().y - 0.5 * u), Align2::LEFT_BOTTOM, &card.song.title, FontId::new(big, theme::strong()), ink, room);
    theme::paint_line(p, Pos2::new(left, r.center().y + 0.5 * u), Align2::LEFT_TOP, &card.song.artist, FontId::new(little, FontFamily::Proportional), ink.gamma_multiply(0.78), room);
}
/// `Image` only paints on a `Ui`.
fn overlay(p: &Painter, r: Rect) -> egui::Ui {
    let mut ui = egui::Ui::new(p.ctx().clone(), egui::Id::new("card-image"), egui::UiBuilder::new().layer_id(p.layer_id()).max_rect(r));
    ui.set_clip_rect(p.clip_rect());
    ui.set_opacity(p.opacity());
    ui
}

// ---- The ground ----

/// Draws the grounds with the window's OpenGL.
pub struct Ground { program: glow::Program, vao: glow::VertexArray, cover: Option<(String, glow::Texture)>, failed: bool }
impl Ground {
    fn new(gl: &glow::Context) -> Result<Self, String> { Ok(Self { program: unsafe { crate::visual::program(gl, include_str!("cards/back.frag")) }?, vao: unsafe { gl.create_vertex_array()? }, cover: None, failed: false }) }
    pub fn destroy(self, gl: &glow::Context) { unsafe { if let Some((_, t)) = self.cover { gl.delete_texture(t); } gl.delete_program(self.program); gl.delete_vertex_array(self.vao); } }
}
struct Look { kind: f32, time: f32, inks: Inks, place: [f32; 4], count: f32, round: f32, cover: Option<Arc<Picture>> }
#[allow(clippy::too_many_arguments)]
fn back(p: &Painter, r: Rect, card: &Card, art: &Art, inks: &Inks, time: f32, round: f32, place: [f32; 4], count: f32) {
    let kind = Design::ALL.iter().position(|d| *d == card.design).unwrap_or(0) as f32;
    let look = Look { kind, time, inks: *inks, place, count, round, cover: card.song.cover.clone() };
    let ground = art.ground.clone();
    p.add(egui::PaintCallback { rect: r, callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
        let gl = painter.gl();
        let v = info.viewport_in_pixels();
        let mut ground = ground.hold();
        if ground.is_none() { match Ground::new(gl) { Ok(g) => *ground = Some(g), Err(why) => { eprintln!("Lyric cards unavailable: {why}"); return; } } }
        let Some(g) = ground.as_mut().filter(|g| !g.failed) else { return };
        // The songs' covers have the same key in every card, so one stays at a time.
        if g.cover.as_ref().map(|c| &c.0) != look.cover.as_ref().map(|c| &c.id) {
            if let Some((_, old)) = g.cover.take() { unsafe { gl.delete_texture(old); } }
            unsafe { gl.active_texture(glow::TEXTURE0); }
            g.cover = look.cover.as_ref().and_then(|c| Some((c.id.clone(), crate::living::upload(gl, c)?)));
        }
        unsafe {
            gl.viewport(v.left_px, v.from_bottom_px, v.width_px, v.height_px);
            gl.use_program(Some(g.program));
            gl.bind_vertex_array(Some(g.vao));
            let at = |name: &str| gl.get_uniform_location(g.program, name);
            gl.uniform_2_f32(at("u_size").as_ref(), v.width_px as f32, v.height_px as f32);
            for (name, value) in [("u_kind", look.kind), ("u_time", look.time), ("u_count", look.count), ("u_round", look.round * info.pixels_per_point), ("u_has", if g.cover.is_some() { 1. } else { 0. })] { gl.uniform_1_f32(at(name).as_ref(), value); }
            for (name, c) in [("u_back", look.inks.back), ("u_ink", look.inks.ink), ("u_pop", look.inks.pop)] { gl.uniform_3_f32(at(name).as_ref(), c.r() as f32 / 255., c.g() as f32 / 255., c.b() as f32 / 255.); }
            let [x, y, w, h] = look.place;
            gl.uniform_4_f32(at("u_place").as_ref(), x, y, w, h);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, g.cover.as_ref().map(|c| c.1));
            gl.uniform_1_i32(at("u_cover").as_ref(), 0);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    })) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::Word as Timed;
    fn line(time: f64, text: &str) -> Line { Line { time, text: text.into(), ..Default::default() } }
    #[test]
    fn words_come_in_order_and_films_are_short() {
        let (words, long) = time(&[line(10., "we were only young"), line(13., "and the night was gold")], Some(16.), true);
        assert_eq!(words.len(), 9);
        assert!(words.windows(2).all(|w| w[0].from <= w[1].from) && words.iter().all(|w| w.to > w.from));
        assert!((words[0].from - LEAD).abs() < 0.01 && (words[4].from - LEAD - 3.).abs() < 0.01, "{words:?}");
        assert!((4. ..12.).contains(&long), "{long}");
        // A minute between two lines doesn't make a film of a minute.
        let (words, long) = time(&[line(10., "wait"), line(70., "for me")], None, true);
        assert!(long <= LONGEST && words.iter().all(|w| w.to <= long), "{long} {words:?}");
        // Words without times follow each other.
        let (words, _) = time(&[line(0., "one two"), line(0., "three four")], None, false);
        assert!(words.windows(2).all(|w| w[0].from < w[1].from), "{words:?}");
    }
    #[test]
    fn known_times_are_kept() {
        let l = Line { pace: 0., time: 5., text: "hold on".into(), end: Some(8.), words: vec![Timed { time: 5., end: 6.5, text: "hold ".into() }, Timed { time: 6.5, end: 8., text: "on".into() }] };
        let (words, _) = time(&[l], None, true);
        assert!((words[1].from - LEAD - 1.5).abs() < 0.02 && (words[1].to - LEAD - 3.).abs() < 0.05, "{words:?}");
    }
    #[test]
    fn every_colouring_can_be_read() {
        let covers = [[0.88, 0.42, 0.2], [0.06, 0.72, 0.85], [0.375, 0.38, 0.40], [0.95, 0.9, 0.2], [0.1, 0.1, 0.6], [0.9, 0.1, 0.5], [0.3, 0.8, 0.3]];
        for a in covers { for b in covers { for tint in 0..TINTS { for design in Design::ALL {
            let i = Inks::of(&Palette { primary: a, secondary: b, third: None }, tint, design);
            assert!(contrast(i.ink, i.back) >= 3.4, "{a:?} {b:?} {tint} {design:?} {i:?}: {}", contrast(i.ink, i.back));
        } } } }
    }
}
