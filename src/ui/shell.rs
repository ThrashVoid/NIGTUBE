//! App chrome: window layout, toolbar, now-playing rail and the dock (navigation and player in one bar).
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, state, text, Type};
use crate::{lyrics, presentation, queue, Nigtube};
#[cfg(all(windows, feature = "desktop"))]
use crate::embedded;
#[cfg(feature = "desktop")]
use crate::native;
use super::prefs::Labels;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};

/// Window regions for the library layout.
#[derive(Clone, Copy, Debug)]
pub struct Shell {
    pub main: Rect,
    pub rail: Rect,
    pub toolbar: Rect,
    pub player: Rect,
}

/// Height reserved at the bottom of the window for the floating dock (navigation and player in one bar).
pub const PLAYER_ZONE: f32 = size::PLAYER + 2. * FLOAT_GAP;

/// Space between the window edge and the floating dock and rail.
pub const FLOAT_GAP: f32 = 12.;

/// Opaque regions: the toolbar runs along the top of the content column; the rail and the
/// dock float as rounded panels, inset from the window edge, with the dock along the bottom.
pub fn shell_layout(screen: Rect, rail: bool) -> Shell {
    let w = screen.width();
    let rail_w = if rail { (w * 0.22).clamp(288., 340.) } else { 0. };
    let top_h = screen.height() - PLAYER_ZONE;
    let rail = if rail_w > 0. {
        Rect::from_min_max(Pos2::new(screen.right() - rail_w, screen.top() + FLOAT_GAP), Pos2::new(screen.right() - FLOAT_GAP, screen.top() + top_h))
    } else {
        Rect::from_min_max(Pos2::new(screen.right(), screen.top()), Pos2::new(screen.right(), screen.top() + top_h))
    };
    let content_right = if rail_w > 0. { rail.left() - FLOAT_GAP } else { screen.right() };
    let toolbar = Rect::from_min_max(Pos2::new(screen.left() + 16., screen.top() + 8.), Pos2::new(content_right - 16., screen.top() + 8. + size::TOOLBAR));
    let main = Rect::from_min_max(Pos2::new(screen.left(), toolbar.bottom()), Pos2::new(content_right, screen.top() + top_h));
    let player = Rect::from_min_max(Pos2::new(screen.left() + FLOAT_GAP, screen.bottom() - FLOAT_GAP - size::PLAYER), Pos2::new(screen.right() - FLOAT_GAP, screen.bottom() - FLOAT_GAP));
    Shell { main, rail, toolbar, player }
}

/// Toolbar badge shown while a private session is on.
const PRIVATE_LABEL: &str = "Private session";

/// Destinations at the start of the dock, in order: id, label.
pub const DOCK_ITEMS: [(&str, &str); 5] = [("home", "Home"), ("search", "Search"), ("library", "Playlists"), ("downloads", "Downloads"), ("audio", "Audio")];

/// Width of one labelled dock button, and of one icon-only button in narrow windows.
pub const DOCK_ITEM: f32 = 72.;
pub const DOCK_ITEM_COMPACT: f32 = 44.;

/// Below this window width the dock's destinations drop their labels to give the player room.
pub const DOCK_LABELS_FROM: f32 = 1360.;
/// Narrowest dock that fits labels at all (Settings → Dock labels → Always).
pub const DOCK_LABELS_MIN: f32 = 1180.;

/// The dock's columns, left to right: destinations, song, transport (centred in the space
/// between the song and the actions), and player actions.
/// In a dock narrower than this the volume slider is left out (the volume number stays, and
/// can be dragged or typed into), and the room goes to the song title.
pub const DOCK_SLIDER_FROM: f32 = 1100.;

/// Narrowest the transport column gets: the five transport buttons, and a usable seek bar.
const TRANSPORT_MIN: f32 = 300.;

/// The like button joins the song column only when the title keeps at least 110 px beside it.
pub fn dock_heart(song_width: f32) -> bool {
    song_width - 56. - space::M - size::HIT - space::XS >= 110.
}

/// Widest the transport column gets; beyond this a longer seek bar stops helping.
const TRANSPORT_MAX: f32 = 780.;

/// The actions column without the volume slider: volume number and icon, and three buttons.
/// In a column this narrow the full-screen button is left out (the cover and F11 open it).
const ACTIONS_MIN: f32 = 200.;

/// Width the volume slider gets in an actions column of `width`, or `None` if it doesn't fit.
pub fn volume_slider_width(width: f32) -> Option<f32> {
    let room = width - (40. + 20. + space::S + size::HIT * 4. + space::XS * 8.);
    (room >= 56.).then(|| room.min(110.))
}

/// Whether the dock's destinations carry labels in a dock `width` wide.
pub fn dock_labelled(width: f32, labels: Labels) -> bool {
    // "Always" still drops labels in docks too narrow to fit them beside a legible song title.
    match labels { Labels::Always => width >= DOCK_LABELS_MIN, Labels::Never => false, Labels::Auto => width >= DOCK_LABELS_FROM }
}

