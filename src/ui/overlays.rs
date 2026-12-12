//! Floating layers: search suggestions, toast, queue panel and dialogs.
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{audio, lyrics, presentation, queue, Nigtube};
#[cfg(all(windows, feature = "desktop"))]
use crate::embedded;
#[cfg(feature = "desktop")]
use crate::native;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};

/// Where the toolbar's Appearance button was drawn this frame (the popover hangs from it).
pub(crate) const APPEARANCE_ANCHOR: &str = "appearance-anchor";

/// Whether any floating layer (menu, popup, modal backdrop, panel, toast, intro) covers `bounds`.
/// Native child windows (the embedded WebView2 player) paint above everything egui draws,
/// so the caller parks the player while this is true.
#[cfg_attr(not(all(windows, feature = "desktop")), allow(dead_code))]
pub(crate) fn overlay_covers(ctx: &egui::Context, bounds: Rect) -> bool {
    ctx.memory(|m| {
        m.areas().visible_layer_ids().into_iter().any(|layer| layer.order == egui::Order::Foreground && m.area_rect(layer.id).is_some_and(|r| r.intersects(bounds)))
    })
}

/// Frame for floating panels (popovers, queue, toast).
pub(crate) fn panel_frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::popup(&ctx.style())
        .fill(color::RAISED())
        .stroke(egui::Stroke::new(1_f32, color::STROKE_STRONG()))
        .corner_radius(radius::XL)
        .shadow(ctx.style().visuals.window_shadow)
}

/// Frame for modal dialogs.
pub(crate) fn dialog_frame(ctx: &egui::Context) -> egui::Frame {
    panel_frame(ctx).corner_radius(radius::XL + 4.).inner_margin(egui::Margin::same(24))
}

/// A section heading inside the Settings popover, with a hairline above it.
fn settings_heading(ui: &mut egui::Ui, title: &str) {
    if title == "Theme" { ui.label(text(title, Type::Overline)); ui.add_space(space::S); return; }
    ui.add_space(space::L);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.), egui::Sense::hover());
    ui.painter().rect_filled(r, 0., color::STROKE());
    ui.add_space(space::M);
    ui.label(text(title, Type::Overline));
    ui.add_space(space::S);
}

fn dialog_title(ui: &mut egui::Ui, title: &str, subtitle: &str, open: &mut bool) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(text(title, Type::Title));
            if !subtitle.is_empty() {
                ui.add_space(space::XXS);
                ui.label(text(subtitle, Type::Label));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if icons::button(ui, Icon::Close, "Close").clicked() { *open = false; }
        });
    });
    ui.add_space(space::L);
}

/// Sentence-case group heading inside the queue panel, matching the rail's "Up next".
fn queue_heading(ui: &mut egui::Ui, title: &str, gap: bool) {
    ui.add_space(if gap { space::M } else { space::XXS });
    ui.label(text(title, Type::Subhead));
    ui.add_space(space::XS);
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(space::S);
    ui.label(text(title, Type::Subhead));
    ui.add_space(space::S);
}

