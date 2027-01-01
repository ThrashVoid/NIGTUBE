//! Smart playlists: the page with all of them, the page of one, and the window that makes and
//! changes them. Their rules are in `smart`.
use crate::buttons::{self, Kind, Tip};
use crate::feel::{self, Mood};
use crate::files;
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::smart::{self, Book, Known, List, Order, Place, Plays, FAST, SIZES, SLOW};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{stats, SkewPlay};
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};
use std::{collections::HashMap, sync::{mpsc, Arc}, time::{Duration, Instant}};

/// All that the songs are gathered from, in short: when it changes, they are gathered again.
type Stamp = (u64, u64, usize, u64, (usize, u64), bool);
struct Gathered { pool: Vec<Known>, liked: Option<Arc<Vec<Track>>> }
/// What was found for a list: the songs it holds, and how many fit in all.
type Found = (Vec<Track>, usize);

pub(crate) struct State {
    book: Option<Book>,
    /// Goes up whenever a rule changes.
    changes: u64,
    /// `None` until the songs were gathered for the first time.
    pool: Option<Arc<Vec<Known>>>,
    gathered: u64,
    liked: Option<Arc<Vec<Track>>>,
    stamp: Option<Stamp>,
    /// Songs are being gathered since then, or were the last time.
    busy: bool,
    at: Option<Instant>,
    news: (mpsc::Sender<Gathered>, mpsc::Receiver<Gathered>),
    found: HashMap<u64, Found>,
    found_for: Option<(u64, u64, bool, i64)>,
    edit: Option<Edit>,
}
impl Default for State {
    fn default() -> Self { Self { book: None, changes: 0, pool: None, gathered: 0, liked: None, stamp: None, busy: false, at: None, news: mpsc::channel(), found: HashMap::new(), found_for: None, edit: None } }
}
impl State {
    fn book(&mut self) -> &mut Book { self.book.get_or_insert_with(Book::load) }
    pub(crate) fn editing(&self) -> bool { self.edit.is_some() }
}
/// The window while it is open.
struct Edit {
    list: List,
    /// It was asked whether to delete the list.
    sure: bool,
    /// What fits the rule now, and the rule and songs that was found for.
    found: Found,
    found_for: Option<(List, u64)>,
    /// How many songs there are of each speed.
    speeds: (u64, Vec<u32>),
}

