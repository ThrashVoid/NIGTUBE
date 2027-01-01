//! Native vector icon set. Icons are drawn on a 1x1 grid and scale with their rect; the
//! stroke weight scales too so 16, 18 and 20 px icons share the same optical weight.
use crate::buttons::Tip;
use crate::theme::{color, size};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Home, Search, Download, Lyrics, Audio, Expand, Close, Back, Forward, Refresh, Shuffle, Repeat, RepeatOne,
    Play, Previous, Next, Volume, VolumeLow, Muted, More, Music, ChevronUp, ChevronDown, Queue, Library, Check, Collapse, Folder, Grip, SignOut,
    Heart, HeartFilled, Radio, Plus, Trash, Timer, Mini,
    Person, Together, Disc, Link, Edit, Gear, Spotify,
    /// The visualizer, and a picture of a line to share.
    Visual, Card,
    /// What was heard, and what was counted.
    Clock, Bars, Headphones,
}
pub fn paint(p: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    let at = |x: f32, y: f32| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height());
    // One stroke weight for every small icon (and a slightly heavier one for large glyphs),
    // with round ends, so 14, 16 and 18 px icons look the same weight and none look stock.
    let w = if r.width() >= 22. { 1.75 } else { 1.5 };
    let stroke = Stroke::new(w, color);
    let cap = |q: Pos2| { p.circle_filled(q, w * 0.5, color); };
    let line = |a: (f32, f32), b: (f32, f32)| {
        let (a, b) = (at(a.0, a.1), at(b.0, b.1));
        p.line_segment([a, b], stroke);
        cap(a);
        cap(b);
    };
    let poly = |pts: &[(f32, f32)]| {
        let points: Vec<Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
        if let (Some(&first), Some(&last)) = (points.first(), points.last()) {
            if first != last { cap(first); cap(last); }
        }
        p.add(egui::Shape::line(points, stroke));
    };
    let fill = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::convex_polygon(pts.iter().map(|&(x, y)| at(x, y)).collect(), color, Stroke::NONE));
    };
    let arc = |cx: f32, cy: f32, rad: f32, a0: f32, a1: f32| {
        let n = 20;
        p.add(egui::Shape::line((0..=n).map(|i| { let a = a0 + (a1 - a0) * i as f32 / n as f32; at(cx + a.cos() * rad, cy + a.sin() * rad) }).collect(), stroke));
    };
    match icon {
        Icon::Shuffle => {
            poly(&[(0.1, 0.27), (0.3, 0.27), (0.66, 0.73), (0.88, 0.73)]);
            poly(&[(0.1, 0.73), (0.3, 0.73), (0.66, 0.27), (0.88, 0.27)]);
            poly(&[(0.74, 0.14), (0.88, 0.27), (0.74, 0.4)]);
            poly(&[(0.74, 0.6), (0.88, 0.73), (0.74, 0.86)]);
        }
        Icon::Repeat | Icon::RepeatOne => {
            poly(&[(0.14, 0.52), (0.14, 0.3), (0.84, 0.3)]);
            poly(&[(0.72, 0.17), (0.86, 0.3), (0.72, 0.43)]);
            poly(&[(0.86, 0.48), (0.86, 0.7), (0.16, 0.7)]);
            poly(&[(0.28, 0.57), (0.14, 0.7), (0.28, 0.83)]);
            if icon == Icon::RepeatOne {
                p.circle_filled(at(0.5, 0.5), r.width() * 0.16, color);
                p.text(at(0.5, 0.5), egui::Align2::CENTER_CENTER, "1", egui::FontId::new(r.width() * 0.26, crate::theme::strong()), color::CANVAS);
            }
        }
        Icon::Clock => {
            arc(0.5, 0.5, 0.37, 0., std::f32::consts::TAU);
            poly(&[(0.5, 0.28), (0.5, 0.52), (0.66, 0.61)]);
        }
        Icon::Headphones => {
            arc(0.5, 0.52, 0.36, std::f32::consts::PI, std::f32::consts::TAU);
            for x in [0.14, 0.86] { line((x, 0.52), (x, 0.62)); }
            for x in [0.2, 0.8] { line((x, 0.62), (x, 0.8)); }
        }
        Icon::Bars => for (x, top) in [(0.2, 0.55), (0.5, 0.2), (0.8, 0.4)] { line((x, 0.82), (x, top)); },
        Icon::Back => poly(&[(0.62, 0.18), (0.3, 0.5), (0.62, 0.82)]),
        Icon::Forward => poly(&[(0.38, 0.18), (0.7, 0.5), (0.38, 0.82)]),
        Icon::ChevronUp => poly(&[(0.22, 0.62), (0.5, 0.34), (0.78, 0.62)]),
        Icon::ChevronDown => poly(&[(0.22, 0.38), (0.5, 0.66), (0.78, 0.38)]),
        Icon::Grip => {
            for x in [0.36, 0.64] {
                for y in [0.24, 0.5, 0.76] {
                    p.circle_filled(at(x, y), r.width() * 0.075, color);
                }
            }
        }
        Icon::SignOut => {
            poly(&[(0.5, 0.16), (0.18, 0.16), (0.18, 0.84), (0.5, 0.84)]);
            line((0.38, 0.5), (0.86, 0.5));
            poly(&[(0.68, 0.32), (0.86, 0.5), (0.68, 0.68)]);
        }
        Icon::Refresh => {
            arc(0.5, 0.5, 0.33, -0.9, 4.3);
            poly(&[(0.82, 0.12), (0.8, 0.34), (0.58, 0.32)]);
        }
        Icon::Home => {
            poly(&[(0.1, 0.47), (0.5, 0.13), (0.9, 0.47)]);
            poly(&[(0.22, 0.38), (0.22, 0.87), (0.78, 0.87), (0.78, 0.38)]);
            poly(&[(0.41, 0.87), (0.41, 0.62), (0.59, 0.62), (0.59, 0.87)]);
        }
        Icon::Search => {
            p.circle_stroke(at(0.44, 0.44), r.width() * 0.29, stroke);
            line((0.66, 0.66), (0.88, 0.88));
        }
        Icon::Queue => {
            line((0.12, 0.26), (0.88, 0.26));
            line((0.12, 0.5), (0.88, 0.5));
            line((0.12, 0.74), (0.5, 0.74));
            fill(&[(0.64, 0.6), (0.64, 0.9), (0.9, 0.75)]);
        }
        Icon::Library => {
            line((0.16, 0.14), (0.16, 0.86));
            line((0.36, 0.14), (0.36, 0.86));
            poly(&[(0.54, 0.2), (0.72, 0.14), (0.9, 0.82), (0.72, 0.88), (0.54, 0.2)]);
        }
        Icon::Download => {
            line((0.5, 0.12), (0.5, 0.64));
            poly(&[(0.28, 0.44), (0.5, 0.66), (0.72, 0.44)]);
            poly(&[(0.16, 0.7), (0.16, 0.86), (0.84, 0.86), (0.84, 0.7)]);
        }
        Icon::Folder => {
            poly(&[(0.1, 0.8), (0.1, 0.2), (0.38, 0.2), (0.48, 0.32), (0.9, 0.32), (0.9, 0.8), (0.1, 0.8)]);
        }
        Icon::Lyrics => {
            // A speech bubble with text lines.
            poly(&[(0.14, 0.14), (0.86, 0.14), (0.86, 0.7), (0.46, 0.7), (0.26, 0.88), (0.28, 0.7), (0.14, 0.7), (0.14, 0.14)]);
            line((0.32, 0.34), (0.68, 0.34));
            line((0.32, 0.5), (0.54, 0.5));
        }
        Icon::Audio => {
            for (x, y) in [(0.22, 0.34), (0.5, 0.66), (0.78, 0.42)] {
                line((x, 0.12), (x, y - 0.11));
                line((x, y + 0.11), (x, 0.88));
                p.circle_stroke(at(x, y), r.width() * 0.105, stroke);
            }
        }
        Icon::Expand => {
            poly(&[(0.58, 0.14), (0.86, 0.14), (0.86, 0.42)]);
            line((0.86, 0.14), (0.58, 0.42));
            poly(&[(0.14, 0.58), (0.14, 0.86), (0.42, 0.86)]);
            line((0.14, 0.86), (0.42, 0.58));
        }
        Icon::Collapse => {
            poly(&[(0.6, 0.12), (0.6, 0.4), (0.88, 0.4)]);
            line((0.6, 0.4), (0.88, 0.12));
            poly(&[(0.12, 0.6), (0.4, 0.6), (0.4, 0.88)]);
            line((0.4, 0.6), (0.12, 0.88));
        }
        Icon::Close => {
            line((0.24, 0.24), (0.76, 0.76));
            line((0.76, 0.24), (0.24, 0.76));
        }
        Icon::Heart | Icon::HeartFilled => {
            // Drawn from its tip, which sees the whole outline, so it can be filled as one shape.
            let points: Vec<Pos2> = (0..40).map(|i| {
                let t = std::f32::consts::PI + std::f32::consts::TAU * (i as f32 + 0.5) / 40.;
                let y = 13. * t.cos() - 5. * (2. * t).cos() - 2. * (3. * t).cos() - (4. * t).cos();
                at(0.5 + 16. * t.sin().powi(3) / 42., 0.46 - y / 42.)
            }).collect();
            if icon == Icon::HeartFilled { p.add(egui::Shape::convex_polygon(points, color, stroke)); } else { p.add(egui::Shape::closed_line(points, stroke)); }
        }
        Icon::Radio => {
            // A song sending out waves.
            p.circle_filled(at(0.5, 0.5), r.width() * 0.1, color);
            for rad in [0.2, 0.36] {
                arc(0.5, 0.5, rad, -0.85, 0.85);
                arc(0.5, 0.5, rad, std::f32::consts::PI - 0.85, std::f32::consts::PI + 0.85);
            }
        }
        Icon::Plus => {
            line((0.5, 0.18), (0.5, 0.82));
            line((0.18, 0.5), (0.82, 0.5));
        }
        Icon::Trash => {
            line((0.16, 0.26), (0.84, 0.26));
            poly(&[(0.38, 0.26), (0.38, 0.13), (0.62, 0.13), (0.62, 0.26)]);
            poly(&[(0.25, 0.26), (0.3, 0.87), (0.7, 0.87), (0.75, 0.26)]);
        }
        Icon::Timer => {
            // A crescent moon: stop playing at bedtime.
            let mut points = Vec::new();
            for i in 0..=24 { let a = -1.05 + (std::f32::consts::TAU - 1.35) * i as f32 / 24.; points.push(at(0.48 + 0.36 * (a + 0.95).cos(), 0.52 + 0.36 * (a + 0.95).sin())); }
            let (first, last) = (points[0], points[24]);
            let mid = at(0.6, 0.38);
            for i in 1..12 { let t = i as f32 / 12.; let u = 1. - t; points.push(Pos2::new(u * u * last.x + 2. * u * t * mid.x + t * t * first.x, u * u * last.y + 2. * u * t * mid.y + t * t * first.y)); }
            p.add(egui::Shape::closed_line(points, stroke));
        }
        Icon::Mini => {
            // A small window inside a larger one.
            p.rect_stroke(Rect::from_min_max(at(0.1, 0.18), at(0.9, 0.82)), r.width() * 0.1, stroke, egui::StrokeKind::Middle);
            p.rect_filled(Rect::from_min_max(at(0.5, 0.48), at(0.76, 0.68)), r.width() * 0.05, color);
        }
        Icon::Check => poly(&[(0.18, 0.52), (0.4, 0.74), (0.82, 0.28)]),
        Icon::Play => fill(&[(0.26, 0.14), (0.26, 0.86), (0.86, 0.5)]),
        Icon::Previous => {
            fill(&[(0.84, 0.16), (0.84, 0.84), (0.3, 0.5)]);
            p.rect_filled(Rect::from_min_max(at(0.14, 0.16), at(0.26, 0.84)), r.width() * 0.04, color);
        }
        Icon::Next => {
            fill(&[(0.16, 0.16), (0.16, 0.84), (0.7, 0.5)]);
            p.rect_filled(Rect::from_min_max(at(0.74, 0.16), at(0.86, 0.84)), r.width() * 0.04, color);
        }
        Icon::Volume | Icon::VolumeLow | Icon::Muted => {
            fill(&[(0.1, 0.37), (0.28, 0.37), (0.28, 0.63), (0.1, 0.63)]);
            fill(&[(0.26, 0.37), (0.5, 0.14), (0.5, 0.86), (0.26, 0.63)]);
            match icon {
                Icon::Muted => {
                    line((0.64, 0.38), (0.88, 0.62));
                    line((0.88, 0.38), (0.64, 0.62));
                }
                Icon::VolumeLow => arc(0.5, 0.5, 0.18, -0.9, 0.9),
                _ => {
                    arc(0.5, 0.5, 0.18, -0.9, 0.9);
                    arc(0.5, 0.5, 0.36, -0.95, 0.95);
                }
            }
        }
        Icon::Spotify => {
            p.circle_stroke(at(0.5, 0.5), r.width() * 0.4, stroke);
            for (y, half) in [(0.38, 0.23), (0.52, 0.19), (0.65, 0.15)] {
                poly(&[(0.5 - half, y + 0.02), (0.5 - half * 0.35, y - 0.03), (0.5 + half * 0.35, y - 0.02), (0.5 + half, y + 0.05)]);
            }
        }
        Icon::Gear => {
            // Eight blunt teeth around a hole.
            let teeth: Vec<Pos2> = (0..8).flat_map(|i| [(-0.27, 0.32), (-0.15, 0.43), (0.15, 0.43), (0.27, 0.32)].map(|(by, far)| {
                let a = std::f32::consts::TAU * (i as f32 + by) / 8.;
                at(0.5 + a.cos() * far, 0.5 + a.sin() * far)
            })).collect();
            p.add(egui::Shape::closed_line(teeth, stroke));
            p.circle_stroke(at(0.5, 0.5), r.width() * 0.14, stroke);
        }
        Icon::Person => {
            p.circle_stroke(at(0.5, 0.32), r.width() * 0.17, stroke);
            arc(0.5, 0.92, 0.34, std::f32::consts::PI * 1.06, std::f32::consts::PI * 1.94);
        }
        Icon::Together => {
            // Two people side by side, one a little behind the other.
            p.circle_stroke(at(0.36, 0.34), r.width() * 0.15, stroke);
            arc(0.36, 0.88, 0.28, std::f32::consts::PI * 1.04, std::f32::consts::PI * 1.96);
            arc(0.68, 0.36, 0.13, -std::f32::consts::PI * 0.62, std::f32::consts::PI * 0.62);
            arc(0.68, 0.88, 0.25, std::f32::consts::PI * 1.56, std::f32::consts::PI * 1.96);
        }
        Icon::Disc => {
            p.circle_stroke(at(0.5, 0.5), r.width() * 0.37, stroke);
            p.circle_stroke(at(0.5, 0.5), r.width() * 0.1, stroke);
        }
        Icon::Link => {
            // Two links of a chain, meeting in the middle.
            poly(&[(0.44, 0.3), (0.56, 0.18), (0.68, 0.14), (0.8, 0.2), (0.86, 0.32), (0.82, 0.44), (0.64, 0.62), (0.54, 0.64)]);
            poly(&[(0.56, 0.7), (0.44, 0.82), (0.32, 0.86), (0.2, 0.8), (0.14, 0.68), (0.18, 0.56), (0.36, 0.38), (0.46, 0.36)]);
        }
        Icon::Edit => {
            poly(&[(0.16, 0.84), (0.2, 0.64), (0.68, 0.16), (0.84, 0.32), (0.36, 0.8), (0.16, 0.84)]);
            line((0.57, 0.27), (0.73, 0.43));
        }
        Icon::Visual => {
            for (x, y) in [(0.12, 0.14), (0.31, 0.34), (0.5, 0.22), (0.69, 0.38), (0.88, 0.12)] { line((x, 0.5 - y), (x, 0.5 + y)); }
        }
        Icon::Card => {
            poly(&[(0.16, 0.1), (0.84, 0.1), (0.84, 0.9), (0.16, 0.9), (0.16, 0.1)]);
            line((0.33, 0.56), (0.67, 0.56));
            line((0.33, 0.72), (0.55, 0.72));
            fill(&[(0.33, 0.27), (0.44, 0.27), (0.44, 0.38), (0.33, 0.38)]);
            fill(&[(0.53, 0.27), (0.64, 0.27), (0.64, 0.38), (0.53, 0.38)]);
        }
        Icon::More => {
            for x in [0.2, 0.5, 0.8] {
                p.circle_filled(at(x, 0.5), r.width() * 0.075, color);
            }
        }
        Icon::Music => {
            poly(&[(0.38, 0.74), (0.38, 0.2), (0.84, 0.12), (0.84, 0.66)]);
            p.circle_filled(at(0.28, 0.76), r.width() * 0.12, color);
            p.circle_filled(at(0.74, 0.68), r.width() * 0.12, color);
        }
    }
}

