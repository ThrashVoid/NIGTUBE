//! Home: account shelves as responsive card rows, with loading skeletons and empty states.
use super::{badge_icon, grid, page_header};
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{lyrics, presentation, Nigtube};
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};

/// What happened in a Home shelf this frame (applied after all shelves are drawn).
enum ShelfEvent {
    Page(usize),
    ShowAll,
    Card(CardAction, usize),
}

/// What the user asked a card to do.
pub(crate) enum CardAction {
    Open,
    PlayNext,
    AddToQueue,
    Download,
    Like,
    AddToPlaylist,
    RemoveFromPlaylist,
}

impl Nigtube {
    pub(crate) fn home_page(&mut self, ui: &mut egui::Ui) {
        let caption = if self.snapshot.connected && !self.home_profile.is_empty() { Some(format!("Made for {}", self.home_profile)) } else { None };
        page_header(ui, "Home", caption.as_deref(), self.home_refreshing());
        if !self.home_notice.is_empty() && !self.home_loading {
            let lead = if self.home.is_empty() { "Home could not be loaded." } else { "Couldn't refresh Home; showing the last loaded version." };
            if super::banner(ui, &format!("{lead} {}", self.home_notice), true) { self.home_notice.clear(); }
        }
        if !self.snapshot.connected {
            self.connect_prompt(ui, false);
            return;
        }
        if !self.home_error.is_empty() {
            self.connect_prompt(ui, true);
            return;
        }
        if self.home.is_empty() && self.home_loading {
            skeleton_shelves(ui, self.live, 3, self.layout.cards.scale());
            return;
        }
        if self.home.is_empty() {
            if !self.snapshot.jobs.iter().any(|j| j.status == "completed") {
                ui.add_space(space::XXXL);
                super::shell::empty_note(ui, Icon::Music, "Your Home is empty for now", "Play a few songs on YouTube Music and refresh to get recommendations here.");
            } else {
                let tracks: Vec<_> = self.snapshot.jobs.iter().filter(|j| j.status == "completed").map(|j| j.track.clone()).collect();
                shelf_title(ui, "On this device");
                ui.add_space(space::M);
                if let Some((action, index)) = self.song_table(ui, &tracks) { self.row_action(action, tracks[index].clone()); }
            }
            return;
        }
        // Shelves are drawn from a borrow of `self.home`; whatever the user did is applied afterwards.
        let mut event = None;
        for (index, shelf) in self.home.iter().enumerate() {
            if index > 0 { ui.add_space(space::SECTION); }
            if let Some(e) = self.shelf(ui, index, shelf) { event = Some((index, e)); }
        }
        let Some((index, event)) = event else { return };
        match event {
            ShelfEvent::Page(page) => { self.shelf_offsets.insert(index, page); }
            ShelfEvent::ShowAll => {
                let shelf = &self.home[index];
                self.tracks = shelf.tracks.clone();
                self.collection_title = shelf.title.clone();
                self.page = "collection".into();
                self.focus = None;
                self.playlists = false;
            }
            ShelfEvent::Card(action, i) => {
                let track = self.home[index].tracks[i].clone();
                self.row_action(action, track);
            }
        }
    }

