//! Moving lyrics: the line being sung fills the space as type, one style at a time.
//!
//! - Clusters: the words lock together into one block, each row set to the block's full width.
//! - Grid: rows of the line slide past each other behind it.
//! - Stretch: rows fill the height, and the one being sung grows while the others give way.
//! - Layers: a few words at a time, huge, with echoes in the cover's colour behind them.
//!
//! Every frame is worked out from the song's position alone, so jumping, pausing and changing
//! speed need no special care. With Animations off each line simply appears, whole and still.
use super::float_lyrics::sung_for;
use crate::theme::{self, color};
use crate::{lyrics, Nigtube};
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Shape, Vec2};
use std::sync::Arc;

/// How lyrics are shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Style { Thread, Floating, Clusters, Grid, Stretch, Layers }

impl Style {
    pub const ALL: [Self; 6] = [Self::Thread, Self::Floating, Self::Clusters, Self::Grid, Self::Stretch, Self::Layers];
    pub fn name(self) -> &'static str {
        match self {
            Self::Thread => "Text thread", Self::Floating => "Floating lines", Self::Clusters => "Word clusters",
            Self::Grid => "Moving grid", Self::Stretch => "Stretchy type", Self::Layers => "Layered letters",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Thread => "thread", Self::Floating => "floating", Self::Clusters => "clusters",
            Self::Grid => "grid", Self::Stretch => "stretch", Self::Layers => "layers",
        }
    }
    pub fn from_key(key: &str) -> Option<Self> { Self::ALL.into_iter().find(|s| s.key() == key) }
    /// Drawn by this file, rather than as a list of lines.
    pub fn moves(self) -> bool { !matches!(self, Self::Thread | Self::Floating) }
}

/// Seconds a word takes to arrive, and the last line to leave.
const ARRIVE: f64 = 0.28;
const LEAVE: f64 = 0.24;

/// The parts of a line that move on their own: its words, or a few characters at a time in
/// writing without spaces.
pub(crate) fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in line.split_whitespace() {
        let letters: Vec<char> = word.chars().collect();
        let unspaced = |c: &char| matches!(*c as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0x0E00..=0x0E7F);
        if letters.len() > 5 && letters.iter().filter(|c| unspaced(c)).count() * 2 > letters.len() {
            out.extend(letters.chunks(4).map(|c| c.iter().collect::<String>()));
        } else { out.push(word.to_owned()); }
    }
    out
}

