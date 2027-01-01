//! The yearly recap: a year of listening in seven scenes, as a tall film. The same drawing code
//! shows it in the window and makes the video (see `studio`), so it only depends on the time.
//!
//! The year is drawn as a record: every day is a groove that runs outwards from the middle, as
//! long as there was music that day.
use crate::palette::Palette;
use crate::stats::{self, Period, Summary};
use crate::theme;
use crate::{lyrics, presentation};
use eframe::egui::{self, Align2, Color32, ColorImage, FontFamily, FontId, Painter, Pos2, Rect, Stroke, TextureHandle, Vec2};
use std::{f32::consts::TAU, sync::Arc};

/// The tune has 100 beats a minute, and every scene begins with a bar.
const BEAT: f32 = 0.6;
const BAR: f32 = 4. * BEAT;
/// How many bars each scene lasts.
const SCENES: [u32; 7] = [1, 2, 2, 2, 2, 2, 3];
pub const LENGTH: f32 = 14. * BAR;
/// The moment that is saved as a picture: everything on the last scene is there.
pub const PICTURE: f32 = LENGTH - 0.1;
/// A year needs this many songs for the top five.
pub const LEAST: usize = 5;

pub struct Recap {
    pub year: i32,
    /// The year isn't over.
    so_far: bool,
    all: Summary,
    /// The covers of the five top songs, then of the top artist.
    covers: Vec<Option<Arc<ColorImage>>>,
    grounds: [Ground; 7],
}
/// What a scene is painted on, and with.
#[derive(Clone, Copy, Debug)]
struct Ground { back: Color32, ink: Color32, /** Grooves that are quiet, and lines. */ soft: Color32 }

fn ground(back: Color32) -> Ground {
    let ink = if theme::luminance(back) > 0.2 { Color32::from_rgb(17, 14, 20) } else { Color32::from_rgb(252, 250, 246) };
    Ground { back, ink, soft: theme::mix(back, ink, 0.24) }
}
/// A cover's colour as a flat poster colour.
fn poster(rgb: [f32; 3]) -> egui::ecolor::Hsva {
    let c = egui::ecolor::Hsva::from_srgb(rgb.map(|v| (v.clamp(0., 1.) * 255.) as u8));
    egui::ecolor::Hsva::new(c.h, if c.s < 0.15 { c.s } else { c.s.clamp(0.52, 0.84) }, c.v.clamp(0.52, 0.94), 1.)
}
/// The ground of each scene: colours of the year's covers, no two alike one after the other.
fn grounds(palettes: &[Palette]) -> [Ground; 7] {
    let night = ground(Color32::from_rgb(20, 17, 24));
    let own = [[0.98, 0.42, 0.26], [0.46, 0.30, 0.95], [0.98, 0.76, 0.22], [0.10, 0.62, 0.52], [0.95, 0.36, 0.56]];
    let wanted: Vec<[f32; 3]> = palettes.iter().flat_map(|p| [Some(p.primary), Some(p.secondary), p.third].into_iter().flatten()).collect();
    let mut out = [night; 7];
    let mut before: Option<egui::ecolor::Hsva> = None;
    for (i, place) in out.iter_mut().enumerate().take(6).skip(1) {
        let apart = |c: &egui::ecolor::Hsva| before.is_none_or(|b| { let d = (c.h - b.h).abs(); d.min(1. - d) > 0.09 || (c.v - b.v).abs() > 0.3 });
        // The scene's own song first, then any other.
        let colours = wanted.iter().cycle().skip((i - 1) * 3 % wanted.len().max(1)).take(wanted.len()).chain(&own[i - 1..]).chain(&own);
        let colour = colours.map(|c| poster(*c)).find(|c| c.s > 0.3 && apart(c)).unwrap_or(poster(own[i - 1]));
        before = Some(colour);
        *place = ground(Color32::from(colour));
    }
    out
}

