//! "Edit song info": titles, covers and the rest of what the person's own files say about
//! themselves. What is changed in the files, and how they are kept from harm, is in `songinfo`.
use crate::buttons::{self, Kind, Tip};
use crate::cover_loader;
use crate::files;
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::songinfo::{self, Cover, Info};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::SkewPlay;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicUsize, Ordering::Relaxed}, mpsc, Arc}};

/// A new cover: what goes into the file, and how it looks.
struct Picture { jpeg: Vec<u8>, shown: egui::ColorImage }
enum News {
    /// What the file says, when the window opens.
    Read(Result<Info, String>),
    Picture(Result<Option<Picture>, String>),
    Matches(Result<Vec<Track>, String>),
    /// The year of the album of a match, and the song's place on it.
    More(u64, String, String),
    /// The songs that were changed as they are now, how many others were not, and why.
    Saved(Vec<Track>, usize, String),
}
#[derive(PartialEq)]
enum Busy { No, Reading, Saving }
enum Matches { None, Looking, Found(Vec<Track>), Failed(String) }

/// The window while it is open.
pub(crate) struct Window {
    track: Track,
    path: PathBuf,
    /// What the file says; what the window began with, where a file without names goes by its
    /// own; and what is typed now.
    old: Info,
    first: Info,
    new: Info,
    cover: Cover,
    /// The new cover as it looks.
    shown: Option<egui::TextureHandle>,
    /// A cover is being read or fetched.
    fetching: bool,
    /// The other songs of its album, and whether they change as well.
    album: Vec<Track>,
    together: bool,
    matches: Matches,
    /// Counts the matches taken, so that a late answer to an earlier one is left aside.
    taken: u64,
    busy: Busy,
    /// Songs written so far.
    written: Arc<AtomicUsize>,
    error: String,
    /// Only a picture of the window for the looks.
    pretend: bool,
    news: (mpsc::Sender<News>, mpsc::Receiver<News>),
}
impl Window {
    /// There is something to save, and something the person did.
    fn changed(&self) -> bool { self.old != self.new || self.cover != Cover::Same }
    fn touched(&self) -> bool { self.first != self.new || self.cover != Cover::Same }
}

/// What the other songs of an album get of a change to one of them: whatever they share with it.
fn shared(other: &Info, old: &Info, new: &Info) -> Info {
    let same = |theirs: &str, was: &str, is: &str| if was != is && theirs.trim() == was.trim() { is.to_owned() } else { theirs.to_owned() };
    let all = |theirs: &str, was: &str, is: &str| if was != is { is.to_owned() } else { theirs.to_owned() };
    Info { artist: same(&other.artist, &old.artist, &new.artist), album: all(&other.album, &old.album, &new.album), year: all(&other.year, &old.year, &new.year), genre: all(&other.genre, &old.genre, &new.genre), ..other.clone() }
}
/// The songs on the same album: of that name, and in the same folder or by the same artist.
fn same_album(song: &Track, all: &[files::Song]) -> Vec<Track> {
    if song.album.trim().is_empty() { return Vec::new(); }
    let folder = |t: &Track| files::path_of(&t.id).and_then(|p| p.parent().map(Path::to_owned));
    let home = folder(song);
    all.iter().map(|s| &s.track).filter(|t| t.id != song.id && t.album == song.album && (t.artist == song.artist || folder(t) == home)).cloned().collect()
}
/// A song as its file describes it now.
fn fresh(path: &Path, id: &str) -> Track { Track { id: id.to_owned(), ..files::read(path).track } }
/// A picture's file made ready to be a cover.
fn prepare(bytes: &[u8]) -> Result<Picture, String> {
    let jpeg = std::panic::catch_unwind(|| cover_loader::jpeg(bytes, 1000)).ok().flatten().ok_or("SkewPlay can't read this picture. JPG, PNG and WebP files work.")?;
    let image = image::load_from_memory(&jpeg).map_err(|e| e.to_string())?.resize(480, 480, image::imageops::FilterType::Triangle).to_rgba8();
    let shown = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_flat_samples().as_slice());
    Ok(Picture { jpeg, shown })
}
fn from_file(path: &Path) -> Result<Picture, String> {
    let about = std::fs::metadata(path).map_err(|_| "This picture can't be opened.".to_owned())?;
    if !about.is_file() || about.len() > 64 << 20 { return Err("This isn't a picture SkewPlay can use.".into()); }
    prepare(&std::fs::read(path).map_err(|_| "This picture can't be opened.".to_owned())?)
}
/// "Daft Punk · 2013" has a year in it.
fn year(subtitle: &str) -> String { subtitle.split(|c: char| !c.is_ascii_digit()).find(|n| n.len() == 4 && (n.starts_with("19") || n.starts_with("20"))).unwrap_or_default().to_owned() }

