//! Keyboard and mouse shortcuts, and the list of them shown in Settings.
use crate::theme::{color, font, size, space, Type};
use crate::{buttons, SkewPlay};
use eframe::egui::{self, Key, Modifiers, PointerButton, Vec2};

pub const SHORTCUTS: [(&str, &str); 18] = [
    ("Play or pause", "Space"),
    ("Next song", "Ctrl →"),
    ("Previous song", "Ctrl ←"),
    ("Forward or back 5 seconds", "→ ←"),
    ("Volume up or down", "Ctrl ↑ ↓"),
    ("Mute", "Ctrl 0"),
    ("Shuffle", "Ctrl S"),
    ("Repeat", "Ctrl R"),
    ("Queue", "Ctrl Q"),
    ("Now Playing and lyrics", "Ctrl L"),
    ("Mini player", "Ctrl M"),
    ("Visualizer in Now Playing", "V"),
    ("Lyric card in Now Playing", "C"),
    ("Full screen", "F11"),
    ("Search", "Ctrl K"),
    ("Settings", "Ctrl ,"),
    ("Afterglow or Mosaic", "Ctrl B"),
    ("Back or forward a page", "Alt ← →"),
];

impl SkewPlay {
    /// Shortcuts that work from anywhere. Those that would get in the way of typing, or of
    /// moving between controls with the arrow keys, wait until nothing has the focus.
    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        let key = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        let mini = self.mini.is_some();
        #[cfg(feature = "desktop")]
        if self.pick_keys(ctx) || self.tapping_keys(ctx) { return; }
        if key(Modifiers::COMMAND, Key::M) { self.toggle_mini(ctx); }
        if ctx.input(|i| i.pointer.button_clicked(PointerButton::Extra1)) && !mini && !self.full_player { self.go_back(); }
        if ctx.input(|i| i.pointer.button_clicked(PointerButton::Extra2)) && !mini && !self.full_player { self.go_forward(); }
        if ctx.wants_keyboard_input() || !self.intro_finished || egui::Popup::is_any_open(ctx) { return; }
        let playing = self.snapshot.current.is_some();
        if !mini {
            if key(Modifiers::ALT, Key::ArrowLeft) { if self.full_player { self.close_full_player(ctx); } else { self.go_back(); } }
            if key(Modifiers::ALT, Key::ArrowRight) && !self.full_player { self.go_forward(); }
            if key(Modifiers::COMMAND, Key::Comma) { self.go_to(ctx, "settings"); }
            if key(Modifiers::COMMAND, Key::B) { self.set_look(ctx, self.look.other()); }
            if key(Modifiers::COMMAND, Key::Q) { self.queue_open = !self.queue_open; }
            if key(Modifiers::COMMAND, Key::L) { if self.full_player { self.close_full_player(ctx); } else { self.open_lyrics(ctx); } }
        }
        #[cfg(feature = "desktop")]
        if playing && self.full_player && key(Modifiers::NONE, Key::V) { self.toggle_visual(ctx); }
        #[cfg(feature = "desktop")]
        if playing && self.full_player && key(Modifiers::NONE, Key::C) { self.open_cards(ctx); }
        if key(Modifiers::COMMAND, Key::S) { self.toggle_shuffle(); }
        if key(Modifiers::COMMAND, Key::R) { self.next_repeat(); }
        if key(Modifiers::COMMAND, Key::Num0) { self.toggle_mute(); }
        for (arrow, by) in [(Key::ArrowUp, 5.), (Key::ArrowDown, -5.)] {
            if key(Modifiers::COMMAND, arrow) { let now = crate::audio::volume_percent(self.snapshot.volume); self.set_volume_percent((now as f32 + by).clamp(0., 100.)); }
        }
        if playing && key(Modifiers::COMMAND, Key::ArrowRight) { self.skip(1); }
        if playing && key(Modifiers::COMMAND, Key::ArrowLeft) { self.skip(-1); }
        for (arrow, by) in [(Key::ArrowRight, 5.), (Key::ArrowLeft, -5.)] {
            if playing && self.snapshot.duration > 0. && key(Modifiers::NONE, arrow) {
                let to = (self.position() + by).clamp(0., (self.snapshot.duration - 1.).max(0.));
                self.seek(to);
            }
        }
        if key(Modifiers::NONE, Key::Space) { self.play_pause(); }
    }

    pub(crate) fn toggle_shuffle(&mut self) {
        #[cfg(feature = "desktop")] if self.hosts_own("order") { return; }
        self.queue.toggle_shuffle();
        #[cfg(feature = "desktop")] crate::native::warm(self.queue.upcoming());
    }
    pub(crate) fn next_repeat(&mut self) {
        #[cfg(feature = "desktop")] if self.hosts_own("order") { return; }
        self.queue.repeat = self.queue.repeat.next();
        #[cfg(feature = "desktop")] crate::native::warm(self.queue.upcoming());
    }
    pub(crate) fn set_volume_percent(&mut self, percent: f32) {
        let volume = crate::audio::volume_from_percent(percent.round() as _);
        self.snapshot.volume = volume;
        #[cfg(feature = "desktop")] crate::native::volume(volume);
    }
    /// Silences playback, or brings back the volume it had.
    pub(crate) fn toggle_mute(&mut self) {
        let now = crate::audio::volume_percent(self.snapshot.volume) as f32;
        if now >= 0.5 { self.unmuted = now; self.set_volume_percent(0.); } else { self.set_volume_percent(self.unmuted); }
    }
}

/// The shortcuts in as many columns as fit.
pub(crate) fn list(ui: &mut egui::Ui) {
    let words = SHORTCUTS.map(|s| s.0).join(" ") + " keyboard shortcuts keys";
    super::rows::block(ui, &words, |ui| {
    let columns = if ui.available_width() > 560. { 2 } else { 1 };
    let width = (ui.available_width() - space::XXL * (columns - 1) as f32) / columns as f32;
    let rows = SHORTCUTS.len().div_ceil(columns);
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rows as f32 * size::HIT), egui::Sense::hover());
    for (i, (what, keys)) in SHORTCUTS.iter().enumerate() {
        let at = area.min + Vec2::new((i / rows) as f32 * (width + space::XXL), (i % rows) as f32 * size::HIT);
        let row = egui::Rect::from_min_size(at, Vec2::new(width, size::HIT));
        crate::theme::paint_line(ui.painter(), row.left_center(), egui::Align2::LEFT_CENTER, what, font(Type::Body), color::TEXT, width - 110.);
        let mut end = ui.new_child(egui::UiBuilder::new().id_salt(("shortcut", i)).max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
        end.spacing_mut().item_spacing.x = space::XS;
        for part in keys.split(' ').rev() { buttons::keycap(&mut end, part); }
    }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_shortcut_is_listed_once() {
        let mut keys: Vec<_> = super::SHORTCUTS.iter().map(|s| s.1).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), super::SHORTCUTS.len());
    }
}
