//! What floats over the page: Afterglow's top row and dock, Mosaic's pill and player, and the rail of the online player.
use crate::buttons::Tip;
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use super::look::Look;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{Sleep, lyrics, presentation, queue, SkewPlay};
#[cfg(all(windows, feature = "desktop"))]
use crate::embedded;
#[cfg(feature = "desktop")]
use crate::native;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};

/// Where things are in the window. The page fills it; everything else floats over it.
#[derive(Clone, Copy, Debug)]
pub struct Shell {
    /// The page: the window without the rail.
    pub page: Rect,
    /// Afterglow's row along the top (greeting, search, account), or Mosaic's pill.
    pub head: Rect,
    /// The dock at the foot: menu and player in Afterglow, the player alone in Mosaic.
    pub dock: Rect,
    /// Holds the online player's video while that plays, and is empty otherwise.
    pub rail: Rect,
    /// Space between the window's edge and what is on the page.
    pub side: f32,
}

/// Space between the window edge and what floats in it.
pub const FLOAT_GAP: f32 = 12.;

/// What of the player fits in the dock, and how large it all is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dock { pub width: f32, pub cell: f32, pub title: f32, pub extras: bool }

/// Both ends of the dock, inside its round corners.
const DOCK_PAD: f32 = 13.;
/// The line between menu and player, with the space around it.
const DOCK_LINE: f32 = 29.;
const DOCK_COVER: f32 = 58.;
/// Space between the song's name, the transport and the tools.
const DOCK_GAP: f32 = 14.;
/// How much of the player's far end its round corner takes.
const DOCK_END: f32 = 8.;
/// The dock's transport and its tools, as wide as they are.
fn transport_width(extras: bool) -> f32 { 2. * size::HIT_L + 58. + if extras { 2. * size::HIT_L } else { 0. } }
const DOCK_TOOLS: f32 = 3. * 38.;

/// The dock's plan for `room` points: the most generous one that fits. `nav` is how many places
/// the menu has, and `player` whether there is a song to show beside it.
pub fn dock_plan(room: f32, nav: usize, player: bool) -> Dock {
    let whole = |cell: f32, title: f32, extras: bool| {
        let menu = nav as f32 * cell;
        2. * DOCK_PAD + menu + if player { DOCK_COVER + (if nav > 0 { DOCK_LINE } else { 0. }) + DOCK_GAP + title + DOCK_GAP + transport_width(extras) + DOCK_GAP + DOCK_TOOLS + DOCK_END } else { 0. }
    };
    for (cell, title, extras) in [(54., 270., true), (54., 230., true), (54., 190., true), (50., 160., true), (50., 170., false), (46., 140., false), (42., 120., false)] {
        let width = whole(cell, title, extras);
        if width <= room { return Dock { width, cell, title, extras }; }
    }
    // The smallest window: the title takes what is left.
    let title = (110. - (whole(40., 110., false) - room)).max(40.);
    Dock { width: whole(40., title, false).min(room), cell: 40., title, extras: false }
}

/// Afterglow's destinations in the dock, in order: id, name. Its top row has the search field, the
/// effects and the settings, as Mosaic's pill has.
pub const PLACES: [(&str, &str); 5] = [("home", "Home"), ("library", "Library"), ("spotify", "Spotify"), ("downloads", "Downloads"), ("lyrics", "Lyrics")];
/// Those in Mosaic's pill; its search field stands for the search page.
pub const PILL_PLACES: [(&str, &str); 7] = [("home", "Home"), ("library", "Library"), ("spotify", "Spotify"), ("downloads", "Downloads"), ("lyrics", "Lyrics"), ("audio", "Audio and effects"), ("settings", "Settings")];

/// The layout. `player` runs from 0 (nothing to play) to 1 as the player joins the dock.
pub fn shell_layout(screen: Rect, look: Look, rail: bool, player: f32) -> Shell {
    let rail_w = if rail { (screen.width() * 0.22).clamp(288., 340.) } else { 0. };
    let page = Rect::from_min_max(screen.min, Pos2::new(screen.right() - rail_w, screen.bottom()));
    let rail = if rail { Rect::from_min_max(Pos2::new(page.right(), screen.top() + FLOAT_GAP), screen.max - Vec2::splat(FLOAT_GAP)) } else { Rect::from_min_max(screen.right_top(), screen.right_bottom()) };
    let side = if page.width() >= 1200. { 56. } else if page.width() >= 1000. { 36. } else { 24. };
    let short = screen.height() < 640.;
    let room = page.width() - 2. * 16.;
    let (head, dock_w, dock_h) = match look {
        Look::Afterglow => {
            let head = Rect::from_min_size(page.min + Vec2::new(side, if short { 14. } else { 26. }), Vec2::new(page.width() - 2. * side, 44.));
            let (alone, whole) = (dock_plan(room, PLACES.len(), false).width, dock_plan(room, PLACES.len(), true));
            // Alone, the menu keeps the size it has beside the player.
            let alone = alone.min(2. * DOCK_PAD + PLACES.len() as f32 * whole.cell);
            (head, alone + (whole.width - alone) * player, if short { 78. } else { 86. })
        }
        Look::Mosaic => {
            let head = Rect::from_center_size(Pos2::new(page.center().x, page.top() + if short { 14. } else { 22. } + 29.), Vec2::new(pill_plan(page.width()).0, 58.));
            (head, dock_plan(room.min(820.), 0, true).width, if short { 78. } else { 86. })
        }
    };
    let foot = if short { 12. } else { 24. };
    let dock = Rect::from_min_size(Pos2::new(page.center().x - dock_w * 0.5, screen.bottom() - foot - dock_h), Vec2::new(dock_w, dock_h));
    Shell { page, head, dock, rail, side }
}

