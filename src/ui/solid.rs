//! How moving lyrics are put on the screen: as solid letters with sides and a shadow, smeared
//! along their way while they move.
//!
//! The styles say where every letter is at a moment. Asked for now and for a moment ago, that
//! tells how each word moves, whatever the style does with it. The letters themselves always
//! stand where they are now: only the smear is behind, so nothing is late.
use crate::{script::{self, Quad}, theme::{self, Paints}};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::cell::RefCell;

/// Seconds of movement that are seen at once.
pub(super) const SHUTTER: f32 = 0.034;
/// How far letters reach back, as a share of their height.
pub(super) const DEPTH: f32 = 0.10;
const LAYERS: usize = 14;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    /// With sides, and smeared as it moves.
    Solid,
    /// Smeared as it moves.
    Flat,
    /// Just as it is: shadows and mist.
    Plain,
    /// Light, behind everything it stands with.
    Glow,
}
pub(super) struct Mark { pub quad: Quad, pub at: [Pos2; 4], pub tint: Color32,
    /// How hard it is sung, at its left and at its right.
    pub force: [f32; 2] }
pub(super) struct Word { id: usize, kind: Kind, alone: bool, depth: f32, way: Vec2, clip: Rect, tall: f32, glow: f32, marks: Vec<Mark> }
pub(super) enum Drawn { Word(Word), Sheet(Rect, f32, Color32), Shapes(Vec<egui::Shape>) }
pub(super) type Page = RefCell<Vec<Drawn>>;

/// Takes down what is drawn, in order.
#[derive(Clone)]
pub(super) struct Brush<'a> {
    pub painter: egui::Painter,
    pub page: &'a Page,
    pub kind: Kind,
    /// Words lie on top of each other, sides and all, instead of standing side by side.
    pub alone: bool,
    pub depth: f32,
    /// How much taller letters get when they are sung hard.
    pub rise: f32,
    /// Where the sides go, as seen from the front.
    pub way: Vec2,
}
impl<'a> Brush<'a> {
    pub fn new(painter: &egui::Painter, page: &'a Page) -> Self { Self { painter: painter.clone(), page, kind: Kind::Solid, alone: false, depth: DEPTH, rise: 0.32, way: Vec2::new(0.45, 0.9) } }
    pub fn of(&self, kind: Kind) -> Self { Self { kind, ..self.clone() } }
    pub fn with_clip_rect(&self, clip: Rect) -> Self { Self { painter: self.painter.with_clip_rect(clip), ..self.clone() } }
    pub fn sheet(&self, rect: Rect, radius: f32, tint: Color32) { self.page.borrow_mut().push(Drawn::Sheet(rect, radius, tint)); }
    /// Behind the words that come after them.
    pub fn shapes(&self, shapes: impl Iterator<Item = egui::Shape>) { self.page.borrow_mut().insert(0, Drawn::Shapes(shapes.collect())); }
    /// `glow` is how much light it gives off, from 0 to 1.
    pub fn word(&self, id: usize, tall: f32, glow: f32, marks: Vec<Mark>) {
        if marks.iter().all(|m| m.tint.a() == 0) { return; }
        self.page.borrow_mut().push(Drawn::Word(Word { id, kind: self.kind, alone: self.alone, depth: self.depth, way: self.way, clip: self.painter.clip_rect(), tall, glow, marks }));
    }
}

fn smooth(t: f32) -> f32 { let t = t.clamp(0., 1.); t * t * (3. - 2. * t) }
/// Light of a colour: added to what is behind it, which it doesn't cover.
pub(super) fn light(c: Color32, k: f32) -> Color32 { let f = |v: u8| (v as f32 * k).round().clamp(0., 255.) as u8; Color32::from_rgba_premultiplied(f(c.r()), f(c.g()), f(c.b()), 0) }
/// A star of four points, with soft edges.
pub(super) fn star(at: Pos2, r: f32, tint: Color32) -> egui::Shape {
    const STEPS: u32 = 64;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(at, tint);
    for n in 0..STEPS {
        let way = Vec2::angled(n as f32 / STEPS as f32 * std::f32::consts::TAU);
        let far = r / (way.x.abs().powf(0.58) + way.y.abs().powf(0.58)).powf(1. / 0.58);
        mesh.colored_vertex(at + way * (far - 0.4).max(0.), tint);
        mesh.colored_vertex(at + way * (far + 0.8), Color32::TRANSPARENT);
        let (a, b) = (1 + n * 2, 1 + (n + 1) % STEPS * 2);
        mesh.add_triangle(0, a, b);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    egui::Shape::mesh(mesh)
}
/// Light around a point, that falls off to nothing.
pub(super) fn shine(at: Pos2, r: f32, tint: Color32, strength: f32) -> Option<egui::Shape> {
    const STEPS: u32 = 40;
    const RINGS: u32 = 7;
    if strength <= 0.01 { return None; }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(at, light(tint, strength));
    for ring in 1..=RINGS {
        let t = ring as f32 / RINGS as f32;
        let tone = light(tint, strength * (1. - t).powf(2.4));
        for n in 0..STEPS {
            mesh.colored_vertex(at + Vec2::angled(n as f32 / STEPS as f32 * std::f32::consts::TAU) * r * t, tone);
            let (a, b) = (1 + (ring - 1) * STEPS + n, 1 + (ring - 1) * STEPS + (n + 1) % STEPS);
            if ring == 1 { mesh.add_triangle(0, a, b); } else { mesh.add_triangle(a, b, a - STEPS); mesh.add_triangle(b, b - STEPS, a - STEPS); }
        }
    }
    Some(egui::Shape::mesh(mesh))
}
/// The furthest any corner of a word has moved.
fn moved(now: &Word, then: &Word) -> f32 {
    now.marks.iter().zip(&then.marks).flat_map(|(a, b)| a.at.iter().zip(b.at)).map(|(a, b)| (*a - b).length_sq()).fold(0., f32::max).sqrt()
}
/// The same word a moment ago. One that is drawn several times is the nearest of them.
fn before<'w>(word: &Word, then: &'w [Drawn], reach: f32) -> Option<(&'w Word, f32)> {
    then.iter().filter_map(|d| match d { Drawn::Word(w) if w.id == word.id && w.kind == word.kind && w.marks.len() == word.marks.len() => Some((w, moved(word, w))), _ => None })
        .min_by(|a, b| a.1.total_cmp(&b.1)).filter(|(_, by)| *by < reach)
}

/// Collects letters, and hands them over whenever they are seen through another opening.
struct Press<'a> { painter: &'a egui::Painter, clip: Rect, ink: script::Ink }
impl Press<'_> {
    fn word(&mut self, word: &Word, place: impl Fn(&Mark, usize) -> Pos2, tint: impl Fn(&Mark, usize) -> Color32) {
        if self.clip != word.clip { self.flush(); self.clip = word.clip; }
        for m in &word.marks { if m.tint.a() > 0 { self.ink.corners(&m.quad, [0, 1, 2, 3].map(|i| place(m, i)), [0, 1, 2, 3].map(|i| tint(m, i))); } }
    }
    fn flush(&mut self) { std::mem::take(&mut self.ink).paint(&self.painter.with_clip_rect(self.clip)); }
}

