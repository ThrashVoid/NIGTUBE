//! Floating lyrics for the full-screen Lyrics view, in the style of Apple Music: large
//! lines that glide up as the song plays, the sung line bright and sharp with a soft fill
//! that sweeps across it, nearby lines dimmer and farther lines softly blurred. Each line
//! rides its own spring, and lines further down respond a little later, so a change of line
//! moves through the column like a wave.
//!
//! Everything here respects the Animations switch: with it off, lines jump into place, nothing
//! blurs and the sweep is replaced by the whole line in full brightness. Scrolling or hovering
//! also sharpens every line, so reading ahead is never hampered.
use crate::theme::{self, color};
use crate::{lyrics, SkewPlay};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::sync::Arc;

/// Where the sung line's top sits, as a share of the column's height.
const ANCHOR: f32 = 0.34;
/// Faded bands at the column's top and bottom edges, in points. The bottom band is longer so
/// upcoming lines dissolve rather than stop at a hard line.
const TOP_FADE: f32 = 112.;
const BOTTOM_FADE: f32 = 160.;
/// Seconds an average character takes to sing, used to pace the sweep on a line when the next
/// line starts much later (LRCLIB times only the start of each line).
const CHAR_SECONDS: f64 = 0.085;

/// Per-line motion: the scroll offset each line is drawn at, and its velocity.
#[derive(Clone, Copy, Default)]
pub(crate) struct Spring {
    pub offset: f32,
    pub velocity: f32,
}

/// Advances one spring toward `target` by `dt` seconds. `stiffness` sets how quickly it moves;
/// damping is just under critical so a line settles with the faintest float, never a bounce
/// you could notice.
pub(crate) fn step(spring: &mut Spring, target: f32, stiffness: f32, dt: f32) {
    let damping = 2. * stiffness.sqrt() * 0.86;
    let mut left = dt;
    while left > 0. {
        let h = left.min(1. / 240.);
        let force = stiffness * (target - spring.offset) - damping * spring.velocity;
        spring.velocity += force * h;
        spring.offset += spring.velocity * h;
        left -= h;
    }
}

/// How stiff line `index`'s spring is: lines at and above the sung line move briskly; lines
/// below it are a little softer the further down they are, which makes the wave.
pub(crate) fn stiffness(index: usize, active: Option<usize>, manual: bool) -> f32 {
    if manual { return 420.; }
    let below = active.map_or(0, |a| index.saturating_sub(a)) as f32;
    150. / (1. + 0.16 * below.min(10.))
}

/// Blur radius in points for a line `distance` lines from the sung one.
pub(crate) fn blur(distance: usize) -> f32 {
    match distance { 0 | 1 => 0., d => ((d - 1) as f32 * 0.8).min(2.2) }
}

/// Lines set off this much before they are sung, so that they are in place when it happens.
pub(crate) const LEAD: f64 = 0.12;
/// Seconds a line of `chars` characters is sung for.
pub(crate) fn sung_for(start: f64, next: Option<f64>, chars: usize) -> f64 {
    let paced = chars as f64 * CHAR_SECONDS + 0.6;
    // A long time to the next line can mean slow singing or a pause: some of it is given to the
    // words, unless it is so long that it must be a pause.
    next.map_or(paced, |n| { let gap = n - start; if gap < paced { gap * 0.96 } else if gap > paced * 2.5 { paced * 1.2 } else { (gap * 0.72).max(paced) } }).max(0.3)
}

/// Share of the sung line already filled, from 0 to 1.
pub(crate) fn sweep(position: f64, start: f64, next: Option<f64>, chars: usize) -> f32 {
    ((position - start) / sung_for(start, next, chars)).clamp(0., 1.) as f32
}

