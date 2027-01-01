//! Finding music: the list under the search field and the page with what was found, over YouTube
//! Music, Spotify and the music on this computer.
use crate::buttons::{self, Kind, Tip};
use crate::find::{self, Place, Search};
use crate::icons::{self, Icon};
use crate::matching::Wanted;
use crate::model::{HomeShelf, Kind as SearchKind, Track};
use crate::suggestions::Item;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{lyrics, nav, presentation, spotify, Message, SkewPlay};
use super::{foryou::News, home::CardAction, page_header};
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};
use std::{collections::HashSet, time::Instant};

/// The layer of the list under the search field.
pub(super) const SUGGESTIONS: &str = "search-suggestions";

fn searches_file() -> std::path::PathBuf { crate::native::data_dir().join("searches.json") }
/// The words searched for lately.
pub(crate) fn searches() -> Vec<String> {
    if crate::saver::on() || crate::trace::flag("--render-preview") { return Vec::new(); }
    std::fs::read(searches_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
/// What something is, for a list that holds all kinds.
fn what(track: &Track) -> String {
    let by = presentation::artist(track);
    let kind = match track.id.strip_prefix("browse:") {
        None => "Song",
        Some(id) if artist(id) => return "Artist".into(),
        Some(id) if id.starts_with("MPRE") || id.starts_with("spotify:album:") => "Album",
        Some(_) => "Playlist",
    };
    // Some services say the kind themselves.
    if by.is_empty() { kind.into() } else if by.to_lowercase().starts_with(&kind.to_lowercase()) || ["Single", "EP"].iter().any(|k| by.starts_with(k)) { by } else { format!("{kind} · {by}") }
}
fn artist(id: &str) -> bool { let id = id.trim_start_matches("browse:"); id.starts_with("UC") || id.starts_with("spotify:artist:") }

impl SkewPlay {
    /// Offers what fits the words in the field.
    pub(crate) fn suggest(&mut self) {
        let beside = self.beside_spotify();
        let wanted = Wanted::new(&self.query, true);
        // One or two letters fit half of everything.
        let local = if wanted.whole().chars().count() < 2 { Vec::new() } else {
            let taste = &self.ours.taste;
            self.ours.index.find(&wanted, 12, |t| taste.liking(t)).into_iter().filter(|(t, fit)| *fit >= 0.6 && self.allowed(t) && (!beside || t.is_spotify()) && (!t.is_spotify() || spotify::auth::signed_in())).map(|(t, _)| t).take(4).collect()
        };
        self.suggestions.edit(&self.query, beside, local, Instant::now());
    }
    pub(crate) fn ask_suggestions(&mut self) {
        let online = !self.alone() && (!self.beside_spotify() || spotify::auth::signed_in());
        let Some((generation, query, spotify)) = self.suggestions.request(Instant::now(), online) else { return };
        let (tx, clean) = (self.tx.clone(), self.clean);
        std::thread::spawn(move || {
            let found = if spotify {
                spotify::web::search_all(&query).map(|[songs, albums, artists, _]| {
                    let things = songs.into_iter().take(3).chain(artists.into_iter().take(1)).chain(albums.into_iter().take(1)).collect::<Vec<_>>();
                    let mut words: Vec<String> = Vec::new();
                    for t in &things { let w = lyrics::clean(t).0.to_lowercase(); if !words.contains(&w) { words.push(w); } }
                    (words, things)
                })
            } else { crate::music::suggestions(&query) };
            let _ = tx.send(Message::Suggestions(generation, found.map(|(w, mut t)| { t.retain(|t| !(clean && t.explicit)); (w, t) })));
        });
    }
    fn remember_search(&mut self, words: &str) {
        self.suggestions.remember(words);
        self.keep_searches();
    }
    fn keep_searches(&self) {
        if self.alone() { return; }
        if let Ok(bytes) = serde_json::to_vec(self.suggestions.recent()) { let _ = crate::store::write(&searches_file(), &bytes); }
    }
    /// Searches for the words offered, or plays or opens what was offered.
    pub(crate) fn take_suggestion(&mut self, item: Item) {
        match item {
            Item::Words { text, .. } => { self.query = text; self.search(); }
            Item::Thing(track) => {
                self.remember_search(&lyrics::clean(&track).0);
                if track.is_collection() { self.open_collection(track); } else if self.asks_song(&track) { } else if self.allowed(&track) {
                    // On its own, and then on with songs like it.
                    self.queue.seed(vec![track.clone()], &track);
                    (self.auto_started, self.failures) = (false, 0);
                    self.start(track);
                } else { self.refuse(&track); }
                self.query = if self.nav.view.page == "search" { self.nav.view.query.clone() } else { String::new() };
            }
        }
    }

    pub(crate) fn search(&mut self) {
        self.query = self.query.trim().to_owned();
        if self.query.is_empty() { return; }
        let words = self.query.clone();
        self.remember_search(&words);
        // What is looked for, and where, stays as it was picked while the words change.
        let (kind, place) = if self.nav.view.page == "search" { (Some(self.nav.view.kind).filter(|_| !self.nav.view.search.every && !self.nav.view.query.is_empty()), self.nav.view.search.place) }
            else { (None, if self.beside_spotify() && spotify::auth::signed_in() { Place::Spotify } else { Place::Everywhere }) };
        // A search from the empty search page takes its place; any other adds a Back step.
        let empty = self.nav.view.page == "search" && self.nav.view.tracks.is_empty();
        self.search_in(kind, place, empty);
    }
    /// Looks for the words in the search field: for one kind, or for all of them.
    pub(crate) fn search_in(&mut self, kind: Option<SearchKind>, place: Place, replace: bool) {
        let q = self.query.clone();
        self.error.clear();
        self.index_songs();
        let own = self.own_songs(&q, kind, place);
        let places: Vec<Place> = match place { Place::Everywhere => [Place::YouTube, Place::Spotify].into_iter().filter(|p| *p == Place::YouTube || spotify::auth::signed_in()).collect(), Place::Files => Vec::new(), one => vec![one] };
        let search = Search::new(place, kind.is_none(), if self.alone() { Vec::new() } else { places.clone() }, own, Instant::now());
        let view = nav::View { query: q.clone(), kind: kind.unwrap_or_default(), loading: true, search, ..nav::View::page("search") };
        let id = if replace { self.nav.replace(view) } else { self.nav.open(view) };
        self.page_changed();
        if !self.alone() {
            for place in places {
                let (tx, q) = (self.tx.clone(), q.clone());
                std::thread::spawn(move || { let part = find::ask(place, &q, kind); let _ = tx.send(Message::Ours(News::Found(id, place, part))); });
            }
        }
        self.settle(id);
    }
    /// What the person has or knows already.
    fn own_songs(&self, query: &str, kind: Option<SearchKind>, place: Place) -> find::Part {
        let mut part = find::Part { place: Place::Files, ..Default::default() };
        if !matches!(place, Place::Everywhere | Place::Files) || kind.is_some_and(|k| k != SearchKind::Songs) { return part; }
        let taste = &self.ours.taste;
        let here = |t: &Track| t.id.starts_with("file:") || self.saved(&t.id);
        let (most, least) = if place == Place::Files { (usize::MAX, 0.5) } else { (60, 0.75) };
        part.songs = self.ours.index.find(&Wanted::new(query, true), most, |t| taste.liking(t)).into_iter().filter(|(t, fit)| *fit >= least && !t.is_collection() && !t.is_spotify() && (place == Place::Everywhere || here(t))).map(|(t, _)| t).take(if place == Place::Files { 300 } else { 8 }).collect();
        part
    }
    pub(crate) fn found(&mut self, id: u64, place: Place, part: Result<find::Part, String>) {
        let Some(view) = self.nav.find(id) else { return };
        view.search.answer(place, part, Instant::now());
        self.settle(id);
    }
    /// Shows what has come for a search, once there is enough of it.
    fn settle(&mut self, id: u64) {
        let (clean, taste, shown) = (self.clean, self.ours.taste.clone(), self.nav.view.id == id);
        let Some(view) = self.nav.find(id) else { return };
        let first = view.search.found.is_none();
        if !view.search.settle(&view.query, &taste, clean, Instant::now()) { return; }
        view.loading = !view.search.waiting.is_empty();
        let found = view.search.found.as_ref().expect("settled");
        let mut list = if view.search.every { found.songs.clone() } else { match view.kind { SearchKind::Songs => &found.songs, SearchKind::Albums => &found.albums, SearchKind::Artists => &found.artists, SearchKind::Playlists => &found.playlists }.clone() };
        // What was scrolled to already stays.
        let have: HashSet<&String> = list.iter().map(|t| &t.id).collect();
        let further: Vec<Track> = view.tracks.iter().filter(|t| !have.contains(&t.id)).cloned().collect();
        list.extend(further);
        if view.search.every {
            view.shelves = [("Albums", &found.albums), ("Artists", &found.artists), ("Playlists", &found.playlists)].into_iter().filter(|(_, l)| !l.is_empty()).map(|(t, l)| HomeShelf { title: t.into(), tracks: l.clone() }).collect();
        } else if first { view.more = found.more.clone(); }
        let trouble = (found.is_empty() && view.search.waiting.is_empty()).then(|| found.missing.first().map(|m| m.1.clone())).flatten();
        view.set_tracks(list);
        if shown {
            if let Some(why) = trouble { self.error = why; }
            if first && !self.alone() && !self.snapshot.playing { crate::native::warm(self.nav.view.songs().iter().take(4).cloned().collect()); }
        }
    }
    pub(crate) fn preview_found(&mut self, parts: Vec<find::Part>, fixture: &serde_json::Value) {
        let every = fixture["kind"].is_null();
        self.nav.view.search = Search { every, parts, place: serde_json::from_value(fixture["place"].clone()).unwrap_or_default(), ..Default::default() };
        if let Some(why) = fixture["missing"].as_str() { self.nav.view.search.answer(Place::Spotify, Err(why.into()), Instant::now()); }
        self.settle(self.nav.view.id);
    }

    /// Where else a song is, for the small marks beside it: its own place first.
    fn places(&self, track: &Track) -> Vec<(Place, Track)> {
        let Some(found) = self.nav.view.search.found.as_ref().filter(|_| self.nav.view.search.place == Place::Everywhere) else { return Vec::new() };
        let here = |t: &Track| if self.snapshot.jobs.iter().any(|j| j.track.id == t.id && j.playable()) { Place::Files } else { Place::of(t) };
        let mut all = vec![(here(track), track.clone())];
        for t in found.also.get(&track.id).into_iter().flatten() { let at = here(t); if !all.iter().any(|(p, _)| *p == at) { all.push((at, t.clone())); } }
        all
    }
    /// "also on Spotify", for a row of a longer list.
    pub(crate) fn elsewhere(&self, track: &Track) -> Option<String> {
        if self.nav.view.page != "search" { return None; }
        let all = self.places(track);
        let names: Vec<_> = all.iter().enumerate().filter(|(i, (p, _))| *i > 0 || *p != Place::YouTube).map(|(_, (p, _))| p.name()).collect();
        (!names.is_empty()).then(|| names.join(", "))
    }

    pub(crate) fn search_page(&mut self, ui: &mut egui::Ui) {
        if let Some(wait) = self.nav.view.search.due(Instant::now()) {
            if wait.is_zero() { self.settle(self.nav.view.id); } else { ui.ctx().request_repaint_after(wait); }
        }
        // The words searched for, not what is being typed for the next search.
        let words = self.nav.view.query.clone();
        let (place, every, kind) = (self.nav.view.search.place, self.nav.view.search.every, self.nav.view.kind);
        let caption = (!words.is_empty()).then(|| format!("Results for “{words}”"));
        page_header(ui, "Search", caption.as_deref(), self.nav.view.loading);
        if words.is_empty() { self.search_start(ui); return; }
        let now = (!every).then_some(kind);
        let mut wanted = (now, place);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if place != Place::Files {
                if buttons::chip(ui, "All", every).clicked() { wanted.0 = None; }
                for k in SearchKind::ALL { if buttons::chip(ui, k.label(), now == Some(k)).clicked() { wanted.0 = Some(k); } }
            }
            let more = spotify::auth::signed_in() || place != Place::Everywhere || !self.snapshot.jobs.is_empty() || self.nav.view.search.parts.iter().any(|p| p.place != Place::YouTube);
            if more { ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let open = buttons::pill(ui, Some(Icon::ChevronDown), place.name(), Kind::Ghost, Vec2::new(0., size::HIT)).tip("Where to look");
                egui::Popup::menu(&open).align(egui::RectAlign::BOTTOM_END).show(|ui| {
                    ui.set_min_width(190.);
                    for p in [Place::Everywhere, Place::YouTube, Place::Spotify, Place::Files] {
                        if p == Place::Spotify && !spotify::auth::signed_in() && self.preview_fixture.is_none() { continue; }
                        if buttons::menu_row(ui, None, p.name(), if p == place { buttons::Accessory::Selected } else { buttons::Accessory::None }, false).clicked() { wanted.1 = p; ui.close(); }
                    }
                });
            }); }
        });
        ui.add_space(space::S);
        if wanted != (now, place) {
            self.query = words;
            self.search_in(wanted.0, wanted.1, true);
            return;
        }
        let Some(found) = self.nav.view.search.found.clone().map(|f| (f.best, f.meant, f.missing, f.songs.is_empty() && f.albums.is_empty() && f.artists.is_empty() && f.playlists.is_empty())) else {
            ui.add_space(space::S);
            if every { top_skeleton(ui, self.live); } else if kind == SearchKind::Songs { super::lists::list_skeleton(ui, self.live, 8); } else { super::home::skeleton_shelves(ui, self.live, 2); }
            return;
        };
        let (best, meant, missing, nothing) = found;
        let meant = meant.filter(|m| m.to_lowercase() != words.to_lowercase());
        let silent = missing.first().filter(|_| !nothing);
        if meant.is_some() || silent.is_some() {
            let (mut go, mut again) = (false, false);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                if let Some(meant) = &meant {
                    ui.label(text("Did you mean", Type::Label));
                    go = words_pill(ui, meant).clicked();
                    ui.add_space(space::L);
                }
                if let Some((place, why)) = silent {
                    ui.label(text(format!("{} didn't answer.", place.name()), Type::Label)).tip(why.as_str());
                    again = buttons::link(ui, "Try again").clicked();
                }
            });
            if let Some(meant) = meant.filter(|_| go) { self.query = meant; self.search(); return; }
            if again { self.query = words; self.search_in(now, place, true); return; }
        }
        ui.add_space(space::S);
        if nothing {
            if self.nav.view.loading { top_skeleton(ui, self.live); return; }
            ui.add_space(space::XXXL);
            let (title, body) = if !missing.is_empty() { ("The search didn't go through".to_owned(), "Check your connection, then search again.".to_owned()) }
                else if place == Place::Files { ("Nothing on this PC".into(), "No song in your folders or downloads fits these words. Look everywhere with the button at the right.".into()) }
                else { (format!("Nothing found for “{words}”"), "Try fewer words, or only the artist's name.".into()) };
            super::shell::empty_note(ui, Icon::Search, &title, &body);
            return;
        }
        if every && place != Place::Files { self.all_found(ui, best); return; }
        if self.nav.view.tracks.is_empty() {
            ui.add_space(space::XXXL);
            super::shell::empty_note(ui, Icon::Search, &format!("No {} found", kind.label().to_lowercase()), "Look for something else with the buttons above.");
            return;
        }
        self.view_tracks(ui);
        if self.nav.view.more.is_some() {
            ui.add_space(space::L);
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::HIT), egui::Sense::hover());
            if self.nav.view.loading_more { ui.put(Rect::from_center_size(r.center(), Vec2::splat(18.)), egui::Spinner::new().size(18.).color(color::TEXT_3)); }
            // Asked for a screen ahead, so scrolling rarely has to wait.
            if r.top() < ui.clip_rect().bottom() + ui.clip_rect().height() { self.search_more(); }
        }
    }

    /// Before anything is searched for: what was searched for lately.
    fn search_start(&mut self, ui: &mut egui::Ui) {
        let recent = self.suggestions.recent().to_vec();
        if recent.is_empty() {
            ui.add_space(space::XXXL);
            super::shell::empty_note(ui, Icon::Search, "Find your next favourite song", "Search for songs, artists, albums and playlists from the field above. Press Ctrl K from anywhere.");
            return;
        }
        ui.add_space(space::M);
        ui.label(text("Searched lately", Type::Title));
        ui.add_space(space::S);
        let mut go = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(space::S);
            for words in recent.iter().take(16) { if words_pill(ui, words).clicked() { go = Some(words.clone()); } }
        });
        ui.add_space(space::M);
        if buttons::link(ui, "Clear").clicked() { self.suggestions.forget(None); self.keep_searches(); }
        if let Some(words) = go { self.query = words; self.search(); }
    }

    /// The most likely one large, the best songs beside it, then rows of everything else.
    fn all_found(&mut self, ui: &mut egui::Ui, best: Option<Track>) {
        let mut chosen = None;
        let mut all = false;
        let width = ui.available_width();
        let songs = self.nav.view.songs();
        // It has the large card; once is enough.
        let rows: Vec<&Track> = songs.iter().filter(|t| best.as_ref().is_none_or(|b| b.id != t.id)).collect();
        let wide = width >= 780. && !rows.is_empty();
        let gap = (width * 0.022).clamp(18., 32.);
        const HEAD: f32 = size::HIT + space::S;
        const ROW: f32 = 58.;
        let shown = rows.len().min(5);
        if let Some(best) = &best {
            let tall = if wide { HEAD + (shown.max(4) as f32) * ROW } else { HEAD + 190. };
            let (whole, _) = ui.allocate_exact_size(Vec2::new(width, tall), egui::Sense::hover());
            let left = Rect::from_min_size(whole.min, Vec2::new(if wide { (width * 0.36).clamp(300., 440.) } else { width }, tall));
            theme::paint_line(ui.painter(), Pos2::new(left.left(), left.top() + size::HIT * 0.5), egui::Align2::LEFT_CENTER, "Top result", font(Type::Title), color::TEXT, left.width());
            if let Some(action) = self.best_card(ui, Rect::from_min_max(Pos2::new(left.left(), left.top() + HEAD), left.max), best) { chosen = Some(action); }
            if wide {
                let right = Rect::from_min_max(Pos2::new(left.right() + gap, whole.top()), whole.max);
                let mut at = ui.new_child(egui::UiBuilder::new().id_salt("found-songs").max_rect(right));
                if let Some(c) = self.found_songs(&mut at, &rows[..shown], songs.len() > shown + 1, &mut all) { chosen = Some(c); }
            }
        }
        if (!wide || best.is_none()) && !rows.is_empty() {
            if best.is_some() { ui.add_space(space::SECTION); }
            if let Some(c) = self.found_songs(ui, &rows[..shown], songs.len() > shown + 1, &mut all) { chosen = Some(c); }
        }
        if all { self.query = self.nav.view.query.clone(); self.search_in(Some(SearchKind::Songs), self.nav.view.search.place, false); return; }
        if let Some((action, track)) = chosen { self.row_action(action, track); return; }
        // The kind itself goes on further than its row does.
        if let Some(kind) = self.found_shelves(ui) { self.query = self.nav.view.query.clone(); self.search_in(Some(kind), self.nav.view.search.place, false); }
    }
    fn found_shelves(&mut self, ui: &mut egui::Ui) -> Option<SearchKind> {
        let title = self.found_rows(ui)?;
        SearchKind::ALL.into_iter().find(|k| k.label() == title)
    }

    /// The best songs as rows, with their places.
    fn found_songs(&self, ui: &mut egui::Ui, rows: &[&Track], more: bool, all: &mut bool) -> Option<(CardAction, Track)> {
        let mut chosen = None;
        ui.spacing_mut().item_spacing.y = 0.;
        ui.horizontal(|ui| {
            ui.set_height(size::HIT);
            ui.label(text("Songs", Type::Title));
            if more { ui.with_layout(Layout::right_to_left(Align::Center), |ui| if buttons::link(ui, "Show all").clicked() { *all = true; }); }
        });
        ui.add_space(space::S);
        for track in rows {
            let places = self.places(track);
            let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.), egui::Sense::click());
            super::hover_hint(ui, response.hovered(), track);
            let active = self.snapshot.current.as_ref().is_some_and(|c| c.id == track.id);
            let over = ui.rect_contains_pointer(r);
            buttons::surface(ui, r, &response, active, radius::M);
            let cover = Rect::from_min_size(Pos2::new(r.left() + 8., r.center().y - 22.), Vec2::splat(44.));
            ui.painter().rect_filled(cover, radius::S, color::SKELETON);
            Self::cover(track, cover.size()).corner_radius(radius::S).paint_at(ui, cover);
            if active || over {
                ui.painter().rect_filled(cover, radius::S, Color32::from_black_alpha(130));
                if active && !over { buttons::equalizer(ui.painter(), Rect::from_center_size(cover.center(), Vec2::new(12., 11.)), Color32::WHITE, ui.input(|i| i.time), self.snapshot.playing && self.live); }
                else { icons::Change::of(ui.ctx(), response.id, active && self.snapshot.playing).paint(ui.painter(), cover.center(), 14., Color32::WHITE); }
            }
            let mut end = r.right() - 10.;
            // The menu takes the place of the time while the pointer is here.
            let spot = Rect::from_center_size(Pos2::new(end - 16., r.center().y), Vec2::splat(size::HIT));
            let more = ui.interact(spot, response.id.with("more"), egui::Sense::click());
            let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&more));
            let menu = self.menu_for(track);
            let mut action = None;
            if over || open { icons::paint(ui.painter(), Rect::from_center_size(spot.center(), Vec2::splat(15.)), Icon::More, if more.hovered() || open { color::TEXT } else { color::TEXT_2 }); }
            else if let Some(time) = presentation::duration(track) { ui.painter().text(Pos2::new(end, r.center().y), egui::Align2::RIGHT_CENTER, time, font(Type::Label), color::TEXT_3); }
            let more = more.tip("More actions").on_hover_cursor(egui::CursorIcon::PointingHand);
            egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| super::lists::row_menu(ui, &mut action, menu));
            egui::Popup::context_menu(&response).show(|ui| super::lists::row_menu(ui, &mut action, menu));
            end -= 48.;
            let several = places.len() > 1 || places.first().is_some_and(|(p, _)| *p != Place::YouTube);
            if several && r.width() > 360. { end -= self.place_marks(ui, Pos2::new(end, r.center().y), &places, response.id, &mut chosen) + space::S; }
            let x = cover.right() + space::M;
            theme::paint_line(ui.painter(), Pos2::new(x, r.center().y - 1.), egui::Align2::LEFT_BOTTOM, &lyrics::clean(track).0, font(Type::BodyStrong), if active { theme::accent(ui.ctx()) } else { color::TEXT }, end - x);
            theme::paint_line(ui.painter(), Pos2::new(x, r.center().y + 2.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Label), color::TEXT_2, end - x);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} — {}", track.title, presentation::artist(track))));
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && action.is_none() && chosen.is_none() { action = Some(CardAction::Open); }
            if let Some(action) = action { chosen = Some((action, (*track).clone())); }
        }
        chosen
    }
    /// Small marks of the places that have a song, ending at `at`. A click plays it from there.
    /// Returns how wide they are.
    fn place_marks(&self, ui: &mut egui::Ui, at: Pos2, places: &[(Place, Track)], id: egui::Id, chosen: &mut Option<(CardAction, Track)>) -> f32 {
        const SIDE: f32 = 26.;
        for (i, (place, track)) in places.iter().enumerate() {
            let r = Rect::from_center_size(Pos2::new(at.x - SIDE * 0.5 - (places.len() - 1 - i) as f32 * (SIDE + 4.), at.y), Vec2::splat(SIDE));
            let response = ui.interact(r, id.with(("place", i)), egui::Sense::click());
            let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
            ui.painter().circle_filled(r.center(), SIDE * 0.5, Color32::from_white_alpha((20. + 24. * hover) as u8));
            let icon = match place { Place::Files => Icon::Folder, Place::Spotify => Icon::Spotify, _ => Icon::Play };
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(if icon == Icon::Play { 10. } else { 13. })), icon, icons::lerp(color::TEXT_2, color::TEXT, hover));
            let response = response.tip(format!("Play from {}", match place { Place::Files => "this PC", p => p.name() })).on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() { *chosen = Some((CardAction::Open, track.clone())); }
        }
        places.len() as f32 * (SIDE + 4.) - 4.
    }

    fn best_card(&self, ui: &mut egui::Ui, r: Rect, track: &Track) -> Option<(CardAction, Track)> {
        let mut action = None;
        let mut from = None;
        let response = ui.interact(r, egui::Id::new(("best", &track.id)), egui::Sense::click());
        super::hover_hint(ui, response.hovered(), track);
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
        let (fill, rim) = theme::card();
        ui.painter().rect_filled(r, 24., fill);
        ui.painter().rect_filled(r, 24., Color32::from_white_alpha((10. * hover) as u8));
        ui.painter().rect_stroke(r, 24., egui::Stroke::new(1_f32, rim), egui::StrokeKind::Inside);
        let pad = 20.;
        let stacked = r.height() > 230.;
        let side = if stacked { (r.height() - 2. * pad - 130.).clamp(96., 170.) } else { r.height() - 2. * pad };
        let cover = Rect::from_min_size(r.min + Vec2::splat(pad), Vec2::splat(side));
        let round = if artist(&track.id) { side * 0.5 } else { 16. };
        theme::art_shadow(ui.painter(), cover, round, 18.);
        ui.painter().rect_filled(cover, round, color::SKELETON);
        Self::cover(track, cover.size()).corner_radius(round).paint_at(ui, cover);
        let (x, width) = if stacked { (r.left() + pad, r.width() - 2. * pad) } else { (cover.right() + 20., r.right() - pad - cover.right() - 20.) };
        let foot = r.bottom() - pad - size::HIT_L;
        let current = self.snapshot.current.as_ref().is_some_and(|t| t.id == track.id);
        let line = if stacked { foot - space::M } else { foot - space::L };
        theme::paint_line(ui.painter(), Pos2::new(x, line), egui::Align2::LEFT_BOTTOM, &what(track), font(Type::Body), color::TEXT_2, width);
        theme::paint_title(ui.painter(), Pos2::new(x, line - 22.), egui::Align2::LEFT_BOTTOM, &lyrics::clean(track).0, 26., if current { theme::accent(ui.ctx()) } else { color::TEXT }, width);
        let mut at = ui.new_child(egui::UiBuilder::new().id_salt("best-buttons").max_rect(Rect::from_min_size(Pos2::new(x, foot), Vec2::new(width, size::HIT_L))).layout(Layout::left_to_right(Align::Center)));
        at.spacing_mut().item_spacing.x = space::S;
        let menu = self.menu_for(track);
        if track.is_collection() {
            if buttons::pill(&mut at, None, "Open", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { action = Some(CardAction::Open); }
        } else {
            let label = if current && self.snapshot.playing { "Pause" } else { "Play" };
            if buttons::pill(&mut at, (label == "Play").then_some(Icon::Play), label, Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { action = Some(CardAction::Open); }
            if menu.online || menu.file { if buttons::pill(&mut at, Some(Icon::Radio), "Radio", Kind::Secondary, Vec2::new(0., size::HIT_L)).tip("Play it, then songs like it without end").clicked() { action = Some(CardAction::Radio); } }
            let more = icons::button(&mut at, Icon::More, "More actions");
            egui::Popup::menu(&more).show(|ui| super::lists::row_menu(ui, &mut action, menu));
            egui::Popup::context_menu(&response).show(|ui| super::lists::row_menu(ui, &mut action, menu));
            let places = self.places(track);
            if places.len() > 1 || places.first().is_some_and(|(p, _)| *p != Place::YouTube) {
                self.place_marks(ui, Pos2::new(r.right() - pad, cover.top() + 13.), &places, response.id, &mut from);
            }
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{}, {}", track.title, what(track))));
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && action.is_none() && from.is_none() { action = Some(CardAction::Open); }
        from.or(action.map(|a| (a, track.clone())))
    }

    /// The list under the search field. Returns what was picked from it.
    pub(crate) fn suggestions_popup(&mut self, ctx: &egui::Context, bounds: Rect) -> Option<Item> {
        if !self.suggestions.open { return None; }
        let mut chosen = None;
        let mut forget: Option<Option<String>> = None;
        let mut fill = None;
        let items = self.suggestions.items.clone();
        let typed = self.query.trim().to_lowercase();
        // Under the field or the bar it is on, with room for a cover and two lines.
        let width = bounds.width().max(420.).min(ctx.content_rect().width() - 2. * space::M);
        let gap = if self.look == super::look::Look::Mosaic { space::S + 12. } else { space::S };
        let at = Pos2::new(bounds.left().min(ctx.content_rect().right() - width - space::M), bounds.bottom() + gap);
        let popup = egui::Area::new(egui::Id::new(SUGGESTIONS)).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            super::overlays::panel_frame(ctx).corner_radius(radius::XL).inner_margin(space::S).show(ui, |ui| {
                ui.set_width(width - 2. * space::S);
                ui.spacing_mut().item_spacing.y = 2.;
                if typed.is_empty() {
                    ui.horizontal(|ui| {
                        ui.set_height(size::HIT);
                        ui.add_space(space::M);
                        ui.label(text(if items.is_empty() { "Type a song, an artist or an album" } else { "Searched lately" }, Type::Label));
                        if !items.is_empty() { ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.add_space(space::S); if buttons::link(ui, "Clear").clicked() { forget = Some(None); } }); }
                    });
                }
                let mut things = false;
                for (index, item) in items.iter().enumerate() {
                    if matches!(item, Item::Thing(_)) && !std::mem::replace(&mut things, true) && index > 0 {
                        let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 9.), egui::Sense::hover());
                        ui.painter().hline(line.x_range().shrink(space::M), line.center().y, egui::Stroke::new(1_f32, color::STROKE));
                    }
                    let tall = if matches!(item, Item::Thing(_)) { 56. } else { size::HIT_L };
                    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), tall), egui::Sense::click());
                    let selected = self.suggestions.selected == Some(index);
                    buttons::surface(ui, r, &response, selected, radius::L);
                    let near = selected || ui.rect_contains_pointer(r);
                    match item {
                        Item::Words { text, recent } => {
                            let (at, tint) = (Pos2::new(r.left() + 24., r.center().y), if near { color::TEXT } else { color::TEXT_3 });
                            if *recent { clock(ui.painter(), at, tint); } else { icons::paint(ui.painter(), Rect::from_center_size(at, Vec2::splat(15.)), Icon::Search, tint); }
                            // What is typed already steps back; the rest stands out.
                            let split = if !typed.is_empty() && text.to_lowercase().starts_with(&typed) { text.char_indices().nth(typed.chars().count()).map_or(text.len(), |(i, _)| i) } else { 0 };
                            let (x, room) = (r.left() + 48., r.width() - 96.);
                            if crate::script::needs(text) { theme::paint_line(ui.painter(), Pos2::new(x, r.center().y), egui::Align2::LEFT_CENTER, text, font(Type::BodyStrong), color::TEXT, room); } else {
                                let mut job = egui::text::LayoutJob::default();
                                for (part, t, c) in [(&text[..split], Type::Body, color::TEXT_2), (&text[split..], Type::BodyStrong, color::TEXT)] { job.append(part, 0., egui::TextFormat { font_id: font(t), color: c, ..Default::default() }); }
                                job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                                let galley = ui.painter().layout_job(job);
                                ui.painter().galley(Pos2::new(x, r.center().y - galley.size().y * 0.5), galley, color::TEXT);
                            }
                            let more = Rect::from_center_size(Pos2::new(r.right() - 22., r.center().y), Vec2::splat(size::HIT));
                            if *recent && (near || typed.is_empty()) {
                                let x = ui.interact(more, response.id.with("forget"), egui::Sense::click());
                                icons::paint(ui.painter(), Rect::from_center_size(more.center(), Vec2::splat(11.)), Icon::Close, if x.hovered() { color::TEXT } else { color::TEXT_3 });
                                if x.tip("Forget this search").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { forget = Some(Some(text.clone())); }
                            } else if near && text.to_lowercase() != typed {
                                let x = ui.interact(more, response.id.with("fill"), egui::Sense::click());
                                icons::paint(ui.painter(), Rect::from_center_size(more.center(), Vec2::splat(13.)), Icon::Edit, if x.hovered() { color::TEXT } else { color::TEXT_3 });
                                if x.tip("Put it in the field to go on typing").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { fill = Some(text.clone()); }
                            }
                            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Search for {text}")));
                        }
                        Item::Thing(track) => {
                            let cover = Rect::from_min_size(Pos2::new(r.left() + 8., r.center().y - 21.), Vec2::splat(42.));
                            let round = if artist(&track.id) { 21. } else { radius::S };
                            ui.painter().rect_filled(cover, round, color::SKELETON);
                            Self::cover(track, cover.size()).corner_radius(round).paint_at(ui, cover);
                            let (x, end) = (cover.right() + space::M, r.right() - 46.);
                            theme::paint_line(ui.painter(), Pos2::new(x, r.center().y - 1.), egui::Align2::LEFT_BOTTOM, &lyrics::clean(track).0, font(Type::BodyStrong), color::TEXT, end - x);
                            theme::paint_line(ui.painter(), Pos2::new(x, r.center().y + 2.), egui::Align2::LEFT_TOP, &what(track), font(Type::Label), color::TEXT_2, end - x);
                            let icon = if track.is_collection() { Icon::Forward } else { Icon::Play };
                            if near { icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.right() - 24., r.center().y), Vec2::splat(14.)), icon, color::TEXT); }
                            else if let Some(icon) = match Place::of(track) { Place::Files => Some(Icon::Folder), Place::Spotify => Some(Icon::Spotify), _ => None } { icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.right() - 24., r.center().y), Vec2::splat(13.)), icon, color::TEXT_3); }
                            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{}, {}", track.title, what(track))));
                        }
                    }
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && forget.is_none() && fill.is_none() { chosen = Some(item.clone()); }
                }
            });
        });
        let field = egui::Id::new("music-search");
        if let Some(words) = forget { self.suggestions.forget(words.as_deref()); self.keep_searches(); ctx.memory_mut(|m| m.request_focus(field)); }
        if let Some(words) = fill {
            self.query = format!("{words} ");
            self.suggest();
            // The cursor goes to the end, where the typing goes on.
            let mut state = egui::text_edit::TextEditState::load(ctx, field).unwrap_or_default();
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(self.query.chars().count()))));
            state.store(ctx, field);
            ctx.memory_mut(|m| m.request_focus(field));
        }
        if ctx.input(|i| i.pointer.any_pressed()) && ctx.pointer_hover_pos().is_some_and(|p| !bounds.contains(p) && !popup.response.rect.contains(p)) { self.suggestions.open = false; }
        chosen
    }
}

