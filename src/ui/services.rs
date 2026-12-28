//! Discord and Last.fm: their part of Settings, and what they are told about the music.
use crate::buttons::{self, Kind};
use crate::theme::{color, font, size, space, text, Type};
use crate::{discord, lastfm, lyrics, presentation, translate, SkewPlay};
use eframe::egui::{self, Vec2};

/// The connections as the person set them up. The Last.fm key and secret are here only until
/// they are used to connect.
#[derive(Default)]
pub(crate) struct Services {
    pub discord: bool,
    pub discord_id: String,
    translation: String,
    pub spotify: super::spotify::Setup,
    key: String,
    secret: String,
    listening: lastfm::Listening,
}
impl Services {
    pub fn load(preferences: &serde_json::Value) -> Self {
        Self { discord: preferences["discord"].as_bool().unwrap_or(false), discord_id: preferences["discordId"].as_str().unwrap_or("").into(), ..Default::default() }
    }
    /// The Discord application to show songs under, if that is wanted and set up.
    fn application(&self) -> &str {
        let id = if discord::BUILT_IN.is_empty() { self.discord_id.trim() } else { discord::BUILT_IN };
        if self.discord && discord::plausible(id) { id } else { "" }
    }
}

impl SkewPlay {
    /// Tells Discord and Last.fm about the song, when there is something new.
    pub(crate) fn tell_services(&mut self) {
        if self.preview_path.is_some() || crate::trace::flag("--online-check") || crate::trace::flag("--bridge-check") { return; }
        let s = &self.snapshot;
        let started = s.current.as_ref().filter(|t| s.audio.loaded_track == t.id && !s.preparing);
        let sounding = s.playing && !s.waiting;
        let length = if s.duration > 0. { s.duration } else { started.map_or(0., |t| t.seconds as f64) };
        let now = lastfm::now();

        let song = started.filter(|_| s.playing).map(|t| {
            let speed = s.speed().max(0.1) as f64;
            let start = now as i64 - (s.position / speed).round() as i64;
            discord::Presence {
                title: lyrics::clean(t).0,
                artist: presentation::artist(t),
                album: t.album.clone(),
                image: t.image.clone(),
                start,
                end: if length > 0. { start + (length / speed).round() as i64 } else { 0 },
            }
        });
        discord::show(self.services.application(), song);

        let heard = started.map(|t| (t.id.as_str(), lastfm::Heard { artist: presentation::artist(t), title: lyrics::clean(t).0, album: t.album.clone(), seconds: length.round() as u64, at: now }));
        for news in self.services.listening.follow(heard, sounding.then_some(s.position), std::time::Instant::now()) { lastfm::tell(news); }
    }