impl Nigtube {
    pub(crate) fn suggestions_popup(&mut self, ctx: &egui::Context, bounds: Rect) {
        if !self.suggestions.open { return; }
        let mut chosen = None;
        let items = self.suggestions.items.clone();
        let popup = egui::Area::new(egui::Id::new("search-suggestions")).order(egui::Order::Foreground).fixed_pos(bounds.left_bottom() + Vec2::new(0., space::S)).show(ctx, |ui| {
            panel_frame(ctx).corner_radius(radius::L).inner_margin(space::S).show(ui, |ui| {
                ui.set_width(bounds.width() - 2. * space::S);
                ui.spacing_mut().item_spacing.y = 2.;
                ui.horizontal(|ui| {
                    ui.add_space(space::S);
                    ui.label(text(if self.query.trim().is_empty() { "Recent searches" } else { "Suggestions" }, Type::Caption));
                    if self.suggestions.loading() { ui.add(egui::Spinner::new().size(12.).color(color::TEXT_3())); }
                });
                ui.add_space(space::XS);
                if items.is_empty() {
                    ui.add_space(space::XS);
                    ui.horizontal(|ui| { ui.add_space(space::S); ui.label(text("Start typing a song, artist, or album", Type::Label)); });
                    ui.add_space(space::S);
                }
                for (index, item) in items.iter().enumerate() {
                    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::HIT_L + 2.), egui::Sense::click());
                    buttons::surface(ui, r, &response, self.suggestions.selected == Some(index), radius::M);
                    let selected = self.suggestions.selected == Some(index) || response.hovered();
                    icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.left() + 20., r.center().y), Vec2::splat(15.)), Icon::Search, if selected { color::TEXT() } else { color::TEXT_3() });
                    // Highlight the typed prefix; the completion is brighter.
                    let q = self.query.trim().to_lowercase();
                    let mut job = egui::text::LayoutJob::default();
                    let split = if !q.is_empty() && item.to_lowercase().starts_with(&q) { item.char_indices().nth(q.chars().count()).map(|(i, _)| i).unwrap_or(item.len()) } else { 0 };
                    job.append(&item[..split], 0., egui::TextFormat { font_id: font(Type::Body), color: color::TEXT_2(), ..Default::default() });
                    job.append(&item[split..], 0., egui::TextFormat { font_id: font(Type::BodyStrong), color: color::TEXT(), ..Default::default() });
                    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 60.);
                    let galley = ui.painter().layout_job(job);
                    ui.painter().galley(Pos2::new(r.left() + 40., r.center().y - galley.size().y * 0.5), galley, color::TEXT());
                    if selected {
                        icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.right() - 18., r.center().y), Vec2::splat(12.)), Icon::Forward, color::TEXT_3());
                    }
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, item));
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { chosen = Some(item.clone()); }
                }
                if !items.is_empty() {
                    ui.add_space(space::S);
                    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.), egui::Sense::hover());
                    // Full-bleed divider: it meets the panel border on both sides.
                    ui.painter().hline(line.x_range().expand(space::S), line.center().y, egui::Stroke::new(1_f32, color::STROKE()));
                    ui.add_space(space::XS);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = space::XS;
                        ui.add_space(space::S);
                        for (key, what) in [("↑↓", "choose"), ("Enter", "search"), ("Esc", "close")] {
                            let key = if key == "↑↓" { "Up/Down" } else { key };
                            buttons::keycap(ui, key);
                            ui.label(text(what, Type::Caption));
                            ui.add_space(space::S);
                        }
                    });
                    ui.add_space(space::XXS);
                }
            });
        });
        if let Some(value) = chosen { self.query = value; self.search(false); ctx.memory_mut(|m| m.surrender_focus(egui::Id::new("music-search"))); }
        if ctx.input(|i| i.pointer.any_pressed()) && ctx.pointer_hover_pos().is_some_and(|p| !bounds.contains(p) && !popup.response.rect.contains(p)) { self.suggestions.open = false; }
    }

    pub(crate) fn notice_toast(&mut self, ctx: &egui::Context) {
        if self.notice.is_empty() { return; }
        if self.notice_since.elapsed().as_secs_f32() > 4. { self.notice.clear(); return; }
        let width = (ctx.content_rect().width() - 48.).min(420.);
        let queue = self.notice.contains("queue") || self.notice.contains("play next");
        let download = self.notice.to_lowercase().contains("download");
        let mut action = false;
        let mut dismiss = false;
        let toast = egui::Area::new(egui::Id::new("notification-toast")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_BOTTOM, [0., -(crate::ui::shell::PLAYER_ZONE + space::M)]).show(ctx, |ui| {
            panel_frame(ctx).inner_margin(egui::Margin { left: 14, right: 8, top: 8, bottom: 8 }).show(ui, |ui| {
                ui.set_width(width - 22.);
                ui.spacing_mut().item_spacing.x = space::M;
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(28.), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 14., theme::accent(ui.ctx()).gamma_multiply(0.2));
                    icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(15.)), if queue { Icon::Queue } else { Icon::Check }, theme::accent(ui.ctx()));
                    let label = if queue { "View queue" } else { "View downloads" };
                    let button_w = if queue || download { buttons::pill_width(ui, false, label, size::HIT) + space::M } else { 0. };
                    ui.add_sized([(width - 22. - 28. - button_w - size::HIT - 2. * space::M).max(60.), 30.], egui::Label::new(text(&self.notice, Type::BodyStrong)).truncate().halign(Align::Min));
                    if queue || download { action = buttons::pill(ui, None, label, Kind::Secondary, Vec2::new(0., size::HIT)).clicked(); }
                    dismiss = icons::button(ui, Icon::Close, "Dismiss notification").clicked();
                });
            });
        });
        if toast.response.contains_pointer() { self.notice_since = std::time::Instant::now(); }
        if action {
            if queue { self.queue_open = true; } else { self.close_full_player(ctx); self.page = "downloads".into(); }
            self.notice.clear();
        }
        if dismiss { self.notice.clear(); }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    pub(crate) fn queue_panel(&mut self, ctx: &egui::Context) {
        if !self.queue_open { return; }
        let screen = ctx.content_rect();
        let width = screen.width();
        #[cfg(all(windows, feature = "desktop"))]
        let (anchor, offset) = if embedded::active() && !self.full_player {
            (egui::Align2::LEFT_TOP, [(width * 0.16).clamp(212., 248.) + 24., 76.])
        } else {
            (egui::Align2::RIGHT_BOTTOM, [-20., -(crate::ui::shell::PLAYER_ZONE + space::S)])
        };
        #[cfg(not(all(windows, feature = "desktop")))]
        let (anchor, offset) = (egui::Align2::RIGHT_BOTTOM, [-20., -(crate::ui::shell::PLAYER_ZONE + space::S)]);
        let height = (screen.height() - crate::ui::shell::PLAYER_ZONE - 96.).clamp(260., 640.);
        egui::Window::new("Queue").id(egui::Id::new("queue-window")).order(egui::Order::Foreground).title_bar(false).frame(panel_frame(ctx).inner_margin(space::L)).fixed_size([(width - 64.).min(400.), height]).anchor(anchor, offset).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(text("Queue", Type::Title));
                    ui.label(text(if self.queue.tracks.len() == 1 { "1 song".to_string() } else { format!("{} songs", self.queue.tracks.len()) }, Type::Caption));
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = space::XS;
                    if icons::button(ui, Icon::Close, "Close queue").clicked() { self.queue_open = false; }
                    if icons::toggle(ui, if self.queue.repeat == queue::Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, self.queue.repeat.label(), self.queue.repeat != queue::Repeat::Off).clicked() {
                        self.queue.repeat = self.queue.repeat.next();
                        #[cfg(feature = "desktop")] native::warm(self.queue.upcoming());
                    }
                    if icons::toggle(ui, Icon::Shuffle, if self.queue.shuffle { "Shuffle on" } else { "Shuffle off" }, self.queue.shuffle).clicked() {
                        self.queue.toggle_shuffle();
                        #[cfg(feature = "desktop")] native::warm(self.queue.upcoming());
                    }
                });
            });
            ui.add_space(space::M);
            if let Some(pending) = &self.snapshot.pending {
                ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(12.).color(color::TEXT_3())); ui.label(text(format!("Getting {} ready…", lyrics::clean(pending).0), Type::Caption)); });
                ui.add_space(space::S);
            }
            if self.queue.tracks.is_empty() {
                ui.add_space(space::XXL);
                super::shell::empty_note(ui, Icon::Queue, "Your queue is empty", "Play a song, or choose Play next / Add to queue from its menu.");
                return;
            }
            let mut drop_at = None;
            let mut remove = None;
            let mut play = None;
            let cursor = self.queue.cursor;
            let time = ui.input(|i| i.time);
            let accent = theme::accent(ctx);
            let current_id = self.snapshot.current.as_ref().map(|t| t.id.as_str());
            let animate = self.snapshot.playing && self.live;
            // Borrow the queue in place (no per-frame copy); changes are applied after the list.
            let tracks = &self.queue.tracks;
            let queue_drag = &mut self.queue_drag;
            let dragging_any = queue_drag.is_some();
            egui::ScrollArea::vertical().id_salt("queue-scroll").max_height(ui.available_height() - 28.).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for (index, track) in tracks.iter().enumerate() {
                    if Some(index) == cursor.map(|c| c + 1) || (index == 0 && cursor.is_none()) {
                        queue_heading(ui, "Up next", index > 0);
                    }
                    if Some(index) == cursor {
                        queue_heading(ui, "Now playing", index > 0);
                    }
                    let current = current_id == Some(track.id.as_str());
                    let played = cursor.is_some_and(|c| index < c);
                    let dragged = *queue_drag == Some(index);
                    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::ROW), egui::Sense::click_and_drag());
                    let pointer_in = ui.rect_contains_pointer(r);
                    buttons::surface(ui, r, &response, current || dragged, radius::M);
                    if response.drag_started() { *queue_drag = Some(index); }
                    if dragging_any && ctx.input(|i| i.pointer.any_released()) && ctx.pointer_hover_pos().is_some_and(|p| r.contains(p)) { drop_at = Some(index); }
                    // Drop indicator on the edge the dragged song will land on.
                    if let Some(from) = *queue_drag {
                        if from != index && response.contains_pointer() {
                            let y = if from < index { r.bottom() + 1. } else { r.top() - 1. };
                            ui.painter().hline(egui::Rangef::new(r.left() + 6., r.right() - 6.), y, egui::Stroke::new(2_f32, accent));
                            ui.painter().circle_filled(Pos2::new(r.left() + 6., y), 3.5, accent);
                        }
                    }
                    // Grip: always present as a faint mark, brightening on hover so reordering is discoverable.
                    let grip_hover = ui.ctx().animate_bool_with_time(response.id.with("grip"), pointer_in || dragged, ui.style().animation_time);
                    let grip = Rect::from_center_size(Pos2::new(r.left() + 14., r.center().y), Vec2::new(12., 18.));
                    icons::paint(ui.painter(), grip, Icon::Grip, icons::lerp(color::STROKE_STRONG(), color::TEXT_2(), grip_hover));
                    let cover = Rect::from_min_size(Pos2::new(r.left() + 28., r.center().y - 20.), Vec2::splat(40.));
                    ui.painter().rect_filled(cover, radius::S, color::SKELETON());
                    Self::cover(track, cover.size()).corner_radius(radius::S).paint_at(ui, cover);
                    if current {
                        ui.painter().rect_filled(cover, radius::S, Color32::from_black_alpha(130));
                        buttons::equalizer(ui.painter(), Rect::from_center_size(cover.center(), Vec2::new(12., 11.)), accent, time, animate);
                    }
                    let x = cover.right() + space::M;
                    let max_w = r.right() - 44. - x;
                    let dim = if played || dragged { 0.55 } else { 1. };
                    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y - 1.), egui::Align2::LEFT_BOTTOM, &lyrics::clean(track).0, font(Type::BodyStrong), if current { accent } else { color::TEXT().gamma_multiply(dim) }, max_w);
                    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y + 2.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Caption), color::TEXT_2().gamma_multiply(dim), max_w);
                    if pointer_in && !dragging_any {
                        let mut close = ui.new_child(egui::UiBuilder::new().id_salt(("queue-remove", index)).max_rect(Rect::from_center_size(Pos2::new(r.right() - 22., r.center().y), Vec2::splat(size::HIT))).layout(Layout::left_to_right(Align::Center)));
                        if icons::sized(&mut close, Icon::Close, "Remove from queue", false, size::HIT, 14.).clicked() { remove = Some(index); }
                    }
                    let response = if dragged { response.on_hover_cursor(egui::CursorIcon::Grabbing) } else if ui.rect_contains_pointer(grip.expand(8.)) { response.on_hover_cursor(egui::CursorIcon::Grab) } else { response };
                    egui::Popup::context_menu(&response).show(|ui| {
                        ui.set_min_width(180.);
                        if buttons::menu_item(ui, Some(Icon::Play), "Play now").clicked() { play = Some(index); ui.close(); }
                        if index > 0 && buttons::menu_item(ui, Some(Icon::ChevronUp), "Move up").clicked() { drop_at = Some(index - 1); *queue_drag = Some(index); ui.close(); }
                        if index + 1 < tracks.len() && buttons::menu_item(ui, Some(Icon::ChevronDown), "Move down").clicked() { drop_at = Some(index + 1); *queue_drag = Some(index); ui.close(); }
                        buttons::menu_separator(ui);
                        if buttons::menu_row(ui, Some(Icon::Close), "Remove from queue", buttons::Accessory::None, true).clicked() { remove = Some(index); ui.close(); }
                    });
                    if response.double_clicked() { play = Some(index); }
                }
            });
            if let Some(to) = drop_at { if let Some(from) = self.queue_drag.take() { self.queue.reorder(from, to); } }
            if ctx.input(|i| i.pointer.any_released()) { self.queue_drag = None; }
            if let Some(i) = remove { self.queue.remove(i); }
            if let Some(i) = play { if let Some(t) = self.queue.select(i) { self.play(t, None); } }
            if drop_at.is_some() || remove.is_some() {
                #[cfg(feature = "desktop")] native::warm(self.queue.upcoming());
            }
            ui.add_space(space::S);
            ui.label(text("Drag to reorder · double-click to play · right-click for more", Type::Caption));
        });
    }

    pub(crate) fn audio_panel(&mut self, ctx: &egui::Context) {
        #[cfg(all(windows, feature = "desktop"))]
        if embedded::active() {
            let mut open = self.audio_settings;
            let anchor = if self.full_player { egui::Align2::RIGHT_TOP } else { egui::Align2::LEFT_TOP };
            let offset = if self.full_player { [-28., 88.] } else { [(ctx.content_rect().width() * 0.16).clamp(212., 248.) + 24., 88.] };
            egui::Window::new("Online audio").order(egui::Order::Foreground).title_bar(false).anchor(anchor, offset).default_width(360.).resizable(false).collapsible(false).show(ctx, |ui| {
                dialog_title(ui, "Online audio", "Streaming uses the embedded player", &mut open);
                ui.label("Streaming uses your browser player and its Windows sound output.");
                ui.add_space(space::S);
                ui.label(text("NIGTUBE's equalizer and device selector remain available for local MP3 playback.", Type::Label));
                ui.add_space(space::L);
                if buttons::pill(ui, None, "Windows sound settings ↗", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { let _ = webbrowser::open("ms-settings:sound"); }
            });
            self.audio_settings = open;
            return;
        }
        let mut open = self.audio_settings;
        let mut changed = false;
        let modal = egui::Modal::new(egui::Id::new("audio-effects")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(580.);
            dialog_title(ui, "Audio & effects", "Output device and playback effects for local and native playback", &mut open);
            section(ui, "Output");
            let status = self.snapshot.audio.clone();
            let mut selected = status.selected.clone();
            let default = status.devices.iter().find(|d| d.is_default).map(|d| d.name.as_str()).unwrap_or("No device");
            let selected_name = if selected.is_empty() { format!("System default · {default}") } else { status.devices.iter().find(|d| d.id == selected).map(|d| d.name.clone()).unwrap_or("Disconnected output".into()) };
            ui.horizontal(|ui| {
                buttons::select(ui, 360., &selected_name, "Output device", |ui| {
                    if buttons::select_option(ui, selected.is_empty(), &format!("System default · {default}")).clicked() { selected = String::new(); }
                    for device in &status.devices {
                        if buttons::select_option(ui, selected == device.id, &device.name).clicked() { selected = device.id.clone(); }
                    }
                });
                if icons::button(ui, Icon::Refresh, "Refresh devices").clicked() {
                    #[cfg(feature = "desktop")] native::refresh_outputs();
                }
                if buttons::link(ui, "Windows settings ↗").clicked() {
                    #[cfg(feature = "desktop")] let _ = webbrowser::open("ms-settings:sound");
                }
            });
            if selected != status.selected {
                #[cfg(feature = "desktop")] native::output(selected);
            }
            ui.add_space(space::XS);
            ui.label(text(if status.active.is_empty() { "No active output".to_string() } else { format!("Active output: {}", status.active) }, Type::Caption));
            if !status.format.is_empty() { ui.label(text(&status.format, Type::Caption)); }
            if !status.error.is_empty() { ui.label(text(&status.error, Type::Label).color(color::DANGER())); }
            ui.horizontal(|ui| {
                ui.label(text("Effects", Type::Subhead));
                ui.add_space(space::M);
                let label = if self.audio_form.enabled { "On" } else { "Off" };
                changed |= buttons::switch(ui, &mut self.audio_form.enabled, label).changed();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if buttons::link(ui, "Reset").clicked() { self.audio_form = audio::Effects::default(); changed = true; }
                    let preset = self.audio_form.preset.clone();
                    let mut pick = None;
                    buttons::select(ui, 170., &preset, "Preset", |ui| {
                        for name in audio::PRESETS { if buttons::select_option(ui, preset == name, name).clicked() { pick = Some(name); } }
                    });
                    if let Some(name) = pick { self.audio_form = audio::Effects::preset(name); changed = true; }
                    ui.label(text("Preset", Type::Caption));
                });
            });
            ui.add_space(space::M);
            ui.add_enabled_ui(self.audio_form.enabled, |ui| {
                egui::Frame::NONE.fill(color::SURFACE()).stroke(egui::Stroke::new(1_f32, color::STROKE())).corner_radius(radius::L).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                    let inner = ui.available_width();
                    ui.set_width(inner);
                    changed |= buttons::value_slider(ui, "Preamp", &mut self.audio_form.preamp, -18.0..=6.0, " dB", inner);
                    ui.add_space(space::S);
                    ui.horizontal(|ui| {
                        let band_w = inner / 10.;
                        ui.spacing_mut().item_spacing.x = 0.;
                        for (i, label) in ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"].iter().enumerate() {
                            ui.allocate_ui_with_layout(Vec2::new(band_w, 156.), Layout::top_down(Align::Center), |ui| {
                                ui.set_width(band_w);
                                ui.spacing_mut().item_spacing.y = space::XS;
                                ui.label(text(format!("{:+.1}", self.audio_form.bands[i]), Type::Caption));
                                changed |= buttons::eq_slider(ui, &mut self.audio_form.bands[i], -12.0..=12.0, 112., &format!("{label} Hz")).changed();
                                ui.label(text(*label, Type::Caption).color(color::TEXT_2()));
                            });
                        }
                    });
                });
                ui.add_space(space::M);
                let col = (ui.available_width() - space::XL) * 0.5;
                egui::Grid::new("effects_knobs").num_columns(2).spacing([space::XL, space::XS]).show(ui, |ui| {
                    changed |= buttons::value_slider(ui, "Bass", &mut self.audio_form.bass, 0.0..=12.0, " dB", col);
                    changed |= buttons::value_slider(ui, "Treble", &mut self.audio_form.treble, 0.0..=12.0, " dB", col);
                    ui.end_row();
                    changed |= buttons::value_slider(ui, "Voice clarity", &mut self.audio_form.voice, 0.0..=6.0, " dB", col);
                    changed |= buttons::value_slider(ui, "Stereo width", &mut self.audio_form.width, 0.0..=1.0, "", col);
                    ui.end_row();
                    changed |= buttons::value_slider(ui, "Reverb", &mut self.audio_form.reverb, 0.0..=0.5, "", col);
                    ui.end_row();
                });
                ui.add_space(space::S);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::XL;
                    changed |= buttons::switch(ui, &mut self.audio_form.stabilizer, "Stabilize volume").changed();
                    changed |= buttons::switch(ui, &mut self.audio_form.night, "Night mode").changed();
                    changed |= buttons::switch(ui, &mut self.audio_form.limiter, "Peak limiter").changed();
                });
            });
            ui.add_space(space::M);
            ui.add(egui::Label::new(text("Local files use NIGTUBE’s native effects and selected output. Streaming uses your browser player and its Windows sound output.", Type::Caption)).wrap());
        });
        if modal.should_close() { open = false; }
        self.audio_settings = open;
        if changed {
            if audio::PRESETS.contains(&self.audio_form.preset.as_str()) {
                let mut preset = audio::Effects::preset(&self.audio_form.preset);
                preset.enabled = self.audio_form.enabled;
                if preset != self.audio_form { self.audio_form.preset = "Custom".into(); }
            }
            #[cfg(feature = "desktop")]
            native::effects(self.audio_form.clone());
        }
    }

    pub(crate) fn appearance_dialog(&mut self, ctx: &egui::Context) {
        if !self.settings { return; }
        let mut open = self.settings;
        // A popover under its toolbar button, which sits left of the rail: never over the
        // embedded player's artwork area.
        let anchor = ctx.data(|d| d.get_temp::<Rect>(egui::Id::new(APPEARANCE_ANCHOR))).filter(|_| !self.full_player);
        let window = egui::Window::new("Settings").order(egui::Order::Foreground).title_bar(false);
        let window = match anchor {
            Some(button) => window.pivot(egui::Align2::RIGHT_TOP).fixed_pos(button.right_bottom() + Vec2::new(0., space::M)),
            None => window.anchor(egui::Align2::RIGHT_TOP, [-24., 76.]),
        };
        let max_h = (ctx.content_rect().height() - 220.).max(240.);
        window.default_width(380.).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.set_width(380.);
            dialog_title(ui, "Settings", "Theme, layout and privacy", &mut open);
            egui::ScrollArea::vertical().max_height(max_h).min_scrolled_height(max_h.min(560.)).auto_shrink([false, true]).show(ui, |ui| {
                settings_heading(ui, "Theme");
                let modes = theme::Mode::ALL;
                let current = modes.iter().position(|m| *m == self.theme_mode).unwrap_or(0);
                if let Some(i) = buttons::segmented(ui, "settings-theme", &modes.map(|m| m.label()), current) { self.theme_mode = modes[i]; }
                ui.add_space(space::XS);
                ui.add(egui::Label::new(text("System follows the Windows light or dark app mode.", Type::Caption)).wrap());
                ui.add_space(space::M);
                buttons::switch(ui, &mut self.live, "Animations");
                ui.add_space(space::XS);
                ui.add(egui::Label::new(text("Turn off to stop playing indicators, loading shimmer and transitions from moving.", Type::Caption)).wrap());

                ui.add_space(space::M);
                let mut percent = (self.zoom * 100.).round();
                if buttons::value_slider(ui, "Text size", &mut percent, (super::extras::ZOOM_MIN * 100.)..=(super::extras::ZOOM_MAX * 100.), "%", 320.) {
                    self.zoom = (percent / 5.).round() * 5. / 100.;
                }
                ui.add(egui::Label::new(text("Ctrl + and Ctrl − change it too; Ctrl 0 goes back to 100%.", Type::Caption)).wrap());

                settings_heading(ui, "Layout");
                use super::prefs::{Cards, Labels, Rail};
                ui.label(text("Now playing panel", Type::Label));
                let rails = [Rail::Auto, Rail::Always, Rail::Hidden];
                if let Some(i) = buttons::segmented(ui, "settings-rail", &["Auto", "Always", "Hidden"], rails.iter().position(|r| *r == self.layout.rail).unwrap_or(0)) { self.layout.rail = rails[i]; }
                ui.add_space(space::M);
                ui.label(text("Dock labels", Type::Label));
                let labels = [Labels::Auto, Labels::Always, Labels::Never];
                if let Some(i) = buttons::segmented(ui, "settings-labels", &["Auto", "Always", "Icons only"], labels.iter().position(|l| *l == self.layout.labels).unwrap_or(0)) { self.layout.labels = labels[i]; }
                ui.add_space(space::M);
                ui.label(text("Card size", Type::Label));
                let cards = [Cards::Small, Cards::Medium, Cards::Large];
                if let Some(i) = buttons::segmented(ui, "settings-cards", &["Small", "Medium", "Large"], cards.iter().position(|c| *c == self.layout.cards).unwrap_or(1)) { self.layout.cards = cards[i]; }
                ui.add_space(space::M);
                buttons::switch(ui, &mut self.layout.volume_slider, "Volume slider in the dock");

                settings_heading(ui, "Privacy");
                buttons::switch(ui, &mut self.private, "Private session");
                ui.add_space(space::XS);
                ui.add(egui::Label::new(text("While on, songs you play and searches you make aren't added to Recently played or search history. Ends when NIGTUBE closes.", Type::Caption)).wrap());
                ui.add_space(space::M);
                if buttons::pill(ui, None, "Clear listening history", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() {
                    self.recent.clear();
                    self.suggestions = crate::suggestions::Suggestions::default();
                    #[cfg(feature = "desktop")]
                    crate::native::save_history(&self.recent);
                    self.show_notice("Listening and search history cleared");
                }

                settings_heading(ui, "Playback");
                self.playback_settings(ui);

                settings_heading(ui, "Connections");
                self.connection_settings(ui);

                settings_heading(ui, "About");
                ui.label(text(&format!("NIGTUBE {}", env!("CARGO_PKG_VERSION")), Type::BodyStrong));
                ui.add_space(space::S);
                ui.horizontal(|ui| {
                    let label = if self.update_checking { "Checking…" } else { "Check for updates" };
                    if ui.add_enabled_ui(!self.update_checking, |ui| buttons::pill(ui, Some(Icon::Update), label, Kind::Secondary, Vec2::new(0., size::HIT))).inner.clicked() { self.check_for_update(true); }
                    if buttons::pill(ui, Some(Icon::Keyboard), "Shortcuts", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { self.shortcuts_open = true; }
                });
                ui.add_space(space::S);
                if buttons::pill(ui, None, "Replay logo intro", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() {
                    self.intro_started = None;
                    self.intro_finished = false;
                }
            });
        });
        self.settings = open;
    }

    pub(crate) fn connect_dialog(&mut self, ctx: &egui::Context) {
        if !self.music_consent { return; }
        let mut open = true;
        let modal = egui::Modal::new(egui::Id::new("connect-music")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(500.);
            dialog_title(ui, "Connect YouTube Music", "Sign in once; NIGTUBE remembers you", &mut open);
            let in_app = cfg!(all(windows, feature = "desktop"));
            let google = crate::google_sign_in_available() && !in_app;
            ui.add(egui::Label::new(text("Sign in with your Google account on Google's own page, inside NIGTUBE. Your password goes only to Google; NIGTUBE keeps the resulting YouTube Music session in Windows Credential Manager.", Type::Body)).wrap());
            ui.add_space(space::L);
            ui.horizontal(|ui| {
                if in_app && ui.add_enabled_ui(!self.busy, |ui| buttons::pill(ui, None, "Sign in with Google", Kind::Primary, Vec2::new(0., size::HIT_L))).inner.clicked() { self.sign_in(false); }
                if google && ui.add_enabled_ui(!self.busy, |ui| buttons::pill(ui, None, "Continue with Google ↗", Kind::Primary, Vec2::new(0., size::HIT_L))).inner.clicked() { self.music_consent = false; self.login(); }
                #[cfg(feature = "desktop")]
                if crate::music::has_browser_session() && ui.add_enabled_ui(!self.busy, |ui| buttons::pill(ui, None, "Use saved Music connection", Kind::Secondary, Vec2::new(0., size::HIT_L))).inner.clicked() {
                    self.busy = true;
                    self.music_consent = false;
                    let tx = self.tx.clone();
                    std::thread::spawn(move || { let _ = tx.send(crate::Message::Login(native::restore_music_connection())); });
                }
            });
            #[cfg(feature = "desktop")]
            if crate::music::has_browser_session() {
                ui.add_space(space::XS);
                ui.label(text("A Music connection is already saved on this PC.", Type::Caption));
            }
            ui.add_space(space::XL);
            buttons::disclosure_with_default(ui, egui::Id::new("advanced-music"), "Advanced: paste a Music session instead", !in_app && !google, |ui| {
                if buttons::link(ui, "Open YouTube Music ↗").clicked() { let _ = webbrowser_open("https://music.youtube.com/"); }
                ui.label("1. Sign in to the right account at music.youtube.com.\n2. Press F12, open Network, filter for browse, then reload Home.\n3. Select a browse request: right-click → Copy → Copy as cURL (bash).\n4. Paste the headers below. Don't send them in chat.");
                ui.add_space(space::S);
                ui.add(egui::Label::new(text("These headers are login credentials. They are validated against YouTube Music and saved only in Windows Credential Manager. NIGTUBE sends them only to music.youtube.com; it does not read your browser's cookie database.", Type::Caption)).wrap());
                ui.add_space(space::S);
                egui::ScrollArea::vertical().id_salt("session_input").max_height(90.).show(ui, |ui| { crate::music_session_input(ui, &mut self.browser_headers, &mut self.browser_focus); });
                ui.add_space(space::M);
                ui.horizontal(|ui| {
                    let can_connect = !self.busy && !self.browser_headers.trim().is_empty();
                    let submit = ui.add_enabled_ui(can_connect, |ui| buttons::pill(ui, None, "Validate and connect", Kind::Primary, Vec2::new(0., size::HIT))).inner.clicked() || ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                    if can_connect && submit { self.music_consent = false; self.connect_music_browser(); }
                    if buttons::pill(ui, None, "Cancel", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { self.music_consent = false; self.browser_headers.clear(); }
                    ui.label(text("Ctrl+Enter to connect", Type::Caption));
                });
            });
            ui.add_space(space::L);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if buttons::pill(ui, None, "Done", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.music_consent = false; }
            });
        });
        if !open || modal.should_close() { self.music_consent = false; }
    }
}

fn webbrowser_open(url: &str) -> Result<(), ()> {
    #[cfg(feature = "desktop")]
    {
        webbrowser::open(url).map_err(|_| ())
    }
    #[cfg(not(feature = "desktop"))]
    {
        let _ = url;
        Err(())
    }
}