const WIDTH: f32 = 700.;
const SIDE: f32 = 212.;
enum Act { Choose, Remove, Look, Take(usize, bool), Save, Reset }

impl SkewPlay {
    pub(crate) fn edit_song(&mut self, track: &Track) {
        let Some(path) = files::path_of(&track.id) else { return };
        let window = Window { track: track.clone(), path: path.clone(), old: Info::default(), first: Info::default(), new: Info::default(), cover: Cover::Same, shown: None, fetching: false, album: same_album(track, &files::get().songs), together: false, matches: Matches::None, taken: 0, busy: Busy::Reading, written: Default::default(), error: String::new(), pretend: false, news: mpsc::channel() };
        self.songedit = Some(window);
        self.ask_for(move || News::Read(std::panic::catch_unwind(|| songinfo::read(&path)).unwrap_or_else(|_| Err("This file is damaged, so SkewPlay leaves it alone.".into()))));
    }
    /// Does something for the window on another thread.
    fn ask_for(&self, work: impl FnOnce() -> News + Send + 'static) {
        let Some(window) = &self.songedit else { return };
        let (to, ctx) = (window.news.0.clone(), self.tx.1.clone());
        std::thread::spawn(move || { let _ = to.send(work()); ctx.request_repaint(); });
    }
    fn take_picture(&mut self, path: PathBuf) {
        if let Some(window) = &mut self.songedit { window.fetching = true; }
        self.ask_for(move || News::Picture(from_file(&path).map(Some)));
    }

    /// Takes in what other threads found.
    fn song_news(&mut self, ctx: &egui::Context) {
        while let Some(news) = self.songedit.as_ref().and_then(|w| w.news.1.try_recv().ok()) {
            let Some(window) = &mut self.songedit else { return };
            match news {
                News::Read(Ok(mut info)) => {
                    // What the list goes by when a file has no tags: its name.
                    window.old = info.clone();
                    if info.title.is_empty() { info.title = window.track.title.clone(); }
                    if info.artist.is_empty() && window.track.artist != "Unknown artist" { info.artist = window.track.artist.clone(); }
                    (window.first, window.new) = (info.clone(), info);
                    window.busy = Busy::No;
                }
                News::Read(Err(e)) => window.error = e,
                News::Picture(found) => {
                    window.fetching = false;
                    match found {
                        Ok(Some(picture)) => { window.error.clear(); window.shown = Some(ctx.load_texture("new-cover", picture.shown, egui::TextureOptions::LINEAR)); window.cover = Cover::Jpeg(picture.jpeg); }
                        Ok(None) => {}
                        Err(e) => window.error = e,
                    }
                }
                News::Matches(Ok(found)) => window.matches = Matches::Found(found),
                News::Matches(Err(e)) => window.matches = Matches::Failed(e),
                News::More(taken, year, number) => if taken == window.taken && window.busy == Busy::No {
                    if !year.is_empty() { window.new.year = year; }
                    if !number.is_empty() { window.new.number = number; }
                },
                News::Saved(songs, failed, why) => {
                    let (count, name) = (songs.len(), songs.first().map(|s| s.title.clone()).unwrap_or_default());
                    window.busy = Busy::No;
                    if count == 0 { window.error = if why.starts_with("Another app") && self.snapshot.current.as_ref().is_some_and(|c| c.id == window.track.id) { "The song couldn't be changed while it plays. Play another one, then save again.".into() } else { why }; return; }
                    self.songedit = None;
                    self.songs_renamed(songs);
                    let words = match (count, failed) { (1, 0) => format!("“{name}” saved"), (n, 0) => format!("{n} songs saved"), (n, f) => format!("{n} saved, {f} left as {}: {why}", if f == 1 { "it was" } else { "they were" }) };
                    self.show_notice(&words, None);
                    return;
                }
            }
        }
    }
    /// Shows songs by their new names and covers wherever they are on screen.
    fn songs_renamed(&mut self, songs: Vec<Track>) {
        for song in &songs {
            let change = |t: &mut Track| if t.id == song.id { *t = Track { entry: std::mem::take(&mut t.entry), ..song.clone() }; };
            self.nav.each(change);
            self.queue.tracks.iter_mut().for_each(change);
            self.recent.iter_mut().for_each(|r| change(&mut r.track));
            self.snapshot.current.iter_mut().chain(&mut self.snapshot.pending).for_each(change);
            crate::native::renamed(song);
            // Its cover's colours are found anew.
            self.art.remove(&song.id);
            if self.art_key == song.id { self.art_key.clear(); }
            if self.living.wanted == song.id { self.living.wanted.clear(); }
        }
        if let Some(song) = self.snapshot.current.clone().filter(|_| self.art_key.is_empty()) { self.select_art(&song); }
        crate::native::save_history(&self.recent);
        let ctx = self.tx.1.clone();
        files::look(move || ctx.request_repaint());
    }