/// Play turning into Pause, or back: the triangle parts in the middle and its halves become the
/// two bars. `playing` is where it goes to, and `along` how far it is, from 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Change { pub playing: bool, pub along: f32 }
impl Change {
    /// The change of the button `id`, which starts whenever `playing` turns.
    pub fn of(ctx: &egui::Context, id: egui::Id, playing: bool) -> Self {
        // Without animations this is over at once.
        let t = ctx.animate_bool_with_time(id.with("play-pause"), playing, ctx.style().animation_time * 2.6);
        Self { playing, along: if playing { t } else { 1. - t } }
    }
    /// How much of a pause sign it is. It runs a little past its end and comes back.
    fn paused(self) -> f32 {
        let t = self.along.clamp(0., 1.) - 1.;
        let on = 1. + 2.4 * t * t * t + 1.4 * t * t;
        if self.playing { on } else { 1. - on }
    }
    /// The corners of its two halves, in a square from 0 to 1.
    fn halves(self) -> [[(f32, f32); 4]; 2] {
        // Just over half each, so that no seam shows between them.
        const PLAY: [[(f32, f32); 4]; 2] = [[(0.29, 0.14), (0.61, 0.332), (0.61, 0.668), (0.29, 0.86)], [(0.57, 0.308), (0.89, 0.49), (0.89, 0.51), (0.57, 0.692)]];
        const PAUSE: [[(f32, f32); 4]; 2] = [[(0.25, 0.17), (0.42, 0.17), (0.42, 0.83), (0.25, 0.83)], [(0.58, 0.17), (0.75, 0.17), (0.75, 0.83), (0.58, 0.83)]];
        let t = self.paused();
        [0, 1].map(|h| [0, 1, 2, 3].map(|c| (PLAY[h][c].0 + (PAUSE[h][c].0 - PLAY[h][c].0) * t, PLAY[h][c].1 + (PAUSE[h][c].1 - PLAY[h][c].1) * t.clamp(0., 1.))))
    }
    pub fn paint(self, p: &egui::Painter, middle: Pos2, side: f32, color: Color32) {
        // It dips as it changes, like something pressed.
        let side = side * (1. - 0.22 * (self.along.clamp(0., 1.) * std::f32::consts::PI).sin());
        for half in self.halves() {
            p.add(egui::Shape::convex_polygon(half.map(|(x, y)| middle + Vec2::new(x - 0.5, y - 0.5) * side).to_vec(), color, Stroke::NONE));
        }
    }
    /// A ring of light that leaves a button of this radius as it changes.
    pub fn ring(self, p: &egui::Painter, middle: Pos2, radius: f32, color: Color32) {
        let t = self.along;
        if t <= 0. || t >= 1. { return; }
        let out = 1. - (1. - t).powi(3);
        p.circle_stroke(middle, radius * (1. + 0.42 * out), Stroke::new(2.5 * (1. - t), color.gamma_multiply(0.8 * (1. - t))));
    }
}

