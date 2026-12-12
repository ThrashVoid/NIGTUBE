//! Account library actions: liking songs and editing playlists on YouTube Music.
use super::overlays::dialog_frame;
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::music::library::{self, Target};
use crate::theme::{color, size, space, text, Type};
use crate::{Message, Nigtube};
use eframe::egui::{self, Color32, Vec2};

/// Set each frame while an editable playlist (one of the account's own, or Liked music) is
/// open, so song menus can offer "Remove from this playlist".
pub(crate) const EDITABLE_COLLECTION: &str = "editable-collection";

/// Results of library requests, sent back from worker threads.
pub(crate) enum LibraryEvent {
    /// Song id, the state that was requested, and whether YouTube Music accepted it.
    Liked(String, bool, Result<(), String>),
    LikesLoaded,
    Targets(String, Result<Vec<Target>, String>),
    /// A finished edit: the notice to show on success, the result, and whether the open
    /// playlist should be reloaded.
    Edited(String, Result<(), String>, bool),
    /// A playlist was created; reload the playlists page if it is open.
    Created(String, Result<String, String>),
}

/// "Add to playlist" picker for one song.
pub(crate) struct Picker {
    pub track: Track,
    pub targets: Option<Result<Vec<Target>, String>>,
    pub new_title: String,
}

impl Nigtube {
    fn library_ready(&mut self) -> bool {
        if self.snapshot.connected { return true; }
        self.show_notice("Connect YouTube Music to like songs and edit playlists");
        self.music_consent = true;
        false
    }

    fn library_task(&self, work: impl FnOnce() -> LibraryEvent + Send + 'static) {
        if self.preview_path.is_some() { return; }
        let tx = self.tx.clone();
        std::thread::spawn(move || { let _ = tx.send(Message::Library(work())); });
    }

    /// Likes or unlikes a song. The heart changes at once; it changes back if YouTube Music
    /// refuses.
    pub(crate) fn toggle_like(&mut self, track: &Track) {
        if track.id.starts_with("browse:") || !self.library_ready() { return; }
        let liked = !library::is_liked(&track.id);
        library::remember_like(&track.id, liked);
        let id = track.id.clone();
        #[cfg(feature = "desktop")]
        self.library_task(move || { let result = library::set_like(&id, liked); LibraryEvent::Liked(id, liked, result) });
        #[cfg(not(feature = "desktop"))]
        let _ = id;
    }

    /// Loads the account's liked songs once it connects, and the like state of each new song.
    pub(crate) fn library_follow(&mut self) {
        if !self.snapshot.connected || self.preview_path.is_some() { return; }
        if !self.likes_loaded {
            self.likes_loaded = true;
            #[cfg(feature = "desktop")]
            self.library_task(|| { let _ = library::load_liked(); LibraryEvent::LikesLoaded });
        }
        if let Some(track) = &self.snapshot.current {
            if self.like_checked != track.id && !track.id.starts_with("browse:") {
                self.like_checked = track.id.clone();
                #[cfg(feature = "desktop")]
                {
                    let id = track.id.clone();
                    self.library_task(move || { let _ = library::like_status(&id); LibraryEvent::LikesLoaded });
                }
            }
        }
    }

    pub(crate) fn open_playlist_picker(&mut self, track: Track) {
        if track.id.starts_with("browse:") || !self.library_ready() { return; }
        let id = track.id.clone();
        self.picker = Some(Picker { track, targets: None, new_title: String::new() });
        #[cfg(feature = "desktop")]
        self.library_task(move || { let result = library::targets(&id); LibraryEvent::Targets(id, result) });
        #[cfg(not(feature = "desktop"))]
        let _ = id;
    }

    pub(crate) fn remove_from_open_playlist(&mut self, track: Track) {
        if !self.library_ready() { return; }
        let playlist = self.collection_id.clone();
        let title = self.collection_title.clone();
        // Hide it straight away; a failed removal reloads the playlist.
        self.tracks.retain(|t| t.id != track.id);
        #[cfg(feature = "desktop")]
        self.library_task(move || {
            let result = library::remove(&playlist, &track.id);
            LibraryEvent::Edited(format!("Removed from {title}"), result, false)
        });
        #[cfg(not(feature = "desktop"))]
        let _ = (playlist, title);
    }

