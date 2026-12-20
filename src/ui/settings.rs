//! Settings: the glass style, motion, how Now Playing opens, and where downloads are saved.
use crate::buttons::{self, Kind};
use crate::icons::Icon;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::Nigtube;
use eframe::egui::{self, Pos2, Rect, Vec2};

impl Nigtube {
    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        super::page_header(ui, "Settings", Some("Look, playback and downloads"), false);
        let before = (self.liquid, self.live, self.fullscreen_now_playing, self.lyrics_thread);

        section(ui, "Glass style");
        if self.shader.is_none() {
            note(ui, "Glass needs OpenGL 3.3 graphics, so NIGTUBE is using solid panels on this computer.");
        } else {
            note(ui, "How the floating panels look. While a song plays, its cover, blurred, lights the backdrop behind them.");
            ui.add_space(space::M);
            let width = ui.available_width().min(760.);
            let card_w = ((width - space::L) * 0.5).max(220.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::L;
                if style_card(ui, card_w, "Frosted glass", "Milky, softly blurred panels that keep the focus on text.", !self.liquid, false) { self.liquid = false; }
                if style_card(ui, card_w, "Liquid glass", "Clear panels with lens-like edges that bend and catch the light.", self.liquid, true) { self.liquid = true; }
            });
        }
        ui.add_space(space::XL);
        buttons::switch(ui, &mut self.live, "Animations");
        note(ui, "Turn off to stop playing indicators, loading shimmer and transitions from moving.");
        ui.add_space(space::M);
        if buttons::pill(ui, None, "Replay logo intro", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() {
            self.intro_started = None;
            self.intro_finished = false;
        }

        section(ui, "Now Playing");
        buttons::switch(ui, &mut self.fullscreen_now_playing, "Open Now Playing in full screen");
        note(ui, "Off, Now Playing opens inside the window. Press F11 or the Full screen button at any time; Esc leaves full screen.");
        ui.add_space(space::M);
        buttons::switch(ui, &mut self.lyrics_thread, "Show lyrics as a text thread");
        note(ui, "Off, lyrics float in large lines that follow the song. Full screen always uses the large lines.");

        section(ui, "Downloads");
        ui.label(text("Save downloads to", Type::BodyStrong));
        ui.add_space(space::XXS);
        ui.add(egui::Label::new(text(self.snapshot.folder.clone(), Type::Label)).truncate());
        ui.add_space(space::M);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if cfg!(windows) && buttons::pill(ui, Some(Icon::Folder), "Change folder…", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { self.choose_download_folder(); }
            if buttons::pill(ui, None, "Open folder", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() {
                #[cfg(feature = "desktop")] crate::native::folder();
            }
            #[cfg(feature = "desktop")]
            if crate::native::custom_download_folder() && buttons::pill(ui, None, "Use Downloads folder", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() {
                crate::native::set_download_folder(None);
                self.snapshot = crate::native::snapshot();
            }
        });
        note(ui, "Songs are saved as M4A (AAC audio), which NIGTUBE and most music players open. Songs already saved stay where they are.");

        if before != (self.liquid, self.live, self.fullscreen_now_playing, self.lyrics_thread) { self.save_preferences(); }
    }

    /// Opens the system folder picker off the UI thread; the choice arrives as a message.
    pub(crate) fn choose_download_folder(&mut self) {
        #[cfg(feature = "desktop")]
        {
            let tx = self.tx.clone();
            std::thread::spawn(move || { let _ = tx.send(crate::Message::Folder(crate::native::pick_download_folder())); });
        }
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(space::XXL);
    ui.label(text(title, Type::Title));
    ui.add_space(space::S);
}

fn note(ui: &mut egui::Ui, words: &str) {
    ui.add_space(space::XXS);
    ui.add(egui::Label::new(text(words, Type::Caption)).wrap());
}

/// One glass style as a selectable card, with a small swatch of the look. Returns true when
/// clicked.
fn style_card(ui: &mut egui::Ui, width: f32, title: &str, words: &str, selected: bool, liquid: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::new(width, 112.), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, title));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
    let accent = theme::accent(ui.ctx());
    let p = ui.painter();
    p.rect_filled(r, radius::L, theme::mix(color::FIELD, color::SURFACE_STRONG, 0.4 + 0.3 * hover));
    p.rect_stroke(r, radius::L, egui::Stroke::new(if selected { 2_f32 } else { 1_f32 }, if selected { accent } else { color::STROKE }), egui::StrokeKind::Inside);
    // Swatch: a pane over a coloured blur, frosted (milky) or liquid (clear, bright rim).
    let swatch = Rect::from_min_size(r.min + Vec2::new(16., 16.), Vec2::new(80., 80.));
    p.rect_filled(swatch, radius::M, accent.gamma_multiply(0.55));
    p.circle_filled(swatch.left_top() + Vec2::new(22., 24.), 20., theme::mix(accent, egui::Color32::WHITE, 0.3).gamma_multiply(0.7));
    let pane = swatch.shrink(12.);
    if liquid {
        p.rect_filled(pane, radius::M, egui::Color32::from_white_alpha(10));
        p.rect_stroke(pane, radius::M, egui::Stroke::new(2_f32, egui::Color32::from_white_alpha(150)), egui::StrokeKind::Inside);
        p.line_segment([pane.left_top() + Vec2::new(8., 3.), pane.right_top() + Vec2::new(-8., 3.)], egui::Stroke::new(1.5_f32, egui::Color32::from_white_alpha(200)));
    } else {
        p.rect_filled(pane, radius::M, egui::Color32::from_rgba_unmultiplied(210, 215, 225, 120));
        p.rect_stroke(pane, radius::M, egui::Stroke::new(1_f32, egui::Color32::from_white_alpha(70)), egui::StrokeKind::Inside);
    }
    let x = swatch.right() + 16.;
    let w = r.right() - x - 16.;
    theme::paint_line(p, Pos2::new(x, r.top() + 22.), egui::Align2::LEFT_TOP, title, font(Type::BodyStrong), color::TEXT, w - 24.);
    let galley = p.layout(words.to_owned(), font(Type::Caption), color::TEXT_2, w);
    p.galley(Pos2::new(x, r.top() + 46.), galley, color::TEXT_2);
    // Radio mark.
    let mark = Pos2::new(r.right() - 22., r.top() + 30.);
    p.circle_stroke(mark, 8., egui::Stroke::new(1.5_f32, if selected { accent } else { color::TEXT_3 }));
    if selected { p.circle_filled(mark, 4.5, accent); }
    buttons::focus_ring(ui, &response, r, radius::L);
    response.clicked()
}
