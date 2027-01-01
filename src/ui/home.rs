//! Home: account shelves as responsive card rows, with loading skeletons and empty states.
use crate::buttons::Tip;
use super::{badge_icon, grid, page_header};
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{lyrics, presentation, SkewPlay};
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
    GoToArtist,
    GoToAlbum,
    CopyLink,
    OpenLink,
    /// Takes it out of the playlist or history shown.
    Remove,
    /// Shows its file in the folder it is in.
    Reveal,
    /// Changes what its file says about it.
    EditInfo,
    Download,
    Radio,
    Like,
    AddToPlaylist,
    /// Never suggests it again.
    NotForMe,
}

impl SkewPlay {
    pub(crate) fn home_page(&mut self, ui: &mut egui::Ui) {
        let expired = self.snapshot.connected && !self.home_error.is_empty();
        let guest = !self.snapshot.connected || expired || self.home_guest;
        // In Afterglow the window's top row says hello instead.
        if self.look == super::look::Look::Mosaic && !self.welcomes() {
            let caption = if !guest && !self.home_profile.is_empty() { Some(format!("Made for {}", self.home_profile)) } else { None };
            page_header(ui, "Home", caption.as_deref(), self.home_refreshing());
        }
        if !self.home_notice.is_empty() && !self.home_loading {
            let lead = if self.home.is_empty() { "Home could not be loaded." } else { "Couldn't refresh Home; showing the last loaded version." };
            if super::banner(ui, &format!("{lead} {}", self.home_notice), true) { self.home_notice.clear(); }
        }
        let welcome = self.welcomes();
        if welcome {
            self.welcome(ui);
            if self.home.is_empty() { return; }
            ui.add_space(space::XXXL);
        } else if guest {
            self.connect_card(ui, expired);
            ui.add_space(space::XL);
        }
        // An account's own Home already starts with what was played lately.
        let mut event = None;
        let recent = crate::model::HomeShelf { title: "Recently played".into(), tracks: if guest { self.recent.iter().filter(|r| self.allowed(&r.track)).take(30).map(|r| r.track.clone()).collect() } else { Vec::new() } };
        if !recent.tracks.is_empty() {
            event = self.shelf(ui, (0, RECENT_ROW), &recent).map(|e| ((0, RECENT_ROW), e));
            ui.add_space(space::SECTION);
        }
        if self.home.is_empty() && self.home_loading {
            skeleton_shelves(ui, self.live, 3);
        } else if self.home.is_empty() {
            let tracks: Vec<_> = self.snapshot.jobs.iter().filter(|j| j.playable()).map(|j| j.track.clone()).collect();
            if !tracks.is_empty() {
                shelf_title(ui, "On this device");
                ui.add_space(space::M);
                if let Some((action, index)) = self.song_table(ui, &tracks) { self.row_action(action, tracks[index].clone()); }
            } else if recent.tracks.is_empty() {
                ui.add_space(space::XXXL);
                super::shell::empty_note(ui, Icon::Music, "Your Home is empty for now", if guest { "Search for a song to start listening, or refresh to try again." } else { "Play a few songs on YouTube Music and refresh to get recommendations here." });
            }
        } else {
            // The first songs stand beside the one that is playing.
            let beside = self.look == super::look::Look::Afterglow && ui.available_width() >= 820. && self.featured().is_some() && self.home[0].tracks.len() >= 4;
            if beside {
                if let Some(e) = self.front(ui) { event = Some(((0, 0), e)); }
                if self.home.len() > 1 { ui.add_space(space::SECTION); }
            }
            let skip = usize::from(beside);
            for (index, shelf) in self.home.iter().enumerate().skip(skip) {
                if index > skip { ui.add_space(space::SECTION); }
                if let Some(e) = self.shelf(ui, (0, index), shelf) { event = Some(((0, index), e)); }
            }
        }
        if let Some((key, event)) = event {
            let shelf = if key.1 == RECENT_ROW { recent } else { self.home[key.1].clone() };
            self.shelf_event(key, event, shelf);
        }
    }

