//! Lyrics as a text thread: each sung line arrives as a message bubble at the foot of the
//! column, the line being sung is a large glowing bubble that fills word by word, and earlier
//! lines shrink into small bubbles that stack up above it like chat history. Lines take turns
//! on the left and right, the way two people text, and short ad-libs in brackets answer from
//! the other side. Upcoming lines stay hidden, as unsent messages would; during an
//! instrumental break a typing bubble shows on the side that sings next.
use crate::lyrics::{self, Line};
use crate::theme::{self, color};
use crate::{presentation, SkewPlay};
use super::float_lyrics::{smoothstep, step, Spring, FEATHER, LEAD};
use crate::{singing::Singing, script::{self, Laid}};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

/// Gap between two bubbles from the same side, and the extra gap when the side changes.
const GAP: f32 = 8.;
const TURN_GAP: f32 = 14.;
/// Gap between a line and its translation.
const UNDER: f32 = 3.;
/// Faded band under the header where old messages dissolve, in points.
const TOP_FADE: f32 = 120.;

/// Which side each line sits on: `true` is the right. Lines go in pairs (two on one side,
/// then two on the other), a line that is wholly in brackets is an ad-lib that answers the
/// line before it from the other side, and empty lines (instrumental breaks) keep the side of the line after them.
pub(crate) fn sides(lines: &[Line]) -> Vec<bool> {
    let mut out = Vec::with_capacity(lines.len());
    let mut sung = 0usize;
    let mut last = false;
    for line in lines {
        let text = line.text.trim();
        if text.is_empty() {
            out.push(sung / 2 % 2 == 0);
            continue;
        }
        let ad_lib = text.starts_with('(') && text.ends_with(')');
        if ad_lib {
            out.push(!last);
        } else {
            last = sung / 2 % 2 == 0;
            out.push(last);
            sung += 1;
        }
    }
    out
}

/// The line index to show as "typing": the next sung line while a break or the intro plays.
fn typing_for(lines: &[Line], active: Option<usize>) -> Option<usize> {
    let from = match active {
        None => 0,
        Some(a) if lines[a].text.trim().is_empty() => a + 1,
        Some(_) => return None,
    };
    (from..lines.len()).find(|&i| !lines[i].text.trim().is_empty())
}

struct Bubble {
    index: usize,
    right: bool,
    /// 1 for the line being sung, 0 for history; eases between them.
    lit: f32,
    galley: Laid,
    /// When its letters are sung, for the line that is.
    pace: Option<Singing>,
    widths: Vec<f32>,
    /// The translation, under the words.
    under: Option<Laid>,
    pad: Vec2,
    radius: f32,
    size: Vec2,
}