    /// One Home shelf: heading, paging controls and a row of cards that exactly fills the width.
    fn shelf(&self, ui: &mut egui::Ui, index: usize, shelf: &crate::model::HomeShelf) -> Option<ShelfEvent> {
        let tracks = &shelf.tracks;
        let mut event = None;
        let (columns, card) = grid(ui.available_width(), self.layout.cards.scale());
        let pages = tracks.len().div_ceil(columns).max(1);
        let page = (*self.shelf_offsets.get(&index).unwrap_or(&0)).min(pages - 1);
        ui.horizontal(|ui| {
            ui.set_height(size::HIT);
            ui.label(text(&shelf.title, Type::Title));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                if pages > 1 {
                    if ui.add_enabled_ui(page + 1 < pages, |ui| icons::sized(ui, Icon::Forward, "Next", false, 28., 14.)).inner.clicked() { event = Some(ShelfEvent::Page(page + 1)); }
                    if ui.add_enabled_ui(page > 0, |ui| icons::sized(ui, Icon::Back, "Previous", false, 28., 14.)).inner.clicked() { event = Some(ShelfEvent::Page(page - 1)); }
                    ui.add_space(space::S);
                }
                if buttons::link(ui, "Show all").clicked() { event = Some(ShelfEvent::ShowAll); }
            });
        });
        ui.add_space(space::M);
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), card + CARD_TEXT), egui::Sense::hover());
        if !ui.is_rect_visible(row) { return event; }
        for (i, track) in tracks.iter().enumerate().skip(page * columns).take(columns) {
            let slot = i - page * columns;
            let r = Rect::from_min_size(Pos2::new(row.left() + slot as f32 * (card + space::GUTTER), row.top()), Vec2::new(card, card + CARD_TEXT));
            if let Some(action) = self.track_card(ui, r, track, true) { event = Some(ShelfEvent::Card(action, i)); }
        }
        event
    }

    /// A cover card: artwork, hover play affordance, overflow menu, title and artist.
    pub(crate) fn track_card(&self, ui: &mut egui::Ui, r: Rect, track: &Track, downloadable: bool) -> Option<CardAction> {
        let mut action = None;
        let cover = Rect::from_min_size(r.min, Vec2::splat(r.width()));
        let response = ui.interact(r, ui.id().with(("card", &track.id, r.min.x as i32)), egui::Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("lift"), response.hovered() || response.has_focus(), ui.style().animation_time);
        super::hover_hint(ui, response.hovered(), track);
        let current = self.snapshot.current.as_ref().is_some_and(|t| t.id == track.id);
        let collection = track.id.starts_with("browse:");
        let art = cover.translate(Vec2::new(0., -2. * hover));
        let p = ui.painter();
        p.rect_filled(art.translate(Vec2::new(0., 6.)).shrink(6.), radius::M, Color32::from_black_alpha((70. * hover) as u8));
        p.rect_filled(art, radius::M, color::SKELETON());
        Self::cover(track, art.size()).corner_radius(radius::M).paint_at(ui, art);
        let p = ui.painter();
        p.rect_stroke(art, radius::M, egui::Stroke::new(1_f32, color::STROKE()), egui::StrokeKind::Inside);
        if hover > 0.01 {
            p.rect_filled(art, radius::M, Color32::from_black_alpha((60. * hover) as u8));
        }
        if current {
            let label = if self.snapshot.playing { "Playing" } else { "Paused" };
            let galley = p.layout_no_wrap(label.into(), font(Type::Overline), Color32::WHITE);
            let badge = Rect::from_min_size(art.left_bottom() + Vec2::new(10., -34.), Vec2::new(galley.size().x + 36., 24.));
            p.rect_filled(badge, 12., Color32::from_black_alpha(175));
            buttons::equalizer(p, Rect::from_center_size(Pos2::new(badge.left() + 16., badge.center().y), Vec2::new(10., 10.)), theme::accent(ui.ctx()), ui.input(|i| i.time), self.snapshot.playing && self.live);
            p.galley(Pos2::new(badge.left() + 27., badge.center().y - galley.size().y * 0.5), galley, Color32::WHITE);
        }
        // Hover play button rises into place.
        if hover > 0.01 {
            let c = art.right_bottom() + Vec2::new(-28., -28. + 6. * (1. - hover));
            p.circle_filled(c + Vec2::new(0., 2.), 21., Color32::from_black_alpha((90. * hover) as u8));
            p.circle_filled(c, 20., color::PRIMARY().gamma_multiply(hover));
            let glyph = if current && self.snapshot.playing { Icon::Pause } else if collection { Icon::Forward } else { Icon::Play };
            icons::paint(p, Rect::from_center_size(c + Vec2::new(if glyph == Icon::Play { 1.5 } else { 0. }, 0.), Vec2::splat(15.)), glyph, color::ON_PRIMARY().gamma_multiply(hover));
        }
        // Overflow menu (also available on right-click).
        let more_rect = Rect::from_min_size(art.right_top() + Vec2::new(-36., 8.), Vec2::splat(28.));
        let more = ui.interact(more_rect, response.id.with("more"), egui::Sense::click());
        let more_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&more));
        if (hover > 0.01 || more_open) && !collection {
            let a = if more_open { 1. } else { hover };
            ui.painter().circle_filled(more_rect.center(), 14., Color32::from_black_alpha(((if more.hovered() { 200. } else { 150. }) * a) as u8));
            icons::paint(ui.painter(), Rect::from_center_size(more_rect.center(), Vec2::splat(14.)), Icon::More, Color32::WHITE.gamma_multiply(a));
        }
        let menu = |ui: &mut egui::Ui, action: &mut Option<CardAction>| super::lists::row_menu(ui, action, downloadable, &track.id);
        let mut more_clicked = false;
        if !collection {
            let more = more.on_hover_text("More actions").on_hover_cursor(egui::CursorIcon::PointingHand);
            more_clicked = more.clicked();
            egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| menu(ui, &mut action));
            egui::Popup::context_menu(&response).show(|ui| menu(ui, &mut action));
        }
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} — {}", track.title, track.artist)));
        if response.clicked() && !more_clicked { action = Some(CardAction::Open); }
        let (title, _) = lyrics::clean(track);
        let ty = art.bottom() + 2. * hover + space::M - 2.;
        theme::paint_line(ui.painter(), Pos2::new(r.left(), ty), egui::Align2::LEFT_TOP, &title, font(Type::BodyStrong), if current { theme::accent(ui.ctx()) } else { color::TEXT() }, r.width());
        theme::paint_line(ui.painter(), Pos2::new(r.left(), ty + 20.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Label), color::TEXT_2(), r.width());
        action
    }

    /// Shown when no account is connected, or the saved connection stopped working.
    pub(crate) fn connect_prompt(&mut self, ui: &mut egui::Ui, failed: bool) {
        let width = ui.available_width().min(560.);
        egui::Frame::NONE
            .fill(color::SURFACE())
            .stroke(egui::Stroke::new(1_f32, color::STROKE()))
            .corner_radius(radius::XL)
            .inner_margin(egui::Margin::same(28))
            .show(ui, |ui| {
                ui.set_width(width - 56.);
                badge_icon(ui, if failed { Icon::Refresh } else { Icon::Music }, 48.);
                ui.add_space(space::L);
                ui.label(text(if failed { "Reconnect your library" } else { "Bring your music to NIGTUBE" }, Type::Title));
                ui.add_space(space::XS);
                ui.add(egui::Label::new(text(if failed { "Your YouTube Music session needs to be refreshed before Home can show your personal shelves." } else { "Sign in with your Google account to bring in your YouTube Music shelves, mixes and playlists. It takes a few seconds." }, Type::Body)).wrap());
                ui.add_space(space::XL);
                ui.horizontal(|ui| {
                    if buttons::pill(ui, None, if failed { "Sign in again" } else { "Sign in with Google" }, Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() {
                        self.sign_in(false);
                    }
                    if buttons::pill(ui, None, "Other ways to connect", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() {
                        self.music_consent = true;
                        self.browser_focus = true;
                    }
                });
                if failed {
                    ui.add_space(space::M);
                    let error = self.home_error.clone();
                    buttons::disclosure(ui, egui::Id::new("home-error-details"), "Connection details", |ui| {
                        ui.add(egui::Label::new(text(error, Type::Caption)).wrap());
                    });
                }
            });
    }
}

/// Height of the text block under a card's artwork.
pub(crate) const CARD_TEXT: f32 = space::M + 18. + 22.;

pub(crate) fn shelf_title(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| {
        ui.set_height(size::HIT);
        ui.label(text(title, Type::Title));
    });
}