    /// Whether nothing is here yet that is this person's own, neither an account nor songs.
    pub(crate) fn welcomes(&self) -> bool {
        self.nav.view.page == "home" && !self.home_loading && !self.snapshot.connected && self.home_error.is_empty() && self.recent.is_empty() && !self.snapshot.jobs.iter().any(|j| j.playable())
    }
    /// The first thing a new person sees: one field to play anything from, and two ways to bring
    /// their own music.
    fn welcome(&mut self, ui: &mut egui::Ui) {
        let wide = ui.available_width().min(720.);
        const TALL: f32 = 44. + 14. + 22. + 32. + 56. + 20. + 44.;
        // Alone on the page it stands a little over the middle of it.
        let room = ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::new("page-low"))).unwrap_or(700.) - ui.cursor().top();
        let over = if self.home.is_empty() { ((room - TALL) * 0.42).max(24.) } else { 40. };
        ui.add_space(over);
        let (whole, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), TALL), egui::Sense::hover());
        let c = whole.center().x;
        let p = ui.painter();
        p.text(Pos2::new(c, whole.top() + 22.), egui::Align2::CENTER_CENTER, "Play anything", font(theme::hero_for(whole.width(), 640.)), color::TEXT);
        p.text(Pos2::new(c, whole.top() + 69.), egui::Align2::CENTER_CENTER, "Every song on YouTube Music, with its lyrics. No account needed.", font(Type::Body), color::TEXT_2);
        let field = Rect::from_min_size(Pos2::new(c - wide * 0.5, whole.top() + 112.), Vec2::new(wide, 56.));
        if self.look == super::look::Look::Afterglow { self.search_field(ui, field); } else {
            // Mosaic's bar has the field already: this one leads there.
            let response = ui.interact(field, ui.id().with("welcome-field"), egui::Sense::click());
            let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
            ui.painter().rect_filled(field, 28., Color32::from_white_alpha((26. + 12. * hover) as u8));
            icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(field.left() + 28., field.center().y), Vec2::splat(18.)), Icon::Search, color::TEXT_2);
            ui.painter().text(Pos2::new(field.left() + 54., field.center().y), egui::Align2::LEFT_CENTER, "Songs, artists, albums", font(Type::Body), color::TEXT_2);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Search"));
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.search_focus = true; }
        }
        let names = [(None, "Sign in with Google"), (Some(Icon::Folder), "Use music on this PC"), (None, "Other ways")];
        let widths = names.map(|(i, n)| buttons::pill_width(ui, i.is_some(), n, 44.));
        let all = widths.iter().sum::<f32>() + 2. * space::S;
        let mut at = ui.new_child(egui::UiBuilder::new().id_salt("welcome-ways").max_rect(Rect::from_min_size(Pos2::new(c - all * 0.5, field.bottom() + 20.), Vec2::new(all, 44.))).layout(Layout::left_to_right(Align::Center)));
        at.spacing_mut().item_spacing.x = space::S;
        let pressed: Vec<bool> = names.iter().zip([Kind::Secondary, Kind::Secondary, Kind::Ghost]).map(|((i, n), kind)| buttons::pill(&mut at, *i, n, kind, Vec2::new(0., 44.)).clicked()).collect();
        if pressed[0] { self.sign_in(false); }
        #[cfg(feature = "desktop")]
        if pressed[1] { let ctx = ui.ctx().clone(); self.go_to(&ctx, "files"); }
        if pressed[2] { self.music_consent = true; self.browser_focus = true; }
    }

    /// The head of Afterglow's Home: the playing song's cover, large, and the first songs beside
    /// it, the first four as covers and more of them as rows, down to the cover's foot.
    fn front(&mut self, ui: &mut egui::Ui) -> Option<ShelfEvent> {
        let track = self.featured()?;
        let mut event = None;
        let width = ui.available_width();
        let side = (width * 0.31).clamp(270., 460.);
        let gap = (width * 0.022).clamp(18., 32.);
        let (whole, _) = ui.allocate_exact_size(Vec2::new(width, side), egui::Sense::hover());
        let cover = Rect::from_min_size(whole.min, Vec2::splat(side));
        // The large cover, with the song's name on it.
        let round = 26.;
        let response = ui.interact(cover, egui::Id::new("front-cover"), egui::Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time * 2.);
        theme::art_shadow(ui.painter(), cover, round, 40.);
        ui.painter().rect_filled(cover, round, color::SKELETON);
        Self::cover(&track, cover.size()).corner_radius(round).paint_at(ui, cover);
        theme::foot_shade(ui.painter(), cover, round, 0.62);
        let (title, _) = lyrics::clean(&track);
        let size = if side > 380. { 30. } else { 24. };
        let fresh = icons::fresh(ui.ctx(), response.id, &title);
        theme::paint_title_rows(ui.painter(), Pos2::new(cover.left() + 24., cover.bottom() - 46.), egui::Align2::LEFT_BOTTOM, &title, size, color::TEXT.gamma_multiply(fresh), side - 48.);
        theme::paint_line(ui.painter(), Pos2::new(cover.left() + 24., cover.bottom() - 24.), egui::Align2::LEFT_BOTTOM, &presentation::artist(&track), font(Type::Body), color::TEXT_2.gamma_multiply(fresh), side - 48. - 60.);
        let current = self.snapshot.current.is_some();
        let c = cover.right_top() + Vec2::new(-46., 46.);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Open Now Playing"));
        let opened = response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        if !current || hover > 0.01 {
            let shown = if current { hover } else { 1. };
            let mut at = super::shell::centred(ui, "front-play", c, 48.);
            at.set_opacity(shown);
            if super::shell::play_button(&mut at, 48., Color32::WHITE, theme::ink(ui.ctx()), true, self.snapshot.playing).clicked() { self.play_pause(); }
            else if opened { let ctx = ui.ctx().clone(); self.open_full_player(&ctx); }
        } else if opened { let ctx = ui.ctx().clone(); self.open_full_player(&ctx); }
        // Beside it.
        let shelf = &self.home[0];
        let right = Rect::from_min_max(Pos2::new(cover.right() + gap, whole.top()), whole.max);
        theme::paint_line(ui.painter(), Pos2::new(right.left(), right.top() + 12.), egui::Align2::LEFT_CENTER, &shelf.title, font(Type::Title), color::TEXT, right.width() - 100.);
        let mut all = ui.new_child(egui::UiBuilder::new().id_salt("front-all").max_rect(Rect::from_min_max(Pos2::new(right.right() - 100., right.top() - 6.), Pos2::new(right.right(), right.top() + 30.))).layout(Layout::right_to_left(Align::Center)));
        if shelf.tracks.len() > 8 && buttons::link(&mut all, "Show all").clicked() { event = Some(ShelfEvent::ShowAll); }
        const ROW: f32 = 50.;
        // As large as leaves two rows of songs under them, and as many as that makes room for.
        let most = (side - 40. - CARD_TEXT - 2. * ROW - space::S).max(110.);
        let columns = ((right.width() + gap) / (most + gap)).ceil().clamp(3., 8.) as usize;
        let card = ((right.width() - gap * (columns - 1) as f32) / columns as f32).min(most);
        let step = (right.width() - card) / (columns - 1) as f32;
        // The large cover is the playing song already.
        let others: Vec<(usize, &Track)> = shelf.tracks.iter().enumerate().filter(|(_, t)| t.id != track.id).collect();
        for (place, &(i, track)) in others.iter().enumerate().take(columns) {
            let r = Rect::from_min_size(Pos2::new(right.left() + place as f32 * step, right.top() + 40.), Vec2::new(card, card + CARD_TEXT));
            if let Some(action) = self.track_card(ui, r, track) { event = Some(ShelfEvent::Card(action, i)); }
        }
        let top = right.top() + 40. + card + CARD_TEXT + space::S;
        let rows = ((right.bottom() - top + 4.) / ROW).floor().max(0.) as usize;
        // Under every cover one of them, or two side by side where that would be too narrow.
        let (beside, step, wide) = if card >= 176. { (columns, step, card) } else { let half = (right.width() - gap) * 0.5; (2, half + gap, half) };
        for (place, &(i, track)) in others.iter().skip(columns).take(rows * beside).enumerate() {
            let left = right.left() + (place % beside) as f32 * step;
            let r = Rect::from_min_size(Pos2::new(left, right.bottom() - (rows - place / beside) as f32 * ROW), Vec2::new(wide, ROW));
            let mut at = ui.new_child(egui::UiBuilder::new().id_salt(("front-row", i)).max_rect(r));
            let row = super::shell::compact_row(&mut at, track, ROW, self.snapshot.current.as_ref().is_some_and(|c| c.id == track.id), i);
            let mut action = None;
            egui::Popup::context_menu(&row).show(|ui| super::lists::row_menu(ui, &mut action, self.menu_for(track)));
            if row.clicked() { action = Some(CardAction::Open); }
            if let Some(action) = action { event = Some(ShelfEvent::Card(action, i)); }
        }
        event
    }

    /// Rows of cards under each other, for Home and artist pages. `scope` tells the pages apart.
    fn shelf_rows(&self, ui: &mut egui::Ui, scope: u64, shelves: &[crate::model::HomeShelf]) -> Option<((u64, usize), ShelfEvent)> {
        let mut event = None;
        for (index, shelf) in shelves.iter().enumerate() {
            if index > 0 { ui.add_space(space::SECTION); }
            if let Some(e) = self.shelf(ui, (scope, index), shelf) { event = Some(((scope, index), e)); }
        }
        event
    }

    /// The further rows of an artist or album page.
    pub(crate) fn view_shelves(&mut self, ui: &mut egui::Ui) {
        if self.nav.view.shelves.is_empty() { return; }
        ui.add_space(space::SECTION);
        let Some((key, event)) = self.shelf_rows(ui, self.nav.view.id, &self.nav.view.shelves) else { return };
        let shelf = self.nav.view.shelves[key.1].clone();
        self.shelf_event(key, event, shelf);
    }

    /// The same for the rows of a search. Returns the one that is wanted whole.
    pub(crate) fn found_rows(&mut self, ui: &mut egui::Ui) -> Option<String> {
        if self.nav.view.shelves.is_empty() { return None; }
        ui.add_space(space::SECTION);
        let (key, event) = self.shelf_rows(ui, self.nav.view.id, &self.nav.view.shelves)?;
        let shelf = self.nav.view.shelves[key.1].clone();
        if matches!(event, ShelfEvent::ShowAll) { return Some(shelf.title); }
        self.shelf_event(key, event, shelf);
        None
    }

    /// Applies what was done to a row of cards, once everything is drawn.
    fn shelf_event(&mut self, key: (u64, usize), event: ShelfEvent, shelf: crate::model::HomeShelf) {
        match event {
            ShelfEvent::Page(page) => { self.shelf_offsets.insert(key, page); }
            ShelfEvent::ShowAll if key.1 == RECENT_ROW => self.open_history(),
            ShelfEvent::ShowAll => {
                let mut view = crate::nav::View { title: shelf.title, ..crate::nav::View::page("collection") };
                view.set_tracks(shelf.tracks);
                self.nav.open(view);
            }
            ShelfEvent::Card(action, i) => self.row_action(action, shelf.tracks[i].clone()),
        }
    }

    /// One row of cards: heading, paging controls and cards that exactly fill the width.
    fn shelf(&self, ui: &mut egui::Ui, key: (u64, usize), shelf: &crate::model::HomeShelf) -> Option<ShelfEvent> {
        let tracks = &shelf.tracks;
        let mut event = None;
        let (columns, card) = grid(ui.available_width());
        let pages = tracks.len().div_ceil(columns).max(1);
        let page = (*self.shelf_offsets.get(&key).unwrap_or(&0)).min(pages - 1);
        ui.horizontal(|ui| {
            ui.set_height(size::HIT);
            ui.label(text(&shelf.title, Type::Title));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                if pages > 1 {
                    if ui.add_enabled_ui(page + 1 < pages, |ui| icons::sized(ui, Icon::Forward, "Next", false, size::HIT, 16.)).inner.clicked() { event = Some(ShelfEvent::Page(page + 1)); }
                    if ui.add_enabled_ui(page > 0, |ui| icons::sized(ui, Icon::Back, "Previous", false, size::HIT, 16.)).inner.clicked() { event = Some(ShelfEvent::Page(page - 1)); }
                    ui.add_space(space::S);
                    if buttons::link(ui, "Show all").clicked() { event = Some(ShelfEvent::ShowAll); }
                }
            });
        });
        ui.add_space(space::M);
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), card + CARD_TEXT), egui::Sense::hover());
        if !ui.is_rect_visible(row) { return event; }
        for (i, track) in tracks.iter().enumerate().skip(page * columns).take(columns) {
            let slot = i - page * columns;
            let r = Rect::from_min_size(Pos2::new(row.left() + slot as f32 * (card + space::GUTTER), row.top()), Vec2::new(card, card + CARD_TEXT));
            if let Some(action) = self.track_card(ui, r, track) { event = Some(ShelfEvent::Card(action, i)); }
        }
        event
    }

    /// A cover card: artwork, hover play affordance, overflow menu, title and artist.
    pub(crate) fn track_card(&self, ui: &mut egui::Ui, r: Rect, track: &Track) -> Option<CardAction> {
        let mut action = None;
        let cover = Rect::from_min_size(r.min, Vec2::splat(r.width()));
        let response = ui.interact(r, ui.id().with(("card", &track.id, r.min.x as i32)), egui::Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("lift"), response.hovered() || response.has_focus(), ui.style().animation_time);
        super::hover_hint(ui, response.hovered(), track);
        let current = self.snapshot.current.as_ref().is_some_and(|t| t.id == track.id);
        let collection = track.id.starts_with("browse:");
        let art = cover.translate(Vec2::new(0., -2. * hover));
        // Artists are round, as people are everywhere else.
        let corner = if track.id.starts_with("browse:UC") { art.width() * 0.5 } else { CARD_ROUND };
        let p = ui.painter();
        p.rect_filled(art.translate(Vec2::new(0., 6.)).shrink(6.), corner, Color32::from_black_alpha((70. * hover) as u8));
        p.rect_filled(art, corner, color::SKELETON);
        Self::cover(track, art.size()).corner_radius(corner).paint_at(ui, art);
        let p = ui.painter();
        p.rect_stroke(art, corner, egui::Stroke::new(1_f32, color::STROKE), egui::StrokeKind::Inside);
        if hover > 0.01 {
            p.rect_filled(art, corner, Color32::from_black_alpha((60. * hover) as u8));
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
            p.circle_filled(c, 20., color::PRIMARY.gamma_multiply(hover));
            let ink = color::ON_PRIMARY.gamma_multiply(hover);
            if collection { icons::paint(p, Rect::from_center_size(c, Vec2::splat(15.)), Icon::Forward, ink); }
            else { icons::Change::of(ui.ctx(), response.id, current && self.snapshot.playing).paint(p, c, 15., ink); }
        }
        // Overflow menu (also available on right-click).
        let more_rect = Rect::from_min_size(art.right_top() + Vec2::new(-42., 6.), Vec2::splat(size::HIT));
        let more = ui.interact(more_rect, response.id.with("more"), egui::Sense::click());
        let more_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&more));
        if (hover > 0.01 || more_open) && !collection {
            let a = if more_open { 1. } else { hover };
            ui.painter().circle_filled(more_rect.center(), 15., Color32::from_black_alpha(((if more.hovered() { 200. } else { 150. }) * a) as u8));
            icons::paint(ui.painter(), Rect::from_center_size(more_rect.center(), Vec2::splat(14.)), Icon::More, Color32::WHITE.gamma_multiply(a));
        }
        let menu = |ui: &mut egui::Ui, action: &mut Option<CardAction>| super::lists::row_menu(ui, action, self.menu_for(track));
        let mut more_clicked = false;
        if !collection {
            let more = more.tip("More actions").on_hover_cursor(egui::CursorIcon::PointingHand);
            more_clicked = more.clicked();
            egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| menu(ui, &mut action));
            egui::Popup::context_menu(&response).show(|ui| menu(ui, &mut action));
        }
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} — {}", track.title, presentation::artist(track))));
        if response.clicked() && !more_clicked { action = Some(CardAction::Open); }
        let (title, _) = lyrics::clean(track);
        let ty = art.bottom() + 2. * hover + space::M - 2.;
        theme::paint_line(ui.painter(), Pos2::new(r.left(), ty), egui::Align2::LEFT_TOP, &title, font(Type::BodyStrong), if current { theme::accent(ui.ctx()) } else { color::TEXT }, r.width());
        theme::paint_line(ui.painter(), Pos2::new(r.left(), ty + 20.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Label), color::TEXT_2, r.width());
        action
    }

    /// Offers to connect an account, or to reconnect one that stopped working, in one row above
    /// what everyone can play.
    fn connect_card(&mut self, ui: &mut egui::Ui, failed: bool) {
        egui::Frame::NONE
            .fill(theme::group())
            .corner_radius(radius::XL)
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::L;
                    ui.set_min_height(44.);
                    badge_icon(ui, if failed { Icon::Refresh } else { Icon::Music }, 44.);
                    let buttons_w = 290.;
                    ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - buttons_w - space::L).max(160.), 40.), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        ui.add(egui::Label::new(text(if failed { "Reconnect your library" } else { "Bring your own music" }, Type::Subhead)).wrap());
                        ui.add(egui::Label::new(text(if failed { "Your YouTube Music sign-in has ended. Sign in again for your own mixes and playlists." } else { "Search and play without an account, or sign in for your mixes, likes and playlists." }, Type::Label)).wrap());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = space::S;
                        if buttons::pill(ui, None, if failed { "Sign in again" } else { "Sign in with Google" }, Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { self.sign_in(false); }
                        if buttons::pill(ui, None, "Other ways", Kind::Ghost, Vec2::new(0., size::HIT_L)).tip("Other ways to connect").clicked() {
                            self.music_consent = true;
                            self.browser_focus = true;
                        }
                    });
                });
                if failed {
                    ui.add_space(space::S);
                    let error = self.home_error.clone();
                    buttons::disclosure(ui, egui::Id::new("home-error-details"), "Connection details", |ui| {
                        ui.add(egui::Label::new(text(error, Type::Caption)).wrap());
                    });
                }
            });
    }
}

