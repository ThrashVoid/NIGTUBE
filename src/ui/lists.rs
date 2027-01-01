//! Song lists and list-based pages: search, playlists, collections, downloads and the lyrics page.
use crate::buttons::Tip;
use super::home::{CardAction, CARD_TEXT};
use super::{badge_icon, grid, page_header};
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::model::Kind as SearchKind;
use crate::{lyrics, presentation, SkewPlay};
#[cfg(feature = "desktop")]
use crate::native;
use eframe::egui::{self, Align, Layout, Pos2, Rect, Vec2};

impl SkewPlay {
    pub(crate) fn search_page(&mut self, ui: &mut egui::Ui) {
        // The words searched for, not what is being typed for the next search.
        let words = self.nav.view.query.clone();
        let caption = if words.is_empty() { None } else { Some(format!("Results for “{words}”")) };
        page_header(ui, if self.nav.view.spotify { "Search Spotify" } else { "Search" }, caption.as_deref(), self.nav.view.loading);
        if !words.is_empty() {
            let mut pick = None;
            let mut place = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                for kind in SearchKind::ALL { if buttons::chip(ui, kind.label(), self.nav.view.kind == kind).clicked() { pick = Some(kind); } }
                #[cfg(feature = "desktop")]
                if self.nav.view.spotify || crate::spotify::auth::signed_in() {
                    ui.add_space(space::L);
                    // A row of its own, with its own mark.
                    ui.scope(|ui| for (label, spotify) in [("YouTube Music", false), ("Spotify", true)] { if buttons::chip(ui, label, self.nav.view.spotify == spotify).clicked() { place = Some(spotify); } });
                }
            });
            if let Some(spotify) = place.filter(|p| *p != self.nav.view.spotify) {
                self.query = words;
                self.search_in(self.nav.view.kind, true, spotify);
                return;
            }
            ui.add_space(space::L);
            if let Some(kind) = pick.filter(|k| *k != self.nav.view.kind) {
                self.query = words;
                self.search_for(kind, true);
                return;
            }
        }
        if self.nav.view.tracks.is_empty() {
            if self.nav.view.loading {
                if self.nav.view.kind == SearchKind::Songs { list_skeleton(ui, self.live, 6); } else { super::home::skeleton_shelves(ui, self.live, 1); }
            } else if words.is_empty() {
                ui.add_space(space::XXXL);
                super::shell::empty_note(ui, Icon::Search, "Find your next favourite song", "Search for songs, artists, albums and playlists from the field above. Press Ctrl K from anywhere.");
            } else if self.error.is_empty() {
                ui.add_space(space::XXXL);
                super::shell::empty_note(ui, Icon::Search, &format!("No {} found", self.nav.view.kind.label().to_lowercase()), "Check the spelling, or look for something else with the buttons above.");
            }
            return;
        }
        self.view_tracks(ui);
        if self.nav.view.more.is_some() {
            ui.add_space(space::L);
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::HIT), egui::Sense::hover());
            if self.nav.view.loading_more { ui.put(Rect::from_center_size(r.center(), Vec2::splat(18.)), egui::Spinner::new().size(18.).color(color::TEXT_3)); }
            // Asked for a screen ahead, so scrolling rarely has to wait.
            if r.top() < ui.clip_rect().bottom() + ui.clip_rect().height() { self.search_more(); }
        }
    }

    /// The view's songs as a list, then its albums, playlists and artists as cards.
    pub(crate) fn view_tracks(&mut self, ui: &mut egui::Ui) {
        let view = &self.nav.view;
        let songs = if view.songs().is_empty() { None } else { self.song_table(ui, view.songs()) };
        let mut chosen = songs.map(|(action, i)| (action, view.songs()[i].clone()));
        if !view.collections().is_empty() {
            if !view.songs().is_empty() { ui.add_space(space::SECTION); super::home::shelf_title(ui, "Albums and playlists"); ui.add_space(space::M); }
            if let Some((action, i)) = self.cards(ui, view.collections()) { chosen = Some((action, view.collections()[i].clone())); }
        }
        if let Some((action, track)) = chosen { self.row_action(action, track); }
    }

    /// The account's playlists, saved albums and followed artists.
    pub(crate) fn library_page(&mut self, ui: &mut egui::Ui) {
        let kind = if self.nav.view.kind == SearchKind::Songs { SearchKind::Playlists } else { self.nav.view.kind };
        page_header(ui, "Library", self.snapshot.connected.then_some("From your YouTube account"), self.nav.view.loading);
        let mut pick = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if self.library {
                for k in [SearchKind::Playlists, SearchKind::Albums, SearchKind::Artists] { if buttons::chip(ui, k.label(), kind == k).clicked() { pick = Some(k); } }
                ui.add_space(space::S);
                if buttons::pill(ui, Some(Icon::Plus), "New playlist", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.add_to_playlist(Vec::new()); }
            }
            #[cfg(feature = "desktop")]
            if buttons::pill(ui, Some(Icon::Folder), "Music on this PC", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.open_files(); }
            if !self.recent.is_empty() && buttons::pill(ui, Some(Icon::Refresh), "Listening history", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.open_history(); }
            #[cfg(feature = "desktop")]
            if buttons::pill(ui, Some(Icon::Audio), "Your stats", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.open_stats(); }
        });
        #[cfg(feature = "desktop")]
        ui.add_space(space::S);
        #[cfg(feature = "desktop")]
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if buttons::pill(ui, Some(Icon::Queue), "Smart playlists", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.open_smart(); }
            self.releases_button(ui);
            if buttons::pill(ui, Some(Icon::Shuffle), "Move a playlist", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.open_transfer(crate::transfer::Side::YouTube); }
        });
        if let Some(k) = pick.filter(|k| *k != kind) { self.open_library(k); return; }
        if self.nav.view.page != "library" { return; }
        ui.add_space(space::L);
        if self.nav.view.tracks.is_empty() {
            if self.nav.view.loading {
                super::home::skeleton_shelves(ui, self.live, 1);
            } else {
                ui.add_space(space::XXXL);
                match kind {
                    SearchKind::Albums if self.snapshot.connected => super::shell::empty_note(ui, Icon::Disc, "No saved albums yet", "Open an album and press Save to keep it here."),
                    SearchKind::Artists if self.snapshot.connected => super::shell::empty_note(ui, Icon::Person, "You don't follow anyone yet", "Open an artist and press Follow to keep them here."),
                    _ if self.snapshot.connected => super::shell::empty_note(ui, Icon::Library, "No playlists yet", "Playlists you create or save on YouTube Music will appear here."),
                    _ => {
                        super::shell::empty_note(ui, Icon::Library, "Your playlists live here", "Sign in with your Google account to see them. You can search for other people's playlists without one.");
                        ui.add_space(space::L);
                        ui.vertical_centered(|ui| if buttons::pill(ui, None, "Sign in with Google", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { self.sign_in(false); });
                    }
                }
            }
            return;
        }
        self.view_tracks(ui);
    }

    /// The songs played lately, newest first.
    pub(crate) fn open_history(&mut self) {
        let mut view = crate::nav::View { title: "Listening history".into(), ..crate::nav::View::page("history") };
        view.set_tracks(self.recent.iter().map(|r| r.track.clone()).filter(|t| self.allowed(t)).collect());
        self.nav.open(view);
    }

    pub(crate) fn row_action(&mut self, action: CardAction, track: Track) {
        match action {
            CardAction::Open => self.play_selection(track),
            CardAction::PlayNext => self.queue_add(track, true),
            CardAction::AddToQueue => self.queue_add(track, false),
            CardAction::Download => self.download(track),
            CardAction::Radio => self.start_radio(track),
            CardAction::Like => self.toggle_like(track),
            CardAction::AddToPlaylist => self.add_to_playlist(vec![track]),
            CardAction::GoToArtist => self.go_to_credits(track, false),
            CardAction::GoToAlbum => self.go_to_credits(track, true),
            CardAction::OpenLink => self.open_link(&track.id),
            CardAction::CopyLink => self.copy_link(&track.id),
            CardAction::Remove => self.remove_from_list(track),
            #[cfg(feature = "desktop")]
            CardAction::Reveal => if let Some(path) = crate::files::path_of(&track.id) { native::reveal(path.to_string_lossy().into()); }
            #[cfg(feature = "desktop")]
            CardAction::EditInfo => self.edit_song(&track),
            #[cfg(not(feature = "desktop"))]
            CardAction::Reveal | CardAction::EditInfo => {}
        }
    }

    /// What a song's menu can offer.
    pub(crate) fn menu_for(&self, track: &Track) -> Menu {
        let online = crate::downloadable(track);
        let remove = if self.nav.view.page == "history" { Some("Remove from history") } else if self.nav.view.page == "smart-list" { Some("Leave out of this playlist") } else if self.nav.view.page == "collection" && self.nav.view.own && !track.entry.is_empty() { Some("Remove from this playlist") } else { None };
        #[cfg(feature = "desktop")] let spotify = track.is_spotify() && crate::spotify::auth::signed_in();
        #[cfg(not(feature = "desktop"))] let spotify = false;
        Menu { online, spotify, remove, file: track.id.starts_with("file:"), playing: false, saved: online && self.saved(&track.id), liked: if spotify || self.library && online { Some(self.liked.get(&track.id).copied().unwrap_or(false)) } else { None } }
    }

    /// Multi-row card grid (playlists). Rows outside the visible area are skipped.
    /// Returns the chosen action and the card's index; the caller applies it after drawing.
    pub(crate) fn cards(&self, ui: &mut egui::Ui, tracks: &[Track]) -> Option<(CardAction, usize)> {
        let (columns, card) = grid(ui.available_width());
        let mut chosen = None;
        for (row_index, chunk) in tracks.chunks(columns).enumerate() {
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), card + CARD_TEXT), egui::Sense::hover());
            if ui.is_rect_visible(row) {
                for (i, track) in chunk.iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(row.left() + i as f32 * (card + space::GUTTER), row.top()), Vec2::new(card, card + CARD_TEXT));
                    if let Some(action) = self.track_card(ui, r, track) { chosen = Some((action, row_index * columns + i)); }
                }
            }
            ui.add_space(space::XL);
        }
        chosen
    }

    /// Collection ("Show all" and opened albums/playlists): artwork header, then the song list.
    pub(crate) fn collection_page(&mut self, ui: &mut egui::Ui) {
        let side = (ui.available_width() * 0.22).clamp(172., 200.);
        let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), side), egui::Sense::hover());
        let art = Rect::from_min_size(head.min, Vec2::splat(side));
        // "MPRE…" is an album, "UC…" an artist and "VL…" a playlist.
        let id = self.nav.view.focus.as_ref().map(|t| t.id.trim_start_matches("browse:")).unwrap_or("");
        let artist = id.starts_with("UC") || id.starts_with("spotify:artist:");
        let what = if self.nav.view.page == "history" { "On this computer" } else if artist { "Artist" } else if id.starts_with("MPRE") || id.starts_with("spotify:album:") { "Album" } else if id.starts_with("VL") || id.starts_with("spotify:playlist:") { "Playlist" } else { "Collection" };
        // One whose songs Spotify keeps from apps, which can still be played as a whole.
        let closed = id.strip_prefix("spotify:playlist:").filter(|_| !self.nav.view.loading && self.nav.view.tracks.is_empty() && !self.nav.view.title.is_empty()).map(|_| id.to_owned());
        let corner = if artist { side * 0.5 } else { radius::L };
        theme::art_shadow(ui.painter(), art, corner, 16.);
        ui.painter().rect_filled(art, corner, color::SKELETON);
        if let Some(track) = &self.nav.view.focus {
            Self::cover(track, art.size()).corner_radius(if artist { side * 0.5 } else { radius::L }).paint_at(ui, art);
        } else {
            // A 2x2 mosaic of the first covers.
            let half = side * 0.5;
            for (i, t) in self.nav.view.tracks.iter().take(4).enumerate() {
                let r = Rect::from_min_size(art.min + Vec2::new((i % 2) as f32 * half, (i / 2) as f32 * half), Vec2::splat(half));
                let cr = match i { 0 => egui::CornerRadius { nw: 12, ..Default::default() }, 1 => egui::CornerRadius { ne: 12, ..Default::default() }, 2 => egui::CornerRadius { sw: 12, ..Default::default() }, _ => egui::CornerRadius { se: 12, ..Default::default() } };
                Self::cover(t, r.size()).corner_radius(cr).paint_at(ui, r);
            }
        }
        ui.painter().rect_stroke(art, corner, egui::Stroke::new(1_f32, color::STROKE), egui::StrokeKind::Inside);
        let info = Rect::from_min_max(Pos2::new(art.right() + space::XL, head.top()), head.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("collection-head").max_rect(info).layout(Layout::bottom_up(Align::Min)));
        let count = self.nav.view.songs().len();
        let others = self.nav.view.collections().len();
        // Songs that aren't on this computer yet.
        let fetch = self.nav.view.songs().iter().filter(|t| crate::downloadable(t) && !self.saved(&t.id)).count();
        let mut download = false;
        // Index among playable songs to start from (Play: the first; Shuffle: a random one).
        let mut start = None;
        if count > 0 { child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if buttons::pill(ui, Some(Icon::Play), "Play", Kind::Primary, Vec2::new(0., size::HIT_L + 2.)).clicked() {
                start = Some((0, false));
            }
            if ui.add_enabled_ui(count > 1, |ui| buttons::pill(ui, Some(Icon::Shuffle), "Shuffle", Kind::Secondary, Vec2::new(0., size::HIT_L + 2.))).inner.clicked() {
                start = Some(((ui.input(|i| i.time) * 1000.) as usize % count.max(1), true));
            }
            if fetch > 0 && !artist && buttons::pill(ui, Some(Icon::Download), if fetch == count { "Download all" } else { "Download the rest" }, Kind::Ghost, Vec2::new(0., size::HIT_L + 2.)).tip(format!("Save {} on this computer", collection_count(fetch, 0))).clicked() { download = true; }
            self.page_buttons(ui);
        });
        child.add_space(space::L); } else if closed.is_some() || self.nav.view.keep.is_some() || self.nav.view.own { child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            #[cfg(feature = "desktop")]
            if let Some(id) = &closed { if buttons::pill(ui, Some(Icon::Play), "Play", Kind::Primary, Vec2::new(0., size::HIT_L + 2.)).clicked() {
                self.queue = Default::default();
                crate::spotify::play_whole(id);
            } }
            self.page_buttons(ui);
        }); child.add_space(space::L); }
        let line = if self.nav.view.loading && self.nav.view.tracks.is_empty() { "Loading…".to_string() }
            else if self.nav.view.more.is_some() { format!("{} so far…", collection_count(count, others)) }
            else if !self.nav.view.subtitle.is_empty() { self.nav.view.subtitle.clone() }
            else { collection_count(count, others) };
        child.add(egui::Label::new(text(line, Type::Label)).truncate());
        child.add_space(space::XS);
        let title = if self.nav.view.title.is_empty() { "Collection" } else { self.nav.view.title.as_str() };
        let mut job = egui::text::LayoutJob::simple(title.to_owned(), font(theme::hero_for(info.width(), 520.)), color::TEXT, info.width());
        job.wrap.max_rows = 2;
        child.add(egui::Label::new(job).selectable(false));
        child.add_space(space::XS);
        child.label(text(what, Type::Overline));
        ui.add_space(space::XXL);
        if self.nav.view.tracks.is_empty() {
            if self.nav.view.loading { list_skeleton(ui, self.live, 6); } else if closed.is_some() { ui.add(egui::Label::new(text("Spotify shows apps the songs only of playlists you made or share. Press Play to hear this one.", Type::Label)).wrap()); } else if self.nav.view.shelves.is_empty() { ui.label(text("Nothing to show here yet.", Type::Label)); }
        } else {
            self.view_tracks(ui);
            if let Some(songs) = self.nav.view.all_songs.clone() {
                ui.add_space(space::M);
                if buttons::pill(ui, None, "Show all songs", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() {
                    let image = self.nav.view.focus.as_ref().map(|t| t.image.clone()).unwrap_or_default();
                    self.open_collection(Track { id: format!("browse:{songs}"), title: format!("{} · All songs", self.nav.view.title), image, ..Default::default() });
                    return;
                }
            }
        }
        self.view_shelves(ui);
        if download { self.download_all(); }
        if let Some((nth, shuffle)) = start {
            if shuffle && !self.queue.shuffle { self.queue.toggle_shuffle(); }
            if let Some(track) = self.nav.view.songs().get(nth).cloned() { self.play_selection(track); }
        }
    }

    /// Song list: index (or now-playing bars), cover, title/artist, duration and row actions.
    /// Only rows inside the visible clip rect are laid out; the rest is reserved as empty space.
    /// Returns the chosen action and row index; the caller applies it after drawing.
    pub(crate) fn song_table(&self, ui: &mut egui::Ui, tracks: &[Track]) -> Option<(CardAction, usize)> {
        let width = ui.available_width();
        let (head, _) = ui.allocate_exact_size(Vec2::new(width, 28.), egui::Sense::hover());
        let p = ui.painter();
        p.text(Pos2::new(head.left() + 20., head.center().y), egui::Align2::CENTER_CENTER, "#", font(Type::Caption), color::TEXT_3);
        p.text(Pos2::new(head.left() + 52., head.center().y), egui::Align2::LEFT_CENTER, "Title", font(Type::Caption), color::TEXT_3);
        // The album gets a column when there is room and it says something the page doesn't.
        let album_x = (width > 640. && tracks.iter().any(|t| !t.album.is_empty() && t.album != self.nav.view.title)).then_some(head.left() + 52. + (width - 220.) * 0.58);
        if let Some(x) = album_x { p.text(Pos2::new(x, head.center().y), egui::Align2::LEFT_CENTER, "Album", font(Type::Caption), color::TEXT_3); }
        p.text(Pos2::new(head.right() - 92., head.center().y), egui::Align2::RIGHT_CENTER, "Time", font(Type::Caption), color::TEXT_3);
        p.hline(head.x_range(), head.bottom(), egui::Stroke::new(1_f32, color::STROKE));
        ui.add_space(space::S);
        ui.spacing_mut().item_spacing.y = 2.;
        let time = ui.input(|i| i.time);
        let stride = size::ROW + ui.spacing().item_spacing.y;
        let visible = super::visible_rows(ui, tracks.len(), stride);
        ui.add_space(visible.start as f32 * stride);
        let mut result = None;
        for (index, track) in tracks.iter().enumerate().skip(visible.start).take(visible.len()) {
            let active = self.snapshot.current.as_ref().map(|t| &t.id) == Some(&track.id);
            let (r, response) = ui.allocate_exact_size(Vec2::new(width, size::ROW), egui::Sense::click());
            let hovered = response.hovered();
            super::hover_hint(ui, hovered, track);
            buttons::surface(ui, r, &response, active, radius::M);
            let p = ui.painter();
            let idx = Pos2::new(r.left() + 20., r.center().y);
            if active {
                buttons::equalizer(p, Rect::from_center_size(idx, Vec2::new(12., 11.)), theme::accent(ui.ctx()), time, self.snapshot.playing && self.live);
            } else if hovered {
                icons::paint(p, Rect::from_center_size(idx + Vec2::new(1., 0.), Vec2::splat(12.)), Icon::Play, color::TEXT);
            } else {
                p.text(idx, egui::Align2::CENTER_CENTER, (index + 1).to_string(), font(Type::Label), color::TEXT_3);
            }
            let cover = Rect::from_min_size(Pos2::new(r.left() + 44., r.center().y - size::ROW_COVER * 0.5), Vec2::splat(size::ROW_COVER));
            p.rect_filled(cover, radius::S, color::SKELETON);
            Self::cover(track, cover.size()).corner_radius(radius::S).paint_at(ui, cover);
            let p = ui.painter();
            let x = cover.right() + space::M;
            let max_w = album_x.map_or(r.right() - 140., |a| a - space::L) - x;
            if let Some(x) = album_x { theme::paint_line(p, Pos2::new(x, r.center().y), egui::Align2::LEFT_CENTER, &track.album, font(Type::Label), color::TEXT_2, r.right() - 150. - x); }
            let (title, _) = lyrics::clean(track);
            theme::paint_line(p, Pos2::new(x, r.center().y - 1.), egui::Align2::LEFT_BOTTOM, &title, font(Type::Body).clone(), if active { theme::accent(ui.ctx()) } else { color::TEXT }, max_w);
            theme::paint_line(p, Pos2::new(x, r.center().y + 2.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Label), color::TEXT_2, max_w);
            let duration = if active && self.snapshot.duration > 0. { crate::fmt(self.snapshot.duration) } else { presentation::duration(track).unwrap_or_else(|| "–".into()) };
            p.text(Pos2::new(r.right() - 92., r.center().y), egui::Align2::RIGHT_CENTER, duration, font(Type::Label), color::TEXT_3);
            let mut actions = ui.new_child(egui::UiBuilder::new().id_salt(("row-actions", index, &track.id)).max_rect(Rect::from_min_max(Pos2::new(r.right() - 76., r.top()), r.max - Vec2::new(6., 0.))).layout(Layout::right_to_left(Align::Center)));
            actions.spacing_mut().item_spacing.x = 2.;
            let collection = track.id.starts_with("browse:");
            let mut chosen = None;
            // Row actions appear on hover (and stay interactive while their menu is open).
            actions.set_opacity(if ui.rect_contains_pointer(r) || active { 1. } else { 0. });
            if !collection {
                let more = icons::button(&mut actions, Icon::More, "More actions");
                let menu = self.menu_for(track);
                egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| row_menu(ui, &mut chosen, menu));
                if menu.saved {
                    let (at, tip) = actions.allocate_exact_size(Vec2::splat(size::HIT), egui::Sense::hover());
                    icons::paint(actions.painter(), Rect::from_center_size(at.center(), Vec2::splat(size::ICON_S)), Icon::Check, color::SUCCESS);
                    tip.tip("Saved on this computer");
                } else if menu.online && icons::button(&mut actions, Icon::Download, "Download").clicked() { chosen = Some(CardAction::Download); }
                egui::Popup::context_menu(&response).show(|ui| row_menu(ui, &mut chosen, menu));
            }
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() { chosen = Some(CardAction::Open); }
            if let Some(action) = chosen { result = Some((action, index)); }
        }
        let after = super::rows_after(tracks.len(), visible.end, stride, ui.spacing().item_spacing.y);
        if after > 0. { ui.add_space(after); }
        result
    }

    pub(crate) fn downloads(&mut self, ui: &mut egui::Ui) {
        let saved = self.snapshot.jobs.iter().filter(|j| j.status == "completed").count();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(text("Downloads", Type::Display));
                ui.add_space(space::XXS);
                ui.label(text(format!("{} · saving to {}", if saved == 1 { "1 song saved".to_string() } else { format!("{saved} songs saved") }, self.snapshot.folder), Type::Label));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if buttons::pill(ui, Some(Icon::Folder), "Open folder", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() {
                    #[cfg(feature = "desktop")] native::folder();
                }
                if cfg!(windows) && buttons::pill(ui, None, "Change folder…", Kind::Ghost, Vec2::new(0., size::HIT_L)).tip(self.snapshot.folder.clone()).clicked() { self.choose_download_folder(); }
            });
        });
        ui.add_space(space::XL);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            for filter in ["All", "In progress", "Completed", "Failed"] {
                if buttons::chip(ui, filter, self.filter == filter).clicked() { self.filter = filter.into(); }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                find_and_sort(ui, &mut self.find, &mut self.sort, "Find a download");
            });
        });
        ui.add_space(space::L);
        let filter = self.filter.as_str();
        let words = self.find.to_lowercase();
        let matches = |j: &crate::model::Job| words.split_whitespace().all(|w| [&j.track.title, &j.track.artist, &j.track.album].iter().any(|s| s.to_lowercase().contains(w)));
        let shown = |j: &crate::model::Job| matches(j) && match filter {
            "In progress" => ["queued", "downloading", "converting"].contains(&j.status.as_str()),
            "Completed" => j.status == "completed",
            "Failed" => ["failed", "cancelled"].contains(&j.status.as_str()),
            _ => true,
        };
        let mut order: Vec<usize> = (0..self.snapshot.jobs.len()).filter(|&i| shown(&self.snapshot.jobs[i])).collect();
        match self.sort {
            Sort::Newest => {}
            Sort::Title => order.sort_by_cached_key(|&i| lyrics::clean(&self.snapshot.jobs[i].track).0.to_lowercase()),
            Sort::Artist => order.sort_by_cached_key(|&i| { let t = &self.snapshot.jobs[i].track; (presentation::artist(t).to_lowercase(), lyrics::clean(t).0.to_lowercase()) }),
        }
        if order.is_empty() {
            ui.add_space(space::XXXL);
            if self.snapshot.jobs.is_empty() { super::shell::empty_note(ui, Icon::Download, "Your offline collection starts here", "Download a song from its menu to keep it on this computer."); }
            else { super::shell::empty_note(ui, Icon::Search, "No downloads here", if words.trim().is_empty() { "None of your downloads are in this group." } else { "Try other words, or look in All." }); }
        }
        ui.spacing_mut().item_spacing.y = space::S;
        // Rows are drawn from a borrow of the job list; at most one action is applied afterwards.
        enum JobAction { Play, Reveal, Retry, Cancel, Delete, Song(CardAction) }
        let mut chosen: Option<(JobAction, usize)> = None;
        let gap = ui.spacing().item_spacing.y;
        let last = order.last().copied();
        for index in order {
            let job = &self.snapshot.jobs[index];
            let active = ["queued", "downloading", "converting"].contains(&job.status.as_str());
            let failed = ["failed", "cancelled"].contains(&job.status.as_str());
            let height = if !job.error.is_empty() { 104. } else { 76. };
            // Off-screen rows only reserve their space.
            if !ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), height))) {
                // Same extent as a drawn row: egui adds no spacing after the final widget.
                ui.add_space(if Some(index) == last { height } else { height + gap });
                continue;
            }
            let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::click());
            let (fill, edge) = theme::card();
            ui.painter().rect_filled(r, radius::L, fill);
            ui.painter().rect_stroke(r, radius::L, egui::Stroke::new(1_f32, edge), egui::StrokeKind::Inside);
            let response = if job.status == "completed" {
                if response.hovered() { ui.painter().rect_filled(r, radius::L, color::SURFACE_STRONG); }
                if response.double_clicked() { chosen = Some((JobAction::Play, index)); }
                response.tip("Double-click to play")
            } else { response };
            // The same menu from a right click and from the row's More button.
            let menu = Menu { saved: true, ..self.menu_for(&job.track) };
            let menu_of = |ui: &mut egui::Ui, chosen: &mut Option<(JobAction, usize)>| {
                let mut song = None;
                row_menu(ui, &mut song, menu);
                if let Some(action) = song { *chosen = Some((JobAction::Song(action), index)); }
                if active { return; }
                buttons::menu_separator(ui);
                let label = if job.playable() { "Delete download" } else { "Remove from list" };
                if buttons::menu_row(ui, Some(Icon::Trash), label, buttons::Accessory::None, true).clicked() { *chosen = Some((JobAction::Delete, index)); ui.close(); }
            };
            response.context_menu(|ui| menu_of(ui, &mut chosen));
            let cover = Rect::from_min_size(Pos2::new(r.left() + 12., r.top() + 12.), Vec2::splat(52.));
            ui.painter().rect_filled(cover, radius::M, color::SKELETON);
            Self::cover(&job.track, cover.size()).corner_radius(radius::M).paint_at(ui, cover);
            let actions_width = if job.status == "completed" { 250. } else { 150. };
            let inset = 16.;
            let x = cover.right() + space::L;
            let max_w = r.right() - actions_width - x - space::L;
            let p = ui.painter();
            theme::paint_line(p, Pos2::new(x, cover.top() + 2.), egui::Align2::LEFT_TOP, &lyrics::clean(&job.track).0, font(Type::BodyStrong), color::TEXT, max_w);
            theme::paint_line(p, Pos2::new(x, cover.top() + 22.), egui::Align2::LEFT_TOP, &presentation::artist(&job.track), font(Type::Label), color::TEXT_2, max_w);
            let status = match job.status.as_str() { "queued" => "Waiting to download".into(), "downloading" => format!("Downloading · {:.0}%", job.progress), "converting" => "Finishing…".into(), "completed" if job.missing => "File moved or deleted · plays online".into(), "completed" => "Saved · M4A".into(), "cancelled" => "Cancelled".into(), _ => "Download failed".into() };
            let status_color = if failed { color::DANGER } else if job.playable() { color::SUCCESS } else { color::TEXT_3 };
            let sy = cover.top() + 42.;
            if active {
                let bar = Rect::from_min_size(Pos2::new(x, sy + 4.), Vec2::new((max_w - 130.).clamp(40., 260.), 4.));
                p.rect_filled(bar, 2., color::STROKE_STRONG);
                p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * (job.progress / 100.).clamp(0., 1.), 4.)), 2., theme::accent(ui.ctx()));
                p.text(Pos2::new(bar.right() + space::M, bar.center().y), egui::Align2::LEFT_CENTER, status, font(Type::Caption), status_color);
            } else {
                p.text(Pos2::new(x, sy + 6.), egui::Align2::LEFT_CENTER, status, font(Type::Caption), status_color);
            }
            if !job.error.is_empty() {
                let rect = theme::paint_line(p, Pos2::new(x, sy + 20.), egui::Align2::LEFT_TOP, &job.error, font(Type::Caption), color::TEXT_3, max_w);
                ui.interact(rect, egui::Id::new(("job-error", &job.key)), egui::Sense::hover()).tip(&job.error);
            }
            let mut actions = ui.new_child(egui::UiBuilder::new().id_salt(("download-actions", &job.key)).max_rect(Rect::from_min_max(Pos2::new(r.right() - actions_width, r.top()), r.max - Vec2::new(inset, 0.))).layout(Layout::right_to_left(Align::Center)));
            actions.spacing_mut().item_spacing.x = space::S;
            let h = Vec2::new(0., size::HIT);
            let more = icons::button(&mut actions, Icon::More, "More actions");
            egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| menu_of(ui, &mut chosen));
            if job.status == "completed" {
                if job.missing {
                    if crate::downloadable(&job.track) && buttons::pill(&mut actions, Some(Icon::Download), "Again", Kind::Ghost, h).tip("Download this song again").clicked() { chosen = Some((JobAction::Retry, index)); }
                } else if buttons::pill(&mut actions, Some(Icon::Folder), "Show", Kind::Ghost, h).tip("Show in folder").clicked() { chosen = Some((JobAction::Reveal, index)); }
                if buttons::pill(&mut actions, Some(Icon::Play), "Play", Kind::Secondary, h).clicked() { chosen = Some((JobAction::Play, index)); }
            } else if failed {
                if buttons::pill(&mut actions, Some(Icon::Refresh), "Retry", Kind::Secondary, h).clicked() { chosen = Some((JobAction::Retry, index)); }
            } else if buttons::pill(&mut actions, None, "Cancel", Kind::Ghost, h).clicked() {
                chosen = Some((JobAction::Cancel, index));
            }
        }
        let Some((action, index)) = chosen else { return };
        let Some(job) = self.snapshot.jobs.get(index) else { return };
        match action {
            JobAction::Play => { let track = job.track.clone(); self.play_selection(track); }
            JobAction::Song(action) => { let track = job.track.clone(); self.row_action(action, track); }
            JobAction::Delete => {
                #[cfg(feature = "desktop")]
                {
                    let (name, file) = (lyrics::clean(&job.track).0, job.playable());
                    match native::delete(&job.key) {
                        Ok(()) if file => self.show_notice(&if cfg!(windows) { format!("“{name}” moved to the Recycle Bin") } else { format!("“{name}” deleted") }, None),
                        Ok(()) => {}
                        Err(error) => self.error = error,
                    }
                }
            }
            JobAction::Reveal => {
                #[cfg(feature = "desktop")] native::reveal(job.file.clone());
            }
            JobAction::Retry => {
                #[cfg(feature = "desktop")]
                if let Err(error) = native::retry(job.key.clone()) { self.error = error; }
            }
            JobAction::Cancel => {
                #[cfg(feature = "desktop")] native::cancel(job.key.clone());
            }
        }
    }

    /// Lyrics that aren't drawn as moving lines: states, untimed words and instrumentals.
    /// What there is to say in the middle of `area` where there are no words to show. False if
    /// there are some.
    pub(crate) fn no_words(&self, ui: &mut egui::Ui, area: Rect) -> bool {
        let note = |ui: &mut egui::Ui, title: &str, body: &str| {
            let mut middle = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(area.center(), Vec2::new((area.width() - 48.).clamp(100., 520.), 150.))));
            super::shell::empty_note(&mut middle, Icon::Lyrics, title, body);
        };
        if self.snapshot.current.is_none() { note(ui, "Nothing playing", "Play a song to see its lyrics."); }
        else if self.lyrics_loading { note(ui, "Finding the right words…", ""); }
        else if !self.lyrics_error.is_empty() { note(ui, "No lyrics for this one", &format!("{} You can also add the words yourself, in the lyrics settings.", self.lyrics_error)); }
        else if self.lyrics.as_ref().is_some_and(|l| l.instrumental) { note(ui, "Instrumental", "Let the music speak."); }
        else if self.lyrics.is_none() { note(ui, "No lyrics yet", "They show up here as soon as they are found."); }
        else { return false; }
        true
    }

    pub(crate) fn lyrics_content(&mut self, ui: &mut egui::Ui, immersive: bool) {
        if self.snapshot.current.is_none() {
            super::shell::empty_note(ui, Icon::Lyrics, "Nothing playing", "Play a song to see its lyrics.");
            return;
        }
        if self.lyrics_loading {
            ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(16.).color(color::TEXT_3)); ui.label(text("Finding the right words…", Type::Label)); });
            return;
        }
        if !self.lyrics_error.is_empty() {
            ui.label(text(&self.lyrics_error, Type::Label));
            return;
        }
        let now = ui.input(|i| i.time);
        if ui.input(|i| i.raw_scroll_delta.y.abs() > 0.) && ui.ctx().pointer_hover_pos().is_some_and(|p| ui.clip_rect().contains(p)) { self.lyrics_manual_until = now + 8.; }
        let can_follow = self.follow && now >= self.lyrics_manual_until;
        let Some(lyrics) = &self.lyrics else { return };
        if lyrics.instrumental {
            ui.label(text("Instrumental — let the music speak.", Type::Title).color(color::TEXT_2));
            return;
        }
        if lyrics.synced {
            let position = self.lyrics_time() + super::float_lyrics::LEAD;
            let active = lyrics::active_index(&lyrics.lines, position);
            let instrumental = lyrics::instrumental_at(&lyrics.lines, position);
            if immersive {
                ui.label(text(if instrumental { "Instrumental" } else if !can_follow && self.follow { "Scroll freely · tracking resumes shortly" } else { "Live lyrics" }, Type::Overline));
                ui.add_space(space::XL);
            }
            let size = if immersive { if ui.available_width() > 650. { 38. } else { 30. } } else { 26. };
            let mut to = None;
            let paints = self.lyric_paints();
            for (index, line) in lyrics.lines.iter().enumerate() {
                let focused = active == Some(index);
                let past = active.is_some_and(|a| index < a);
                let amount = ui.ctx().animate_bool_with_time(egui::Id::new(("lyric-highlight", &self.lyrics_key, index)), focused, ui.style().animation_time * 2.);
                // Solid greys keep every line readable (≥ 5.9:1); the sung line is brightest.
                let base = if past { color::TEXT_3 } else { color::TEXT_2 };
                let line_color = theme::mix(base, paints.sung, amount);
                let response = crate::script::label(ui, if line.text.trim().is_empty() { "•••" } else { &line.text }, &egui::FontId::new(size, theme::lyric()), line_color, egui::Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if focused && can_follow { response.scroll_to_me(Some(Align::Center)); }
                if response.clicked() { to = Some(line.time); }
                if let Some(words) = self.under(index) { crate::script::label(ui, &words, &egui::FontId::proportional(size * 0.55), theme::mix(base, color::TEXT_2, amount), egui::Sense::hover()); }
                ui.add_space(if immersive { 18. } else { 12. });
            }
            if let Some(to) = to { self.seek_to_words(to); }
        } else if !lyrics.plain.is_empty() {
            ui.label(text(format!("Timing is unavailable for this version{}.", if lyrics.source.is_empty() { String::new() } else { format!(" · lyrics from {}", lyrics.source) }), Type::Caption));
            ui.add_space(space::L);
            let paints = self.lyric_paints();
            let words = |ui: &mut egui::Ui, words: &str| {
                if !crate::script::needs(words) { ui.label(text(words, Type::Title).family(egui::FontFamily::Proportional).color(paints.text).line_height(Some(30.))); return; }
                for line in words.lines() { crate::script::label(ui, line, &egui::FontId::proportional(font(Type::Title).size), paints.text, egui::Sense::hover()); }
            };
            match (0..lyrics.plain.lines().count()).any(|i| self.under(i).is_some()) {
                false => words(ui, &lyrics.plain),
                true => for (index, line) in lyrics.plain.lines().enumerate() {
                    words(ui, line);
                    if let Some(under) = self.under(index) { crate::script::label(ui, &under, &font(Type::Label), color::TEXT_2, egui::Sense::hover()); ui.add_space(space::XS); }
                },
            }
        } else {
            ui.label(text("Lyrics are unavailable for this recording.", Type::Label));
        }
    }
}

