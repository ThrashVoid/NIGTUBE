//! What an account can do with its library: go from a song to its artist and album, follow and
//! save them, and change its playlists.
use crate::buttons::Tip;
use crate::buttons::{self, Accessory, Kind};
use crate::icons::{self, Icon};
use crate::model::{Keep, Track};
use crate::theme::{color, font, size, space, text, Type};
use crate::{nav, Message, SkewPlay};
use eframe::egui::{self, Vec2};

/// Something to confirm, or to name, before it is done.
#[derive(Clone, PartialEq)]
pub(crate) enum Ask {
    Rename { id: String, name: String },
    Delete { id: String, name: String },
    ClearHistory,
    #[cfg(feature = "desktop")]
    ClearStats,
}

/// A change to one of the account's playlists, once YouTube Music has made it.
pub(crate) enum Edited {
    Renamed(String),
    Deleted,
    /// Took the song with this place in the playlist out.
    Removed(String),
}

impl SkewPlay {
    /// Opens the page of a song's artist, or of its album.
    pub(crate) fn go_to_credits(&mut self, track: Track, album: bool) {
        self.full_player = false;
        self.queue_open = false;
        // The artist's name is known; an album's may only be known once it is found.
        let title = if album { track.album.clone() } else { String::new() };
        let view = nav::View { title, ..nav::View::page("collection") };
        self.load_view(view, false, move || {
            #[cfg(feature = "desktop")] { crate::music::credits_page(&track, album) }
            #[cfg(not(feature = "desktop"))] { let _ = track; Err(String::new()) }
        });
    }

    pub(crate) fn copy_link(&mut self, id: &str) {
        self.tx.1.copy_text(crate::music::link(id));
        self.show_notice("Link copied", None);
    }

    pub(crate) fn open_link(&mut self, id: &str) {
        #[cfg(feature = "desktop")] { let _ = webbrowser::open(&crate::music::link(id)); }
        #[cfg(not(feature = "desktop"))] { let _ = id; }
    }

    /// Follows the artist shown or saves the album or playlist, or stops doing so.
    fn toggle_keep(&mut self) {
        let Some(keep) = &mut self.nav.view.keep else { return };
        keep.on = !keep.on;
        let what = keep.clone();
        self.show_notice(match (what.artist(), what.on) { (true, true) => "Following this artist", (true, false) => "No longer following", (false, true) => "Saved to your library", (false, false) => "Removed from your library" }, None);
        #[cfg(feature = "desktop")]
        {
            let (tx, view) = (self.tx.clone(), self.nav.view.id);
            std::thread::spawn(move || if let Err(e) = crate::music::keep(&what) { let _ = tx.send(Message::Kept(view, Keep { on: !what.on, ..what }, e)); });
        }
    }

