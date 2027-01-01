//! Floating lyrics for the full-screen Lyrics view, in the style of Apple Music: large
//! lines that glide up as the song plays, the sung line bright and sharp with a soft fill
//! that sweeps across it, nearby lines dimmer and farther lines softly blurred. Each line
//! rides its own spring, and lines further down respond a little later, so a change of line
//! moves through the column like a wave.
//!
//! Everything here respects the Animations switch: with it off, lines jump into place, nothing
//! blurs and the sweep is replaced by the whole line in full brightness. Scrolling or hovering
//! also sharpens every line, so reading ahead is never hampered.
use crate::theme;
use crate::{lyrics, singing::Singing, script::{self, Laid}, SkewPlay};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

/// Where the sung line's top sits, as a share of the column's height.
const ANCHOR: f32 = 0.34;
/// Faded bands at the column's top and bottom edges, in points. The bottom band is longer so
/// upcoming lines dissolve rather than stop at a hard line.
const TOP_FADE: f32 = 112.;
const BOTTOM_FADE: f32 = 160.;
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
    if manual { return 1200.; }
    let below = active.map_or(0, |a| index.saturating_sub(a)) as f32;
    150. / (1. + 0.16 * below.min(10.))
}

/// Blur radius in points for a line `distance` lines from the sung one.
pub(crate) fn blur(distance: usize) -> f32 {
    match distance { 0 | 1 => 0., d => ((d - 1) as f32 * 0.8).min(2.2) }
}

