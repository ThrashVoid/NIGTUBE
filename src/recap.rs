//! The yearly recap: a year of listening as one tall film in seven scenes. The same code shows it in
//! the window and makes the video (see `studio`), so it only depends on the time.
//!
//! The year is a record. Its grooves are the days, and around it every day is a beam of light as
//! high as there was music. Covers move through the room as sleeves, and letters are as large as
//! the page. What stands in the room is drawn by `stage`, small print by egui.
use crate::palette::Palette;
use crate::stage::{self, Beams, Eye, Fill, Item, Print, Props, Record, Sheet, Stage, Turn, V3};
use crate::stats::{self, Period, Summary};
use crate::theme;
use crate::{lyrics, presentation};
use eframe::egui::{self, ecolor::Hsva, Align2, Color32, ColorImage, FontFamily, FontId, Painter, Pos2, Rect, TextureHandle, Vec2};
use std::{collections::HashMap, f32::consts::{PI, TAU}, sync::Arc};

/// The tune has 120 beats a minute, and every scene begins with a bar.
const BEAT: f32 = 0.5;
const BAR: f32 = 4. * BEAT;
/// How many bars each scene lasts: the year, the days, the artist, the songs, the hour, the wall, the end.
const SCENES: [u32; 7] = [2, 3, 3, 6, 3, 3, 4];
pub const LENGTH: f32 = 24. * BAR;
/// A year needs this many songs for the top five.
pub const LEAST: usize = 5;
/// How many covers the wall is made of, at most. The five top songs come first.
const WALL: usize = 30;

const CREAM: V3 = [1., 0.985, 0.95];
const NIGHT: V3 = [0.035, 0.03, 0.05];

pub struct Recap {
    pub year: i32,
    /// The year isn't over.
    so_far: bool,
    all: Summary,
    props: Arc<Props>,
    /// Which of the props each word is, and which the cover of each top artist.
    words: HashMap<String, usize>,
    artists: Vec<usize>,
    /// Five colours from dark to light for each of the top songs' covers, then for the top artist's.
    inks: Vec<[V3; 5]>,
    /// The top artist's name in the lines it is set in.
    name: Vec<String>,
}

fn hsv(h: f32, s: f32, v: f32) -> V3 { Hsva::new(h.rem_euclid(1.), s.clamp(0., 1.), v.clamp(0., 1.), 1.).to_srgb().map(|c| c as f32 / 255.) }
fn tone(rgb: [f32; 3]) -> Hsva { Hsva::from_srgb(rgb.map(|v| (v.clamp(0., 1.) * 255.) as u8)) }
/// Five colours for light and letters that suit a cover.
fn inks(palette: Option<&Palette>) -> [V3; 5] {
    let all: Vec<Hsva> = palette.map_or(vec![Hsva::new(0.94, 0.8, 0.8, 1.), Hsva::new(0.06, 0.6, 1., 1.)], |p| [Some(p.primary), Some(p.secondary), p.third].into_iter().flatten().map(tone).collect());
    // The most colourful one leads, as it does to the eye. A cover without colour stays so.
    let strong = |c: &Hsva| c.s * (0.35 + c.v);
    let a = all.iter().copied().max_by(|a, b| strong(a).total_cmp(&strong(b))).unwrap_or(all[0]);
    let grey = a.s < 0.14;
    let full = |s: f32| if grey { a.s * 0.6 } else { s };
    // The other colour is the one furthest from it on the wheel, the shorter way round, and never
    // the same again.
    let apart = |c: &Hsva| (c.h - a.h + 0.5).rem_euclid(1.) - 0.5;
    let mut way = all.iter().filter(|c| c.s > 0.2 && c.v > 0.2).map(apart).max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.);
    if way.abs() < 0.045 { way = if (0.10..0.45).contains(&a.h) { -0.07 } else if a.h > 0.5 && a.h < 0.9 { 0.12 } else { 0.065 }; }
    let way = way.clamp(-0.30, 0.30);
    [hsv(a.h, full(0.90), 0.30), hsv(a.h, full(0.90), 0.72), hsv(a.h + way * 0.35, full(0.86), 0.92), hsv(a.h + way, full(0.72), 1.), hsv(a.h + way * 1.1, full(0.30), 1.)]
}
/// Stands in for a cover that can't be had: soft light in the colours of `inks(None)`.
fn nothing() -> Arc<ColorImage> {
    const SIDE: usize = 96;
    let inks = inks(None);
    let pixels = (0..SIDE * SIDE).map(|i| {
        let (x, y) = ((i % SIDE) as f32 / SIDE as f32, (i / SIDE) as f32 / SIDE as f32);
        let near = |u: f32, v: f32, k: f32| (-k * ((x - u).powi(2) + (y - v).powi(2))).exp();
        rgb([0, 1, 2].map(|c| inks[0][c] * 0.55 + inks[1][c] * 0.75 * near(0.1, 0.1, 2.2) + inks[2][c] * 0.65 * near(0.85, 0.95, 3.2)), 1.)
    }).collect();
    Arc::new(ColorImage::new([SIDE, SIDE], pixels))
}
fn palette(c: &ColorImage) -> Option<Palette> {
    let pixels = c.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    image::RgbImage::from_raw(c.size[0] as u32, c.size[1] as u32, pixels).map(|i| Palette::from_image(&image::DynamicImage::ImageRgb8(i)))
}
/// How high the beam of each day is. A day with any music stands out from one with none.
fn heights(days: &[f64]) -> Vec<f32> {
    let most = days.iter().copied().fold(1., f64::max);
    days.iter().map(|d| if *d < 1. { 0. } else { (0.06 + 0.94 * (d / most).powf(0.8)) as f32 }).collect()
}
/// A time as one large number and what it counts.
fn hours(seconds: f64) -> (f64, &'static str) {
    if seconds >= 7200. { (seconds / 3600., "hours of music") } else if (seconds / 60.).round() == 1. { (1., "minute of music") } else { (seconds / 60., "minutes of music") }
}
/// A name in lines that fill the page: as few as make them large, none much longer than another.
pub fn lines(name: &str) -> Vec<String> {
    let words: Vec<&str> = name.split_whitespace().collect();
    let long: usize = name.chars().count();
    let most = match long { 0..=6 => 1, 7..=16 => 2, 17..=27 => 3, _ => 4 }.min(words.len().max(1));
    // The cuts that leave the longest line as short as can be.
    fn cut(words: &[&str], lines: usize) -> (usize, Vec<String>) {
        let whole = words.join(" ");
        if lines <= 1 || words.len() <= 1 { return (whole.chars().count(), vec![whole]); }
        (1..=words.len() - (lines - 1).min(words.len() - 1)).map(|n| {
            let first = words[..n].join(" ");
            let (most, mut rest) = cut(&words[n..], lines - 1);
            let most = most.max(first.chars().count());
            rest.insert(0, first);
            (most, rest)
        }).min_by_key(|c| c.0).unwrap_or((whole.chars().count(), vec![whole]))
    }
    cut(&words, most).1
}
/// Poster letters are capitals. What a longest line may have, so that it stays large.
fn capitals(text: &str, most: usize) -> String {
    let all: String = text.to_uppercase();
    if all.chars().count() <= most { return all; }
    format!("{}…", all.chars().take(most - 1).collect::<String>().trim_end())
}
fn clock(hour: usize) -> String { format!("{} {}", if hour % 12 == 0 { 12 } else { hour % 12 }, if hour % 24 < 12 { "AM" } else { "PM" }) }