/// The width of Mosaic's pill, which leaves room at both ends for Now Playing's buttons, how many of its places show their name, and its search field's width.
pub fn pill_plan(room: f32) -> (f32, usize, f32) {
    if room >= 1240. { (1046., 5, 230.) } else if room >= 1100. { (936., 3, 220.) } else { ((room - 230.).min(796.), 0, 250.) }
}

/// What the hour calls for.
fn greeting(hour: u32) -> &'static str { match hour { 5..=11 => "Good morning", 12..=16 => "Good afternoon", _ => "Good evening" } }
fn hour() -> u32 {
    #[cfg(all(windows, feature = "desktop"))]
    { unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }.wHour as u32 }
    #[cfg(not(all(windows, feature = "desktop")))]
    { 20 }
}

fn place_icon(id: &str) -> Icon {
    match id { "home" => Icon::Home, "search" => Icon::Search, "library" => Icon::Library, "spotify" => Icon::Spotify, "downloads" => Icon::Download, "audio" => Icon::Audio, "settings" => Icon::Gear, _ => Icon::Lyrics }
}

/// A child Ui of `side` × `side` centred on `centre`, for placing one control on the grid.
pub(crate) fn centred(ui: &mut egui::Ui, salt: impl std::hash::Hash, centre: Pos2, side: f32) -> egui::Ui {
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

    /// Whether the place `id` is the one that is open.
    fn at_place(&self, id: &str) -> bool {
        if self.audio_settings { return id == "audio"; }
        if self.full_player { return id == "lyrics"; }
        let page = self.nav.view.page.as_str();
        let spotify = self.beside_spotify() && page != "search";
        match id {
            "spotify" => spotify,
            "library" => !spotify && ["library", "files", "history", "stats", "collection", "smart", "smart-list", "releases"].contains(&page),
            _ => page == id,
        }
    }

    /// The search field, with its suggestions under it.
    pub(crate) fn search_field(&mut self, ui: &mut egui::Ui, field: Rect) {
        let ctx = ui.ctx().clone();
        let search_id = egui::Id::new("music-search");
        let mut submit = false;
        let mut chosen = None;
        let beside_spotify = self.beside_spotify();
        if ctx.memory(|m| m.has_focus(search_id)) {
            if self.suggestions.open {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) { self.suggestions.step(false); }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) { self.suggestions.step(true); }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) { self.suggestions.open = false; }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                if self.suggestions.open { if let Some(item) = self.suggestions.chosen() { chosen = Some(item); } }
                submit = chosen.is_none();
            }
        }
        let field_response = ui.interact(field, ui.id().with("search-field"), egui::Sense::click());
        let focused = ctx.memory(|m| m.has_focus(search_id));
        let hover = ctx.animate_bool_with_time(field_response.id.with("hover"), field_response.hovered() || focused, ui.style().animation_time);
        let round = field.height() * 0.5;
        ui.painter().rect_filled(field, round, egui::Color32::from_white_alpha((26. + 12. * hover) as u8));
        if focused { ui.painter().rect_stroke(field, round, egui::Stroke::new(1.5_f32, egui::Color32::from_white_alpha(150)), egui::StrokeKind::Inside); }
        icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(field.left() + field.height() * 0.5, field.center().y), Vec2::splat(size::ICON_S)), Icon::Search, if focused { color::TEXT } else { color::TEXT_2 });
        let hint = if beside_spotify { "Search Spotify" } else if field.width() > 240. { "Songs, artists, albums" } else { "Search" };
        // The key is named only where the hint is still seen whole.
        let hint_w = ui.painter().layout_no_wrap(hint.to_owned(), theme::font(Type::Body), color::TEXT_2).size().x;
        let show_hint = !focused && self.query.is_empty() && field.width() > 42. + hint_w + 76.;
        let input_rect = Rect::from_min_max(Pos2::new(field.left() + field.height() * 0.5 + 20., field.center().y - 11.), Pos2::new(field.right() - if show_hint { 68. } else { 18. }, field.center().y + 11.));
        // Writing that the field itself can't set is laid out apart, over it.
        let shaped = crate::script::needs(&self.query);
        let marks = (ui.visuals().text_cursor.stroke, ui.visuals().selection.bg_fill);
        if shaped { let v = ui.visuals_mut(); v.text_cursor.stroke = egui::Stroke::NONE; v.selection.bg_fill = egui::Color32::TRANSPARENT; }
        let input = ui.put(input_rect, egui::TextEdit::singleline(&mut self.query).id(search_id).vertical_align(Align::Center).font(theme::font(Type::Body)).frame(false).margin(egui::Margin::ZERO).text_color(if shaped { egui::Color32::TRANSPARENT } else { color::TEXT }).hint_text(egui::RichText::new(hint).color(color::TEXT_2)));
        if shaped { let v = ui.visuals_mut(); (v.text_cursor.stroke, v.selection.bg_fill) = marks; super::find::shaped_words(ui, input_rect, &self.query, search_id); }
        if show_hint {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(field.right() - 64., field.top()), Pos2::new(field.right() - 12., field.bottom()))).layout(Layout::right_to_left(Align::Center)));
            buttons::keycap(&mut child, "Ctrl K");
        }
        if field_response.clicked() { input.request_focus(); }
        let focus_requested = self.search_focus;
        if focus_requested { input.request_focus(); self.search_focus = false; }
        if input.changed() || input.gained_focus() || focus_requested {
            self.index_songs();
            self.suggest();
        }
        // A click on a suggestion takes the focus away before it is one: it still counts.
        let on_list = ctx.pointer_interact_pos().and_then(|p| ctx.layer_id_at(p)).is_some_and(|l| l.id == egui::Id::new(super::find::SUGGESTIONS));
        if input.lost_focus() && !on_list && !ui.input(|i| i.pointer.any_pressed()) && !submit { self.suggestions.open = false; }
        if let Some(wait) = self.suggestions.due(std::time::Instant::now()) { ctx.request_repaint_after(wait); }
        if submit { self.search(); ctx.memory_mut(|m| m.surrender_focus(search_id)); }
        if let Some(item) = self.suggestions_popup(&ctx, field).or(chosen) {
            self.take_suggestion(item);
            ctx.memory_mut(|m| m.surrender_focus(search_id));
        }
        self.ask_suggestions();
    }

    /// How many downloads are under way or wait.
    fn fetching(&self) -> usize { self.snapshot.jobs.iter().filter(|j| ["queued", "downloading", "converting"].contains(&j.status.as_str())).count() }

    /// Whether the player has a song to show.
    pub(crate) fn has_player(&self) -> bool { !self.player_idle() }

    /// Afterglow's top row: the logo and a greeting, the way back, search and the account.
    pub(crate) fn afterglow_head(&mut self, ctx: &egui::Context, rect: Rect) {
        Self::region(ctx, "head", rect.expand(4.), egui::Margin::same(4), |ui| {
            let middle = rect.center().y;
            let logo = Rect::from_center_size(Pos2::new(rect.left() + 15., middle), Vec2::splat(30.));
            egui::Image::new(&self.logo).paint_at(ui, logo);
            let home = self.nav.view.page == "home";
            let mut x = logo.right() + space::L;
            // Pages opened from another one have a way back, which grows in beside the logo.
            let back = ctx.animate_bool_with_time(egui::Id::new("head-back"), self.nav.can_back() && !home, ui.style().animation_time * 2.5);
            if back > 0.01 {
                let mut at = centred(ui, "head-back", Pos2::new(x + 18., middle), size::HIT);
                at.set_opacity(back);
                if icons::button(&mut at, Icon::Back, "Back (Alt ←)").clicked() { self.go_back(); }
                x += (size::HIT + space::XS) * back;
                let mut at = centred(ui, "head-forward", Pos2::new(x + 18., middle), size::HIT);
                at.set_opacity(back);
                if self.nav.can_forward() && icons::button(&mut at, Icon::Forward, "Forward (Alt →)").clicked() { self.go_forward(); }
            }
            let hello = ctx.animate_bool_with_time(egui::Id::new("head-hello"), home, ui.style().animation_time * 2.5);
            if hello > 0.01 {
                let font = egui::FontId::new(if rect.width() > 1000. { 30. } else { 26. }, theme::strong());
                let said = theme::paint_line(ui.painter(), Pos2::new(logo.right() + space::L + 8. * (1. - hello), middle), egui::Align2::LEFT_CENTER, greeting(hour()), font, color::TEXT.gamma_multiply(hello), rect.width() * 0.4);
                // Beside the greeting, so that the search field stands at one place on every page.
                if home && !self.welcomes() {
                    let c = Pos2::new(said.right() + space::M + 18., middle + 2.);
                    let mut at = centred(ui, "head-refresh", c, size::HIT);
                    at.set_opacity(hello);
                    if self.home_refreshing() { at.put(Rect::from_center_size(c, Vec2::splat(18.)), egui::Spinner::new().size(18.).color(color::TEXT_2)); }
                    else if at.add_enabled_ui(!self.home_loading, |ui| icons::button(ui, Icon::Refresh, "New suggestions")).inner.clicked() { self.refresh_home(); self.more_picks(); }
                }
            }
            // From the right: account, an update if there is one, then search.
            let mut end = rect.right() - size::HIT * 0.5;
            self.account_button(&mut centred(ui, "head-account", Pos2::new(end, middle), size::HIT));
            #[cfg(feature = "desktop")]
            {
                end -= size::HIT + space::XS;
                self.together_button(&mut centred(ui, "head-together", Pos2::new(end - space::XS, middle), size::HIT));
            }
            end -= space::XS;
            for (id, icon, label) in [("settings", Icon::Gear, "Settings (Ctrl ,)"), ("audio", Icon::Audio, "Audio and effects")] {
                end -= size::HIT + space::XS;
                if icons::toggle(&mut centred(ui, ("head-place", id), Pos2::new(end, middle), size::HIT), icon, label, self.at_place(id)).clicked() { self.go_to(ctx, id); }
            }
            end -= size::HIT * 0.5 + space::M;
            #[cfg(feature = "desktop")]
            if let Some(w) = Self::update_width(ctx, size::HIT) {
                let mut at = ui.new_child(egui::UiBuilder::new().id_salt("head-update").max_rect(Rect::from_min_max(Pos2::new(end - w, middle - size::HIT * 0.5), Pos2::new(end, middle + size::HIT * 0.5))));
                self.update_button(&mut at, Vec2::new(w, size::HIT));
                end -= w + space::M;
            }
            let width = (rect.width() * 0.3).clamp(220., 340.);
            // A new person has it large on the page itself.
            if !self.welcomes() { self.search_field(ui, Rect::from_min_max(Pos2::new(end - width, rect.top()), Pos2::new(end, rect.bottom()))); }
        });
    }

    /// Mosaic's pill: every place with its name, the search field, settings and the account.
    pub(crate) fn mosaic_head(&mut self, ctx: &egui::Context, rect: Rect, page: Rect) {
        let (_, named, field) = pill_plan(page.width());
        // The way back floats beside the pill.
        let back = ctx.animate_bool_with_time(egui::Id::new("head-back"), self.nav.can_back() && self.nav.view.page != "home" && !self.full_player, ctx.style().animation_time * 2.5);
        if back > 0.01 {
            let circle = Rect::from_center_size(Pos2::new(rect.left() - 14. - 24. * back, rect.center().y), Vec2::splat(48.));
            Self::region(ctx, "pill-back", circle, egui::Margin::ZERO, |ui| {
                ui.set_opacity(back);
                self.pane(ui, circle, 24.);
                if icons::sized(ui, Icon::Back, "Back (Alt ←)", false, 48., size::ICON).clicked() { self.go_back(); }
            });
        }
        // An update floats at its other side, or under it where there is no room.
        #[cfg(feature = "desktop")]
        if !self.full_player {
            let tall = 44.;
            if let Some(w) = Self::update_width(ctx, tall) {
                let left = if rect.right() + 14. + w + 12. <= page.right() { Pos2::new(rect.right() + 14., rect.center().y - tall * 0.5) } else { Pos2::new(rect.right() - w, rect.bottom() + 10.) };
                let place = Rect::from_min_size(left, Vec2::new(w, tall));
                Self::region(ctx, "pill-update", place, egui::Margin::ZERO, |ui| self.update_button(ui, place.size()));
            }
        }
        Self::region(ctx, "head", rect, egui::Margin::ZERO, |ui| {
            self.pane(ui, rect, rect.height() * 0.5);
            let middle = rect.center().y;
            let logo = Rect::from_center_size(Pos2::new(rect.left() + 31., middle), Vec2::splat(26.));
            egui::Image::new(&self.logo).paint_at(ui, logo);
            let tall = 42.;
            let mut end = rect.right() - 11. - size::HIT * 0.5;
            self.account_button(&mut centred(ui, "head-account", Pos2::new(end, middle), size::HIT));
            end -= size::HIT * 0.5 + space::XS;
            #[cfg(feature = "desktop")]
            {
                self.together_button(&mut centred(ui, "head-together", Pos2::new(end - size::HIT * 0.5, middle), size::HIT));
                end -= size::HIT + space::XXS;
            }
            // Names and icons are laid out first, so that the mark can go under all of them.
            let mut spots = Vec::new();
            let mut x = logo.right() + space::M;
            for (i, (id, label)) in PILL_PLACES.into_iter().enumerate() {
                let words = (i < named).then(|| ui.painter().layout_no_wrap(label.to_owned(), font(Type::BodyStrong), color::PLACEHOLDER));
                // Where its name is shown, the number of downloads that run stands after it.
                let w = words.as_ref().map_or(tall, |g| g.size().x + 54. + if id == "downloads" && self.fetching() > 0 { 22. } else { 0. });
                // Effects and settings sit at the other end, after the search field.
                let r = if i < 5 { let r = Rect::from_min_size(Pos2::new(x, middle - tall * 0.5), Vec2::new(w, tall)); x += w + 2.; r }
                    else { Rect::from_min_size(Pos2::new(end - (PILL_PLACES.len() - i) as f32 * tall, middle - tall * 0.5), Vec2::splat(tall)) };
                spots.push((id, label, words, r));
            }
            let left = x + space::S;
            let right = end - 2. * tall - space::S;
            self.place_buttons(ctx, ui, rect.min, &spots, tall * 0.5);
            let w = (right - left).min(field.max(120.) * 1.4);
            self.search_field(ui, Rect::from_min_max(Pos2::new(right - w, middle - tall * 0.5), Pos2::new(right, middle + tall * 0.5)));
        });
    }

    /// The buttons that lead to the app's places, and the light mark that flows to the open one.
    fn place_buttons(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, origin: Pos2, spots: &[(&str, &str, Option<std::sync::Arc<egui::Galley>>, Rect)], round: f32) {
        let id = egui::Id::new("place-mark");
        let back = -origin.to_vec2();
        let mark = match spots.iter().position(|(id, ..)| self.at_place(id)) {
            Some(i) => { let r = spots[i].3; Some(buttons::Glide::to(ctx, id, PILL_PLACES.iter().position(|p| p.0 == spots[i].0).unwrap_or(0) as u64, r.translate(back))) }
            None => buttons::Glide::off(ctx, id),
        };
        if let Some(m) = mark.filter(|m| m.shown > 0.01) {
            let r = m.rect.translate(origin.to_vec2());
            ui.painter().rect_filled(r, round.min(r.height() * 0.5), color::PRIMARY.gamma_multiply(m.shown));
        }
        let ink = theme::ink(ctx);
        let mut go = None;
        for (id, label, words, r) in spots {
            let response = ui.interact(*r, egui::Id::new(("place", *id)), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, self.at_place(id), *label));
            let hover = ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), ui.style().animation_time * 1.5);
            let down = ctx.animate_bool_with_time(response.id.with("press"), response.is_pointer_button_down_on(), ui.style().animation_time);
            let at = Pos2::new(if words.is_some() { r.left() + 25. } else { r.center().x }, r.center().y);
            let over = mark.map_or(0., |m| m.over(Rect::from_center_size(at, Vec2::splat(18.)).translate(back)));
            ui.painter().rect_filled(*r, round, Color32::from_white_alpha((26. * hover * (1. - over)) as u8));
            let tone = icons::lerp(icons::lerp(color::TEXT_2, color::TEXT, hover), ink, over);
            let side = 20. * (1. + 0.1 * hover - 0.14 * down);
            icons::paint(ui.painter(), Rect::from_center_size(at, Vec2::splat(side)), place_icon(id), tone);
            if let Some(words) = words {
                let at = Pos2::new(r.left() + 41., r.center().y - words.size().y * 0.5);
                let over = mark.map_or(0., |m| m.over(Rect::from_min_size(at, words.size()).translate(back)));
                ui.painter().galley_with_override_text_color(at, words.clone(), icons::lerp(icons::lerp(color::TEXT_2, color::TEXT, hover), color::ON_PRIMARY, over));
            }
            if *id == "downloads" {
                let active = self.fetching();
                if active > 0 {
                    let badge = Rect::from_center_size(if words.is_some() { Pos2::new(r.right() - 20., r.center().y) } else { at + Vec2::new(13., -12.) }, Vec2::new(18., 16.));
                    ui.painter().rect_filled(badge, badge.height() * 0.5, theme::accent(ctx));
                    ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, active.to_string(), font(Type::Overline), color::ON_PRIMARY);
                }
            }
            buttons::focus_ring(ui, &response, *r, round);
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let response = if words.is_none() { response.tip(*label) } else { response };
            if response.clicked() { go = Some(*id); }
        }
        if let Some(id) = go { self.go_to(ctx, id); }
    }

    /// Afterglow's dock: the menu, and the player beside it once there is something to play.
    /// `player` runs from 0 to 1 as the player joins it.
    pub(crate) fn afterglow_dock(&mut self, ctx: &egui::Context, rect: Rect, page: Rect, player: f32, clear: f32) {
        if clear < 0.01 { return; }
        let plan = dock_plan(page.width() - 32., PLACES.len(), true);
        Self::region(ctx, "dock", rect, egui::Margin::ZERO, |ui| {
            ui.set_opacity(clear);
            self.pane(ui, rect, rect.height() * 0.5);
            let spots: Vec<_> = PLACES.into_iter().enumerate().map(|(i, (id, label))| {
                (id, label, None, Rect::from_center_size(Pos2::new(rect.left() + DOCK_PAD + plan.cell * (i as f32 + 0.5), rect.center().y), Vec2::splat(plan.cell - 4.)))
            }).collect();
            self.place_buttons(ctx, ui, rect.min, &spots, plan.cell * 0.5);
            if player > 0.6 && self.has_player() {
                ui.set_opacity((player - 0.6) / 0.4 * clear);
                let left = rect.left() + DOCK_PAD + PLACES.len() as f32 * plan.cell;
                ui.painter().vline(left + DOCK_LINE * 0.5, egui::Rangef::new(rect.center().y - 20., rect.center().y + 20.), egui::Stroke::new(1_f32, Color32::from_white_alpha(46)));
                self.player_row(ctx, ui, Rect::from_min_max(Pos2::new(left + DOCK_LINE, rect.top()), Pos2::new(rect.right() - DOCK_PAD, rect.bottom())), plan);
            }
        });
    }

    /// Mosaic's player at the foot, where the playing song's large tile isn't in sight.
    pub(crate) fn mosaic_dock(&mut self, ctx: &egui::Context, rect: Rect, page: Rect, shown: f32) {
        if shown < 0.01 { return; }
        let rect = rect.translate(Vec2::new(0., (1. - shown) * 60.));
        let plan = dock_plan((page.width() - 32.).min(820.), 0, true);
        Self::region(ctx, "dock", rect, egui::Margin::ZERO, |ui| {
            ui.set_opacity(shown);
            self.pane(ui, rect, rect.height() * 0.5);
            self.player_row(ctx, ui, rect.shrink2(Vec2::new(DOCK_PAD, 0.)), plan);
        });
    }

    /// The song with its place, the transport, volume, queue and what else can be done, in a row.
    fn player_row(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, row: Rect, plan: Dock) {
        let track = self.snapshot.current.clone().or_else(|| self.snapshot.pending.clone()).or_else(|| self.featured());
        let has_track = self.snapshot.current.is_some();
        let has_queue = has_track || !self.queue.tracks.is_empty();
        // The song and the buttons stand over the place in the song, which runs under both.
        let (middle, y) = (row.center().y, row.center().y - 11.);
        let foot = middle + 25.;
        let open_label = if self.full_player { "Back to the library (Ctrl+L)" } else { "Open Now Playing (Ctrl+L)" };
        let cover = Rect::from_center_size(Pos2::new(row.left() + DOCK_COVER * 0.5, middle), Vec2::splat(DOCK_COVER));
        self.dock_cover = Some(cover);
        ui.painter().rect_filled(cover, radius::L, color::SKELETON);
        if let Some(track) = &track { Self::cover(track, cover.size()).corner_radius(radius::L).paint_at(ui, cover); }
        let response = ui.interact(cover, egui::Id::new("dock-cover"), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, open_label));
        let hover = ctx.animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
        if hover > 0.01 {
            ui.painter().rect_filled(cover, radius::L, Color32::from_black_alpha((120. * hover) as u8));
            icons::paint(ui.painter(), Rect::from_center_size(cover.center(), Vec2::splat(18.)), if self.full_player { Icon::Collapse } else { Icon::Expand }, Color32::WHITE.gamma_multiply(hover));
        }
        buttons::focus_ring(ui, &response, cover, radius::L);
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).tip(open_label).clicked() { if self.full_player { self.close_full_player(ctx); } else { self.open_full_player(ctx); } }
        let left = cover.right() + DOCK_GAP;
        let (title, sub) = match &track {
            Some(t) => (lyrics::clean(t).0, if self.snapshot.preparing { if has_track { "Preparing next song…".to_string() } else { "Preparing audio…".to_string() } } else { presentation::artist(t) }),
            None => ("Nothing playing".to_string(), "Pick a song to start".to_string()),
        };
        // A new song's name comes in as the old one's goes.
        let fresh = icons::fresh(ctx, egui::Id::new("dock-title"), &title);
        let slide = 6. * (1. - fresh);
        theme::paint_line(ui.painter(), Pos2::new(left, y - 19. + slide), egui::Align2::LEFT_TOP, &title, font(Type::Subhead), color::TEXT.gamma_multiply(fresh), plan.title);
        theme::paint_line(ui.painter(), Pos2::new(left, y + 2. + slide), egui::Align2::LEFT_TOP, &sub, font(Type::Label), color::TEXT_2.gamma_multiply(fresh), plan.title);
        // The place in the song, as long as there is room for, with the times at its ends. Its bar
        // is as tall as it can be caught, from under the buttons to the dock's foot.
        let right = row.right() - DOCK_END;
        let length = if has_track { self.snapshot.duration } else { 0. };
        let time = |ui: &egui::Ui, at: Pos2, align, t: f64| ui.painter().text(at, align, if length > 0. { crate::fmt(t) } else { "–:––".into() }, font(Type::Caption), color::TEXT_2);
        let room = if length >= 3600. { 54. } else if length >= 600. { 40. } else { 34. };
        time(ui, Pos2::new(left, foot), egui::Align2::LEFT_CENTER, self.seeking.unwrap_or(self.position()));
        time(ui, Pos2::new(right - 6., foot), egui::Align2::RIGHT_CENTER, length);
        let bar = Rect::from_min_max(Pos2::new(left + room, foot - size::HIT * 0.5), Pos2::new(right - 6. - room, foot + size::HIT * 0.5));
        let mut seek = ui.new_child(egui::UiBuilder::new().id_salt("dock-seek").max_rect(bar).layout(Layout::left_to_right(Align::Center)));
        self.seek_bar(&mut seek, bar.width(), Some(row.top() - 8.));
        // The transport, after the song's name.
        let mut x = left + plan.title + DOCK_GAP;
        let mut next = |w: f32| { let c = Pos2::new(x + w * 0.5, y); x += w; c };
        if plan.extras {
            let mut at = centred(ui, "dock-shuffle", next(size::HIT_L), size::HIT);
            if at.add_enabled_ui(has_queue, |ui| icons::toggle(ui, Icon::Shuffle, if self.queue.shuffle { "Shuffle on" } else { "Shuffle off" }, self.queue.shuffle)).inner.clicked() { self.toggle_shuffle(); }
        }
        if transport(&mut centred(ui, "dock-previous", next(size::HIT_L), size::HIT_L), -1, has_track, self.snapshot.playing).clicked() { self.skip(-1); }
        let c = next(58.);
        if play_button(&mut centred(ui, "dock-play", c, 46.), 46., Color32::WHITE, theme::ink(ctx), self.featured().is_some(), self.snapshot.playing).clicked() { self.play_pause(); }
        if self.loading() { loading_ring(ui, c, 23.); }
        if transport(&mut centred(ui, "dock-next", next(size::HIT_L), size::HIT_L), 1, has_track, self.snapshot.playing).clicked() { self.skip(1); }
        if plan.extras { self.repeat_button(&mut centred(ui, "dock-repeat", next(size::HIT_L), size::HIT), has_queue); }
        // The tools at the far end.
        x = right - DOCK_TOOLS;
        let mut next = || { let c = Pos2::new(x + 19., y); x += 38.; c };
        self.volume_button(&mut centred(ui, "dock-volume", next(), size::HIT));
        self.queue_button(&mut centred(ui, "dock-queue", next(), size::HIT), has_queue);
        self.player_menu(ctx, &mut centred(ui, "dock-more", next(), size::HIT));
    }

    pub(crate) fn repeat_button(&mut self, ui: &mut egui::Ui, on: bool) {
        if ui.add_enabled_ui(on, |ui| icons::toggle(ui, if self.queue.repeat == queue::Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, self.queue.repeat.label(), self.queue.repeat != queue::Repeat::Off)).inner.clicked() { self.next_repeat(); }
    }
    pub(crate) fn queue_button(&mut self, ui: &mut egui::Ui, on: bool) {
        if ui.add_enabled_ui(on || self.queue_open, |ui| icons::toggle(ui, Icon::Queue, "Queue", self.queue_open)).inner.clicked() { self.queue_open = !self.queue_open; }
    }

    /// The volume: its button opens a slider, and the wheel over it turns it up or down.
    pub(crate) fn volume_button(&mut self, ui: &mut egui::Ui) {
        let percent = crate::audio::volume_percent(self.snapshot.volume) as f32;
        let icon = if percent < 0.5 { Icon::Muted } else if percent < 50. { Icon::VolumeLow } else { Icon::Volume };
        let button = icons::button(ui, icon, &format!("Volume {percent:.0}%"));
        if button.contains_pointer() {
            let turned = self.wheel.notches;
            if turned != 0. { self.set_volume_percent((percent + turned * 4.).clamp(0., 100.)); }
        }
        egui::Popup::menu(&button).align(egui::RectAlign::TOP).gap(space::XL).width(280.).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(280.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                if icons::button(ui, icon, if percent < 0.5 { "Unmute (Ctrl+0)" } else { "Mute (Ctrl+0)" }).clicked() { self.toggle_mute(); }
                let mut volume = percent;
                if buttons::bar_slider(ui, egui::Id::new("dock-volume-bar"), &mut volume, 0.0..=100.0, 184., "Volume").changed() { self.set_volume_percent(volume.round()); }
                let (r, _) = ui.allocate_exact_size(Vec2::new(44., size::HIT), egui::Sense::hover());
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, format!("{percent:.0}%"), font(Type::Label), color::TEXT_2);
            });
        });
    }

    /// What can be done with the song that is playing, the sleep timer and the mini player.
    /// While the timer runs, the button is a moon.
    pub(crate) fn player_menu(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let track = self.snapshot.current.clone();
        let left = self.sleep.map(|s| match s {
            Sleep::At(at) => { let m = at.saturating_duration_since(std::time::Instant::now()).as_secs().div_ceil(60).max(1); format!("Pausing in {m} min") }
            Sleep::EndOfSong => "Pausing after this song".into(),
        });
        let button = if let Some(left) = &left { icons::toggle(ui, Icon::Timer, &format!("{left} · more actions"), true) } else { icons::button(ui, Icon::More, "More actions") };
        egui::Popup::menu(&button).align(egui::RectAlign::TOP_END).gap(space::XL).show(|ui| {
            let mut chosen = None;
            if let Some(track) = &track {
                let menu = self.menu_for(track);
                let before = ui.cursor().top();
                super::lists::row_menu(ui, &mut chosen, super::lists::Menu { playing: true, ..menu });
                if ui.cursor().top() > before + 1. { buttons::menu_separator(ui); }
            }
            if buttons::menu_item(ui, Some(Icon::Mini), "Mini player (Ctrl+M)").clicked() { ui.close(); self.toggle_mini(ctx); }
            #[cfg(feature = "desktop")]
            if buttons::menu_item(ui, Some(Icon::Lyrics), "Sing and practice…").clicked() { ui.close(); self.practice = true; }
            #[cfg(feature = "desktop")]
            if buttons::menu_item(ui, Some(Icon::Together), if self.together.room.is_some() { "Listening together…" } else { "Listen together…" }).clicked() { ui.close(); self.together.open = true; }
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
            #[cfg(feature = "desktop")]
            if buttons::menu_item(ui, Some(Icon::Timer), &if self.alarm.on { format!("Waking you at {}…", self.alarm.label()) } else { "Wake me with music…".into() }).clicked() { ui.close(); self.timers = true; }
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
        #[cfg(feature = "desktop")]
        if self.following() { let on = !self.room_plays(); self.asks(crate::together::Ask::Play(on)); return; }
        let refused = self.snapshot.current.clone().filter(|t| !self.snapshot.playing && !self.allowed(t));
        if let Some(track) = refused { return self.refuse(&track); }
        if self.snapshot.current.is_some() {
            #[cfg(feature = "desktop")] native::toggle();
        } else if let Some(t) = self.featured() { self.play_selection(t); }
    }

    /// The bar that shows the place in the song, and moves it. While its handle is dragged only
    /// that and the time follow; the song goes there when it is let go. Over the place pointed at, a
    /// bubble whose foot is at `times` says which time that is.
    pub(crate) fn seek_bar(&mut self, ui: &mut egui::Ui, width: f32, times: Option<f32>) {
        let duration = if self.snapshot.current.is_some() { self.snapshot.duration } else { 0. };
        let mut place = if duration > 0. { self.seeking.unwrap_or(self.position()) as f32 } else { 0. };
        let bar = ui.add_enabled_ui(duration > 0., |ui| buttons::bar_slider(ui, egui::Id::new("seek-bar"), &mut place, 0.0..=duration.max(1.) as f32, width, "Seek")).inner;
        #[cfg(feature = "desktop")]
        if let (Some(from), true) = (self.looped.from, duration > 0.) {
            // The part that is repeated, under the bar.
            let x = |t: f64| bar.rect.left() + 4. + (t / duration).clamp(0., 1.) as f32 * (bar.rect.width() - 8.);
            let y = bar.rect.center().y + 7.;
            let to = self.looped.to.unwrap_or(from);
            ui.painter().line_segment([Pos2::new(x(from), y), Pos2::new(x(to).max(x(from) + 2.), y)], egui::Stroke::new(2_f32, theme::accent(ui.ctx())));
        }
        if bar.changed() { self.seeking = Some(place as f64); }
        if let Some(foot) = times.filter(|_| duration > 0.) {
            let ends = bar.rect.shrink2(Vec2::new(4., 0.)).x_range();
            let at = bar.hover_pos().or(bar.interact_pointer_pos()).map_or(ends.min + (place as f64 / duration) as f32 * ends.span(), |p| p.x).clamp(ends.min, ends.max);
            // It goes away where it was.
            let kept = bar.id.with("bubble-at");
            let at = if bar.hovered() || bar.dragged() { ui.data_mut(|d| d.insert_temp(kept, at)); at } else { ui.data(|d| d.get_temp(kept)).unwrap_or(at) };
            buttons::bubble(ui, &bar, at, foot, &crate::fmt(((at - ends.min) / ends.span().max(1.)) as f64 * duration));
        }
        if !bar.dragged() { if let Some(to) = self.seeking.take() { self.seek(to); } }
    }

    /// Account avatar at the end of the toolbar; opens the account menu.
    pub(crate) fn account_button(&mut self, ui: &mut egui::Ui) {
        let (r, response) = ui.allocate_exact_size(Vec2::splat(size::HIT), egui::Sense::click());
        let connected = self.snapshot.connected;
        let name = if connected && !self.home_profile.is_empty() { self.home_profile.clone() } else if connected { "Your account".into() } else { "Sign in".into() };
        buttons::glass_surface(ui, r, &response, false, size::HIT * 0.5);
        if connected {
            buttons::avatar(ui.painter(), r.center(), 28., &name, theme::accent(ui.ctx()));
        } else {
            ui.painter().circle_filled(r.center(), 14., color::SPOT);
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(size::ICON_S)), Icon::Music, color::TEXT_2);
        }
        if connected && !self.home_error.is_empty() {
            ui.painter().circle_filled(r.right_top() + Vec2::new(-6., 6.), 4., color::DANGER);
        }
        let status = if !connected { "Not connected" } else if self.home_error.is_empty() { "Signed in" } else { "Needs reconnecting" };
        let label = format!("Account: {name}, {status}");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("{name} · {status}"));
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

    /// Opens one of the app's places.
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
            if self.featured_art(ui, &track, side, radius::L).tip("Open Now Playing").clicked() { self.open_full_player(ctx); }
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

    /// Who a song is by, and how good it sounds if it is a lossless file.
    pub(crate) fn credit(&self, track: &Track) -> String {
        let audio = &self.snapshot.audio;
        let quality = audio.quality.label().filter(|_| audio.quality.lossless && audio.loaded_track == track.id);
        quality.map_or_else(|| presentation::artist(track), |q| format!("{}  ·  {q}", presentation::artist(track)))
    }

    /// Where a Spotify song comes from, or what one of the person's own files holds: how good it sounds.
    pub(crate) fn spotify_line(&self, ui: &mut egui::Ui, track: &Track) {
        if !track.is_spotify() {
            if let Some(says) = Some(&self.snapshot.audio).filter(|a| a.loaded_track == track.id).and_then(|a| a.quality.label()) {
                ui.add_space(space::XXS);
                ui.add(egui::Label::new(text(says, Type::Caption)).truncate().selectable(false));
            }
            return;
        }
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
            tip.tip("Saved on this computer");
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
pub(crate) fn loading_ring(ui: &egui::Ui, centre: Pos2, button: f32) {
    let turn = ui.input(|i| i.time) * 1.1 % 1. * std::f64::consts::TAU;
    let radius = button + 4.;
    let points = (0..=24).map(|i| centre + Vec2::angled((turn + i as f64 / 24. * 1.6) as f32) * radius).collect();
    ui.painter().add(egui::Shape::line(points, egui::Stroke::new(2_f32, theme::accent(ui.ctx()))));
    ui.ctx().request_repaint();
}

/// A round Play button of any size and colour; its sign turns into the other one.
pub(crate) fn play_button(ui: &mut egui::Ui, side: f32, fill: Color32, ink: Color32, enabled: bool, playing: bool) -> egui::Response {
    let (r, response) = ui.add_enabled_ui(enabled, |ui| ui.allocate_exact_size(Vec2::splat(side), egui::Sense::click())).inner;
    let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), enabled && response.hovered(), ui.style().animation_time * 1.5);
    let down = ui.ctx().animate_bool_with_time(response.id.with("press"), enabled && response.is_pointer_button_down_on(), ui.style().animation_time);
    let radius = side * 0.5 * (1. + 0.05 * hover - 0.09 * down);
    let c = r.center();
    let change = icons::Change::of(ui.ctx(), response.id, playing);
    if enabled { change.ring(ui.painter(), c, side * 0.5, fill); }
    ui.painter().circle_filled(c, radius, if enabled { fill } else { Color32::from_white_alpha(40) });
    change.paint(ui.painter(), c, (side * 0.42 * (1. - 0.06 * down)).round(), if enabled { ink } else { color::TEXT_DISABLED });
    if enabled && response.has_focus() { ui.painter().circle_stroke(c, side * 0.5 + theme::FOCUS_GAP + 1., egui::Stroke::new(theme::FOCUS_WIDTH, color::FOCUS)); }
    let label = if playing { "Pause (Space)" } else { "Play (Space)" };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    response.tip(label)
}