/// Where in the line, from 0 to 1, each word starts, by the letters before it.
pub(crate) fn starts(words: &[String]) -> Vec<f32> {
    let total = words.iter().map(|w| w.chars().count() + 1).sum::<usize>().max(1) as f32;
    let mut before = 0;
    words.iter().map(|w| { let at = before as f32 / total; before += w.chars().count() + 1; at }).collect()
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

/// Eased 0 to 1 that runs a little past the end and settles, so a word lands with some life.
fn land(t: f32) -> f32 {
    let t = t.clamp(0., 1.) - 1.;
    1. + 2.2 * t * t * t + 1.2 * t * t
}
fn smooth(t: f32) -> f32 { let t = t.clamp(0., 1.); t * t * (3. - 2. * t) }

/// One word (or line) laid out, ready to be drawn at any size.
struct Ink { galley: Arc<egui::Galley>, size: Vec2 }

/// Draws `ink` with every point moved by `place`. Text drawn this way can be scaled and
/// stretched each frame without new letters being added to the font texture for each size.
fn paint(painter: &egui::Painter, ink: &Ink, tint: Color32, place: impl Fn(Pos2) -> Pos2) {
    if tint.a() == 0 { return; }
    let [w, h] = painter.ctx().fonts(|f| f.font_image_size());
    let scale = Vec2::new(1. / w as f32, 1. / h as f32);
    let mut mesh = Mesh::default();
    for row in &ink.galley.rows {
        let from = mesh.vertices.len() as u32;
        mesh.indices.extend(row.visuals.mesh.indices.iter().map(|i| i + from));
        mesh.vertices.extend(row.visuals.mesh.vertices.iter().map(|v| egui::epaint::Vertex {
            pos: place(v.pos + row.pos.to_vec2()), uv: (v.uv.to_vec2() * scale).to_pos2(), color: tint,
        }));
    }
    painter.add(Shape::mesh(mesh));
}

/// Draws `ink` stretched to fill `rect`, grown by `grow` around its centre.
fn fill(painter: &egui::Painter, ink: &Ink, rect: Rect, grow: f32, tint: Color32) {
    let k = rect.size() / ink.size.max(Vec2::splat(1.));
    let centre = rect.center();
    paint(painter, ink, tint, |p| centre + (rect.min + p.to_vec2() * k - centre) * grow);
}

/// A line set as a block: each row's words, and where each word sits.
struct Block { rects: Vec<Rect>, rows: Vec<usize> }

/// Sets words of the given sizes as rows that each fill `area`'s width, choosing the number of
/// rows that makes the letters largest while the block still fits its height.
fn block(sizes: &[Vec2], space: f32, area: Rect, most_rows: usize) -> Block {
    let mut best: Option<(f32, Block)> = None;
    let widths: Vec<f32> = sizes.iter().map(|s| s.x + space).collect();
    for rows in 1..=most_rows.min(sizes.len()).max(1) {
        let ends = split(&widths, rows);
        let mut from = 0;
        let mut set = Vec::new();
        for &end in &ends {
            let run = widths[from..end].iter().sum::<f32>() - space;
            // A short row stops growing here, so one small word can't take the whole screen.
            let k = (area.width() / run.max(1.)).min(area.height() * 0.42 / sizes[from].y.max(1.));
            set.push((from, end, k));
            from = end;
        }
        // Letters have room above and below them in the font; rows sit closer than that.
        let tight = 0.80;
        let height: f32 = set.iter().map(|&(f, _, k)| sizes[f].y * k * tight).sum();
        let fit = (area.height() / height.max(1.)).min(1.);
        let smallest = set.iter().map(|s| s.2).fold(f32::MAX, f32::min) * fit;
        let covered: f32 = smallest + height * fit / area.height() * 0.15;
        if best.as_ref().is_some_and(|b| b.0 >= covered) { continue; }
        let mut y = area.center().y - height * fit * 0.5;
        let (mut rects, mut of) = (Vec::new(), Vec::new());
        for (row, &(f, e, k)) in set.iter().enumerate() {
            let k = k * fit;
            let mut x = area.left();
            let tall = sizes[f].y * k;
            for size in &sizes[f..e] {
                rects.push(Rect::from_min_size(Pos2::new(x, y - tall * (1. - tight) * 0.5), *size * k));
                of.push(row);
                x += (size.x + space) * k;
            }
            y += tall * tight;
        }
        best = Some((covered, Block { rects, rows: of }));
    }
    best.map(|b| b.1).unwrap_or(Block { rects: Vec::new(), rows: Vec::new() })
}

/// One line at one moment: seconds since it started, and how many it is sung for.
struct Moment { song: f64, since: f64, length: f64, still: bool, alpha: f32, grow: f32 }

/// The font lyrics are drawn from. Letters are drawn once at this size and scaled from there;
/// scripts with thousands of letters use a smaller one, to keep the font texture small.
fn font_for(text: &str) -> egui::FontId {
    egui::FontId::new(if text.chars().any(|c| c as u32 >= 0x2E80) { 64. } else { 96. }, theme::strong())
}
fn ink(painter: &egui::Painter, s: &str, font: &egui::FontId) -> Ink {
    let galley = painter.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE);
    let size = galley.size();
    Ink { galley, size }
}