impl Recap {
    /// Adds a year up and fetches its covers. Takes a moment, so not for the UI thread. `None`
    /// if there is too little to tell.
    pub fn make(year: i32) -> Option<Self> {
        let all = stats::add_up(&stats::read(year), Period { year, month: 0 });
        if all.songs.len() < LEAST || all.artists.is_empty() { return None; }
        // The five songs large, the artists, and what else the wall needs, each once.
        let mut wanted: Vec<(String, f64)> = Vec::new();
        let want = |wanted: &mut Vec<(String, f64)>, image: &str, side: f64, twice: bool| -> usize {
            if let Some(i) = wanted.iter().position(|w| !twice && w.0 == image) { wanted[i].1 = wanted[i].1.max(side); return i; }
            wanted.push((image.to_owned(), side));
            wanted.len() - 1
        };
        for s in all.songs.iter().take(5) { want(&mut wanted, &s.track.image, 800., true); }
        let artists: Vec<usize> = all.artists.iter().take(5).enumerate().map(|(i, a)| want(&mut wanted, &a.image, if i == 0 { 1200. } else { 400. }, false)).collect();
        for s in all.songs.iter().skip(5) { if wanted.len() >= WALL { break; } if !s.track.image.is_empty() { want(&mut wanted, &s.track.image, 300., false); } }
        let covers: Vec<Option<Arc<ColorImage>>> = std::thread::scope(|s| {
            let each: Vec<_> = wanted.iter().map(|(image, side)| s.spawn(move || {
                let uri = large(image, *side as u32);
                crate::cover_loader::load(&uri).map(|c| Arc::new(smaller(c, *side as usize)))
            })).collect();
            each.into_iter().map(|t| t.join().ok().flatten()).collect()
        });
        let palettes: Vec<Option<Palette>> = (0..5).chain(artists.first().copied()).map(|i| covers.get(i)?.as_deref().and_then(palette)).collect();
        let covers = covers.into_iter().map(|c| c.or_else(|| Some(nothing()))).collect();
        let name: Vec<String> = lines(&all.artists[0].name).iter().map(|l| capitals(l, 18)).collect();
        let mut props = Props { covers, ..Default::default() };
        let mut words = HashMap::new();
        let mut set = |text: String, size: f32| { if !words.contains_key(&text) { props.words.push(Print::new(&text, size)); words.insert(text, props.words.len() - 1); } };
        for n in 0..10 { set(n.to_string(), 900.); }
        set(",".into(), 900.);
        for l in &name { set(l.clone(), if l.chars().count() < 8 { 620. } else { 420. }); }
        for a in all.artists.iter().skip(1).take(4) { set(capitals(&a.name, 24), 260.); }
        for h in 0..24 { set(clock(h), 380.); }
        for m in stats::MONTHS { set(m.to_uppercase(), 420.); }
        props.days = heights(&all.days);
        let out = Self { year, so_far: year == stats::today().0, inks: palettes.iter().map(|p| inks(p.as_ref())).collect(), name, artists, words, props: Arc::new(props), all };
        Some(out)
    }
    /// The colour behind what is shown at a moment, for around it.
    pub fn colour(&self, time: f32) -> Color32 {
        let (now, into) = scene(time);
        let c = match now { 2 => self.inks[5][if (BAR..2. * BAR).contains(&into) { 2 } else { 1 }], 3 => self.inks[ranked(into).0][1], 4 => hsv(0.63, 0.7, 0.3), 5 => self.inks[1][1], _ => self.inks[0][1] };
        rgb(c, 1.)
    }
    /// The moments that are worth a picture, one in each scene: when everything of it is there.
    pub fn best(&self, time: f32) -> f32 {
        let (now, into) = scene(time);
        begins(now) + match now { 0 => 3.75, 1 => if into < 2. * BAR { 3.6 } else { 5.7 }, 2 => if into < BAR { 1.9 } else { 3.7 }, 3 => { let (rank, _) = ranked(into); if rank == 0 { 4. * BAR + 3.6 } else { (4 - rank) as f32 * BAR + 1.5 } } 4 => 5., 5 => (into / BAR).floor().min(2.) * BAR + 1.5, _ => 4. * BAR - 0.1 }
    }
}
/// Which of the songs is on, from the fifth (4) to the first (0), and for how long.
fn ranked(into: f32) -> (usize, f32) { let n = ((into / BAR) as usize).min(4); (4 - n, into - n as f32 * BAR) }
/// Google's covers come in the size that is asked for.
fn large(image: &str, side: u32) -> String {
    let google = url::Url::parse(image).ok().and_then(|u| u.host_str().map(|h| h.ends_with(".googleusercontent.com"))).unwrap_or(false);
    match image.rsplit_once('=') { Some((base, suffix)) if google && suffix.starts_with(['w', 's']) => format!("{base}=w{side}-h{side}-l90-rj"), _ => image.to_owned() }
}
/// Halves a picture until it is not much larger than it is shown.
fn smaller(c: ColorImage, side: usize) -> ColorImage {
    if c.size[0] <= side * 3 / 2 { return c; }
    let Some(image) = image::RgbaImage::from_raw(c.size[0] as u32, c.size[1] as u32, c.as_raw().to_vec()) else { return c };
    let to = image::imageops::resize(&image, side as u32, (side * c.size[1] / c.size[0]) as u32, image::imageops::FilterType::Triangle);
    ColorImage::from_rgba_unmultiplied([to.width() as usize, to.height() as usize], &to)
}
fn rgb(c: V3, a: f32) -> Color32 { let c = c.map(|v| (v.clamp(0., 1.) * 255.) as u8); Color32::from_rgb(c[0], c[1], c[2]).gamma_multiply(a.clamp(0., 1.)) }

/// The stage of a recap for one place that is painted to, and the mark for its last page.
pub struct Art { stage: Stage, logo: TextureHandle }
impl Art {
    pub fn new(ctx: &egui::Context, recap: &Recap) -> Self { Self { stage: Stage::new(recap.props.clone()), logo: crate::brand::texture(ctx) } }
}

/// When the scene `i` begins. Everything asks here, so that rounding never puts a jump just before its scene.
fn begins(i: usize) -> f32 { SCENES[..i].iter().sum::<u32>() as f32 * BAR }
/// Which scene is on, and for how long it has been.
fn scene(time: f32) -> (usize, f32) {
    let time = time.max(0.);
    let now = (0..SCENES.len()).rev().find(|i| time >= begins(*i)).unwrap_or(0);
    (now, time - begins(now))
}
/// Where each scene begins and how long it is, as parts of the whole.
pub fn parts() -> impl Iterator<Item = (f32, f32)> {
    SCENES.iter().scan(0., |from, bars| { let long = *bars as f32 * BAR / LENGTH; let at = *from; *from += long; Some((at, long)) })
}
/// The beginning of the scene after the one at `time`, or of the one before it.
pub fn jump(time: f32, back: bool) -> f32 {
    let (now, into) = scene(time);
    let to = if !back { now + 1 } else if into > 1.2 { now } else { now.saturating_sub(1) };
    begins(to).min(LENGTH)
}

/// 0 to 1 over `long` seconds from `from` on: quick at first, then it settles.
fn ease(time: f32, from: f32, long: f32) -> f32 { let t = ((time - from) / long).clamp(0., 1.); 1. - (1. - t).powi(4) }
/// Slow, quick, slow.
fn swing(time: f32, from: f32, long: f32) -> f32 { let t = ((time - from) / long).clamp(0., 1.); if t < 0.5 { 16. * t.powi(5) } else { 1. - (-2. * t + 2.).powi(5) / 2. } }
/// 0 to 1, slow at first.
fn leave(time: f32, from: f32, long: f32) -> f32 { ((time - from) / long).clamp(0., 1.).powi(3) }
/// How hard the last beat still sounds, 1 to 0.
fn beat(t: f32) -> f32 { (-(t.max(0.) % BEAT) * 7.).exp() }
/// The shake after something heavy has landed `t` seconds ago.
fn shake(t: f32, hard: f32) -> V3 { if t < 0. { return [0.; 3]; } let k = hard * (-t * 9.).exp(); [k * (t * 71.).sin(), k * (t * 83. + 1.).cos(), 0.] }

/// The eye is never quite still: it sways, and comes closer while a picture stands.
fn held(time: f32, t: f32, shaken: V3, roll: f32) -> Eye { Eye { by: stage::add(shaken, [7. * (time * 0.55).sin(), 5. * (time * 0.43).cos(), 7. * t.clamp(0., 5.)]), roll } }

/// Small print, in measures of the page.
struct Page<'a> { p: Painter, r: Rect, u: f32, recap: &'a Recap, art: &'a Art }
#[derive(Clone, Copy)]
enum Face { Plain, Strong }
/// A word that lands.
#[derive(Clone, Copy)]
struct Land { at: V3, wide: f32, tall: f32, colour: V3, alpha: f32, t: f32 }

