//! Timing a song's words by tapping along.
use super::overlays::{dialog_frame, dialog_title};
use crate::buttons::{self, Kind, Tip};
use crate::icons::Icon;
use crate::tapsync::{Tap, SOURCE};
use crate::theme::{self, color, font, radius, space, text, Type};
use crate::{lyrics, SkewPlay};
use eframe::egui::{self, Align2, Color32, Key, Modifiers, Pos2, Rect, Vec2};

const WIDTH: f32 = 560.;

impl SkewPlay {
    /// Whether the words shown were timed here.
    pub(crate) fn timed_here(&self) -> bool { self.lyrics.as_ref().is_some_and(|l| l.source == SOURCE) }
    pub(crate) fn start_tapping(&mut self) {
        let Some(track) = self.snapshot.current.clone() else { return };
        // The words as they are, not starred out.
        let text = lyrics::kept(&track.id).or_else(|| self.lyrics.clone()).map(|l| if l.plain.trim().is_empty() { l.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n") } else { l.plain }).unwrap_or_default();
        self.tap = Some(Tap::new(&track.id, &text));
    }
    /// Takes the keys before they start or stop the song.
    fn tap_keys(&mut self, ctx: &egui::Context) -> (bool, bool, bool) {
        let pressed = |key| ctx.input_mut(|i| {
            // Held down, a key repeats. Only the first counts.
            let first = i.events.iter().any(|e| matches!(e, egui::Event::Key { key: k, pressed: true, repeat: false, .. } if *k == key));
            i.consume_key(Modifiers::NONE, key); first
        });
        (pressed(Key::Space), pressed(Key::Enter), pressed(Key::Backspace))
    }
    /// Called before the other shortcuts. `true` while the keys are the taps'.
    pub(crate) fn tapping_keys(&mut self, ctx: &egui::Context) -> bool {
        if self.mini.is_some() || !self.tap.as_ref().is_some_and(|t| t.tapping) { return false; }
        let (tap, rest, undo) = self.tap_keys(ctx);
        self.tap_now(tap, rest, undo);
        true
    }
    fn tap_now(&mut self, tap: bool, rest: bool, undo: bool) {
        // What is heard now, without the shift the old timing needed.
        let now = self.lyrics_time() - self.lyrics_offset;
        let playing = self.snapshot.playing;
        let Some(t) = &mut self.tap else { return };
        if tap && playing { t.tap(now); }
        if rest && playing { t.rest(now); }
        if undo { if let Some(at) = t.undo() { self.seek((at - 3.).max(0.)); } }
    }
    fn begin_tapping(&mut self) {
        if !self.tap.as_mut().is_some_and(Tap::start) { return; }
        self.seek(0.);
        if !self.snapshot.playing { self.play_pause(); }
    }
    fn keep_taps(&mut self) {
        let (Some(t), Some(track)) = (self.tap.take(), self.snapshot.current.clone()) else { return };
        let (title, artist) = lyrics::clean(&track);
        let words = t.lyrics(&title, &artist);
        if self.preview_path.is_none() { lyrics::store::save(&t.id, &words); }
        self.set_lyrics_offset(0.);
        self.lyrics_error.clear();
        self.lyrics_loading = false;
        self.lyrics = Some(self.shown(words));
        self.show_notice("Saved. These words now follow your taps.", None);
    }

    pub(crate) fn tap_dialog(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.tap else { return };
        if self.mini.is_some() { return; }
        if self.snapshot.current.as_ref().is_none_or(|c| c.id != t.id) { self.tap = None; self.show_notice("The song changed, so its words were not timed.", None); return; }
        if t.finished() { self.keep_taps(); return; }
        let mut open = true;
        let tapping = t.tapping;
        egui::Modal::new(egui::Id::new("tap-sync")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(170)).show(ctx, |ui| {
            let width = WIDTH.min(ctx.content_rect().width() - 80.);
            ui.set_width(width);
            dialog_title(ui, "Time the words yourself", "", &mut open);
            if tapping { self.tap_along(ui, width); } else { self.tap_words(ui, width); }
        });
        if !open || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) { self.tap = None; }
    }

    fn tap_words(&mut self, ui: &mut egui::Ui, width: f32) {
        let Some(t) = &mut self.tap else { return };
        ui.label(text("Check the words, one line for each line that is sung. Then the song plays from the start, and you tap as each one begins.", Type::Body));
        ui.add_space(space::M);
        let tall = (ui.ctx().content_rect().height() - 400.).clamp(120., 300.);
        egui::Frame::new().fill(color::FIELD).corner_radius(radius::XL).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(tall).min_scrolled_height(tall).auto_shrink([false, false]).show(ui, |ui| {
                ui.add_sized(Vec2::new(ui.available_width() - 12., tall), egui::TextEdit::multiline(&mut t.text).id(egui::Id::new("tap-text")).char_limit(20_000).frame(false).font(font(Type::Body)).hint_text(egui::RichText::new("Type or paste the words here").color(color::TEXT_3)));
            });
        });
        ui.add_space(space::M);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            if buttons::chip(ui, "Line by line", !t.by_word).clicked() { t.by_word = false; }
            if buttons::chip(ui, "Word by word", t.by_word).tip("More work, but every word lights up exactly when you tap it").clicked() { t.by_word = true; }
        });
        let empty = t.text.trim().is_empty();
        ui.add_space(space::M);
        if !self.snapshot.spotify { self.speed_slider(ui, width); ui.add_space(space::M); }
        if ui.add_enabled_ui(!empty, |ui| buttons::pill(ui, Some(Icon::Play), "Play and tap", Kind::Primary, Vec2::new(width, 44.))).inner.clicked() { self.begin_tapping(); }
    }

    fn tap_along(&mut self, ui: &mut egui::Ui, width: f32) {
        let Some(t) = &self.tap else { return };
        let (area, hit) = ui.allocate_exact_size(Vec2::new(width, 210.), egui::Sense::click());
        let accent = theme::accent(ui.ctx());
        let painter = ui.painter().clone();
        painter.rect_filled(area, radius::XL, if hit.is_pointer_button_down_on() { theme::mix(color::FIELD, accent, 0.25) } else { color::FIELD });
        if let Some((line, said)) = t.next() {
            let inner = width - 48.;
            let at = |y: f32| Pos2::new(area.center().x, area.top() + y);
            if line > 0 { if let Some(l) = t.line(line - 1) { theme::paint_line(&painter, at(34.), Align2::CENTER_CENTER, l, font(Type::Body), color::TEXT_3, inner); } }
            let whole = t.line(line).unwrap_or_default();
            let large = egui::FontId::proportional(28.);
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = inner; job.halign = egui::Align::Center;
            let (sung, rest) = whole.split_at(said);
            for (part, tone) in [(sung, accent), (rest, color::TEXT)] { job.append(part, 0., egui::TextFormat::simple(large.clone(), tone)); }
            let words = ui.fonts_mut(|f| f.layout_job(job));
            painter.galley(at(96. - words.size().y * 0.5), words, color::TEXT);
            if let Some(l) = t.line(line + 1) { theme::paint_line(&painter, at(160.), Align2::CENTER_CENTER, l, font(Type::Body), color::TEXT_2, inner); }
        }
        let part = t.done() as f32 / t.count().max(1) as f32;
        let bar = Rect::from_min_size(Pos2::new(area.left() + 24., area.bottom() - 18.), Vec2::new(width - 48., 4.));
        painter.rect_filled(bar, 2., color::SKELETON);
        painter.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * part, 4.)), 2., accent);
        let waiting = !t.open(self.lyrics_time() - self.lyrics_offset);
        let what = if t.by_word { "word" } else { "line" };
        ui.add_space(space::S);
        ui.vertical_centered(|ui| ui.label(text(&if !self.snapshot.playing { "Paused. Press play to go on.".to_owned() } else if waiting { "Playing that part again…".into() } else { format!("Press Space, or click the words, as each {what} begins.") }, Type::Body)));
        ui.add_space(space::M);
        let (mut rest, mut undo) = (false, false);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if buttons::pill(ui, None, if self.snapshot.playing { "Pause" } else { "Play" }, Kind::Secondary, Vec2::new(84., 36.)).clicked() { self.play_pause(); }
            undo = buttons::pill(ui, None, "Take back", Kind::Secondary, Vec2::new(0., 36.)).tip("Backspace. The song goes back three seconds.").clicked();
            rest = buttons::pill(ui, None, "Singing stops", Kind::Secondary, Vec2::new(0., 36.)).tip("Enter. For a part without words.").clicked();
            ui.label(text(&format!("{}  /  {}", crate::fmt(self.position()), crate::fmt(self.snapshot.duration)), Type::Label));
        });
        self.tap_now(hit.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()), rest, undo);
        ui.ctx().request_repaint();
    }
}