impl Recap {
    /// Adds a year up and fetches its covers. Takes a moment, so not for the UI thread. `None`
    /// if there is too little to tell.
    pub fn make(year: i32) -> Option<Self> {
        let all = stats::add_up(&stats::read(year), Period { year, month: 0 });
        if all.songs.len() < LEAST || all.artists.is_empty() { return None; }
        let mut wanted: Vec<String> = all.songs.iter().take(5).map(|s| large(&s.track.image)).collect();
        wanted.push(large(&all.artists[0].image));
        let covers: Vec<Option<Arc<ColorImage>>> = std::thread::scope(|s| wanted.iter().map(|uri| s.spawn(move || crate::cover_loader::load(uri).map(Arc::new))).collect::<Vec<_>>().into_iter().map(|t| t.join().ok().flatten()).collect());
        let palettes: Vec<Palette> = covers.iter().flatten().filter_map(|c| {
            let pixels = c.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
            image::RgbImage::from_raw(c.size[0] as u32, c.size[1] as u32, pixels).map(|i| Palette::from_image(&image::DynamicImage::ImageRgb8(i)))
        }).collect();
        Some(Self { year, so_far: year == stats::today().0, grounds: grounds(&palettes), all, covers })
    }
    /// The colour that its words have at a moment.
    pub fn ink(&self, time: f32) -> Color32 { self.grounds[scene(time).0].ink }
    /// The colour behind what is shown at a moment, for around it.
    pub fn colour(&self, time: f32) -> Color32 { self.grounds[scene(time).0].back }
}
/// Google's covers come in the size that is asked for.
fn large(uri: &str) -> String { crate::SkewPlay::cover_url(&crate::model::Track { image: uri.to_owned(), ..Default::default() }, 768.) }

/// The pictures of a recap as textures of one egui context.
pub struct Art { covers: Vec<Option<TextureHandle>>, logo: TextureHandle }
impl Art {
    pub fn new(ctx: &egui::Context, recap: &Recap) -> Self {
        let covers = recap.covers.iter().enumerate().map(|(i, c)| c.as_ref().map(|c| ctx.load_texture(format!("recap-{i}"), c.clone(), egui::TextureOptions::LINEAR))).collect();
        Self { covers, logo: crate::brand::texture(ctx) }
    }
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
fn hour_name(hour: usize) -> String { match hour { 0 => "midnight".into(), 12 => "noon".into(), h if h < 12 => format!("{h} am"), h => format!("{} pm", h - 12) } }

/// Paints with measures of a page 360 wide and 640 tall, wherever it is and however large.
struct Page<'a> { p: Painter, r: Rect, u: f32, recap: &'a Recap, art: &'a Art, g: Ground }
#[derive(Clone, Copy)]
enum Face { Plain, Strong, Poster }

impl Page<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 { self.r.min + Vec2::new(x, y) * self.u }
    fn font(&self, face: Face, size: f32) -> FontId {
        let family = match face { Face::Plain => FontFamily::Proportional, Face::Strong => theme::strong(), Face::Poster => FontFamily::Name("future".into()) };
        FontId::new(size * self.u, family)
    }
    /// One line that ends in dots where it gets too long. `shown` from 0 to 1 is how far it is there:
    /// it comes up into its place.
    #[allow(clippy::too_many_arguments)]
    fn line(&self, x: f32, y: f32, align: Align2, words: &str, face: Face, size: f32, colour: Color32, width: f32, shown: f32) {
        if shown <= 0. { return; }
        theme::paint_line(&self.p, self.at(x, y + 14. * (1. - shown)), align, words, self.font(face, size), colour.gamma_multiply(shown.min(1.)), width * self.u);
    }
    /// A name as large as it fits, in up to two lines, with its foot at `y`.
    fn name(&self, x: f32, y: f32, words: &str, size: f32, width: f32, shown: f32) {
        if shown <= 0. { return; }
        let wide = self.p.layout_no_wrap(words.to_owned(), self.font(Face::Strong, size), self.g.ink).size().x / self.u;
        if wide <= width || crate::script::needs(words) { return self.line(x, y, Align2::LEFT_BOTTOM, words, Face::Strong, size * (width / wide).clamp(0.45, 1.), self.g.ink, width, shown); }
        // The longest word has to fit.
        let word = words.split_whitespace().map(|w| self.p.layout_no_wrap(w.to_owned(), self.font(Face::Strong, size), self.g.ink).size().x / self.u).fold(0., f32::max);
        let size = size * (width / word.max(1.)).min((1.85 * width / wide).max(0.5)).min(0.86);
        let mut job = egui::text::LayoutJob::simple(words.to_owned(), self.font(Face::Strong, size), self.g.ink.gamma_multiply(shown), width * self.u);
        job.wrap.max_rows = 2;
        for s in &mut job.sections { s.format.line_height = Some(size * 1.06 * self.u); }
        let galley = self.p.layout_job(job);
        self.p.galley(self.at(x, y + 14. * (1. - shown)) - Vec2::new(0., galley.size().y), galley, self.g.ink);
    }
    /// A cover, square, its part around the middle as large as `near` says.
    fn cover(&self, which: usize, x: f32, y: f32, side: f32, round: f32, near: f32, shown: f32) {
        if shown <= 0. { return; }
        let r = Rect::from_min_size(self.at(x, y), Vec2::splat(side * self.u));
        let Some(texture) = self.art.covers.get(which).and_then(Option::as_ref) else {
            self.p.rect_filled(r, round * self.u, self.g.soft.gamma_multiply(shown));
            crate::icons::paint(&self.p, Rect::from_center_size(r.center(), r.size() * 0.3), crate::icons::Icon::Music, self.g.ink.gamma_multiply(shown));
            return;
        };
        let uv = Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::splat(1. / near.max(1.)));
        self.p.add(egui::epaint::RectShape::filled(r, round * self.u, Color32::WHITE.gamma_multiply(shown)).with_texture(texture.id(), uv));
    }
    /// Grooves around a middle, one for each of `values`, which are parts of the longest. They
    /// come clockwise from the top; `marked` stands out.
    #[allow(clippy::too_many_arguments)]
    fn record(&self, x: f32, y: f32, inner: f32, outer: f32, values: &[f32], thick: f32, marked: Option<usize>, shown: f32) {
        let middle = self.at(x, y);
        let n = values.len().max(1) as f32;
        for (i, value) in values.iter().enumerate() {
            let t = ease(shown * 1.25, i as f32 / n, 0.25);
            if t <= 0. { continue; }
            let angle = (i as f32 + 0.5) / n * TAU;
            let way = Vec2::new(angle.sin(), -angle.cos());
            let quiet = *value <= 0.;
            let long = (if quiet { 2.5 } else { 5. + (outer - inner - 5.) * value }) * t;
            let colour = if quiet || marked.is_some_and(|m| m != i) { theme::mix(self.g.soft, self.g.ink, if quiet { 0. } else { 0.42 }) } else { self.g.ink };
            self.p.line_segment([middle + way * inner * self.u, middle + way * (inner + long) * self.u], Stroke::new(thick * self.u, colour));
        }
    }
}