impl Page<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 { self.r.min + Vec2::new(x, y) * self.u }
    fn font(&self, face: Face, size: f32) -> FontId { FontId::new(size * self.u, match face { Face::Plain => FontFamily::Proportional, Face::Strong => theme::lyric() }) }
    /// One line that ends in dots where it gets too long. `shown` from 0 to 1 is how far it is there.
    #[allow(clippy::too_many_arguments)]
    fn line(&self, x: f32, y: f32, align: Align2, words: &str, face: Face, size: f32, colour: Color32, width: f32, shown: f32) {
        if shown <= 0. { return; }
        theme::paint_line(&self.p, self.at(x, y + 18. * (1. - shown)), align, words, self.font(face, size), colour.gamma_multiply(shown.min(1.)), width * self.u);
    }
    /// A title above `y`, in up to two lines; a long one is smaller.
    fn title(&self, x: f32, y: f32, words: &str, colour: Color32, shown: f32) {
        if shown <= 0. { return; }
        let wide = self.p.layout_no_wrap(words.to_owned(), self.font(Face::Strong, 34.), colour).size().x / self.u;
        let size = if wide <= 312. { 34. } else if wide <= 312. * 1.25 { 34. * 312. / wide } else { 27. };
        if wide * size / 34. <= 313. || crate::script::needs(words) { return self.line(x, y, Align2::LEFT_BOTTOM, words, Face::Strong, size, colour, 312., shown); }
        let mut job = egui::text::LayoutJob::simple(words.to_owned(), self.font(Face::Strong, size), colour.gamma_multiply(shown), 312. * self.u);
        job.wrap.max_rows = 2;
        for s in &mut job.sections { s.format.line_height = Some(size * 1.08 * self.u); }
        let galley = self.p.layout_job(job);
        self.p.galley(self.at(x, y + 18. * (1. - shown)) - Vec2::new(0., galley.size().y), galley, colour);
    }
    /// Shows what stands in the room.
    fn stage(&self, eye: Eye, items: Vec<Item>) { self.art.stage.paint(&self.p, self.r, eye, items); }
    fn word(&self, text: &str) -> (usize, f32) { self.recap.words.get(text).map_or((usize::MAX, 1.), |i| (*i, self.recap.props.words[*i].tall())) }
    /// A word that comes from in front of the page and lands on it. It is as wide as `wide`, but
    /// no higher than `tall`.
    fn land(&self, out: &mut Vec<Item>, text: &str, l: Land) -> f32 {
        let (i, high) = self.word(text);
        if i == usize::MAX || l.t <= 0. { return 0.; }
        let wide = l.wide.min(l.tall / high);
        let t = ease(l.t, 0., 0.30);
        let large = 1. + 0.9 * (1. - t);
        out.push(Item::Sheet(Sheet { fill: Fill::Words(i), at: l.at, size: [wide * large, wide * high * large], blur: 16. * (1. - t), ..Default::default() }.tint(l.colour, l.alpha * (l.t / 0.10).min(1.))));
        wide * high
    }
    fn number(&self, out: &mut Vec<Item>, value: f64, words: &str, l: Land) -> f32 { number(&|w| self.word(w), out, value, words, l) }
}
/// How wide poster figures are where they are one high, each of them, and all with their gaps.
fn widths(word: &dyn Fn(&str) -> (usize, f32), words: &str) -> (Vec<(char, f32)>, f32) {
    // Every figure is as high as the others; a comma is a part of one.
    let each: Vec<(char, f32)> = words.chars().map(|c| (c, if c == ',' { 0.13 } else { (1. / word(&c.to_string()).1).max(0.34) })).collect();
    let all = each.iter().map(|e| e.1).sum::<f32>() + GAP * (each.len().max(1) - 1) as f32;
    (each, all)
}
const GAP: f32 = 0.035;
/// A number in poster figures around a middle; it returns how high it is. It counts as
/// `value` grows to what `words` say.
fn number(word: &dyn Fn(&str) -> (usize, f32), out: &mut Vec<Item>, value: f64, words: &str, l: Land) -> f32 {
    let (figures, all) = widths(word, words);
    let tall = (l.wide / all).min(l.tall);
    let t = ease(l.t, 0., 0.30);
    let large = 1. + 0.5 * (1. - t);
    let mut x = l.at[0] - all * tall * large * 0.5;
    let digits = figures.iter().filter(|f| f.0 != ',').count();
    let mut place = digits;
    for (c, cell) in &figures {
        let wide = cell * tall * large;
        let middle = x + wide * 0.5;
        x += wide + GAP * tall * large;
        let alpha = l.alpha * (l.t / 0.10).min(1.);
        if *c == ',' {
            let (i, high) = word(",");
            let wide = tall * 0.11;
            if value >= 10f64.powi(place as i32) { out.push(Item::Sheet(Sheet { fill: Fill::Words(i), at: [middle, l.at[1] + tall * 0.5 + wide * high * 0.20, l.at[2]], size: [wide, wide * high], ..Default::default() }.tint(l.colour, alpha))); }
            continue;
        }
        place -= 1;
        let unit = 10f64.powi(place as i32);
        // Places that it hasn't come to yet are only hinted at.
        let alpha = if place > 0 && value < unit { alpha * 0.10 } else { alpha };
        let (i, high) = word(&((value / unit) as u64 % 10).to_string());
        out.push(Item::Sheet(Sheet { fill: Fill::Words(i), at: [middle, l.at[1], l.at[2]], size: [tall / high * large, tall * large], blur: 12. * (1. - t), ..Default::default() }.tint(l.colour, alpha)));
    }
    tall
}
/// A sleeve with its shadow on what is behind it.
fn sleeve(out: &mut Vec<Item>, cover: usize, at: V3, side: f32, turn: Turn, blur: f32, alpha: f32, sheen: [f32; 2]) {
    out.push(Item::Sheet(Sheet { at: stage::add(at, [side * 0.05, side * 0.13, 24.]), size: [side * 0.96; 2], turn, blur: side * 0.13 + blur, round: 4., ..Default::default() }.tint([0.; 3], 0.62 * alpha)));
    out.push(Item::Sheet(Sheet { fill: Fill::Cover(cover), at, size: [side; 2], turn, blur, round: side * 0.016, sheen, ..Default::default() }.tint(CREAM, alpha)));
}
/// The dark that small print stands on.
fn shade(from: f32, much: f32) -> Item { Item::Sheet(Sheet { at: [180., (from + 660.) * 0.5, -1.], size: [400., 660. - from], tint: [0., 0., 0., 0.], foot: [0., 0., 0., much], ..Default::default() }) }
fn flash(t: f32, much: f32) -> Item { Item::Sheet(Sheet { at: [180., 320., 0.], size: [400., 700.], ..Default::default() }.tint(CREAM, much * (-t.max(0.) * 14.).exp())) }

/// Paints the recap as it is `time` seconds in, on all of `r`, which is 9 wide to 16 tall.
pub fn paint(painter: &Painter, r: Rect, recap: &Recap, art: &Art, time: f32) {
    let (now, t) = scene(time.min(LENGTH - 0.001));
    let page = Page { p: painter.with_clip_rect(painter.clip_rect().intersect(r)), r, u: r.width() / 360., recap, art };
    match now { 0 => year(&page, t, time), 1 => days(&page, t, time), 2 => artist(&page, t, time), 3 => songs(&page, t, time), 4 => hour(&page, t, time), 5 => wall(&page, t, time), _ => last(&page, t, time) }
}
fn three(i: &[V3; 5]) -> [V3; 3] { [i[3], i[2], i[4]] }
const LEFT: Align2 = Align2::LEFT_TOP;
const MIDDLE: Align2 = Align2::CENTER_CENTER;

