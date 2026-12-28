//! App chrome: window layout, the floating sidebar (navigation with the player at its foot), toolbar and now-playing rail.
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{Sleep, lyrics, presentation, queue, SkewPlay};
#[cfg(all(windows, feature = "desktop"))]
use crate::embedded;
#[cfg(feature = "desktop")]
use crate::native;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};

/// Window regions for the library layout.
#[derive(Clone, Copy, Debug)]
pub struct Shell {
    pub sidebar: Rect,
    /// The content pane (pages scroll inside it).
    pub main: Rect,
    pub rail: Rect,
    /// The toolbar's controls, inside `top`.
    pub toolbar: Rect,
    /// The toolbar's glass pane.
    pub top: Rect,
}

/// Space between the window edge and the floating sidebar, toolbar and rail.
pub const FLOAT_GAP: f32 = 12.;

/// Space kept clear at the bottom of the window by toasts and the queue. The player lives in the
/// sidebar everywhere, full screen included, so this is just the window margin.
pub fn bottom_zone() -> f32 { FLOAT_GAP }

/// Sidebar width folded to its icon strip, and open with labels.
pub const SIDEBAR_FOLDED: f32 = 72.;
pub const SIDEBAR_OPEN: f32 = 264.;

/// The library layout: a floating sidebar down the left (navigation, then the player at its
/// foot), the toolbar along the top of the content column, and the now-playing rail floating
/// on the right. `open` runs from 0 (folded) to 1 (open) while the sidebar eases between them.
pub fn shell_layout(screen: Rect, rail: bool, open: f32) -> Shell {
    let w = screen.width();
    let side_w = SIDEBAR_FOLDED + (SIDEBAR_OPEN - SIDEBAR_FOLDED) * open.clamp(0., 1.);
    let sidebar = Rect::from_min_max(screen.min + Vec2::splat(FLOAT_GAP), Pos2::new(screen.left() + FLOAT_GAP + side_w, screen.bottom() - FLOAT_GAP));
    let rail_w = if rail { (w * 0.22).clamp(288., 340.) } else { 0. };
    let rail = if rail_w > 0. {
        Rect::from_min_max(Pos2::new(screen.right() - rail_w, screen.top() + FLOAT_GAP), Pos2::new(screen.right() - FLOAT_GAP, screen.bottom() - FLOAT_GAP))
    } else {
        Rect::from_min_max(Pos2::new(screen.right(), screen.top()), Pos2::new(screen.right(), screen.bottom()))
    };
    // Toolbar and content float as two panes between the sidebar and the rail, the same gap
    // from every neighbour.
    let left = sidebar.right() + FLOAT_GAP;
    let right = if rail_w > 0. { rail.left() - FLOAT_GAP } else { screen.right() - FLOAT_GAP };
    let top = Rect::from_min_max(Pos2::new(left, screen.top() + FLOAT_GAP), Pos2::new(right, screen.top() + FLOAT_GAP + size::TOOLBAR));
    let toolbar = top.shrink2(Vec2::new(8., 0.));
    let main = Rect::from_min_max(Pos2::new(left, top.bottom() + FLOAT_GAP), Pos2::new(right, screen.bottom() - FLOAT_GAP));
    Shell { sidebar, main, rail, toolbar, top }
}

/// Sidebar destinations, in order: id, label.
pub const SIDEBAR_ITEMS: [(&str, &str); 8] = [("home", "Home"), ("search", "Search"), ("library", "Library"), ("spotify", "Spotify"), ("downloads", "Downloads"), ("lyrics", "Lyrics"), ("audio", "Audio & effects"), ("settings", "Settings")];

/// Height of one sidebar row, and of the player block at its foot (open and folded).
const SIDE_ROW: f32 = 40.;
const SIDE_PLAYER_OPEN: f32 = 200.;
const SIDE_PLAYER_FOLDED: f32 = 108.;
/// The song row (with its gap) of the open and the folded player, left out where the song is
/// already on show in the rail or in Now Playing.
const SONG_OPEN: f32 = 52. + space::XS + 2.;
const SONG_FOLDED: f32 = 48. + space::S + 2.;

/// The gap above the destinations and the height of each, for `room` below the brand row with
/// a player `player` tall at the foot: full size when they fit, closer together on a short
/// window (a small laptop, or Windows scaling at 125–150%).
fn side_rows(room: f32, player: f32) -> (f32, f32) {
    let rows = SIDEBAR_ITEMS.len() as f32;
    let spare = room - player - space::M;
    if spare >= space::XL + rows * (SIDE_ROW + 2.) { return (space::XL, SIDE_ROW); }
    (space::S, ((spare - space::S) / rows - 2.).clamp(24., SIDE_ROW))
}

/// The open player is laid out on a grid of five equal columns, so its controls line up and
/// mirror each other: the cover and the expand button take the outer columns of the song row,
/// shuffle and repeat (and lyrics and queue below them) the outer columns of the controls.
pub const SIDE_COLUMNS: usize = 5;

/// `row` split into the player's five equal columns, left to right.
pub fn side_columns(row: Rect) -> [Rect; SIDE_COLUMNS] {
    let w = row.width() / SIDE_COLUMNS as f32;
    std::array::from_fn(|i| Rect::from_min_size(Pos2::new(row.left() + w * i as f32, row.top()), Vec2::new(w, row.height())))
}

/// A child Ui of `side` × `side` centred on `centre`, for placing one control on the grid.
fn centred(ui: &mut egui::Ui, salt: impl std::hash::Hash, centre: Pos2, side: f32) -> egui::Ui {
    ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(Rect::from_center_size(centre, Vec2::splat(side))).layout(Layout::left_to_right(Align::Center)))
}

