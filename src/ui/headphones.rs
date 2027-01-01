//! The headphones in use: their row in Settings and in Audio & effects, and the window to
//! choose them in.
use super::overlays::{dialog_frame, dialog_title, SCROLL};
use crate::buttons::{self, Kind};
use crate::presets::{self, Entry};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::SkewPlay;
use eframe::egui::{self, Color32, Pos2, Vec2};

const OPRA: &str = "https://github.com/opra-project/OPRA";
/// Models shown at once. Typing more words finds the others.
const SHOWN: usize = 40;

impl SkewPlay {
    /// Tells the headphones and the lights what sounds now.
    pub(crate) fn follow_sound(&mut self, ctx: &egui::Context) {
        self.headphones.follow(&self.snapshot.audio.active);
        let s = &self.snapshot;
        let playing = s.playing && !s.preparing && s.current.is_some();
        let colors = s.current.is_some().then_some([self.target_accent, self.target_secondary]);
        let delay = self.sound_delay() / 1000.;
        // Spotify's player keeps its sound to itself, so there are no beats to follow.
        self.lights.follow(colors, playing, !self.snapshot.spotify, delay);
        if let Some(rest) = self.lights.lingers() { ctx.request_repaint_after(rest + std::time::Duration::from_millis(50)); }
    }
    pub(crate) fn headphone_row(&mut self, ui: &mut egui::Ui) {
        let h = &mut self.headphones;
        ui.label(text("Headphones", Type::BodyStrong));
        ui.add_space(space::S);
        if h.output().is_empty() {
            note(ui, "Play a song first. Then choose your model here, and its sound is evened out.");
            return;
        }
        let choice = h.choice().cloned();
        let (mut on, mut ask, mut remove) = (choice.as_ref().is_some_and(|c| c.on), false, false);
        let before = on;
        match &choice {
            None => {
                ask = buttons::pill(ui, None, "Choose your headphones", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked();
                note(ui, "Ready equalizer settings that even out how your model sounds, remembered for each output.");
            }
            Some(c) => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::L;
                    if let Some(curve) = &h.curve { graph(ui, curve, on); }
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(text(&c.model, Type::Body)).truncate());
                        if !c.variant.is_empty() { ui.label(text(&c.variant, Type::Caption)); }
                        ui.label(text(format!("By {}", h.credit), Type::Caption));
                        ui.add_space(space::S);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = space::S;
                            let word = if on { "On" } else { "Off" };
                            buttons::switch(ui, &mut on, word);
                            ui.add_space(space::S);
                            ask = buttons::pill(ui, None, "Change", Kind::Secondary, Vec2::new(0., size::HIT)).clicked();
                            remove = buttons::pill(ui, None, "Remove", Kind::Ghost, Vec2::new(0., size::HIT)).clicked();
                        });
                    });
                });
                note(ui, &format!("For {}. Songs play a little quieter with it, so that nothing distorts.", h.output()));
            }
        }
        if on != before { h.turn(on); }
        if remove { h.choose(None); }
        if ask { h.ask(); }
    }
    pub(crate) fn headphone_dialog(&mut self, ctx: &egui::Context) {
        let Some(picker) = &mut self.headphones.picker else { return };
        let (mut open, mut chosen) = (true, None);
        let modal = egui::Modal::new(egui::Id::new("headphones")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(480.);
            ui.set_max_height(ctx.content_rect().height() - 60.);
            dialog_title(ui, "Your headphones", "Equalizer settings made for your model", &mut open);
            let typed = buttons::field(ui, egui::TextEdit::singleline(&mut picker.question).id(egui::Id::new("headphones-question")).char_limit(80).desired_width(440.).margin(egui::Margin::symmetric(16, 9)).font(font(Type::Body)).hint_text(egui::RichText::new("Model, such as WH-1000XM4").color(color::TEXT_2)));
            if std::mem::take(&mut picker.fresh) { typed.request_focus(); }
            if picker.asked.as_ref() != Some(&picker.question) {
                (picker.found, picker.count) = presets::find(&picker.question, SHOWN);
                picker.asked = Some(picker.question.clone());
            }
            ui.add_space(space::M);
            let height = (ctx.content_rect().height() - 360.).clamp(120., 340.);
            egui::ScrollArea::vertical().id_salt("headphones-found").auto_shrink([false, false]).max_height(height).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - SCROLL);
                ui.spacing_mut().item_spacing.y = 2.;
                if picker.question.trim().is_empty() {
                    if let Some(guess) = picker.guess {
                        ui.label(text("This looks like yours", Type::Caption));
                        if model(ui, guess) { chosen = Some(guess); }
                    } else { note(ui, "Type the maker or the model."); }
                } else if picker.found.is_empty() {
                    note(ui, "No settings for this model yet.");
                }
                for e in &picker.found { if model(ui, *e) { chosen = Some(*e); } }
                if picker.count > picker.found.len() { note(ui, &format!("{} more. Type more of the name.", picker.count - picker.found.len())); }
            });
            ui.add_space(space::L);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::M;
                ui.add(egui::Image::new(&logo(ctx)).fit_to_exact_size(Vec2::new(66., 26.)).tint(color::TEXT_2)).on_hover_text("OPRA");
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(text("OPRA is an open directory of headphones and their equalizer curves, made by its community.", Type::Caption)).wrap());
                    if buttons::link(ui, "About OPRA ↗").clicked() { let _ = webbrowser::open(OPRA); }
                });
            });
        });
        if let Some(e) = chosen { self.headphones.choose(Some(e)); }
        if !open || chosen.is_some() || modal.should_close() { self.headphones.picker = None; }
    }
}