/// Light runs over grooves; then the year, as large as the page, with its record in front.
fn year(page: &Page, t: f32, time: f32) {
    let recap = page.recap;
    let inks = &recap.inks[0];
    let back = |lit: f32| Item::Back { scene: stage::Scene::Room, inks: *inks, time, lit };
    let mut out = Vec::new();
    if t < BAR {
        let near = leave(t, BAR - 0.62, 0.62);
        out.push(back(0.25));
        out.push(Item::Record(Record { at: [300. - 30. * t - 70. * near, 640. - 290. * near, 40. - 330. * near], radius: 560., turn: Turn { pitch: 1.16 - 0.10 * t - 0.55 * near, yaw: 0., roll: 0. }, spin: t * 0.5, label: 0, inks: three(inks), light: -1.4 + t * 1.5, lit: ease(t, 0., 1.4) * 1.5, alpha: 1., blur: 0.02 * near }));
        let gone = 1. - leave(t, BAR - 0.4, 0.3);
        page.stage(Eye { by: [0., 0., 0.], roll: -0.16 + 0.05 * t }, out);
        let words = [(format!("{}.", stats::counted(recap.all.plays as u64, "play", "plays")), 0.15), ("One record.".to_owned(), BEAT * 2.)];
        for (i, (words, from)) in words.iter().enumerate() { page.line(30., 92. + 44. * i as f32, LEFT, words, Face::Strong, 37., rgb(CREAM, gone), 312., ease(t, *from, 0.45)); }
        page.stage(Eye::default(), vec![Item::Grain { time, much: 1. }]);
        return;
    }
    let u = t - BAR;
    out.push(back(1.15));
    let gone = swing(u, BAR - 0.55, 0.55);
    // Two figures above, two below.
    let year = format!("{:04}", recap.year);
    for (i, c) in year.chars().enumerate() {
        let from = [0., 0.125, 0.25, 0.375][i.min(3)];
        let (x, y) = ([97., 263.][i % 2], [172., 430.][i / 2 % 2]);
        let drift = (u - from).max(0.) * 2. + 420. * gone;
        page.land(&mut out, &c.to_string(), Land { at: [x, y + if i < 2 { -drift } else { drift }, 30.], wide: 158., tall: 250., colour: if i < 2 { CREAM } else { inks[4] }, alpha: 1., t: u - from });
    }
    let near = ease(u, 0., 0.9);
    // It leaves as it lies in the next scene, so that the cut between them isn't seen.
    let at = stage::blend([180., 301. + 120. * (1. - near), -70. - 240. * (1. - near)], [180., 462., 80.], gone);
    let turn = Turn { pitch: 0.42 + 0.72 * (1. - near) + 0.71 * gone, yaw: 0.16 * (u * 0.8).sin() * (1. - gone), roll: 0. };
    out.push(Item::Sheet(Sheet { at: stage::add(at, [6., 26., 70.]), size: [226.; 2], round: 113., blur: 26., turn, ..Default::default() }.tint([0.; 3], 0.7 * (1. - gone))));
    out.push(Item::Record(Record { at, radius: 112. + 26. * gone, turn, spin: 5. * ease(u, 0., 2.2) + u * 1.2, label: 0, inks: three(inks), light: u * 1.1, lit: 1.35, alpha: 1., blur: 0. }));
    out.push(flash(u, 0.55));
    page.stage(held(time, 0., shake(u, 9.), (-0.03 + 0.012 * u) * (1. - gone)), out);
    page.line(180., 602., MIDDLE, if recap.so_far { "Your year in music, so far" } else { "Your year in music" }, Face::Strong, 21., rgb(CREAM, 1. - gone), 320., ease(u, BEAT * 1.5, 0.4));
    page.stage(Eye::default(), vec![Item::Grain { time, much: 1. }]);
}

/// The days stand up around the record, and one of them higher than all.
fn days(page: &Page, t: f32, time: f32) {
    let recap = page.recap;
    let (all, inks) = (&recap.all, &recap.inks[0]);
    let busiest = all.busiest();
    let n = all.days.len().max(1) as f32;
    let shown = ((t / (2. * BAR * 0.86)).clamp(0., 1.) * PI * 0.5).sin();
    let second = t - 2. * BAR;
    // The busiest day comes to the front as its turn comes.
    let mark = busiest.map_or(0., |d| (d as f32 + 0.5) / n * TAU);
    let to = 2.55 - mark;
    let spin = to - 2.1 * (1. - swing(t, 0., 2.25 * BAR)) + 0.05 * second.max(0.);
    let marked = ease(second, 0., 0.35);
    let near = swing(second, -0.25, 0.6);
    // At the end the eye falls into the label, which is a cover.
    let fall = leave(second, BAR - 0.50, 0.50);
    let at = stage::blend([180. + 14. * near, 462. + 4. * near, 80. - 120. * near], [180., 310., -690.], fall);
    let turn = Turn { pitch: (1.13 - 0.07 * (t * 0.5).sin() - 0.10 * near) * (1. - fall), yaw: 0., roll: 0. };
    let mut out = vec![Item::Back { scene: stage::Scene::Room, inks: *inks, time: time + 3., lit: 0.9 - 0.25 * near }];
    let (value, unit) = hours(all.seconds);
    if second < 0.2 {
        // Behind the beams, which reach into it.
        let gone = leave(second, -0.18, 0.3);
        page.number(&mut out, (value.round() * shown as f64).round(), &stats::count(value.round() as u64), Land { at: [180., 158. - 90. * gone, 40.], wide: 316., tall: 210., colour: CREAM, alpha: 1. - gone, t });
    }
    if let (Some(d), true) = (busiest, second > 0.) {
        let (first, _) = Period { year: recap.year, month: 0 }.days();
        let (_, month, day) = stats::date(first + d as i64);
        page.number(&mut out, day as f64, &day.to_string(), Land { at: [180., 112. - 300. * fall, 40.], wide: 300., tall: 126., colour: CREAM, alpha: 1., t: second });
        page.land(&mut out, &stats::MONTHS[month as usize - 1].to_uppercase(), Land { at: [180., 226. - 300. * fall, 40.], wide: 312., tall: 78., colour: inks[4], alpha: 1., t: second - BEAT * 0.5 });
    }
    out.push(Item::Record(Record { at, radius: 138., turn, spin, label: 0, inks: three(inks), light: 0.6 + t * 0.35, lit: 1.15 - 0.3 * near, alpha: 1., blur: 0. }));
    out.push(Item::Beams(Beams { at, radius: 138., turn, spin, high: 168., thick: 0.80, inks: [inks[3], inks[2], inks[4]], shown, mark: busiest.map(|d| (d, marked)), dim: 1. - 0.72 * marked, alpha: 0.95 * (1. - fall), jump: 0.14 * beat(t), mirror: true }));
    if second > 0. { out.push(flash(second, 0.3)); }
    page.stage(held(time, 0., shake(second, 7.), 0.02 * (t * 0.6).sin()), out);
    if second < 0. {
        let gone = 1. - leave(second, -0.18, 0.18);
        page.line(180., 286., MIDDLE, unit, Face::Strong, 25., rgb(CREAM, gone), 320., ease(t, BEAT, 0.4));
        page.line(180., 602., MIDDLE, &format!("You pressed play on {}", stats::counted(all.active() as u64, "day", "days")), Face::Strong, 19., rgb(CREAM, gone), 320., ease(t, BAR, 0.4));
    } else if let Some(d) = busiest {
        page.line(180., 288., MIDDLE, &format!("{} in one day", stats::time(all.days[d])), Face::Strong, 23., rgb(CREAM, 1. - (fall * 4.).min(1.)), 320., ease(second, BEAT, 0.4));
    }
    page.stage(Eye::default(), vec![Item::Grain { time, much: 1. }]);
}