impl Nigtube {
    /// Draws the lyrics into `area` in one of the moving styles. Without timed lyrics there is
    /// nothing to move with, so those are left to the floating view.
    pub(crate) fn moving_lyrics(&mut self, ui: &mut egui::Ui, area: Rect, style: Style) {
        let ready = self.snapshot.current.is_some() && !self.lyrics_loading && self.lyrics_error.is_empty()
            && self.lyrics.as_ref().is_some_and(|l| l.synced && !l.instrumental && !l.lines.is_empty());
        if !ready { return self.floating_lyrics(ui, area); }
        let ctx = ui.ctx().clone();
        let lines = self.lyrics.as_ref().map(|l| l.lines.clone()).unwrap_or_default();
        let song = self.position() + self.lyrics_offset;
        let active = lyrics::active_index(&lines, song);
        let animate = self.live;
        let painter = ui.painter_at(area);
        let foot = (area.width() * 0.026).clamp(17., 26.);
        let stage = Rect::from_min_max(area.min + Vec2::new(8., 24.), area.max - Vec2::new(24., foot * 4.6));

        let empty = |i: usize| lines[i].text.trim().is_empty();
        // Letters new to the font texture can make it grow, which moves every letter in it. So
        // the next line's are added before anything is drawn, which also saves time at its start.
        for i in active.map_or(0..1, |a| a.saturating_sub(1)..a + 2) {
            if let Some(line) = lines.get(i) { ink(&painter, &line.text, &font_for(&line.text)); }
        }
        if let Some(i) = active.filter(|&i| !empty(i)) {
            let line = &lines[i];
            let next = lines.get(i + 1).map(|n| n.time);
            let since = song - line.time;
            let spoken = self.translation().and_then(|t| t.line(i)).map(str::to_owned);
            // The line before leaves as this one arrives.
            if animate && since < LEAVE && i > 0 && !empty(i - 1) && style != Style::Grid {
                let out = smooth((since / LEAVE) as f32);
                self.draw_line(&painter, stage, style, &lines[i - 1].text, &Moment { song, since: 1e3, length: 1., still: false, alpha: (1. - out) * 0.6, grow: 1. + out * 0.06 });
            }
            self.draw_line(&painter, stage, style, &line.text, &Moment { song, since, length: sung_for(line.time, next, line.text.chars().count()), still: !animate, alpha: 1., grow: 1. });
            // At the foot: what the line means, and what comes next.
            let mut y = stage.bottom() + foot * 1.1;
            if let Some(words) = spoken {
                theme::paint_line(&painter, Pos2::new(stage.left(), y), egui::Align2::LEFT_TOP, &words, egui::FontId::proportional(foot), color::TEXT_2, stage.width());
                y += foot * 1.5;
            }
            if let Some(next) = lines.get(i + 1).filter(|n| !n.text.trim().is_empty()) {
                theme::paint_line(&painter, Pos2::new(stage.left(), y), egui::Align2::LEFT_TOP, &next.text, egui::FontId::proportional(foot * 0.82), color::TEXT_3, stage.width());
            }
            let response = ui.interact(stage, egui::Id::new(("moving-lyrics", &self.lyrics_key)), egui::Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &line.text));
        } else {
            // Before the words start, and in breaks: three dots that breathe.
            let r = (stage.width() * 0.012).clamp(7., 14.);
            for dot in 0..3 {
                let swell = if animate { (song * 2.4 - dot as f64 * 0.5).sin() as f32 * 0.5 + 0.5 } else { 0.5 };
                painter.circle_filled(Pos2::new(stage.left() + r * 2. + dot as f32 * r * 4., stage.center().y), r * (1. + 0.35 * swell), theme::mix(color::TEXT_3, color::TEXT, swell));
            }
        }
        if animate && self.snapshot.playing { ctx.request_repaint(); } else { self.wake_for_next_line(&ctx, &lines, active, song); }
    }

    fn draw_line(&self, painter: &egui::Painter, stage: Rect, style: Style, text: &str, now: &Moment) {
        let words = words(text);
        if words.is_empty() { return; }
        let font = font_for(text);
        let size = font.size;
        let ink = |s: &str| ink(painter, s, &font);
        let inks: Vec<Ink> = words.iter().map(|w| ink(w)).collect();
        let sizes: Vec<Vec2> = inks.iter().map(|i| i.size).collect();
        let space = size * 0.24;
        let begins = starts(&words);
        let sung = if now.still { 1. } else { (now.since / now.length).clamp(0., 1.) as f32 };
        let age_of = |i: usize| now.since - begins[i] as f64 * now.length;
        let arrived = |i: usize| if now.still { 1. } else { (age_of(i) / ARRIVE).clamp(0., 1.) as f32 };
        let singing = begins.iter().rposition(|&b| sung >= b).unwrap_or(0);
        let accent = theme::accent(painter.ctx());
        let shade = |c: Color32, a: f32| c.gamma_multiply(a * now.alpha);
        match style {
            Style::Clusters => {
                let set = block(&sizes, space, stage, 6);
                for (i, word) in inks.iter().enumerate() {
                    let t = arrived(i);
                    if t < 1. { fill(painter, word, set.rects[i], now.grow, shade(color::TEXT_3, 0.28 * (1. - t))); }
                    if t > 0. {
                        let lit = if i == singing && sung < 1. { accent } else { color::TEXT };
                        fill(painter, word, set.rects[i], now.grow * (1.28 - 0.28 * land(t)), shade(lit, smooth(t * 1.6)));
                    }
                }
            }
            Style::Grid => {
                let whole = ink(&words.join(" "));
                let rows = 9;
                let tall = stage.height() / rows as f32;
                let k = tall * 0.94 / whole.size.y;
                let step = (whole.size.x + size * 0.7) * k;
                // The line itself, large, over the middle rows.
                let set = block(&sizes, space, Rect::from_center_size(stage.center(), Vec2::new(stage.width(), tall * 3.4)), 2);
                let (top, bottom) = set.rects.iter().fold((f32::MAX, f32::MIN), |(a, b), r| (a.min(r.top()), b.max(r.bottom())));
                let clip = painter.with_clip_rect(stage);
                for row in 0..rows {
                    let y = stage.top() + row as f32 * tall;
                    if y + tall > top + tall * 0.25 && y < bottom - tall * 0.25 { continue; }
                    let far = (row as f32 - (rows - 1) as f32 * 0.5).abs() / rows as f32;
                    let pace = if row % 2 == 0 { 26. } else { -26. } * (0.7 + far);
                    let slide = if now.still { row as f32 * step * 0.31 } else { row as f32 * step * 0.31 + (now.song * pace as f64) as f32 };
                    let mut x = stage.left() - step + slide.rem_euclid(step);
                    while x < stage.right() {
                        fill(&clip, &whole, Rect::from_min_size(Pos2::new(x, y), whole.size * k), 1., shade(if row % 3 == 0 { accent } else { color::TEXT_3 }, 0.34 - 0.36 * far));
                        x += step;
                    }
                }
                for (i, word) in inks.iter().enumerate() {
                    let t = arrived(i);
                    fill(painter, word, set.rects[i], 1. + 0.05 * (1. - land(t)) * (t > 0.) as u8 as f32, shade(theme::mix(color::TEXT_3, color::TEXT, smooth(t)), 0.6 + 0.4 * smooth(t)));
                }
            }
            Style::Stretch => {
                let set = block(&sizes, space, stage, 4);
                let rows = set.rows.last().map_or(0, |r| r + 1);
                // How much of the height each row wants: the one being sung wants the most, and
                // it hands that over during the first moment of the next row.
                let place = |row: usize| begins[set.rows.iter().position(|&r| r == row).unwrap_or(0)];
                let wants: Vec<f32> = (0..rows).map(|row| {
                    if now.still || rows == 1 { return 1.; }
                    let handover = 0.12;
                    let rise = if row == 0 { 1. } else { smooth((sung - place(row)) / handover) };
                    let fall = if row + 1 == rows { 0. } else { smooth((sung - place(row + 1)) / handover) };
                    1. + 1.7 * (rise - fall).max(0.)
                }).collect();
                let total: f32 = wants.iter().sum();
                // Letters may grow to about three times their natural height, no more.
                let natural: f32 = (0..rows).map(|row| { let i = set.rows.iter().position(|&r| r == row).unwrap_or(0); set.rects[i].height() }).sum();
                let height = stage.height().min(natural * 1.9);
                let mut y = stage.center().y - height * 0.5;
                for (row, want) in wants.iter().enumerate() {
                    let tall = height * want / total;
                    let own: Vec<usize> = (0..inks.len()).filter(|&i| set.rows[i] == row).collect();
                    let right = own.iter().map(|&i| set.rects[i].right()).fold(stage.left() + 1., f32::max);
                    let wide = stage.width() / (right - stage.left());
                    for &i in &own {
                        let r = set.rects[i];
                        let left = stage.left() + (r.left() - stage.left()) * wide;
                        // The font leaves room above and below its letters; rows overlap by it.
                        let cell = Rect::from_min_size(Pos2::new(left, y - tall * 0.13), Vec2::new(r.width() * wide, tall * 1.26));
                        let t = arrived(i);
                        let tone = if i == singing && sung < 1. { accent } else { color::TEXT };
                        fill(painter, &inks[i], cell, now.grow, shade(theme::mix(color::TEXT_3, tone, smooth(t)), 0.35 + 0.65 * smooth(t)));
                    }
                    y += tall;
                }
            }
            Style::Layers => {
                // As many words at once as read well at this size.
                let mut groups: Vec<(usize, usize)> = Vec::new();
                for (i, word) in words.iter().enumerate() {
                    let joined = groups.last().map(|g| words[g.0..i].iter().map(|w| w.chars().count() + 1).sum::<usize>() + word.chars().count());
                    match groups.last_mut() { Some(g) if joined.is_some_and(|n| n <= 13) => g.1 = i + 1, _ => groups.push((i, i + 1)) }
                }
                let shown = if now.still { (0, words.len()) } else { *groups.iter().rev().find(|g| sung >= begins[g.0]).unwrap_or(&groups[0]) };
                let set = block(&sizes[shown.0..shown.1], space, stage.shrink2(Vec2::new(stage.width() * 0.05, stage.height() * 0.08)), if now.still { 5 } else { 2 });
                let t = if now.still { 1. } else { arrived(shown.0) };
                let age = if now.still { 1. } else { (age_of(shown.0) as f32 * 0.9).clamp(0., 1.) };
                let grow = now.grow * (1.18 - 0.18 * land(t));
                for layer in (0..=5).rev() {
                    // Echoes slide out from behind the letters, then drift a little.
                    let sway = if now.still { 0. } else { (now.song * 0.9 + layer as f64 * 0.35).sin() as f32 * 0.25 };
                    let away = Vec2::new(0.55 + sway, 1.) * layer as f32 * stage.height() * 0.022 * smooth(age * 1.4);
                    let tint = if layer == 0 { shade(color::TEXT, smooth(t * 1.6)) } else { shade(accent, (0.42 - layer as f32 * 0.07) * smooth(t)) };
                    for (rect, word) in set.rects.iter().zip(&inks[shown.0..shown.1]) { fill(painter, word, rect.translate(away), grow, tint); }
                }
            }
            Style::Thread | Style::Floating => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_come_back_from_their_saved_names() {
        for s in Style::ALL { assert_eq!(Style::from_key(s.key()), Some(s)); }
        assert_eq!(Style::from_key("something new"), None);
    }

    #[test]
    fn writing_without_spaces_is_split_and_words_are_not() {
        assert_eq!(words("  Hold the  golden hour "), ["Hold", "the", "golden", "hour"]);
        assert_eq!(words("extraordinary"), ["extraordinary"]);
        let parts = words("君の名前を呼んでいる");
        assert!(parts.len() > 1);
        assert_eq!(parts.concat(), "君の名前を呼んでいる");
    }

    #[test]
    fn words_start_in_order_and_before_the_line_ends() {
        let at = starts(&words("I count the windows"));
        assert_eq!(at[0], 0.);
        assert!(at.windows(2).all(|w| w[0] < w[1]) && *at.last().unwrap() < 1.);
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
            let sizes: Vec<Vec2> = (0..n).map(|i| Vec2::new(40. + (i * 53 % 260) as f32, 116.)).collect();
            let set = block(&sizes, 23., area, 6);
            assert_eq!(set.rects.len(), n);
            for r in &set.rects {
                assert!(r.left() >= area.left() - 0.1 && r.right() <= area.right() + 0.1, "{n}: {r:?}");
                // Only the empty room above and below the letters may reach past the edges.
                assert!(r.top() >= area.top() - r.height() * 0.11 && r.bottom() <= area.bottom() + r.height() * 0.11, "{n}: {r:?}");
            }
        }
    }
}
