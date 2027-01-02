//! Audio & effects: where the sound goes, and what is done to it on its way.
use super::overlays::{dialog_frame, dialog_title, SCROLL};
#[cfg(feature = "desktop")]
use crate::native;
use crate::buttons::{self, Kind, Tip};
use crate::icons::{self, Icon};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{audio, SkewPlay};
use eframe::egui::{self, Align, Align2, Color32, Layout, Pos2, Rect, Stroke, Vec2};

const WIDE: f32 = 672.;
const NAMES: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

/// What the ten points make between them: a line through all of them that never swings further out
/// than they are.
fn between(bands: &[f32; 10], at: f32) -> f32 {
    let at = at.clamp(0., 9.);
    let i = (at as usize).min(8);
    let t = at - i as f32;
    let step = |n: usize| bands[n + 1] - bands[n];
    let slope = |n: usize| {
        if n == 0 || n == 9 { return 0.; }
        let (a, b) = (step(n - 1), step(n));
        if a * b <= 0. { 0. } else { 2. * a * b / (a + b) }
    };
    let (a, b, m, n) = (bands[i], bands[i + 1], slope(i), slope(i + 1));
    let (t2, t3) = (t * t, t * t * t);
    (2. * t3 - 3. * t2 + 1.) * a + (t3 - 2. * t2 + t) * m + (3. * t2 - 2. * t3) * b + (t3 - t2) * n
}

/// One of the two tiles at the top: a sign, a name and what is chosen. `end` is kept free at its right.
fn tile(ui: &mut egui::Ui, icon: Icon, name: &str, chosen: &str, width: f32, end: f32) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(Vec2::new(width, 64.), egui::Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("tile"), response.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response)), ui.style().animation_time);
    let p = ui.painter();
    p.rect_filled(r, radius::XL, Color32::from_white_alpha((14. + 12. * hover) as u8));
    icons::paint(p, Rect::from_center_size(Pos2::new(r.left() + 32., r.center().y), Vec2::splat(20.)), icon, color::TEXT);
    let x = r.left() + 60.;
    let room = r.right() - end - 16. - x;
    theme::paint_line(p, Pos2::new(x, r.center().y - 1.), Align2::LEFT_BOTTOM, name, font(Type::Caption), color::TEXT_2, room);
    theme::paint_line(p, Pos2::new(x, r.center().y + 1.), Align2::LEFT_TOP, chosen, font(Type::BodyStrong), color::TEXT, room);
    buttons::focus_ring(ui, &response, r, radius::XL);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{name}: {chosen}")));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A slider under its name and value.
fn knob(ui: &mut egui::Ui, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, percent: bool, width: f32) -> bool {
    ui.allocate_ui_with_layout(Vec2::new(width, 54.), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        let (r, _) = ui.allocate_exact_size(Vec2::new(width, 18.), egui::Sense::hover());
        ui.painter().text(r.left_center() + Vec2::new(4., 0.), Align2::LEFT_CENTER, name, font(Type::Label), color::TEXT);
        let says = if *value <= 0.005 { "Off".to_owned() } else if percent { format!("{:.0} %", *value / *range.end() * 100.) } else { format!("+{value:.1} dB") };
        ui.painter().text(r.right_center() - Vec2::new(4., 0.), Align2::RIGHT_CENTER, says, font(Type::Caption), color::TEXT_2);
        let (from, to) = (*range.start(), *range.end());
        let bar = buttons::bar_slider(ui, egui::Id::new(("knob", name)), value, range, width, name);
        let part = ((*value - from) / (to - from)).clamp(0., 1.);
        ui.painter().circle_filled(Pos2::new(bar.rect.left() + 4. + part * (bar.rect.width() - 8.), bar.rect.center().y), 6., color::TEXT);
        bar.changed()
    }).inner
}