/// The top artist over the whole page, then seen through the name, then those who came after.
fn artist(page: &Page, t: f32, time: f32) {
    let recap = page.recap;
    let (one, cover, inks) = (&recap.all.artists[0], recap.artists[0], &recap.inks[5]);
    let mut out = Vec::new();
    // The lines of the name under each other, each as wide as the page lets it be.
    let set = |wide: f32, tall: f32, gap: f32| {
        let n = recap.name.len() as f32;
        let each: Vec<(usize, f32, f32)> = recap.name.iter().map(|l| { let (i, high) = page.word(l); let h = (wide * high).min(tall / n * 1.25); (i, (h / high).min(wide), h) }).collect();
        let all = each.iter().map(|e| e.2).sum::<f32>() + gap * (n - 1.);
        let k = (tall / all).min(1.);
        (each.into_iter().map(|(i, w, h)| (i, w * k, h * k)).collect::<Vec<_>>(), all * k, gap * k)
    };
    if t < BAR {
        let near = ease(t, 0., 2.6);
        let side = 660. * (1.16 - 0.14 * near);
        out.push(Item::Sheet(Sheet { fill: Fill::Cover(cover), at: [180. - 10. * t, 300., 60.], size: [side * 1.06; 2], lit: 0.94, blur: 10. * (1. - ease(t, 0., 0.3)), ..Default::default() }));
        out.push(shade(250., 0.9));
        let (each, tall, gap) = set(316., 250., 12.);
        let mut y = 566. - tall;
        for (n, (i, w, h)) in each.into_iter().enumerate() {
            let from = BEAT * (1. + n as f32 * 0.5);
            let s = ease(t, from, 0.28);
            if t > from { out.push(Item::Sheet(Sheet { fill: Fill::Words(i), at: [22. + w * 0.5 + 60. * (1. - s), y + h * 0.5, -20.], size: [w, h], blur: 14. * (1. - s), ..Default::default() }.tint(CREAM, s))); }
            y += h + gap;
        }
        out.push(flash(t, 0.22));
        page.stage(held(time, t, shake(t, 8.), 0.), out);
        page.line(24., 592., LEFT, if recap.so_far { "Your top artist so far" } else { "Your top artist" }, Face::Strong, 20., rgb(CREAM, 1.), 312., ease(t, 0.12, 0.4));
    } else if t < 2. * BAR {
        let u = t - BAR;
        // The name fills the page, and the cover lives in it.
        out.push(Item::Sheet(Sheet { size: [460., 800.], at: [180., 320., 60.], tint: [inks[2][0], inks[2][1], inks[2][2], 1.], foot: [inks[1][0], inks[1][1], inks[1][2], 1.], ..Default::default() }));
        let (each, tall, gap) = set(308., 470., 16.);
        // Lines are drawn higher than they are until they fill the page: posters do that.
        let pull = (470. / tall).clamp(1., 1.75);
        let (tall, gap) = (tall * pull, gap);
        let grow = 1. + 0.07 * u + 0.25 * (1. - ease(u, 0., 0.35));
        let top = 52. + (470. - tall) * 0.5;
        let mut y = top;
        for (i, w, h) in each {
            let h = h * pull;
            // The cover behind all lines is one square, a little larger than they are.
            let whole = (tall * 1.10).max(380.);
            let (dx, dy) = (0.03 * (u * 0.9).sin(), 0.02 * u);
            out.push(Item::Sheet(Sheet { fill: Fill::Window(cover, i), at: [180., 287. + (y + h * 0.5 - 287.) * grow, 0.], size: [w * grow, h * grow], blur: 10. * (1. - ease(u, 0., 0.25)), part: [0.5 - w / whole * 0.5 + dx, 0.5 + (y - top - tall * 0.5) / whole + 0.02 - dy, w / whole, h / whole], lit: 1.06, ..Default::default() }));
            y += h + gap;
        }
        out.push(flash(u, 0.4));
        page.stage(Eye { by: shake(u, 7.), roll: -0.045 + 0.012 * u }, out);
        let ink = if theme::luminance(rgb(inks[1], 1.)) > 0.22 { rgb(NIGHT, 1.) } else { rgb(CREAM, 1.) };
        page.line(24., 560., LEFT, &format!("{} together", stats::time(one.seconds)), Face::Strong, 27., ink, 312., ease(u, BEAT, 0.35));
        page.line(24., 594., LEFT, &stats::counted(one.plays as u64, "play", "plays"), Face::Strong, 19., ink, 312., ease(u, BEAT * 2., 0.35));
    } else {
        let u = t - 2. * BAR;
        out.push(Item::Back { scene: stage::Scene::Cover(cover), inks: *inks, time, lit: 0.50 });
        let rest: Vec<_> = recap.all.artists.iter().enumerate().skip(1).take(4).collect();
        for (n, (rank, a)) in rest.iter().enumerate() {
            let (i, tall) = page.word(&capitals(&a.name, 24));
            if i == usize::MAX { continue; }
            let s = ease(u, n as f32 * BEAT * 0.5, 0.4);
            if s <= 0. { continue; }
            // A long name is set smaller, so that all of it can be read at once.
            let high = (268. * tall).min(80.);
            let wide = high / tall;
            let picture = recap.artists.get(*rank).copied().unwrap_or(cover);
            let step = wide + high + 34.;
            let way = if n % 2 == 0 { -1. } else { 1. };
            // Each name runs by, over and over, every other one the other way. The first one in full light.
            let from = if way < 0. { 34. } else { 322. - wide } + way * 16. * u - way * 420. * (1. - s);
            let y = 176. + n as f32 * 104.;
            for k in -3..=3 {
                let x = from + k as f32 * step;
                if x > 420. || x + step < -60. { continue; }
                let main = k == 0;
                let colour = [inks[4], CREAM, inks[3], CREAM][n % 4];
                out.push(Item::Sheet(Sheet { fill: if main { Fill::Words(i) } else { Fill::Rim(i) }, at: [x + wide * 0.5, y, 0.], size: [wide, high], blur: 8. * (1. - s), ..Default::default() }.tint(colour, if main { s } else { 0.55 * s })));
                sleeve(&mut out, picture, [x + wide + 17. + high * 0.5, y, 0.], high, Turn::default(), 8. * (1. - s), s * if main { 1. } else { 0.5 }, [-9., 0.]);
            }
        }
        out.push(flash(u, 0.3));
        page.stage(Eye { by: shake(u, 5.), roll: -0.06 }, out);
        page.line(24., 40., LEFT, "Then came", Face::Strong, 25., rgb(CREAM, 1.), 312., ease(u, 0., 0.35));
    }
    page.stage(Eye::default(), vec![Item::Grain { time, much: 1. }]);
}