pub fn player_layout(bounds: Rect, labels: Labels, slider: bool) -> [Rect; 4] {
    let w = bounds.width();
    let item = if dock_labelled(w, labels) { DOCK_ITEM } else { DOCK_ITEM_COMPACT };
    let nav = Rect::from_min_size(bounds.min, Vec2::new(DOCK_ITEMS.len() as f32 * item, bounds.height()));
    let song_left = nav.right() + space::L + 1. + space::L;
    let right_width = if slider && w >= DOCK_SLIDER_FROM { (w * 0.24).clamp(304., 370.) } else { ACTIONS_MIN };
    let right = Rect::from_min_max(Pos2::new(bounds.right() - right_width, bounds.top()), bounds.max);
    // The song column takes its share, but never squeezes the transport below its minimum;
    // in a compact dock it takes whatever the transport doesn't need, so the title stays legible.
    let room = right.left() - song_left - 2. * space::L;
    let transport_ideal = if w >= DOCK_SLIDER_FROM { 360. } else { TRANSPORT_MIN };
    let song_w = (w * 0.18).max(room - transport_ideal).clamp(120., 340.).min(room - TRANSPORT_MIN);
    let song = Rect::from_min_size(Pos2::new(song_left, bounds.top()), Vec2::new(song_w, bounds.height()));
    let gap = Rect::from_min_max(Pos2::new(song.right() + space::L, bounds.top()), Pos2::new(right.left() - space::L, bounds.bottom()));
    let middle = Rect::from_center_size(gap.center(), Vec2::new(gap.width().min(TRANSPORT_MAX), bounds.height()));
    [nav, song, middle, right]
}

impl Nigtube {
    pub(crate) fn open_full_player(&mut self, ctx: &egui::Context) {
        self.full_lyrics = false;
        self.full_player = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
    }
    pub(crate) fn close_full_player(&mut self, ctx: &egui::Context) {
        self.full_player = false;
        self.full_lyrics = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }

