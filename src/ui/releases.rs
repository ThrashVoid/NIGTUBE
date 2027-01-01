//! The page with new albums and singles of the artists the person follows, and how they hear of them.
use crate::buttons::{self, Kind};
use crate::icons::Icon;
use crate::releases::{self, Release};
use crate::theme::{size, space, text, Type};
use crate::transfer::Side;
use crate::{NoticeAction, SkewPlay};
use eframe::egui::{self, Vec2};

impl SkewPlay {
    pub(crate) fn open_releases(&mut self) {
        self.full_player = false;
        self.show_page("releases");
    }
    /// Tells of what was found since the last time: in the window, and by Windows when it is out of sight.
    pub(crate) fn tell_releases(&mut self, ctx: &egui::Context) {
        if self.preview_path.is_some() { return; }
        let news = releases::news();
        if news.is_empty() || !releases::on() { return; }
        let words = releases::words(&news);
        #[cfg(windows)]
        if let Some(tray) = self.tray.as_ref().filter(|t| t.hidden() || !ctx.input(|i| i.focused)) { tray.tell("New music", &words); }
        #[cfg(not(windows))]
        let _ = ctx;
        self.show_notice(&words, Some(NoticeAction::Releases));
    }

    pub(crate) fn releases_page(&mut self, ui: &mut egui::Ui) {
        if let Some(found) = self.preview_fixture.as_ref().and_then(|f| f.get("releases")) { releases::pretend(serde_json::from_value(found.clone()).unwrap_or_default(), 42); }
        let (state, following) = (releases::state(), releases::following());
        let caption = if state.looking && state.of > 0 { format!("Looking at {} of {} artists…", (state.done + 1).min(state.of), state.of) } else if state.looking { "Looking for new music…".into() } else { match following { 0 => "Albums and singles of the artists you follow".to_owned(), 1 => "From the artist you follow".into(), n => format!("From the {n} artists you follow") } };
        super::page_header(ui, "New releases", Some(&caption), state.looking);
        let ready = self.preview_path.is_some() || Side::Spotify.ready() || Side::YouTube.ready();
        if ready {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::L;
                if ui.add_enabled_ui(!state.looking, |ui| buttons::pill(ui, Some(Icon::Refresh), "Look now", Kind::Secondary, Vec2::new(0., size::HIT_L))).inner.clicked() { releases::check(); }
                releases_switch(ui);
            });
            ui.add_space(space::L);
        }
        if !state.error.is_empty() { ui.add(egui::Label::new(text(format!("The last look didn't finish. {}", state.error), Type::Label)).wrap()); ui.add_space(space::L); }
        let found = releases::all();
        if found.is_empty() {
            ui.add_space(space::XXXL);
            if !ready {
                super::shell::empty_note(ui, Icon::Disc, "Hear of new music first", "Sign in, and albums and singles of the artists you follow show up here as they come out.");
                ui.add_space(space::L);
                ui.vertical_centered(|ui| if buttons::pill(ui, None, "Sign in with Google", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { self.sign_in(false); });
            } else if following == 0 && !state.looking { super::shell::empty_note(ui, Icon::Person, "You don't follow anyone yet", "Open an artist and press Follow. New albums and singles then show up here."); }
            else { super::shell::empty_note(ui, Icon::Disc, "Nothing new yet", "SkewPlay looks once a day while it is open, and tells you when something comes out."); }
            return;
        }
        let now = releases::now();
        let recent = found.partition_point(|r| r.at + 7 * 86_400 > now);
        let mut chosen = None;
        for (title, part) in [("This week", &found[..recent]), ("Earlier", &found[recent..])] {
            if part.is_empty() { continue; }
            super::home::shelf_title(ui, title);
            ui.add_space(space::M);
            let cards: Vec<_> = part.iter().map(card).collect();
            if let Some((action, i)) = self.cards(ui, &cards) { chosen = Some((action, part[i].album.clone())); }
            ui.add_space(space::L);
        }
        // Seen once the page is, and not while the window is out of sight.
        if ui.input(|i| i.focused) && self.preview_path.is_none() { releases::mark_seen(); }
        if let Some((action, album)) = chosen { self.row_action(action, album); }
    }
    /// The button that leads to the page, with how many are new.
    pub(crate) fn releases_button(&mut self, ui: &mut egui::Ui) {
        let new = releases::unseen();
        let label = if new > 0 { format!("New releases · {new}") } else { "New releases".into() };
        if buttons::pill(ui, Some(Icon::Disc), &label, if new > 0 { Kind::Primary } else { Kind::Secondary }, Vec2::new(0., size::HIT)).clicked() { self.open_releases(); }
    }
}
/// The same for Settings.
pub(crate) fn releases_row(ui: &mut egui::Ui) {
    let mut on = releases::on();
    if super::rows::Row::new("Tell me about new releases", "Once a day, looks for new albums and singles of the artists you follow on YouTube Music and Spotify.").more("You find them under Library, New releases.").switch(ui, &mut on) { releases::set_on(on); }
}
pub(crate) fn releases_switch(ui: &mut egui::Ui) {
    let mut on = releases::on();
    if buttons::switch(ui, &mut on, "Tell me about new releases").changed() { releases::set_on(on); }
}
/// The album as a card: who made it and the day it came out.
fn card(r: &Release) -> crate::model::Track {
    let artist = match releases::short(&r.day) { Some(day) => format!("{}, {day}", r.artist), None => r.artist.clone() };
    crate::model::Track { artist, ..r.album.clone() }
}