/// The songs, from the fifth to the first, each in the light of its own cover.
fn songs(page: &Page, t: f32, time: f32) {
    let recap = page.recap;
    let (rank, u) = ranked(t);
    let song = &recap.all.songs[rank];
    let inks = &recap.inks[rank];
    let (title, by) = (lyrics::clean(&song.track).0, presentation::artist(&song.track));
    let long = if rank == 0 { 2. * BAR } else { BAR };
    let way = if rank % 2 == 0 { 1. } else { -1. };
    let come = ease(u, 0., 0.55);
    let gone = if rank == 0 { 0. } else { leave(u, long - 0.20, 0.20) };
    let second = if rank == 0 { swing(u, BEAT * 1.5, 0.9) } else { 0. };
    let mut out = vec![Item::Back { scene: stage::Scene::Cover(rank), inks: *inks, time: time * 1.3, lit: if rank == 0 { 0.85 } else { 0.72 } + 0.08 * beat(u) }];
    // The rank, higher than the sleeve.
    let figure = (rank + 1).to_string();
    let (x, tall) = if rank == 0 { (180. - 100. * second, 460.) } else { (180. - way * 62., 430.) };
    let (_, high) = page.word(&figure);
    // The first one's plays take the place of its rank.
    let plays_from = if rank == 0 && song.plays > 1 { u - BAR } else { -1. };
    if plays_from >= 0. {
        let grown = (song.plays as f64 * ease(plays_from, 0., 0.8) as f64).round();
        page.number(&mut out, grown, &stats::count(song.plays as u64), Land { at: [180., 128., 150.], wide: 400., tall: 190., colour: inks[4], alpha: 1., t: plays_from });
        out.push(flash(plays_from, 0.35));
    } else { page.land(&mut out, &figure, Land { at: [x - way * 10. * u, if rank == 0 { 228. } else { 252. } - 40. * gone, 150.], wide: tall / high, tall, colour: inks[4], alpha: 1. - gone, t: u - 0.02 }); }
    let side = if rank == 0 { 240. } else { 226. };
    let at = [
        180. + way * 34. * (1. - second) - 26. * second + way * 620. * (1. - come) - way * 520. * gone,
        if rank == 0 { 372. } else { 344. } - 12. * (u * 0.9).sin() - 8. * second,
        -40. - 380. * (1. - come) - 240. * gone,
    ];
    let turn = Turn { yaw: way * (-0.22 + 0.10 * u.min(3.) + 1.5 * (1. - come)) * (1. - 0.5 * second) - way * gone, pitch: 0.06 * (u * 1.1).sin() + 0.05, roll: way * (0.05 - 0.02 * u.min(3.)) + 0.4 * way * (1. - come) };
    if rank == 0 && second > 0. {
        // The record comes out of it.
        let out_by = 104. * second;
        out.push(Item::Record(Record { at: stage::add(at, [out_by * turn.yaw.cos(), 0., 12. + out_by * 0.12]), radius: side * 0.475, turn, spin: u * 2.4, label: 0, inks: three(inks), light: u * 0.9, lit: 1.3, alpha: 1., blur: 0. }));
    }
    let blur = 9. * (1. - ease(u, 0., 0.35)) + 10. * gone;
    sleeve(&mut out, rank, at, side, turn, blur, 1., [-2.2 + 4.4 * ((u - 0.35) / 1.1).clamp(0., 1.), 0.55]);
    out.push(shade(430., 0.62));
    out.push(flash(u, if rank == 0 { 0.7 } else { 0.28 }));
    page.stage(held(time, 2.5 * u, shake(u - 0.06, if rank == 0 { 11. } else { 6. }), way * (0.02 - 0.012 * u)), out);
    let seen = 1. - gone;
    page.title(24., 535., &title, rgb(CREAM, seen), ease(u, 0.12, 0.35));
    page.line(24., 541., LEFT, &by, Face::Strong, 20., rgb(CREAM, 0.82 * seen), 312., ease(u, 0.20, 0.35));
    let plays = stats::counted(song.plays as u64, "play", "plays");
    let (words, from) = if rank == 0 { (if song.seconds >= 7200. { format!("{}, {} in all", if song.plays == 1 { "play" } else { "plays" }, stats::time((song.seconds / 3600.).round() * 3600.)) } else { plays }, BAR + 0.15) } else { (plays, 0.30) };
    page.line(24., 592., LEFT, &words, Face::Strong, 19., rgb(inks[4], seen), 312., ease(u, from, 0.35));
    page.stage(Eye::default(), vec![Item::Grain { time, much: 1. }]);
}

/// A day runs by until it is the hour with the most music.
fn hour(page: &Page, t: f32, time: f32) {
    let all = &page.recap.all;
    let peak = all.peak_hour().unwrap_or(0);
    let most = all.hours.iter().copied().fold(1., f64::max);
    // From the small hours through a whole day, so that every hour is seen.
    let end = peak as f32 + if peak < 9 { 24. } else { 0. };
    let now = 3. + (end + 0.45 - 3.) * swing(t, -0.35, BAR + 0.35);
    let there = t - BAR;
    let now = now + 0.10 * there.max(0.).min(4.);
    let mut out = vec![Item::Back { scene: stage::Scene::Sky(now), inks: page.recap.inks[0], time, lit: 1. }];
    // The hours as columns in front of the hills.
    let wide = 306. / 24.;
    for (h, much) in all.hours.iter().enumerate() {
        let passed = (now - h as f32).max(now - 24. - h as f32 + if peak < 9 && h <= peak { 0. } else { -99. });
        let s = ease(passed, 0., 1.4);
        let high = (4. + 104. * (much / most) as f32) * s * (1. + if h == peak { 0.10 * beat(t) } else { 0. });
        if s <= 0. { continue; }
        let main = h == peak && there > 0.;
        let alpha = if main { 1. } else if there > 0. { 0.42 } else { 0.72 };
        out.push(Item::Sheet(Sheet { at: [27. + wide * (h as f32 + 0.5), 566. - high * 0.5, 0.], size: [wide - 3.6, high.max(4.)], round: 2.5, ..Default::default() }.tint(CREAM, alpha)));
    }
    let shown = if there > -0.02 { peak } else { (now.max(0.) as usize) % 24 };
    let hit = if there > -0.02 { ease(there, 0., 0.35) } else { 1. };
    let (i, high) = page.word(&clock(shown));
    let tall = (312. * high).min(132.);
    let k = if there > -0.02 { 1.35 - 0.35 * hit } else { 1. };
    out.push(Item::Sheet(Sheet { fill: Fill::Words(i), at: [180., 190., -10.], size: [tall / high * k, tall * k], blur: if there > -0.02 { 9. * (1. - hit) } else { 1.6 * (1. - ((now.fract() - 0.5).abs() * 2.)).max(0.) }, ..Default::default() }.tint(CREAM, 1.)));
    out.push(flash(t, 0.35));
    if there > 0. { out.push(flash(there, 0.35)); }
    page.stage(Eye { by: stage::add(shake(there, 9.), [0., -6. * ease(there, 0., 3.), 0.]), roll: 0. }, out);
    page.line(180., 98., MIDDLE, "Your hour", Face::Strong, 25., rgb(CREAM, 1.), 312., ease(t, 0.1, 0.4));
    let part = all.hours[peak] / all.seconds.max(1.) * 100.;
    page.line(180., 286., MIDDLE, &format!("{part:.0}% of your music played then"), Face::Strong, 20., rgb(CREAM, 1.), 312., ease(there, BEAT, 0.4));
    for (h, words) in [(0, "12 am"), (6, "6 am"), (12, "12 pm"), (18, "6 pm")] { page.line(27. + wide * h as f32, 574., LEFT, words, Face::Strong, 13., rgb(CREAM, 0.9), 60., ease(t, 0.3, 0.4)); }
    page.stage(Eye::default(), vec![Item::Grain { time, much: 1. }]);
}

/// Everything that was played, on one wall.
fn wall(page: &Page, t: f32, time: f32) {
    let recap = page.recap;
    let all = &recap.all;
    let mut counts = vec![(all.songs.len() as u64, if all.songs.len() == 1 { "song" } else { "different songs" }), (all.artists.len() as u64, if all.artists.len() == 1 { "artist" } else { "different artists" })];
    counts.push(if all.streak() > 1 { (all.streak() as u64, "days in a row with music") } else { (all.plays as u64, if all.plays == 1 { "play" } else { "plays" }) });
    let n = ((t / BAR) as usize).min(2);
    let u = t - n as f32 * BAR;
    let covers: Vec<usize> = (0..recap.props.covers.len()).filter(|i| recap.props.covers[*i].is_some()).collect();
    let (value, words) = counts[n];
    // Every bar sees the wall from another side.
    let (yaw, pitch, roll) = [(0.55f32, 0.32, -0.20), (-0.60, 0.25, 0.22), (0.10, 0.95, 0.06)][n];
    let turn = Turn { yaw: yaw - 0.05 * u * yaw.signum(), pitch, roll };
    let (sy, cy) = turn.yaw.sin_cos();
    let (sp, cp) = turn.pitch.sin_cos();
    let (sr, cr) = turn.roll.sin_cos();
    let mut out = vec![Item::Back { scene: stage::Scene::Room, inks: recap.inks[1], time, lit: 0.3 }];
    let (side, gap) = (124., 9.);
    let run = (t * 46.) % (side + gap);
    let passed = (t * 46. / (side + gap)) as usize;
    let mut tiles = Vec::new();
    if !covers.is_empty() {
        for row in 0..11 { for column in 0..8 {
            let (x, y) = ((column as f32 - 3.5) * (side + gap), (row as f32 - 5.) * (side + gap) - run);
            // The same turn as of each sheet, for where it stands.
            let (x, y) = (x * cr - y * sr, x * sr + y * cr);
            let (x, z) = (x * cy, -x * sy);
            let at = [180. + x, 320. + y * cp + z * sp, 190. - y * sp + z * cp];
            let which = covers[((row + passed) * 13 + column * 7) % covers.len()];
            // A few light up on each beat.
            let k = ((row + passed) * 31 + column * 17 + (time / BEAT) as usize * 7) % 9;
            let lit = 0.66 + if k == 0 { 0.70 * beat(t) } else { 0. };
            let come = ease(t, ((column * 5 + row * 3) % 11) as f32 * 0.035, 0.4);
            if come > 0. && at[2] > -700. { tiles.push((at[2], Item::Sheet(Sheet { fill: Fill::Cover(which), at: stage::add(at, [0., 0., -260. * (1. - come)]), size: [side; 2], turn, round: 4., lit, blur: (at[2] - 190.).abs() * 0.006, ..Default::default() }.tint(CREAM, come)))); }
        } }
    }
    tiles.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.extend(tiles.into_iter().map(|t| t.1));
    out.push(Item::Sheet(Sheet { at: [180., 330., 0.], size: [300., 250.], blur: 110., ..Default::default() }.tint([0.; 3], 0.56)));
    page.number(&mut out, (value as f64 * ease(u, 0., 0.7) as f64).round(), &stats::count(value), Land { at: [180., 300., -30.], wide: 322., tall: 250., colour: [CREAM, recap.inks[1][4], recap.inks[2][4]][n], alpha: 1., t: u });
    out.push(flash(u, 0.35));
    page.stage(held(time, 4. * u, shake(u, 8.), 0.), out);
    let tall = { let digits = stats::count(value).len() as f32; (322. / (digits * 0.5)).min(250.) };
    page.line(180., 300. + tall * 0.5 + 34., MIDDLE, words, Face::Strong, 27., rgb(CREAM, 1.), 330., ease(u, BEAT * 0.5, 0.35));
    page.stage(Eye::default(), vec![Item::Grain { time, much: 1. }]);
}