/// Previous / play-pause / next transport buttons.
pub(crate) fn transport(ui: &mut egui::Ui, kind: i32, enabled: bool, playing: bool) -> egui::Response {
    if kind == 0 { let ink = theme::ink(ui.ctx()); return play_button(ui, size::PLAY, Color32::WHITE, ink, enabled, playing); }
    let (r, response) = ui.add_enabled_ui(enabled, |ui| ui.allocate_exact_size(Vec2::splat(size::HIT_L), egui::Sense::click())).inner;
    let enabled = enabled && ui.is_enabled();
    let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), enabled && response.hovered(), ui.style().animation_time);
    let label = if kind < 0 { "Previous" } else { "Next" };
    buttons::glass_surface(ui, r, &response, false, size::HIT_L * 0.5);
    let tint = if enabled { icons::lerp(color::TEXT_2, color::TEXT, hover) } else { color::TEXT_DISABLED };
    // The sign moves on the way it leads when it is pressed, and comes back.
    let pushed = ui.ctx().animate_bool_with_time(response.id.with("push"), response.is_pointer_button_down_on(), ui.style().animation_time * 1.5);
    icons::paint(ui.painter(), Rect::from_center_size(r.center() + Vec2::new(4. * pushed * kind as f32, 0.), Vec2::splat(16.)), if kind < 0 { Icon::Previous } else { Icon::Next }, tint);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    response.tip(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    const WINDOWS: [(f32, f32); 6] = [(900., 520.), (1040., 700.), (1280., 800.), (1366., 768.), (1920., 1080.), (2560., 1440.)];
    #[test]
    fn everything_that_floats_stays_inside_the_window_and_apart() {
        for (w, h) in WINDOWS {
            for look in Look::ALL {
                for rail in [false, true] {
                    for player in [0., 0.5, 1.] {
                        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
                        let s = shell_layout(screen, look, rail, player);
                        for r in [s.head, s.dock] { assert!(s.page.contains_rect(r), "{look:?} {w}×{h} rail {rail}: {r:?} outside {:?}", s.page); }
                        assert!(s.dock.top() - s.head.bottom() > 300., "{look:?} {w}×{h}: room for the page");
                        if rail { assert!(s.page.right() <= s.rail.left() && s.rail.right() <= w); } else { assert_eq!(s.page, screen); }
                    }
                }
            }
        }
    }
    #[test]
    fn the_dock_holds_menu_and_player_at_every_width() {
        for room in (560..2600).step_by(7) {
            for nav in [0, PLACES.len()] {
                let plan = dock_plan(room as f32, nav, true);
                assert!(plan.width <= room as f32 && plan.cell >= size::HIT && plan.title >= 40., "{room}: {plan:?}");
            }
        }
        // The smallest window still has room for a title that says something.
        assert!(dock_plan(900. - 32., PLACES.len(), true).title >= 80., "{:?}", dock_plan(868., PLACES.len(), true));
        assert!(dock_plan(1400., PLACES.len(), true).extras);
    }
    #[test]
    fn greets_by_the_hour() {
        assert_eq!([greeting(7), greeting(13), greeting(19), greeting(2)], ["Good morning", "Good afternoon", "Good evening", "Good evening"]);
    }
}