    pub(crate) fn toolbar(&mut self, ctx: &egui::Context, rect: Rect) {
        let search_id = egui::Id::new("music-search");
        let mut submit = false;
        let mut search_bounds = None;
        if ctx.memory(|m| m.has_focus(search_id)) {
            if self.suggestions.open {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) { self.suggestions.step(false); }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) { self.suggestions.step(true); }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) { self.suggestions.open = false; }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                if self.suggestions.open { if let Some(value) = self.suggestions.chosen() { self.query = value; } }
                submit = true;
            }
        }
        Self::region(ctx, "toolbar", rect, super::margins::TOOLBAR, |ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            ui.horizontal_centered(|ui| {
                self.brand(ui);
                ui.add_space(space::L);
                if ui.add_enabled_ui(!self.nav_back.is_empty(), |ui| icons::button(ui, Icon::Back, "Back")).inner.clicked() {
                    if let Some(page) = self.nav_back.pop() {
                        self.nav_forward.push(self.page.clone());
                        self.page = page.clone();
                        self.observed_page = page;
                    }
                }
                if ui.add_enabled_ui(!self.nav_forward.is_empty(), |ui| icons::button(ui, Icon::Forward, "Forward")).inner.clicked() {
                    if let Some(page) = self.nav_forward.pop() {
                        self.nav_back.push(self.page.clone());
                        self.page = page.clone();
                        self.observed_page = page;
                    }
                }
                ui.add_space(space::M);
                // The right cluster is two icon buttons and the account button; search takes the remaining width up to a comfortable measure.
                let private_w = if self.private { buttons::pill_width(ui, false, PRIVATE_LABEL, size::HIT) + space::XS } else { 0. };
                let right_cluster = 3. * size::HIT + 2. * space::XS + space::L + 2. * theme::FOCUS_GAP + private_w;
                let search_width = (ui.available_width() - right_cluster).clamp(160., 560.);
                let (field, field_response) = ui.allocate_exact_size(Vec2::new(search_width, size::HIT_L), egui::Sense::click());
                let focused = ctx.memory(|m| m.has_focus(search_id));
                let hover = ui.ctx().animate_bool_with_time(field_response.id.with("hover"), field_response.hovered() || focused, ui.style().animation_time);
                ui.painter().rect_filled(field, radius::M, color::FIELD());
                ui.painter().rect_stroke(field, radius::M, egui::Stroke::new(1_f32, icons::lerp(color::CONTROL(), color::TEXT_2(), hover)), egui::StrokeKind::Inside);
                if focused {
                    ui.painter().rect_stroke(field.expand(theme::FOCUS_GAP), radius::M + theme::FOCUS_GAP, egui::Stroke::new(theme::FOCUS_WIDTH, color::FOCUS()), egui::StrokeKind::Outside);
                }
                icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(field.left() + 20., field.center().y), Vec2::splat(size::ICON_S)), Icon::Search, if focused { color::TEXT() } else { color::TEXT_2() });
                let show_hint = !focused && self.query.is_empty();
                let input_rect = Rect::from_min_max(Pos2::new(field.left() + 38., field.center().y - 11.), Pos2::new(field.right() - if show_hint { 64. } else { 14. }, field.center().y + 11.));
                let input = ui.put(input_rect, egui::TextEdit::singleline(&mut self.query).id(search_id).font(theme::font(Type::Body)).frame(false).margin(egui::Margin::ZERO).text_color(color::TEXT()).hint_text(egui::RichText::new("Search songs, artists, albums").color(color::TEXT_3())));
                if show_hint {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(field.right() - 60., field.top()), Pos2::new(field.right() - 10., field.bottom()))).layout(Layout::right_to_left(Align::Center)));
                    buttons::keycap(&mut child, "Ctrl K");
                }
                if field_response.clicked() { input.request_focus(); }
                search_bounds = Some(field);
                let focus_requested = self.search_focus;
                if focus_requested { input.request_focus(); self.search_focus = false; }
                if input.changed() || input.gained_focus() || focus_requested {
                    let local = self.suggestion_terms();
                    self.suggestions.edit(&self.query, local, std::time::Instant::now());
                }
                if input.lost_focus() && !ui.input(|i| i.pointer.any_pressed()) && !submit { self.suggestions.open = false; }
                if input.has_focus() { ctx.request_repaint_after(std::time::Duration::from_millis(50)); }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.account_button(ui);
                    let appearance = icons::toggle(ui, Icon::Appearance, "Settings", self.settings);
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(super::overlays::APPEARANCE_ANCHOR), appearance.rect));
                    if appearance.clicked() { self.settings = !self.settings; }
                    if ui.add_enabled_ui(!self.home_loading, |ui| icons::button(ui, Icon::Refresh, "Refresh your recommendations")).inner.clicked() { self.refresh_home(); }
                    if self.private && buttons::pill(ui, None, PRIVATE_LABEL, Kind::Secondary, Vec2::new(0., size::HIT)).on_hover_text("Private session: songs and searches aren't added to your history. Click to end it.").clicked() {
                        self.private = false;
                        self.show_notice("Private session ended");
                    }
                });
            });
        });
        if submit { self.search(false); ctx.memory_mut(|m| m.surrender_focus(search_id)); }
        if let Some(bounds) = search_bounds { self.suggestions_popup(ctx, bounds); }
        #[cfg(feature = "desktop")]
        if let Some((generation, query)) = self.suggestions.request(std::time::Instant::now(), self.snapshot.connected && self.preview_path.is_none()) {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let result = crate::music::suggestions(&query);
                let _ = tx.send(crate::Message::Suggestions(generation, result));
                ctx.request_repaint();
            });
        }
    }

    /// Logo and word mark at the start of the toolbar.
    fn brand(&self, ui: &mut egui::Ui) {
        let mut job = egui::text::LayoutJob::default();
        job.append("NIGTUBE", 0., egui::TextFormat { font_id: egui::FontId::new(16., theme::strong()), color: color::TEXT(), extra_letter_spacing: 2.2, ..Default::default() });
        let galley = ui.painter().layout_job(job);
        let (r, _) = ui.allocate_exact_size(Vec2::new(26. + space::M + galley.size().x, size::HIT), egui::Sense::hover());
        let logo = Rect::from_center_size(Pos2::new(r.left() + 13., r.center().y), Vec2::splat(26.));
        egui::Image::new(&self.logo).paint_at(ui, logo);
        ui.painter().galley(Pos2::new(logo.right() + space::M, r.center().y - galley.size().y * 0.5), galley, color::TEXT());
    }

    fn dock_item(&mut self, ui: &mut egui::Ui, id: &str, label: &str, item: Vec2) {
        let selected = !self.full_player && self.page == id;
        let (r, response) = ui.allocate_exact_size(item, egui::Sense::click());
        // The selected fill is one shared indicator that glides between items (see `player`).
        buttons::surface(ui, r, &response, false, radius::XL);
        let name = if id == "audio" { "Audio & effects" } else { label };
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, name));
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                let icon = match id { "home" => Icon::Home, "search" => Icon::Search, "library" => Icon::Library, "downloads" => Icon::Download, "audio" => Icon::Audio, _ => Icon::Lyrics };
        let hover = ui.ctx().animate_bool_with_time(response.id.with("dock-hover"), response.hovered(), ui.style().animation_time);
        let chosen = ui.ctx().animate_bool_with_time(response.id.with("dock-selected"), selected, theme::GLIDE);
        let fg = icons::lerp(icons::lerp(color::TEXT_2(), color::TEXT(), hover), color::TEXT(), chosen);
        let labelled = r.width() >= DOCK_ITEM - 0.5;
        let icon_at = if labelled { Pos2::new(r.center().x, r.top() + 19.) } else { r.center() };
        let lift = if labelled { -1.5 * chosen } else { 0. };
        icons::paint(ui.painter(), Rect::from_center_size(icon_at + Vec2::new(0., lift), Vec2::splat(size::ICON)), icon, icons::lerp(fg, theme::accent(ui.ctx()), chosen));
        let response = if labelled { response } else { response.on_hover_text(name) };
        if labelled {
            ui.painter().text(Pos2::new(r.center().x, r.bottom() - 15.), egui::Align2::CENTER_CENTER, label, font(if selected { Type::Label } else { Type::Caption }), fg);
        }
        if id == "downloads" {
            let active = self.snapshot.jobs.iter().filter(|j| ["queued", "downloading", "converting"].contains(&j.status.as_str())).count();
            if active > 0 {
                let badge = Rect::from_center_size(Pos2::new(icon_at.x + 14., icon_at.y - 8.), Vec2::new(20., 16.));
                ui.painter().rect_filled(badge, 8., theme::accent(ui.ctx()));
                ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, active.to_string(), font(Type::Overline), color::ON_PRIMARY());
            }
        }
        if response.clicked() { self.go_to(ui.ctx(), id); }
    }

    /// Account avatar at the end of the toolbar; opens the account menu.
    fn account_button(&mut self, ui: &mut egui::Ui) {
        let (r, response) = ui.allocate_exact_size(Vec2::splat(size::HIT), egui::Sense::click());
        let connected = self.snapshot.connected;
        let name = if connected && !self.home_profile.is_empty() { self.home_profile.clone() } else if connected { "Your account".into() } else { "Sign in".into() };
        buttons::surface(ui, r, &response, false, size::HIT * 0.5);
        if connected {
            buttons::avatar(ui.painter(), r.center(), 28., &name, theme::accent(ui.ctx()));
        } else {
            ui.painter().circle_filled(r.center(), 14., color::SURFACE_STRONG());
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(size::ICON_S)), Icon::Music, color::TEXT_2());
        }
        if connected && !self.home_error.is_empty() {
            ui.painter().circle_filled(r.right_top() + Vec2::new(-6., 6.), 4., color::DANGER());
        }
        let status = if !connected { "Not connected" } else if self.home_error.is_empty() { "Signed in" } else { "Needs reconnecting" };
        let label = format!("Account: {name}, {status}");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{name} · {status}"));
        egui::Popup::menu(&response).align(egui::RectAlign::BOTTOM_END).gap(space::S).width(240.).show(|ui| {
            self.account_menu_contents(ui);
        });
    }

    pub(crate) fn account_menu_contents(&mut self, ui: &mut egui::Ui) {
        let connected = self.snapshot.connected;
        buttons::menu_heading(ui, if connected { "Account connected" } else { "Bring your music along" });
        let sign_in = buttons::menu_row(ui, Some(if connected { Icon::Refresh } else { Icon::Music }), if connected { "Switch account" } else { "Sign in with Google" }, buttons::Accessory::None, false);
        if sign_in.clicked() {
            ui.close();
            self.sign_in(connected);
        }
        if buttons::menu_item(ui, Some(Icon::Library), "Other ways to connect…").clicked() {
            ui.close();
            self.music_consent = true;
            self.browser_focus = true;
        }
        if connected {
            buttons::menu_separator(ui);
            if buttons::menu_row(ui, Some(Icon::SignOut), "Disconnect", buttons::Accessory::None, true).clicked() {
                ui.close();
                #[cfg(feature = "desktop")]
                {
                    crate::signin::forget();
                    let tx = self.tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::Message::Login(native::disconnect()));
                    });
                }
            }
        }
    }

    /// Opens a destination from the dock.
    pub(crate) fn go_to(&mut self, ctx: &egui::Context, id: &str) {
        if id == "audio" { self.open_audio(); return; }
        if self.full_player { self.close_full_player(ctx); }
        if id == "lyrics" { self.open_lyrics(ctx); return; }
        self.page = id.into();
        if id == "home" {
            self.playlists = false;
            if self.home.is_empty() { self.refresh_home(); }
        }
        if id == "search" {
            self.search_focus = true;
            self.tracks.clear();
            self.playlists = false;
        }
        if id == "library" { self.search(true); }
    }

    /// The right rail: current song (and the embedded player area), then the queue and history.
    pub(crate) fn now_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        Self::region(ctx, "now", rect, super::margins::NOW, |ui| {
            // Rows stop at the inner edge so the rounded panel keeps clear padding at its foot.
            let inner = ui.max_rect();
            ui.set_clip_rect(Rect::from_min_max(rect.min, Pos2::new(rect.right(), inner.bottom())));
            let width = ui.available_width();
            let current = self.snapshot.current.clone();
            let (head, _) = ui.allocate_exact_size(Vec2::new(width, size::TOOLBAR), egui::Sense::hover());
            ui.painter().text(head.left_center(), egui::Align2::LEFT_CENTER, if current.is_some() || self.featured().is_none() { "Now playing" } else { "Ready to play" }, font(Type::Headline), color::TEXT());
            let mut head_ui = ui.new_child(egui::UiBuilder::new().max_rect(head).layout(Layout::right_to_left(Align::Center)));
            if icons::button(&mut head_ui, Icon::Expand, "Open full-screen player").clicked() { self.open_full_player(ctx); }
            ui.add_space(space::XS);
            let Some(track) = current.clone().or_else(|| self.featured()) else {
                ui.add_space(space::XXL);
                empty_note(ui, Icon::Music, "Nothing playing", "Pick a song from Home or search to start listening.");
                return;
            };
            let side = width.min((rect.height() * 0.4).max(160.));
            let art_pos = ui.cursor().min;
            let art_rect = Rect::from_min_size(art_pos, Vec2::splat(side));
            theme::art_shadow(ui.painter(), art_rect, radius::L, 16.);
            ui.painter().rect_filled(art_rect, radius::L, color::SKELETON());
            if self.featured_art(ui, &track, side, radius::L).on_hover_text("Open full-screen player").clicked() { self.open_full_player(ctx); }
            ui.add_space(space::L);
            let (title, _) = lyrics::clean(&track);
            let mut job = egui::text::LayoutJob::simple(title, font(Type::Title), color::TEXT(), width);
            job.wrap.max_rows = 2;
            ui.add(egui::Label::new(job).selectable(false));
            ui.add_space(space::XXS);
            ui.add(egui::Label::new(text(presentation::artist(&track), Type::Body)).truncate().selectable(false));
            if self.snapshot.preparing {
                ui.add_space(space::XS);
                ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(12.).color(color::TEXT_3())); ui.label(text("Preparing audio…", Type::Caption)); });
            }
            ui.add_space(space::M);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                if current.is_none() {
                    if buttons::pill(ui, Some(Icon::Play), "Play", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { self.play_selection(track.clone()); }
                    ui.add_space(space::XS);
                }
                if !track.id.starts_with("browse:") && icons::button(ui, Icon::Download, "Download MP3").clicked() { self.download(track.clone()); }
                if icons::button(ui, Icon::Lyrics, "Lyrics").clicked() { self.open_lyrics(ctx); }
                if icons::toggle(ui, Icon::Queue, "Queue", self.queue_open).clicked() { self.queue_open = !self.queue_open; }
            });
            // Up next from the session queue, read in place: only the rows that fit are visited.
            let start = match self.queue.cursor { Some(c) if current.is_some() => c + 1, _ => self.queue.tracks.len() };
            let upcoming = self.queue.tracks.len().saturating_sub(start);
            let current_id = current.as_ref().map(|c| c.id.clone());
            let has_recent = self.recent.iter().any(|r| Some(&r.track.id) != current_id.as_ref());
            let row = 52.;
            let mut room = ((ui.available_height() - 60.) / row).floor().max(0.) as usize;
            // Leave space for a few recently played songs when there is history and a tall rail.
            let next_rows = if has_recent && room >= 7 { 3 } else { 5 };
            if upcoming > 0 && room > 0 {
                ui.add_space(space::XL);
                let mut open_queue = false;
                rail_heading(ui, "Up next", if self.queue.shuffle { Some("Shuffle on") } else { None }, Some(("Open queue", &mut open_queue)));
                if open_queue { self.queue_open = true; }
                ui.add_space(space::XS);
                let mut play = None;
                for (index, track) in self.queue.tracks.iter().enumerate().skip(start).take(room.min(next_rows)) {
                    if compact_row(ui, track, row, false, ("rail-next", index)).clicked() { play = Some(index); }
                }
                room = room.saturating_sub(upcoming.min(next_rows) + 1);
                if let Some(i) = play { if let Some(t) = self.queue.select(i) { self.play(t, None); } }
            }
            let recent = || self.recent.iter().map(|r| &r.track).filter(|t| Some(&t.id) != current_id.as_ref());
            if room > 1 && has_recent {
                ui.add_space(space::XL);
                rail_heading(ui, "Recently played", None, None);
                ui.add_space(space::XS);
                let mut pick = None;
                for (i, track) in recent().take((room - 1).min(4)).enumerate() {
                    if compact_row(ui, track, row, false, ("rail-recent", i)).clicked() { pick = Some(track.clone()); }
                }
                if let Some(track) = pick { self.play_selection(track); }
            }
        });
    }

    pub(crate) fn player(&mut self, ctx: &egui::Context, rect: Rect) {
        Self::region(ctx, "player", rect, super::margins::PLAYER, |ui| {
            let bounds = ui.available_rect_before_wrap();
            let [nav, left, middle, right] = player_layout(bounds, self.layout.labels, self.layout.volume_slider);
            let glide = if self.live { theme::GLIDE } else { 0. };
            // Destinations
            let item = Vec2::new(nav.width() / DOCK_ITEMS.len() as f32, 56.);
            // One selection indicator, shared by every destination, glides to the current page
            // and stretches its accent bar while it moves.
            if let Some(i) = DOCK_ITEMS.iter().position(|(id, _)| !self.full_player && self.page == *id) {
                let target = nav.left() + i as f32 * item.x;
                let x = theme::glide(ctx, egui::Id::new("dock-indicator"), target, glide);
                let pill = Rect::from_min_size(Pos2::new(x, nav.center().y - item.y * 0.5), item);
                ui.painter().rect_filled(pill, radius::XL, state::SELECTED());
                let stretch = ((x - target).abs() * 0.35).min(28.);
                ui.painter().rect_filled(Rect::from_center_size(Pos2::new(pill.center().x, pill.bottom() - 4.), Vec2::new(16. + stretch, 3.)), 1.5, theme::accent(ctx));
            }
            let mut nav_ui = ui.new_child(egui::UiBuilder::new().id_salt("dock-nav").max_rect(nav).layout(Layout::left_to_right(Align::Center)));
            nav_ui.spacing_mut().item_spacing.x = 0.;
            for (id, label) in DOCK_ITEMS {
                self.dock_item(&mut nav_ui, id, label, item);
            }
            // Song
            let cover = Rect::from_min_size(Pos2::new(left.left(), left.center().y - 28.), Vec2::splat(56.));
            let text_x = cover.right() + space::M;
            // The like button sits at the end of the song column.
            let show_heart = dock_heart(left.width());
            let heart = Rect::from_center_size(Pos2::new(left.right() - size::HIT * 0.5, left.center().y), Vec2::splat(size::HIT));
            let max_w = if show_heart { heart.left() - text_x - space::XS } else { left.right() - text_x - space::S };
            if let Some(track) = self.snapshot.current.clone().or_else(|| self.snapshot.pending.clone()) {
                // A new song fades and slides its title in instead of snapping.
                let now = ctx.input(|i| i.time);
                let key = egui::Id::new("dock-song");
                let since = match ctx.data(|d| d.get_temp::<(String, f64)>(key)) {
                    Some((id, at)) if id == track.id => at,
                    previous => {
                        let at = if previous.is_none() { now - 10. } else { now };
                        ctx.data_mut(|d| d.insert_temp(key, (track.id.clone(), at)));
                        at
                    }
                };
                let fade = if glide > 0. { theme::ease_out(((now - since) as f32 / (glide * 1.2)).clamp(0., 1.)) } else { 1. };
                if fade < 1. { ctx.request_repaint(); }
                let rise = (1. - fade) * 6.;
                ui.painter().rect_filled(cover, radius::M, color::SKELETON());
                Self::cover(&track, cover.size()).corner_radius(radius::M).tint(Color32::WHITE.gamma_multiply(fade)).paint_at(ui, cover);
                ui.painter().rect_stroke(cover, radius::M, egui::Stroke::new(1_f32, color::STROKE()), egui::StrokeKind::Inside);
                let response = ui.interact(cover, egui::Id::new("player-cover"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if self.full_player { "Return to library" } else { "Open full-screen player" });
                let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
                if hover > 0.01 {
                    ui.painter().rect_filled(cover, radius::M, Color32::from_black_alpha((120. * hover) as u8));
                    icons::paint(ui.painter(), Rect::from_center_size(cover.center(), Vec2::splat(18.)), if self.full_player { Icon::Collapse } else { Icon::Expand }, Color32::WHITE.gamma_multiply(hover));
                }
                if response.clicked() { if self.full_player { self.close_full_player(ctx); } else { self.open_full_player(ctx); } }
                let (title, _) = lyrics::clean(&track);
                theme::paint_line(ui.painter(), Pos2::new(text_x, left.center().y - 1. + rise), egui::Align2::LEFT_BOTTOM, &title, font(Type::BodyStrong), color::TEXT().gamma_multiply(fade), max_w);
                let sub = if self.snapshot.preparing { if self.snapshot.current.is_some() { "Preparing next song…".to_string() } else { "Preparing audio…".to_string() } } else { presentation::artist(&track) };
                theme::paint_line(ui.painter(), Pos2::new(text_x, left.center().y + 3. + rise * 1.4), egui::Align2::LEFT_TOP, &sub, font(Type::Label), color::TEXT_2().gamma_multiply(fade), max_w);
                let liked = crate::music::library::is_liked(&track.id);
                if show_heart {
                let mut heart_ui = ui.new_child(egui::UiBuilder::new().id_salt("dock-like").max_rect(heart).layout(Layout::left_to_right(Align::Center)));
                if icons::toggle(&mut heart_ui, if liked { Icon::HeartFilled } else { Icon::Heart }, if liked { "Remove from Liked music (L)" } else { "Like (L)" }, liked).clicked() { self.toggle_like(&track); }
                }
            } else {
                ui.painter().rect_filled(cover, radius::M, color::SURFACE_STRONG());
                icons::paint(ui.painter(), Rect::from_center_size(cover.center(), Vec2::splat(20.)), Icon::Music, color::TEXT_3());
                theme::paint_line(ui.painter(), Pos2::new(text_x, left.center().y - 1.), egui::Align2::LEFT_BOTTOM, "Nothing playing", font(Type::BodyStrong), color::TEXT(), max_w);
                theme::paint_line(ui.painter(), Pos2::new(text_x, left.center().y + 3.), egui::Align2::LEFT_TOP, "Pick a song to get started", font(Type::Label), color::TEXT_2(), max_w);
            }
            // Transport
            let cluster_w = 2. * size::HIT + 2. * size::HIT_L + size::PLAY + 4. * space::M;
            let cluster = Rect::from_center_size(Pos2::new(middle.center().x, middle.top() + 22.), Vec2::new(cluster_w, size::PLAY + 4.));
            // With nothing playing, controls that act on a song or a queue are shown disabled.
            let has_track = self.snapshot.current.is_some();
            let has_queue = has_track || !self.queue.tracks.is_empty();
            let mut controls = ui.new_child(egui::UiBuilder::new().id_salt("transport").max_rect(cluster).layout(Layout::left_to_right(Align::Center)));
            controls.spacing_mut().item_spacing.x = space::M;
            if controls.add_enabled_ui(has_queue, |ui| icons::toggle(ui, Icon::Shuffle, if self.queue.shuffle { "Shuffle on" } else { "Shuffle off" }, self.queue.shuffle)).inner.clicked() {
                self.queue.toggle_shuffle();
                #[cfg(feature = "desktop")] native::warm(self.queue.upcoming());
            }
            if transport(&mut controls, -1, self.snapshot.current.is_some(), self.snapshot.playing).clicked() { self.skip(-1); }
            if transport(&mut controls, 0, self.featured().is_some(), self.snapshot.playing).clicked() {
                if self.snapshot.current.is_some() {
                    #[cfg(feature = "desktop")] native::toggle();
                } else if let Some(t) = self.featured() { self.play_selection(t); }
            }
            if transport(&mut controls, 1, self.snapshot.current.is_some(), self.snapshot.playing).clicked() { self.skip(1); }
            if controls.add_enabled_ui(has_queue, |ui| icons::toggle(ui, if self.queue.repeat == queue::Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, self.queue.repeat.label(), self.queue.repeat != queue::Repeat::Off)).inner.clicked() {
                self.queue.repeat = self.queue.repeat.next();
                #[cfg(feature = "desktop")] native::warm(self.queue.upcoming());
            }
            let seek_y = middle.bottom() - 9.;
            let time_w = 40.;
            let time_c = if has_track { color::TEXT_3() } else { color::TEXT_DISABLED() };
            ui.painter().text(Pos2::new(middle.left() + time_w, seek_y), egui::Align2::RIGHT_CENTER, if has_track { crate::fmt(self.snapshot.position) } else { "–:––".into() }, font(Type::Caption), time_c);
            ui.painter().text(Pos2::new(middle.right() - time_w, seek_y), egui::Align2::LEFT_CENTER, if self.snapshot.duration > 0. && has_track { crate::fmt(self.snapshot.duration) } else { "–:––".into() }, font(Type::Caption), time_c);
            let seek = Rect::from_min_max(Pos2::new(middle.left() + time_w + space::S, seek_y - 9.), Pos2::new(middle.right() - time_w - space::S, seek_y + 9.));
            let mut seek_ui = ui.new_child(egui::UiBuilder::new().id_salt("seek").max_rect(seek).layout(Layout::left_to_right(Align::Center)));
            let mut pos = self.snapshot.position as f32;
            if !has_track { pos = 0.; }
            let seek_resp = seek_ui.add_enabled_ui(has_track && self.snapshot.duration > 0., |ui| buttons::bar_slider(ui, egui::Id::new("seek-bar"), &mut pos, 0.0..=self.snapshot.duration.max(1.) as f32, seek.width(), "Seek")).inner;
            if seek_resp.changed() {
                #[cfg(feature = "desktop")] native::seek(pos as f64);
            }
            // Hovering the seek bar previews the time under the pointer.
            if let Some(p) = seek_resp.hover_pos().filter(|_| has_track && self.snapshot.duration > 0.) {
                let bar = seek.shrink2(Vec2::new(4., 0.));
                let at = ((p.x - bar.left()) / bar.width()).clamp(0., 1.) as f64 * self.snapshot.duration;
                let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("seek-preview")));
                let galley = painter.layout_no_wrap(crate::fmt(at), font(Type::Caption), color::TEXT());
                let x = p.x.clamp(bar.left() + galley.size().x * 0.5 + 6., bar.right() - galley.size().x * 0.5 - 6.);
                let bubble = Rect::from_center_size(Pos2::new(x, seek.top() - 8.), galley.size() + Vec2::new(12., 6.));
                painter.rect_filled(bubble, radius::S, color::RAISED());
                painter.rect_stroke(bubble, radius::S, egui::Stroke::new(1_f32, color::STROKE_STRONG()), egui::StrokeKind::Inside);
                painter.galley(bubble.center() - galley.size() * 0.5, galley, color::TEXT());
            }
            // Actions
            let mut actions = ui.new_child(egui::UiBuilder::new().id_salt("player-actions").max_rect(right).layout(Layout::right_to_left(Align::Center)));
            actions.spacing_mut().item_spacing.x = space::XS;
            self.dock_more(&mut actions, ctx);
            let roomy = right.width() >= ACTIONS_MIN + size::HIT + space::XS;
            if roomy && actions.add_enabled_ui(self.full_player || has_track || self.snapshot.pending.is_some(), |ui| icons::button(ui, if self.full_player { Icon::Collapse } else { Icon::Expand }, if self.full_player { "Return to library" } else { "Full-screen player" })).inner.clicked() {
                if self.full_player { self.close_full_player(ctx); } else { self.open_full_player(ctx); }
            }
            let mut percent = crate::audio::volume_percent(self.snapshot.volume);
            let number = actions.scope(|ui| {
                let v = ui.visuals_mut();
                v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                v.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                v.widgets.inactive.fg_stroke.color = color::TEXT_2();
                v.widgets.inactive.bg_stroke = egui::Stroke::NONE;
                ui.style_mut().override_font_id = Some(font(Type::Caption));
                ui.add_sized([40., 24.], egui::DragValue::new(&mut percent).range(0.0..=100.0).speed(1.).fixed_decimals(0).suffix("%"))
            }).inner;
            let number_changed = number.on_hover_text("Player volume · drag or click to enter 0–100%").changed();
            let mut volume = percent as f32;
            let slider_changed = volume_slider_width(right.width()).filter(|_| self.layout.volume_slider).is_some_and(|slider_w| {
                let slider = buttons::bar_slider(&mut actions, egui::Id::new("volume-bar"), &mut volume, 0.0..=100.0, slider_w, "Volume").on_hover_text(format!("Player volume: {:.0}%", volume));
                slider.changed()
            });
            if slider_changed { percent = volume.round() as _; }
            if number_changed || slider_changed {
                let volume = crate::audio::volume_from_percent(percent.round());
                self.snapshot.volume = volume;
                #[cfg(feature = "desktop")] native::volume(volume);
            }
            let vol_icon = if percent < 0.5 { Icon::Muted } else if percent < 50. { Icon::VolumeLow } else { Icon::Volume };
            let (vr, _) = actions.allocate_exact_size(Vec2::new(20., size::HIT), egui::Sense::hover());
            icons::paint(actions.painter(), Rect::from_center_size(vr.center(), Vec2::splat(size::ICON)), vol_icon, color::TEXT_2());
            actions.add_space(space::S);
            if actions.add_enabled_ui(has_track || self.full_player, |ui| icons::toggle(ui, Icon::Lyrics, if self.full_lyrics && self.full_player { "Show album artwork" } else { "Full-screen lyrics" }, self.full_player && self.full_lyrics)).inner.clicked() {
                if self.full_player && self.full_lyrics { self.full_lyrics = false; } else { self.open_lyrics(ctx); }
            }
            if actions.add_enabled_ui(has_queue || self.queue_open, |ui| icons::toggle(ui, Icon::Queue, "Queue", self.queue_open)).inner.clicked() { self.queue_open = !self.queue_open; }
        });
    }

    pub(crate) fn featured_art(&mut self, ui: &mut egui::Ui, track: &Track, side: f32, rounding: f32) -> egui::Response {
        #[cfg(all(windows, feature = "desktop"))]
        let online = embedded::active();
        #[cfg(not(all(windows, feature = "desktop")))]
        let online = false;
        let size = if online { side.max(200.) } else { side };
        let response = ui.add(Self::cover(track, Vec2::splat(size)).corner_radius(rounding).sense(egui::Sense::click()));
        ui.painter().rect_stroke(response.rect, rounding, egui::Stroke::new(1_f32, color::STROKE()), egui::StrokeKind::Inside);
        if online && ui.clip_rect().contains_rect(response.rect) { self.online_bounds = Some(response.rect); }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}