/// A model to choose, with who made its settings.
fn model(ui: &mut egui::Ui, e: Entry) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 50.), egui::Sense::click());
    let name = if e.variant.is_empty() { e.model.to_owned() } else { format!("{} · {}", e.model, e.variant) };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    if !ui.is_rect_visible(r) { return response.clicked(); }
    buttons::surface(ui, r, &response, false, radius::M);
    let p = ui.painter();
    theme::paint_line(p, Pos2::new(r.left() + 12., r.top() + 16.), egui::Align2::LEFT_CENTER, &name, font(Type::Body), color::TEXT, r.width() - 24.);
    theme::paint_line(p, Pos2::new(r.left() + 12., r.top() + 35.), egui::Align2::LEFT_CENTER, &format!("By {}", e.credit()), font(Type::Caption), color::TEXT_2, r.width() - 24.);
    buttons::focus_ring(ui, &response, r, radius::M);
    response.clicked()
}
/// What the settings raise and lower, from the lowest pitch to the highest.
fn graph(ui: &mut egui::Ui, curve: &presets::Curve, on: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(170., 84.), egui::Sense::hover());
    let p = ui.painter();
    p.rect(r, radius::M, theme::card().0, egui::Stroke::new(1_f32, theme::card().1), egui::StrokeKind::Inside);
    let inner = r.shrink(10.);
    // The middle of the picture is the curve's own, as the whole sits lower to leave room.
    let all: Vec<f32> = (0..=60).map(|i| curve.response(20. * 1000f32.powf(i as f32 / 60.))).collect();
    let (low, high) = all.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let (middle, span) = ((low + high) * 0.5, (high - low).max(12.));
    let points: Vec<Pos2> = all.iter().enumerate().map(|(i, v)| Pos2::new(egui::lerp(inner.x_range(), i as f32 / 60.), inner.center().y - (v - middle) / span * inner.height())).collect();
    for x in [1. / 3., 2. / 3.] { let x = egui::lerp(inner.x_range(), x); p.line_segment([Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())], egui::Stroke::new(1_f32, color::STROKE)); }
    p.line(points, egui::Stroke::new(2_f32, if on { theme::accent(ui.ctx()) } else { color::TEXT_3 }));
}
fn logo(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("opra-logo");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) { return t; }
    let picture = image::load_from_memory(include_bytes!("../../assets/headphones/opra.png")).map(|i| i.to_rgba8()).unwrap_or_default();
    let t = ctx.load_texture("opra-logo", egui::ColorImage::from_rgba_unmultiplied([picture.width() as usize, picture.height() as usize], &picture), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}
fn note(ui: &mut egui::Ui, words: &str) { ui.add_space(space::XXS); ui.add(egui::Label::new(text(words, Type::Caption)).wrap()); }
