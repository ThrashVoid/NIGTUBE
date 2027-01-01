//! Mosaic: Home as a wall of covers with the playing song as a tile of four, and Now Playing as
//! one large cover with the lyrics, or the songs that come next, beside it.
use crate::buttons::Tip;
use super::home::CardAction;
use super::look::Look;
use super::shell::{centred, loading_ring, play_button, transport, Shell};
use crate::buttons;
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, Type};
use crate::{lyrics, presentation, SkewPlay};
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Vec2};

/// How the wall is laid out: tiles in rows, and a large one over two rows and columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall { pub columns: usize, pub side: f32, /** The large tile's row and column. */ pub large: Option<(usize, usize)> }

impl Wall {
    /// Tiles near 236 points, or small enough that the large one, in the second and third row,
    /// is in sight as a whole when the page opens.
    pub fn new(width: f32, height: f32, large: bool) -> Self {
        let fitting = if large { (width * 3. / height.max(1.)).ceil().min(width / 148.) as usize } else { 0 };
        let columns = ((width / 236.).round() as usize).max(fitting).clamp(4, 12);
        Self { columns, side: width / columns as f32, large: large.then_some((1, (columns - 2) / 2)) }
    }
    /// Larger tiles where there are too few to cover the page, as on a large screen, as long as the
    /// large one stays in sight.
    fn covering(mut self, tiles: usize, height: f32) -> Self {
        let places = tiles + if self.large.is_some() { 4 } else { 0 };
        let width = self.side * self.columns as f32;
        while self.columns > 4 && (places / self.columns) as f32 * self.side < height && 3. * width / (self.columns - 1) as f32 <= height {
            let columns = self.columns - 1;
            self = Self { columns, side: width / columns as f32, large: self.large.map(|(row, _)| (row, (columns - 2) / 2)) };
        }
        self
    }
    /// Places before the start of `row` that the large tile takes.
    fn taken(&self, row: usize) -> usize { self.large.map_or(0, |(at, _)| 2 * row.saturating_sub(at).min(2)) }
    pub fn rows(&self, tiles: usize) -> usize {
        let places = tiles + if self.large.is_some() { 4 } else { 0 };
        places.div_ceil(self.columns).max(self.large.map_or(0, |(at, _)| at + 2))
    }
    /// The tiles of a row: which one it is, and its column.
    pub fn row(&self, row: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let mut index = row * self.columns - self.taken(row);
        (0..self.columns).filter_map(move |c| {
            if self.large.is_some_and(|(r, at)| (r..r + 2).contains(&row) && (at..at + 2).contains(&c)) { return None; }
            index += 1;
            Some((index - 1, c))
        })
    }
}