/// The two colours of a list, by what it asks for.
fn colours(list: &List) -> (Color32, Color32) {
    let rgb = Color32::from_rgb;
    match (list.mood, list.plays) {
        (Some(Mood::Happy), _) => (rgb(214, 134, 38), rgb(150, 58, 40)),
        (Some(Mood::Intense), _) => (rgb(200, 46, 62), rgb(92, 20, 58)),
        (Some(Mood::Calm), _) => (rgb(38, 138, 134), rgb(18, 62, 92)),
        (Some(Mood::Moody), _) => (rgb(78, 92, 168), rgb(32, 32, 74)),
        (_, Plays::Most) => (rgb(168, 62, 128), rgb(70, 30, 92)),
        (_, Plays::Forgotten) => (rgb(150, 112, 78), rgb(70, 46, 40)),
        (_, Plays::Never) => (rgb(72, 138, 84), rgb(22, 66, 62)),
        _ if !list.any_speed() => (rgb(206, 92, 44), rgb(104, 32, 48)),
        _ => (rgb(96, 104, 118), rgb(42, 46, 58)),
    }
}
fn sign(list: &List) -> Icon {
    match list.plays { Plays::Most => Icon::Repeat, Plays::Forgotten => Icon::Timer, Plays::Never => Icon::Plus, Plays::Any if list.mood.is_some() => Icon::Heart, _ if !list.any_speed() => Icon::Forward, _ => Icon::Music }
}
/// A list's colours, from one corner to the other, in the shape of a card.
fn wash(ui: &egui::Ui, r: Rect, round: f32, (from, to): (Color32, Color32), light: f32) {
    let id = egui::Id::new(("smart-wash", from));
    let texture: egui::TextureHandle = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_else(|| {
        let pixels = (0..32 * 32).map(|i| theme::mix(from, to, ((i % 32) as f32 * 0.45 + (i / 32) as f32 * 0.55) / 31.)).collect();
        let texture = ui.ctx().load_texture("smart-wash", egui::ColorImage::new([32, 32], pixels), egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    let tint = Color32::from_gray((228. + 27. * light) as u8);
    ui.painter().add(egui::epaint::RectShape::filled(r, round, tint).with_texture(texture.id(), Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.))));
    ui.painter().rect_stroke(r, round, egui::Stroke::new(1_f32, Color32::from_white_alpha(26)), egui::StrokeKind::Inside);
}
/// Covers of a list, one behind the other, the first in front. `foot` is where its lower right
/// corner is; `open` moves the others out from behind it.
fn stack(ui: &egui::Ui, foot: Pos2, side: f32, songs: &[Track], open: f32) {
    let mut seen = std::collections::HashSet::new();
    let covers: Vec<&Track> = songs.iter().filter(|t| !t.image.is_empty() && seen.insert(t.image.as_str())).take(3).collect();
    for (i, track) in covers.iter().enumerate().rev() {
        let behind = i as f32;
        let side_i = side * (1. - 0.14 * behind);
        let right = foot.x - behind * side * (0.28 + 0.05 * open) - (side - side_i) * 0.5;
        let r = Rect::from_min_size(Pos2::new(right - side_i, foot.y - side * 0.5 - side_i * 0.5), Vec2::splat(side_i));
        let round = (side * 0.1).clamp(radius::S, radius::L);
        theme::art_shadow(ui.painter(), r, round, side * 0.16);
        ui.painter().rect_filled(r, round, color::SKELETON);
        SkewPlay::cover(track, r.size()).corner_radius(round).paint_at(ui, r);
        if i > 0 { ui.painter().rect_filled(r, round, Color32::from_black_alpha(46 * i as u8)); }
    }
}
fn pictured(songs: &[Track]) -> bool { songs.iter().any(|t| !t.image.is_empty()) }
fn songs(n: usize) -> String { if n == 1 { "1 song".into() } else { format!("{n} songs") } }
fn long(tracks: &[Track]) -> Option<String> {
    let all: u32 = tracks.iter().map(|t| t.seconds).sum();
    if tracks.is_empty() || tracks.iter().any(|t| t.seconds == 0) { return None; }
    let minutes = (all + 30) / 60;
    Some(if minutes >= 60 { format!("{} h {} min", minutes / 60, minutes % 60) } else { format!("{minutes} min") })
}

impl SkewPlay {
    /// The smart playlists by name.
    pub(crate) fn smart_names(&mut self) -> Vec<(u64, String)> { self.smart.book().lists.iter().map(|l| (l.id, l.name.clone())).collect() }
    /// What is in one of them now; nothing while that is still being looked for.
    pub(crate) fn smart_songs(&mut self, id: u64) -> Option<Vec<Track>> {
        self.keep_smart();
        self.smart.pool.as_ref()?;
        Some(self.smart.found.get(&id).map(|f| f.0.clone()).unwrap_or_default())
    }
    pub(crate) fn smart_count(&mut self) -> usize { self.smart.book().lists.len() }
    pub(crate) fn open_smart(&mut self) {
        self.show_page("smart");
        if self.preview_path.is_none() { let ctx = self.tx.1.clone(); files::look(move || ctx.request_repaint()); }
    }
    fn open_smart_list(&mut self, id: u64) {
        let Some(name) = self.smart.book().get(id).map(|l| l.name.clone()) else { return };
        let view = crate::nav::View { title: name, query: id.to_string(), loading: true, ..crate::nav::View::page("smart-list") };
        self.nav.open(view);
        self.fill_smart(id);
    }
    /// Puts what fits a list now in its page.
    fn fill_smart(&mut self, id: u64) {
        if self.smart.pool.is_none() { return; }
        self.find_smart();
        let songs = self.smart.found.get(&id).map(|f| f.0.clone()).unwrap_or_default();
        if self.nav.view.page != "smart-list" || self.nav.view.query != id.to_string() { return; }
        if let Some(list) = self.smart.book().get(id) { self.nav.view.title = list.name.clone(); }
        self.nav.view.set_tracks(songs);
        self.nav.view.loading = false;
    }

    /// Keeps the songs that lists are made of up to date, while something shows them.
    fn keep_smart(&mut self) {
        if let Some(given) = self.preview_fixture.as_ref().and_then(|f| f.get("smart")).filter(|_| self.smart.pool.is_none()) {
            let mut pool: Vec<Known> = serde_json::from_value(given["pool"].clone()).unwrap_or_default();
            let now = stats::now().0;
            for song in &mut pool { for at in song.plays.iter_mut().chain([&mut song.last]).filter(|at| **at != 0) { *at = now - *at * 86_400; } }
            smart::place(&mut pool);
            self.smart.book = Some(Book::new());
            self.smart.pool = Some(Arc::new(pool));
            if let Some(id) = given["edit"].as_u64() { self.edit_smart(Some(id)); }
        }
        while let Ok(news) = self.smart.news.1.try_recv() {
            self.smart.pool = Some(Arc::new(news.pool));
            self.smart.gathered += 1;
            if news.liked.is_some() { self.smart.liked = news.liked; self.smart.busy = false; }
        }
        if self.preview_path.is_some() { return self.find_smart(); }
        let all = files::get();
        let saved = || self.snapshot.jobs.iter().filter(|j| j.playable());
        let recent = (self.recent.len(), self.recent.first().map_or(0, |r| r.played_at));
        let stamp = (stats::version(), all.version, saved().count(), feel::version(), recent, self.library);
        // While songs are listened to there is something new every second; it is shown now and then.
        let rested = self.smart.at.is_none_or(|at| at.elapsed() > Duration::from_secs(5));
        if self.smart.stamp.as_ref() != Some(&stamp) && !self.smart.busy {
            if !rested { self.tx.1.request_repaint_after(Duration::from_secs(5)); } else {
                let account = self.library.then(|| self.home_profile.clone());
                let again = self.smart.stamp.as_ref().is_some_and(|s| s.5 != stamp.5);
                let liked = self.smart.liked.clone().filter(|_| !again);
                let mut from = smart::Sources { files: all.songs.clone(), saved: saved().map(|j| j.track.clone()).collect(), recent: self.recent.clone(), liked: liked.clone().unwrap_or_default() };
                self.study(&all.songs);
                self.smart.stamp = Some(stamp);
                self.smart.busy = true;
                self.smart.at = Some(Instant::now());
                let (to, wake) = (self.smart.news.0.clone(), self.tx.1.clone());
                std::thread::spawn(move || {
                    // Whatever goes wrong, the answer comes, or nothing would ever be gathered again.
                    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| smart::gather(&from))).unwrap_or_default();
                    let known = liked.is_some();
                    let _ = to.send(Gathered { pool: first, liked });
                    wake.request_repaint();
                    if known { return; }
                    // The account's songs take a moment to come, so the rest is shown before.
                    let found = std::panic::catch_unwind(|| smart::liked(account.as_deref())).unwrap_or_default();
                    from.liked = found.clone();
                    let pool = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| smart::gather(&from))).unwrap_or_default();
                    let _ = to.send(Gathered { pool, liked: Some(found) });
                    wake.request_repaint();
                });
            }
        }
        self.find_smart();
    }
    /// Has the songs on this computer listened to in the background.
    fn study(&self, files: &[files::Song]) {
        let own = files.iter().filter_map(|s| Some((s.track.id.clone(), files::path_of(&s.track.id)?)));
        let saved = self.snapshot.jobs.iter().filter(|j| j.playable()).map(|j| (j.track.id.clone(), j.file.clone().into()));
        let wake = self.tx.1.clone();
        feel::study(own.chain(saved).collect(), move || wake.request_repaint());
    }
    /// Finds the songs of every list, if anything about them changed.
    fn find_smart(&mut self) {
        let Some(pool) = self.smart.pool.clone() else { return };
        let (at, zone) = stats::now();
        let now = at + zone as i64 * 60;
        let wanted = (self.smart.gathered, self.smart.changes, self.clean, now.div_euclid(86_400));
        if self.smart.found_for == Some(wanted) { return; }
        let lists = self.smart.book().lists.clone();
        self.smart.found = lists.iter().map(|l| (l.id, smart::pick(l, &pool, at, |t| self.allowed(t)))).collect();
        self.smart.found_for = Some(wanted);
    }
    /// What the background listening is at.
    fn studying(&self) -> Option<(u64, u64)> {
        if let Some(given) = self.preview_fixture.as_ref().map(|f| &f["smart"]["studying"]) { return Some((given[0].as_u64()?, given[1].as_u64()?)); }
        feel::progress().filter(|(_, of)| *of > 0)
    }

    pub(crate) fn smart_page(&mut self, ui: &mut egui::Ui) {
        self.keep_smart();
        let caption = match self.studying() {
            Some((done, of)) => format!("Listening to your music to learn its mood and speed… {done} of {of}"),
            None => "They fill themselves from your music, by mood, speed and how often you play it".into(),
        };
        super::page_header(ui, "Smart playlists", Some(&caption), self.smart.pool.is_none());
        let lacks = self.smart.book().lacks_ready();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if buttons::pill(ui, Some(Icon::Plus), "New smart playlist", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { self.edit_smart(None); }
            if lacks && buttons::pill(ui, Some(Icon::Refresh), "Bring back deleted ones", Kind::Ghost, Vec2::new(0., size::HIT_L)).tip("The ready-made playlists you deleted").clicked() { self.change_smart(Book::restore); }
        });
        ui.add_space(space::XL);
        let lists = self.smart.book().lists.clone();
        let width = ui.available_width();
        let columns = ((width + space::GUTTER) / (290. + space::GUTTER)).floor().clamp(1., 5.) as usize;
        let card = (width - space::GUTTER * (columns - 1) as f32) / columns as f32;
        const TALL: f32 = 172.;
        let (mut open, mut play, mut edit) = (None, None, None);
        for row in lists.chunks(columns) {
            let (r, _) = ui.allocate_exact_size(Vec2::new(width, TALL), egui::Sense::hover());
            if ui.is_rect_visible(r) {
                for (i, list) in row.iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(r.left() + i as f32 * (card + space::GUTTER), r.top()), Vec2::new(card, TALL));
                    match self.smart_card(ui, r, list) { Some(Do::Open) => open = Some(list.id), Some(Do::Play) => play = Some(list.id), Some(Do::Edit) => edit = Some(list.id), None => {} }
                }
            }
            ui.add_space(space::GUTTER - ui.spacing().item_spacing.y);
        }
        if let Some(id) = open.or(play) { self.open_smart_list(id); }
        if play.is_some() { self.play_smart(false, 0); }
        if edit.is_some() { self.edit_smart(edit); }
    }
    fn smart_card(&self, ui: &mut egui::Ui, r: Rect, list: &List) -> Option<Do> {
        let response = ui.interact(r, egui::Id::new(("smart-card", list.id)), egui::Sense::click());
        let found = self.smart.found.get(&list.id);
        let held = found.map_or(0, |f| f.0.len());
        // The button on it takes the pointer from the card, which stays lit all the same.
        let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), ui.rect_contains_pointer(r), ui.style().animation_time * 2.);
        wash(ui, r, radius::XL, colours(list), hover);
        buttons::focus_ring(ui, &response, r, radius::XL);
        let side = 92.;
        let wide = r.width() > 250.;
        if let Some((tracks, _)) = found.filter(|f| pictured(&f.0)) { stack(ui, r.max - Vec2::splat(16.), side, tracks, hover); }
        else { icons::paint(ui.painter(), Rect::from_center_size(r.max - Vec2::splat(44.), Vec2::splat(34.)), sign(list), Color32::from_white_alpha(70)); }
        let x = r.left() + 18.;
        let p = ui.painter();
        theme::paint_line(p, Pos2::new(x, r.top() + 16.), egui::Align2::LEFT_TOP, &list.name, font(Type::Title), Color32::WHITE, r.width() - 36.);
        let words = Color32::from_white_alpha(222);
        theme::paint_line(p, Pos2::new(x, r.top() + 42.), egui::Align2::LEFT_TOP, &list.words(), font(Type::Label), words, r.width() - 36.);
        let room = if held == 0 { r.width() - 90. } else if wide { r.width() - side * 1.7 - 40. } else { 60. };
        let count = if self.smart.pool.is_none() { String::new() } else if held == 0 { "Nothing fits yet".into() } else { songs(held) };
        theme::paint_line(p, Pos2::new(x, r.bottom() - 18. - 50. * hover * (held > 0) as u8 as f32), egui::Align2::LEFT_BOTTOM, &count, font(Type::BodyStrong), words, room);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{}, {}", list.name, count)));
        let mut act = None;
        if held > 0 && hover > 0.01 {
            let mut at = super::shell::centred(ui, ("smart-play", list.id), Pos2::new(x + 20., r.bottom() - 36.), 40.);
            at.set_opacity(hover);
            let (fill, ink) = (Color32::WHITE, colours(list).1);
            let button = super::shell::play_button(&mut at, 40., fill, ink, true, false);
            if button.clicked() { act = Some(Do::Play); }
        }
        egui::Popup::context_menu(&response).show(|ui| {
            ui.set_min_width(180.);
            if held > 0 && buttons::menu_item(ui, Some(Icon::Play), "Play").clicked() { act = Some(Do::Play); ui.close(); }
            if buttons::menu_item(ui, Some(Icon::Edit), "Edit…").clicked() { act = Some(Do::Edit); ui.close(); }
        });
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && act.is_none() { act = Some(Do::Open); }
        act
    }

    /// Plays the list on the page, from one of its songs.
    fn play_smart(&mut self, shuffle: bool, nth: usize) {
        if shuffle != self.queue.shuffle && shuffle { self.queue.toggle_shuffle(); }
        if let Some(track) = self.nav.view.songs().get(nth).cloned() { self.play_selection(track); }
    }

    pub(crate) fn smart_list_page(&mut self, ui: &mut egui::Ui) {
        self.keep_smart();
        let id: u64 = self.nav.view.query.parse().unwrap_or(0);
        let Some(list) = self.smart.book().get(id).cloned() else {
            // It was deleted while an earlier page still led to it.
            super::page_header(ui, &self.nav.view.title.clone(), None, false);
            super::shell::empty_note(ui, Icon::Trash, "This playlist was deleted", "Its songs are where they were.");
            return;
        };
        let ready = self.smart.pool.is_some();
        // A list on screen doesn't change by itself, unless it had nothing to show.
        if ready && (self.nav.view.loading || self.nav.view.tracks.is_empty()) { self.fill_smart(id); }
        let (found, fits) = self.smart.found.get(&id).cloned().unwrap_or_default();
        let count = self.nav.view.songs().len();
        let stale = ready && count > 0 && found != self.nav.view.tracks;
        let side = (ui.available_width() * 0.22).clamp(172., 200.);
        let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), side), egui::Sense::hover());
        let art = Rect::from_min_size(head.min, Vec2::splat(side));
        theme::art_shadow(ui.painter(), art, radius::XL, 16.);
        wash(ui, art, radius::XL, colours(&list), 0.);
        if pictured(self.nav.view.songs()) { stack(ui, art.center() + Vec2::new(side * 0.38, side * 0.25), side * 0.5, self.nav.view.songs(), 1.); }
        else { icons::paint(ui.painter(), Rect::from_center_size(art.center(), Vec2::splat(side * 0.3)), sign(&list), Color32::from_white_alpha(120)); }
        let info = Rect::from_min_max(Pos2::new(art.right() + space::XL, head.top()), head.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("smart-head").max_rect(info).layout(Layout::bottom_up(Align::Min)));
        let (mut start, mut edit, mut fresh) = (None, false, false);
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            let tall = Vec2::new(0., size::HIT_L + 2.);
            if count > 0 {
                if buttons::pill(ui, Some(Icon::Play), "Play", Kind::Primary, tall).clicked() { start = Some(false); }
                if ui.add_enabled_ui(count > 1, |ui| buttons::pill(ui, Some(Icon::Shuffle), "Shuffle", Kind::Secondary, tall)).inner.clicked() { start = Some(true); }
            }
            if buttons::pill(ui, Some(Icon::Edit), "Edit", if count > 0 { Kind::Ghost } else { Kind::Primary }, tall).clicked() { edit = true; }
            if stale && buttons::pill(ui, Some(Icon::Refresh), "Update", Kind::Ghost, tall).tip("Other songs fit by now").clicked() { fresh = true; }
            self.page_buttons(ui);
        });
        child.add_space(space::L);
        let line = if !ready { "Gathering your music…".into() } else {
            let held = if fits > count && count > 0 { format!("{count} of the {fits} songs that fit") } else { songs(count) };
            [Some(list.words()), Some(held), long(self.nav.view.songs())].into_iter().flatten().collect::<Vec<_>>().join(" · ")
        };
        child.add(egui::Label::new(text(line, Type::Label)).truncate());
        child.add_space(space::XS);
        let mut job = egui::text::LayoutJob::simple(list.name.clone(), font(theme::hero_for(info.width(), 520.)), color::TEXT, info.width());
        job.wrap.max_rows = 2;
        child.add(egui::Label::new(job).selectable(false));
        child.add_space(space::XS);
        child.label(text("Smart playlist", Type::Overline));
        ui.add_space(space::XXL);
        if !ready { super::lists::list_skeleton(ui, self.live, 6); }
        else if count == 0 { self.why_empty(ui, &list); }
        else {
            let spotify = self.nav.view.songs().iter().filter(|t| t.is_spotify()).count();
            if spotify > 0 && spotify < count {
                ui.add(egui::Label::new(text("Spotify's songs only play among themselves, so Play takes those from the same place as the first one.", Type::Label)).wrap());
                ui.add_space(space::M);
            }
            self.view_tracks(ui);
        }
        if fresh { self.fill_smart(id); }
        if edit { self.edit_smart(Some(id)); }
        if let Some(shuffle) = start { let nth = if shuffle { (ui.input(|i| i.time) * 1000.) as usize % count.max(1) } else { 0 }; self.play_smart(shuffle, nth); }
    }
    fn why_empty(&self, ui: &mut egui::Ui, list: &List) {
        ui.add_space(space::XXL);
        let heard = list.mood.is_some() || !list.any_speed();
        let (title, body) = if let Some((done, of)) = self.studying().filter(|_| heard) { ("Still listening…", format!("SkewPlay is learning the mood and speed of the music on this PC, {done} of {of} so far. Songs show up here as they are found.")) }
            else if heard { ("Nothing fits yet", "SkewPlay learns a song's mood and speed by hearing it: music on this PC in the background, other songs as you play them. Spotify's songs can't be heard this way.".to_owned()) }
            else { ("Nothing fits yet", match list.plays { Plays::Any => "Play some music, add a music folder or sign in, and it shows up here.", Plays::Most => "Songs you play at least twice in that time show up here.", Plays::Forgotten => "Songs you used to play, and haven't for a while, show up here.", Plays::Never => "You have played everything. Songs you add to your music or like show up here until you play them." }.to_owned()) };
        super::shell::empty_note(ui, sign(list), title, &body);
    }

    fn change_smart(&mut self, change: impl FnOnce(&mut Book)) {
        change(self.smart.book());
        self.smart.changes += 1;
        if self.preview_path.is_none() { self.smart.book().save(); }
    }
    /// Takes a song out of the list on the page, for good.
    pub(crate) fn leave_out(&mut self, track: &Track) {
        let Ok(id) = self.nav.view.query.parse::<u64>() else { return };
        let key = smart::key(track);
        self.change_smart(|book| if let Some(mut list) = book.get(id).cloned() { if !list.out.contains(&key) { list.out.push(key); } book.put(list); });
        // The rest stays where it is; "Update" brings the next one that fits.
        self.nav.view.tracks.retain(|t| t.id != track.id);
        self.show_notice("Left out of this playlist. Edit it to bring the song back.", None);
    }

    fn edit_smart(&mut self, id: Option<u64>) {
        let list = id.and_then(|id| self.smart.book().get(id).cloned()).unwrap_or_default();
        self.smart.edit = Some(Edit { list, sure: false, found: Default::default(), found_for: None, speeds: (u64::MAX, Vec::new()) });
    }
    pub(crate) fn smart_dialog(&mut self, ctx: &egui::Context) {
        if self.smart.edit.is_none() { return; }
        self.keep_smart();
        let Some(mut edit) = self.smart.edit.take() else { return };
        let pool = self.smart.pool.clone().unwrap_or_default();
        if edit.speeds.0 != self.smart.gathered {
            let mut bars = vec![0; BARS];
            for bpm in pool.iter().filter_map(|s| s.feel).map(|f| f.bpm).filter(|b| *b > 0.) { bars[(((bpm - SLOW) / (FAST - SLOW) * BARS as f32).max(0.) as usize).min(BARS - 1)] += 1; }
            edit.speeds = (self.smart.gathered, bars);
        }
        if edit.found_for.as_ref().is_none_or(|(list, at)| *list != edit.list || *at != self.smart.gathered) {
            edit.found = smart::pick(&edit.list, &pool, stats::now().0, |t| self.allowed(t));
            edit.found_for = Some((edit.list.clone(), self.smart.gathered));
        }
        let heard = pool.iter().filter(|s| s.feel.is_some()).count();
        let (mut open, mut done) = (true, None);
        let modal = egui::Modal::new(egui::Id::new("smart-edit")).frame(super::overlays::dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(WIDTH.min(ctx.content_rect().width() - 80.));
            done = editor(ui, &mut edit, heard, pool.len(), &mut open);
        });
        let keep = open && !modal.should_close();
        match done {
            Some(Done::Save) => {
                if edit.list.name.trim().is_empty() { edit.list.name = edit.list.words(); }
                edit.list.name = edit.list.name.trim().to_owned();
                let (new, mut id) = (edit.list.id == 0, 0);
                self.change_smart(|book| id = book.put(edit.list));
                if new { self.open_smart_list(id); } else { self.fill_smart(id); }
            }
            Some(Done::Delete) => {
                let List { id, name, .. } = edit.list;
                self.change_smart(|book| book.remove(id));
                if self.nav.view.page == "smart-list" { self.go_back(); }
                self.show_notice(&format!("“{name}” deleted"), None);
            }
            None => if keep { self.smart.edit = Some(edit); }
        }
    }
}
/// What was done to a card.
enum Do { Open, Play, Edit }
enum Done { Save, Delete }

