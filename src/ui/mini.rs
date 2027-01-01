//! The mini player: the window itself, shrunk to the song and its controls and kept above
//! other windows. Drag it anywhere; double-click it, or press Esc or Ctrl+M, to go back.
use super::shell::{loading_ring, transport};
use crate::icons::{self, Icon};
use crate::theme::{self, color, font, radius, size, space, Type};
use crate::{lyrics, presentation, script, singing::Singing, SkewPlay, MIN_WINDOW};
use eframe::egui::{self, Align, Layout, Pos2, Rect, Vec2, ViewportCommand, WindowLevel};

pub const MINI: [f32; 2] = [380., 128.];
/// How much taller it gets for the words of a song that has them.
const WORDS: f32 = 46.;

/// The window's size and place before it shrank.
#[derive(Clone, Copy, Default)]
pub struct Before { size: Option<Vec2>, at: Option<Pos2>, maximized: bool, /** Whether it has room for the words now. */ words: bool }

impl SkewPlay {
    pub(crate) fn toggle_mini(&mut self, ctx: &egui::Context) {
        let send = |command| ctx.send_viewport_cmd(command);
        if let Some(before) = self.mini.take() {
            send(ViewportCommand::WindowLevel(WindowLevel::Normal));
            send(ViewportCommand::Decorations(true));
            send(ViewportCommand::Resizable(true));
            send(ViewportCommand::InnerSize(before.size.unwrap_or(Vec2::new(1280., 800.))));
            send(ViewportCommand::MinInnerSize(MIN_WINDOW.into()));
            if let Some(at) = before.at { send(ViewportCommand::OuterPosition(at)); }
            if before.maximized { send(ViewportCommand::Maximized(true)); }
            // Windows knows its exact place, also the one under a maximized window.
            self.place_again = self.place.is_some();
            ctx.request_repaint();
            return;
        }
        self.window_moved();
        let (before, monitor) = ctx.input(|i| {
            let v = i.viewport();
            (Before { size: v.inner_rect.map(|r| r.size()), at: v.outer_rect.map(|r| r.min), maximized: v.maximized == Some(true), words: false }, v.monitor_size)
        });
        if Self::os_fullscreen(ctx) { send(ViewportCommand::Fullscreen(false)); }
        if before.maximized { send(ViewportCommand::Maximized(false)); }
        send(ViewportCommand::MinInnerSize(MINI.into()));
        send(ViewportCommand::Decorations(false));
        send(ViewportCommand::InnerSize(MINI.into()));
        send(ViewportCommand::Resizable(false));
        send(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        // The bottom right corner, clear of the taskbar.
        if let Some(monitor) = monitor { send(ViewportCommand::OuterPosition(Pos2::new(monitor.x - MINI[0] - 24., monitor.y - MINI[1] - 72.))); }
        // A maximized window's size is the screen's; going back maximizes it again anyway.
        self.mini = Some(if before.maximized { Before { size: None, at: None, maximized: true, words: false } } else { before });
    }

    /// Makes room for the words, or takes it away, when a song with or without them starts. The
    /// foot of the window stays where it is.
    fn mini_room(&mut self, ctx: &egui::Context) {
        let Some(mini) = self.mini.as_mut().filter(|_| !self.lyrics_loading) else { return };
        let has = self.snapshot.current.is_some() && self.lyrics.as_ref().is_some_and(|l| l.synced && !l.instrumental && !l.lines.is_empty());
        if std::mem::replace(&mut mini.words, has) == has { return; }
        let by = if has { WORDS } else { -WORDS };
        let size = Vec2::new(MINI[0], MINI[1] + if has { WORDS } else { 0. });
        let send = |command| ctx.send_viewport_cmd(command);
        send(ViewportCommand::MinInnerSize(MINI.into()));
        send(ViewportCommand::InnerSize(size));
        if let Some(at) = ctx.input(|i| i.viewport().outer_rect).map(|r| r.min) { send(ViewportCommand::OuterPosition(Pos2::new(at.x, (at.y - by).max(0.)))); }
    }
    /// The line being sung, filling as it is, in one row or two.
    fn mini_words(&mut self, ui: &egui::Ui, area: Rect) {
        let Some(lines) = self.lyrics.as_ref().map(|l| &l.lines) else { return };
        let time = self.lyrics_time();
        let Some(i) = lyrics::active_index(lines, time + super::float_lyrics::LEAD) else { return };
        let (line, next) = (&lines[i], lines.get(i + 1).map(|l| l.time));
        if line.text.trim().is_empty() { return; }
        let painter = ui.painter_at(area.expand(4.));
        let mut laid = script::Laid::new(&painter, &line.text, &egui::FontId::new(17., theme::strong()), area.width());
        if laid.size().y > area.height() { laid = script::Laid::new(&painter, &line.text, &egui::FontId::new(14., theme::strong()), area.width()); }
        let since = (time - line.time) as f32;
        let reached = Singing::of(line, next).reached(since);
        let clear = if self.live { ((since + super::float_lyrics::LEAD as f32) / 0.25).clamp(0., 1.) } else { 1. };
        let (sung, rest) = (theme::accent_from(self.accent), color::TEXT);
        let at = area.center() - laid.size() * 0.5 + Vec2::new(0., (1. - clear) * 6.);
        script::paint(&painter, &laid, at, &[], 0., |letter| {
            let t = ((reached - letter) / super::float_lyrics::FEATHER + 0.5).clamp(0., 1.);
            theme::mix(rest, sung, t).gamma_multiply(clear)
        });
        if self.live && self.snapshot.playing { ui.ctx().request_repaint(); }
    }

    pub(crate) fn mini_view(&mut self, ctx: &egui::Context, screen: Rect) {
        self.background(ctx, screen, &[(screen, 0.)]);
        Self::region(ctx, "mini", screen, egui::Margin::same(0), |ui| {
            // Everything that isn't a control moves the window.
            let area = ui.interact(screen, ui.id().with("mini-drag"), egui::Sense::click_and_drag());
            if area.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
            if area.double_clicked() { self.toggle_mini(ctx); return; }
            let track = self.snapshot.current.clone().or_else(|| self.snapshot.pending.clone());
            self.mini_room(ctx);
            let whole = screen.shrink(12.);
            let inner = Rect::from_min_size(whole.min, Vec2::new(whole.width(), whole.height().min(MINI[1] - 24.)));
            if whole.height() > inner.height() + WORDS * 0.5 { self.mini_words(ui, Rect::from_min_max(Pos2::new(whole.left(), inner.bottom() + 10.), whole.max)); }
            let cover = Rect::from_min_size(inner.min, Vec2::splat(inner.height()));
            ui.painter().rect_filled(cover, radius::M, color::SKELETON);
            match &track {
                Some(track) => Self::cover(track, cover.size()).corner_radius(radius::M).paint_at(ui, cover),
                None => icons::paint(ui.painter(), Rect::from_center_size(cover.center(), Vec2::splat(24.)), Icon::Music, color::TEXT_3),
            }
            let left = cover.right() + space::L;
            let (title, artist) = track.as_ref().map(|t| (lyrics::clean(t).0, presentation::artist(t))).unwrap_or(("Nothing playing".into(), String::new()));
            let width = inner.right() - size::HIT - space::XS - left;
            theme::paint_line(ui.painter(), Pos2::new(left, inner.top()), egui::Align2::LEFT_TOP, &title, font(Type::BodyStrong), color::TEXT, width);
            theme::paint_line(ui.painter(), Pos2::new(left, inner.top() + 19.), egui::Align2::LEFT_TOP, &artist, font(Type::Label), color::TEXT_2, width);
            let mut at = |centre: Pos2, side: f32, salt: &str| ui.new_child(egui::UiBuilder::new().id_salt(salt.to_owned()).max_rect(Rect::from_center_size(centre, Vec2::splat(side))).layout(Layout::left_to_right(Align::Center)));
            let mut open = at(Pos2::new(inner.right() - 12., inner.top() + 12.), size::HIT, "mini-open");
            let leave = icons::sized(&mut open, Icon::Expand, "Back to the full window (Esc)", false, size::HIT, 14.).clicked();
            // Transport, then the place in the song along the foot.
            let y = inner.bottom() - 34.;
            let middle = (left + inner.right()) * 0.5;
            let loaded = self.snapshot.current.is_some();
            let back = transport(&mut at(Pos2::new(middle - 48., y - 4.), size::HIT_L, "mini-back"), -1, loaded, self.snapshot.playing).clicked();
            let play = transport(&mut at(Pos2::new(middle, y - 4.), size::PLAY, "mini-play"), 0, loaded || self.featured().is_some(), self.snapshot.playing).clicked();
            let next = transport(&mut at(Pos2::new(middle + 48., y - 4.), size::HIT_L, "mini-next"), 1, loaded, self.snapshot.playing).clicked();
            if self.loading() { loading_ring(ui, Pos2::new(middle, y - 4.), size::PLAY * 0.5); }
            let times = font(Type::Caption);
            if loaded {
                ui.painter().text(Pos2::new(left, y - 4.), egui::Align2::LEFT_CENTER, crate::fmt(self.seeking.unwrap_or(self.position())), times.clone(), color::TEXT_3);
                if self.snapshot.duration > 0. { ui.painter().text(Pos2::new(inner.right(), y - 4.), egui::Align2::RIGHT_CENTER, crate::fmt(self.snapshot.duration), times, color::TEXT_3); }
            }
            let bar = Rect::from_min_max(Pos2::new(left, inner.bottom() - 4. - size::HIT * 0.5), Pos2::new(inner.right(), inner.bottom() - 4. + size::HIT * 0.5));
            let mut seek = ui.new_child(egui::UiBuilder::new().id_salt("mini-seek").max_rect(bar).layout(Layout::left_to_right(Align::Center)));
            self.seek_bar(&mut seek, bar.width(), None);
            if leave { self.toggle_mini(ctx); }
            if back { self.skip(-1); }
            if play { self.play_pause(); }
            if next { self.skip(1); }
        });
    }
}