impl SkewPlay {
    /// Opens Now Playing in the window; full screen only if Settings asks for it.
    pub(crate) fn open_full_player(&mut self, ctx: &egui::Context) {
        self.full_lyrics = false;
        self.full_player = true;
        if self.fullscreen_now_playing && !Self::os_fullscreen(ctx) { ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true)); }
    }
    pub(crate) fn close_full_player(&mut self, ctx: &egui::Context) {
        self.full_player = false;
        self.full_lyrics = false;
        if Self::os_fullscreen(ctx) { ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false)); }
    }

    pub(crate) fn toolbar(&mut self, ctx: &egui::Context, rect: Rect) {
        let search_id = egui::Id::new("music-search");
        let mut submit = false;
        let mut search_bounds = None;
        let beside_spotify = self.beside_spotify();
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
                if ui.add_enabled_ui(self.nav.can_back(), |ui| icons::button(ui, Icon::Back, "Back")).inner.clicked() { self.go_back(); }
                if ui.add_enabled_ui(self.nav.can_forward(), |ui| icons::button(ui, Icon::Forward, "Forward")).inner.clicked() { self.go_forward(); }
                ui.add_space(space::M);
                // The right cluster is an icon button and the account button; search takes the remaining width up to a comfortable measure.
                let right_cluster = 2. * size::HIT + space::XS + space::L + 2. * theme::FOCUS_GAP;
                let search_width = (ui.available_width() - right_cluster).clamp(160., 560.);
                let (field, field_response) = ui.allocate_exact_size(Vec2::new(search_width, size::HIT_L), egui::Sense::click());
                let focused = ctx.memory(|m| m.has_focus(search_id));
                let hover = ui.ctx().animate_bool_with_time(field_response.id.with("hover"), field_response.hovered() || focused, ui.style().animation_time);
                let round = field.height() * 0.5;
                // The same clear glass as the buttons, so the toolbar shows through it.
                buttons::liquid(ui.painter(), field, round, &buttons::Liquid { tint: egui::Color32::WHITE, body: 0.07 + 0.04 * hover, hover: 0., down: 0., pointer: None });
                if focused {
                    ui.painter().rect_stroke(field.expand(theme::FOCUS_GAP), round + theme::FOCUS_GAP, egui::Stroke::new(theme::FOCUS_WIDTH, color::FOCUS), egui::StrokeKind::Outside);
                }
                icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(field.left() + 22., field.center().y), Vec2::splat(size::ICON_S)), Icon::Search, if focused { color::TEXT } else { color::TEXT_2 });
                let show_hint = !focused && self.query.is_empty();
                let input_rect = Rect::from_min_max(Pos2::new(field.left() + 42., field.center().y - 11.), Pos2::new(field.right() - if show_hint { 68. } else { 18. }, field.center().y + 11.));
                let input = ui.put(input_rect, egui::TextEdit::singleline(&mut self.query).id(search_id).vertical_align(Align::Center).font(theme::font(Type::Body)).frame(false).margin(egui::Margin::ZERO).text_color(color::TEXT).hint_text(egui::RichText::new(if beside_spotify { "Search Spotify" } else { "Search songs, artists, albums" }).color(color::TEXT_2)));
                if show_hint {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(field.right() - 64., field.top()), Pos2::new(field.right() - 12., field.bottom()))).layout(Layout::right_to_left(Align::Center)));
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
                // A click on a suggestion takes the focus away before it is one: it still counts.
                let on_list = ctx.pointer_interact_pos().and_then(|p| ctx.layer_id_at(p)).is_some_and(|l| l.id == egui::Id::new(super::overlays::SUGGESTIONS));
                if input.lost_focus() && !on_list && !ui.input(|i| i.pointer.any_pressed()) && !submit { self.suggestions.open = false; }
                if let Some(wait) = self.suggestions.due(std::time::Instant::now()) { ctx.request_repaint_after(wait); }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.account_button(ui);
                    #[cfg(feature = "desktop")]
                    if let crate::update::State::Available(release) = crate::update::state() {
                        if buttons::pill(ui, Some(Icon::Download), "Update", Kind::Primary, Vec2::new(0., size::HIT)).on_hover_text(format!("Build {} is available. Open Settings to install it.", release.build)).clicked() { self.go_to(ctx, "settings"); }
                    }
                    if ui.add_enabled_ui(!self.home_loading, |ui| icons::button(ui, Icon::Refresh, "Refresh your recommendations")).inner.clicked() { self.refresh_home(); }
                });
            });
        });
        if submit { self.search(); ctx.memory_mut(|m| m.surrender_focus(search_id)); }
        if let Some(bounds) = search_bounds { self.suggestions_popup(ctx, bounds); }
        #[cfg(feature = "desktop")]
        if let Some((generation, query)) = self.suggestions.request(std::time::Instant::now(), self.preview_path.is_none() && !self.beside_spotify()) {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let result = crate::music::suggestions(&query);
                let _ = tx.send(crate::Message::Suggestions(generation, result));
                ctx.request_repaint();
            });
        }
    }

    /// The floating sidebar: brand, destinations, the Glass switch, and the player at its foot.
    /// Folded, it is an icon strip in the same order, each icon named in a tooltip and to
    /// screen readers. `open` eases from 0 (folded) to 1 (open); labels appear past 0.6.
    /// `song` is false while the rail or Now Playing already shows the song.
    pub(crate) fn sidebar(&mut self, ctx: &egui::Context, rect: Rect, open: f32, song: bool) {
        let song = song || self.player_idle();
        let labels = open > 0.6;
        let fade = ((open - 0.6) / 0.4).clamp(0., 1.);
        Self::region(ctx, "sidebar", rect, egui::Margin::same(12), |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0., 2.);
            let width = ui.available_width();
            // Brand row, level with the toolbar's centre line: the logo keeps its place as the
            // sidebar folds, and the fold button sits at the row's end. Folded, the logo itself
            // is the button and turns into the sidebar icon on hover or focus.
            let (head, _) = ui.allocate_exact_size(Vec2::new(width, size::HIT), egui::Sense::hover());
            let logo = Rect::from_center_size(Pos2::new(head.left() + 24., head.center().y), Vec2::splat(28.));
            let fold_label = if self.sidebar_open { "Fold sidebar (Ctrl+B)" } else { "Open sidebar (Ctrl+B)" };
            if labels {
                egui::Image::new(&self.logo).paint_at(ui, logo);
                let mut job = egui::text::LayoutJob::default();
                job.append("SkewPlay", 0., egui::TextFormat { font_id: egui::FontId::new(15., theme::strong()), color: color::TEXT.gamma_multiply(fade), extra_letter_spacing: 2.4, ..Default::default() });
                let galley = ui.painter().layout_job(job);
                ui.painter().galley(Pos2::new(logo.right() + space::M, head.center().y - galley.size().y * 0.5), galley, color::TEXT);
                let mut end = centred(ui, "sidebar-fold", Pos2::new(head.right() - size::HIT * 0.5, head.center().y), size::HIT);
                if icons::button(&mut end, Icon::Sidebar, fold_label).clicked() { self.sidebar_open = false; }
            } else {
                let cell = Rect::from_center_size(logo.center(), Vec2::splat(size::HIT));
                let response = ui.interact(cell, egui::Id::new("sidebar-unfold"), egui::Sense::click());
                let show = ui.ctx().animate_bool_with_time(response.id.with("hover"), response.hovered() || response.has_focus(), ui.style().animation_time);
                buttons::glass_surface(ui, cell, &response, false, size::HIT * 0.5);
                if show < 0.99 { egui::Image::new(&self.logo).tint(Color32::WHITE.gamma_multiply(1. - show)).paint_at(ui, logo); }
                if show > 0.01 { icons::paint(ui.painter(), Rect::from_center_size(cell.center(), Vec2::splat(size::ICON)), Icon::Sidebar, color::TEXT.gamma_multiply(show)); }
                response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, fold_label));
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(fold_label).clicked() { self.sidebar_open = true; }
            }
            let player_h = if !labels { SIDE_PLAYER_FOLDED - if song { 0. } else { SONG_FOLDED } } else if self.player_idle() { 52. } else { SIDE_PLAYER_OPEN - if song { 0. } else { SONG_OPEN } };
            let (gap, row) = side_rows(ui.available_height(), player_h);
            ui.add_space(gap);
            for (id, label) in SIDEBAR_ITEMS {
                self.side_item(ui, id, label, Vec2::new(width, row), labels, fade);
            }
            ui.add_space((ui.available_height() - player_h).max(space::M));
            if song { self.side_song(ctx, ui, width, labels); }
            self.side_player(ctx, ui, width, labels);
        });
    }

    fn side_item(&mut self, ui: &mut egui::Ui, id: &str, label: &str, size: Vec2, labels: bool, fade: f32) {
        let selected = match id { "audio" => self.audio_settings, "lyrics" => self.full_player, _ => !self.full_player && (self.nav.view.page == id || (id == "library" && self.nav.view.page == "files") || (id == "spotify" && self.beside_spotify() && self.nav.view.page != "search")) };
        let (r, response) = ui.allocate_exact_size(size, egui::Sense::click());
        // 16 = the pane's 28 px corner less its 12 px inset, so the rows nest in the pane.
        buttons::glass_surface(ui, r, &response, selected, 16.);
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label));
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let icon = match id { "home" => Icon::Home, "search" => Icon::Search, "library" => Icon::Library, "spotify" => Icon::Music, "downloads" => Icon::Download, "audio" => Icon::Audio, "settings" => Icon::Appearance, _ => Icon::Lyrics };
        let hover = ui.ctx().animate_bool_with_time(response.id.with("side-hover"), response.hovered(), ui.style().animation_time);
        let fg = if selected { color::TEXT } else { icons::lerp(color::TEXT_2, color::TEXT, hover) };
        // The icon sits at the centre of the folded strip in both states.
        let icon_at = Pos2::new(r.left() + 24., r.center().y);
        icons::paint(ui.painter(), Rect::from_center_size(icon_at, Vec2::splat(size::ICON)), icon, if selected { theme::accent(ui.ctx()) } else { fg });
        if labels {
            theme::paint_line(ui.painter(), Pos2::new(r.left() + 48., r.center().y), egui::Align2::LEFT_CENTER, label, font(if selected { Type::BodyStrong } else { Type::Body }), fg.gamma_multiply(fade), r.right() - r.left() - 48. - 44.);
        }
        if id == "downloads" {
            let active = self.snapshot.jobs.iter().filter(|j| ["queued", "downloading", "converting"].contains(&j.status.as_str())).count();
            if active > 0 {
                let badge = if labels { Rect::from_center_size(Pos2::new(r.right() - 22., r.center().y), Vec2::new(24., 18.)) } else { Rect::from_center_size(Pos2::new(icon_at.x + 12., icon_at.y - 9.), Vec2::new(18., 15.)) };
                ui.painter().rect_filled(badge, badge.height() * 0.5, theme::accent(ui.ctx()));
                ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, active.to_string(), font(Type::Overline), color::ON_PRIMARY);
            }
        }
        let response = if labels { response } else { response.on_hover_text(label) };
        if response.clicked() { self.go_to(ui.ctx(), id); }
    }

    /// The song above the sidebar's player: its cover and title, which open Now Playing. Folded,
    /// only the cover.
    fn side_song(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, width: f32, labels: bool) {
        let track = self.snapshot.current.clone().or_else(|| self.snapshot.pending.clone());
        let has_track = self.snapshot.current.is_some();
        let (expand_icon, expand_label) = (Icon::Expand, "Open Now Playing (Ctrl+L)");
        let cover_side = 48.;
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, if labels { 52. } else { cover_side }), egui::Sense::hover());
        let cols = side_columns(row);
        let cover = Rect::from_center_size(if labels { cols[0].center() } else { row.center() }, Vec2::splat(cover_side));
        if let Some(track) = &track {
            ui.painter().rect_filled(cover, radius::M, color::SKELETON);
            Self::cover(track, cover.size()).corner_radius(radius::M).paint_at(ui, cover);
            ui.painter().rect_stroke(cover, radius::M, egui::Stroke::new(1_f32, color::STROKE), egui::StrokeKind::Inside);
            let response = ui.interact(cover, egui::Id::new("side-cover"), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, expand_label));
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(expand_label);
            let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
            if hover > 0.01 {
                ui.painter().rect_filled(cover, radius::M, Color32::from_black_alpha((120. * hover) as u8));
                icons::paint(ui.painter(), Rect::from_center_size(cover.center(), Vec2::splat(18.)), expand_icon, Color32::WHITE.gamma_multiply(hover));
            }
            buttons::focus_ring(ui, &response, cover, radius::M);
            if response.clicked() { self.open_full_player(ctx); }
        } else {
            ui.painter().rect_filled(cover, radius::M, color::SURFACE_STRONG);
            icons::paint(ui.painter(), Rect::from_center_size(cover.center(), Vec2::splat(20.)), Icon::Music, color::TEXT_3);
        }
        if !labels {
            ui.add_space(space::S);
            return;
        }
        // Song: the cover in the first column, the expand (or back) button in the last, and the
        // title between them. With nothing to play, that row is the whole player.
        let text_x = cover.right() + space::M;
        let max_w = cols[4].center().x - size::HIT * 0.5 - space::XS - text_x;
        let (title, sub) = match &track {
            Some(t) => (lyrics::clean(t).0, if self.snapshot.preparing { if has_track { "Preparing next song…".to_string() } else { "Preparing audio…".to_string() } } else { presentation::artist(t) }),
            None => ("Nothing playing".to_string(), "Pick a song to start".to_string()),
        };
        theme::paint_line(ui.painter(), Pos2::new(text_x, row.center().y - 1.), egui::Align2::LEFT_BOTTOM, &title, font(Type::BodyStrong), color::TEXT, max_w);
        theme::paint_line(ui.painter(), Pos2::new(text_x, row.center().y + 3.), egui::Align2::LEFT_TOP, &sub, font(Type::Label), color::TEXT_2, max_w);
        if track.is_some() {
            let mut end = centred(ui, "side-expand", cols[4].center(), size::HIT);
            if icons::button(&mut end, expand_icon, expand_label).clicked() { self.open_full_player(ctx); }
        }
        ui.add_space(space::XS);
    }

    /// The player at the sidebar's foot, in full screen as well as in the library. Open: seek
    /// bar, transport, then more, volume and queue, all on a grid of five equal columns (see
    /// `side_columns`) so each row is centred and mirrors itself. Folded: play / pause.
    fn side_player(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, width: f32, labels: bool) {
        if !labels {
            let (p_row, _) = ui.allocate_exact_size(Vec2::new(width, size::PLAY + 4.), egui::Sense::hover());
            let mut centre = centred(ui, "side-play", p_row.center(), size::PLAY + 4.);
            if transport(&mut centre, 0, self.featured().is_some(), self.snapshot.playing).clicked() { self.play_pause(); }
            if self.loading() { loading_ring(ui, p_row.center()); }
            return;
        }
        if self.player_idle() { return; }
        let has_track = self.snapshot.current.is_some();
        let has_queue = has_track || !self.queue.tracks.is_empty();
        // Seek bar between the outer columns, with the times centred under shuffle and repeat.
        let (seek_row, _) = ui.allocate_exact_size(Vec2::new(width, size::HIT), egui::Sense::hover());
        let seek_cols = side_columns(seek_row);
        let time_c = if has_track { color::TEXT_3 } else { color::TEXT_DISABLED };
        ui.painter().text(seek_cols[0].center(), egui::Align2::CENTER_CENTER, if has_track { crate::fmt(self.seeking.unwrap_or(self.position())) } else { "–:––".into() }, font(Type::Caption), time_c);
        ui.painter().text(seek_cols[4].center(), egui::Align2::CENTER_CENTER, if self.snapshot.duration > 0. && has_track { crate::fmt(self.snapshot.duration) } else { "–:––".into() }, font(Type::Caption), time_c);
        let speed = self.snapshot.speed();
        if speed != 1. && has_track {
            ui.painter().text(seek_cols[4].center() + Vec2::new(0., 13.), egui::Align2::CENTER_CENTER, crate::audio::Shape::speed_label(speed), font(Type::Caption), theme::accent(ui.ctx()));
        }
        let seek = Rect::from_min_max(Pos2::new(seek_cols[0].right() - space::XS, seek_row.top()), Pos2::new(seek_cols[4].left() + space::XS, seek_row.bottom()));
        let mut seek_ui = ui.new_child(egui::UiBuilder::new().id_salt("side-seek").max_rect(seek).layout(Layout::left_to_right(Align::Center)));
        self.seek_bar(&mut seek_ui, seek.width());
        // Transport: one control centred in each column.
        let (t_row, _) = ui.allocate_exact_size(Vec2::new(width, size::PLAY + 4.), egui::Sense::hover());
        self.transport_controls(ui, side_columns(t_row), has_queue);
        // More and queue under shuffle and repeat, with the volume centred between them.
        ui.add_space(space::XS);
        let (v_row, _) = ui.allocate_exact_size(Vec2::new(width, size::HIT), egui::Sense::hover());
        let cols = side_columns(v_row);
        let mut more_ui = centred(ui, "side-more", cols[0].center(), size::HIT);
        self.player_menu(ctx, &mut more_ui);
        let mut queue_ui = centred(ui, "side-queue", cols[4].center(), size::HIT);
        if queue_ui.add_enabled_ui(has_queue || self.queue_open, |ui| icons::toggle(ui, Icon::Queue, "Queue", self.queue_open)).inner.clicked() { self.queue_open = !self.queue_open; }
        let middle = Rect::from_min_max(cols[1].left_top(), cols[3].right_bottom());
        let mut volume_ui = ui.new_child(egui::UiBuilder::new().id_salt("side-volume").max_rect(middle).layout(Layout::left_to_right(Align::Center)));
        volume_ui.spacing_mut().item_spacing.x = space::XS;
        let mut percent = crate::audio::volume_percent(self.snapshot.volume);
        let vol_icon = if percent < 0.5 { Icon::Muted } else if percent < 50. { Icon::VolumeLow } else { Icon::Volume };
        let (vr, mute) = volume_ui.allocate_exact_size(Vec2::new(20., size::HIT), egui::Sense::click());
        icons::paint(volume_ui.painter(), Rect::from_center_size(vr.center(), Vec2::splat(size::ICON)), vol_icon, if mute.hovered() { color::TEXT } else { color::TEXT_2 });
        buttons::focus_ring(&volume_ui, &mute, vr, radius::S);
        let mute_label = if percent < 0.5 { "Unmute (Ctrl+0)" } else { "Mute (Ctrl+0)" };
        mute.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, mute_label));
        if mute.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(mute_label).clicked() { self.toggle_mute(); }
        let number_w = 34.;
        let slider_w = (middle.width() - 20. - number_w - 2. * space::XS).max(40.);
        let mut volume = percent as f32;
        let slider_changed = buttons::bar_slider(&mut volume_ui, egui::Id::new("side-volume-bar"), &mut volume, 0.0..=100.0, slider_w, "Volume").on_hover_text(format!("Player volume: {:.0}%", volume)).changed();
        if slider_changed { percent = volume.round() as _; }
        // The number gets its own box on the row's centre line, so it sits level with the slider.
        let number_box = Rect::from_center_size(Pos2::new(middle.right() - number_w * 0.5, middle.center().y), Vec2::new(number_w, size::HIT));
        let mut number_ui = ui.new_child(egui::UiBuilder::new().id_salt("side-volume-number").max_rect(number_box).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
        let number = number_ui.scope(|ui| {
            ui.visuals_mut().override_text_color = Some(color::TEXT_2);
            let v = ui.visuals_mut();
            // No egui boxes: the number reads as text, with a light wash on hover.
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                w.weak_bg_fill = Color32::TRANSPARENT;
                w.bg_fill = Color32::TRANSPARENT;
                w.bg_stroke = egui::Stroke::NONE;
            }
            v.widgets.hovered.weak_bg_fill = Color32::from_white_alpha(10);
            v.widgets.inactive.fg_stroke.color = color::TEXT_2;
            ui.style_mut().override_font_id = Some(font(Type::Caption));
            ui.add(egui::DragValue::new(&mut percent).range(0.0..=100.0).speed(1.).fixed_decimals(0).suffix("%"))
        }).inner;
        let number_changed = number.on_hover_text("Player volume · drag or click to enter 0–100%").changed();
        if number_changed || slider_changed {
            self.set_volume_percent(percent as f32);
        }
    }

    /// What can be done with the song that is playing, the sleep timer and the mini player.
    /// While the timer runs, the button is a moon.
    fn player_menu(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let track = self.snapshot.current.clone();
        let left = self.sleep.map(|s| match s {
            Sleep::At(at) => { let m = at.saturating_duration_since(std::time::Instant::now()).as_secs().div_ceil(60).max(1); format!("Pausing in {m} min") }
            Sleep::EndOfSong => "Pausing after this song".into(),
        });
        let button = if let Some(left) = &left { icons::toggle(ui, Icon::Timer, &format!("{left} · more actions"), true) } else { icons::button(ui, Icon::More, "More actions") };
        egui::Popup::menu(&button).align(egui::RectAlign::TOP_START).show(|ui| {
            let mut chosen = None;
            if let Some(track) = &track {
                let menu = self.menu_for(track);
                super::lists::row_menu(ui, &mut chosen, super::lists::Menu { playing: true, ..menu });
                buttons::menu_separator(ui);
            }
            if buttons::menu_item(ui, Some(Icon::Mini), "Mini player (Ctrl+M)").clicked() { ui.close(); self.toggle_mini(ctx); }
            buttons::menu_separator(ui);
            // Spotify's player has one speed.
            if !self.snapshot.spotify {
                buttons::menu_heading(ui, "Speed");
                let now = self.snapshot.audio.shape.speed;
                ui.horizontal(|ui| {
                    ui.add_space(space::S);
                    ui.spacing_mut().item_spacing.x = space::XS;
                    for speed in [0.75, 1., 1.25, 1.5] {
                        if buttons::chip(ui, &crate::audio::Shape::speed_label(speed), now == speed).clicked() { self.reshape(|s| s.speed = speed); }
                    }
                    ui.add_space(space::S);
                });
                ui.add_space(space::XS);
                buttons::menu_separator(ui);
            }
            buttons::menu_heading(ui, left.as_deref().unwrap_or("Sleep timer"));
            ui.horizontal(|ui| {
                ui.add_space(space::S);
                ui.spacing_mut().item_spacing.x = space::XS;
                for minutes in [15, 30, 60] {
                    if buttons::chip(ui, &format!("{minutes} min"), false).clicked() { self.sleep = Some(Sleep::At(std::time::Instant::now() + std::time::Duration::from_secs(minutes * 60))); ui.close(); }
                }
            });
            ui.add_space(space::XS);
            if buttons::menu_row(ui, Some(Icon::Timer), "After this song", if self.sleep == Some(Sleep::EndOfSong) { buttons::Accessory::Selected } else { buttons::Accessory::None }, false).clicked() { self.sleep = Some(Sleep::EndOfSong); ui.close(); }
            if self.sleep.is_some() && buttons::menu_item(ui, Some(Icon::Close), "Turn timer off").clicked() { self.sleep = None; ui.close(); }
            if let (Some(action), Some(track)) = (chosen, track) { self.row_action(action, track); }
        });
    }

    /// Nothing playing, nothing queued and nothing featured to start: the player shows just
    /// its "Nothing playing" row instead of a row of disabled controls.
    fn player_idle(&self) -> bool {
        self.snapshot.current.is_none() && self.snapshot.pending.is_none() && self.queue.tracks.is_empty() && self.featured().is_none() && !self.full_player
    }

    /// Play / pause: toggles the current song, or starts the featured one when nothing plays.
    pub(crate) fn play_pause(&mut self) {
        let refused = self.snapshot.current.clone().filter(|t| !self.snapshot.playing && !self.allowed(t));
        if let Some(track) = refused { return self.refuse(&track); }
        if self.snapshot.current.is_some() {
            #[cfg(feature = "desktop")] native::toggle();
        } else if let Some(t) = self.featured() { self.play_selection(t); }
    }

    /// Shuffle, previous, play / pause, next and repeat, each centred in its own column, so the
    /// gaps between their centres are equal and the row mirrors around play.
    fn transport_controls(&mut self, ui: &mut egui::Ui, cols: [Rect; SIDE_COLUMNS], has_queue: bool) {
        let mut shuffle = centred(ui, "side-shuffle", cols[0].center(), size::HIT);
        if shuffle.add_enabled_ui(has_queue, |ui| icons::toggle(ui, Icon::Shuffle, if self.queue.shuffle { "Shuffle on" } else { "Shuffle off" }, self.queue.shuffle)).inner.clicked() {
            self.toggle_shuffle();
        }
        let mut previous = centred(ui, "side-previous", cols[1].center(), size::HIT_L);
        if transport(&mut previous, -1, self.snapshot.current.is_some(), self.snapshot.playing).clicked() { self.skip(-1); }
        let mut play = centred(ui, "side-play-pause", cols[2].center(), size::PLAY);
        if transport(&mut play, 0, self.featured().is_some(), self.snapshot.playing).clicked() { self.play_pause(); }
        if self.loading() { loading_ring(ui, cols[2].center()); }
        let mut next = centred(ui, "side-next", cols[3].center(), size::HIT_L);
        if transport(&mut next, 1, self.snapshot.current.is_some(), self.snapshot.playing).clicked() { self.skip(1); }
        let mut repeat = centred(ui, "side-repeat", cols[4].center(), size::HIT);
        if repeat.add_enabled_ui(has_queue, |ui| icons::toggle(ui, if self.queue.repeat == queue::Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, self.queue.repeat.label(), self.queue.repeat != queue::Repeat::Off)).inner.clicked() {
            self.next_repeat();
        }
    }

    /// The bar that shows the place in the song, and moves it. While its handle is dragged only
    /// that and the time follow; the song goes there when it is let go.
    pub(crate) fn seek_bar(&mut self, ui: &mut egui::Ui, width: f32) {
        let duration = if self.snapshot.current.is_some() { self.snapshot.duration } else { 0. };
        let mut place = if duration > 0. { self.seeking.unwrap_or(self.position()) as f32 } else { 0. };
        let bar = ui.add_enabled_ui(duration > 0., |ui| buttons::bar_slider(ui, egui::Id::new("seek-bar"), &mut place, 0.0..=duration.max(1.) as f32, width, "Seek")).inner;
        if bar.changed() { self.seeking = Some(place as f64); }
        if !bar.dragged() { if let Some(to) = self.seeking.take() { self.seek(to); } }
    }

    /// Account avatar at the end of the toolbar; opens the account menu.
    fn account_button(&mut self, ui: &mut egui::Ui) {
        let (r, response) = ui.allocate_exact_size(Vec2::splat(size::HIT), egui::Sense::click());
        let connected = self.snapshot.connected;
        let name = if connected && !self.home_profile.is_empty() { self.home_profile.clone() } else if connected { "Your account".into() } else { "Sign in".into() };
        buttons::glass_surface(ui, r, &response, false, size::HIT * 0.5);
        if connected {
            buttons::avatar(ui.painter(), r.center(), 28., &name, theme::accent(ui.ctx()));
        } else {
            ui.painter().circle_filled(r.center(), 14., color::SURFACE_STRONG);
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(size::ICON_S)), Icon::Music, color::TEXT_2);
        }
        if connected && !self.home_error.is_empty() {
            ui.painter().circle_filled(r.right_top() + Vec2::new(-6., 6.), 4., color::DANGER);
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

    /// Opens a destination from the sidebar.
    pub(crate) fn go_to(&mut self, ctx: &egui::Context, id: &str) {
        if id == "audio" { self.open_audio(); return; }
        if id == "lyrics" { self.open_lyrics(ctx); return; }
        if self.full_player { self.close_full_player(ctx); }
        if id == "library" { self.open_library(crate::model::Kind::Playlists); return; }
        #[cfg(feature = "desktop")]
        if id == "spotify" { self.open_spotify("home"); return; }
        self.show_page(id);
        if id == "home" && self.home.is_empty() && !self.home_loading { self.refresh_home(); }
        if id == "search" { self.search_focus = true; }
        #[cfg(feature = "desktop")]
        if id == "downloads" && self.preview_path.is_none() { std::thread::spawn(native::check_files); }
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
            ui.painter().text(head.left_center(), egui::Align2::LEFT_CENTER, if current.is_some() || self.featured().is_none() { "Now playing" } else { "Ready to play" }, font(Type::Subhead), color::TEXT);
            let mut head_ui = ui.new_child(egui::UiBuilder::new().max_rect(head).layout(Layout::right_to_left(Align::Center)));
            let shown = current.clone().or_else(|| self.snapshot.pending.clone()).or_else(|| self.featured());
            if let Some(track) = shown.clone() {
                if icons::button(&mut head_ui, Icon::Expand, "Open Now Playing (Ctrl+L)").clicked() { self.open_full_player(ctx); }
                self.song_buttons(&mut head_ui, &track);
            }
            ui.add_space(space::XS);
            let Some(track) = shown else {
                ui.add_space(space::XXL);
                empty_note(ui, Icon::Music, "Nothing playing", "Pick a song from Home or search to start listening.");
                return;
            };
            let side = width.min((rect.height() * 0.4).max(160.));
            let art_pos = ui.cursor().min;
            let art_rect = Rect::from_min_size(art_pos, Vec2::splat(side));
            theme::art_shadow(ui.painter(), art_rect, radius::L, 16.);
            ui.painter().rect_filled(art_rect, radius::L, color::SKELETON);
            if self.featured_art(ui, &track, side, radius::L).on_hover_text("Open Now Playing").clicked() { self.open_full_player(ctx); }
            ui.add_space(space::L);
            let (title, _) = lyrics::clean(&track);
            let mut job = egui::text::LayoutJob::simple(title, font(Type::Title), color::TEXT, width);
            job.wrap.max_rows = 2;
            ui.add(egui::Label::new(job).selectable(false));
            ui.add_space(space::XXS);
            ui.add(egui::Label::new(text(presentation::artist(&track), Type::Body)).truncate().selectable(false));
            self.spotify_line(ui, &track);
            if self.snapshot.preparing {
                ui.add_space(space::XS);
                ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(12.).color(color::TEXT_3)); ui.label(text("Preparing audio…", Type::Caption)); });
            }
            if current.is_none() && !self.snapshot.preparing {
                ui.add_space(space::M);
                if buttons::pill(ui, Some(Icon::Play), "Play", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { self.play_selection(track.clone()); }
            }
            // Up next from the session queue, read in place: only the rows that fit are visited.
            let start = match self.queue.cursor { Some(c) if current.is_some() => c + 1, _ => self.queue.tracks.len() };
            let upcoming = self.queue.tracks.len().saturating_sub(start);
            let current_id = current.as_ref().map(|c| c.id.clone());
            let has_recent = self.recent.iter().any(|r| Some(&r.track.id) != current_id.as_ref());
            let row = size::ROW;
            let mut room = ((ui.available_height() - 60.) / row).floor().max(0.) as usize;
            // Leave space for a few recently played songs when there is history and a tall rail.
            let next_rows = if has_recent && room >= 7 { 3 } else { 5 };
            if upcoming > 0 && room > 0 {
                ui.add_space(space::XL);
                let mut open_queue = false;
                rail_heading(ui, "Up next", if self.queue.shuffle { Some("Shuffle on") } else { None }, Some(("See all", &mut open_queue)));
                if open_queue { self.queue_open = true; }
                ui.add_space(space::XS);
                let mut play = None;
                for (index, track) in self.queue.tracks.iter().enumerate().skip(start).take(room.min(next_rows)) {
                    if compact_row(ui, track, row, false, ("rail-next", index)).clicked() { play = Some(index); }
                }
                room = room.saturating_sub(upcoming.min(next_rows) + 1);
                if let Some(i) = play { self.play_queued(i); }
            }
            let recent = || self.recent.iter().map(|r| &r.track).filter(|t| Some(&t.id) != current_id.as_ref());
            if room > 1 && has_recent {
                ui.add_space(space::XL);
                let mut all = false;
                rail_heading(ui, "Recently played", None, Some(("See all", &mut all)));
                ui.add_space(space::XS);
                let mut pick = None;
                for (i, track) in recent().take((room - 1).min(4)).enumerate() {
                    if compact_row(ui, track, row, false, ("rail-recent", i)).clicked() { pick = Some(track.clone()); }
                }
                if let Some(track) = pick { self.play_selection(track); }
                if all { self.open_history(); }
            }
        });
    }

    /// Where a Spotify song comes from, and how good it sounds.
    pub(crate) fn spotify_line(&self, ui: &mut egui::Ui, track: &Track) {
        if !track.is_spotify() { return; }
        ui.add_space(space::XXS);
        #[cfg(feature = "desktop")] let quality = crate::spotify::quality().filter(|_| self.snapshot.spotify);
        #[cfg(not(feature = "desktop"))] let quality: Option<String> = None;
        ui.add(egui::Label::new(text(quality.map_or("Spotify".into(), |q| format!("Spotify · {q}")), Type::Caption)).truncate().selectable(false));
    }

    /// Download (or saved) and, with an account, like: for the song that is playing.
    pub(crate) fn song_buttons(&mut self, ui: &mut egui::Ui, track: &Track) {
        let menu = self.menu_for(track);
        if !menu.online && !menu.spotify { return; }
        if menu.spotify {} else if menu.saved {
            let (at, tip) = ui.allocate_exact_size(Vec2::splat(size::HIT), egui::Sense::hover());
            icons::paint(ui.painter(), Rect::from_center_size(at.center(), Vec2::splat(size::ICON_S)), Icon::Check, color::SUCCESS);
            tip.on_hover_text("Saved on this computer");
        } else if icons::button(ui, Icon::Download, "Download").clicked() { self.download(track.clone()); }
        if let Some(liked) = menu.liked {
            if icons::toggle(ui, if liked { Icon::HeartFilled } else { Icon::Heart }, if liked { "Remove like" } else { "Like" }, liked).clicked() { self.toggle_like(track.clone()); }
        }
    }

    pub(crate) fn featured_art(&mut self, ui: &mut egui::Ui, track: &Track, side: f32, rounding: f32) -> egui::Response {
        #[cfg(all(windows, feature = "desktop"))]
        let online = embedded::active();
        #[cfg(not(all(windows, feature = "desktop")))]
        let online = false;
        let size = if online { side.max(200.) } else { side };
        let response = ui.add(Self::cover(track, Vec2::splat(size)).corner_radius(rounding).sense(egui::Sense::click()));
        ui.painter().rect_stroke(response.rect, rounding, egui::Stroke::new(1_f32, color::STROKE), egui::StrokeKind::Inside);
        if online && ui.clip_rect().contains_rect(response.rect) { self.online_bounds = Some(response.rect); }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}


