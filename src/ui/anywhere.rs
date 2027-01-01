//! What works outside SkewPlay's own window: lyrics on the desktop, and shortcuts in any app.
use crate::hotkeys::{Act, Keys};
use super::rows::Row;
use crate::theme::{color, size, space, Type};
use crate::{buttons, SkewPlay};
use crate::buttons::Kind;
use eframe::egui::{self, Key, Vec2};

impl SkewPlay {
    /// Hands the desktop lyrics what they need, when it changed.
    #[cfg(windows)]
    pub(crate) fn tell_overlay(&mut self) {
        let Some(overlay) = &self.overlay else { return };
        if let Some((x, y)) = overlay.moved() { self.desktop_place.x = x; self.desktop_place.y = y; self.save_preferences(); }
        // All that can change what it shows, in short: this is asked every frame.
        let l = self.lyrics.as_ref().filter(|_| !self.lyrics_loading);
        let told = if !self.desktop_lyrics { String::new() } else {
            format!("{} {:?} {} {:?} {} {} {} {} {:?} {}", self.snapshot.current.as_ref().map(|t| t.id.as_str()).unwrap_or_default(), l.map(|l| (l.lines.as_ptr(), l.lines.len(), l.synced, l.roman.len())), self.native_lyrics,
                self.translation().map(|t| &t.to), self.censor, self.lyrics_offset, self.sound_delay(), self.desktop_moving, self.desktop_place, self.accent.map(|c| (c * 255.) as u8).map(|c| c.to_string()).join(","))
        };
        if told == self.overlay_told { return; }
        let words = self.desktop_lyrics.then(|| self.snapshot.current.clone()).flatten().map(|t| {
            let l = self.lyrics.as_ref().filter(|l| !self.lyrics_loading && l.synced && !l.instrumental);
            let lines = l.map(|l| l.lines.clone()).unwrap_or_default();
            let artist = crate::presentation::artist(&t);
            let title = crate::lyrics::clean(&t).0;
            let [r, g, b, _] = crate::theme::accent_from(self.accent).to_array();
            crate::overlay::Words {
                id: t.id.clone(), name: if artist.is_empty() { title } else { format!("{title} – {artist}") },
                under: if lines.is_empty() { Vec::new() } else { (0..lines.len()).map(|i| self.under(i).unwrap_or_default()).collect() },
                lines, offset: self.lyrics_offset - self.sound_delay() as f64 / 1000., sung: [r, g, b], rest: [246, 246, 250],
                place: self.desktop_place, moving: self.desktop_moving,
            }
        }).or_else(|| (self.desktop_lyrics && self.desktop_moving).then(|| crate::overlay::Words { rest: [246, 246, 250], sung: [246, 246, 250], place: self.desktop_place, moving: true, ..Default::default() }));
        if let Some(overlay) = &self.overlay { overlay.show(words); }
        self.overlay_told = told;
    }

    /// Keeps the card over games up to date.
    #[cfg(windows)]
    pub(crate) fn tell_hud(&mut self) {
        let Some(hud) = &self.hud else { return };
        let song = self.snapshot.current.as_ref().map(|t| {
            let [r, g, b, _] = crate::theme::accent_from(self.accent).to_array();
            crate::hud::Song {
                id: t.id.clone(), title: crate::lyrics::clean(t).0, artist: crate::presentation::artist(t), image: t.image.clone(), playing: self.snapshot.playing,
                liked: self.liked.get(&t.id).copied().unwrap_or(false), duration: self.snapshot.duration, volume: crate::audio::volume_percent(self.snapshot.volume) as f32, accent: [r, g, b],
            }
        });
        if song == self.hud_told { return; }
        hud.tell(song.clone());
        self.hud_told = song;
    }