/// Paints the words in a field, its cursor and what is selected of them.
pub(super) fn shaped_words(ui: &egui::Ui, r: Rect, words: &str, id: egui::Id) {
    let painter = ui.painter().with_clip_rect(r.expand2(Vec2::new(2., 4.)).intersect(ui.clip_rect()));
    let size = font(Type::Body);
    let whole = crate::script::Laid::new(&painter, words, &size, f32::INFINITY);
    let wide = whole.size().x;
    let range = ui.memory(|m| m.has_focus(id)).then(|| egui::text_edit::TextEditState::load(ui.ctx(), id)).flatten().and_then(|s| s.cursor.char_range());
    let along = |letters: usize| {
        let before: String = words.chars().take(letters).collect();
        let w = if before.is_empty() { 0. } else { crate::script::Laid::new(&painter, &before, &size, f32::INFINITY).size().x };
        if whole.rtl() { wide - w } else { w }
    };
    let cursor = range.map(|c| (along(c.primary.index), along(c.secondary.index)));
    // Where the cursor is stays in sight.
    let left = r.left() - cursor.map_or(0., |(c, _)| (c - r.width() + 2.).max(0.));
    if let Some((a, b)) = cursor.filter(|(a, b)| a != b) { painter.rect_filled(Rect::from_x_y_ranges(left + a.min(b)..=left + a.max(b), r.y_range()), 3., ui.visuals().selection.bg_fill); }
    theme::paint_line(&painter, Pos2::new(left, r.center().y), egui::Align2::LEFT_CENTER, words, size, color::TEXT, f32::INFINITY);
    if let Some((c, _)) = cursor {
        if ui.input(|i| i.time) % 1. < 0.6 { painter.vline(left + c, r.y_range(), egui::Stroke::new(1.5_f32, color::TEXT)); }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
    }
}
/// Words that can be searched for, in any writing.
fn words_pill(ui: &mut egui::Ui, words: &str) -> egui::Response {
    let wide = crate::script::Laid::new(ui.painter(), words, &font(Type::BodyStrong), f32::INFINITY).size().x.min(360.);
    let (r, response) = ui.allocate_exact_size(Vec2::new(wide + 2. * space::L, size::HIT), egui::Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
    ui.painter().rect_filled(r, r.height() * 0.5, Color32::from_white_alpha((28. + 16. * hover) as u8));
    buttons::focus_ring(ui, &response, r, r.height() * 0.5);
    theme::paint_line(ui.painter(), r.left_center() + Vec2::new(space::L, 0.), egui::Align2::LEFT_CENTER, words, font(Type::BodyStrong), color::TEXT, wide + 1.);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, words));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// A clock, for what was searched for before.
