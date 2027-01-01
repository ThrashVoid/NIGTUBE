//! The Spotify page: setting it up step by step, then the account's music, apart from the rest.
use crate::buttons::{self, Kind};
use super::rows::Row;
use crate::icons::Icon;
use crate::model::{Kind as Of, Track};
use crate::spotify::{self, auth, Status};
use crate::theme::{self, color, radius, size, space, text, Type};
use crate::{nav, Message, SkewPlay};
use eframe::egui::{self, Vec2};

/// What the page shows: its key in the view, and its chip.
const TABS: [(&str, &str); 5] = [("home", "For you"), ("songs", "Liked songs"), ("playlists", "Playlists"), ("albums", "Albums"), ("artists", "Artists")];

/// The keys being typed in, until they are used, and how signing in goes.
#[derive(Default)]
pub(crate) struct Setup { client: Option<String>, key: String, waiting: bool, error: String, change_key: bool }

impl SkewPlay {
    /// The page shown is Spotify's, so searching looks there.
    pub(crate) fn beside_spotify(&self) -> bool {
        let view = &self.nav.view;
        view.page == "spotify" || view.page == "search" && view.search.place == crate::find::Place::Spotify || (view.page == "collection" && view.focus.as_ref().is_some_and(Track::is_spotify))
    }
    /// Whether this song can't join the queue: Spotify's stay apart from other music.
    pub(crate) fn queue_refuses(&self, track: &Track) -> bool {
        self.queue.tracks.first().is_some_and(|t| t.is_spotify() != track.is_spotify())
    }

    pub(crate) fn open_spotify(&mut self, tab: &str) {
        let again = self.nav.view.page == "spotify";
        let view = nav::View { query: tab.into(), ..nav::View::page("spotify") };
        if !auth::signed_in() || self.preview_path.is_some() {
            if again { self.nav.replace(view); } else { self.nav.open(view); }
            return;
        }
        spotify::wake();
        let kind = match tab { "songs" => Some(Of::Songs), "playlists" => Some(Of::Playlists), "albums" => Some(Of::Albums), "artists" => Some(Of::Artists), _ => None };
        self.load_view(view, again, move || match kind { Some(kind) => spotify::web::library(kind), None => spotify::web::home() });
    }