/// Paints the recap as it is `time` seconds in, on all of `r`, which is 9 wide to 16 tall.
pub fn paint(painter: &Painter, r: Rect, recap: &Recap, art: &Art, time: f32) {
    let (now, into) = scene(time);
    let page = |g: Ground| Page { p: painter.with_clip_rect(painter.clip_rect().intersect(r)), r, u: r.width() / 360., recap, art, g };
    // The next scene opens like an iris over the last one.
    let open = if now == 0 { 1. } else { ((into / 0.55).clamp(0., 1.) * std::f32::consts::FRAC_PI_2).sin() };
    let g = recap.grounds[now];
    if open < 1. {
        let before = page(recap.grounds[now - 1]);
        before.p.rect_filled(r, 0., before.g.back);
        draw(&before, now - 1, SCENES[now - 1] as f32 * BAR + into);
        before.p.circle_filled(before.at(180., 300.), 372. * open * before.u, g.back);
    }
    let page = page(g);
    if open >= 1. { page.p.rect_filled(r, 0., g.back); }
    draw(&page, now, into - if now == 0 { 0. } else { 0.3 });
}

fn draw(page: &Page, scene: usize, t: f32) {
    if t <= 0. && scene > 0 { return; }
    let all = &page.recap.all;
    let (ink, quiet) = (page.g.ink, page.g.ink.gamma_multiply(0.74));
    let left = Align2::LEFT_TOP;
    match scene {
        // The year, as large as the page.
        0 => {
            let days: Vec<f32> = vec![1.; 120];
            page.record(180., 300., 214., 214. + 90. * ease(t, 0., 1.6), &days, 1.6, None, ease(t, 0., 2.2) * 1.01);
            let year = page.recap.year.to_string();
            let (a, b) = year.split_at(year.len().saturating_sub(2));
            page.line(180., 196., Align2::CENTER_CENTER, a, Face::Poster, 158., ink, 400., ease(t, 0.1, 0.7));
            page.line(180., 342., Align2::CENTER_CENTER, b, Face::Poster, 158., ink, 400., ease(t, 0.1 + BEAT * 0.5, 0.7));
            page.line(180., 458., Align2::CENTER_CENTER, if page.recap.so_far { "Your year in music, so far" } else { "Your year in music" }, Face::Strong, 22., ink, 320., ease(t, BEAT * 1.5, 0.6));
        }
        // How long, and on which days.
        1 => {
            let most = all.days.iter().copied().fold(1., f64::max);
            let days: Vec<f32> = all.days.iter().map(|d| (d / most) as f32).collect();
            let busiest = all.busiest();
            let drawn = ((t / (BAR * 0.9)).clamp(0., 1.) * std::f32::consts::FRAC_PI_2).sin();
            page.record(180., 262., 88., 142., &days, 1.15, busiest.filter(|_| t > BAR), drawn);
            for m in 0..12 {
                let angle = (m as f32 + 0.5) / 12. * TAU;
                let at = (180. + 158. * angle.sin(), 262. - 158. * angle.cos());
                page.line(at.0, at.1, Align2::CENTER_CENTER, &stats::MONTHS[m][..1], Face::Strong, 11., quiet, 20., ease(drawn, m as f32 / 12., 0.1));
            }
            let (value, unit) = if all.seconds >= 7200. { (all.seconds / 3600., "hours") } else { (all.seconds / 60., "minutes") };
            let number = stats::count((value * drawn as f64).round() as u64);
            page.line(180., 254., Align2::CENTER_CENTER, &number, Face::Poster, if stats::count(value as u64).len() > 4 { 34. } else { 46. }, ink, 176., 1.);
            page.line(180., 292., Align2::CENTER_CENTER, unit, Face::Strong, 17., ink, 150., 1.);
            page.line(28., 462., left, &format!("Music on {}", stats::counted(all.active() as u64, "day", "days")), Face::Strong, 23., ink, 304., ease(t, BEAT * 2., 0.6));
            if let Some(d) = busiest {
                let (first, _) = Period { year: page.recap.year, month: 0 }.days();
                let (_, month, day) = stats::date(first + d as i64);
                page.line(28., 500., left, &format!("Most of all on {day} {}:", stats::MONTHS[month as usize - 1]), Face::Plain, 17., ink, 304., ease(t, BAR, 0.6));
                page.line(28., 523., left, &stats::time(all.days[d]), Face::Plain, 17., ink, 304., ease(t, BAR, 0.6));
            }
        }
        // The artist.
        2 => {
            let artist = &all.artists[0];
            page.cover(5, 0., 0., 360., 0., 1.02 + 0.02 * t, ease(t, 0., 0.5));
            page.line(28., 384., left, "Your top artist", Face::Strong, 17., ink, 304., ease(t, 0.15, 0.6));
            page.name(28., 500., &artist.name, 62., 304., ease(t, BEAT * 0.5, 0.6));
            page.line(28., 512., left, &format!("{} together", stats::time(artist.seconds)), Face::Strong, 19., ink, 304., ease(t, BEAT * 2., 0.6));
            let others: Vec<&str> = all.artists.iter().skip(1).take(3).map(|a| a.name.as_str()).collect();
            if !others.is_empty() {
                page.line(28., 556., left, "Then came", Face::Plain, 15., quiet, 304., ease(t, BAR, 0.6));
                page.line(28., 576., left, &others.join(", "), Face::Strong, 15., ink, 304., ease(t, BAR, 0.6));
            }
        }
        // The songs, from the fifth to the first.
        3 => {
            page.line(28., 48., left, "Your top songs", Face::Strong, 23., ink, 304., ease(t, 0., 0.6));
            for (i, song) in all.songs.iter().take(5).enumerate() {
                let shown = ease(t, 0.15 + (4 - i) as f32 * BEAT, 0.55);
                let (title, artist) = (lyrics::clean(&song.track).0, presentation::artist(&song.track));
                if i == 0 {
                    page.cover(0, 28., 96. + 20. * (1. - shown), 188., 14., 1., shown);
                    page.line(332., 90., Align2::RIGHT_TOP, "1", Face::Poster, 92., ink, 120., shown);
                    page.line(28., 300., left, &title, Face::Strong, 25., ink, 304., shown);
                    page.line(28., 331., left, &artist, Face::Plain, 16., ink, 304., shown);
                    page.line(332., 262., Align2::RIGHT_TOP, &stats::counted(song.plays as u64, "play", "plays"), Face::Strong, 15., ink, 110., shown);
                } else {
                    let y = 372. + (i - 1) as f32 * 58.;
                    page.line(39., y + 23., Align2::CENTER_CENTER, &(i + 1).to_string(), Face::Poster, 19., ink, 30., shown);
                    page.cover(i, 62., y, 46., 8., 1., shown);
                    page.line(120., y + 23., Align2::LEFT_BOTTOM, &title, Face::Strong, 16., ink, 212., shown);
                    page.line(120., y + 25., left, &artist, Face::Plain, 14., quiet, 212., shown);
                }
            }
        }
        // The hour: the record as the face of a clock with 24 hours.
        4 => {
            let most = all.hours.iter().copied().fold(1., f64::max);
            let hours: Vec<f32> = all.hours.iter().map(|h| (h / most) as f32).collect();
            let peak = all.peak_hour().unwrap_or(0);
            page.record(180., 262., 74., 138., &hours, 11., Some(peak).filter(|_| t > BEAT * 3.), ease(t, 0., 1.8));
            for (i, words) in ["12 am", "6 am", "12 pm", "6 pm"].iter().enumerate() {
                let angle = i as f32 / 4. * TAU;
                page.line(180. + 158. * angle.sin(), 262. - 154. * angle.cos(), Align2::CENTER_CENTER, words, Face::Strong, 11., quiet, 50., ease(t, 0.2, 0.6));
            }
            page.line(28., 462., left, "Your hour is", Face::Strong, 23., ink, 304., ease(t, BEAT * 2., 0.6));
            page.line(26., 490., left, &hour_name(peak), Face::Poster, 48., ink, 308., ease(t, BEAT * 3., 0.6));
            let part = all.hours[peak] / all.seconds.max(1.) * 100.;
            page.line(28., 560., left, &format!("{part:.0}% of your music played then"), Face::Plain, 17., ink, 304., ease(t, BAR, 0.6));
        }
        // How much of everything.
        5 => {
            let mut rows = vec![(all.plays as u64, "plays"), (all.songs.len() as u64, "different songs"), (all.artists.len() as u64, "different artists")];
            if all.streak() > 1 { rows.push((all.streak() as u64, "days in a row with music")); }
            let step = 480. / rows.len() as f32;
            for (i, (n, words)) in rows.iter().enumerate() {
                let (y, from) = (72. + step * i as f32, i as f32 * BEAT);
                let grown = (*n as f64 * ease(t, from, 1.1) as f64).round() as u64;
                page.line(26., y, left, &stats::count(grown), Face::Poster, 58., ink, 308., ease(t, from, 0.5));
                page.line(28., y + 68., left, words, Face::Strong, 19., ink, 304., ease(t, from, 0.5));
            }
        }
        // All of it on one page, to keep.
        _ => {
            let side = 360. / 5.;
            for i in 0..5 { let shown = ease(t, i as f32 * 0.07, 0.5); page.cover(i, i as f32 * side, -side * (1. - shown), side + 0.5, 0., 1., shown); }
            page.line(26., 92., left, &page.recap.year.to_string(), Face::Poster, 66., ink, 310., ease(t, 0.2, 0.6));
            let head = |x: f32, y: f32, value: &str, label: &str, from: f32| {
                page.line(x, y, left, value, Face::Strong, 25., ink, 148., ease(t, from, 0.6));
                page.line(x, y + 31., left, label, Face::Plain, 14., quiet, 148., ease(t, from, 0.6));
            };
            head(28., 186., &stats::time(all.seconds), if page.recap.so_far { "listened so far" } else { "listened" }, BEAT);
            head(192., 186., &stats::count(all.plays as u64), "plays", BEAT);
            page.p.hline(page.at(28., 0.).x..=page.at(332., 0.).x, page.at(0., 254.).y, Stroke::new(page.u, page.g.soft.gamma_multiply(ease(t, BEAT, 0.6))));
            let list = |x: f32, title: &str, names: Vec<String>, from: f32| {
                page.line(x, 272., left, title, Face::Plain, 14., quiet, 148., ease(t, from, 0.6));
                for (i, name) in names.iter().enumerate() {
                    let shown = ease(t, from + 0.1 + i as f32 * 0.08, 0.6);
                    page.line(x, 300. + i as f32 * 45., left, &(i + 1).to_string(), Face::Strong, 13., quiet, 20., shown);
                    page.line(x, 315. + i as f32 * 45., left, name, Face::Strong, 15., ink, 142., shown);
                }
            };
            list(28., "Top artists", all.artists.iter().take(5).map(|a| a.name.clone()).collect(), BEAT * 2.);
            list(192., "Top songs", all.songs.iter().take(5).map(|s| lyrics::clean(&s.track).0).collect(), BEAT * 3.);
            let shown = ease(t, BEAT * 4., 0.6);
            let mark = Rect::from_center_size(page.at(41., 594.), Vec2::splat(26. * page.u));
            page.p.image(page.art.logo.id(), mark, Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)), Color32::WHITE.gamma_multiply(shown));
            page.line(62., 594., Align2::LEFT_CENTER, "SkewPlay", Face::Strong, 17., ink, 200., shown);
        }
    }
}