    /// The key for translated lyrics, under their switch.
    pub(crate) fn translation_key(&mut self, ui: &mut egui::Ui) {
        ui.add_space(space::S);
        if translate::has_key() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::M;
                ui.label(text("Your Google key is saved", Type::Caption));
                if buttons::pill(ui, None, "Remove key", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { translate::set_key(""); self.set_translation(true, None); }
            });
            return;
        }
        note(ui, "Not needed. Only if the free translation often takes a break: a key from a Google Cloud project with the Cloud Translation API turned on. SkewPlay keeps it in Windows Credential Manager.");
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            field(ui, &mut self.services.translation, "Google API key", true);
            let ready = translate::plausible(self.services.translation.trim());
            if ui.add_enabled_ui(ready, |ui| buttons::pill(ui, None, "Save", if ready { Kind::Primary } else { Kind::Secondary }, Vec2::new(0., size::HIT_L))).inner.clicked() {
                translate::set_key(self.services.translation.trim());
                self.services.translation.clear();
                self.set_translation(true, None);
            }
            if buttons::pill(ui, None, "Get a key", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() { let _ = webbrowser::open(translate::NEW_KEY); }
        });
    }

    pub(crate) fn services_section(&mut self, ui: &mut egui::Ui) {
        ui.label(text("Discord", Type::BodyStrong));
        ui.add_space(space::XS);
        let before = (self.services.discord, self.services.discord_id.clone());
        buttons::switch(ui, &mut self.services.discord, "Show what's playing on Discord");
        note(ui, "Friends see the song, its artist and cover while it plays. It needs the Discord app to be open on this computer.");
        if self.services.discord {
            if discord::BUILT_IN.is_empty() {
                ui.add_space(space::S);
                note(ui, "Discord needs an application ID. Make an application named SkewPlay on Discord's page, then copy its Application ID here.");
                ui.add_space(space::S);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::S;
                    field(ui, &mut self.services.discord_id, "Application ID", false);
                    if buttons::pill(ui, None, "Open Discord's page", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { let _ = webbrowser::open(discord::NEW_APP); }
                });
            }
            ui.add_space(space::XS);
            let id = self.services.discord_id.trim();
            let (words, bad) = match discord::state() {
                _ if discord::BUILT_IN.is_empty() && id.is_empty() => (String::new(), false),
                _ if self.services.application().is_empty() => ("An application ID is a number with 17 to 20 digits.".into(), true),
                discord::State::Connected => ("Connected to Discord".into(), false),
                discord::State::Refused(why) => (format!("Discord says: {why}"), true),
                _ => ("Waiting for the Discord app…".into(), false),
            };
            if !words.is_empty() { ui.label(text(words, Type::Caption).color(if bad { color::DANGER } else { color::TEXT_2 })); }
        }
        if before != (self.services.discord, self.services.discord_id.clone()) { self.save_preferences(); }

        ui.add_space(space::XL);
        ui.label(text("Last.fm", Type::BodyStrong));
        note(ui, "Adds the songs you hear to your Last.fm history: after half a song, or four minutes. Songs heard offline are added later.");
        ui.add_space(space::S);
        let state = lastfm::state();
        match &state {
            lastfm::State::Connected(name) => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::M;
                    ui.label(text(format!("Connected as {name}"), Type::Body));
                    if buttons::pill(ui, None, "Disconnect", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { lastfm::disconnect(); }
                });
            }
            lastfm::State::Waiting => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::M;
                    ui.add(egui::Spinner::new().size(14.).color(color::TEXT_3));
                    ui.label(text("Allow SkewPlay on the Last.fm page in your browser…", Type::Label));
                    if buttons::pill(ui, None, "Cancel", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() { lastfm::cancel(); }
                });
            }
            lastfm::State::Off | lastfm::State::Failed(_) => {
                if !lastfm::built_in() {
                    note(ui, "Last.fm needs an API key and a shared secret. Its page gives you both once you name an application. SkewPlay keeps them in Windows Credential Manager.");
                    ui.add_space(space::S);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = space::S;
                        field(ui, &mut self.services.key, "API key", false);
                        field(ui, &mut self.services.secret, "Shared secret", true);
                    });
                    ui.add_space(space::S);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::S;
                    let ready = lastfm::built_in() || [&self.services.key, &self.services.secret].iter().all(|k| lastfm::plausible(k.trim()));
                    if ui.add_enabled_ui(ready, |ui| buttons::pill(ui, None, "Connect Last.fm", if ready { Kind::Primary } else { Kind::Secondary }, Vec2::new(0., size::HIT_L))).inner.clicked() {
                        let ctx = ui.ctx().clone();
                        lastfm::connect(&self.services.key, &self.services.secret, move || ctx.request_repaint());
                        self.services.key.clear();
                        self.services.secret.clear();
                    }
                    if !lastfm::built_in() && buttons::pill(ui, None, "Get a key", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() { let _ = webbrowser::open(lastfm::NEW_KEY); }
                });
                if let lastfm::State::Failed(why) = &state { ui.add_space(space::XS); ui.add(egui::Label::new(text(why, Type::Caption).color(color::DANGER)).wrap()); }
            }
        }
    }
}

pub(crate) fn field(ui: &mut egui::Ui, value: &mut String, hint: &str, secret: bool) {
    crate::buttons::field(ui, egui::TextEdit::singleline(value).id(egui::Id::new(hint)).password(secret).char_limit(64).desired_width(260.).margin(egui::Margin::symmetric(16, 9)).font(font(Type::Body)).hint_text(egui::RichText::new(hint).color(color::TEXT_2)));
}
fn note(ui: &mut egui::Ui, words: &str) {
    ui.add_space(space::XXS);
    ui.add(egui::Label::new(text(words, Type::Caption)).wrap());
}
