//! Lights in Settings: which ones follow the album's colours, and how they are reached.
use crate::buttons::{self, Kind};
use super::rows::{self, Row};
use crate::lights::{address, Kind as Lamp, Linking, Status};
use crate::theme::{color, size, space, text, Type};
use crate::SkewPlay;
use eframe::egui::{self, Vec2};

impl SkewPlay {
    pub(crate) fn lights_settings(&mut self, ui: &mut egui::Ui) {
        if !ui.input(|i| i.pointer.any_down()) { self.lights.save(); }
        let before = self.lights.settings.clone();
        let s = &mut self.lights.settings;
        Row::new("Lights follow the album's colours", "Your keyboard, other RGB devices and lamps take the colours of the cover of the playing song.")
            .more("They go back to their own look when SkewPlay closes, or five minutes after the music stops.").switch(ui, &mut s.on);
        if !s.on {
            if before != *s { self.lights.changed(); }
            return;
        }
        // How each of them is doing changes by itself.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        Row::new("Pulse with the beat", "For keyboards, RGB devices and strips.").more("Hue lamps are too slow for it, and Spotify's songs have no beat that SkewPlay can hear.").switch(ui, &mut s.pulse);
        let mut percent = (s.brightness * 100.).round();
        if Row::new("Brightness of the lights", "").slider(ui, &mut percent, 10.0..=100.0, "%") { s.brightness = percent.round() / 100.; }
        if cfg!(windows) || self.preview_path.is_some() {
            let (words, tone) = doing(self.lights.status(Lamp::Windows), "Devices listed in Windows under Personalization, Dynamic Lighting.");
            Row::new("Lights that Windows controls", &words).tone(tone).more("Windows lets SkewPlay colour them only while its window is in front. For colours that stay while you do something else, use OpenRGB.").switch(ui, &mut self.lights.settings.windows);
        }
        let (words, tone) = doing(self.lights.status(Lamp::OpenRgb), "A free program for most RGB keyboards, mice, fans and memory, of any maker.");
        Row::new("OpenRGB", &words).tone(tone).more("Start OpenRGB, and press Start Server on its SDK Server page.").switch(ui, &mut self.lights.settings.openrgb);
        if self.lights.settings.openrgb && matches!(self.lights.status(Lamp::OpenRgb), Status::Failed(_)) && Row::new("Get OpenRGB", "It is free, from openrgb.org.").button(ui, "Open page", Kind::Secondary) { let _ = webbrowser::open("https://openrgb.org"); }

        let mut gone = None;
        for (i, strip) in self.lights.settings.wled.iter().enumerate() {
            let (words, tone) = doing(self.lights.status(Lamp::Wled), "");
            if Row::new(&format!("WLED strip at {strip}"), &words).tone(tone).button(ui, "Remove", Kind::Ghost) { gone = Some(i); }
        }
        if let Some(i) = gone { self.lights.settings.wled.remove(i); }
        Row::new("Add a WLED strip", "Its address is in the WLED app.").show(ui, 350., |ui| {
            let typed = address(&self.lights.strip).filter(|a| !self.lights.settings.wled.contains(a));
            if ui.add_enabled_ui(typed.is_some(), |ui| buttons::pill(ui, None, "Add", Kind::Secondary, Vec2::new(0., size::HIT_L))).inner.clicked() {
                if let Some(a) = typed { self.lights.settings.wled.push(a); self.lights.strip.clear(); }
            }
            super::services::field(ui, &mut self.lights.strip, "192.168.1.30", false);
        });
        rows::block(ui, "Philips Hue bridge lamps lights", |ui| { ui.label(text("Philips Hue", Type::Body)); self.bridge(ui); });
        if before != self.lights.settings { self.lights.changed(); }
    }
    fn bridge(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let wake = move || ctx.request_repaint();
        let now = self.lights.pairing.state();
        if let Linking::Rooms(address, rooms) = &now {
            note(ui, "Connected. Choose the room whose lamps follow. Only colour lamps that are on do, at the brightness they have.");
            ui.add_space(space::S);
            let chosen = rooms.iter().find(|r| r.0 == self.lights.settings.room && *address == self.lights.settings.bridge).map_or("Choose a room", |r| &r.1);
            buttons::select(ui, 240., chosen, "Room", |ui| for (id, name) in rooms {
                if buttons::select_option(ui, chosen == name, name).clicked() { (self.lights.settings.bridge, self.lights.settings.room) = (address.clone(), id.clone()); }
            });
            state(ui, self.lights.status(Lamp::Hue));
            ui.add_space(space::S);
            if buttons::pill(ui, None, "Disconnect", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { self.lights.forget_bridge(); }
            return;
        }
        if now == Linking::Waiting {
            ui.add_space(space::S);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::M;
                ui.add(egui::Spinner::new().size(14.).color(color::TEXT_3));
                ui.label(text("Looking for the bridge…", Type::Label));
            });
            return;
        }
        if !self.lights.settings.room.is_empty() {
            state(ui, self.lights.status(Lamp::Hue));
            ui.add_space(space::S);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                if buttons::pill(ui, None, "Change room", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.lights.rooms(wake); }
                if buttons::pill(ui, None, "Disconnect", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { self.lights.forget_bridge(); }
            });
            if let Linking::Failed(why) = &now { problem(ui, why); }
            return;
        }
        if let Linking::Found(address) = &now { self.lights.address = address.clone(); self.lights.pairing.reset(); }
        note(ui, "Press the round button on your Hue bridge, then Connect. Find asks Philips' website which bridge is on your network.");
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            super::services::field(ui, &mut self.lights.address, "Bridge address", false);
            if buttons::pill(ui, None, "Find", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { self.lights.search(wake.clone()); }
            let ready = !self.lights.address.trim().is_empty();
            if ui.add_enabled_ui(ready, |ui| buttons::pill(ui, None, "Connect", if ready { Kind::Primary } else { Kind::Secondary }, Vec2::new(0., size::HIT_L))).inner.clicked() { self.lights.pair(wake); }
        });
        if let Linking::Failed(why) = &now { problem(ui, why); }
    }
}

/// How a kind of lights is doing, or `else_` while it has nothing to say.
fn doing(status: Status, else_: &str) -> (String, egui::Color32) {
    match status {
        Status::Off => (else_.to_owned(), color::TEXT_3),
        Status::Waiting => ("Starts with the next song".into(), color::TEXT_2),
        Status::Looking => ("Looking for lights…".into(), color::TEXT_2),
        Status::Working(which) => (format!("Lit: {which}"), color::SUCCESS),
        Status::Failed(why) => (why, color::DANGER),
    }
}
fn state(ui: &mut egui::Ui, status: Status) {
    let (words, tint) = doing(status, "");
    if words.is_empty() { return; }
    ui.add_space(space::XS);
    ui.add(egui::Label::new(text(words, Type::Caption).color(tint)).wrap());
}
fn problem(ui: &mut egui::Ui, words: &str) { ui.add_space(space::XS); ui.add(egui::Label::new(text(words, Type::Caption).color(color::DANGER)).wrap()); }
fn note(ui: &mut egui::Ui, words: &str) { ui.add_space(space::XXS); ui.add(egui::Label::new(text(words, Type::Caption)).wrap()); }
