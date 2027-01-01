//! Lyrics on a PC that rests: the screen saver's view (see `saver`), and its settings.
use super::rows::Row;
use crate::buttons::Kind;
use crate::theme::{self, color};
use crate::SkewPlay;
use eframe::egui::{self, Align2, FontId, Pos2, Vec2};

impl SkewPlay {
    /// Everything that floats over the lyrics stays away here.
    pub(crate) fn alone_resting(&self) -> bool { self.saver.is_some() }

    /// The lyrics over the whole screen with the time in a corner, or a large clock when nothing
    /// plays. Ends as soon as someone is back, and Windows asks for the password then.
    pub(crate) fn resting_view(&mut self, ctx: &egui::Context) {
        if self.saver.as_mut().is_some_and(|s| s.disturbed(ctx)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        #[cfg(windows)]
        if let (Some(parent), Some(own)) = (crate::saver::desk(), self.desk_window) {
            // Nothing is drawn while nobody can see it, and it ends with the song's player.
            let seen = crate::saver::fill(own, parent);
            if seen.is_none() || self.snapshot.current.is_none() && ctx.input(|i| i.time) > 5. { ctx.send_viewport_cmd(egui::ViewportCommand::Close); return; }
            if seen == Some(false) { ctx.request_repaint_after(std::time::Duration::from_millis(500)); return; }
        }
        ctx.set_cursor_icon(egui::CursorIcon::None);
        if ctx.style().animation_time != if self.live { theme::MOTION } else { 0. } { ctx.style_mut(|s| theme::set_motion(s, self.live)); }
        theme::set_accent(ctx, self.accent);
        theme::set_glass(ctx, self.glass && self.shader.is_some());
        let screen = ctx.content_rect();
        let clock = crate::alarm::clock();
        let time = format!("{}:{:02}", clock / 3600, clock / 60 % 60);
        let over = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("resting-clock")));
        if self.snapshot.current.is_some() {
            let shell = super::shell::shell_layout(screen, self.look, false, 1.);
            self.full_player_view(ctx, screen, shell);
            // As a wallpaper it has the taskbar's clock beside it.
            if crate::saver::desk().is_none() {
                let edge = screen.height() * 0.045;
                theme::paint_line(&over, Pos2::new(screen.right() - edge, screen.top() + edge), Align2::RIGHT_TOP, &time, FontId::proportional((screen.height() * 0.03).max(22.)), if self.light_sheet && self.lyrics_style.moves() { egui::Color32::from_rgb(60, 56, 64) } else { color::TEXT_2 }, 300.);
            }
        } else {
            self.background(ctx, screen, &[]);
            // It wanders a little, so that it burns into no screen.
            let t = ctx.input(|i| i.time) as f32;
            let at = screen.center() + Vec2::new((t / 37.).sin() * screen.width() * 0.06, (t / 53.).cos() * screen.height() * 0.05);
            over.text(at, Align2::CENTER_CENTER, &time, FontId::new(screen.height() * 0.2, crate::theme::strong()), color::TEXT);
        }
    }

    pub(crate) fn resting_settings(&mut self, ui: &mut egui::Ui) {
        #[cfg(windows)]
        let mut on = crate::saver::is_ours();
        #[cfg(not(windows))]
        let mut on = false;
        if Row::new("Full-screen lyrics while the PC rests", "After a few minutes without you the lyrics fill the screen, and the PC is locked when you come back.")
            .more("This makes SkewPlay your screen saver. Switched off, the one you had returns. Windows lets no app draw on its own lock screen, where only the player's line can be.").switch(ui, &mut on) {
            #[cfg(windows)]
            { self.saver_before = crate::saver::set(on, &self.saver_before); self.save_preferences(); }
        }
        if Row::new("Lock now with lyrics", "Also by Ctrl Alt O, if shortcuts in any app are on.").button(ui, "Lock now", Kind::Secondary) { self.lock_with_lyrics(); }
    }
    pub(crate) fn lock_with_lyrics(&mut self) {
        #[cfg(windows)]
        crate::saver::lock_now();
    }
}