/// The record of the year, and all that is on it: the page to keep.
fn last(page: &Page, t: f32, time: f32) {
    let recap = page.recap;
    let (all, inks) = (&recap.all, &recap.inks[0]);
    let come = ease(t, 0., 1.1);
    let mut out = vec![Item::Back { scene: stage::Scene::Folds, inks: *inks, time: time * 0.8, lit: 0.95 }];
    let at = [180., 196. + 70. * (1. - come), 30. - 420. * (1. - come)];
    let turn = Turn { pitch: 0.80 - 0.10 * (t * 0.45).cos() + 0.5 * (1. - come), yaw: 0.0, roll: 0. };
    let spin = 0.35 * t - 2.4 * (1. - come);
    out.push(Item::Sheet(Sheet { at: stage::add(at, [0., 44., 60.]), size: [310., 300.], round: 150., blur: 40., turn, ..Default::default() }.tint([0.; 3], 0.60)));
    out.push(Item::Record(Record { at, radius: 128., turn, spin: spin * 2.5, label: 0, inks: three(inks), light: 0.4 + t * 0.4, lit: 1.3, alpha: 1., blur: 0. }));
    out.push(Item::Beams(Beams { at, radius: 128., turn, spin, high: 66., thick: 0.62, inks: [inks[4], inks[3], inks[4]], shown: ease(t, 0.1, 2.4), mark: all.busiest().map(|d| (d, 0.6 * ease(t, 2., 0.5))), dim: 0.95, alpha: 1., jump: 0.16 * beat(t) * (1. - ease(t, 3. * BAR, BAR)), mirror: true }));
    out.push(shade(300., 0.80));
    let year = recap.year;
    page.number(&mut out, year as f64, &year.to_string(), Land { at: [180., 372., -30.], wide: 312., tall: 128., colour: CREAM, alpha: 1., t: t - BEAT });
    out.push(flash(t, 0.6));
    page.stage(held(time, 0., stage::add(shake(t, 9.), shake(t - BEAT - 0.05, 5.)), 0.), out);
    let (ink, quiet) = (rgb(CREAM, 1.), rgb(CREAM, 0.72));
    let list = |x: f32, title: &str, names: Vec<String>, from: f32| {
        page.line(x, 454., LEFT, title, Face::Plain, 13.5, quiet, 150., ease(t, from, 0.4));
        for (i, name) in names.iter().enumerate() { page.line(x, 474. + i as f32 * 20.5, LEFT, name, Face::Strong, 15.5, ink, 150., ease(t, from + 0.06 * (i + 1) as f32, 0.4)); }
    };
    list(24., "Top artists", all.artists.iter().take(5).map(|a| a.name.clone()).collect(), BEAT * 2.);
    list(188., "Top songs", all.songs.iter().take(5).map(|s| lyrics::clean(&s.track).0).collect(), BEAT * 3.);
    let shown = ease(t, BEAT * 4., 0.4);
    let mark = Rect::from_center_size(page.at(35., 608.), Vec2::splat(22. * page.u));
    page.p.image(page.art.logo.id(), mark, Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)), Color32::WHITE.gamma_multiply(shown));
    page.line(52., 608., Align2::LEFT_CENTER, "SkewPlay", Face::Strong, 15.5, ink, 120., shown);
    page.line(336., 608., Align2::RIGHT_CENTER, &format!("{}, {}", stats::time(if all.seconds >= 36000. { (all.seconds / 3600.).round() * 3600. } else { all.seconds }), stats::counted(all.plays as u64, "play", "plays")), Face::Strong, 15.5, ink, 180., shown);
    page.stage(Eye::default(), vec![Item::Grain { time, much: 0.8 }]);
}