fn rail_heading(ui: &mut egui::Ui, title: &str, note: Option<&str>, action: Option<(&str, &mut bool)>) {
    ui.horizontal(|ui| {
        ui.set_height(size::HIT - 4.);
        ui.label(text(title, Type::Subhead));
        if let Some(note) = note { ui.label(text(note, Type::Caption)); }
        if let Some((label, clicked)) = action {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if buttons::link(ui, label).clicked() { *clicked = true; }
            });
        }
    });
}

/// Compact song row used by the rail and full-screen player (cover, title, artist).
pub(crate) fn compact_row(ui: &mut egui::Ui, track: &Track, height: f32, active: bool, id: impl std::hash::Hash) -> egui::Response {
    let _ = id;
    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::click());
    buttons::surface(ui, r.expand2(Vec2::new(6., 0.)), &response, active, radius::M);
    let c = Rect::from_min_size(Pos2::new(r.left(), r.center().y - size::ROW_COVER * 0.5), Vec2::splat(size::ROW_COVER));
    ui.painter().rect_filled(c, radius::S, color::SKELETON());
    Nigtube::cover(track, c.size()).corner_radius(radius::S).paint_at(ui, c);
    let x = c.right() + space::M;
    let max_w = r.right() - x - space::S;
    let (title, _) = lyrics::clean(track);
    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y - 1.), egui::Align2::LEFT_BOTTOM, &title, font(Type::BodyStrong).clone(), if active { theme::accent(ui.ctx()) } else { color::TEXT() }, max_w);
    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y + 2.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Caption).clone(), color::TEXT_2(), max_w);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &title));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Centered icon + title + description, for empty and error states.