    fn look_up(&mut self) {
        let Some(window) = &mut self.songedit else { return };
        window.matches = Matches::Looking;
        let words = format!("{} {}", window.new.artist.trim(), window.new.title.trim()).trim().to_owned();
        self.ask_for(move || News::Matches(if words.is_empty() { Err("Type a title or an artist first.".into()) } else { crate::music::search(&words, crate::model::Kind::Songs).map(|p| p.tracks.into_iter().filter(|t| !t.is_collection()).take(5).collect()).map_err(|e| e.to_string()) }));
    }
    /// Fills the window from one of the matches, or takes only its cover.
    fn take_match(&mut self, nth: usize, only_cover: bool) {
        let Some(window) = &mut self.songedit else { return };
        let Matches::Found(found) = &window.matches else { return };
        let Some(song) = found.get(nth).cloned() else { return };
        window.taken += 1;
        window.fetching = !song.image.is_empty();
        let taken = window.taken;
        if !only_cover {
            window.new.title = crate::lyrics::clean(&song).0;
            window.new.artist = crate::presentation::artist(&song);
            if !song.album.is_empty() { window.new.album = song.album.clone(); }
        }
        if !song.image.is_empty() {
            let url = Self::cover_url(&song, 768.);
            self.ask_for(move || News::Picture(cover_loader::bytes(&url).ok_or("This cover couldn't be fetched. Check your connection.".to_owned()).and_then(|b| prepare(&b)).map(Some)));
        }
        if !only_cover {
            self.ask_for(move || {
                let album = crate::music::credits_page(&song, true).unwrap_or_default();
                let number = album.tracks.iter().filter(|t| !t.is_collection()).position(|t| t.id == song.id || t.title.eq_ignore_ascii_case(&song.title)).map(|i| (i + 1).to_string()).unwrap_or_default();
                News::More(taken, year(&album.subtitle), number)
            });
        }
    }
    fn save_song(&mut self) {
        let Some(window) = &mut self.songedit else { return };
        window.busy = Busy::Saving;
        window.error.clear();
        window.written = Default::default();
        let others = if window.together { window.album.clone() } else { Vec::new() };
        let (track, path, old, new, cover, written) = (window.track.clone(), window.path.clone(), window.old.clone(), window.new.clone(), window.cover.clone(), window.written.clone());
        self.ask_for(move || save(&track, &path, &old, &new, &cover, &others, &written));
    }