/// Puts what was drawn `now` on the screen, smeared from where it was `then`.
pub(super) fn paint(painter: &egui::Painter, stage: Rect, paints: Paints, deep: bool, glow: bool, now: Vec<Drawn>, then: &[Drawn]) {
    let mut group = Vec::new();
    for drawn in now {
        match drawn {
            Drawn::Sheet(rect, radius, tint) => { words(painter, stage, paints, deep, glow, &std::mem::take(&mut group), then); painter.rect_filled(rect, radius, tint); }
            Drawn::Shapes(shapes) => { words(painter, stage, paints, deep, glow, &std::mem::take(&mut group), then); painter.extend(shapes); }
            Drawn::Word(word) => {
                // Shadows and words that lie on others keep their order.
                if word.alone || group.last().is_some_and(|w: &Word| w.alone) { words(painter, stage, paints, deep, glow, &std::mem::take(&mut group), then); }
                group.push(word);
            }
        }
    }
    words(painter, stage, paints, deep, glow, &group, then);
}

fn words(painter: &egui::Painter, stage: Rect, paints: Paints, deep: bool, glow: bool, group: &[Word], then: &[Drawn]) {
    if group.is_empty() { return; }
    let mut press = Press { painter, clip: group[0].clip, ink: Default::default() };
    let reach = stage.size().length() * 0.6;
    let pasts: Vec<Option<(&Word, f32)>> = group.iter().map(|w| if matches!(w.kind, Kind::Plain | Kind::Glow) { None } else { before(w, then, reach).filter(|(_, by)| *by > 1.5) }).collect();
    let fast = |i: usize| pasts[i].map_or(0., |(_, by)| smooth(by / (group[i].tall * 0.7).max(1.)));

    for (word, past) in group.iter().zip(&pasts) {
        let Some((from, by)) = past else { continue };
        let steps = (by / 3.).ceil().clamp(2., 14.) as usize;
        for step in 0..steps {
            let t = step as f32 / steps as f32;
            // Fainter the longer ago; together nearly as strong as the word.
            let a = (1. - 0.2f32.powf(1. / steps as f32)) * (0.35 + 0.9 * t);
            for (m, old) in word.marks.iter().zip(&from.marks) {
                if m.tint.a() == 0 { continue; }
                if press.clip != word.clip { press.flush(); press.clip = word.clip; }
                press.ink.corners(&m.quad, [0, 1, 2, 3].map(|i| old.at[i] + (m.at[i] - old.at[i]) * t), [m.tint.gamma_multiply(a); 4]);
            }
        }
    }

    // Sides, from the back to the front, all of them behind every face.
    let solid = |i: usize, m: &Mark| if group[i].kind == Kind::Solid { smooth((m.tint.a() as f32 / 255. - 0.45) / 0.4) * (1. - fast(i)) } else { 0. };
    let hard = |m: &Mark, corner: usize| m.force[corner % 2].clamp(0., 1.2);
    let struck = |w: &Word| w.kind == Kind::Solid && w.marks.iter().any(|m| m.force[0].max(m.force[1]) > 0.03);

    // What is being sung gives off light in the song's colour, more where the voice leans on it.
    if glow {
        for word in group.iter().filter(|w| w.kind == Kind::Glow) {
            press.word(word, |m, c| m.at[c], |m, c| light(paints.first, m.tint.a() as f32 / 255. * (word.glow * 0.75 + hard(m, c) * 0.55)));
        }
    }

    let back = |i: usize, p: Pos2, far: f32| {
        let w = &group[i];
        let to = (stage.center() - p) / (stage.width() * 0.5).max(1.);
        p + (w.way + to * 0.9) * w.tall * w.depth * far
    };
    if deep {
        for layer in (1..=LAYERS + 1).rev() {
            for (i, word) in group.iter().enumerate() {
                if word.kind != Kind::Solid { continue; }
                // Layers closer than the eye can tell apart are left out.
                let every = (1.1 * LAYERS as f32 / (word.tall * word.depth).max(0.1)).floor().clamp(1., 5.) as usize;
                let shadow = layer > LAYERS;
                if !shadow && layer % every != 0 { continue; }
                let far = if shadow { 1.35 } else { layer as f32 / LAYERS as f32 };
                press.word(word, |m, c| back(i, m.at[c], far * solid(i, m) * (1. + 1.1 * hard(m, c))), |m, _| {
                    let own = m.tint.to_opaque();
                    let tone = if shadow { Color32::BLACK } else { theme::mix(theme::mix(theme::mix(own, paints.first, 0.75), paints.second, far * 0.6), Color32::BLACK, 0.34 + far * 0.42) };
                    tone.gamma_multiply(solid(i, m) * if shadow { 0.38 } else { 1. })
                });
            }
        }
    }

    for (i, word) in group.iter().enumerate() {
        if word.kind == Kind::Glow { continue; }
        let here = 1. - 0.35 * fast(i);
        let low = word.marks.iter().flat_map(|m| m.at).fold((f32::MAX, f32::MIN), |(t, b), p| (t.min(p.y), b.max(p.y)));
        let rim = (word.tall * 0.011).clamp(0.6, 2.2);
        // Light from above: an edge that catches it, and a face that darkens towards its foot.
        if deep && word.kind == Kind::Solid {
            press.word(word, |m, c| m.at[c] - Vec2::new(rim * 0.6, rim), |m, _| theme::mix(m.tint.to_opaque(), Color32::WHITE, 0.7).gamma_multiply(solid(i, m) * 0.9));
        }
        let face = |m: &Mark, c: usize| {
            if !deep || word.kind != Kind::Solid { return m.tint.gamma_multiply(if word.kind == Kind::Plain { 1. } else { here }); }
            let down = ((m.at[c].y - low.0) / (low.1 - low.0).max(1.)).clamp(0., 1.);
            let a = m.tint.a() as f32 / 255.;
            theme::mix(m.tint.to_opaque(), theme::mix(paints.first, Color32::BLACK, 0.25), down * 0.30 * solid(i, m)).gamma_multiply(a * here)
        };
        // A voice that leans on a letter makes it heavier.
        if struck(word) { for side in [-1., 1.] { press.word(word, |m, c| m.at[c] + Vec2::new(side * word.tall * 0.016 * hard(m, c), 0.), face); } }
        press.word(word, |m, c| m.at[c], face);
    }
    press.flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    fn word(id: usize, x: f32) -> Drawn {
        Drawn::Word(Word { id, kind: Kind::Solid, alone: false, depth: DEPTH, way: Vec2::ZERO, clip: Rect::EVERYTHING, tall: 10., glow: 0., marks: vec![Mark { quad: Quad::blank(), at: [Pos2::new(x, 0.); 4], tint: Color32::WHITE, force: [0.; 2] }] })
    }
    #[test]
    fn light_covers_nothing() {
        assert_eq!((light(Color32::WHITE, 0.5).a(), light(Color32::WHITE, 0.)), (0, Color32::TRANSPARENT));
    }
    #[test]
    fn a_word_is_smeared_from_the_nearest_place_it_was_in() {
        let Drawn::Word(now) = word(1, 100.) else { panic!() };
        let then = [word(1, 400.), word(1, 90.), word(2, 99.)];
        assert_eq!(before(&now, &then, 500.).map(|f| f.1), Some(10.));
        // One that has jumped across the screen, or wasn't there, isn't.
        assert!(before(&now, &then[..1], 200.).is_none() && before(&now, &then[2..], 500.).is_none());
    }
}