/// The ten bands as one line to draw with the pointer. `over` is what the headphones' own settings
/// do, shown behind it. True while it is changed.
fn curve(ui: &mut egui::Ui, tall: f32, bands: &mut [f32; 10], on: bool, over: Option<&crate::presets::Curve>) -> bool {
    const MOST: f32 = 12.;
    let (whole, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), tall), egui::Sense::hover());
    let inner = Rect::from_min_max(whole.min + Vec2::new(44., 18.), whole.max - Vec2::new(28., 34.));
    let x = |i: f32| inner.left() + inner.width() * i / 9.;
    let y = |v: f32| inner.center().y - v / MOST * inner.height() * 0.5;
    let wide = inner.width() / 9.;
    let mut changed = false;
    let accent = theme::accent(ui.ctx());
    let lit = ui.ctx().animate_bool_with_time(ui.id().with("curve-on"), on, ui.style().animation_time * 2.);
    let line = icons::lerp(color::TEXT_DISABLED, accent, lit);
    ui.painter().rect_filled(whole, radius::XL, theme::group());
    for v in [MOST, 0., -MOST] {
        ui.painter().hline(inner.x_range(), y(v), Stroke::new(1_f32, Color32::from_white_alpha(if v == 0. { 34 } else { 14 })));
        ui.painter().text(Pos2::new(whole.left() + 32., y(v)), Align2::RIGHT_CENTER, if v == 0. { "0".to_owned() } else { format!("{v:+.0}") }, font(Type::Caption), color::TEXT_3);
    }
    // Every band is worked over its whole height, so that it can't be missed.
    let places: Vec<egui::Response> = (0..10).map(|i| {
        let place = Rect::from_center_size(Pos2::new(x(i as f32), whole.center().y), Vec2::new(wide, whole.height()));
        let mut r = ui.interact(place, ui.id().with(("band", i)), egui::Sense::click_and_drag());
        if r.dragged() || r.clicked() {
            if let Some(p) = r.interact_pointer_pos() {
                let v = ((inner.center().y - p.y) / (inner.height() * 0.5) * MOST).clamp(-MOST, MOST);
                let v = (v * 2.).round() * 0.5;
                if v != bands[i] { bands[i] = v; r.mark_changed(); }
            }
        }
        if r.double_clicked() { bands[i] = 0.; r.mark_changed(); }
        if r.has_focus() {
            let id = r.id;
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { vertical_arrows: true, ..Default::default() }));
            let steps = ui.input(|i| i.num_presses(egui::Key::ArrowUp) as f32 - i.num_presses(egui::Key::ArrowDown) as f32);
            if steps != 0. { bands[i] = (bands[i] + steps * 0.5).clamp(-MOST, MOST); r.mark_changed(); }
        }
        r.widget_info(|| egui::WidgetInfo::slider(true, bands[i] as f64, format!("{} hertz", NAMES[i])));
        changed |= r.changed();
        r.on_hover_cursor(egui::CursorIcon::ResizeVertical)
    }).collect();
    // It glides to a preset instead of jumping there.
    let held = places.iter().any(|r| r.dragged());
    let id = ui.id().with("curve-glide");
    let mut shown = ui.ctx().data(|d| d.get_temp::<[f32; 10]>(id)).unwrap_or(*bands);
    let keep = if held || ui.style().animation_time <= 0. { 0. } else { (-ui.input(|i| i.stable_dt).min(0.1) / 0.05).exp() };
    for (s, b) in shown.iter_mut().zip(*bands) { *s = b + (*s - b) * keep; if (*s - b).abs() < 0.02 { *s = b; } }
    if shown != *bands { ui.ctx().request_repaint(); }
    ui.ctx().data_mut(|d| d.insert_temp(id, shown));
    let p = ui.painter();
    if let Some(over) = over {
        let all: Vec<f32> = (0..=72).map(|i| over.response(31. * 2f32.powf(i as f32 / 8.))).collect();
        let middle = all.iter().sum::<f32>() / all.len() as f32;
        let points: Vec<Pos2> = all.iter().enumerate().map(|(i, v)| Pos2::new(x(i as f32 / 8.), y((v - middle).clamp(-MOST, MOST)))).collect();
        p.extend(egui::Shape::dashed_line(&points, Stroke::new(1.5_f32, Color32::from_white_alpha(80)), 5., 5.));
    }
    let points: Vec<Pos2> = (0..=108).map(|i| { let at = i as f32 / 12.; Pos2::new(x(at), y(between(&shown, at))) }).collect();
    let mut under = egui::Mesh::default();
    for q in &points {
        let n = under.vertices.len() as u32;
        let strong = ((q.y - y(0.)).abs() / (inner.height() * 0.5)).min(1.);
        under.colored_vertex(*q, line.gamma_multiply(0.10 + 0.28 * strong));
        under.colored_vertex(Pos2::new(q.x, y(0.)), line.gamma_multiply(0.03));
        if n >= 2 { under.add_triangle(n - 2, n - 1, n); under.add_triangle(n - 1, n, n + 1); }
    }
    p.add(under);
    p.line(points, Stroke::new(2.5_f32, line));
    for (i, r) in places.iter().enumerate() {
        let near = ui.ctx().animate_bool_with_time(r.id.with("near"), r.hovered() || r.dragged() || r.has_focus(), ui.style().animation_time);
        let c = Pos2::new(x(i as f32), y(shown[i]));
        p.circle_filled(c + Vec2::new(0., 1.), 6.5 + 2. * near, Color32::from_black_alpha(90));
        p.circle_filled(c, 5.5 + 2. * near, icons::lerp(color::TEXT_2, Color32::WHITE, lit.max(near)));
        if r.has_focus() { p.circle_stroke(c, 11., Stroke::new(2_f32, color::FOCUS)); }
        p.text(Pos2::new(c.x, whole.bottom() - 16.), Align2::CENTER_CENTER, NAMES[i], font(Type::Caption), icons::lerp(color::TEXT_3, color::TEXT, near));
        if r.dragged() || (r.hovered() && !held) { buttons::bubble(ui, r, c.x, c.y - 14., &format!("{:+.1} dB", bands[i])); }
    }
    changed
}