    pub(crate) fn rename_open_playlist(&mut self, title: String) {
        let title = title.trim().to_owned();
        if title.is_empty() || !self.library_ready() { return; }
        let playlist = self.collection_id.clone();
        self.collection_title = title.clone();
        #[cfg(feature = "desktop")]
        self.library_task(move || { let result = library::rename(&playlist, &title); LibraryEvent::Edited("Playlist renamed".into(), result, false) });
        #[cfg(not(feature = "desktop"))]
        let _ = playlist;
    }

    pub(crate) fn delete_open_playlist(&mut self) {
        if !self.library_ready() { return; }
        let playlist = self.collection_id.clone();
        let title = self.collection_title.clone();
        self.search(true);
        #[cfg(feature = "desktop")]
        self.library_task(move || { let result = library::delete(&playlist); LibraryEvent::Edited(format!("Deleted {title}"), result, false) });
        #[cfg(not(feature = "desktop"))]
        let _ = (playlist, title);
    }

    pub(crate) fn create_playlist(&mut self, title: String, first: Option<Track>) {
        let title = title.trim().to_owned();
        if title.is_empty() || !self.library_ready() { return; }
        #[cfg(feature = "desktop")]
        self.library_task(move || {
            let result = library::create(&title, first.as_ref().map(|t| t.id.as_str()));
            LibraryEvent::Created(title, result)
        });
        #[cfg(not(feature = "desktop"))]
        let _ = first;
    }

    pub(crate) fn library_event(&mut self, event: LibraryEvent) {
        match event {
            LibraryEvent::Liked(id, liked, result) => match result {
                Ok(()) => self.show_notice(if liked { "Added to Liked music" } else { "Removed from Liked music" }),
                Err(e) => {
                    library::remember_like(&id, !liked);
                    self.show_notice(&format!("Couldn't update Liked music: {e}"));
                }
            },
            LibraryEvent::LikesLoaded => {}
            LibraryEvent::Targets(id, result) => {
                if let Some(picker) = self.picker.as_mut().filter(|p| p.track.id == id) { picker.targets = Some(result); }
            }
            LibraryEvent::Edited(notice, result, reload) => match result {
                Ok(()) => {
                    self.show_notice(&notice);
                    if reload { self.reload_collection(); }
                }
                Err(e) => {
                    self.show_notice(&format!("YouTube Music didn't save that: {e}"));
                    self.reload_collection();
                }
            },
            LibraryEvent::Created(title, result) => match result {
                Ok(_) => {
                    self.show_notice(&format!("Created {title}"));
                    if self.page == "library" { self.search(true); }
                }
                Err(e) => self.show_notice(&format!("Couldn't create the playlist: {e}")),
            },
        }
    }

    /// Reloads the open playlist from YouTube Music, so the list matches the account again.
    fn reload_collection(&mut self) {
        if self.page != "collection" || self.collection_id.is_empty() { return; }
        let track = Track { id: format!("browse:{}", self.collection_id), title: self.collection_title.clone(), ..Default::default() };
        self.play(track, None);
    }