/// "12 songs", "3 albums and playlists", or both.
fn collection_count(songs: usize, others: usize) -> String {
    let s = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    match (songs, others) {
        (_, 0) => s(songs, "song", "songs"),
        (0, _) => s(others, "album or playlist", "albums and playlists"),
        _ => format!("{} · {}", s(songs, "song", "songs"), s(others, "album or playlist", "albums and playlists")),
    }
}

/// The order of the downloads.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Sort { #[default] Newest, Title, Artist }
/// The order of a list and the words that narrow it, from right to left.
pub(crate) fn find_and_sort(ui: &mut egui::Ui, find: &mut String, sort: &mut Sort, hint: &str) {
    ui.spacing_mut().item_spacing.x = space::S;
    let order = buttons::pill(ui, Some(Icon::ChevronDown), sort.label(), Kind::Ghost, Vec2::new(0., size::HIT)).tip("Order");
    egui::Popup::menu(&order).align(egui::RectAlign::BOTTOM_END).show(|ui| {
        ui.set_min_width(170.);
        for order in Sort::ALL {
            if buttons::menu_row(ui, None, order.label(), if order == *sort { buttons::Accessory::Selected } else { buttons::Accessory::None }, false).clicked() { *sort = order; ui.close(); }
        }
    });
    let width = ui.available_width().min(240.);
    if width > 110. {
        crate::buttons::field(ui, egui::TextEdit::singleline(find).id(egui::Id::new(hint)).desired_width(width - 32.).margin(egui::Margin::symmetric(16, 7)).font(font(Type::Body)).hint_text(egui::RichText::new(hint).color(color::TEXT_2)));
    }
}
impl Sort {
    const ALL: [Sort; 3] = [Sort::Newest, Sort::Title, Sort::Artist];
    fn label(self) -> &'static str { match self { Sort::Newest => "Newest first", Sort::Title => "By title", Sort::Artist => "By artist" } }
}

