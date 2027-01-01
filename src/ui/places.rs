//! The places in the Library that aren't a playlist: one tile for each, with its own covers.
use crate::buttons;
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, space, Type};
use crate::{files, releases, SkewPlay};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Vec2};

#[derive(Clone, Copy, PartialEq)]
enum Place { Files, History, Smart, Stats, Releases }
struct Tile { place: Place, icon: Icon, name: &'static str, about: String, covers: Vec<Track>, new: bool }

const TALL: f32 = 104.;

/// Songs with covers, each picture once.
fn pictured<'a>(songs: impl Iterator<Item = &'a Track>) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    songs.filter(|t| !t.image.is_empty() && seen.insert(t.image.as_str())).take(3).cloned().collect()
}
fn counted(n: usize, one: &str, many: &str) -> String { crate::stats::counted(n as u64, one, many) }

impl SkewPlay {
    fn tiles(&mut self) -> Vec<Tile> {
        if let Some(given) = self.preview_fixture.as_ref().and_then(|f| f.get("releases")) { releases::pretend(serde_json::from_value(given.clone()).unwrap_or_default(), 42); }
        let mine = files::get();
        let new = releases::unseen();
        let following = releases::following();
        let found = releases::all();
        let lists = self.smart_count();
        vec![
            Tile { place: Place::Files, icon: Icon::Folder, name: "Music on this PC", about: if mine.songs.is_empty() { "Add a folder".into() } else { counted(mine.songs.len(), "song", "songs") }, covers: pictured(mine.songs.iter().step_by((mine.songs.len() / 40).max(1)).map(|s| &s.track)), new: false },
            Tile { place: Place::History, icon: Icon::Clock, name: "Listening history", about: if self.recent.is_empty() { "Nothing yet".into() } else { counted(self.recent.len(), "song lately", "songs lately") }, covers: pictured(self.recent.iter().map(|r| &r.track)), new: false },
            Tile { place: Place::Smart, icon: Icon::Queue, name: "Smart playlists", about: counted(lists, "list that fills itself", "lists that fill themselves"), covers: vec![], new: false },
            Tile { place: Place::Stats, icon: Icon::Bars, name: "Your stats", about: "Time, artists, yearly recap".into(), covers: vec![], new: false },
            Tile { place: Place::Releases, icon: Icon::Disc, name: "New releases", about: if new > 0 { format!("{new} new") } else if following > 0 { counted(following, "artist followed", "artists followed") } else { "From artists you follow".into() }, covers: pictured(found.iter().map(|r| &r.album)), new: new > 0 },
        ]
    }

    /// One row of tiles, or two in a narrow window.
    pub(crate) fn library_places(&mut self, ui: &mut egui::Ui) {
        let tiles = self.tiles();
        let wide = ui.available_width();
        let columns = if wide >= 1080. { 5 } else if wide >= 640. { 3 } else { 2 };
        let side = (wide - space::L * (columns - 1) as f32) / columns as f32;
        let rows = tiles.len().div_ceil(columns);
        let (area, _) = ui.allocate_exact_size(Vec2::new(wide, rows as f32 * (TALL + space::L) - space::L), egui::Sense::hover());
        let mut go = None;
        for (i, tile) in tiles.iter().enumerate() {
            let r = Rect::from_min_size(area.min + Vec2::new((i % columns) as f32 * (side + space::L), (i / columns) as f32 * (TALL + space::L)), Vec2::new(side, TALL));
            let response = ui.interact(r, ui.id().with(("place", i)), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{}, {}", tile.name, tile.about)));
            let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), response.hovered(), ui.style().animation_time * 1.5);
            ui.painter().rect_filled(r, radius::XL, theme::group());
            ui.painter().rect_filled(r, radius::XL, Color32::from_white_alpha((12. * hover) as u8));
            let inside = ui.painter().with_clip_rect(r.shrink(1.).intersect(ui.clip_rect()));
            self.tile_picture(ui, &inside, r, tile, hover);
            let x = r.left() + 18.;
            icons::paint(&inside, Rect::from_center_size(Pos2::new(x + 9., r.top() + 27.), Vec2::splat(18.)), tile.icon, if tile.new { theme::accent(ui.ctx()) } else { color::TEXT });
            let room = side - 36.;
            theme::paint_line(&inside, Pos2::new(x, r.bottom() - 37.), Align2::LEFT_BOTTOM, tile.name, font(Type::Subhead), color::TEXT, room);
            theme::paint_line(&inside, Pos2::new(x, r.bottom() - 34.), Align2::LEFT_TOP, &tile.about, font(Type::Label), if tile.new { theme::accent(ui.ctx()) } else { color::TEXT_2 }, room);
            buttons::focus_ring(ui, &response, r, radius::XL);
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { go = Some(tile.place); }
        }
        match go {
            Some(Place::Files) => self.open_files(),
            Some(Place::History) => self.open_history(),
            Some(Place::Smart) => self.open_smart(),
            Some(Place::Stats) => self.open_stats(),
            Some(Place::Releases) => self.open_releases(),
            None => {}
        }
    }

    /// What is at the right of a tile's sign: covers one behind the other, or a small drawing.
    fn tile_picture(&self, ui: &egui::Ui, p: &egui::Painter, r: Rect, tile: &Tile, hover: f32) {
        let accent = theme::accent(ui.ctx());
        let tone = |t: f32| theme::mix(theme::mix(color::FIELD, accent, 0.30), accent, t);
        let end = r.right() - 14.;
        let top = r.top() + 12.;
        match tile.place {
            Place::Smart => for i in (0..3).rev() {
                let s = 40. - 5. * i as f32;
                let c = Pos2::new(end - 20. - i as f32 * (17. + 3. * hover), top + 20.);
                let b = Rect::from_center_size(c, Vec2::splat(s));
                p.rect_filled(b.expand(1.5), radius::S + 1.5, tone(0.02));
                p.rect_filled(b, radius::S, tone([0.72, 0.46, 0.24][i]));
                if i == 0 { icons::paint(p, Rect::from_center_size(c, Vec2::splat(16.)), Icon::Heart, color::ON_PRIMARY); }
            },
            Place::Stats => for (i, high) in [0.34, 0.62, 0.45, 0.95, 0.7, 0.52, 0.8].into_iter().enumerate() {
                let high = 40. * (high + 0.08 * hover * if i % 2 == 0 { 1. } else { -1. });
                let x = end - 7. * 11. + i as f32 * 11.;
                p.rect_filled(Rect::from_min_max(Pos2::new(x, top + 40. - high), Pos2::new(x + 7., top + 40.)), 3.5, tone(if i == 3 { 0.9 } else { 0.42 }));
            },
            _ if tile.covers.is_empty() => {}
            _ => for (i, track) in tile.covers.iter().enumerate().rev() {
                let s = 44. - 6. * i as f32;
                let c = Rect::from_center_size(Pos2::new(end - 22. - i as f32 * (19. + 4. * hover), top + 22.), Vec2::splat(s));
                theme::art_shadow(p, c, radius::S, 6.);
                p.rect_filled(c, radius::S, color::SKELETON);
                Self::cover(track, c.size()).corner_radius(radius::S).tint(Color32::from_gray(255 - 46 * i as u8)).paint_at(ui, c);
            },
        }
    }
}
