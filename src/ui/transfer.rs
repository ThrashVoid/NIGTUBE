//! The window that moves a playlist between Spotify and YouTube Music: pick one, look at what was
//! found for it, and have the new playlist made.
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::transfer::{self, Job, Pair, Side, Stage};
use crate::SkewPlay;
use eframe::egui::{self, Align, Layout, Pos2, Rect, Vec2};
use std::sync::{Arc, Mutex};

type Lists = Arc<Mutex<Option<Result<Vec<Track>, String>>>>;
/// The window while it is open. The move itself is in `transfer` and outlives it.
pub(crate) struct Window { from: Side, lists: Lists }

const WIDTH: f32 = 520.;
/// What a click in the window asks for, done once nothing is being drawn.
enum Act { Pick(Track), Turn(Side), Again, Go, Save, Clear, Open(Track), SignIn(Side) }

impl SkewPlay {
    /// Opens the window on a move that is under way, or else to pick a playlist of `from`.
    pub(crate) fn open_transfer(&mut self, from: Side) {
        let lists = Lists::default();
        if transfer::job().is_none() { self.load_lists(from, &lists); }
        self.transfer = Some(Window { from, lists });
    }
    /// Opens it with the playlist already picked.
    pub(crate) fn move_playlist(&mut self, list: Track) {
        let from = Side::of(&list);
        if !from.other().ready() || transfer::job().as_ref().is_some_and(|j| j.stage != Stage::Done) { return self.open_transfer(from); }
        self.begin_transfer(list);
        self.transfer = Some(Window { from, lists: Lists::default() });
    }
    fn waker(&self) -> impl Fn() + Send + Sync + 'static { let ctx = self.tx.1.clone(); move || ctx.request_repaint() }
    fn begin_transfer(&self, list: Track) { transfer::start(list, self.waker()); }
    fn load_lists(&self, from: Side, into: &Lists) {
        if !from.ready() || self.preview_path.is_some() { return; }
        let (into, wake) = (into.clone(), self.waker());
        std::thread::spawn(move || { let found = transfer::lists(from); *into.lock().unwrap_or_else(|e| e.into_inner()) = Some(found); wake(); });
    }
    /// Says so when a move whose window was closed needs the person, or is done.
    pub(crate) fn transfer_news(&mut self) {
        let now = transfer::job().as_ref().map(|j| (j.name.clone(), j.stage, j.working()));
        let busy = now.as_ref().is_some_and(|n| n.2);
        if !std::mem::replace(&mut self.transfer_busy, busy) || busy || self.transfer.is_some() { return; }
        let Some((name, stage, _)) = now else { return };
        self.show_notice(&match stage { Stage::Check => format!("“{name}” is ready to check"), Stage::Done => format!("“{name}” has been moved"), _ => format!("Moving “{name}” has stopped") }, Some(crate::NoticeAction::Transfer));
    }

    pub(crate) fn transfer_dialog(&mut self, ctx: &egui::Context) {
        if let Some(job) = self.preview_fixture.as_ref().and_then(|f| f.get("transfer")).filter(|_| self.transfer.is_none()) {
            let job = job.clone();
            *transfer::job() = serde_json::from_value(job["job"].clone()).ok();
            let lists = Arc::new(Mutex::new(serde_json::from_value(job["lists"].clone()).ok().map(Ok)));
            self.transfer = Some(Window { from: Side::Spotify, lists });
        }
        let Some(window) = &self.transfer else { return };
        let (from, lists) = (window.from, window.lists.clone());
        let preview = self.preview_path.is_some();
        let (mut open, mut act) = (true, None);
        let modal = egui::Modal::new(egui::Id::new("transfer")).frame(super::overlays::dialog_frame(ctx)).backdrop_color(egui::Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(WIDTH);
            let tall = (ctx.content_rect().height() - 330.).clamp(120., 400.);
            match transfer::job().as_mut() {
                None => act = pick(ui, from, &lists, tall, &mut open, preview),
                Some(job) => act = progress(ui, job, tall, &mut open),
            }
        });
        let close = !open || modal.should_close();
        match act {
            Some(Act::Pick(list)) => self.begin_transfer(list),
            Some(Act::Turn(side)) => self.open_transfer(side),
            Some(Act::Again) => { transfer::clear(); self.open_transfer(from); }
            Some(Act::Go) => transfer::go(self.waker()),
            Some(Act::Save) => transfer::save(self.waker()),
            Some(Act::Clear) => { transfer::clear(); self.transfer = None; }
            Some(Act::Open(list)) => { transfer::clear(); self.transfer = None; self.full_player = false; self.open_collection(list); }
            Some(Act::SignIn(side)) => { self.transfer = None; match side { Side::Spotify => { self.full_player = false; self.open_spotify("home"); } Side::YouTube => self.sign_in(false) } }
            None => if close {
                // What is done or was never started is forgotten; the rest goes on.
                let done = transfer::job().as_ref().is_some_and(|j| j.stage == Stage::Done);
                if done { transfer::clear(); }
                self.transfer = None;
            }
        }
    }
}