impl SkewPlay {
    /// Header with the cover, artist and song, then the thread. Falls back to the plain list
    /// for unsynced, missing or loading lyrics.
    /// `header`: draw the song's cover and name above the thread (off when Now Playing
    /// already shows them beside it).
    pub(crate) fn thread_lyrics(&mut self, ui: &mut egui::Ui, area: Rect, header: bool) {
        let ctx = ui.ctx().clone();
        let track = self.snapshot.current.clone().or_else(|| self.featured());
        // Header: a round cover, the artist, and the song, centred like a conversation's title.
        let header_h = if header { 92. } else { 8. };
        // A broad, soft light in the song's colour behind the header, like a lamp over the thread.
        // The smudged cover already lights the thread while a song plays, so the lamp fades out.
        let lamp = 0.0045 * (1. - self.art_amount);
        if lamp > 0.0001 {
            let glow = theme::accent(&ctx);
            let centre = Pos2::new(area.center().x, area.top() + area.height() * 0.22);
            let reach = (area.width() * 0.34).clamp(220., 420.);
            for ring in 0..28 {
                let r = reach * (1. - ring as f32 / 28.);
                ui.painter().circle_filled(centre, r, glow.gamma_multiply(lamp));
            }
        }
        if let Some(track) = track.as_ref().filter(|_| header) {
            let avatar = Rect::from_center_size(Pos2::new(area.center().x, area.top() + 26.), Vec2::splat(44.));
            theme::art_shadow(ui.painter(), avatar, 22., 12.);
            ui.painter().circle_filled(avatar.center(), 22., color::SKELETON);
            Self::cover(track, avatar.size()).corner_radius(22.).paint_at(ui, avatar);
            ui.painter().circle_stroke(avatar.center(), 22., Stroke::new(1_f32, Color32::from_white_alpha(28)));
            let (title, _) = lyrics::clean(track);
            let w = area.width() - 48.;
            theme::paint_line(ui.painter(), Pos2::new(area.center().x, avatar.bottom() + 8.), egui::Align2::CENTER_TOP, &presentation::artist(track), theme::font(theme::Type::BodyStrong).clone(), color::TEXT, w);
            theme::paint_line(ui.painter(), Pos2::new(area.center().x, avatar.bottom() + 28.), egui::Align2::CENTER_TOP, &title, theme::font(theme::Type::Caption).clone(), color::TEXT_3, w);
        }
        let body = Rect::from_min_max(Pos2::new(area.left(), area.top() + header_h), area.max);

        let ready = self.snapshot.current.is_some() && !self.lyrics_loading && self.lyrics_error.is_empty()
            && self.lyrics.as_ref().is_some_and(|l| l.synced && !l.instrumental && !l.lines.is_empty());
        if !ready {
            if self.no_words(ui, body) { return; }
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink2(Vec2::new(24., 0.))));
            egui::ScrollArea::vertical().id_salt(("thread-lyrics", &self.lyrics_key)).auto_shrink([false, false]).show(&mut child, |ui| {
                self.lyrics_content(ui, true);
            });
            return;
        }

        let now = ui.input(|i| i.time);
        let dt = ui.input(|i| i.stable_dt).clamp(0., 0.05);
        let animate = self.live;
        let lines = self.lyrics.as_ref().map(|l| l.lines.clone()).unwrap_or_default();
        let position = self.lyrics_time();
        let active = lyrics::active_index(&lines, position + LEAD);
        let side = sides(&lines);
        let typing = typing_for(&lines, active);

        // Wheel over the thread reads back through history and pauses following for a while.
        let hovered = ui.rect_contains_pointer(body);
        let wheel = if hovered { ui.input(|i| i.smooth_scroll_delta.y) } else { 0. };
        if hovered && ui.input(|i| i.raw_scroll_delta.y.abs() > 0.) { self.lyrics_manual_until = now + 8.; }
        let manual = now < self.lyrics_manual_until;

        // The thread column: centred, at a comfortable reading width.
        // Text grows with the window, so full screen on a large monitor stays easy to read.
        let scale = (body.height() / 430.).min(body.width() / 760.).clamp(1., 2.4);
        let column_w = (body.width() - 64.).min(900. * scale);
        let column = Rect::from_min_max(Pos2::new(body.center().x - column_w * 0.5, body.top()), Pos2::new(body.center().x + column_w * 0.5, body.bottom() - 36.));
        let big = if column_w > 600. { 30. } else if column_w < 340. { 21. } else { 24. } * scale;
        let small = if column_w < 340. { 16. } else { 18. } * scale;
        // Nearly the whole width in a narrow window, so lines stay lines.
        let max_bubble = column_w * egui::remap_clamp(column_w, 300.0..=600.0, 0.92..=0.74);

        // Messages so far: every sung, non-empty line up to the one being sung.
        let last = active.unwrap_or(0);
        let shown: Vec<usize> = if active.is_none() { Vec::new() } else {
            (0..=last).filter(|&i| !lines[i].text.trim().is_empty()).collect()
        };
        let mut bubbles: Vec<Bubble> = shown.iter().map(|&index| {
            let lit = ctx.animate_bool_with_time(egui::Id::new(("thread-lit", &self.lyrics_key, index)), active == Some(index), if animate { 0.32 } else { 0. });
            let size = small + (big - small) * lit;
            let font = if lit > 0.5 { egui::FontId::new(size, theme::lyric()) } else { egui::FontId::proportional(size) };
            let pad = Vec2::new(14. + 6. * lit, 8. + 5. * lit) * scale;
            let galley = Laid::new(ui.painter(), &lines[index].text, &font, max_bubble - 2. * pad.x);
            let pace = (lit > 0.01).then(|| Singing::of(&lines[index], lines.get(index + 1).map(|n| n.time)));
            // A word that is held opens up while the voice stays on it, and its bubble with it.
            let widths = pace.as_ref().filter(|_| animate).map(|p| p.widths(&lines[index].text, (position - lines[index].time) as f32, smoothstep(lit))).unwrap_or_default();
            let under = self.translation().and_then(|t| t.line(index)).map(|words| {
                Laid::new(ui.painter(), words, &egui::FontId::proportional((size * 0.62).max(14. * scale)), max_bubble - 2. * pad.x)
            });
            let mut size = galley.size();
            if !widths.is_empty() {
                size.x = galley.rows(&ctx).iter().map(|r| { let to = script::stretched(r, &widths, max_bubble - 2. * pad.x - r.rect.width()); to(r.rect.right()) - to(r.rect.left()) }).fold(size.x, f32::max);
            }
            if let Some(u) = &under { size = Vec2::new(size.x.max(u.size().x), size.y + UNDER + u.size().y); }
            let size = size + 2. * pad;
            Bubble { index, right: side[index], lit, galley, pace, widths, under, pad, radius: (16. + 6. * lit) * scale, size }
        }).collect();
        // Keep only what can still be seen (and a little more for scrolling back).
        let mut total = 0.;
        let mut keep = 0;
        for (n, b) in bubbles.iter().enumerate().rev() {
            total += b.size.y + GAP;
            keep = bubbles.len() - n;
            if total > column.height() * 3. { break; }
        }
        let drop = bubbles.len() - keep;
        bubbles.drain(..drop);

        // Typing bubble while the intro or a break plays.
        let typing_h = 38.;
        let typing_lit = ctx.animate_bool_with_time(egui::Id::new(("thread-typing", &self.lyrics_key)), typing.is_some(), if animate { 0.25 } else { 0. });

        // Stack from the foot upward.
        let mut targets = vec![0.; bubbles.len()];
        let mut y = column.bottom() - if typing_lit > 0.01 { (typing_h + TURN_GAP) * typing_lit } else { 0. };
        for n in (0..bubbles.len()).rev() {
            y -= bubbles[n].size.y;
            targets[n] = y;
            let turn = n > 0 && bubbles[n - 1].right != bubbles[n].right;
            y -= if turn { TURN_GAP } else { GAP };
        }
        let history = (column.bottom() - y - column.height()).max(0.);
        if manual { self.thread_scroll = (self.thread_scroll + wheel).clamp(0., history); } else { self.thread_scroll = 0.; }

        // Springs: each line's top, eased toward its place; a new message rises in from below.
        if self.thread_key != self.lyrics_key {
            self.thread_key = self.lyrics_key.clone();
            self.thread_springs.clear();
        }
        if self.thread_springs.len() < lines.len() { self.thread_springs.resize(lines.len(), None); }
        let mut moving = false;
        for (n, b) in bubbles.iter().enumerate() {
            let target = targets[n] + self.thread_scroll;
            let spring = self.thread_springs[b.index].get_or_insert(Spring { offset: if animate { target + 28. } else { target }, velocity: 0. });
            if animate {
                step(spring, target, if manual { 1200. } else { 190. }, dt);
                if (spring.offset - target).abs() > 0.3 || spring.velocity.abs() > 0.3 { moving = true; }
            } else {
                *spring = Spring { offset: target, velocity: 0. };
            }
        }

        let painter = ui.painter_at(Rect::from_min_max(Pos2::new(area.left(), body.top()), area.max));
        let accent = theme::accent(&ctx);
        let paints = self.lyric_paints();
        self.feel(&lines, active, position, dt);
        if self.stressed.any() { moving = true; }
        let mut seek = None;
        let tap = self.tap_pauses(&ctx);
        for b in &bubbles {
            let top = self.thread_springs[b.index].map_or(0., |s| s.offset);
            let x = if b.right { column.right() - b.size.x } else { column.left() };
            let rect = Rect::from_min_size(Pos2::new(x, top), b.size);
            if rect.bottom() < body.top() || rect.top() > area.bottom() { continue; }
            // Old messages dissolve under the header; a new one fades in as it rises.
            let fade = smooth((rect.center().y - body.top()) / TOP_FADE);
            // Only the one that is arriving: the others stay in sight as they make room for it.
            let rise = if animate && active == Some(b.index) && !manual { smooth((position - lines[b.index].time) as f32 / 0.18) } else { 1. };
            let alpha = fade * rise;
            if alpha <= 0.01 { continue; }

            let response = ui.interact(rect, egui::Id::new(("thread-bubble", &self.lyrics_key, b.index)), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, lines[b.index].text.trim()));
            if response.clicked() && !tap { seek = Some(lines[b.index].time); }
            let hover = if response.hovered() || response.has_focus() { 1. } else { 0. };

            // The sung bubble glows softly in the accent; history is a quiet smoked pill.
            if b.lit > 0.01 {
                for ring in 1..=6 {
                    let spread = ring as f32 * 3.;
                    painter.rect_filled(rect.expand(spread), b.radius + spread, theme::mix(Color32::WHITE, accent, 0.5).gamma_multiply(0.022 * b.lit * alpha));
                }
            }
            let fill = Color32::from_white_alpha((16. + 12. * b.lit + 8. * hover) as u8).gamma_multiply(alpha);
            painter.rect_filled(rect, b.radius, Color32::from_black_alpha((70. * alpha) as u8));
            painter.rect_filled(rect, b.radius, fill);
            let rim = Color32::from_white_alpha((26. + 64. * b.lit) as u8).gamma_multiply(alpha);
            painter.rect_stroke(rect, b.radius, Stroke::new(1_f32, rim), egui::StrokeKind::Inside);
            // A brighter top edge, as light catches glass.
            if b.lit > 0.01 {
                let top_edge = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + rect.height() * 0.5));
                painter.with_clip_rect(top_edge).rect_stroke(rect, b.radius, Stroke::new(1_f32, Color32::from_white_alpha((70. * b.lit * alpha) as u8)), egui::StrokeKind::Inside);
            }
            crate::buttons::focus_ring(ui, &response, rect, b.radius);

            let at = rect.min + b.pad;
            // Old lines rest in a pale shade of the song's colour; the sung one starts quieter and
            // fills with the colour itself, letter by letter.
            let resting = theme::mix(paints.text.gamma_multiply(0.82), paints.rest, b.lit);
            let reached = match &b.pace { Some(p) if animate && active == Some(b.index) => { let since = (position - lines[b.index].time) as f32; if since < p.length { moving = true; } p.reached(since) } _ => f32::MAX };
            let side = |l: &Laid| if l.rtl() { rect.right() - b.pad.x - l.size().x } else { at.x };
            script::paint_swollen(&painter, &b.galley, Pos2::new(side(&b.galley), at.y), &b.widths, max_bubble - 2. * b.pad.x, script::Swell { forces: &self.stressed.word(b.index, 0, lines[b.index].text.chars().count()), most: 0.24 }, |letter| theme::mix(resting, paints.sung, b.lit * smoothstep((reached - letter) / FEATHER + 0.5)).gamma_multiply(alpha));
            if let Some(under) = &b.under {
                let tone = theme::mix(color::TEXT_3, color::TEXT_2, b.lit).gamma_multiply(alpha);
                script::paint(&painter, under, Pos2::new(side(under), at.y + b.galley.size().y + UNDER), &[], 0., |_| tone);
            }
        }

        // Typing bubble: three dots that pulse in turn, on the side that sings next.
        if typing_lit > 0.01 {
            let right = typing.map_or(true, |t| side[t]);
            let size = Vec2::new(64., typing_h);
            let x = if right { column.right() - size.x } else { column.left() };
            let rect = Rect::from_min_size(Pos2::new(x, column.bottom() - size.y + (1. - typing_lit) * 16.), size);
            painter.rect_filled(rect, size.y * 0.5, Color32::from_white_alpha((20. * typing_lit) as u8));
            painter.rect_stroke(rect, size.y * 0.5, Stroke::new(1_f32, Color32::from_white_alpha((30. * typing_lit) as u8)), egui::StrokeKind::Inside);
            for dot in 0..3 {
                let phase = if animate { ((now * 3.2 - dot as f64 * 0.55).sin() as f32 * 0.5 + 0.5).powf(1.6) } else { 0.5 };
                let c = Pos2::new(rect.center().x + (dot as f32 - 1.) * 13., rect.center().y - 2. * phase);
                painter.circle_filled(c, 3.6, theme::mix(color::TEXT_3, color::TEXT, phase).gamma_multiply(typing_lit));
            }
            if animate { moving = true; }
        }

        if let Some(time) = seek {
            self.lyrics_manual_until = 0.;
            self.seek_to_words(time);
        }
        if animate && (moving || typing_lit > 0.01) { ctx.request_repaint(); }
        else { self.wake_for_next_line(&ctx, &lines, active, position); }
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Line { Line { text: text.into(), ..Default::default() } }

    #[test]
    fn lines_take_turns_in_pairs_and_ad_libs_answer_from_the_other_side() {
        let lines = [line("one"), line("two"), line("(yeah)"), line("three"), line("four"), line("five")];
        assert_eq!(sides(&lines), vec![true, true, false, false, false, true]);
        let lines = [line("one"), line("(uh)"), line("two")];
        assert_eq!(sides(&lines), vec![true, false, true]);
    }

    #[test]
    fn a_break_types_on_the_side_of_the_next_line() {
        let lines = [line(""), line("first"), line(""), line("second")];
        assert_eq!(typing_for(&lines, None), Some(1));
        assert_eq!(typing_for(&lines, Some(2)), Some(3));
        assert_eq!(typing_for(&lines, Some(1)), None);
    }
}