fn clock(p: &egui::Painter, c: Pos2, tint: Color32) {
    let line = egui::Stroke::new(1.5_f32, tint);
    p.circle_stroke(c, 6.5, line);
    p.line(vec![c + Vec2::new(0., -3.6), c, c + Vec2::new(2.6, 1.6)], line);
}

/// The top result and the songs beside it, before they are here.
fn top_skeleton(ui: &mut egui::Ui, live: bool) {
    let time = ui.input(|i| i.time);
    if live { ui.ctx().request_repaint_after(std::time::Duration::from_millis(33)); }
    let width = ui.available_width();
    let wide = width >= 780.;
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, size::HIT + space::S + 5. * 58.), egui::Sense::hover());
    let p = ui.painter();
    let left = if wide { (width * 0.36).clamp(300., 440.) } else { 0. };
    let top = r.top() + size::HIT + space::S;
    if wide {
        buttons::skeleton(p, Rect::from_min_size(r.min + Vec2::new(0., 9.), Vec2::new(120., 18.)), radius::S, time, live);
        buttons::skeleton(p, Rect::from_min_max(Pos2::new(r.left(), top), Pos2::new(r.left() + left, r.bottom())), 24., time, live);
    }
    let x = r.left() + left + if wide { (width * 0.022).clamp(18., 32.) } else { 0. };
    buttons::skeleton(p, Rect::from_min_size(Pos2::new(x, r.top() + 9.), Vec2::new(80., 18.)), radius::S, time, live);
    for i in 0..5 {
        let y = top + i as f32 * 58. + 29.;
        buttons::skeleton(p, Rect::from_min_size(Pos2::new(x + 8., y - 22.), Vec2::splat(44.)), radius::S, time, live);
        buttons::skeleton(p, Rect::from_min_size(Pos2::new(x + 64., y - 13.), Vec2::new(160. + 36. * (i % 3) as f32, 11.)), radius::XS, time, live);
        buttons::skeleton(p, Rect::from_min_size(Pos2::new(x + 64., y + 5.), Vec2::new(100. + 22. * (i % 2) as f32, 9.)), radius::XS, time, live);
    }
    ui.add_space(space::SECTION);
    super::home::skeleton_shelves(ui, live, 1);
}