/// Placeholder shelves while Home loads, with a travelling shimmer.
pub(crate) fn skeleton_shelves(ui: &mut egui::Ui, live: bool, count: usize, scale: f32) {
    let time = ui.input(|i| i.time);
    if live { ui.ctx().request_repaint_after(std::time::Duration::from_millis(33)); }
    let (columns, card) = grid(ui.available_width(), scale);
    for s in 0..count {
        if s > 0 { ui.add_space(space::SECTION); }
        let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::HIT), egui::Sense::hover());
        let p = ui.painter();
        buttons::skeleton(p, Rect::from_min_size(head.left_center() - Vec2::new(0., 9.), Vec2::new(150. + 40. * (s % 2) as f32, 18.)), radius::S, time, live);
        buttons::skeleton(p, Rect::from_min_size(head.right_center() - Vec2::new(64., 7.), Vec2::new(64., 14.)), radius::S, time, live);
        ui.add_space(space::M);
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), card + CARD_TEXT), egui::Sense::hover());
        let p = ui.painter();
        for i in 0..columns {
            let x = row.left() + i as f32 * (card + space::GUTTER);
            buttons::skeleton(p, Rect::from_min_size(Pos2::new(x, row.top()), Vec2::splat(card)), radius::M, time, live);
            let widths = [0.72, 0.84, 0.6, 0.78, 0.66, 0.8, 0.7, 0.62];
            buttons::skeleton(p, Rect::from_min_size(Pos2::new(x, row.top() + card + space::M + 2.), Vec2::new(card * widths[(i + s) % 8], 12.)), radius::XS, time, live);
            buttons::skeleton(p, Rect::from_min_size(Pos2::new(x, row.top() + card + space::M + 24.), Vec2::new(card * widths[(i + s + 3) % 8] * 0.6, 10.)), radius::XS, time, live);
        }
    }
    ui.add_space(space::L);
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(12.).color(color::TEXT_3()));
        ui.label(text("Loading your Home from YouTube Music…", Type::Caption));
    });
}