/// The record of a month or a year for the stats page, with its hours in figures as large as the
/// page, and the sky at the hour of most music.
pub struct Hero { stage: Stage, inks: [V3; 5], props: Arc<Props>, value: f64, pub unit: &'static str, hour: Option<usize> }
/// The words of a `Hero`, in the order of its props: the figures, a comma, the hour.
const HERO: [&str; 11] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", ","];
impl Hero {
    /// Fetches the cover of the song heard most, so not for the UI thread.
    pub fn new(all: &Summary) -> Self {
        let cover = all.songs.first().and_then(|s| crate::cover_loader::load(&large(&s.track.image, 600))).map(|c| smaller(c, 600));
        let palette = cover.as_ref().and_then(palette);
        let mut words: Vec<Print> = HERO.iter().map(|w| Print::new(w, 420.)).collect();
        let hour = all.peak_hour();
        if let Some(h) = hour { words.push(Print::new(&clock(h), 260.)); }
        let props = Arc::new(Props { covers: vec![Some(cover.map_or_else(nothing, Arc::new))], words, days: heights(&all.days) });
        let (value, unit) = hours(all.seconds);
        Self { stage: Stage::new(props.clone()), inks: inks(palette.as_ref()), props, value, unit, hour }
    }
    fn word(&self, text: &str) -> (usize, f32) { let i = HERO.iter().position(|w| *w == text).unwrap_or(HERO.len()); self.props.words.get(i).map_or((usize::MAX, 1.), |w| (i, w.tall())) }
    /// Where the record lies on a page of this size, how large it is, and how it is turned.
    fn record(size: [f32; 2]) -> (V3, f32, Turn) {
        let radius = (size[0] * 0.25).clamp(120., 236.);
        ([size[0] - radius * if size[0] > 760. { 1.22 } else { 0.72 }, size[1] * 0.64, 30.], radius, Turn { pitch: 1.06, yaw: 0., roll: 0. })
    }
    /// How far the record has turned: the newest days end up at its left, nearest to the words.
    fn spin(t: f32) -> f32 { -0.55 - 1.3 * (1. - ease(t, 0., 1.6)) }
    /// How long its parts take to come.
    pub const COMES: f32 = 1.7;
    /// `t` seconds after it came. `over` is the day under the pointer. Returns how far its figures
    /// reach down.
    pub fn paint(&self, painter: &Painter, r: Rect, round: f32, t: f32, over: Option<usize>) -> f32 {
        let (size, inks) = ([r.width(), r.height()], &self.inks);
        let (at, radius, turn) = Self::record(size);
        let spin = Self::spin(t);
        let shown = ease(t, 0.1, 1.5);
        let few = self.props.days.len() < 40;
        let mut out = vec![Item::Back { scene: stage::Scene::Room, inks: *inks, time: 2., lit: 1.05 * ease(t, 0., 0.6).max(0.2) }];
        out.push(Item::Sheet(Sheet { at: stage::add(at, [0., 46., 30.]), size: [radius * 2.1; 2], round: radius, blur: 40., turn, ..Default::default() }.tint([0.; 3], 0.55)));
        out.push(Item::Record(Record { at, radius, turn, spin, label: 0, inks: three(inks), light: 0.9 + 0.8 * ease(t, 0., 1.6), lit: 1.25, alpha: 1., blur: 0. }));
        out.push(Item::Beams(Beams { at, radius, turn, spin, high: size[1] * 0.40, thick: if few { 2.6 } else { 0.95 }, inks: [inks[3], inks[2], inks[4]], shown, mark: over.map(|d| (d, 1.)), dim: if over.is_some() { 0.42 } else { 1. }, alpha: 0.95, jump: 0., mirror: true }));
        let words = stats::count(self.value.round() as u64);
        let (_, all) = widths(&|w| self.word(w), &words);
        let tall = (size[1] * 0.44).min(size[0] * 0.56 / all);
        let middle = 30. + tall * 0.5;
        number(&|w| self.word(w), &mut out, (self.value.round() * ease(t, 0., 1.3) as f64).round(), &words, Land { at: [30. + all * tall * 0.5, middle, 0.], wide: 9999., tall, colour: CREAM, alpha: 1., t: t + 0.06 });
        out.push(Item::Grain { time: 0., much: 0.3 });
        self.stage.paint_on(painter, r, stage::Page { size, round }, Eye::default(), out);
        middle + tall * 0.5
    }
    /// The day whose beam is under the pointer.
    pub fn day(&self, r: Rect, pointer: Pos2) -> Option<usize> {
        let page = stage::Page { size: [r.width(), r.height()], round: 0. };
        let (at, radius, turn) = Self::record(page.size);
        let n = self.props.days.len();
        let near = |d: usize| {
            let foot = turn.around(at, radius * 1.045, (d as f32 + 0.5) / n as f32 + Self::spin(99.) / TAU);
            let [x, y] = page.seen(foot);
            let (dx, up) = ((pointer.x - r.left() - x).abs(), y - (pointer.y - r.top()));
            let high = page.size[1] * 0.40 * self.props.days[d] + 10.;
            // Beside a beam counts more than above or below it.
            (dx < 14. && up > -14. && up < high + 14.).then(|| dx + (up - high).max(0.) + (-up).max(0.) * 0.5)
        };
        (0..n).filter_map(|d| near(d).map(|far| (d, far))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(d, _)| d)
    }
    /// The sky at the hour of most music, with that hour in it. Returns how far it reaches down.
    pub fn sky(&self, painter: &Painter, r: Rect, round: f32) -> f32 {
        let Some(hour) = self.hour else { return 0. };
        let (size, (i, high)) = ([r.width(), r.height()], self.word(""));
        let tall = (size[1] * 0.30).min((size[0] - 60.) * high);
        let y = 54. + tall * 0.5;
        self.stage.paint_on(painter, r, stage::Page { size, round }, Eye::default(), vec![
            Item::Back { scene: stage::Scene::Sky(hour as f32 + 0.5), inks: self.inks, time: 1., lit: 0.92 },
            Item::Sheet(Sheet { at: [size[0] * 0.5, size[1] * 0.75, 0.], size: [size[0], size[1] * 0.5], tint: [0.; 4], foot: [0., 0., 0., 0.55], ..Default::default() }),
            Item::Sheet(Sheet { fill: Fill::Words(i), at: [22. + tall / high * 0.5, y, 0.], size: [tall / high, tall], ..Default::default() }.tint(CREAM, 1.)),
            Item::Grain { time: 0., much: 0.3 },
        ]);
        y + tall * 0.5
    }
    /// A colour of the cover for what stands out on the page.
    pub fn light(&self) -> Color32 { rgb(self.inks[3], 1.) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_day_answers_to_the_pointer_on_its_beam() {
        let mut all = Summary { days: vec![600.; 31], seconds: 18_600., ..Default::default() };
        all.days[20] = 3600.;
        let hero = Hero::new(&all);
        let r = Rect::from_min_size(Pos2::new(40., 200.), Vec2::new(1000., 400.));
        let (at, radius, turn) = Hero::record([1000., 400.]);
        for d in 0..31 {
            let [x, y] = stage::Page { size: [1000., 400.], round: 0. }.seen(turn.around(at, radius * 1.045, (d as f32 + 0.5) / 31. + Hero::spin(99.) / TAU));
            assert_eq!(hero.day(r, r.min + Vec2::new(x, y - 2.)), Some(d));
        }
        assert_eq!(hero.day(r, r.min + Vec2::new(60., 60.)), None);
    }
    #[test]
    fn scenes_follow_each_other() {
        assert_eq!(SCENES.iter().sum::<u32>() as f32 * BAR, LENGTH);
        assert_eq!((scene(0.).0, scene(begins(1)).0, scene(LENGTH + 5.).0), (0, 1, 6));
        assert_eq!((jump(0.5, false), jump(begins(1) + 0.1, true), jump(begins(1) + 2., true), jump(LENGTH - 0.1, false)), (begins(1), 0., begins(1), LENGTH));
        for i in 1..SCENES.len() { assert_eq!(scene(jump(begins(i - 1), false)), (i, 0.)); }
        assert!((parts().map(|(_, long)| long).sum::<f32>() - 1.).abs() < 0.001);
    }
    #[test]
    fn every_cover_gives_five_colours_from_dark_to_light() {
        let p = |a: [f32; 3], b: [f32; 3]| Palette { primary: a, secondary: b, third: None };
        for palette in [None, Some(p([0.4; 3], [0.5; 3])), Some(p([0.9, 0.1, 0.1], [0.9, 0.12, 0.1])), Some(p([0.05, 0.1, 0.5], [0.95, 0.9, 0.1])), Some(p([0.; 3], [0.; 3]))] {
            let all = inks(palette.as_ref());
            let light = all.map(|c| theme::luminance(rgb(c, 1.)));
            // The last is for words on the dark, the first for what lies behind them.
            assert!(light[0] < 0.33 && light[4] > 0.55 && light[0] < light[1], "{palette:?} {light:?}", palette = palette.map(|p| (p.primary, p.secondary)));
        }
    }
    #[test]
    fn names_fill_their_lines() {
        for (name, set) in [("Ikigai", &["Ikigai"][..]), ("Lumen Park", &["Lumen", "Park"]), ("The Paper Tides", &["The Paper", "Tides"]), ("AC/DC", &["AC/DC"]), ("Beabadoobee", &["Beabadoobee"]), ("Red Hot Chili Peppers", &["Red Hot", "Chili", "Peppers"])] { assert_eq!(lines(name), set, "{name}"); }
        assert!(lines("And You Will Know Us by the Trail of Dead").len() <= 4);
        assert_eq!(capitals("Supercalifragilisticexpialidocious", 18), "SUPERCALIFRAGILIS…");
    }
    #[test]
    fn a_picture_is_taken_in_the_scene_that_is_on() {
        for (from, long) in parts() { for part in [0.01, 0.4, 0.7, 0.99] {
            let time = (from + long * part) * LENGTH;
            let recap = Recap { year: 2026, so_far: false, all: Summary::default(), props: Default::default(), words: HashMap::new(), artists: vec![], inks: vec![], name: vec![] };
            assert_eq!(scene(recap.best(time)).0, scene(time).0, "{time}");
        } }
    }
    #[test]
    fn the_tune_is_whole() {
        let tune = crate::tune::make(LENGTH);
        assert_eq!(tune.len(), (LENGTH * crate::video::RATE as f32) as usize * 2);
        let loud = (tune.iter().map(|s| s * s).sum::<f32>() / tune.len() as f32).sqrt();
        assert!(tune.iter().all(|s| s.abs() < 0.9) && (0.05..0.3).contains(&loud), "{loud}");
        assert!(tune[tune.len() - 20..].iter().all(|s| s.abs() < 0.01), "it ends quietly");
    }
}