/// The first page: from where, and which playlist.
fn pick(ui: &mut egui::Ui, from: Side, lists: &Lists, tall: f32, open: &mut bool, preview: bool) -> Option<Act> {
    let mut act = None;
    super::overlays::dialog_title(ui, "Move a playlist", "A copy is made on the other side. The playlist you pick stays as it is.", open);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        for side in [Side::Spotify, Side::YouTube] {
            if buttons::chip(ui, &format!("{} to {}", side.name(), side.other().name()), side == from).clicked() && side != from { act = Some(Act::Turn(side)); }
        }
    });
    ui.add_space(space::L);
    if let Some(side) = [from, from.other()].into_iter().find(|s| !s.ready()).filter(|_| !preview) {
        note(ui, &format!("Connect your {} account first. SkewPlay needs both sides to move a playlist.", side.name()));
        ui.add_space(space::M);
        if buttons::pill(ui, None, if side == Side::Spotify { "Set up Spotify" } else { "Sign in with Google" }, Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { act = Some(Act::SignIn(side)); }
        return act;
    }
    match lists.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        None => spinner(ui, "Loading your playlists…"),
        Some(Err(e)) => { problem(ui, e); ui.add_space(space::M); if buttons::pill(ui, Some(Icon::Refresh), "Try again", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { act = Some(Act::Turn(from)); } }
        Some(Ok(lists)) => list(ui, "transfer-lists", tall, lists.len(), size::ROW, |ui, i| if super::shell::compact_row(ui, &lists[i], size::ROW, false, &lists[i].id).clicked() { act = Some(Act::Pick(lists[i].clone())); }),
    }
    if from == Side::Spotify { ui.add_space(space::M); note(ui, "Spotify lets apps move the playlists you made yourself, so those you only follow aren't listed."); }
    act
}