/// The dark foot of a cover that its song is written on. `line` is the foot of the artist's line.
/// Whatever the cover, what is written there stands on enough of it.
fn foot(p: &egui::Painter, r: Rect, line: f32, title: f32) {
    let middle = line - 10.;
    let start = (middle - 34. - title * 1.3 - 70.).max(r.top());
    shade(p, Rect::from_min_max(Pos2::new(r.left(), start), Pos2::new(r.right(), middle)), 0, 185);
    shade(p, Rect::from_min_max(Pos2::new(r.left(), middle), r.max), 185, 238);
}
/// Darkness that comes in over a picture between two heights.
pub(crate) fn shade(p: &egui::Painter, r: Rect, from: u8, to: u8) {
    let mut mesh = Mesh::default();
    // A few steps along a curve, so that it has no visible start.
    const STEPS: usize = 8;
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        let ease = t * t * (3. - 2. * t);
        let c = Color32::from_black_alpha((from as f32 + (to as f32 - from as f32) * ease) as u8);
        let y = r.top() + r.height() * t;
        mesh.colored_vertex(Pos2::new(r.left(), y), c);
        mesh.colored_vertex(Pos2::new(r.right(), y), c);
        if i > 0 { let n = 2 * i as u32; mesh.add_triangle(n - 2, n - 1, n); mesh.add_triangle(n - 1, n, n + 1); }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// The part of a square cover that fills `r`.
fn filling(r: Rect) -> Rect {
    let (w, h) = (r.width(), r.height());
    let part = if w > h { Vec2::new(1., h / w) } else { Vec2::new(w / h, 1.) };
    Rect::from_center_size(Pos2::new(0.5, 0.5), part)
}

impl SkewPlay {
    /// The songs and lists on the wall: everything on Home once, those with a cover first.
    fn wall_tiles(&self) -> Vec<Track> {
        let mut seen = std::collections::HashSet::new();
        let guest = !self.snapshot.connected || self.home_guest || !self.home_error.is_empty();
        let lately = self.recent.iter().map(|r| &r.track).take(if guest { 24 } else { 0 });
        let saved = self.snapshot.jobs.iter().filter(|j| j.playable()).map(|j| &j.track);
        let all: Vec<&Track> = self.home.iter().flat_map(|s| &s.tracks).chain(lately).chain(saved).filter(|t| self.allowed(t) && seen.insert(t.id.as_str())).collect();
        all.iter().filter(|t| !t.image.is_empty()).chain(all.iter().filter(|t| t.image.is_empty())).map(|t| (*t).clone()).collect()
    }
    /// Whether there is enough for a wall. Otherwise Home is a page like the others, which can
    /// say what is missing.
    pub(crate) fn has_wall(&self) -> bool {
        self.look == Look::Mosaic && self.nav.view.page == "home" && self.home.iter().map(|s| s.tracks.len()).sum::<usize>() + self.recent.len() >= 10
    }

    /// The wall of covers.
    pub(crate) fn wall(&mut self, ui: &mut egui::Ui, page: Rect) {
        let shown = self.snapshot.current.clone().or_else(|| self.snapshot.pending.clone()).or_else(|| self.featured());
        let tiles = self.wall_tiles();
        let wall = Wall::new(page.width(), page.height(), shown.is_some()).covering(tiles.len(), page.height());
        let rows = wall.rows(tiles.len());
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let mut action = None;
        let mut large = None;
        let out = egui::ScrollArea::vertical().id_salt("wall").auto_shrink([false, false]).max_height(page.height()).show_viewport(ui, |ui, view| {
            // A last row without a cover for every place would leave a hole: it is left out.
            let full = if tiles.len() + 4 > wall.columns * 4 && wall.row(rows - 1).any(|(i, _)| i >= tiles.len()) { rows - 1 } else { rows };
            ui.set_height((full as f32 * wall.side).max(page.height()));
            let origin = ui.min_rect().min;
            let first = (view.top() / wall.side).floor().max(0.) as usize;
            let last = ((view.bottom() / wall.side).ceil() as usize).min(full);
            for row in first..last {
                for (index, column) in wall.row(row) {
                    let r = Rect::from_min_size(origin + Vec2::new(column as f32, row as f32) * wall.side, Vec2::splat(wall.side));
                    match tiles.get(index) {
                        Some(track) => if let Some(a) = self.tile(ui, r, track) { action = Some((a, track.clone())); },
                        None => { ui.painter().rect_filled(r, 0., Color32::from_white_alpha(if (row + column) % 2 == 0 { 5 } else { 9 })); }
                    }
                }
            }
            if let Some((row, column)) = wall.large {
                let r = Rect::from_min_size(origin + Vec2::new(column as f32, row as f32) * wall.side, Vec2::splat(2. * wall.side));
                large = Some(r);
                if let Some(track) = shown.as_ref().filter(|_| r.intersects(page)) { self.large_tile(ui, r, track); }
            }
        });
        // The player joins at the foot while the large tile's controls, at its foot, are out of sight.
        self.large_in_sight = large.is_some_and(|r| r.bottom() <= out.inner_rect.bottom() + 24. && r.bottom() > out.inner_rect.top() + 150.);
        if let Some((action, track)) = action { self.row_action(action, track); }
    }

    /// One cover on the wall. Under the pointer it says what it is.
    fn tile(&self, ui: &mut egui::Ui, r: Rect, track: &Track) -> Option<CardAction> {
        let mut action = None;
        let response = ui.interact(r, ui.id().with(("tile", &track.id)), egui::Sense::click());
        super::hover_hint(ui, response.hovered(), track);
        let current = self.snapshot.current.as_ref().is_some_and(|t| t.id == track.id);
        let collection = track.id.starts_with("browse:");
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
        let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), response.hovered() || response.has_focus() || open, ui.style().animation_time * 2.2);
        let ease = 1. - (1. - hover).powi(3);
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        // Until its cover is there, and where there is none, a tile says what it is, on one of a
        // few greys so that neighbours stand apart.
        let tone = track.id.bytes().fold(0u32, |sum, b| sum.wrapping_mul(31).wrapping_add(b as u32)) % 5;
        p.rect_filled(r, 0., icons::lerp(color::CANVAS, color::SKELETON, 0.35 + 0.16 * tone as f32));
        theme::paint_line(&p, r.left_bottom() + Vec2::new(16., -32.), egui::Align2::LEFT_BOTTOM, &lyrics::clean(track).0, font(Type::BodyStrong), color::TEXT_2, r.width() - 32.);
        theme::paint_line(&p, r.left_bottom() + Vec2::new(16., -14.), egui::Align2::LEFT_BOTTOM, &presentation::artist(track), font(Type::Label), color::TEXT_3, r.width() - 32.);
        // It comes a little closer. The window has more points to a picture than it needs at 200.
        let near = 0.5 - 0.022 * ease;
        picture(ui.ctx(), &p, Self::cover(track, Vec2::splat(r.width().min(200.))).uv(Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::splat(2. * near))), r);
        if hover > 0.01 { shade(&p, Rect::from_min_max(Pos2::new(r.left(), r.center().y), r.max), 0, (150. * ease) as u8); }
        if current {
            p.rect_stroke(r, 0., egui::Stroke::new(3_f32, theme::accent(ui.ctx())), egui::StrokeKind::Inside);
            if hover < 0.5 {
                let c = r.left_bottom() + Vec2::new(26., -26.);
                p.circle_filled(c, 15., Color32::from_black_alpha(170));
                buttons::equalizer(&p, Rect::from_center_size(c, Vec2::new(12., 11.)), theme::accent(ui.ctx()), ui.input(|i| i.time), self.snapshot.playing && self.live);
            }
        }
        if hover > 0.01 {
            let label = Rect::from_min_size(Pos2::new(r.left() + 10., r.bottom() - 10. - 52. + 14. * (1. - ease)), Vec2::new(r.width() - 20., 52.));
            p.rect_filled(label, radius::L, Color32::from_rgba_unmultiplied(20, 20, 23, (232. * ease) as u8));
            let end = Pos2::new(label.right() - 24., label.center().y);
            let width = end.x - 18. - label.left() - 14.;
            theme::paint_line(&p, Pos2::new(label.left() + 14., label.center().y - 1.), egui::Align2::LEFT_BOTTOM, &lyrics::clean(track).0, font(Type::BodyStrong), color::TEXT.gamma_multiply(ease), width);
            theme::paint_line(&p, Pos2::new(label.left() + 14., label.center().y + 1.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Label), color::TEXT_2.gamma_multiply(ease), width);
            let tone = theme::accent(ui.ctx()).gamma_multiply(ease);
            if collection { icons::paint(&p, Rect::from_center_size(end, Vec2::splat(16.)), Icon::Forward, tone); }
            else { icons::Change::of(ui.ctx(), response.id, current && self.snapshot.playing).paint(&p, end, 18., tone); }
        }
        if response.has_focus() { p.rect_stroke(r, 0., egui::Stroke::new(3_f32, color::FOCUS), egui::StrokeKind::Inside); }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} — {}", track.title, presentation::artist(track))));
        if !collection { egui::Popup::context_menu(&response).show(|ui| super::lists::row_menu(ui, &mut action, self.menu_for(track))); }
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { action = Some(CardAction::Open); }
        action
    }

    /// A song's cover as a picture that fills `r`, which fades over from the last song's.
    fn large_cover(&mut self, ui: &egui::Ui, r: Rect, track: &Track) {
        let id = egui::Id::new("large-cover");
        let time = ui.input(|i| i.time);
        let long = ui.style().animation_time as f64 * 5.;
        let (now, before, at): (Track, Option<Track>, f64) = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_else(|| (track.clone(), None, 0.));
        let (now, before, at) = if now.image != track.image { (track.clone(), Some(now), time) } else { (now, before, at) };
        let t = if long <= 0. { 1. } else { ((time - at) / long).clamp(0., 1.) as f32 };
        let before = before.filter(|_| t < 1.);
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        p.rect_filled(r, 0., color::SKELETON);
        if let Some(old) = &before {
            picture(ui.ctx(), &p, Self::cover(old, r.size()).uv(filling(r)), r);
            ui.ctx().request_repaint();
        }
        picture(ui.ctx(), &p, Self::cover(&now, r.size()).uv(filling(r)).tint(Color32::WHITE.gamma_multiply(if before.is_some() { t } else { 1. })), r);
        ui.ctx().data_mut(|d| d.insert_temp(id, (now, before, at)));
    }

    /// The playing song on the wall, with its controls.
    fn large_tile(&mut self, ui: &mut egui::Ui, r: Rect, track: &Track) {
        self.large_cover(ui, r, track);
        let open = ui.interact(Rect::from_min_max(r.min, Pos2::new(r.right(), r.bottom() - 170.)), egui::Id::new("large-tile"), egui::Sense::click());
        open.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Open Now Playing"));
        if open.on_hover_cursor(egui::CursorIcon::PointingHand).tip("Open Now Playing (Ctrl+L)").clicked() { let ctx = ui.ctx().clone(); self.open_full_player(&ctx); }
        let edge = if r.width() > 440. { 28. } else { 20. };
        let inner = Rect::from_min_max(Pos2::new(r.left() + edge, r.top()), Pos2::new(r.right() - edge, r.bottom() - edge + 4.));
        let gone: f32 = ui.ctx().data(|d| d.get_temp(egui::Id::new("dock-shown"))).unwrap_or(0.);
        let title = if r.width() > 440. { 40. } else if r.width() > 360. { 30. } else { 24. };
        let play = if r.width() > 440. { 68. } else { 56. };
        if gone > 0.99 { return; }
        ui.multiply_opacity(1. - gone);
        foot(&ui.painter().with_clip_rect(ui.clip_rect().intersect(r)), r, inner.bottom() - play - 38., title);
        self.big_controls(ui, inner, track, title, play, false);
    }

    /// Title, artist, place in the song and the transport, from the foot of `r` upwards.
    fn big_controls(&mut self, ui: &mut egui::Ui, r: Rect, track: &Track, title: f32, play: f32, all: bool) {
        let ctx = ui.ctx().clone();
        let has_track = self.snapshot.current.is_some();
        let has_queue = has_track || !self.queue.tracks.is_empty();
        let row = r.bottom() - play * 0.5;
        let bar = Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - play - 22.), Vec2::new(r.width() + 8., size::HIT));
        let mut seek = ui.new_child(egui::UiBuilder::new().id_salt("large-seek").max_rect(bar));
        self.seek_bar(&mut seek, bar.width(), None);
        // The transport sits at the left; the rest of the player follows from the right.
        let step = if play > 60. { 52. } else { 44. };
        // In a small tile the volume and the queue matter more than shuffle and repeat.
        let whole = r.width() >= step * 3.1 + play + 44. + 2. * size::HIT_L + size::HIT - 16.;
        let mut x = r.left() + if whole { size::HIT * 0.5 - 8. + step * 0.9 } else { size::HIT_L * 0.5 - 8. };
        let y = row;
        if whole && centred(ui, "large-shuffle", Pos2::new(x - step * 0.9, y), size::HIT).add_enabled_ui(has_queue, |ui| icons::toggle(ui, Icon::Shuffle, if self.queue.shuffle { "Shuffle on" } else { "Shuffle off" }, self.queue.shuffle)).inner.clicked() { self.toggle_shuffle(); }
        if transport(&mut centred(ui, "large-previous", Pos2::new(x, y), size::HIT_L), -1, has_track, self.snapshot.playing).clicked() { self.skip(-1); }
        x += step * 0.65 + play * 0.5;
        let c = Pos2::new(x, y);
        if play_button(&mut centred(ui, "large-play", c, play), play, Color32::WHITE, theme::ink(&ctx), self.featured().is_some(), self.snapshot.playing).clicked() { self.play_pause(); }
        if self.loading() { loading_ring(ui, c, play * 0.5); }
        x += step * 0.65 + play * 0.5;
        if transport(&mut centred(ui, "large-next", Pos2::new(x, y), size::HIT_L), 1, has_track, self.snapshot.playing).clicked() { self.skip(1); }
        if whole {
            x += step * 0.9;
            self.repeat_button(&mut centred(ui, "large-repeat", Pos2::new(x, y), size::HIT), has_queue);
        }
        let mut end = r.right() - size::HIT * 0.5 + 8.;
        self.player_menu(&ctx, &mut centred(ui, "large-more", Pos2::new(end, y), size::HIT));
        end -= size::HIT_L;
        if end - x > 44. { self.queue_button(&mut centred(ui, "large-queue", Pos2::new(end, y), size::HIT), has_queue); end -= size::HIT_L; }
        if end - x > 44. { self.volume_button(&mut centred(ui, "large-volume", Pos2::new(end, y), size::HIT)); end -= size::HIT_L; }
        if all && end - x > 110. {
            let half = 2. * size::HIT + space::S;
            let mut more = ui.new_child(egui::UiBuilder::new().id_salt("large-song").max_rect(Rect::from_min_max(Pos2::new(end + size::HIT * 0.5 - half, y - size::HIT * 0.5), Pos2::new(end + size::HIT * 0.5, y + size::HIT * 0.5))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            self.song_buttons(&mut more, track);
        }
        // Times, artist and title over the bar.
        let over = bar.center().y - 16.;
        let times = if has_track && self.snapshot.duration > 0. { format!("{} / {}", crate::fmt(self.seeking.unwrap_or(self.position())), crate::fmt(self.snapshot.duration)) } else { String::new() };
        ui.painter().text(Pos2::new(r.right(), over - 4.), egui::Align2::RIGHT_BOTTOM, times, font(Type::Label), color::TEXT);
        let sub = if self.snapshot.preparing { "Preparing audio…".to_owned() } else { presentation::artist(track) };
        let name = lyrics::clean(track).0;
        let fresh = icons::fresh(&ctx, egui::Id::new("large-title"), &name);
        let rise = 12. * (1. - fresh);
        theme::paint_line(ui.painter(), Pos2::new(r.left(), over - 2. + rise), egui::Align2::LEFT_BOTTOM, &sub, egui::FontId::proportional(if all { 20. } else { 17. }), color::TEXT.gamma_multiply(fresh), r.width() - 110.);
        // A long title takes two smaller lines rather than losing its end.
        let foot = over - if all { 34. } else { 28. } + rise;
        let tone = color::TEXT.gamma_multiply(fresh);
        let whole = ui.painter().layout_no_wrap(name.clone(), egui::FontId::new(title, theme::strong()), tone).size().x <= r.width();
        if whole || crate::script::needs(&name) { theme::paint_line(ui.painter(), Pos2::new(r.left(), foot), egui::Align2::LEFT_BOTTOM, &name, egui::FontId::new(title, theme::strong()), tone, r.width()); }
        else {
            let mut job = egui::text::LayoutJob::simple(name, egui::FontId::new(title * 0.72, theme::strong()), tone, r.width());
            job.wrap.max_rows = 2;
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(Pos2::new(r.left(), foot - galley.size().y), galley, tone);
        }
    }

    /// Mosaic's Now Playing: the cover from edge to edge, and beside it the lyrics or what is next.
    pub(crate) fn mosaic_now(&mut self, ctx: &egui::Context, shell: &Shell, words: impl FnOnce(&mut Self, Rect), grown: f32) {
        let Some(track) = self.snapshot.current.clone().or_else(|| self.featured()) else {
            Self::region(ctx, "main", shell.page, egui::Margin::ZERO, |ui| {
                ui.add_space(shell.page.height() * 0.42);
                super::shell::empty_note(ui, Icon::Music, "Nothing playing", "Pick a song from Home or search to start listening.");
            });
            return;
        };
        let page = shell.page;
        // The cover gives way a little when the covers of the next songs stand beside it.
        let songs = ctx.animate_bool_with_time(egui::Id::new("mosaic-side"), self.next_beside, ctx.style().animation_time * 4.);
        let ease = songs * songs * (3. - 2. * songs);
        let part = 0.48 + 0.12 * ease;
        let left = Rect::from_min_max(page.min, Pos2::new(page.left() + (page.width() * part).round(), page.bottom()));
        // It grows out of the tile or the dock that it was opened from.
        let from = Rect::from_center_size(left.center(), left.size() * 0.86);
        let at = Rect::from_min_max(from.min + (left.min - from.min) * grown, from.max + (left.max - from.max) * grown);
        Self::region(ctx, "main", left, egui::Margin::ZERO, |ui| {
            ui.set_opacity(grown);
            self.large_cover(ui, at, &track);
            shade(ui.painter(), Rect::from_min_max(at.min, Pos2::new(at.right(), at.top() + 170.)), 120, 0);
            let edge = shell.side.min(48.);
            let title = (left.width() * 0.095).clamp(34., 78.);
            let inner = Rect::from_min_max(Pos2::new(left.left() + edge, left.top()), Pos2::new(left.right() - edge, left.bottom() - edge));
            foot(ui.painter(), at, inner.bottom() - 68. - 38., title);
            self.big_controls(ui, inner, &track, title, 68., true);
        });
        let right = Rect::from_min_max(Pos2::new(left.right(), page.top()), page.max);
        let top = shell.head.bottom() + space::L;
        Self::region(ctx, "mosaic-tabs", Rect::from_min_max(Pos2::new(right.left() + 32., top), Pos2::new(right.right() - 20., top + 44.)), egui::Margin::ZERO, |ui| {
            ui.set_opacity(grown);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                for (label, next) in [("Lyrics", false), ("Up next", true)] { if buttons::chip(ui, label, self.next_beside == next).clicked() { self.next_beside = next; } }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.spacing_mut().item_spacing.x = space::XS; self.lyrics_tools(ctx, ui, top + 44.); });
            });
        });
        let below = Rect::from_min_max(Pos2::new(right.left(), top + 44. + space::M), right.max);
        if !self.next_beside { return words(self, Rect::from_min_max(below.min + Vec2::new(20., 0.), below.max - Vec2::new(20., 12.))); }
        Self::region(ctx, "mosaic-next", below, egui::Margin::ZERO, |ui| {
            ui.set_opacity(ease);
            let start = match self.queue.cursor { Some(c) if self.snapshot.current.is_some() => c + 1, _ => 0 };
            let next: Vec<(usize, Track)> = self.queue.tracks.iter().cloned().enumerate().skip(start).collect();
            if next.is_empty() {
                ui.add_space(below.height() * 0.3);
                super::shell::empty_note(ui, Icon::Queue, "Nothing comes next", "Choose Play next or Add to queue from a song's menu.");
                return;
            }
            let columns = ((below.width() / 180.).round() as usize).clamp(2, 6);
            let side = below.width() / columns as f32;
            let mut play = None;
            egui::ScrollArea::vertical().id_salt("mosaic-next").auto_shrink([false, false]).show_viewport(ui, |ui, view| {
                ui.set_height(next.len().div_ceil(columns) as f32 * side);
                let origin = ui.min_rect().min;
                for (place, (index, track)) in next.iter().enumerate() {
                    let (row, column) = (place / columns, place % columns);
                    if (row + 1) as f32 * side < view.top() || row as f32 * side > view.bottom() { continue; }
                    let r = Rect::from_min_size(origin + Vec2::new(column as f32, row as f32) * side, Vec2::splat(side));
                    let mut spot = ui.new_child(egui::UiBuilder::new().id_salt(("next", *index)).max_rect(r));
                    if let Some(CardAction::Open) = self.tile(&mut spot, r, track) { play = Some(*index); }
                }
            });
            if let Some(i) = play { self.play_queued(i); }
        });
    }
}