/// One sign giving way to another on the same button: the old one shrinks away as the new one
/// grows into its place, a little past its size and back.
#[derive(Clone, Copy, Debug)]
pub struct Swap { from: Icon, to: Icon, along: f32 }
impl Swap {
    pub fn of(ctx: &egui::Context, id: egui::Id, icon: Icon) -> Self {
        let id = id.with("swap");
        let time = ctx.input(|i| i.time);
        let long = ctx.style().animation_time as f64 * 2.8;
        let (from, to, at) = match ctx.data(|d| d.get_temp::<(Icon, Icon, f64)>(id)) {
            Some(s) if s.1 == icon => s,
            Some(s) => (s.1, icon, time),
            None => (icon, icon, time - 9.),
        };
        ctx.data_mut(|d| d.insert_temp(id, (from, to, at)));
        let along = if long <= 0. { 1. } else { ((time - at) / long).clamp(0., 1.) as f32 };
        if along < 1. { ctx.request_repaint(); }
        Self { from, to, along }
    }
    pub fn paint(self, p: &egui::Painter, r: Rect, color: Color32) {
        if self.along >= 1. || self.from == self.to { return paint(p, r, self.to, color); }
        let old = (1. - self.along * 2.2).max(0.);
        if old > 0. { paint(p, Rect::from_center_size(r.center(), r.size() * (0.5 + 0.5 * old)), self.from, color.gamma_multiply(old)); }
        let t = ((self.along - 0.25) / 0.75).clamp(0., 1.);
        let back = t - 1.;
        let grown = 1. + 2.7 * back * back * back + 1.7 * back * back;
        if t > 0. { paint(p, Rect::from_center_size(r.center(), r.size() * (0.4 + 0.6 * grown)), self.to, color.gamma_multiply(t.min(1.))); }
    }
}