/// The pages of a move that has begun.
fn progress(ui: &mut egui::Ui, job: &mut Job, tall: f32, open: &mut bool) -> Option<Act> {
    let mut act = None;
    let to = job.to.name();
    let found = job.songs.iter().filter(|p| p.sure).count();
    let doubt: Vec<usize> = (0..job.songs.len()).filter(|i| job.songs[*i].found.is_some() && !job.songs[*i].sure).collect();
    let missing: Vec<usize> = (0..job.songs.len()).filter(|i| job.songs[*i].found.is_none()).collect();
    let going = job.ids().len();
    match job.stage {
        Stage::Reading | Stage::Matching => {
            super::overlays::dialog_title(ui, &format!("Moving “{}”", short(&job.from.title)), &format!("To {to}"), open);
            if job.error.is_empty() {
                let (done, of) = (job.looked(), job.songs.len());
                if of == 0 { spinner(ui, "Reading the playlist…"); } else {
                    ui.label(text(format!("Looking for your songs on {to}… {done} of {of}"), Type::Body));
                    bar(ui, done as f32 / of as f32);
                }
                note(ui, if job.waiting.is_empty() { "You can close this window. SkewPlay goes on and tells you when it is ready." } else { &job.waiting });
            }
            foot(ui, job, &mut act, None);
        }
        Stage::Check => {
            super::overlays::dialog_title(ui, "Check the songs", &format!("{found} of {} found on {to}", job.songs.len()), open);
            ui.label(text("Name of the new playlist", Type::Caption));
            ui.add_space(space::XS);
            crate::buttons::field(ui, egui::TextEdit::singleline(&mut job.name).id(egui::Id::new("transfer-name")).char_limit(100).desired_width(WIDTH - 24.).margin(egui::Margin::symmetric(16, 9)).font(font(Type::Body)));
            // A low window has no room for two lists, so both groups share one there.
            if tall < 300. && !doubt.is_empty() && !missing.is_empty() {
                ui.add_space(space::S);
                note(ui, &format!("Pick the right ones of {} that may be other versions. {} at the end {} found.", doubt.len(), missing.len(), if missing.len() == 1 { "wasn't" } else { "weren't" }));
                ui.add_space(space::S);
                list(ui, "transfer-both", tall - 20., doubt.len() + missing.len(), PAIR, |ui, i| match doubt.get(i) {
                    Some(i) => pair_row(ui, &mut job.songs[*i]),
                    None => { let song = &job.songs[missing[i - doubt.len()]].song; super::shell::compact_row(ui, song, PAIR, false, &song.id); }
                });
            } else {
                if !doubt.is_empty() {
                    ui.add_space(space::L);
                    ui.label(text(if doubt.len() == 1 { "1 song may be another version".to_owned() } else { format!("{} songs may be other versions", doubt.len()) }, Type::BodyStrong));
                    note(ui, "Pick the ones that are right. Nothing is added from here by itself.");
                    ui.add_space(space::S);
                    let share = if missing.is_empty() { tall - 60. } else { (tall - 60.) * 0.6 };
                    list(ui, "transfer-doubt", share, doubt.len(), PAIR, |ui, i| pair_row(ui, &mut job.songs[doubt[i]]));
                }
                if !missing.is_empty() {
                    ui.add_space(space::L);
                    ui.label(text(if missing.len() == 1 { format!("1 song isn't on {to}") } else { format!("{} songs weren't found on {to}", missing.len()) }, Type::BodyStrong));
                    ui.add_space(space::S);
                    let share = if doubt.is_empty() { tall - 60. } else { (tall - 60.) * 0.4 };
                    list(ui, "transfer-missing", share, missing.len(), size::ROW, |ui, i| { let song = &job.songs[missing[i]].song; super::shell::compact_row(ui, song, size::ROW, false, &song.id); });
                }
            }
            if doubt.is_empty() && missing.is_empty() { ui.add_space(space::L); note(ui, "Every song was found."); }
            if job.lost > 0 { ui.add_space(space::S); note(ui, &lost(job.lost)); }
            let label = if going == 1 { "Move 1 song".to_owned() } else { format!("Move {going} songs") };
            foot(ui, job, &mut act, Some((&label, going > 0 && !job.name.trim().is_empty())));
        }
        Stage::Saving => {
            super::overlays::dialog_title(ui, &format!("Making “{}”", short(&job.name)), &format!("On {to}"), open);
            if job.error.is_empty() {
                ui.label(text(format!("{} of {going} songs added", job.added), Type::Body));
                bar(ui, job.added as f32 / going.max(1) as f32);
                if !job.waiting.is_empty() { note(ui, &job.waiting); }
            }
            foot(ui, job, &mut act, None);
        }
        Stage::Done => {
            super::overlays::dialog_title(ui, &format!("“{}” is on {to}", short(&job.name)), "Only you can see it", open);
            let left = job.songs.len() - job.songs.iter().filter(|p| p.take).count();
            ui.label(text(if job.added == 1 { "1 song was moved.".to_owned() } else { format!("{} songs were moved.", job.added) }, Type::Body));
            if left > 0 { note(ui, &if left == 1 { "1 song was left out.".to_owned() } else { format!("{left} songs were left out.") }); }
            ui.add_space(space::XL);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                if let Some(list) = job.result() { if buttons::pill(ui, None, "Open playlist", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { act = Some(Act::Open(list)); } }
                if buttons::pill(ui, None, "Move another", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() { act = Some(Act::Again); }
            });
        }
    }
    act
}

/// What went wrong, and the buttons at the end.
fn foot(ui: &mut egui::Ui, job: &Job, act: &mut Option<Act>, go: Option<(&str, bool)>) {
    if !job.error.is_empty() { problem(ui, &job.error); note(ui, "What is done so far is kept."); }
    ui.add_space(space::XL);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        if let Some((label, ready)) = go {
            if ui.add_enabled_ui(ready, |ui| buttons::pill(ui, None, label, Kind::Primary, Vec2::new(0., size::HIT_L))).inner.clicked() { *act = Some(Act::Save); }
        } else if !job.error.is_empty() && buttons::pill(ui, Some(Icon::Refresh), "Go on", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { *act = Some(Act::Go); }
        if buttons::pill(ui, None, "Cancel", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() { *act = Some(Act::Clear); }
    });
}