/// Paints a picture that fills `r`, cut to the painter's own clip.
fn picture(ctx: &egui::Context, p: &egui::Painter, image: egui::Image<'_>, r: Rect) {
    if !r.intersects(p.clip_rect()) { return; }
    let options = image.image_options().clone();
    if let Ok(egui::load::TexturePoll::Ready { texture }) = image.load_for_size(ctx, r.size()) {
        egui::paint_texture_at(p, r, &options, &texture);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_place_on_the_wall_is_taken_once() {
        for width in [900., 1280., 1920., 2560.] {
            for large in [false, true] {
                let wall = Wall::new(width, 800., large);
                assert!((wall.side * wall.columns as f32 - width).abs() < 0.1 && (150. ..300.).contains(&wall.side), "{width}: {wall:?}");
                let rows = wall.rows(60);
                let seen: Vec<usize> = (0..rows).flat_map(|r| wall.row(r).map(|(i, _)| i).collect::<Vec<_>>()).collect();
                assert_eq!(seen, (0..seen.len()).collect::<Vec<_>>());
                assert!(seen.len() >= 60 && seen.len() < 60 + wall.columns);
            }
        }
    }
    #[test]
    fn few_covers_still_cover_a_large_screen() {
        let wall = Wall::new(2560., 1440., true).covering(41, 1440.);
        assert!(wall.side * 5. >= 1400. && wall.side * 3. <= 1440. && (41 + 4) / wall.columns >= 5, "{wall:?}");
        assert_eq!(Wall::new(1366., 768., true).covering(200, 768.), Wall::new(1366., 768., true));
    }
    #[test]
    fn a_square_cover_fills_any_shape() {
        for (w, h) in [(400., 400.), (700., 900.), (900., 500.)] {
            let part = filling(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h)));
            assert!((part.width() / part.height() - w / h).abs() < 0.001 && part.width() <= 1. && part.height() <= 1.);
        }
    }
}