    pub(crate) fn spotify_page(&mut self, ui: &mut egui::Ui) {
        let signed_in = auth::signed_in() || self.preview_fixture.as_ref().is_some_and(|f| f["spotify"] == "in");
        let name = if self.preview_fixture.is_some() { self.nav.view.subtitle.clone() } else { spotify::web::account_name().unwrap_or_default() };
        let caption = if !signed_in { "Your library and playlists, up to lossless, with Spotify Premium".to_owned() } else if name.is_empty() { "Your Spotify library".into() } else { format!("Signed in as {name}") };
        super::page_header(ui, "Spotify", Some(&caption), signed_in && self.nav.view.loading);
        if !signed_in { self.spotify_sign_in(ui); return; }
        self.spotify_player_card(ui);
        let tab = self.nav.view.query.clone();
        let mut pick = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            for (key, label) in TABS { if buttons::chip(ui, label, tab == key).clicked() { pick = Some(key); } }
        });
        if let Some(key) = pick.filter(|k| *k != tab) { self.open_spotify(key); return; }
        if tab == "playlists" {
            ui.add_space(space::M);
            if buttons::pill(ui, Some(Icon::Shuffle), "Move a playlist", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.open_transfer(crate::transfer::Side::Spotify); }
        }
        ui.add_space(space::L);
        let view = &self.nav.view;
        if view.tracks.is_empty() && view.shelves.is_empty() {
            if view.loading { if tab == "songs" { super::lists::list_skeleton(ui, self.live, 6); } else { super::home::skeleton_shelves(ui, self.live, 2); } return; }
            ui.add_space(space::XXXL);
            super::shell::empty_note(ui, Icon::Music, if self.error.is_empty() { "Nothing here yet" } else { "Spotify couldn't be loaded" }, if self.error.is_empty() { "What you like, save and follow on Spotify shows up here. Search for anything from the field above." } else { "The reason is above." });
            ui.add_space(space::L);
            let again = ui.vertical_centered(|ui| buttons::pill(ui, Some(Icon::Refresh), "Try again", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked()).inner;
            if again { self.open_spotify(&tab); }
            return;
        }
        if !view.tracks.is_empty() { self.view_tracks(ui); }
        self.view_shelves(ui);
    }

    fn spotify_sign_in(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.label(text("Connect your Spotify account", Type::Title));
            note(ui, "Spotify asks everyone to register the app they use once. It takes about two minutes, needs no code, and needs Premium.");
            ui.add_space(space::L);
            step(ui, "1", "Open Spotify's page for apps, sign in there and press Create app. Any name and description will do.");
            indent(ui, |ui| if buttons::pill(ui, None, "Open Spotify's page", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { let _ = webbrowser::open(auth::DASHBOARD); });
            step(ui, "2", "Under Redirect URIs, add exactly this address. Then tick Web API and save.");
            indent(ui, |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::M;
                ui.label(text(auth::REDIRECT, Type::Body).family(egui::FontFamily::Monospace));
                if buttons::pill(ui, Some(Icon::Link), "Copy", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { ui.ctx().copy_text(auth::REDIRECT.into()); self.show_notice("Address copied", None); }
            }));
            step(ui, "3", "Copy the Client ID that Spotify now shows, and paste it here.");
            indent(ui, |ui| {
                let mut go = false;
                let setup = &mut self.services.spotify;
                let client = setup.client.get_or_insert_with(|| spotify::settings().client);
                if setup.waiting {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = space::M;
                        ui.add(egui::Spinner::new().size(14.).color(color::TEXT_3));
                        ui.label(text("Allow SkewPlay on the Spotify page in your browser…", Type::Label));
                        if buttons::pill(ui, None, "Cancel", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() { auth::cancel(); setup.waiting = false; }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = space::S;
                        super::services::field(ui, client, "Client ID", false);
                        let ready = auth::plausible(client.trim());
                        go = ui.add_enabled_ui(ready, |ui| buttons::pill(ui, None, "Sign in with Spotify", if ready { Kind::Primary } else { Kind::Secondary }, Vec2::new(0., size::HIT_L))).inner.clicked();
                    });
                    if !client.trim().is_empty() && !auth::plausible(client.trim()) { problem(ui, "A Client ID has 32 letters and digits."); }
                }
                if !setup.error.is_empty() { problem(ui, &setup.error); }
                if go {
                    let client = client.trim().to_owned();
                    (setup.waiting, setup.error) = (true, String::new());
                    spotify::set_settings(spotify::Settings { client: client.clone(), ..spotify::settings() });
                    let tx = self.tx.clone();
                    std::thread::spawn(move || { let _ = tx.send(Message::SpotifySignedIn(auth::sign_in(&client))); });
                }
            });
        });
        ui.add_space(space::L);
        note(ui, "Your password goes only to Spotify. The sign-in is kept in Windows Credential Manager.");
    }
    pub(crate) fn spotify_signed_in(&mut self, result: Result<(), String>) {
        self.services.spotify.waiting = false;
        match result {
            Ok(()) => { self.services.spotify.error.clear(); if self.nav.view.page == "spotify" { self.open_spotify("home"); } }
            Err(e) => self.services.spotify.error = e,
        }
    }

    /// What is still missing before songs can play here, or what is wrong with the player.
    fn spotify_player_card(&mut self, ui: &mut egui::Ui) {
        let shown = self.preview_fixture.as_ref().map(|f| f["spotify_player"].as_str().unwrap_or("ready").to_owned());
        let has_key = shown.as_ref().map_or_else(spotify::has_key, |s| s != "key");
        let status = match shown.as_deref() { Some("pairing") => Status::Pairing, Some(_) => Status::Ready, None => spotify::status() };
        if has_key && !self.services.spotify.change_key && matches!(status, Status::Off | Status::Starting | Status::Ready) { return; }
        card(ui, |ui| match status {
            _ if !has_key || self.services.spotify.change_key => {
                ui.label(text("Add Spotify's player", Type::Title));
                note(ui, "Songs play through Soloist, Spotify's own player for apps. It is lossless where your plan and the song are. SkewPlay downloads it from Spotify once you add a key.");
                ui.add_space(space::L);
                step(ui, "1", "Get your key on Spotify's page for Soloist.");
                indent(ui, |ui| if buttons::pill(ui, None, "Open the Soloist page", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { let _ = webbrowser::open(spotify::KEYS); });
                step(ui, "2", "Paste it here. It stays in Windows Credential Manager.");
                indent(ui, |ui| { ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::S;
                    let setup = &mut self.services.spotify;
                    crate::buttons::field(ui, egui::TextEdit::singleline(&mut setup.key).id(egui::Id::new("soloist-key")).password(true).char_limit(1200).desired_width(260.).margin(egui::Margin::symmetric(16, 9)).font(theme::font(Type::Body)).hint_text(egui::RichText::new("Soloist key").color(color::TEXT_2)));
                    let ready = spotify::plausible_key(setup.key.trim());
                    if ui.add_enabled_ui(ready, |ui| buttons::pill(ui, None, "Set up the player", if ready { Kind::Primary } else { Kind::Secondary }, Vec2::new(0., size::HIT_L))).inner.clicked() {
                        match spotify::set_key(setup.key.trim()) { Ok(()) => { (setup.change_key, setup.error) = (false, String::new()); spotify::wake(); } Err(e) => setup.error = e }
                        setup.key.clear();
                    }
                    if setup.change_key && buttons::pill(ui, None, "Cancel", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() { setup.change_key = false; setup.key.clear(); }
                }); });
            }
            Status::Downloading(part) => {
                ui.label(text("Downloading Spotify's player…", Type::Title));
                note(ui, &format!("{:.0}% · from Spotify, once every few weeks", part * 100.));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            Status::Pairing => {
                ui.label(text("One last step, in the Spotify app", Type::Title));
                note(ui, "Open the Spotify app on this computer, signed in to the same account. Play any song there, press the devices button at the bottom right, and pick:");
                ui.add_space(space::S);
                ui.label(text(spotify::name(), Type::Subhead).color(theme::accent(ui.ctx())));
                note(ui, "You only do this once. The Spotify app can stay closed afterwards.");
            }
            Status::Failed(why) => {
                ui.label(text("Spotify's player isn't running", Type::Title));
                note(ui, &why);
                ui.add_space(space::M);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::S;
                    if buttons::pill(ui, Some(Icon::Refresh), "Try again", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { spotify::wake(); }
                    if buttons::pill(ui, None, "Change key", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() { self.services.spotify.change_key = true; }
                });
            }
            _ => {}
        });
        if !self.services.spotify.error.is_empty() { problem(ui, &self.services.spotify.error); }
        ui.add_space(space::XL);
    }

    /// Spotify's part of Settings.
    pub(crate) fn spotify_settings(&mut self, ui: &mut egui::Ui) {
        if !auth::signed_in() {
            if Row::new("Spotify", "Play your Spotify library here, up to lossless. It needs Premium.").button(ui, "Set up Spotify", Kind::Secondary) { self.open_spotify("home"); }
            return;
        }
        let now = spotify::settings();
        let label = spotify::QUALITIES.iter().find(|(q, _)| *q == now.quality).map_or("Lossless", |(_, l)| l);
        Row::new("Spotify's sound quality", "Lossless needs a plan that includes it.").more("Songs that have no lossless version play at the best quality they have. A change interrupts the song for a moment.").select(ui, label, |ui| for (quality, label) in spotify::QUALITIES {
            if buttons::select_option(ui, quality == now.quality, label).clicked() { spotify::set_settings(spotify::Settings { quality, ..now.clone() }); }
        });
        let name = spotify::web::account_name().unwrap_or_default();
        Row::new("Spotify account", &if name.is_empty() { "Signed in".to_owned() } else { format!("Signed in as {name}") }).show(ui, 360., |ui| {
            if buttons::pill(ui, None, "Sign out", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { crate::native::leave_spotify(); auth::sign_out(); spotify::quit(); spotify::web::forget(); self.liked.clear(); }
            if spotify::has_key() && buttons::pill(ui, None, "Remove the player's key", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { if let Err(e) = spotify::set_key("") { self.error = e; } }
        });
    }
}

/// How good Spotify sounds. The player starts again to change it.
pub(crate) fn spotify_quality(ui: &mut egui::Ui) {
    let now = spotify::settings();
    ui.label(text("Spotify's sound quality", Type::BodyStrong));
    ui.add_space(space::S);
    let label = spotify::QUALITIES.iter().find(|(q, _)| *q == now.quality).map_or("Lossless", |(_, l)| l);
    buttons::select(ui, 240., label, "Spotify's sound quality", |ui| for (quality, label) in spotify::QUALITIES {
        if buttons::select_option(ui, quality == now.quality, label).clicked() { spotify::set_settings(spotify::Settings { quality, ..now.clone() }); }
    });
    note(ui, "Lossless needs a plan that includes it. Songs that have no lossless version play at the best quality they have. A change interrupts the song for a moment.");
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE.fill(theme::card().0).stroke(egui::Stroke::new(1_f32, theme::card().1)).corner_radius(radius::XL).inner_margin(egui::Margin::symmetric(24, 20)).show(ui, |ui| { ui.set_width(ui.available_width().min(720.)); add(ui); });
}
fn step(ui: &mut egui::Ui, number: &str, words: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = space::M;
        let (r, _) = ui.allocate_exact_size(Vec2::splat(24.), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 12., color::SPOT);
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, number, theme::font(Type::Caption), color::TEXT);
        ui.vertical(|ui| { ui.add_space(3.); ui.add(egui::Label::new(text(words, Type::Body)).wrap()); });
    });
    ui.add_space(space::S);
}
fn indent<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) {
    ui.horizontal(|ui| { ui.add_space(24. + space::M - ui.spacing().item_spacing.x); ui.vertical(add); });
    ui.add_space(space::L);
}
fn note(ui: &mut egui::Ui, words: &str) { ui.add_space(space::XXS); ui.add(egui::Label::new(text(words, Type::Label)).wrap()); }
fn problem(ui: &mut egui::Ui, words: &str) { ui.add_space(space::XS); ui.add(egui::Label::new(text(words, Type::Caption).color(color::DANGER)).wrap()); }