    /// A shortcut was pressed, in whichever app.
    #[cfg(windows)]
    pub(crate) fn anywhere(&mut self, ctx: &egui::Context, act: Act) {
        let volume = crate::audio::volume_percent(self.snapshot.volume) as f32;
        if let Some(hud) = &self.hud {
            use crate::hud::Call;
            match act {
                Act::Card => hud.call(Call::Turn),
                Act::Louder | Act::Quieter if self.hud_glance => hud.call(Call::Loud),
                Act::Play | Act::Next | Act::Previous | Act::Like if self.hud_glance => hud.call(Call::Glance),
                _ => {}
            }
        }
        match act {
            Act::Card => {}
            Act::Play => self.play_pause(),
            Act::Next => self.skip(1),
            Act::Previous => self.skip(-1),
            Act::Louder => self.set_volume_percent((volume + 5.).min(100.)),
            Act::Quieter => self.set_volume_percent((volume - 5.).max(0.)),
            Act::Like => if let Some(track) = self.snapshot.current.clone() { self.toggle_like(track); },
            Act::Lyrics => { self.desktop_lyrics = !self.desktop_lyrics; self.desktop_moving = false; self.save_preferences(); }
            Act::Lock => self.lock_with_lyrics(),
            Act::Window => {
                let hidden = self.tray.as_ref().is_some_and(|t| t.hidden());
                if !hidden && ctx.input(|i| i.focused) { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)); } else if let Some(tray) = &self.tray { tray.open(); }
            }
        }
    }
    /// Tells Windows which shortcuts there are now. None of them while one is being picked, or
    /// the keys would do what they did before.
    pub(crate) fn tell_hotkeys(&self) {
        #[cfg(windows)]
        if let Some(h) = &self.hotkeys { h.set((self.hotkeys_on && self.picking.is_none()).then(|| self.hotkey_table.clone())); }
    }
    /// While a shortcut is being picked every key is for that. Returns whether one is.
    pub(crate) fn pick_keys(&mut self, ctx: &egui::Context) -> bool {
        let Some(act) = self.picking else { return false };
        let (pressed, held) = ctx.input_mut(|i| {
            let held = i.modifiers;
            let mut found = None;
            i.events.retain(|e| {
                let (key, m) = match e {
                    egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } => (*key, *modifiers),
                    // What the keys for copying and the like have already become.
                    egui::Event::Copy => (Key::C, held),
                    egui::Event::Cut => (Key::X, held),
                    egui::Event::Paste(_) => (Key::V, held),
                    egui::Event::Key { .. } | egui::Event::Text(_) => return false,
                    _ => return true,
                };
                found.get_or_insert((key, m));
                false
            });
            (found, held)
        });
        let Some((key, with)) = pressed else { return true };
        let bare = !with.any() && !held.any();
        if bare && key == Key::Escape { self.picking = None; }
        else if bare && matches!(key, Key::Backspace | Key::Delete) { self.hotkey_table.set(act, None); self.picking = None; }
        else if let Some(keys) = Keys::pressed(with, key) { self.hotkey_table.set(act, Some(keys)); self.picking = None; }
        if self.picking.is_none() { self.save_preferences(); self.tell_hotkeys(); }
        true
    }

    pub(crate) fn desktop_lyrics_settings(&mut self, ui: &mut egui::Ui) {
        let before = (self.desktop_lyrics, self.desktop_place);
        Row::new("Lyrics on the desktop", "The line being sung stands over your other windows while SkewPlay is behind them. Clicks go through it.")
            .more("It also shows over games set to borderless or windowed. A game in exclusive full screen hides it.").switch(ui, &mut self.desktop_lyrics);
        if self.desktop_lyrics {
            Row::new("Size of desktop lyrics", "").slider(ui, &mut self.desktop_place.size, 20.0..=90., "");
            let usual = crate::overlay::Place::default();
            Row::new("Place of desktop lyrics", if self.desktop_moving { "Drag the words where you want them, then press Done." } else { "" }).show(ui, 300., |ui| {
                let label = if self.desktop_moving { "Done" } else { "Move it" };
                if buttons::pill(ui, None, label, if self.desktop_moving { Kind::Primary } else { Kind::Secondary }, Vec2::new(0., size::HIT)).clicked() { self.desktop_moving = !self.desktop_moving; }
                if self.desktop_place != usual && buttons::pill(ui, None, "Usual place", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { self.desktop_place = usual; }
            });
        } else { self.desktop_moving = false; }
        if before != (self.desktop_lyrics, self.desktop_place) && !ui.input(|i| i.pointer.any_down()) { self.save_preferences(); }
    }

    pub(crate) fn hotkey_settings(&mut self, ui: &mut egui::Ui) {
        if Row::new("Shortcuts in any app", "These work whichever app you are in, also while SkewPlay is closed to the clock.").switch(ui, &mut self.hotkeys_on) { self.picking = None; self.save_preferences(); self.tell_hotkeys(); }
        if !self.hotkeys_on { return; }
        if Row::new("Show the song when a shortcut is used", "A small card comes up over a game or another app, with buttons to click. It goes by itself.")
            .more("It shows over games set to borderless or windowed. A game in exclusive full screen hides it.").switch(ui, &mut self.hud_glance) { self.save_preferences(); }
        #[cfg(windows)]
        let taken = self.hotkeys.as_ref().map(|h| h.taken()).unwrap_or_default();
        #[cfg(not(windows))]
        let taken: Vec<Act> = Vec::new();
        for act in Act::ALL {
            let picking = self.picking == Some(act);
            let clash = taken.contains(&act) && !picking;
            let words = Row::new(act.name(), if picking { "Hold Ctrl or Alt and press a key, or press a function key. Backspace takes the shortcut away, Esc leaves it." } else if clash { "Another app has these keys. Click to pick others." } else { "" });
            let Some((place, response)) = (if clash { words.tone(color::DANGER) } else { words }).press(ui, 190.) else { continue };
            let mut end = ui.new_child(egui::UiBuilder::new().id_salt(("hotkey", act.key())).max_rect(place).layout(egui::Layout::right_to_left(egui::Align::Center)));
            end.spacing_mut().item_spacing.x = space::S;
            match (picking, self.hotkey_table.get(act)) {
                (true, _) => { end.label(crate::theme::text("Press the keys", Type::Label)); }
                (_, None) => { end.label(crate::theme::text("None", Type::Label)); }
                (_, Some(keys)) => for cap in keys.caps().into_iter().rev() { buttons::keycap(&mut end, cap); },
            }
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, act.name()));
            if response.clicked() { self.picking = (!picking).then_some(act); response.surrender_focus(); self.tell_hotkeys(); }
        }
    }
}