/// How far words that just changed have come in, 0 to 1.
pub fn fresh(ctx: &egui::Context, id: egui::Id, words: &str) -> f32 {
    let id = id.with("words");
    let time = ctx.input(|i| i.time);
    let long = ctx.style().animation_time as f64 * 2.2;
    let at = match ctx.data(|d| d.get_temp::<(String, f64)>(id)) {
        Some((old, at)) if old == words => at,
        old => { let at = if old.is_some() { time } else { time - 9. }; ctx.data_mut(|d| d.insert_temp(id, (words.to_owned(), at))); at }
    };
    let t = if long <= 0. { 1. } else { ((time - at) / long).clamp(0., 1.) as f32 };
    if t < 1. { ctx.request_repaint(); }
    t
}

/// A square icon button with the standard hit target.
pub fn button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    toggle(ui, icon, label, false)
}

/// Icon button with a persistent selected state (tinted with the artwork accent).
pub fn toggle(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> egui::Response {
    sized(ui, icon, label, selected, size::HIT, size::ICON)
}

pub fn sized(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool, hit: f32, icon_size: f32) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(hit), egui::Sense::click());
    let enabled = ui.is_enabled() && response.enabled();
    // Selected toggles get a solid fill as well as the accent tint, so "on" never relies on colour alone.
    // Round, like the transport buttons beside them.
    crate::buttons::glass_surface(ui, r, &response, selected, hit * 0.5);
    let hover = ui.ctx().animate_bool_with_time(response.id.with("icon-hover"), enabled && (response.hovered() || response.has_focus()), ui.style().animation_time);
    let on = ui.ctx().animate_bool_with_time(response.id.with("icon-on"), selected, ui.style().animation_time * 2.);
    let tint = if !enabled { color::TEXT_DISABLED } else { lerp(lerp(color::TEXT_2, color::TEXT, hover), crate::theme::accent(ui.ctx()), on) };
    Swap::of(ui.ctx(), response.id, icon).paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(icon_size)), tint);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    response.tip(label)
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0., 1.);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn play_and_pause_end_as_their_signs() {
        let edge = |playing, along| Change { playing, along }.halves();
        // Two bars with a gap between them, and a triangle without one.
        for (playing, along) in [(true, 1.), (false, 0.)] { let [a, b] = edge(playing, along); assert!(a[1].0 + 0.1 < b[0].0 && (a[0].1 - a[1].1).abs() < 0.001); }
        for (playing, along) in [(false, 1.), (true, 0.)] { let [a, b] = edge(playing, along); assert!(a[1].0 > b[0].0 && (b[1].1 - b[2].1).abs() < 0.03); }
    }
}
