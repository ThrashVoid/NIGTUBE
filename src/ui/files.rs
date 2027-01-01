//! "Music on this PC": the songs in the folders the person picked.
use crate::buttons::Tip;
use super::lists::{find_and_sort, Sort};
use crate::buttons::{self, Kind};
use crate::files;
use crate::icons::{self, Icon};
use crate::theme::{color, size, space, text, Type};
use crate::SkewPlay;
use eframe::egui::{self, Align, Layout, Vec2};
use std::path::Path;

/// How the list is narrowed and ordered, and what the view on screen was made from.
pub(crate) struct Shown { find: String, sort: Sort, made_from: Option<(u64, u64, String, Sort)> }
impl Default for Shown { fn default() -> Self { Self { find: String::new(), sort: Sort::Artist, made_from: None } } }

impl SkewPlay {
    pub(crate) fn open_files(&mut self) {
        self.show_page("files");
        self.look_for_files();
    }
    fn look_for_files(&self) {
        if self.preview_path.is_some() { return; }
        let ctx = self.tx.1.clone();
        files::look(move || ctx.request_repaint());
    }
    pub(crate) fn add_music_folder(&mut self, folder: &Path) {
        let ctx = self.tx.1.clone();
        files::set_folder(&folder.to_string_lossy(), true, move || ctx.request_repaint());
    }
    fn choose_music_folder(&self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || { let _ = tx.send(crate::Message::MusicFolder(crate::native::pick_music_folder())); });
    }
    /// Puts the songs in the view, so that they play, queue and scroll like any other list.
    fn fill_files(&mut self, all: &files::Files) {
        let key = (self.nav.view.id, all.version, self.files.find.clone(), self.files.sort);
        if self.preview_path.is_some() || self.files.made_from.as_ref() == Some(&key) { return; }
        let words = self.files.find.to_lowercase();
        let mut songs: Vec<_> = all.songs.iter().filter(|s| words.split_whitespace().all(|w| [&s.track.title, &s.track.artist, &s.track.album].iter().any(|t| t.to_lowercase().contains(w)))).collect();
        match self.files.sort {
            // That is how they come.
            Sort::Artist => {}
            Sort::Title => songs.sort_by_cached_key(|s| s.track.title.to_lowercase()),
            Sort::Newest => songs.sort_by_key(|s| std::cmp::Reverse(s.modified)),
        }
        self.nav.view.set_tracks(songs.into_iter().map(|s| s.track.clone()).collect());
        self.files.made_from = Some(key);
    }

    pub(crate) fn files_page(&mut self, ui: &mut egui::Ui) {
        let all = files::get();
        self.fill_files(&all);
        let count = self.nav.view.songs().len();
        let some = !all.folders.is_empty() || count > 0;
        let caption = if all.looking {
            // The count goes up while the search is on.
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            match files::read_so_far() { 0 => "Looking for music…".to_owned(), n => format!("Looking for music… {n} songs so far") }
        } else if count == 1 { "1 song".into() } else { format!("{count} songs") };
        super::page_header(ui, "Music on this PC", Some(&caption).filter(|_| some).map(|c| c.as_str()), all.looking);
        let mut start = None;
        if some {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                let tall = Vec2::new(0., size::HIT_L);
                if ui.add_enabled_ui(count > 0, |ui| buttons::pill(ui, Some(Icon::Play), "Play", Kind::Primary, tall)).inner.clicked() { start = Some(false); }
                if ui.add_enabled_ui(count > 1, |ui| buttons::pill(ui, Some(Icon::Shuffle), "Shuffle", Kind::Secondary, tall)).inner.clicked() { start = Some(true); }
                let folders = buttons::pill(ui, Some(Icon::Folder), "Folders", Kind::Ghost, tall);
                egui::Popup::menu(&folders).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| self.folders_menu(ui, &all.folders));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| find_and_sort(ui, &mut self.files.find, &mut self.files.sort, "Find a song"));
            });
            ui.add_space(space::L);
        }
        if count > 0 { self.view_tracks(ui); }
        else if !some {
            ui.add_space(space::XXXL);
            super::shell::empty_note(ui, Icon::Folder, "Play the music you already have", "Pick a folder with MP3, M4A, FLAC, OGG or WAV files. SkewPlay plays them where they are, and leaves the files as they are.");
            ui.add_space(space::L);
            self.folder_buttons(ui);
        } else if !all.looking {
            ui.add_space(space::XXXL);
            if self.files.find.trim().is_empty() { super::shell::empty_note(ui, Icon::Music, "No music in these folders", "SkewPlay plays MP3, M4A, FLAC, OGG and WAV files. Try another folder."); }
            else { super::shell::empty_note(ui, Icon::Search, "No songs found", "Try other words."); }
        }
        if let Some(shuffle) = start {
            if self.asks_list(0, shuffle) { return; }
            if shuffle && !self.queue.shuffle { self.queue.toggle_shuffle(); }
            let nth = if shuffle { (ui.input(|i| i.time) * 1000.) as usize % count.max(1) } else { 0 };
            if let Some(track) = self.nav.view.songs().get(nth).cloned() { self.play_selection(track); }
        }
    }
    /// The ways to add a folder, centred under the note on the empty page.
    fn folder_buttons(&mut self, ui: &mut egui::Ui) {
        let music = crate::native::music_dir();
        let tall = Vec2::new(0., size::HIT_L);
        ui.vertical_centered(|ui| {
            if let Some(folder) = music { if buttons::pill(ui, None, "Use my Music folder", Kind::Primary, tall).tip(folder.to_string_lossy()).clicked() { self.add_music_folder(&folder); } ui.add_space(space::XS); }
            if cfg!(windows) && buttons::pill(ui, Some(Icon::Plus), "Choose a folder…", Kind::Secondary, tall).clicked() { self.choose_music_folder(); }
        });
    }
    fn folders_menu(&mut self, ui: &mut egui::Ui, folders: &[String]) {
        ui.set_width(360.);
        for folder in folders {
            ui.horizontal(|ui| {
                ui.add_space(space::M);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icons::button(ui, Icon::Close, "Stop showing this folder").clicked() {
                        let ctx = self.tx.1.clone();
                        files::set_folder(folder, false, move || ctx.request_repaint());
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(text(folder.as_str(), Type::Body).color(color::TEXT)).truncate()).tip(folder));
                });
            });
        }
        if !folders.is_empty() { buttons::menu_separator(ui); }
        if cfg!(windows) && buttons::menu_item(ui, Some(Icon::Plus), "Add a folder…").clicked() { self.choose_music_folder(); ui.close(); }
        if let Some(music) = crate::native::music_dir().filter(|m| !folders.iter().any(|f| Path::new(f) == m)) {
            if buttons::menu_item(ui, Some(Icon::Music), "Add my Music folder").clicked() { self.add_music_folder(&music); ui.close(); }
        }
        if buttons::menu_item(ui, Some(Icon::Refresh), "Look for new songs").clicked() { self.look_for_files(); ui.close(); }
    }
}