impl SkewPlay {
    /// Draws the floating lyrics into `area`. Falls back to the plain list for unsynced,
    /// missing or loading lyrics.
    pub(crate) fn floating_lyrics(&mut self, ui: &mut egui::Ui, area: Rect) {
        let ready = self.snapshot.current.is_some() && !self.lyrics_loading && self.lyrics_error.is_empty()
            && self.lyrics.as_ref().is_some_and(|l| l.synced && !l.instrumental && !l.lines.is_empty());
        if !ready {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink2(Vec2::new(24., 0.))));
            egui::ScrollArea::vertical().id_salt(("immersive-lyrics", &self.lyrics_key)).auto_shrink([false, false]).show(&mut child, |ui| {
                self.lyrics_content(ui, true);
            });
            return;
        }
        let ctx = ui.ctx().clone();
        let now = ui.input(|i| i.time);
        let dt = ui.input(|i| i.stable_dt).clamp(0., 0.05);
        let animate = self.live;
        let lines = self.lyrics.as_ref().map(|l| l.lines.clone()).unwrap_or_default();
        let position = self.lyrics_time();
        let active = lyrics::active_index(&lines, position + LEAD);

        // Wheel over the column scrolls it by hand and pauses following for a few seconds.
        let hovered = ui.rect_contains_pointer(area);
        let wheel = if hovered { ui.input(|i| i.smooth_scroll_delta.y) } else { 0. };
        if hovered && ui.input(|i| i.raw_scroll_delta.y.abs() > 0.) { self.lyrics_manual_until = now + 8.; }
        let manual = now < self.lyrics_manual_until;
        let follow = self.follow && !manual;

        // Measure each line at the column's width.
        // Larger as the column widens: full screen gives the lyrics the stage.
        let size = (area.width() * 0.044).clamp(28., 54.);
        let font = egui::FontId::new(size, theme::strong());
        let inner = area.shrink2(Vec2::new(24., 0.));
        let galleys: Vec<Arc<egui::Galley>> = lines.iter().map(|line| {
            let words = if line.text.trim().is_empty() { "\u{2022}\u{2022}\u{2022}".to_string() } else { line.text.clone() };
            ui.painter().layout(words, font.clone(), Color32::WHITE, inner.width())
        }).collect();
        // The translation, smaller, under its line.
        let under: Vec<Option<Arc<egui::Galley>>> = (0..lines.len()).map(|i| {
            let words = self.translation()?.line(i)?;
            Some(ui.painter().layout(words.to_owned(), egui::FontId::proportional(size * 0.52), Color32::WHITE, inner.width()))
        }).collect();
        let below = size * 0.12;
        let gap = size * 0.7;
        let mut tops = Vec::with_capacity(lines.len());
        let mut y = 0.;
        for (g, u) in galleys.iter().zip(&under) { tops.push(y); y += g.size().y + u.as_ref().map_or(0., |u| u.size().y + below) + gap; }
        let anchor = area.height() * ANCHOR;
        let lowest = -anchor;
        let highest = (y - gap - anchor).max(lowest);

        // Target scroll: the sung line at the anchor, or wherever the reader scrolled to.
        if self.lyric_motion_key != self.lyrics_key || self.lyric_springs.len() != lines.len() {
            self.lyric_motion_key = self.lyrics_key.clone();
            self.lyric_scroll = active.map_or(lowest, |a| tops[a] - anchor);
            self.lyric_springs = vec![Spring { offset: self.lyric_scroll, velocity: 0. }; lines.len()];
        }
        if follow {
            if let Some(a) = active { self.lyric_scroll = tops[a] - anchor; }
        } else {
            self.lyric_scroll -= wheel;
        }
        self.lyric_scroll = self.lyric_scroll.clamp(lowest, highest);
        let mut moving = false;
        for (index, spring) in self.lyric_springs.iter_mut().enumerate() {
            if animate {
                step(spring, self.lyric_scroll, stiffness(index, active, manual), dt);
                if (spring.offset - self.lyric_scroll).abs() > 0.3 || spring.velocity.abs() > 0.3 { moving = true; }
            } else {
                *spring = Spring { offset: self.lyric_scroll, velocity: 0. };
            }
        }

        // Draw.
        let painter = ui.painter_at(area);
        let soft = animate && follow && !hovered;
        let mut seek = None;
        for (index, (line, galley)) in lines.iter().zip(&galleys).enumerate() {
            let top = area.top() + tops[index] - self.lyric_springs[index].offset;
            let extra = under[index].as_ref().map_or(0., |u| u.size().y + below);
            let rect = Rect::from_min_size(Pos2::new(inner.left(), top), galley.size() + Vec2::new(0., extra));
            if rect.bottom() < area.top() - 40. || rect.top() > area.bottom() + 40. { continue; }
            let distance = active.map_or(index + 1, |a| a.abs_diff(index));
            let sung = active == Some(index);
            let lit = ctx.animate_bool_with_time(egui::Id::new(("float-lyric", &self.lyrics_key, index)), sung, if animate { 0.35 } else { 0. });
            // Fade toward the column's top and bottom edges.
            let centre = rect.center().y;
            let edge = smoothstep(((centre - area.top()) / TOP_FADE).min((area.bottom() - centre) / BOTTOM_FADE));
            if edge <= 0. { continue; }

            let hit = Rect::from_min_size(rect.min - Vec2::new(12., 6.), Vec2::new(inner.width() + 24., rect.height() + 12.));
            let words = if line.text.trim().is_empty() { "Instrumental break".to_string() } else { line.text.clone() };
            let response = ui.interact(hit.intersect(area), egui::Id::new(("float-lyric-hit", &self.lyrics_key, index)), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &words));
            if response.hovered() || response.has_focus() {
                painter.rect_filled(hit, theme::radius::L, Color32::from_white_alpha(10));
            }
            crate::buttons::focus_ring(ui, &response, hit, theme::radius::L);
            if response.clicked() { seek = Some(line.time); }

            if line.text.trim().is_empty() {
                // An instrumental break: three dots that breathe while it lasts.
                let pulse = if sung && animate { (now * 2.4).sin() as f32 * 0.5 + 0.5 } else { 0.5 };
                let base = theme::mix(color::TEXT_3, color::TEXT, lit).gamma_multiply(edge);
                for dot in 0..3 {
                    let phase = if sung && animate { (now * 2.4 - dot as f64 * 0.5).sin() as f32 * 0.5 + 0.5 } else { pulse };
                    let r = size * 0.11 * (1. + 0.35 * phase * lit);
                    painter.circle_filled(Pos2::new(rect.left() + r + dot as f32 * size * 0.42, rect.center().y), r, base);
                }
                continue;
            }

            // Resting lines: TEXT_3 (≥ 4.9:1 on the capped backdrop); the sung line brightens
            // to TEXT_2, and the sweep fills it with TEXT as it is sung.
            let resting = if response.hovered() || response.has_focus() { color::TEXT_2 } else { color::TEXT_3 };
            let base = theme::mix(resting, color::TEXT_2, lit).gamma_multiply(edge);
            let radius = if soft { blur(distance) } else { 0. };
            if let Some(words) = &under[index] {
                let at = Pos2::new(rect.left(), rect.top() + galley.size().y + below);
                let tone = theme::mix(resting, color::TEXT_2, lit).gamma_multiply(edge);
                if radius > 0. {
                    for tap in 0..6 { painter.galley_with_override_text_color(at + Vec2::angled(tap as f32 * std::f32::consts::TAU / 6.) * radius * 0.6, words.clone(), tone.gamma_multiply(0.16)); }
                } else { painter.galley_with_override_text_color(at, words.clone(), tone); }
            }
            if radius > 0. {
                // A soft line: the same text drawn as two staggered rings of faint copies, which
                // reads as a gentle blur rather than a double image.
                for tap in 0..12 {
                    let (ring, turn) = if tap < 6 { (1., 0.) } else { (0.5, 0.5) };
                    let angle = (tap % 6) as f32 * std::f32::consts::TAU / 6. + turn;
                    painter.galley_with_override_text_color(rect.min + Vec2::angled(angle) * radius * ring, galley.clone(), base.gamma_multiply(0.11));
                }
                painter.galley_with_override_text_color(rect.min, galley.clone(), base.gamma_multiply(0.22));
            } else {
                painter.galley_with_override_text_color(rect.min, galley.clone(), base);
            }
            if sung || lit > 0.01 {
                let chars = line.text.chars().count();
                let filled = if animate { sweep(position, line.time, lines.get(index + 1).map(|n| n.time), chars) } else { 1. };
                if filled < 1. { moving = true; }
                let bright = color::TEXT.gamma_multiply(edge * lit);
                paint_fill(&painter, galley, rect.min, filled, bright);
            }
        }
        if let Some(time) = seek {
            self.lyrics_manual_until = 0.;
            self.seek_to_words(time);
        }
        if animate && moving { ctx.request_repaint(); } else { self.wake_for_next_line(&ctx, &lines, active, position + LEAD); }
    }

    /// Between lines nothing moves, so sleep until the next one is due.
    pub(crate) fn wake_for_next_line(&self, ctx: &egui::Context, lines: &[lyrics::Line], active: Option<usize>, position: f64) {
        if !self.snapshot.playing { return; }
        if let Some(next) = lines.get(active.map_or(0, |i| i + 1)) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(((next.time - position) / self.snapshot.audio.shape.speed as f64).clamp(0.005, 5.)));
        }
    }
}