    /// The buttons after Play and Shuffle: follow or save, and the page's menu.
    pub(crate) fn page_buttons(&mut self, ui: &mut egui::Ui) {
        let height = Vec2::new(0., size::HIT_L + 2.);
        if let Some(keep) = self.nav.view.keep.clone().filter(|k| self.library || k.id.starts_with("spotify:")) {
            let label = match (keep.artist(), keep.on) { (true, true) => "Following", (true, false) => "Follow", (false, true) => "Saved", (false, false) => "Save" };
            let tip = if keep.artist() { "Artists you follow are in your library" } else if keep.id.starts_with("spotify:") { "Keeps it in your Spotify library" } else { "Keeps it in your YouTube Music library" };
            if buttons::pill(ui, Some(if keep.on { Icon::Check } else { Icon::Plus }), label, if keep.on { Kind::Secondary } else { Kind::Ghost }, height).tip(tip).clicked() { self.toggle_keep(); }
        }
        let view = &self.nav.view;
        let history = view.page == "history";
        let id = view.focus.as_ref().map(|t| t.id.clone()).filter(|id| id.starts_with("browse:"));
        let songs = view.songs().len();
        if id.is_none() && songs == 0 { return; }
        let online = view.songs().iter().any(crate::downloadable);
        let spotify = view.songs().first().is_some_and(Track::is_spotify);
        let more = icons::sized(ui, Icon::More, "More actions", false, size::HIT_L + 2., size::ICON_S);
        egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| {
            ui.set_min_width(210.);
            if songs > 0 && buttons::menu_item(ui, Some(Icon::Queue), "Add all to queue").clicked() {
                ui.close();
                let mut list = self.nav.view.songs().to_vec();
                #[cfg(feature = "desktop")] if self.asks(crate::together::Ask::Add(list.clone(), false)) { return; }
                if let Some(first) = self.queue.tracks.first().or(list.first()).map(Track::is_spotify) { list.retain(|t| t.is_spotify() == first); }
                if list.is_empty() { self.show_notice("Spotify's songs and other music can't share a queue. Press Play to start a new one.", None); return; }
                self.queue.extend(list);
                #[cfg(feature = "desktop")] crate::native::warm(self.queue.upcoming());
                self.show_notice("Added to the queue", Some(crate::NoticeAction::Queue));
            }
            if (online && self.library || spotify) && buttons::menu_item(ui, Some(Icon::Plus), "Add all to playlist…").clicked() {
                ui.close();
                let list = self.nav.view.songs().iter().filter(|t| t.is_spotify() == spotify && (spotify || crate::downloadable(t))).cloned().collect();
                self.add_to_playlist(list);
            }
            if let Some(id) = &id {
                if crate::model::on_spotify(id) && buttons::menu_item(ui, Some(Icon::Link), "Open in Spotify").clicked() { ui.close(); self.open_link(id); }
                if buttons::menu_item(ui, Some(Icon::Link), "Copy link").clicked() { ui.close(); self.copy_link(id); }
                #[cfg(feature = "desktop")]
                if self.nav.view.own || self.nav.view.keep.is_none() && id.starts_with("browse:spotify:playlist:") && songs > 0 {
                    let to = crate::transfer::Side::of(&Track { id: id.clone(), ..Default::default() }).other();
                    if buttons::menu_item(ui, Some(Icon::Forward), &format!("Move to {}…", to.name())).clicked() { ui.close(); self.move_playlist(Track { id: id.clone(), title: self.nav.view.title.clone(), ..Default::default() }); }
                }
                if self.nav.view.own {
                    let name = self.nav.view.title.clone();
                    buttons::menu_separator(ui);
                    if buttons::menu_item(ui, Some(Icon::Edit), "Rename…").clicked() { ui.close(); self.ask = Some(Ask::Rename { id: id.clone(), name: name.clone() }); }
                    if buttons::menu_row(ui, Some(Icon::Trash), "Delete playlist…", Accessory::None, true).clicked() { ui.close(); self.ask = Some(Ask::Delete { id: id.clone(), name }); }
                }
            }
            if history {
                buttons::menu_separator(ui);
                if buttons::menu_row(ui, Some(Icon::Trash), "Clear history…", Accessory::None, true).clicked() { ui.close(); self.ask = Some(Ask::ClearHistory); }
            }
        });
    }

    /// Takes a song out of the list shown: the account's playlist, or the listening history.
    pub(crate) fn remove_from_list(&mut self, track: Track) {
        if self.nav.view.page == "history" {
            self.recent.retain(|r| r.track.id != track.id);
            self.nav.view.tracks.retain(|t| t.id != track.id);
            #[cfg(feature = "desktop")] crate::native::save_history(&self.recent);
            return;
        }
        #[cfg(feature = "desktop")]
        if self.nav.view.page == "smart-list" { self.leave_out(&track); return; }
        let Some(list) = self.nav.view.focus.as_ref().map(|t| t.id.clone()) else { return };
        #[cfg(feature = "desktop")]
        self.edit(move || crate::music::remove_from_playlist(&list, &track).map(|()| Edited::Removed(track.entry)));
        #[cfg(not(feature = "desktop"))]
        let _ = list;
    }

    #[cfg(feature = "desktop")]
    fn edit(&self, change: impl FnOnce() -> Result<Edited, String> + Send + 'static) {
        let (tx, view) = (self.tx.clone(), self.nav.view.id);
        std::thread::spawn(move || { let _ = tx.send(Message::Edited(view, change())); });
    }

    /// Shows a finished change on the page it was made from, wherever that is now.
    pub(crate) fn edited(&mut self, view: u64, done: Result<Edited, String>) {
        let done = match done { Ok(done) => done, Err(e) => { self.error = e; return; } };
        let shown = self.nav.view.id == view;
        let words = match &done { Edited::Renamed(name) => format!("Renamed to “{name}”"), Edited::Deleted => "Playlist deleted".into(), Edited::Removed(_) => "Removed from the playlist".into() };
        self.show_notice(&words, None);
        if let Some(page) = self.nav.find(view) {
            match &done {
                Edited::Renamed(name) => { page.title = name.clone(); if let Some(focus) = &mut page.focus { focus.title = name.clone(); } }
                Edited::Removed(entry) => page.tracks.retain(|t| t.entry != *entry),
                Edited::Deleted => {}
            }
        }
        if shown && matches!(done, Edited::Deleted) { self.go_back(); }
        if self.nav.view.page == "library" { self.open_library(crate::model::Kind::Playlists); }
    }

    /// The window that confirms or names something.
    pub(crate) fn ask_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.ask.take() else { return };
        let (mut open, mut go) = (true, false);
        let modal = egui::Modal::new(egui::Id::new("ask")).frame(super::overlays::dialog_frame(ctx)).backdrop_color(egui::Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(380.);
            let (title, words, button) = match &ask {
                Ask::Rename { .. } => ("Rename playlist", String::new(), "Rename"),
                Ask::Delete { name, .. } => ("Delete playlist?", format!("“{name}” will be deleted from your YouTube account, on every device. The songs themselves stay on YouTube Music."), "Delete"),
                Ask::ClearHistory => ("Clear listening history?", "SkewPlay forgets the songs you played on this computer. The history in your YouTube account is not changed.".into(), "Clear"),
                #[cfg(feature = "desktop")]
                Ask::ClearStats => ("Clear listening stats?", "SkewPlay forgets every song, artist and hour it counted, of all years. Recaps of those years can't be made any more.".into(), "Clear"),
            };
            super::overlays::dialog_title(ui, title, "", &mut open);
            let mut ready = true;
            if let Ask::Rename { name, .. } = &mut ask {
                let input = crate::buttons::field(ui, egui::TextEdit::singleline(name).id(egui::Id::new("rename-playlist")).char_limit(150).desired_width(356.).margin(egui::Margin::symmetric(16, 9)).font(font(Type::Body)));
                if ui.memory(|m| m.focused().is_none()) && !input.lost_focus() { input.request_focus(); }
                ready = !name.trim().is_empty();
                go = ready && input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            } else {
                ui.add(egui::Label::new(text(words, Type::Body).color(color::TEXT_2)).wrap());
            }
            ui.add_space(space::XL);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                if ui.add_enabled_ui(ready, |ui| buttons::pill(ui, None, button, Kind::Primary, Vec2::new(0., size::HIT_L))).inner.clicked() { go = true; }
                if buttons::pill(ui, None, "Cancel", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() { open = false; }
            });
        });
        if go { self.answered(ask); } else if open && !modal.should_close() { self.ask = Some(ask); }
    }

    fn answered(&mut self, ask: Ask) {
        match ask {
            Ask::ClearHistory => {
                self.recent.clear();
                if self.nav.view.page == "history" { self.nav.view.tracks.clear(); }
                #[cfg(feature = "desktop")] crate::native::save_history(&self.recent);
                self.show_notice("Listening history cleared", None);
            }
            #[cfg(feature = "desktop")]
            Ask::ClearStats => self.clear_stats(),
            #[cfg(feature = "desktop")]
            Ask::Rename { id, name } => { let name = name.trim().to_owned(); self.edit(move || crate::music::rename_playlist(&id, &name).map(|()| Edited::Renamed(name))); }
            #[cfg(feature = "desktop")]
            Ask::Delete { id, .. } => self.edit(move || crate::music::delete_playlist(&id).map(|()| Edited::Deleted)),
            #[cfg(not(feature = "desktop"))]
            _ => {}
        }
    }
}