/// Letters over which the edge between what was sung and what wasn't fades.
pub(crate) const FEATHER: f32 = 1.6;
/// Lines set off this much before they are sung, so that they are in place when it happens.
pub(crate) const LEAD: f64 = 0.12;
impl SkewPlay {
    /// Draws the floating lyrics into `area`. Falls back to the plain list for unsynced,
    /// missing or loading lyrics.
    pub(crate) fn floating_lyrics(&mut self, ui: &mut egui::Ui, area: Rect) {
        let ready = self.snapshot.current.is_some() && !self.lyrics_loading && self.lyrics_error.is_empty()
            && self.lyrics.as_ref().is_some_and(|l| l.synced && !l.instrumental && !l.lines.is_empty());
        if !ready {
            if self.no_words(ui, area) { return; }
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(column(area)));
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
        let size = (area.width() * 0.044).min(area.height() * 0.088).clamp(28., 96.);
        let font = egui::FontId::new(size, theme::lyric());
        let inner = column(area);
        let galleys: Vec<Laid> = lines.iter().map(|line| {
            let words = if line.text.trim().is_empty() { "\u{2022}\u{2022}\u{2022}".to_string() } else { line.text.clone() };
            Laid::new(ui.painter(), &words, &font, inner.width())
        }).collect();
        // The translation, smaller, under its line.
        let under: Vec<Option<Laid>> = (0..lines.len()).map(|i| {
            let words = self.under(i)?;
            Some(Laid::new(ui.painter(), &words, &egui::FontId::proportional(size * 0.52), inner.width()))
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
        let paints = self.line_paints();
        self.feel(&lines, active, position, dt);
        if self.stressed.any() { moving = true; }
        // Lines that read from the right stand at the right.
        let side = |l: &Laid| if l.rtl() { inner.right() - l.size().x } else { inner.left() };
        let plain = |l: &Laid, at: Pos2, c: Color32| script::paint(&painter, l, at, &[], 0., |_| c);
        let tap = self.tap_pauses(&ctx);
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
            // A line too faint to read is not shown at all.
            let edge = smoothstep((((centre - area.top()) / TOP_FADE).min((area.bottom() - centre) / BOTTOM_FADE) - 0.3) / 0.7);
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
            if response.clicked() && !tap { seek = Some(line.time); }

            if line.text.trim().is_empty() {
                // An instrumental break: three dots that breathe while it lasts.
                let pulse = if sung && animate { (now * 2.4).sin() as f32 * 0.5 + 0.5 } else { 0.5 };
                let base = theme::mix(paints.rest, paints.sung, lit).gamma_multiply(edge);
                for dot in 0..3 {
                    let phase = if sung && animate { (now * 2.4 - dot as f64 * 0.5).sin() as f32 * 0.5 + 0.5 } else { pulse };
                    let r = size * 0.11 * (1. + 0.35 * phase * lit);
                    painter.circle_filled(Pos2::new(rect.left() + r + dot as f32 * size * 0.42, rect.center().y), r, base);
                }
                continue;
            }

            // Resting lines are a quiet shade of the song's colour, and the sung one fills with the
            // colour itself, letter by letter.
            let resting = if response.hovered() || response.has_focus() { paints.text } else { paints.rest };
            let base = resting.gamma_multiply(edge);
            let radius = if soft { blur(distance) } else { 0. };
            if let Some(words) = &under[index] {
                let at = Pos2::new(side(words), rect.top() + galley.size().y + below);
                let tone = theme::mix(resting, paints.text, lit).gamma_multiply(edge);
                if radius > 0. {
                    for tap in 0..6 { plain(words, at + Vec2::angled(tap as f32 * std::f32::consts::TAU / 6.) * radius * 0.6, tone.gamma_multiply(0.16)); }
                } else { plain(words, at, tone); }
            }
            let at = Pos2::new(side(galley), rect.top());
            if radius > 0. {
                // A soft line: the same text drawn as two staggered rings of faint copies, which
                // reads as a gentle blur rather than a double image.
                for tap in 0..12 {
                    let (ring, turn) = if tap < 6 { (1., 0.) } else { (0.5, 0.5) };
                    let angle = (tap % 6) as f32 * std::f32::consts::TAU / 6. + turn;
                    plain(galley, at + Vec2::angled(angle) * radius * ring, base.gamma_multiply(0.11));
                }
                plain(galley, at, base.gamma_multiply(0.22));
            } else if sung || lit > 0.01 {
                let pace = Singing::of(line, lines.get(index + 1).map(|n| n.time));
                let since = (position - line.time) as f32;
                let reached = if animate { pace.reached(since) } else { f32::MAX };
                if since < pace.length { moving = true; }
                // A word that is held opens up while the voice stays on it.
                let widths = if animate { pace.widths(&line.text, since, smoothstep(lit)) } else { Vec::new() };
                let full = paints.sung.gamma_multiply(edge);
                let forces = self.stressed.word(index, 0, line.text.chars().count());
                let tone = |letter: f32| theme::mix(base, full, lit * smoothstep((reached - letter) / FEATHER + 0.5));
                let put = |by: Vec2, tint: &dyn Fn(f32) -> Color32| script::paint_swollen(&painter, galley, at + by, &widths, inner.width() + 12., script::Swell { forces: &forces, most: 0.30 }, tint);
                // While the column glides, the line leaves a smear behind it.
                let glide = if animate && self.snapshot.playing { self.lyric_springs[index].velocity * super::solid::SHUTTER } else { 0. };
                let steps = (glide.abs() / 3.).ceil().min(8.);
                if glide.abs() > 1.5 { for i in 1..=steps as usize { put(Vec2::new(0., glide * i as f32 / steps), &|l| tone(l).gamma_multiply(0.8 / steps * (1.2 - i as f32 / steps))); } }
                // Light around the letters the voice is at.
                if self.glow_lyrics && animate && sung && since < pace.length + 0.8 {
                    let fade = lit * edge * (1. - smoothstep((since - pace.length) / 0.8));
                    let voice = reached.min(line.text.chars().count() as f32);
                    let near = |l: f32| if l > voice { (voice + 1.5 - l) / 1.5 } else { (l - voice + 9.) / 9. };
                    let light = Laid::light(&painter, &line.text, &font, inner.width());
                    script::paint_rows(&painter, &light, at, &widths, inner.width() + 12., script::Swell { forces: &forces, most: 0.30 }, |l| super::solid::light(paints.first, 0.5 * fade * smoothstep(near(l))));
                    moving = true;
                }
                if self.deep_lyrics {
                    let layers = 6;
                    for layer in (1..=layers).rev() {
                        let far = layer as f32 / layers as f32;
                        let side = theme::mix(theme::mix(paints.first, paints.second, far * 0.6), Color32::BLACK, 0.55 + far * 0.3).gamma_multiply(edge);
                        // Only what has been sung stands out.
                        put(Vec2::new(0.02, 0.055) * size * far * lit, &|l| side.gamma_multiply(lit * smoothstep((reached - l) / FEATHER + 0.5)));
                    }
                }
                put(Vec2::ZERO, &tone);
            } else {
                plain(galley, at, base);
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
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(((next.time - position) / self.snapshot.speed() as f64).clamp(0.005, 5.)));
        }
    }
}

/// Where the lines are: clear of the edges of a wide view.
fn column(area: Rect) -> Rect { area.shrink2(Vec2::new(if area.width() > 800. { area.width() * 0.05 } else { 24. }, 0.)) }

/// Eased 0..1 ramp, so a fade starts and ends softly instead of at a visible edge.
pub(crate) fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::color;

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
    fn resting_lyrics_meet_contrast_on_the_glass_backdrop() {
        // The shader caps the full-screen field at L 0.030; resting lines are TEXT_3, which
        // is large text (≥ 32 pt bold), so 3:1 is required and 4.5:1 is kept anyway.
        let f = |v: u8| { let v = v as f32 / 255.; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        let c = color::TEXT_3;
        let l = 0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b());
        assert!((l + 0.05) / (0.030 + 0.05) >= 4.5);
    }
}
