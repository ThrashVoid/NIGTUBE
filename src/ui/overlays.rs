//! Floating layers: search suggestions, toast, queue panel and dialogs.
use crate::buttons::Tip;
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{audio, lyrics, presentation, queue, SkewPlay};
#[cfg(all(windows, feature = "desktop"))]
use crate::embedded;
#[cfg(feature = "desktop")]
use crate::native;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};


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
        .fill(theme::raised())
        .stroke(egui::Stroke::new(1_f32, theme::rim()))
        .corner_radius(radius::XXL)
        .shadow(ctx.style().visuals.window_shadow)
}

/// Frame for modal dialogs.
pub(crate) fn dialog_frame(ctx: &egui::Context) -> egui::Frame {
    panel_frame(ctx).corner_radius(radius::XXL).inner_margin(egui::Margin::same(24))
}

pub(crate) fn dialog_title(ui: &mut egui::Ui, title: &str, subtitle: &str, open: &mut bool) {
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

/// The room that what scrolls leaves for its bar.
pub(super) const SCROLL: f32 = 16.;

/// The layer of the list under the search field.
pub(super) const SUGGESTIONS: &str = "search-suggestions";

impl SkewPlay {
    pub(crate) fn suggestions_popup(&mut self, ctx: &egui::Context, bounds: Rect) {
        if !self.suggestions.open { return; }
        let mut chosen = None;
        let items = self.suggestions.items.clone();
        // Under the field or the bar it is on, and wide enough for the keys at its foot.
        let width = bounds.width().max(320.);
        let gap = if self.look == super::look::Look::Mosaic { space::S + 12. } else { space::S };
        let at = Pos2::new(bounds.left().min(ctx.content_rect().right() - width - space::M), bounds.bottom() + gap);
        let popup = egui::Area::new(egui::Id::new(SUGGESTIONS)).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            panel_frame(ctx).corner_radius(radius::L).inner_margin(space::S).show(ui, |ui| {
                ui.set_width(width - 2. * space::S);
                ui.spacing_mut().item_spacing.y = 2.;
                ui.horizontal(|ui| {
                    ui.add_space(space::S);
                    ui.label(text(if self.query.trim().is_empty() { "Recent searches" } else { "Suggestions" }, Type::Caption));
                    if self.suggestions.loading() { ui.add(egui::Spinner::new().size(12.).color(color::TEXT_3)); }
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
                    icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.left() + 20., r.center().y), Vec2::splat(15.)), Icon::Search, if selected { color::TEXT } else { color::TEXT_3 });
                    // Highlight the typed prefix; the completion is brighter.
                    let q = self.query.trim().to_lowercase();
                    let mut job = egui::text::LayoutJob::default();
                    let split = if !q.is_empty() && item.to_lowercase().starts_with(&q) { item.char_indices().nth(q.chars().count()).map(|(i, _)| i).unwrap_or(item.len()) } else { 0 };
                    job.append(&item[..split], 0., egui::TextFormat { font_id: font(Type::Body), color: color::TEXT_2, ..Default::default() });
                    job.append(&item[split..], 0., egui::TextFormat { font_id: font(Type::BodyStrong), color: color::TEXT, ..Default::default() });
                    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 60.);
                    let galley = ui.painter().layout_job(job);
                    ui.painter().galley(Pos2::new(r.left() + 40., r.center().y - galley.size().y * 0.5), galley, color::TEXT);
                    if selected {
                        icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.right() - 18., r.center().y), Vec2::splat(12.)), Icon::Forward, color::TEXT_3);
                    }
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, item));
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { chosen = Some(item.clone()); }
                }
                if !items.is_empty() {
                    ui.add_space(space::S);
                    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.), egui::Sense::hover());
                    // Full-bleed divider: it meets the panel border on both sides.
                    ui.painter().hline(line.x_range().expand(space::S), line.center().y, egui::Stroke::new(1_f32, color::STROKE));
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
        if let Some(value) = chosen { self.query = value; self.search(); ctx.memory_mut(|m| m.surrender_focus(egui::Id::new("music-search"))); }
        if ctx.input(|i| i.pointer.any_pressed()) && ctx.pointer_hover_pos().is_some_and(|p| !bounds.contains(p) && !popup.response.rect.contains(p)) { self.suggestions.open = false; }
    }

    pub(crate) fn notice_toast(&mut self, ctx: &egui::Context) {
        if self.notice.is_empty() { return; }
        if self.notice_since.elapsed().as_secs_f32() > 4. { self.notice.clear(); return; }
        let width = (ctx.content_rect().width() - 48.).min(420.);
        let queue = self.notice_action == Some(crate::NoticeAction::Queue);
        let has_action = self.notice_action.is_some();
        let mut action = false;
        let mut dismiss = false;
        let toast = egui::Area::new(egui::Id::new("notification-toast")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_BOTTOM, [0., -(self.foot + space::M)]).show(ctx, |ui| {
            panel_frame(ctx).inner_margin(egui::Margin { left: 14, right: 8, top: 8, bottom: 8 }).show(ui, |ui| {
                ui.set_width(width - 22.);
                ui.spacing_mut().item_spacing.x = space::M;
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(28.), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 14., theme::accent(ui.ctx()).gamma_multiply(0.2));
                    icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(15.)), if queue { Icon::Queue } else { Icon::Check }, theme::accent(ui.ctx()));
                    let label = match self.notice_action { Some(crate::NoticeAction::Queue) => "View queue", Some(crate::NoticeAction::Releases | crate::NoticeAction::Transfer) => "Show", _ => "View downloads" };
                    let button_w = if has_action { buttons::pill_width(ui, false, label, size::HIT) } else { 0. };
                    ui.add_sized([(width - 22. - 28. - button_w - size::HIT - 3. * space::M).max(60.), 30.], egui::Label::new(text(&self.notice, Type::BodyStrong)).truncate().halign(Align::Min));
                    action = has_action && buttons::pill(ui, None, label, Kind::Secondary, Vec2::new(0., size::HIT)).clicked();
                    dismiss = icons::button(ui, Icon::Close, "Dismiss notification").clicked();
                });
            });
        });
        if toast.response.contains_pointer() { self.notice_since = std::time::Instant::now(); }
        if action {
            match self.notice_action {
                Some(crate::NoticeAction::Queue) => self.queue_open = true,
                #[cfg(feature = "desktop")]
                Some(crate::NoticeAction::Releases) => self.open_releases(),
                #[cfg(feature = "desktop")]
                Some(crate::NoticeAction::Transfer) => self.open_transfer(crate::transfer::Side::Spotify),
                _ => self.go_to(ctx, "downloads"),
            }
            self.notice.clear();
        }
        if dismiss { self.notice.clear(); }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// The queue opens over the button that opened it, at the end of the dock.
    pub(crate) fn queue_panel(&mut self, ctx: &egui::Context, shell: &crate::ui::shell::Shell) {
        if !self.queue_open { return; }
        let screen = ctx.content_rect();
        let gap = crate::ui::shell::FLOAT_GAP;
        let width = (shell.page.width() - 2. * gap).min(400.);
        let right = if self.foot > gap * 2. { shell.dock.right().min(screen.right() - gap) } else { shell.page.right() - gap };
        let foot = self.foot + gap;
        let (anchor, offset) = (egui::Align2::RIGHT_BOTTOM, [right - screen.right(), -foot]);
        let height = (screen.height() - foot - gap - 2. * space::L - 12.).clamp(260., 600.);
        egui::Window::new("Queue").id(egui::Id::new("queue-window")).order(egui::Order::Foreground).title_bar(false).frame(panel_frame(ctx).inner_margin(space::L)).fixed_size([width - 2. * space::L, height]).anchor(anchor, offset).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(text("Queue", Type::Title));
                    ui.label(text(if self.queue.tracks.len() == 1 { "1 song".to_string() } else { format!("{} songs", self.queue.tracks.len()) }, Type::Caption));
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = space::XS;
                    if icons::button(ui, Icon::Close, "Close queue").clicked() { self.queue_open = false; }
                    if self.library && self.queue.tracks.iter().any(crate::downloadable) && icons::button(ui, Icon::Plus, "Save the queue as a playlist").clicked() {
                        let songs = self.queue.tracks.iter().filter(|t| crate::downloadable(t)).cloned().collect();
                        self.add_to_playlist(songs);
                    }
                    if icons::toggle(ui, if self.queue.repeat == queue::Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, self.queue.repeat.label(), self.queue.repeat != queue::Repeat::Off).clicked() {
                        self.next_repeat();
                    }
                    if icons::toggle(ui, Icon::Shuffle, if self.queue.shuffle { "Shuffle on" } else { "Shuffle off" }, self.queue.shuffle).clicked() {
                        self.toggle_shuffle();
                    }
                });
            });
            ui.add_space(space::M);
            if let Some(pending) = &self.snapshot.pending {
                ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(12.).color(color::TEXT_3)); ui.label(text(format!("Getting {} ready…", lyrics::clean(pending).0), Type::Caption)); });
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
            // With friends, a song can play from somewhere else than where the host has it from.
            #[cfg(feature = "desktop")] let friend = self.following();
            #[cfg(not(feature = "desktop"))] let friend = false;
            let current_id = if friend { self.queue.current() } else { self.snapshot.current.as_ref() }.map(|t| t.id.as_str());
            let animate = self.snapshot.playing && self.live;
            // Borrow the queue in place (no per-frame copy); changes are applied after the list.
            let tracks = &self.queue.tracks;
            let queue_drag = &mut self.queue_drag;
            let dragging_any = queue_drag.is_some();
            egui::ScrollArea::vertical().id_salt("queue-scroll").max_height(ui.available_height() - 40.).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - SCROLL * 0.75);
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
                    icons::paint(ui.painter(), grip, Icon::Grip, icons::lerp(color::TEXT_DISABLED, color::TEXT_2, grip_hover));
                    let cover = Rect::from_min_size(Pos2::new(r.left() + 28., r.center().y - 20.), Vec2::splat(40.));
                    ui.painter().rect_filled(cover, radius::S, color::SKELETON);
                    Self::cover(track, cover.size()).corner_radius(radius::S).paint_at(ui, cover);
                    if current {
                        ui.painter().rect_filled(cover, radius::S, Color32::from_black_alpha(130));
                        buttons::equalizer(ui.painter(), Rect::from_center_size(cover.center(), Vec2::new(12., 11.)), accent, time, animate);
                    }
                    let x = cover.right() + space::M;
                    let max_w = r.right() - 44. - x;
                    // Played songs step down one level each, but stay readable (no fading below contrast).
                    let quiet = played || dragged;
                    let (title_c, artist_c) = if current { (accent, color::TEXT_2) } else if quiet { (color::TEXT_2, color::TEXT_3) } else { (color::TEXT, color::TEXT_2) };
                    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y - 1.), egui::Align2::LEFT_BOTTOM, &lyrics::clean(track).0, font(Type::BodyStrong), title_c, max_w);
                    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y + 2.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Label), artist_c, max_w);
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
            #[cfg(feature = "desktop")]
            if friend { self.asks_queue(drop_at.take(), remove.take()); }
            if let Some(to) = drop_at { if let Some(from) = self.queue_drag.take() { self.queue.reorder(from, to); } }
            if ctx.input(|i| i.pointer.any_released()) { self.queue_drag = None; }
            if let Some(i) = remove { self.queue.remove(i); }
            if let Some(i) = play { self.play_queued(i); }
            if drop_at.is_some() || remove.is_some() {
                #[cfg(feature = "desktop")] native::warm(self.queue.upcoming());
            }
            ui.add_space(space::S);
            let mut autoplay = self.autoplay;
            if buttons::switch(ui, &mut autoplay, "Keep playing similar songs").tip("When the queue runs out, go on with songs like the last one. Repeat turns this off.").changed() || autoplay != self.autoplay {
                self.autoplay = autoplay;
                self.save_preferences();
            }
        });
    }

    /// How fast songs play, in steps of 0.05.
    pub(crate) fn speed_slider(&mut self, ui: &mut egui::Ui, width: f32) {
        let mut speed = self.snapshot.audio.shape.speed;
        if buttons::value_slider_from(ui, "Speed", &mut speed, audio::SPEEDS, "×", width, Some(1.)) {
            let speed = (speed * 20.).round() / 20.;
            if speed != self.snapshot.audio.shape.speed { self.reshape(|s| s.speed = speed); }
        }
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
                ui.label(text("SkewPlay's equalizer and device selector remain available for downloaded songs.", Type::Label));
                ui.add_space(space::M);
                self.speed_slider(ui, 320.);
                ui.add_space(space::L);
                if buttons::pill(ui, None, "Windows sound settings ↗", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { let _ = webbrowser::open("ms-settings:sound"); }
            });
            self.audio_settings = open;
            return;
        }
        let mut open = self.audio_settings;
        #[cfg(feature = "desktop")]
        if self.snapshot.spotify {
            let modal = egui::Modal::new(egui::Id::new("spotify-audio")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
                ui.set_width(440.);
                dialog_title(ui, "Audio & effects", "Spotify plays through its own player", &mut open);
                super::spotify::spotify_quality(ui);
                ui.add_space(space::L);
                let mut even = self.snapshot.audio.shape.even;
                if buttons::switch(ui, &mut even, "Even volume between songs").changed() { self.reshape(|s| s.even = even); }
                ui.add_space(space::L);
                ui.add(egui::Label::new(text("The equalizer, speed and crossfade work for all other music. Spotify's sound goes to the output Windows uses.", Type::Label)).wrap());
                ui.add_space(space::M);
                if buttons::pill(ui, None, "Windows sound settings", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { let _ = webbrowser::open("ms-settings:sound"); }
            });
            self.audio_settings = open && !modal.should_close();
            return;
        }
        let mut changed = false;
        let modal = egui::Modal::new(egui::Id::new("audio-effects")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(580. + SCROLL);
            #[cfg(feature = "desktop")]
            native::devices_shown();
            // A dialog is offered 400 points of height unless told otherwise.
            ui.set_max_height(ctx.content_rect().height() - 60.);
            dialog_title(ui, "Audio & effects", "Output device and playback effects", &mut open);
            // Scrolls when the window is too short for all of it.
            egui::ScrollArea::vertical().auto_shrink([false, true]).max_height((ctx.content_rect().height() - 150.).max(200.)).show(ui, |ui| {
            // The bar at the side stands beside what scrolls, not on it.
            ui.set_max_width(ui.available_width() - SCROLL);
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
            if !status.error.is_empty() { ui.label(text(&status.error, Type::Label).color(color::DANGER)); }
            #[cfg(feature = "desktop")]
            {
                ui.add_space(space::L);
                self.headphone_row(ui);
            }
            ui.add_space(space::XL);
            ui.horizontal(|ui| {
                self.speed_slider(ui, 340.);
                ui.add_space(space::L);
                let mut keep = self.snapshot.audio.shape.keep_pitch;
                if buttons::switch(ui, &mut keep, "Keep the pitch").tip("Off, voices and instruments get higher when faster and lower when slower, like on a record player.").changed() { self.reshape(|s| s.keep_pitch = keep); }
            });
            ui.add_space(space::L);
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
                egui::Frame::NONE.fill(theme::card().0).stroke(egui::Stroke::new(1_f32, theme::card().1)).corner_radius(radius::L).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                    let inner = ui.available_width();
                    ui.set_width(inner);
                    changed |= buttons::value_slider_from(ui, "Preamp", &mut self.audio_form.preamp, -18.0..=6.0, " dB", inner, Some(0.));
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
                                ui.label(text(*label, Type::Caption).color(color::TEXT_2));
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
            ui.add(egui::Label::new(text("These apply to streamed songs and downloads. A song that only plays in the online player uses the Windows sound output instead.", Type::Caption)).wrap());
            });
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

    /// Adds songs to one of the account's playlists, or to a new one.
    pub(crate) fn playlist_dialog(&mut self, ctx: &egui::Context) {
        let Some(picker) = &mut self.picker else { return };
        let (mut open, mut chosen) = (true, None);
        let modal = egui::Modal::new(egui::Id::new("playlist-picker")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(400.);
            let about = match picker.songs.as_slice() { [] => "Only you can see it".to_string(), [song] => lyrics::clean(song).0, songs => format!("{} songs", songs.len()) };
            dialog_title(ui, if picker.songs.is_empty() { "New playlist" } else { "Add to playlist" }, &about, &mut open);
            ui.add_enabled_ui(!picker.busy, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::S;
                    let input = crate::buttons::field(ui, egui::TextEdit::singleline(&mut picker.name).id(egui::Id::new("new-playlist-name")).char_limit(150).desired_width(400. - 24. - space::S - buttons::pill_width(ui, false, "Create", size::HIT_L)).margin(egui::Margin::symmetric(16, 9)).font(font(Type::Body)).hint_text(egui::RichText::new("New playlist name").color(color::TEXT_3)));
                    let named = !picker.name.trim().is_empty();
                    let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.add_enabled_ui(named, |ui| buttons::pill(ui, None, "Create", if named { Kind::Primary } else { Kind::Secondary }, Vec2::new(0., size::HIT_L))).inner.clicked() || enter) && named { chosen = Some(None); }
                });
                if picker.songs.is_empty() { return; }
                ui.add_space(space::L);
                match &picker.lists {
                    None => { ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(14.).color(color::TEXT_3)); ui.label(text("Loading your playlists…", Type::Label)); }); }
                    Some(Err(e)) => { ui.add(egui::Label::new(text(e, Type::Label).color(color::DANGER)).wrap()); }
                    Some(Ok(lists)) if lists.is_empty() => { ui.label(text("You have no playlists yet. Name one above to create it.", Type::Label)); }
                    Some(Ok(lists)) => {
                        egui::ScrollArea::vertical().auto_shrink([false, true]).max_height((ctx.content_rect().height() - 320.).clamp(140., 360.)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.;
                            for list in lists {
                                ui.horizontal(|ui| {
                                    ui.add_space(6.);
                                    ui.set_width(ui.available_width() - 6. - SCROLL);
                                    if super::shell::compact_row(ui, list, size::ROW, false, &list.id).clicked() { chosen = Some(Some(list.clone())); }
                                });
                            }
                        });
                    }
                }
            });
            if picker.busy { ui.add_space(space::M); ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(14.).color(color::TEXT_3)); ui.label(text("Saving…", Type::Label)); }); }
            if !picker.error.is_empty() { ui.add_space(space::M); ui.add(egui::Label::new(text(&picker.error, Type::Label).color(color::DANGER)).wrap()); }
        });
        if !open || modal.should_close() { self.picker = None; } else if let Some(list) = chosen { self.save_to_playlist(list); }
    }

    pub(crate) fn connect_dialog(&mut self, ctx: &egui::Context) {
        if !self.music_consent { return; }
        let mut open = true;
        let modal = egui::Modal::new(egui::Id::new("connect-music")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(500. + SCROLL);
            // A dialog is offered 400 points of height unless told otherwise.
            ui.set_max_height(ctx.content_rect().height() - 60.);
            dialog_title(ui, "Connect YouTube Music", "Sign in once; SkewPlay remembers you", &mut open);
            egui::ScrollArea::vertical().auto_shrink([false, true]).max_height((ctx.content_rect().height() - 150.).max(200.)).show(ui, |ui| {
            // The bar at the side stands beside what scrolls, not on it.
            ui.set_max_width(ui.available_width() - SCROLL);
            let in_app = cfg!(all(windows, feature = "desktop"));
            let google = crate::google_sign_in_available() && !in_app;
            ui.add(egui::Label::new(text("Sign in with your Google account on Google's own page, inside SkewPlay. Your password goes only to Google; SkewPlay keeps the resulting YouTube Music session in Windows Credential Manager.", Type::Body)).wrap());
            #[cfg(feature = "desktop")]
            let saved = crate::music::has_browser_session();
            #[cfg(not(feature = "desktop"))]
            let saved = false;
            if in_app || google || saved { ui.add_space(space::L); ui.horizontal(|ui| {
                if in_app && ui.add_enabled_ui(!self.busy, |ui| buttons::pill(ui, None, "Sign in with Google", Kind::Primary, Vec2::new(0., size::HIT_L))).inner.clicked() { self.sign_in(false); }
                if google && ui.add_enabled_ui(!self.busy, |ui| buttons::pill(ui, None, "Continue with Google ↗", Kind::Primary, Vec2::new(0., size::HIT_L))).inner.clicked() { self.music_consent = false; self.login(); }
                #[cfg(feature = "desktop")]
                if saved && ui.add_enabled_ui(!self.busy, |ui| buttons::pill(ui, None, "Use saved Music connection", Kind::Secondary, Vec2::new(0., size::HIT_L))).inner.clicked() {
                    self.busy = true;
                    self.music_consent = false;
                    let tx = self.tx.clone();
                    std::thread::spawn(move || { let _ = tx.send(crate::Message::Login(native::restore_music_connection())); });
                }
            }); }
            if saved {
                ui.add_space(space::XS);
                ui.label(text("A Music connection is already saved on this PC.", Type::Caption));
            }
            ui.add_space(space::XL);
            buttons::disclosure_with_default(ui, egui::Id::new("advanced-music"), "Advanced: paste a Music session instead", !in_app && !google, |ui| {
                if buttons::link(ui, "Open YouTube Music ↗").clicked() { let _ = webbrowser_open("https://music.youtube.com/"); }
                ui.label("1. Sign in to the right account at music.youtube.com.\n2. Press F12, open Network, filter for browse, then reload Home.\n3. Select a browse request: right-click → Copy → Copy as cURL (bash).\n4. Paste the headers below. Don't send them in chat.");
                ui.add_space(space::S);
                ui.add(egui::Label::new(text("These headers are login credentials. They are validated against YouTube Music and saved only in Windows Credential Manager. SkewPlay sends them only to music.youtube.com; it does not read your browser's cookie database.", Type::Caption)).wrap());
                ui.add_space(space::S);
                egui::ScrollArea::vertical().id_salt("session_input").max_height(90.).show(ui, |ui| { crate::music_session_input(ui, &mut self.browser_headers, &mut self.browser_focus); });
                ui.add_space(space::M);
                ui.horizontal(|ui| {
                    let can_connect = !self.busy && !self.browser_headers.trim().is_empty();
                    let submit = ui.add_enabled_ui(can_connect, |ui| buttons::pill(ui, None, "Validate and connect", if can_connect { Kind::Primary } else { Kind::Secondary }, Vec2::new(0., size::HIT))).inner.clicked() || ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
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