pub(crate) fn empty_note(ui: &mut egui::Ui, icon: Icon, title: &str, body: &str) {
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(56.), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 28., color::SURFACE_STRONG());
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(22.)), icon, color::TEXT_2());
        ui.add_space(space::M);
        ui.label(text(title, Type::Headline));
        ui.add_space(space::XXS);
        ui.add(egui::Label::new(text(body, Type::Label)).wrap());
    });
}

/// Previous / play-pause / next transport buttons.
pub(crate) fn transport(ui: &mut egui::Ui, kind: i32, enabled: bool, playing: bool) -> egui::Response {
    let hit = if kind == 0 { size::PLAY } else { size::HIT_L };
    let (r, response) = ui.add_enabled_ui(enabled, |ui| ui.allocate_exact_size(Vec2::splat(hit), egui::Sense::click())).inner;
    let enabled = enabled && ui.is_enabled();
    let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), enabled && response.hovered(), ui.style().animation_time);
    let down = ui.ctx().animate_bool_with_time(response.id.with("press"), enabled && response.is_pointer_button_down_on(), ui.style().animation_time * 0.6);
    let c = r.center();
    let label = if kind < 0 { "Previous" } else if kind > 0 { "Next" } else if playing { "Pause" } else { "Play" };
    if kind == 0 {
        let radius = hit * 0.5 * (1. + hover * 0.04 - down * 0.06);
        ui.painter().circle_filled(c, radius, if enabled { color::PRIMARY() } else { crate::theme::state::DISABLED() });
        let glyph = if playing { Icon::Pause } else { Icon::Play };
        let g = 16.;
        let offset = if playing { 0. } else { 1.5 };
        icons::paint(ui.painter(), Rect::from_center_size(c + Vec2::new(offset, 0.), Vec2::splat(g)), glyph, if enabled { color::ON_PRIMARY() } else { color::TEXT_DISABLED() });
        if enabled && response.has_focus() {
            ui.painter().circle_stroke(c, hit * 0.5 + theme::FOCUS_GAP + 1., egui::Stroke::new(theme::FOCUS_WIDTH, color::FOCUS()));
        }
    } else {
        buttons::surface(ui, r, &response, false, hit * 0.5);
        let tint = if enabled { icons::lerp(color::TEXT_2(), color::TEXT(), hover) } else { color::TEXT_DISABLED() };
        icons::paint(ui.painter(), Rect::from_center_size(c, Vec2::splat(15. - down)), if kind < 0 { Icon::Previous } else { Icon::Next }, tint);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    response.on_hover_text(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dock_columns_do_not_overlap_and_keep_room_for_the_transport() {
        // 1040 is the smallest window; the dock's content is inset by the float gap and its margins.
        for (labels, slider) in [(Labels::Auto, true), (Labels::Always, true), (Labels::Never, true), (Labels::Always, false)] {
        for window in [1040., 1081., 1163., 1165., 1200., 1230., 1400., 1460., 1860., 2500.] {
            let dock = shell_layout(Rect::from_min_size(Pos2::ZERO, Vec2::new(window, 900.)), true).player;
            let bounds = dock.shrink2(Vec2::new(super::super::margins::PLAYER.left as f32, super::super::margins::PLAYER.top as f32));
            let width = bounds.width();
            let [nav, song, transport, actions] = player_layout(bounds, labels, slider);
            assert!(nav.right() + 15. <= song.left());
            assert!(song.right() + 15. <= transport.left());
            assert!(transport.right() + 15. <= actions.left());
            assert!(actions.width() >= ACTIONS_MIN);
            assert!(transport.width() >= TRANSPORT_MIN, "transport too narrow at {window}: {}", transport.width());
            // Cover (56) and gaps leave at least 110 px for the title: room for "Golden Hours" (about 93 px).
            assert!(song.width() - 56. - space::M - space::S >= 110., "song title too narrow at {window}: {}", song.width());
            assert_eq!(volume_slider_width(actions.width()).is_some(), slider && width >= DOCK_SLIDER_FROM, "volume slider at {window}");
            assert!(nav.width() / DOCK_ITEMS.len() as f32 >= size::HIT_L, "dock buttons keep a comfortable hit size");
            assert!(bounds.contains_rect(nav) && bounds.contains_rect(song) && bounds.contains_rect(actions));
        }
        }
    }
    #[test]
    fn shell_regions_do_not_overlap_and_keep_content_above_the_player() {
        for (w, h, rail) in [(1040., 700., false), (1460., 960., true), (1920., 1080., true), (1280., 800., true)] {
            let s = shell_layout(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h)), rail);
            assert!(s.main.bottom() + 8. <= s.player.top(), "content must end above the dock");
            assert!(!rail || s.main.right() + 8. <= s.rail.left(), "content keeps a gap before the floating rail");
            assert!(s.main.right() <= s.rail.left() + 0.1);
            assert!(s.toolbar.left() > s.main.left() && s.toolbar.right() < s.main.right());
            assert!(s.player.left() >= 0. && s.player.right() <= w && s.player.bottom() <= h);
            assert!(s.main.width() >= 560., "main column too narrow at {w}");
        }
    }
}