    pub(crate) fn playlist_picker(&mut self, ctx: &egui::Context) {
        let Some(picker) = self.picker.as_mut() else { return };
        let mut open = true;
        let mut add: Option<Target> = None;
        let mut create = false;
        egui::Modal::new(egui::Id::new("playlist-picker")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(420.);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(text("Add to playlist", Type::Title));
                    ui.add_space(space::XXS);
                    ui.label(text(&picker.track.title, Type::Label));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if icons::button(ui, Icon::Close, "Close").clicked() { open = false; }
                });
            });
            ui.add_space(space::L);
            match &picker.targets {
                None => { ui.horizontal(|ui| { ui.spinner(); ui.label(text("Loading your playlists…", Type::Label)); }); }
                Some(Err(e)) => { ui.add(egui::Label::new(text(e, Type::Label).color(color::DANGER())).wrap()); }
                Some(Ok(targets)) if targets.is_empty() => { ui.label(text("You don't have any playlists yet. Create one below.", Type::Label)); }
                Some(Ok(targets)) => {
                    egui::ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                        for target in targets {
                            let label = if target.contains { format!("{}  ✓", target.title) } else { target.title.clone() };
                            let row = buttons::menu_item(ui, Some(Icon::Library), &label);
                            let row = if target.contains { row.on_hover_text("Already in this playlist") } else { row };
                            if row.clicked() && !target.contains { add = Some(target.clone()); }
                        }
                    });
                }
            }
            ui.add_space(space::L);
            ui.label(text("New playlist", Type::Overline));
            ui.add_space(space::S);
            ui.horizontal(|ui| {
                let field = ui.add(egui::TextEdit::singleline(&mut picker.new_title).hint_text("Playlist name").desired_width(260.));
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ready = !picker.new_title.trim().is_empty();
                if ui.add_enabled_ui(ready, |ui| buttons::pill(ui, Some(Icon::Plus), "Create", Kind::Primary, Vec2::new(0., size::HIT))).inner.clicked() || (enter && ready) { create = true; }
            });
            ui.add_space(space::XS);
            ui.label(text("New playlists are private. You can change that on YouTube Music.", Type::Caption));
        });
        if let Some(target) = add {
            let track = picker.track.clone();
            open = false;
            #[cfg(feature = "desktop")]
            self.library_task(move || { let result = library::add(&target.id, &track.id); LibraryEvent::Edited(format!("Added to {}", target.title), result, false) });
            #[cfg(not(feature = "desktop"))]
            let _ = (target, track);
        }
        if create {
            let picker = self.picker.take().unwrap();
            self.create_playlist(picker.new_title, Some(picker.track));
            return;
        }
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.picker = None; }
    }

    /// Rename and delete controls for one of the account's own playlists.
    pub(crate) fn playlist_owner_controls(&mut self, ui: &mut egui::Ui) {
        if !library::editable(&self.collection_id) || library::bare(&self.collection_id) == "LM" { return; }
        let more = icons::button(ui, Icon::More, "Playlist options");
        egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_START).show(|ui| {
            ui.set_min_width(200.);
            if buttons::menu_item(ui, None, "Rename…").clicked() { self.renaming = Some(self.collection_title.clone()); ui.close(); }
            if buttons::menu_row(ui, Some(Icon::Trash), "Delete playlist", buttons::Accessory::None, true).clicked() { self.confirm_delete = true; ui.close(); }
        });
    }

    pub(crate) fn playlist_owner_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mut title) = self.renaming.take() {
            let mut keep = true;
            let mut save = false;
            egui::Modal::new(egui::Id::new("rename-playlist")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
                ui.set_width(380.);
                ui.label(text("Rename playlist", Type::Title));
                ui.add_space(space::L);
                let field = ui.add(egui::TextEdit::singleline(&mut title).desired_width(f32::INFINITY));
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { save = true; }
                ui.add_space(space::L);
                ui.horizontal(|ui| {
                    if buttons::pill(ui, None, "Save", Kind::Primary, Vec2::new(0., size::HIT)).clicked() { save = true; }
                    if buttons::pill(ui, None, "Cancel", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { keep = false; }
                });
            });
            if save { self.rename_open_playlist(title); } else if keep && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.renaming = Some(title); }
        }
        if self.confirm_delete {
            let mut close = false;
            egui::Modal::new(egui::Id::new("delete-playlist")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
                ui.set_width(380.);
                ui.label(text(&format!("Delete “{}”?", self.collection_title), Type::Title));
                ui.add_space(space::S);
                ui.add(egui::Label::new(text("This deletes the playlist from your YouTube account. The songs themselves aren't affected.", Type::Body)).wrap());
                ui.add_space(space::L);
                ui.horizontal(|ui| {
                    if buttons::pill(ui, Some(Icon::Trash), "Delete", Kind::Primary, Vec2::new(0., size::HIT)).clicked() { self.delete_open_playlist(); close = true; }
                    if buttons::pill(ui, None, "Cancel", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { close = true; }
                });
            });
            if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.confirm_delete = false; }
        }
    }
}