/// What a song's menu can offer.
#[derive(Clone, Copy, Default)]
pub(crate) struct Menu {
    /// On YouTube Music, rather than only a file on this computer.
    pub online: bool,
    /// On Spotify, with an account.
    pub spotify: bool,
    /// One of the person's own files.
    pub file: bool,
    pub saved: bool,
    /// The song that is playing, which is in the queue already.
    pub playing: bool,
    /// Whether the account likes it; `None` without one.
    pub liked: Option<bool>,
    /// Takes it out of the list shown, when that can be changed.
    pub remove: Option<&'static str>,
}

pub(crate) fn row_menu(ui: &mut egui::Ui, chosen: &mut Option<CardAction>, menu: Menu) {
    ui.set_min_width(210.);
    let mut item = |ui: &mut egui::Ui, icon, label, action| if buttons::menu_item(ui, Some(icon), label).clicked() { *chosen = Some(action); ui.close(); };
    if !menu.playing {
        item(ui, Icon::Next, "Play next", CardAction::PlayNext);
        item(ui, Icon::Queue, "Add to queue", CardAction::AddToQueue);
    }
    if menu.online {
        item(ui, Icon::Radio, "Start radio", CardAction::Radio);
    }
    if menu.online || menu.spotify {
        buttons::menu_separator(ui);
        item(ui, Icon::Person, "Go to artist", CardAction::GoToArtist);
        item(ui, Icon::Disc, "Go to album", CardAction::GoToAlbum);
        if menu.spotify { item(ui, Icon::Music, "Open in Spotify", CardAction::OpenLink); }
        item(ui, Icon::Link, "Copy link", CardAction::CopyLink);
    }
    if menu.file {
        item(ui, Icon::Edit, "Edit song info…", CardAction::EditInfo);
        item(ui, Icon::Folder, "Show in folder", CardAction::Reveal);
    }
    if let Some(liked) = menu.liked {
        buttons::menu_separator(ui);
        item(ui, if liked { Icon::HeartFilled } else { Icon::Heart }, if liked { "Remove like" } else { "Like" }, CardAction::Like);
        item(ui, Icon::Plus, "Add to playlist…", CardAction::AddToPlaylist);
    }
    if menu.online && !menu.saved {
        buttons::menu_separator(ui);
        item(ui, Icon::Download, "Download", CardAction::Download);
    }
    if let Some(label) = menu.remove.filter(|_| !menu.playing) {
        buttons::menu_separator(ui);
        if buttons::menu_row(ui, Some(Icon::Trash), label, buttons::Accessory::None, true).clicked() { *chosen = Some(CardAction::Remove); ui.close(); }
    }
}

/// Placeholder rows while a list loads.
pub(crate) fn list_skeleton(ui: &mut egui::Ui, live: bool, rows: usize) {
    let time = ui.input(|i| i.time);
    if live { ui.ctx().request_repaint_after(std::time::Duration::from_millis(33)); }
    for i in 0..rows {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::ROW), egui::Sense::hover());
        let p = ui.painter();
        buttons::skeleton(p, Rect::from_min_size(Pos2::new(r.left() + 44., r.center().y - 20.), Vec2::splat(40.)), radius::S, time, live);
        buttons::skeleton(p, Rect::from_min_size(Pos2::new(r.left() + 96., r.center().y - 12.), Vec2::new(180. + 40. * (i % 3) as f32, 11.)), radius::XS, time, live);
        buttons::skeleton(p, Rect::from_min_size(Pos2::new(r.left() + 96., r.center().y + 5.), Vec2::new(110. + 20. * (i % 2) as f32, 9.)), radius::XS, time, live);
    }
    let _ = badge_icon;
}