impl SkewPlay {
    pub(crate) fn audio_panel(&mut self, ctx: &egui::Context) {
        let mut open = self.audio_settings;
        #[cfg(all(windows, feature = "desktop"))]
        let elsewhere = crate::embedded::active();
        #[cfg(not(all(windows, feature = "desktop")))]
        let elsewhere = false;
        if elsewhere || self.snapshot.spotify {
            let spotify = self.snapshot.spotify;
            let modal = egui::Modal::new(egui::Id::new("online-audio")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
                ui.set_width(440.);
                dialog_title(ui, "Audio and effects", if spotify { "Spotify plays through its own player" } else { "This song plays in the online player" }, &mut open);
                #[cfg(feature = "desktop")]
                if spotify {
                    super::spotify::spotify_quality(ui);
                    ui.add_space(space::L);
                    let mut even = self.snapshot.audio.shape.even;
                    if buttons::switch(ui, &mut even, "Even volume between songs").changed() { self.reshape(|s| s.even = even); }
                    ui.add_space(space::M);
                } else {
                    self.speed_slider(ui, 440.);
                    ui.add_space(space::L);
                }
                ui.add(egui::Label::new(text(if spotify { "The equalizer and the speed work for all other music. Spotify's sound goes to the output Windows uses." } else { "Its sound goes to the output Windows uses. The equalizer works for downloaded songs, and for streamed ones that don't need this player." }, Type::Label)).wrap());
                ui.add_space(space::L);
                if buttons::pill(ui, None, "Windows sound settings", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { let _ = webbrowser::open("ms-settings:sound"); }
            });
            self.audio_settings = open && !modal.should_close();
            return;
        }
        let before = self.audio_form.clone();
        let modal = egui::Modal::new(egui::Id::new("audio-effects")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            let wide = WIDE.min(ctx.content_rect().width() - 96.);
            ui.set_width(wide);
            #[cfg(feature = "desktop")]
            native::devices_shown();
            // A dialog is offered 400 points of height unless told otherwise.
            ui.set_max_height(ctx.content_rect().height() - 60.);
            dialog_title(ui, "Audio and effects", "", &mut open);
            let most = (ctx.content_rect().height() - 150.).max(200.);
            let out = egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(most).show(ui, |ui| {
                // The bar at the side stands beside what scrolls, not on it.
                let tall: f32 = ui.ctx().data(|d| d.get_temp(egui::Id::new("audio-tall"))).unwrap_or(0.);
                if tall > most { ui.set_max_width(wide - SCROLL); }
                let top = ui.cursor().top();
                ui.spacing_mut().item_spacing.y = 0.;
                self.sound_places(ui);
                ui.add_space(space::XL);
                self.effects(ui);
                ui.add_space(space::XL);
                self.more_sound(ui);
                let tall = ui.cursor().top() - top;
                // The end of it stands clear of the edge, where it fades.
                if tall > most { ui.add_space(space::XL); }
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("audio-tall"), tall));
            });
            super::overlays::melt_foot(ui, out.inner_rect, out.content_size.y - out.state.offset.y - out.inner_rect.height());
        });
        self.audio_settings = open && !modal.should_close();
        if self.audio_form != before {
            if audio::PRESETS.contains(&self.audio_form.preset.as_str()) {
                let mut preset = audio::Effects::preset(&self.audio_form.preset);
                preset.enabled = self.audio_form.enabled;
                if preset != self.audio_form { self.audio_form.preset = "Custom".into(); }
            }
            #[cfg(feature = "desktop")]
            native::effects(self.audio_form.clone());
        }
    }

    /// Where the sound goes, and which headphones it is evened out for.
    fn sound_places(&mut self, ui: &mut egui::Ui) {
        let status = self.snapshot.audio.clone();
        let half = (ui.available_width() - space::M) * 0.5;
        let default = status.devices.iter().find(|d| d.is_default).map_or("No device", |d| d.name.as_str()).to_owned();
        let chosen = if status.selected.is_empty() { default.clone() } else { status.devices.iter().find(|d| d.id == status.selected).map_or("Not connected".into(), |d| d.name.clone()) };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::M;
            let output = tile(ui, Icon::Volume, if status.selected.is_empty() { "Output, as in Windows" } else { "Output" }, &chosen, half, 30.);
            icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(output.rect.right() - 24., output.rect.center().y), Vec2::splat(14.)), Icon::ChevronDown, color::TEXT_2);
            egui::Popup::menu(&output).width(half).gap(space::XS).align(egui::RectAlign::BOTTOM_START).show(|ui| {
                ui.set_min_width(half - 12.);
                let mut selected = status.selected.clone();
                egui::ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                    if buttons::select_option(ui, selected.is_empty(), &format!("As in Windows · {default}")).clicked() { selected = String::new(); }
                    for device in &status.devices { if buttons::select_option(ui, selected == device.id, &device.name).clicked() { selected = device.id.clone(); } }
                });
                buttons::menu_separator(ui);
                #[cfg(feature = "desktop")]
                if buttons::menu_item(ui, Some(Icon::Refresh), "Look for devices again").clicked() { native::refresh_outputs(); }
                if buttons::menu_item(ui, Some(Icon::Gear), "Windows sound settings").clicked() { let _ = webbrowser::open("ms-settings:sound"); ui.close(); }
                #[cfg(feature = "desktop")]
                if selected != status.selected { native::output(selected); }
            });
            #[cfg(feature = "desktop")]
            self.headphone_tile(ui, half);
        });
        let says = if status.error.is_empty() && status.straight { self.straight_line() } else if !status.error.is_empty() { format!("⚠  {}", status.error) } else if status.active.is_empty() { String::new() } else if status.format.is_empty() { format!("Playing on {}", status.active) } else { format!("Playing on {} · {}", status.active, status.format) };
        if !says.is_empty() {
            ui.add_space(space::S);
            ui.add(egui::Label::new(text(says, Type::Caption).color(if status.error.is_empty() { color::TEXT_3 } else { color::DANGER })).wrap());
        }
    }

    /// What a song that goes straight to the sound card arrives as.
    fn straight_line(&self) -> String {
        let status = &self.snapshot.audio;
        let mut changes = status.changes();
        #[cfg(feature = "desktop")]
        if self.headphones.choice().is_some_and(|c| c.on) { changes.push("your headphones’ settings"); }
        let how = match changes.split_last() {
            None => "Exactly as in the file".into(),
            Some((one, [])) => format!("Changed only by {one}"),
            Some((last, others)) => format!("Changed only by {} and {last}", others.join(", ")),
        };
        format!("Straight to {} · {}. {how}.", status.active, status.format)
    }
    /// Lossless songs past Windows' mixer.
    pub(crate) fn exact_row(&mut self, ui: &mut egui::Ui) {
        use super::rows::Row;
        if !cfg!(windows) && self.preview_fixture.is_none() { return; }
        let mut on = self.snapshot.audio.exact;
        let note = self.snapshot.audio.note.clone();
        let says = if on && !note.is_empty() { format!("{note} This song plays through Windows’ mixer.") } else { "Sends your FLAC, ALAC and WAV songs straight to the sound card, with up to 24 bits and at their own rate.".to_owned() };
        if Row::new("Exact output for lossless songs", &says).more("Windows otherwise brings every sound to one rate. While such a song plays, other apps can’t be heard; two seconds after you pause, they can again. Songs from YouTube Music aren’t lossless and play as always. Spotify plays through its own player.").switch(ui, &mut on) {
            self.snapshot.audio.exact = on;
            #[cfg(feature = "desktop")] crate::native::exact(on);
        }
    }

    #[cfg(feature = "desktop")]
    fn headphone_tile(&mut self, ui: &mut egui::Ui, width: f32) {
        let h = &mut self.headphones;
        let none = h.output().is_empty();
        let choice = h.choice().cloned();
        let says = match &choice { Some(c) if c.variant.is_empty() => c.model.clone(), Some(c) => format!("{} · {}", c.model, c.variant), None if none => "Play a song first".into(), None => "Choose your model".into() };
        let response = ui.add_enabled_ui(!none, |ui| tile(ui, Icon::Headphones, "Headphones", &says, width, if choice.is_some() { 58. } else { 30. })).inner;
        let Some(c) = choice else {
            if !none { icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(response.rect.right() - 24., response.rect.center().y), Vec2::splat(14.)), Icon::Forward, color::TEXT_2); }
            if response.tip(if none { "Your headphones are remembered for the output they are on, which is known once a song plays." } else { "Evens out how your model sounds, with settings made for it." }).clicked() { h.ask(); }
            return;
        };
        // The switch takes its own clicks, on top of the tile's.
        let place = Rect::from_center_size(Pos2::new(response.rect.right() - 36., response.rect.center().y), Vec2::new(34., size::HIT));
        let switch = ui.interact(place.expand(6.), response.id.with("switch"), egui::Sense::click());
        let mut on = c.on;
        if buttons::switch_in(ui, &switch, place, &mut on, "Even out my headphones") { h.turn(on); }
        egui::Popup::menu(&response).width(width).gap(space::XS).align(egui::RectAlign::BOTTOM_START).show(|ui| {
            ui.set_min_width(width - 12.);
            let about = format!("Settings by {}, for {}. Songs play a little quieter with them, so that nothing distorts.", h.credit, h.output());
            ui.add_space(space::S);
            ui.horizontal(|ui| { ui.add_space(14.); ui.allocate_ui(Vec2::new(width - 44., 20.), |ui| ui.add(egui::Label::new(text(about, Type::Caption)).wrap())); });
            ui.add_space(space::S);
            if buttons::menu_item(ui, Some(Icon::Edit), "Choose another model").clicked() { h.ask(); ui.close(); }
            if buttons::menu_item(ui, Some(Icon::Close), "Without these settings").clicked() { h.choose(None); ui.close(); }
        });
    }

    fn effects(&mut self, ui: &mut egui::Ui) {
        let was = self.audio_form.clone();
        let before = ui.opacity();
        ui.horizontal(|ui| {
            ui.set_height(size::HIT);
            ui.label(text("Equalizer and effects", Type::Headline));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::M;
                let (r, response) = ui.allocate_exact_size(Vec2::new(34., size::HIT), egui::Sense::click());
                buttons::switch_in(ui, &response, r, &mut self.audio_form.enabled, "Equalizer and effects");
                if self.audio_form != (audio::Effects { enabled: self.audio_form.enabled, ..Default::default() }) && buttons::link(ui, "Reset").clicked() {
                    self.audio_form = audio::Effects { enabled: self.audio_form.enabled, ..Default::default() };
                }
            });
        });
        ui.add_space(space::S);
        let preset = self.audio_form.preset.clone();
        // While they are off everything steps back. Touching something turns them on.
        let lit = ui.ctx().animate_bool_with_time(egui::Id::new("effects-lit"), self.audio_form.enabled, ui.style().animation_time * 2.);
        ui.multiply_opacity(0.45 + 0.55 * lit);
        let low = ui.ctx().content_rect().height() < 700.;
        let mut presets = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(space::S);
            for name in audio::PRESETS { if buttons::chip(ui, name, self.audio_form.enabled && preset == name).clicked() { self.audio_form = audio::Effects::preset(name); } }
        };
        if low { egui::ScrollArea::horizontal().id_salt("presets").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| ui.horizontal(presets)); } else { ui.horizontal_wrapped(&mut presets); }
        ui.add_space(space::M);
        let over = self.headphones.choice().is_some_and(|c| c.on).then_some(self.headphones.curve.as_ref()).flatten();
        curve(ui, if low { 130. } else { 200. }, &mut self.audio_form.bands, self.audio_form.enabled, over);
        ui.add_space(space::L);
        let gap = space::L;
        let width = (ui.available_width() - 4. * gap) / 5.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let f = &mut self.audio_form;
            knob(ui, "Bass", &mut f.bass, 0.0..=12.0, false, width);
            knob(ui, "Treble", &mut f.treble, 0.0..=12.0, false, width);
            knob(ui, "Voice", &mut f.voice, 0.0..=6.0, false, width);
            knob(ui, "Width", &mut f.width, 0.0..=1.0, true, width);
            knob(ui, "Reverb", &mut f.reverb, 0.0..=0.5, true, width);
        });
        ui.set_opacity(before);
        // Whoever moves something wants to hear it.
        let now = &mut self.audio_form;
        if now.enabled == was.enabled && *now != was && *now != (audio::Effects { enabled: now.enabled, ..Default::default() }) { now.enabled = true; }
    }

    fn more_sound(&mut self, ui: &mut egui::Ui) {
        super::rows::begin(ui, "");
        super::rows::group(ui, "", |ui| {
            use super::rows::Row;
            let mut speed = self.snapshot.audio.shape.speed * 100.;
            if Row::new("Speed", "").slider(ui, &mut speed, audio::SPEEDS.start() * 100.0..=audio::SPEEDS.end() * 100., " %") {
                let speed = (speed / 5.).round() * 0.05;
                if speed != self.snapshot.audio.shape.speed { self.reshape(|s| s.speed = speed); }
            }
            let mut keep = self.snapshot.audio.shape.keep_pitch;
            if Row::new("Keep the pitch", "At another speed, voices and instruments stay as high as they are").switch(ui, &mut keep) { self.reshape(|s| s.keep_pitch = keep); }
            let f = &mut self.audio_form;
            let mut on = false;
            on |= Row::new("Steady volume", "Quiet and loud parts of a song come closer together").switch(ui, &mut f.stabilizer) && f.stabilizer;
            on |= Row::new("Night mode", "Brings loud parts well down, for listening when others sleep").switch(ui, &mut f.night) && f.night;
            Row::new("Peak limiter", "Keeps the loudest moments from overshooting").switch(ui, &mut f.limiter);
            let mut level = f.preamp;
            if Row::new("Level before the effects", "Lower it when a song distorts with a strong equalizer").slider(ui, &mut level, -18.0..=6.0, " dB") { f.preamp = (level * 2.).round() * 0.5; on = true; }
            if on { f.enabled = true; }
        });
        ui.add(egui::Label::new(text("All of this works for streamed songs and downloads. A song that only plays in the online player goes straight to Windows.", Type::Caption)).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn line_passes_its_points_and_stays_between_them() {
        let bands = [5., 4., 2., 0., -1., 0., 1., 2., 4., 3.];
        for (i, v) in bands.iter().enumerate() { assert!((between(&bands, i as f32) - v).abs() < 1e-4); }
        for i in 0..900 {
            let at = i as f32 / 100.;
            let (a, b) = (bands[at as usize], bands[at as usize + 1]);
            let v = between(&bands, at);
            assert!(v >= a.min(b) - 1e-3 && v <= a.max(b) + 1e-3, "{at} {v}");
        }
    }
}