    pub(crate) fn song_dialog(&mut self, ctx: &egui::Context) {
        if let Some(given) = self.preview_fixture.as_ref().and_then(|f| f.get("songedit")).filter(|g| g.is_object() && self.songedit.is_none()).cloned() {
            let say = |key: &str| given[key].as_str().unwrap_or_default().to_owned();
            let old = Info { title: say("title"), artist: say("artist"), album: say("album"), year: say("year"), genre: say("genre"), number: say("number") };
            let track = Track { id: "file:C:\\Users\\You\\Music\\Lumen Park\\03 - golden hours (final).mp3".into(), image: say("image"), ..Default::default() };
            let matches = serde_json::from_value(given["matches"].clone()).map_or(Matches::None, Matches::Found);
            self.songedit = Some(Window { path: files::path_of(&track.id).unwrap_or_default(), track, first: Info::default(), new: old.clone(), old: Info::default(), cover: Cover::Same, shown: None, fetching: false, album: vec![Track::default(); given["others"].as_u64().unwrap_or(0) as usize], together: false, matches, taken: 0, busy: if given["saving"] == true { Busy::Saving } else { Busy::No }, written: Default::default(), error: say("error"), pretend: true, news: mpsc::channel() });
        }
        if self.songedit.is_none() { return; }
        self.song_news(ctx);
        // A picture dropped on the window becomes the cover.
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
        if let Some(path) = dropped.filter(|_| self.songedit.as_ref().is_some_and(|w| w.busy == Busy::No)) { self.take_picture(path); }
        let Some(window) = &mut self.songedit else { return };
        let (mut open, mut act) = (true, None);
        let modal = egui::Modal::new(egui::Id::new("song-edit")).frame(super::overlays::dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(WIDTH.min(ctx.content_rect().width() - 80.));
            act = form(ui, window, &mut open);
        });
        // A click beside the window doesn't throw away what was typed.
        let stray = window.touched() && modal.backdrop_response.clicked();
        if window.busy != Busy::Saving && (!open || modal.should_close() && !stray) { self.songedit = None; return; }
        match act {
            Some(Act::Choose) => {
                let start = window.path.parent().map(Path::to_owned).unwrap_or_default();
                self.ask_for(move || News::Picture(match crate::native::pick_picture(&start) { Some(path) => from_file(&path).map(Some), None => Ok(None) }));
            }
            Some(Act::Remove) => { window.taken += 1; window.cover = Cover::None; window.shown = None; }
            Some(Act::Reset) => { window.taken += 1; window.new = window.first.clone(); window.cover = Cover::Same; window.shown = None; window.error.clear(); }
            Some(Act::Look) => self.look_up(),
            Some(Act::Take(nth, only_cover)) => self.take_match(nth, only_cover),
            Some(Act::Save) => self.save_song(),
            None => {}
        }
    }
}

/// Writes the song first, and the rest of its album only if that went well. Each file is whole
/// at every moment, whatever happens.
fn save(track: &Track, path: &Path, old: &Info, new: &Info, cover: &Cover, others: &[Track], written: &AtomicUsize) -> News {
    let write = |path: &Path, old: &Info, new: &Info| std::panic::catch_unwind(|| songinfo::write(path, old, new, cover)).unwrap_or_else(|_| Err("This file is damaged, so it was left as it is.".into()));
    if let Err(e) = write(path, old, new) { return News::Saved(Vec::new(), 0, e); }
    let (mut done, mut failed, mut why) = (vec![fresh(path, &track.id)], 0, String::new());
    written.fetch_add(1, Relaxed);
    for other in others {
        let Some(path) = files::path_of(&other.id) else { continue };
        let result = std::panic::catch_unwind(|| songinfo::read(&path)).unwrap_or_else(|_| Err("A file is damaged.".into())).and_then(|was| {
            let now = shared(&was, old, new);
            if now == was && *cover == Cover::Same { Ok(()) } else { write(&path, &was, &now) }
        });
        match result { Ok(()) => done.push(fresh(&path, &other.id)), Err(e) => { failed += 1; if why.is_empty() { why = e; } } }
        written.fetch_add(1, Relaxed);
    }
    News::Saved(done, failed, why)
}