/// Paints `galley` in `color` up to `share` of its text, row by row, with a soft leading edge.
/// Eased 0..1 ramp, so a fade starts and ends softly instead of at a visible edge.
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(crate) fn paint_fill(painter: &egui::Painter, galley: &Arc<egui::Galley>, at: Pos2, share: f32, color: Color32) {
    if share <= 0. { return; }
    let rows: Vec<Rect> = galley.rows.iter().map(|r| r.rect().translate(at.to_vec2())).collect();
    let total: f32 = rows.iter().map(|r| r.width()).sum();
    let mut left = total * share;
    let feather = 28.;
    for row in rows {
        if left <= 0. { break; }
        let solid = left.min(row.width());
        let clip = Rect::from_min_max(row.min - Vec2::new(4., 4.), Pos2::new(row.left() + solid, row.bottom() + 4.));
        painter.with_clip_rect(clip).galley_with_override_text_color(at, galley.clone(), color);
        // The leading edge fades over a few strokes instead of cutting a letter in half.
        if solid < row.width() {
            for step in 0..4 {
                let from = row.left() + solid + step as f32 * feather / 4.;
                let band = Rect::from_min_max(Pos2::new(from, row.top() - 4.), Pos2::new(from + feather / 4., row.bottom() + 4.));
                painter.with_clip_rect(band).galley_with_override_text_color(at, galley.clone(), color.gamma_multiply(0.75 - step as f32 * 0.2));
            }
        }
        left -= row.width();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_settle_on_their_target() {
        let mut s = Spring::default();
        for _ in 0..240 { step(&mut s, 300., stiffness(0, Some(0), false), 1. / 60.); }
        assert!((s.offset - 300.).abs() < 0.5 && s.velocity.abs() < 1., "settled at {} moving {}", s.offset, s.velocity);
    }

    #[test]
    fn lines_below_the_sung_line_trail_behind_it() {
        let (mut sung, mut below) = (Spring::default(), Spring::default());
        for _ in 0..12 {
            step(&mut sung, 100., stiffness(4, Some(4), false), 1. / 60.);
            step(&mut below, 100., stiffness(9, Some(4), false), 1. / 60.);
        }
        assert!(sung.offset > below.offset + 5., "the wave: {} vs {}", sung.offset, below.offset);
    }

    #[test]
    fn springs_barely_overshoot() {
        let mut s = Spring::default();
        let mut most = 0_f32;
        for _ in 0..240 { step(&mut s, 100., stiffness(0, Some(0), false), 1. / 60.); most = most.max(s.offset); }
        assert!(most < 102., "overshoot {most}");
    }

    #[test]
    fn only_lines_two_or_more_away_blur() {
        assert_eq!(blur(0), 0.);
        assert_eq!(blur(1), 0.);
        assert!(blur(2) > 0. && blur(9) <= 2.2);
    }

    #[test]
    fn sweep_is_paced_for_long_gaps_and_clamped() {
        assert_eq!(sweep(9., 10., Some(14.), 20), 0.);
        assert_eq!(sweep(30., 10., Some(14.), 20), 1.);
        // A 40 s gap before the next line still fills at singing pace.
        assert!(sweep(12.5, 10., Some(50.), 20) > 0.9);
    }

    #[test]
    fn resting_lyrics_meet_contrast_on_the_glass_backdrop() {
        // The shader caps the full-screen field at L 0.030; resting lines are TEXT_3, which
        // is large text (≥ 32 pt bold), so 3:1 is required and 4.5:1 is kept anyway.
        let f = |v: u8| { let v = v as f32 / 255.; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        let c = color::TEXT_3;
        let l = 0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b());
        assert!((l + 0.05) / (0.030 + 0.05) >= 4.5);
    }
}