fn rail_heading(ui: &mut egui::Ui, title: &str, note: Option<&str>, action: Option<(&str, &mut bool)>) {
    ui.horizontal(|ui| {
        ui.set_height(size::HIT);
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
    ui.painter().rect_filled(c, radius::S, color::SKELETON);
    SkewPlay::cover(track, c.size()).corner_radius(radius::S).paint_at(ui, c);
    let x = c.right() + space::M;
    let max_w = r.right() - x - space::S;
    let (title, _) = lyrics::clean(track);
    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y - 1.), egui::Align2::LEFT_BOTTOM, &title, font(Type::BodyStrong).clone(), if active { theme::accent(ui.ctx()) } else { color::TEXT }, max_w);
    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y + 2.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Label).clone(), color::TEXT_2, max_w);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &title));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Centered icon + title + description, for empty and error states.
pub(crate) fn empty_note(ui: &mut egui::Ui, icon: Icon, title: &str, body: &str) {
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(56.), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 28., color::WELL);
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(22.)), icon, color::TEXT_2);
        ui.add_space(space::M);
        ui.label(text(title, Type::Headline));
        ui.add_space(space::XXS);
        ui.add(egui::Label::new(text(body, Type::Label)).wrap());
    });
}

/// Runs around the Play button while the song's sound is on its way.
pub(crate) fn loading_ring(ui: &egui::Ui, centre: Pos2) {
    let turn = ui.input(|i| i.time) * 1.1 % 1. * std::f64::consts::TAU;
    let radius = size::PLAY * 0.5 + 4.;
    let points = (0..=24).map(|i| centre + Vec2::angled((turn + i as f64 / 24. * 1.6) as f32) * radius).collect();
    ui.painter().add(egui::Shape::line(points, egui::Stroke::new(2_f32, theme::accent(ui.ctx()))));
    ui.ctx().request_repaint();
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
        // Play is a milky glass bead: dense enough for the dark glyph, lit at the rim.
        let pointer = if response.hovered() { ui.ctx().pointer_hover_pos() } else { None };
        let tint = if enabled { color::PRIMARY } else { crate::theme::state::DISABLED };
        buttons::liquid(ui.painter(), r, hit * 0.5, &buttons::Liquid { tint, body: if enabled { 0.92 } else { 1. }, hover, down, pointer });
        let change = icons::Change::of(ui.ctx(), response.id, playing);
        if enabled { change.ring(ui.painter(), c, hit * 0.5, theme::accent(ui.ctx())); }
        change.paint(ui.painter(), c, (hit * 0.42).round(), if enabled { color::ON_PRIMARY } else { color::TEXT_DISABLED });
        if enabled && response.has_focus() {
            ui.painter().circle_stroke(c, hit * 0.5 + theme::FOCUS_GAP + 1., egui::Stroke::new(theme::FOCUS_WIDTH, color::FOCUS));
        }
    } else {
        buttons::glass_surface(ui, r, &response, false, hit * 0.5);
        let _ = down;
        let tint = if enabled { icons::lerp(color::TEXT_2, color::TEXT, hover) } else { color::TEXT_DISABLED };
        icons::paint(ui.painter(), Rect::from_center_size(c, Vec2::splat(16.)), if kind < 0 { Icon::Previous } else { Icon::Next }, tint);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    response.on_hover_text(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_regions_do_not_overlap_with_the_sidebar_open_or_folded() {
        for (w, h, rail) in [(900., 520., false), (1040., 700., false), (1160., 760., true), (1460., 960., true), (1920., 1080., true), (1280., 800., true)] {
            for open in [0., 0.5, 1.] {
                let s = shell_layout(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h)), rail, open);
                assert!(s.sidebar.left() >= FLOAT_GAP && s.sidebar.bottom() <= h - FLOAT_GAP + 0.1, "sidebar floats inside the window");
                assert!(s.main.left() >= s.sidebar.right(), "content starts after the sidebar");
                assert!(!rail || s.main.right() + 8. <= s.rail.left(), "content keeps a gap before the floating rail");
                assert!(s.main.right() <= s.rail.left() + 0.1);
                assert!(s.toolbar.left() > s.main.left() && s.toolbar.right() < s.main.right());
                assert!(s.top.bottom() + FLOAT_GAP <= s.main.top() + 0.1, "toolbar and content panes keep a gap");
                assert!((s.top.left() - s.sidebar.right() - FLOAT_GAP).abs() < 0.01, "the gap after the sidebar matches the other gaps");
                assert!(s.main.bottom() <= h - FLOAT_GAP + 0.1, "content pane floats inside the window");
                assert!(s.main.width() >= 560., "main column too narrow at {w} (open {open})");
            }
        }
    }
    #[test]
    fn sidebar_content_fits_the_smallest_window() {
        // Brand row, the destinations (2 pt apart) and the open player,
        // inside the sidebar's 12 pt padding, in the shortest window (700 pt).
        let s = shell_layout(Rect::from_min_size(Pos2::ZERO, Vec2::new(1040., 700.)), false, 1.);
        let room = s.sidebar.height() - 24. - size::HIT;
        let (gap, row) = side_rows(room, SIDE_PLAYER_OPEN);
        let needed = gap + SIDEBAR_ITEMS.len() as f32 * (row + 2.) + SIDE_PLAYER_OPEN;
        assert!(row >= 34. && needed <= room + 0.1, "{row} pt rows need {needed}, have {room}");
        // The open player's rows: song, seek, transport and volume, with their gaps.
        assert!(52. + space::XS + size::HIT + size::PLAY + 4. + space::XS + size::HIT + 4. * 2. <= SIDE_PLAYER_OPEN);
        assert!(48. + space::S + size::PLAY + 4. + 2. <= SIDE_PLAYER_FOLDED);
        assert!(SONG_OPEN < SIDE_PLAYER_OPEN && SONG_FOLDED + size::PLAY + 4. <= SIDE_PLAYER_FOLDED);
        // Each of the open player's five columns holds its largest control (play) with room to spare.
        assert!((SIDEBAR_OPEN - 24.) / SIDE_COLUMNS as f32 >= size::PLAY + space::XS);
        // The shortest window allowed (520 pt) closes the rows up instead of overflowing.
        let room = 520. - 2. * FLOAT_GAP - 24. - size::HIT;
        let (gap, row) = side_rows(room, SIDE_PLAYER_OPEN);
        assert!(row >= 24.1 && gap + SIDEBAR_ITEMS.len() as f32 * (row + 2.) + SIDE_PLAYER_OPEN <= room + 0.1, "{row} pt rows overflow the shortest window");
        assert_eq!(side_rows(660., SIDE_PLAYER_OPEN), (space::XL, SIDE_ROW));
        // Folded, each destination is still a comfortable target.
        assert!(SIDEBAR_FOLDED - 24. >= size::HIT_L);
    }
    #[test]
    fn player_columns_are_equal_and_mirror_around_the_centre() {
        let row = Rect::from_min_size(Pos2::new(24., 600.), Vec2::new(SIDEBAR_OPEN - 24., 48.));
        let cols = side_columns(row);
        assert!((cols[0].left() - row.left()).abs() < 0.01 && (cols[4].right() - row.right()).abs() < 0.01, "the columns span the row");
        for pair in cols.windows(2) {
            assert!((pair[0].right() - pair[1].left()).abs() < 0.01, "columns touch");
            assert!((pair[0].width() - pair[1].width()).abs() < 0.01, "columns are equal");
        }
        for i in 0..SIDE_COLUMNS {
            let mirrored = cols[SIDE_COLUMNS - 1 - i].center().x;
            assert!((cols[i].center().x - row.center().x + mirrored - row.center().x).abs() < 0.01, "column {i} mirrors its partner");
        }
        assert!((cols[2].center().x - row.center().x).abs() < 0.01, "play sits on the centre line");
    }
}