fn form(ui: &mut egui::Ui, w: &mut Window, open: &mut bool) -> Option<Act> {
    let mut act = None;
    let name = w.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Windows' own paths have no name elsewhere, as in previews.
    let name = name.rsplit('\\').next().unwrap_or_default().to_owned();
    super::overlays::dialog_title(ui, "Edit song info", &name, open);
    let ready = w.busy == Busy::No;
    let width = ui.available_width();
    let tall = (ui.ctx().content_rect().height() - 250. - if w.error.is_empty() { 0. } else { 76. }).max(180.);
    egui::ScrollArea::vertical().id_salt("song-edit-fields").max_height(tall).show(ui, |ui| {
        ui.set_width(width);
        if !ready { ui.disable(); }
        // What was found comes first: one press fills in all the rest.
        if let Some(a) = matches(ui, w, width) { act = Some(a); }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = space::XL;
            ui.vertical(|ui| { ui.set_width(SIDE); if let Some(a) = cover(ui, w) { act = Some(a); } });
            ui.vertical(|ui| {
                let width = ui.available_width() - 12.;
                ui.spacing_mut().item_spacing = Vec2::new(space::M, 0.);
                line(ui, "Title", "title", &mut w.new.title, width);
                line(ui, "Artist", "artist", &mut w.new.artist, width);
                line(ui, "Album", "album", &mut w.new.album, width);
                ui.horizontal(|ui| {
                    let small = 92.;
                    ui.vertical(|ui| { ui.set_width(small); if line(ui, "Year", "year", &mut w.new.year, small) { w.new.year.retain(|c| c.is_ascii_digit() || c == '-'); w.new.year.truncate(10); } });
                    ui.vertical(|ui| { ui.set_width(small); if line(ui, "Track", "number", &mut w.new.number, small) { w.new.number.retain(|c| c.is_ascii_digit()); w.new.number.truncate(4); } });
                    ui.vertical(|ui| line(ui, "Genre", "genre", &mut w.new.genre, width - 2. * (small + space::M)));
                });
                if let Some(a) = look(ui, w) { act = Some(a); }
            });
        });
        if !w.album.is_empty() {
            ui.add_space(space::S);
            let words = match w.album.len() { 1 => "Change the other song of this album too".to_owned(), n => format!("Change the other {n} songs of this album too") };
            buttons::switch(ui, &mut w.together, &words).tip("They get the same album, year, genre and cover, as far as you changed them. Their titles stay.");
        }
    });
    if !w.error.is_empty() { ui.add_space(space::M); if super::banner(ui, &w.error, ready) { w.error.clear(); } }
    ui.add_space(space::L);
    ui.horizontal(|ui| {
        let tall = Vec2::new(0., size::HIT_L);
        let changed = w.changed();
        if ready && w.touched() && buttons::pill(ui, Some(Icon::Refresh), "Undo changes", Kind::Ghost, tall).clicked() { act = Some(Act::Reset); }
        if w.busy == Busy::Saving {
            ui.add(egui::Spinner::new().size(16.).color(color::TEXT_2));
            ui.add_space(space::S);
            let of = if w.together { w.album.len() + 1 } else { 1 };
            ui.label(text(if of > 1 { format!("Saving {} of {of}…", (w.written.load(Relaxed) + 1).min(of)) } else { "Saving…".into() }, Type::Body));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if ui.add_enabled_ui(ready && changed && !w.fetching, |ui| buttons::pill(ui, None, "Save", Kind::Primary, tall)).inner.clicked() { act = Some(Act::Save); }
            if ui.add_enabled_ui(w.busy != Busy::Saving, |ui| buttons::pill(ui, None, "Cancel", Kind::Ghost, tall)).inner.clicked() { *open = false; }
        });
    });
    act
}
/// One thing to type, under its name. True when it was changed.
fn line(ui: &mut egui::Ui, label: &str, id: &str, value: &mut String, width: f32) -> bool {
    ui.label(text(label, Type::Caption));
    ui.add_space(space::XS);
    let changed = buttons::field(ui, egui::TextEdit::singleline(value).id(egui::Id::new(("song-edit", id))).char_limit(300).desired_width(width - 32.).margin(egui::Margin::symmetric(16, 8)).font(font(Type::Body))).changed();
    ui.add_space(space::M);
    changed
}
/// The cover, which a click or a picture dropped on it replaces.
fn cover(ui: &mut egui::Ui, w: &Window) -> Option<Act> {
    let mut act = None;
    let (r, response) = ui.allocate_exact_size(Vec2::splat(SIDE), egui::Sense::click());
    theme::art_shadow(ui.painter(), r, radius::L, 16.);
    ui.painter().rect_filled(r, radius::L, color::SKELETON);
    let none = w.cover == Cover::None || w.cover == Cover::Same && w.track.image.is_empty();
    match &w.shown {
        Some(new) => egui::Image::new(new).fit_to_exact_size(r.size()).corner_radius(radius::L).paint_at(ui, r),
        None if none => icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(44.)), Icon::Music, color::TEXT_3),
        None => SkewPlay::cover(&w.track, r.size()).corner_radius(radius::L).paint_at(ui, r),
    }
    let over = ui.input(|i| !i.raw.hovered_files.is_empty());
    let picker = cfg!(windows) || w.pretend;
    let shade = ui.ctx().animate_bool_with_time(response.id.with("shade"), over || w.fetching || ui.is_enabled() && picker && (response.hovered() || response.has_focus()), ui.style().animation_time);
    if shade > 0.01 {
        ui.painter().rect_filled(r, radius::L, Color32::from_black_alpha((150. * shade) as u8));
        if w.fetching { ui.put(Rect::from_center_size(r.center(), Vec2::splat(26.)), egui::Spinner::new().size(26.).color(Color32::WHITE)); }
        else {
            icons::paint(ui.painter(), Rect::from_center_size(r.center() - Vec2::new(0., 12.), Vec2::splat(22.)), Icon::Edit, Color32::WHITE.gamma_multiply(shade));
            ui.painter().text(r.center() + Vec2::new(0., 14.), egui::Align2::CENTER_CENTER, if over { "Drop it here" } else { "Choose a picture" }, font(Type::BodyStrong), Color32::WHITE.gamma_multiply(shade));
        }
    }
    ui.painter().rect_stroke(r, radius::L, egui::Stroke::new(if over { 2_f32 } else { 1. }, if over { theme::accent(ui.ctx()) } else { color::STROKE }), egui::StrokeKind::Inside);
    buttons::focus_ring(ui, &response, r, radius::L);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Choose a cover"));
    if picker && response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { act = Some(Act::Choose); }
    ui.add_space(space::M);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        if picker && buttons::pill(ui, None, "Choose…", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { act = Some(Act::Choose); }
        if !none && buttons::pill(ui, None, "Remove", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { act = Some(Act::Remove); }
    });
    ui.add_space(space::XS);
    ui.add(egui::Label::new(text("Or drop a picture here", Type::Caption)).wrap());
    act
}
/// The button that finds the song on YouTube Music.
fn look(ui: &mut egui::Ui, w: &Window) -> Option<Act> {
    let mut act = None;
    ui.add_space(space::S);
    ui.horizontal(|ui| {
        ui.set_height(size::HIT);
        if let Matches::Looking = w.matches { ui.add(egui::Spinner::new().size(16.).color(color::TEXT_3)); ui.label(text("Looking on YouTube Music…", Type::Label)); return; }
        let first = matches!(w.matches, Matches::None);
        if buttons::pill(ui, Some(if first { Icon::Search } else { Icon::Refresh }), if first { "Look it up" } else { "Look again" }, Kind::Secondary, Vec2::new(0., size::HIT)).tip("Finds the song on YouTube Music by its title and artist").clicked() { act = Some(Act::Look); }
        if first { ui.label(text("Finds its names and cover", Type::Label)); }
    });
    act
}
/// What was found.
fn matches(ui: &mut egui::Ui, w: &Window, width: f32) -> Option<Act> {
    let mut act = None;
    match &w.matches {
        Matches::None | Matches::Looking => {}
        Matches::Failed(why) => { ui.add_space(space::M); ui.add(egui::Label::new(text(why, Type::Label)).wrap()); }
        Matches::Found(found) => {
            ui.label(text(if found.is_empty() { "Nothing was found by this title and artist" } else { "Is it one of these?" }, Type::Subhead));
            ui.add_space(space::XS);
            for (i, song) in found.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(width, 52.), egui::Sense::hover());
                let (row, side) = (Rect::from_min_max(r.min + Vec2::new(6., 0.), Pos2::new(r.right() - 110., r.bottom())), Rect::from_min_max(Pos2::new(r.right() - 104., r.top()), r.max));
                let mut at = ui.new_child(egui::UiBuilder::new().id_salt(("match", i)).max_rect(row));
                if super::shell::compact_row(&mut at, song, 52., false, i).clicked() { act = Some(Act::Take(i, false)); }
                let x = row.left() + row.width() * 0.56;
                theme::paint_line(ui.painter(), Pos2::new(x, row.center().y), egui::Align2::LEFT_CENTER, &song.album, font(Type::Label), color::TEXT_2, row.right() - x - space::S);
                let mut at = ui.new_child(egui::UiBuilder::new().id_salt(("match-cover", i)).max_rect(side).layout(Layout::right_to_left(Align::Center)));
                if buttons::link(&mut at, "Only cover").clicked() { act = Some(Act::Take(i, true)); }
            }
            ui.add_space(space::L);
        }
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    fn info(title: &str, artist: &str, album: &str, year: &str) -> Info { Info { title: title.into(), artist: artist.into(), album: album.into(), year: year.into(), ..Default::default() } }
    #[test]
    fn an_album_gets_only_what_was_changed() {
        let (old, new) = (info("One", "Bnad", "Albm", "1999"), info("One!", "Band", "Album", "1999"));
        assert_eq!(shared(&info("Two", "Bnad", "Albm", "2001"), &old, &new), info("Two", "Band", "Album", "2001"));
        assert_eq!(shared(&info("Three", "Guest", "Albm", ""), &old, &new), info("Three", "Guest", "Album", ""), "another artist keeps their name");
    }
    #[test]
    fn a_song_and_its_album_are_saved_and_damaged_ones_left_alone() {
        let dir = std::env::temp_dir().join(format!("skewplay-songedit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tone = include_bytes!("../../tests/fixtures/startup-tone.m4a");
        let put = |name: &str, bytes: &[u8]| { let path = dir.join(name); std::fs::write(&path, bytes).unwrap(); (Track { id: format!("file:{}", path.display()), ..Default::default() }, path) };
        let ((one, path), (two, _), (bad, broken)) = (put("1.m4a", tone), put("2.m4a", tone), put("3.mp3", b"not music"));
        let old = songinfo::read(&path).unwrap();
        let new = Info { title: "One".into(), album: "Album".into(), ..old.clone() };
        let News::Saved(songs, failed, why) = save(&one, &path, &old, &new, &Cover::Same, &[two.clone(), bad], &Default::default()) else { panic!() };
        assert_eq!(songs.iter().map(|s| (s.id.as_str(), s.album.as_str())).collect::<Vec<_>>(), [(one.id.as_str(), "Album"), (two.id.as_str(), "Album")]);
        assert!(songs[0].title == "One" && songs[1].title != "One" && failed == 1 && !why.is_empty());
        assert_eq!(std::fs::read(&broken).unwrap(), b"not music");
        // If the song itself can't be changed, nothing else is.
        let before = std::fs::read(dir.join("2.m4a")).unwrap();
        let News::Saved(songs, ..) = save(&one, &broken, &old, &info("x", "", "y", ""), &Cover::Same, &[two], &Default::default()) else { panic!() };
        assert!(songs.is_empty() && std::fs::read(dir.join("2.m4a")).unwrap() == before);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn a_year_is_found_beside_an_artist() {
        assert_eq!((year("Daft Punk · 2013"), year("Blink-182 · 1999 · 12 songs"), year("Album")), ("2013".into(), "1999".into(), String::new()));
    }
    #[test]
    fn a_picture_becomes_a_square_cover() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(1600, 1200, image::Rgb([90, 120, 200])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let picture = prepare(png.get_ref()).unwrap();
        let jpeg = image::load_from_memory(&picture.jpeg).unwrap();
        assert_eq!((jpeg.width(), jpeg.height(), picture.shown.size), (1000, 1000, [480, 480]));
        assert!(prepare(b"no picture").is_err());
    }
}