const WIDTH: f32 = 580.;
const BARS: usize = 52;
/// Speeds as people speak of them.
const SPEEDS: [(&str, f32, f32); 4] = [("Any speed", SLOW, FAST), ("Slow", SLOW, 95.), ("Steady", 95., 125.), ("Fast", 125., FAST)];

fn editor(ui: &mut egui::Ui, edit: &mut Edit, heard: usize, all: usize, open: &mut bool) -> Option<Done> {
    let mut done = None;
    let list = &mut edit.list;
    super::overlays::dialog_title(ui, if list.id == 0 { "New smart playlist" } else { "Edit smart playlist" }, "It always holds the songs that fit, and changes as you listen.", open);
    let width = ui.available_width();
    let tall = (ui.ctx().content_rect().height() - 300.).max(160.);
    egui::ScrollArea::vertical().id_salt("smart-rules").max_height(tall).show(ui, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing = Vec2::new(space::S, 0.);
        let hint = list.words();
        buttons::field(ui, egui::TextEdit::singleline(&mut list.name).id(egui::Id::new("smart-name")).char_limit(80).desired_width(width - 44.).margin(egui::Margin::symmetric(16, 9)).font(font(Type::Body)).hint_text(egui::RichText::new(format!("Name, or “{hint}”")).color(color::TEXT_2)));
        ui.add_space(space::L);
        row(ui, "Mood", |ui| {
            if buttons::chip(ui, "Any mood", list.mood.is_none()).clicked() { list.mood = None; }
            for mood in Mood::ALL { if buttons::chip(ui, mood.name(), list.mood == Some(mood)).on_hover_text_at_pointer(says(mood)).clicked() { list.mood = Some(mood); } }
        });
        row(ui, "Speed", |ui| {
            for (name, slow, fast) in SPEEDS {
                if buttons::chip(ui, name, (list.slow, list.fast) == (slow, fast)).clicked() { (list.slow, list.fast) = (slow, fast); }
            }
            // Always one of them is the chosen one.
            if !SPEEDS.iter().any(|(_, slow, fast)| (list.slow, list.fast) == (*slow, *fast)) { buttons::chip(ui, "Your own", true); }
        });
        ui.horizontal(|ui| { ui.add_space(LABEL + space::S); let w = ui.available_width() - space::XS; span(ui, w, &mut list.slow, &mut list.fast, &edit.speeds.1); });
        if (list.mood.is_some() || !list.any_speed()) && heard < all {
            ui.horizontal(|ui| { ui.add_space(LABEL + space::S); ui.add(egui::Label::new(text(format!("SkewPlay has heard {heard} of your {} so far. Only those have a mood and speed.", songs(all)), Type::Caption)).wrap()); });
            ui.add_space(space::S);
        }
        row(ui, "Plays", |ui| for plays in Plays::ALL { if buttons::chip(ui, plays.name(), list.plays == plays).clicked() && list.plays != plays { list.plays = plays; list.days = if plays == Plays::Forgotten { 90 } else { 30 }; } });
        let times: &[(u32, &str)] = match list.plays { Plays::Most => &[(7, "7 days"), (30, "30 days"), (90, "90 days"), (365, "A year"), (0, "Ever")], Plays::Forgotten => &[(30, "30 days"), (90, "90 days"), (180, "180 days"), (365, "A year")], _ => &[] };
        if !times.is_empty() { row(ui, if list.plays == Plays::Most { "Within" } else { "Not heard for" }, |ui| for (days, name) in times { if buttons::chip(ui, name, list.days == *days).clicked() { list.days = *days; } }); }
        row(ui, "From", |ui| for place in Place::ALL { if buttons::chip(ui, place.name(), list.place == place).clicked() { list.place = place; } });
        row(ui, "Holds", |ui| for size in SIZES { if buttons::chip(ui, &if size == 0 { "All".into() } else { size.to_string() }, list.size == size).clicked() { list.size = size; } });
        row(ui, "Order", |ui| { buttons::select(ui, 230., list.order.name(), "Order", |ui| for order in Order::ALL { if buttons::select_option(ui, list.order == order, order.name()).clicked() { list.order = order; } }); });
        if !list.out.is_empty() { row(ui, "Left out", |ui| { ui.label(text(songs(list.out.len()), Type::Body)); if buttons::link(ui, "Bring back").clicked() { list.out.clear(); } }); }
    });
    ui.add_space(space::L);
    // What it would hold now.
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 52.), egui::Sense::hover());
    ui.painter().rect_filled(r, radius::L, color::WELL);
    let (tracks, fits) = &edit.found;
    let mut x = r.right() - space::S;
    let mut seen = std::collections::HashSet::new();
    for track in tracks.iter().filter(|t| !t.image.is_empty() && seen.insert(t.image.as_str())).take(6) {
        let cover = Rect::from_min_size(Pos2::new(x - 36., r.center().y - 18.), Vec2::splat(36.));
        ui.painter().rect_filled(cover, radius::S, color::SKELETON);
        SkewPlay::cover(track, cover.size()).corner_radius(radius::S).paint_at(ui, cover);
        x -= 42.;
    }
    let says = match *fits { 0 => "Nothing fits yet".to_owned(), 1 => "1 song fits".into(), n if n > tracks.len() => format!("{n} songs fit, it holds {}", tracks.len()), n => format!("{n} songs fit") };
    theme::paint_line(ui.painter(), Pos2::new(r.left() + space::L, r.center().y), egui::Align2::LEFT_CENTER, &says, font(Type::BodyStrong), color::TEXT, x - r.left() - space::XL);
    ui.add_space(space::L);
    ui.horizontal(|ui| {
        let tall = Vec2::new(0., size::HIT_L);
        if list.id != 0 {
            if edit.sure { if buttons::pill(ui, Some(Icon::Trash), "Really delete it", Kind::Secondary, tall).clicked() { done = Some(Done::Delete); } }
            else if buttons::pill(ui, Some(Icon::Trash), "Delete", Kind::Ghost, tall).clicked() { edit.sure = true; }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if buttons::pill(ui, None, if list.id == 0 { "Create" } else { "Save" }, Kind::Primary, tall).clicked() { done = Some(Done::Save); }
            if buttons::pill(ui, None, "Cancel", Kind::Ghost, tall).clicked() { *open = false; }
        });
    });
    done
}
fn says(mood: Mood) -> &'static str { match mood { Mood::Happy => "Lively and bright", Mood::Intense => "Strong and dark", Mood::Calm => "Quiet and warm", Mood::Moody => "Quiet and sad" } }
const LABEL: f32 = 92.;
/// A row of the window: what it is about, and the choices.
fn row(ui: &mut egui::Ui, label: &str, choices: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(LABEL, size::HIT), egui::Sense::hover());
        theme::paint_line(ui.painter(), r.left_center(), egui::Align2::LEFT_CENTER, label, font(Type::Label), color::TEXT_2, LABEL);
        ui.spacing_mut().item_spacing.x = space::XS;
        choices(ui);
    });
    ui.add_space(space::S);
}
/// A scale of speeds with a handle at both ends, and over it how many songs there are of each.
fn span(ui: &mut egui::Ui, width: f32, slow: &mut f32, fast: &mut f32, bars: &[u32]) {
    const ROOM: f32 = 8.;
    const BARS_H: f32 = 34.;
    let (r, whole) = ui.allocate_exact_size(Vec2::new(width, BARS_H + 42.), egui::Sense::click_and_drag());
    let scale = Rect::from_min_max(Pos2::new(r.left() + ROOM, r.top() + BARS_H), Pos2::new(r.right() - ROOM, r.top() + BARS_H));
    let x = |bpm: f32| scale.left() + (bpm - SLOW) / (FAST - SLOW) * scale.width();
    let bpm = |x: f32| (SLOW + ((x - scale.left()) / scale.width()).clamp(0., 1.) * (FAST - SLOW)).round();
    let held = whole.id.with("held");
    if let Some(at) = whole.interact_pointer_pos() {
        // The nearer handle comes along, and stays the one until it is let go.
        let first = if whole.drag_started() || whole.clicked() { None } else { ui.data(|d| d.get_temp::<bool>(held)) };
        let low = first.unwrap_or_else(|| { let v = bpm(at.x); (v - *slow).abs() < (v - *fast).abs() || v < *slow });
        ui.data_mut(|d| d.insert_temp(held, low));
        if low { *slow = bpm(at.x).min(*fast - 5.); } else { *fast = bpm(at.x).max(*slow + 5.); }
    }
    let accent = theme::accent(ui.ctx());
    let most = bars.iter().copied().max().unwrap_or(0).max(1) as f32;
    let w = scale.width() / bars.len().max(1) as f32;
    for (i, n) in bars.iter().enumerate() {
        let middle = SLOW + (i as f32 + 0.5) / bars.len() as f32 * (FAST - SLOW);
        let tall = if *n == 0 { 2. } else { 5. + (*n as f32 / most).sqrt() * (BARS_H - 10.) };
        let bar = Rect::from_min_max(Pos2::new(scale.left() + i as f32 * w + 1., scale.top() - 5. - tall), Pos2::new(scale.left() + (i + 1) as f32 * w - 1., scale.top() - 5.));
        ui.painter().rect_filled(bar, 1.5, if middle >= *slow && middle <= *fast { accent } else { Color32::from_white_alpha(34) });
    }
    let track = Rect::from_center_size(scale.center() + Vec2::new(0., 4.), Vec2::new(scale.width(), 4.));
    ui.painter().rect_filled(track, 2., Color32::from_white_alpha(40));
    ui.painter().rect_filled(Rect::from_x_y_ranges(x(*slow)..=x(*fast), track.y_range()), 2., accent);
    for (low, value, name) in [(true, *slow, "Slowest speed"), (false, *fast, "Fastest speed")] {
        let c = Pos2::new(x(value), track.center().y);
        let handle = ui.interact(Rect::from_center_size(c, Vec2::splat(22.)), whole.id.with(low), egui::Sense::focusable_noninteractive());
        if handle.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(handle.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            let steps = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32) * 5.;
            if low { *slow = (*slow + steps).clamp(SLOW, *fast - 5.); } else { *fast = (*fast + steps).clamp(*slow + 5., FAST); }
            ui.painter().circle_stroke(c, 11., egui::Stroke::new(theme::FOCUS_WIDTH, color::FOCUS));
        }
        handle.widget_info(|| egui::WidgetInfo::slider(true, value as f64, name));
        ui.painter().circle_filled(c + Vec2::new(0., 1.), 8., Color32::from_black_alpha(90));
        ui.painter().circle_filled(c, 7.5, Color32::WHITE);
        let (at, align) = if low { (c + Vec2::new(-7.5, 12.), egui::Align2::LEFT_TOP) } else { (c + Vec2::new(7.5, 12.), egui::Align2::RIGHT_TOP) };
        let words = if low && value <= SLOW { "Any slower".into() } else if !low && value >= FAST { "Any faster".into() } else { format!("{value:.0}") };
        // Close together, the two numbers go to either side.
        let close = x(*fast) - x(*slow) < 64.;
        let (at, align) = if close { if low { (c + Vec2::new(4., 12.), egui::Align2::RIGHT_TOP) } else { (c + Vec2::new(-4., 12.), egui::Align2::LEFT_TOP) } } else { (at, align) };
        let size = ui.painter().layout_no_wrap(words.clone(), font(Type::Caption), color::TEXT_2).size().x;
        let left = (at.x - if align == egui::Align2::RIGHT_TOP { size } else { 0. }).clamp(r.left(), (r.right() - size).max(r.left()));
        ui.painter().text(Pos2::new(left, at.y), egui::Align2::LEFT_TOP, words, font(Type::Caption), color::TEXT_2);
    }
    whole.on_hover_cursor(egui::CursorIcon::PointingHand);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_lists_length_is_told_only_when_all_lengths_are_known() {
        let t = |seconds| Track { seconds, ..Default::default() };
        assert_eq!(long(&[t(200), t(160)]).as_deref(), Some("6 min"));
        assert_eq!(long(&[t(3600), t(100)]).as_deref(), Some("1 h 2 min"));
        assert_eq!((long(&[t(200), t(0)]), long(&[])), (None, None));
    }
}