const PAIR: f32 = 64.;
/// A song and what was found for it, to tick.
fn pair_row(ui: &mut egui::Ui, pair: &mut Pair) {
    let Some(found) = &pair.found else { return };
    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), PAIR), egui::Sense::click());
    let (title, other) = (crate::lyrics::clean(&pair.song).0, crate::lyrics::clean(found).0);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, pair.take, format!("{title}: {other}")));
    buttons::surface(ui, r.expand2(Vec2::new(6., 0.)), &response, false, radius::M);
    let tick = Rect::from_center_size(Pos2::new(r.left() + 12., r.center().y), Vec2::splat(20.));
    let p = ui.painter();
    if pair.take { p.rect_filled(tick, 6., theme::accent(ui.ctx())); icons::paint(p, tick.shrink(4.), Icon::Check, theme::ink(ui.ctx())); } else { p.rect_stroke(tick, 6., egui::Stroke::new(1.5_f32, color::TEXT_3), egui::StrokeKind::Inside); }
    let cover = Rect::from_min_size(Pos2::new(tick.right() + space::M, r.center().y - 22.), Vec2::splat(44.));
    p.rect_filled(cover, radius::S, color::SKELETON);
    SkewPlay::cover(found, cover.size()).corner_radius(radius::S).paint_at(ui, cover);
    let x = cover.right() + space::M;
    let width = r.right() - x - space::S;
    let line = |t: &Track, title: &str| { let by = crate::presentation::artist(t); let long = if t.seconds > 0 { format!(" · {}", crate::fmt(t.seconds as f64)) } else { String::new() }; format!("{title} · {by}{long}") };
    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y - 1.), egui::Align2::LEFT_BOTTOM, &line(found, &other), font(Type::BodyStrong), color::TEXT, width);
    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y + 2.), egui::Align2::LEFT_TOP, &format!("for {}", line(&pair.song, &title)), font(Type::Label), color::TEXT_2, width);
    buttons::focus_ring(ui, &response, r, radius::M);
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { pair.take = !pair.take; }
}

/// A list that scrolls, of which only the rows in sight are laid out.
fn list(ui: &mut egui::Ui, id: &str, tall: f32, count: usize, row: f32, mut draw: impl FnMut(&mut egui::Ui, usize)) {
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, true]).max_height(tall.max(row)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.;
        let rows = super::visible_rows(ui, count, row + 2.);
        if rows.start > 0 { ui.add_space(rows.start as f32 * (row + 2.) - 2.); }
        for i in rows.clone() {
            ui.push_id(i, |ui| ui.horizontal(|ui| { ui.add_space(6.); ui.set_width(ui.available_width() - 22.); draw(ui, i); }));
        }
        let after = super::rows_after(count, rows.end, row + 2., 2.);
        if after > 0. { ui.add_space(after); }
    });
}
fn short(name: &str) -> String { if name.chars().count() > 34 { name.chars().take(32).collect::<String>() + "…" } else { name.to_owned() } }
fn lost(count: usize) -> String { if count == 1 { "1 more entry can't be moved: a file of your own, a podcast, or a song that is gone.".into() } else { format!("{count} more entries can't be moved: files of your own, podcasts, or songs that are gone.") } }
fn bar(ui: &mut egui::Ui, part: f32) {
    ui.add_space(space::S);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.), egui::Sense::hover());
    let part = ui.ctx().animate_value_with_time(ui.id().with("transfer-bar"), part.clamp(0., 1.), ui.style().animation_time * 3.);
    ui.painter().rect_filled(r, 3., color::SURFACE_STRONG);
    ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * part, r.height())), 3., theme::accent(ui.ctx()));
    ui.add_space(space::S);
}
fn spinner(ui: &mut egui::Ui, words: &str) { ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(14.).color(color::TEXT_3)); ui.label(text(words, Type::Label)); }); }
fn note(ui: &mut egui::Ui, words: &str) { ui.add_space(space::XXS); ui.add(egui::Label::new(text(words, Type::Label)).wrap()); }
fn problem(ui: &mut egui::Ui, words: &str) { ui.add(egui::Label::new(text(words, Type::Label).color(color::DANGER)).wrap()); }