/// The key of Home's "Recently played" row, which isn't one of the fetched ones.
const RECENT_ROW: usize = usize::MAX;

/// The round of a cover on a card.
const CARD_ROUND: f32 = 16.;

/// Height of the text block under a card's artwork.
pub(crate) const CARD_TEXT: f32 = space::M + 18. + 22.;

pub(crate) fn shelf_title(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| {
        ui.set_height(size::HIT);
        ui.label(text(title, Type::Title));
    });
}

/// Placeholder shelves while Home loads, with a travelling shimmer.
pub(crate) fn skeleton_shelves(ui: &mut egui::Ui, live: bool, count: usize) {
    let time = ui.input(|i| i.time);
    if live { ui.ctx().request_repaint_after(std::time::Duration::from_millis(33)); }
    let (columns, card) = grid(ui.available_width());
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
            buttons::skeleton(p, Rect::from_min_size(Pos2::new(x, row.top()), Vec2::splat(card)), CARD_ROUND, time, live);
            let widths = [0.72, 0.84, 0.6, 0.78, 0.66, 0.8, 0.7, 0.62];
            buttons::skeleton(p, Rect::from_min_size(Pos2::new(x, row.top() + card + space::M + 2.), Vec2::new(card * widths[(i + s) % 8], 12.)), radius::XS, time, live);
            buttons::skeleton(p, Rect::from_min_size(Pos2::new(x, row.top() + card + space::M + 24.), Vec2::new(card * widths[(i + s + 3) % 8] * 0.6, 10.)), radius::XS, time, live);
        }
    }
    ui.add_space(space::L);
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(12.).color(color::TEXT_3));
        ui.label(text("Loading your music…", Type::Caption));
    });
}