/// The music of the video, left and right in turn: soft chords, a plucked tune that echoes, and
/// drums from the second scene on. It is SkewPlay's own, so the video can be shared anywhere.
pub fn tune() -> Vec<f32> {
    const RATE: f32 = crate::video::RATE as f32;
    let length = (LENGTH * RATE) as usize;
    let (mut dry, mut wet, mut drums) = (vec![[0f32; 2]; length], vec![[0f32; 2]; length], vec![0f32; length]);
    let pitch = |note: i32| 440. * ((note - 69) as f32 / 12.).exp2();
    let at = |bar: u32, beat: f32| ((bar as f32 * BAR + beat * BEAT) * RATE) as usize;
    // D minor 9, G 13, C major 7, A minor 7: bass, then four voices.
    let chords = [[38, 53, 57, 60, 64], [43, 53, 57, 59, 64], [36, 52, 55, 59, 64], [45, 52, 55, 60, 64]];
    let bars = LENGTH as f64 / BAR as f64;
    let bars = bars.round() as u32;
    let mut noise = 0x2545_F491u32;
    for bar in 0..bars {
        let last = bar + 1 == bars;
        // It comes home at the end.
        let chord = if last { chords[2] } else { chords[bar as usize % 4] };
        let start = at(bar, 0.);
        let long = if last { length - start } else { ((BAR + 0.5) * RATE) as usize };
        for (v, note) in chord[1..].iter().enumerate() {
            for (side, off) in [(0, -0.0017), (1, 0.0019)] {
                let step = pitch(*note) * (1. + off) / RATE;
                for i in 0..long.min(length - start) {
                    let s = i as f32 / RATE;
                    let level = (s / 0.35).min(1.) * ((long - i) as f32 / RATE / if last { 1.6 } else { 0.5 }).min(1.);
                    let a = (i as f32 * step).fract() * TAU;
                    let bright = 0.5 + 0.2 * (s * 1.3 + v as f32).sin();
                    dry[start + i][side] += 0.045 * level * (a.sin() + 0.35 * bright * (2. * a).sin() + 0.16 * bright * (3. * a).sin());
                }
            }
        }
        if bar > 0 {
            for (beat, strong, held) in [(0., 1., 1.4), (1.5, 0.7, 0.45), (2.5, 0.8, 1.2)] {
                if last && beat > 0. { continue; }
                let (start, step) = (at(bar, beat), pitch(chord[0]) / RATE);
                let long = ((held * BEAT + if last { 1.5 } else { 0. }) * RATE) as usize;
                for i in 0..long.min(length - start) {
                    let level = (i as f32 / RATE / 0.008).min(1.) * ((long - i) as f32 / RATE / 0.06).min(1.) * (-(i as f32) / RATE * 1.1).exp();
                    let a = (i as f32 * step).fract() * TAU;
                    let v = 0.2 * strong * level * (a.sin() + 0.25 * (2. * a).sin());
                    dry[start + i][0] += v;
                    dry[start + i][1] += v;
                }
            }
        }
        // The plucked tune walks through the chord in eighths.
        let walk: [Option<usize>; 8] = match bar % 2 { 0 => [Some(1), None, Some(3), Some(4), None, Some(2), Some(3), None], _ => [Some(4), None, Some(3), None, Some(2), Some(3), None, Some(1)] };
        for (i, voice) in walk.iter().enumerate() {
            let Some(voice) = voice.filter(|_| !last || i == 0) else { continue };
            let (start, hertz) = (at(bar, i as f32 * 0.5), pitch(chord[voice] + 12));
            let pan = 0.5 + 0.28 * if i % 2 == 0 { -1. } else { 1. };
            for n in 0..((1.1 * RATE) as usize).min(length - start) {
                let s = n as f32 / RATE;
                let a = (n as f32 * hertz / RATE).fract() * TAU;
                let v = 0.15 * (s / 0.003).min(1.) * (-s * 5.).exp() * (1.1 - s).clamp(0., 0.1) * 10. * (a + 1.6 * (-s * 16.).exp() * (2. * a).sin()).sin();
                wet[start + n][0] += v * (1. - pan);
                wet[start + n][1] += v * pan;
            }
        }
        if bar == 0 || last { continue; }
        for beat in 0..4 {
            if beat % 2 == 0 {
                let start = at(bar, beat as f32);
                for n in 0..(0.32 * RATE) as usize {
                    let s = n as f32 / RATE;
                    // Its pitch falls from 130 to 46 Hz.
                    let a = TAU * (46. * s + 84. / 32. * (1. - (-s * 32.).exp()));
                    drums[start + n] += 0.5 * (-s * 11.).exp() * ((0.32 - s) / 0.05).min(1.) * a.sin();
                }
            }
            for (off, level, fall, long) in [(0.5, 0.05, 70., 0.08), (0., if beat % 2 == 1 { 0.16 } else { 0.0 }, 24., 0.2)] {
                let start = at(bar, beat as f32 + off);
                let mut before = 0.;
                for n in 0..(long * RATE) as usize {
                    if start + n >= length { break; }
                    noise ^= noise << 13; noise ^= noise >> 17; noise ^= noise << 5;
                    let v = noise as f32 / u32::MAX as f32 * 2. - 1.;
                    drums[start + n] += level * (-(n as f32) / RATE * fall).exp() * (v - before) * 0.6;
                    before = v;
                }
            }
        }
    }
    // The echo goes from side to side, three eighths apart.
    let back = (1.5 * BEAT * 0.5 * RATE) as usize;
    for i in back..length { let b = wet[i - back]; wet[i][0] += 0.38 * b[1]; wet[i][1] += 0.38 * b[0]; }
    let fade = |i: usize| ((length - i) as f32 / RATE / 1.2).min(1.);
    (0..length).flat_map(|i| [0, 1].map(|s| ((dry[i][s] + wet[i][s] + drums[i]) * 1.35).tanh() * 0.82 * fade(i))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scenes_follow_each_other() {
        assert_eq!(SCENES.iter().sum::<u32>() as f32 * BAR, LENGTH);
        assert_eq!((scene(0.).0, scene(BAR).0, scene(LENGTH + 5.).0), (0, 1, 6));
        assert_eq!((jump(0.5, false), jump(BAR + 0.1, true), jump(BAR + 2., true), jump(LENGTH - 0.1, false)), (BAR, 0., BAR, LENGTH));
        for i in 1..SCENES.len() { assert_eq!(scene(jump(begins(i - 1), false)), (i, 0.)); }
        assert!((parts().map(|(_, long)| long).sum::<f32>() - 1.).abs() < 0.001);
    }
    #[test]
    fn words_can_be_read_on_every_ground() {
        let p = |c: [f32; 3]| Palette { primary: c, secondary: c, third: None };
        for palettes in [vec![], vec![p([0.4, 0.4, 0.4]); 5], vec![p([0.9, 0.1, 0.1]); 5], vec![p([0.95, 0.9, 0.1]), p([0.05, 0.1, 0.5]), p([0.1, 0.6, 0.55])]] {
            let all = grounds(&palettes);
            for g in all {
                let (a, b) = (theme::luminance(g.back) + 0.05, theme::luminance(g.ink) + 0.05);
                assert!(a.max(b) / a.min(b) >= 4.5, "{g:?}");
            }
            assert!(all.windows(2).take(5).all(|w| w[0].back != w[1].back), "{all:?}");
        }
    }
    #[test]
    fn the_tune_is_whole() {
        let tune = tune();
        assert_eq!(tune.len(), (LENGTH * crate::video::RATE as f32) as usize * 2);
        let loud = (tune.iter().map(|s| s * s).sum::<f32>() / tune.len() as f32).sqrt();
        assert!(tune.iter().all(|s| s.abs() < 0.9) && (0.05..0.3).contains(&loud), "{loud}");
        assert!(tune[tune.len() - 20..].iter().all(|s| s.abs() < 0.01), "it ends quietly");
    }
}
