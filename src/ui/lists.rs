//! Song lists and list-based pages: search, playlists, collections, downloads and the lyrics page.
use super::home::{CardAction, CARD_TEXT};
use super::{badge_icon, grid, page_header};
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{lyrics, presentation, Nigtube};
#[cfg(feature = "desktop")]
use crate::native;
use eframe::egui::{self, Align, Layout, Pos2, Rect, Vec2};

impl Nigtube {
    pub(crate) fn search_page(&mut self, ui: &mut egui::Ui) {
        let caption = if !self.tracks.is_empty() && !self.query.trim().is_empty() { Some(format!("{} results for “{}”", self.tracks.len(), self.query.trim())) } else { None };
        page_header(ui, "Search", caption.as_deref(), self.busy);
        if self.tracks.is_empty() {
            if self.busy {
                list_skeleton(ui, self.live, 6);
            } else {
                ui.add_space(space::XXXL);
                super::shell::empty_note(ui, Icon::Search, "Find your next favourite song", "Search for songs, artists and albums from the field above. Press Ctrl K from anywhere.");
            }
            return;
        }
        let chosen = self.song_table(ui, &self.tracks);
        self.apply_row_action(chosen);
    }

    pub(crate) fn playlists_page(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Playlists", Some("From your YouTube account"), self.busy);
        if self.snapshot.connected {
            ui.horizontal(|ui| {
                let field = ui.add(egui::TextEdit::singleline(&mut self.new_playlist).hint_text("New playlist name").desired_width(240.));
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ready = !self.new_playlist.trim().is_empty();
                if ui.add_enabled_ui(ready, |ui| buttons::pill(ui, Some(Icon::Plus), "New playlist", Kind::Secondary, Vec2::new(0., size::HIT))).inner.clicked() || (enter && ready) {
                    let title = std::mem::take(&mut self.new_playlist);
                    self.create_playlist(title, None);
                }
            });
            ui.add_space(space::L);
        }
        if self.tracks.is_empty() {
            if self.busy {
                super::home::skeleton_shelves(ui, self.live, 1, self.layout.cards.scale());
            } else {
                ui.add_space(space::XXXL);
                super::shell::empty_note(ui, Icon::Library, "No playlists yet", "Playlists you create on YouTube will appear here once your account is connected.");
            }
            return;
        }
        if self.playlists {
            let chosen = self.cards(ui, &self.tracks);
            self.apply_card_action(chosen);
        } else {
            let chosen = self.song_table(ui, &self.tracks);
            self.apply_row_action(chosen);
        }
    }

    /// Applies a song-table action for `self.tracks[index]` after the list has been drawn.
    pub(crate) fn apply_row_action(&mut self, chosen: Option<(CardAction, usize)>) {
        let Some((action, index)) = chosen else { return };
        let Some(track) = self.tracks.get(index).cloned() else { return };
        self.row_action(action, track);
    }

    pub(crate) fn row_action(&mut self, action: CardAction, track: Track) {
        match action {
            CardAction::Open => self.play_selection(track),
            CardAction::PlayNext => self.queue_add(track, true),
            CardAction::AddToQueue => self.queue_add(track, false),
            CardAction::Download => self.download(track),
            CardAction::Like => self.toggle_like(&track),
            CardAction::AddToPlaylist => self.open_playlist_picker(track),
            CardAction::RemoveFromPlaylist => self.remove_from_open_playlist(track),
        }
    }

    /// Applies a card-grid action for `self.tracks[index]` (opening a playlist card browses it).
    fn apply_card_action(&mut self, chosen: Option<(CardAction, usize)>) {
        let Some((action, index)) = chosen else { return };
        let Some(track) = self.tracks.get(index).cloned() else { return };
        match action {
            CardAction::Open => self.play(track, None),
            other => self.row_action(other, track),
        }
    }

    /// Multi-row card grid (playlists). Rows outside the visible area are skipped.
    /// Returns the chosen action and the card's index; the caller applies it after drawing.
    pub(crate) fn cards(&self, ui: &mut egui::Ui, tracks: &[Track]) -> Option<(CardAction, usize)> {
        let (columns, card) = grid(ui.available_width(), self.layout.cards.scale());
        let mut chosen = None;
        for (row_index, chunk) in tracks.chunks(columns).enumerate() {
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), card + CARD_TEXT), egui::Sense::hover());
            if ui.is_rect_visible(row) {
                for (i, track) in chunk.iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(row.left() + i as f32 * (card + space::GUTTER), row.top()), Vec2::new(card, card + CARD_TEXT));
                    if let Some(action) = self.track_card(ui, r, track, !self.playlists) { chosen = Some((action, row_index * columns + i)); }
                }
            }
            ui.add_space(space::XL);
        }
        chosen
    }

    /// Collection ("Show all" and opened albums/playlists): artwork header, then the song list.
    pub(crate) fn collection_page(&mut self, ui: &mut egui::Ui) {
        let side = (ui.available_width() * 0.22).clamp(140., 200.);
        let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), side), egui::Sense::hover());
        let art = Rect::from_min_size(head.min, Vec2::splat(side));
        theme::art_shadow(ui.painter(), art, radius::L, 16.);
        ui.painter().rect_filled(art, radius::L, color::SKELETON());
        if let Some(track) = &self.focus {
            Self::cover(track, art.size()).corner_radius(radius::L).paint_at(ui, art);
        } else {
            // A 2x2 mosaic of the first covers.
            let half = side * 0.5;
            for (i, t) in self.tracks.iter().take(4).enumerate() {
                let r = Rect::from_min_size(art.min + Vec2::new((i % 2) as f32 * half, (i / 2) as f32 * half), Vec2::splat(half));
                let cr = match i { 0 => egui::CornerRadius { nw: 12, ..Default::default() }, 1 => egui::CornerRadius { ne: 12, ..Default::default() }, 2 => egui::CornerRadius { sw: 12, ..Default::default() }, _ => egui::CornerRadius { se: 12, ..Default::default() } };
                Self::cover(t, r.size()).corner_radius(cr).paint_at(ui, r);
            }
        }
        ui.painter().rect_stroke(art, radius::L, egui::Stroke::new(1_f32, color::STROKE()), egui::StrokeKind::Inside);
        let info = Rect::from_min_max(Pos2::new(art.right() + space::XL, head.top()), head.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("collection-head").max_rect(info).layout(Layout::bottom_up(Align::Min)));
        let playable = |t: &&Track| !t.id.starts_with("browse:");
        let count = self.tracks.iter().filter(playable).count();
        // Index among playable songs to start from (Play: the first; Shuffle: a random one).
        let mut start = None;
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if ui.add_enabled_ui(count > 0, |ui| buttons::pill(ui, Some(Icon::Play), "Play", Kind::Primary, Vec2::new(0., size::HIT_L + 2.))).inner.clicked() {
                start = Some((0, false));
            }
            if ui.add_enabled_ui(count > 1, |ui| buttons::pill(ui, Some(Icon::Shuffle), "Shuffle", Kind::Secondary, Vec2::new(0., size::HIT_L + 2.))).inner.clicked() {
                start = Some(((ui.input(|i| i.time) * 1000.) as usize % count.max(1), true));
            }
            self.playlist_owner_controls(ui);
        });
        child.add_space(space::L);
        child.label(text(if self.busy && self.tracks.is_empty() { "Loading…".to_string() } else if count == 1 { "1 song".to_string() } else { format!("{count} songs") }, Type::Label));
        child.add_space(space::XS);
        let title = if self.collection_title.is_empty() { "Collection" } else { self.collection_title.as_str() };
        let mut job = egui::text::LayoutJob::simple(title.to_owned(), font(theme::hero_for(info.width(), 520.)), color::TEXT(), info.width());
        job.wrap.max_rows = 2;
        child.add(egui::Label::new(job).selectable(false));
        child.add_space(space::XS);
        child.label(text("Collection", Type::Overline));
        ui.add_space(space::XXL);
        if self.tracks.is_empty() {
            if self.busy { list_skeleton(ui, self.live, 6); } else { ui.label(text("Nothing to show here yet.", Type::Label)); }
        } else if self.playlists {
            let chosen = self.cards(ui, &self.tracks);
            self.apply_card_action(chosen);
        } else {
            let chosen = self.song_table(ui, &self.tracks);
            self.apply_row_action(chosen);
        }
        if let Some((nth, shuffle)) = start {
            if shuffle && !self.queue.shuffle { self.queue.toggle_shuffle(); }
            if let Some(track) = self.tracks.iter().filter(playable).nth(nth).cloned() { self.play_selection(track); }
        }
    }

    /// Song list: index (or now-playing bars), cover, title/artist, duration and row actions.
    /// Only rows inside the visible clip rect are laid out; the rest is reserved as empty space.
    /// Returns the chosen action and row index; the caller applies it after drawing.
    pub(crate) fn song_table(&self, ui: &mut egui::Ui, tracks: &[Track]) -> Option<(CardAction, usize)> {
        let width = ui.available_width();
        let (head, _) = ui.allocate_exact_size(Vec2::new(width, 28.), egui::Sense::hover());
        let p = ui.painter();
        p.text(Pos2::new(head.left() + 20., head.center().y), egui::Align2::CENTER_CENTER, "#", font(Type::Caption), color::TEXT_3());
        p.text(Pos2::new(head.left() + 52., head.center().y), egui::Align2::LEFT_CENTER, "Title", font(Type::Caption), color::TEXT_3());
        p.text(Pos2::new(head.right() - 92., head.center().y), egui::Align2::RIGHT_CENTER, "Time", font(Type::Caption), color::TEXT_3());
        p.hline(head.x_range(), head.bottom(), egui::Stroke::new(1_f32, color::STROKE()));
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
                icons::paint(p, Rect::from_center_size(idx + Vec2::new(1., 0.), Vec2::splat(12.)), Icon::Play, color::TEXT());
            } else {
                p.text(idx, egui::Align2::CENTER_CENTER, (index + 1).to_string(), font(Type::Label), color::TEXT_3());
            }
            let cover = Rect::from_min_size(Pos2::new(r.left() + 44., r.center().y - size::ROW_COVER * 0.5), Vec2::splat(size::ROW_COVER));
            p.rect_filled(cover, radius::S, color::SKELETON());
            Self::cover(track, cover.size()).corner_radius(radius::S).paint_at(ui, cover);
            let p = ui.painter();
            let x = cover.right() + space::M;
            let max_w = r.right() - 140. - x;
            let (title, _) = lyrics::clean(track);
            theme::paint_line(p, Pos2::new(x, r.center().y - 1.), egui::Align2::LEFT_BOTTOM, &title, font(Type::Body).clone(), if active { theme::accent(ui.ctx()) } else { color::TEXT() }, max_w);
            theme::paint_line(p, Pos2::new(x, r.center().y + 2.), egui::Align2::LEFT_TOP, &presentation::artist(track), font(Type::Label), color::TEXT_2(), max_w);
            let duration = if active && self.snapshot.duration > 0. { crate::fmt(self.snapshot.duration) } else { presentation::duration(track).unwrap_or_else(|| "–".into()) };
            p.text(Pos2::new(r.right() - 92., r.center().y), egui::Align2::RIGHT_CENTER, duration, font(Type::Label), color::TEXT_3());
            let mut actions = ui.new_child(egui::UiBuilder::new().id_salt(("row-actions", index, &track.id)).max_rect(Rect::from_min_max(Pos2::new(r.right() - 76., r.top()), r.max - Vec2::new(6., 0.))).layout(Layout::right_to_left(Align::Center)));
            actions.spacing_mut().item_spacing.x = 2.;
            let collection = track.id.starts_with("browse:");
            let mut chosen = None;
            // Row actions appear on hover (and stay interactive while their menu is open).
            actions.set_opacity(if ui.rect_contains_pointer(r) || active { 1. } else { 0. });
            if !collection {
                let more = icons::button(&mut actions, Icon::More, "More actions");
                egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| row_menu(ui, &mut chosen, true, &track.id));
                if icons::button(&mut actions, Icon::Download, "Download MP3").clicked() { chosen = Some(CardAction::Download); }
                egui::Popup::context_menu(&response).show(|ui| row_menu(ui, &mut chosen, true, &track.id));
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
                ui.label(text(&format!("{} · plays without an internet connection", if saved == 1 { "1 song saved as MP3".to_string() } else { format!("{saved} songs saved as MP3") }), Type::Label));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if buttons::pill(ui, Some(Icon::Folder), "Open folder", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() {
                    #[cfg(feature = "desktop")] native::folder();
                }
                if ui.add_enabled_ui(saved > 1, |ui| buttons::pill(ui, Some(Icon::Shuffle), "Shuffle", Kind::Secondary, Vec2::new(0., size::HIT_L))).inner.clicked() { self.play_downloads(true); }
                if ui.add_enabled_ui(saved > 0, |ui| buttons::pill(ui, Some(Icon::Play), "Play all", Kind::Primary, Vec2::new(0., size::HIT_L))).inner.clicked() { self.play_downloads(false); }
            });
        });
        ui.add_space(space::XL);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            for filter in ["All", "In progress", "Completed", "Failed"] {
                if buttons::chip(ui, filter, self.filter == filter).clicked() { self.filter = filter.into(); }
            }
        });
        ui.add_space(space::L);
        let filter = self.filter.as_str();
        let shown = |j: &&crate::model::Job| match filter {
            "In progress" => ["queued", "downloading", "converting"].contains(&j.status.as_str()),
            "Completed" => j.status == "completed",
            "Failed" => ["failed", "cancelled"].contains(&j.status.as_str()),
            _ => true,
        };
        if !self.snapshot.jobs.iter().any(|j| shown(&j)) {
            ui.add_space(space::XXXL);
            super::shell::empty_note(ui, Icon::Download, "Your offline collection starts here", "Download a song from its menu to keep an MP3 on this computer.");
        }
        ui.spacing_mut().item_spacing.y = space::S;
        // Rows are drawn from a borrow of the job list; at most one action is applied afterwards.
        enum JobAction { Play, Reveal, Retry, Cancel, Delete }
        let mut chosen: Option<(JobAction, usize)> = None;
        let gap = ui.spacing().item_spacing.y;
        let last = self.snapshot.jobs.iter().rposition(|j| shown(&j));
        for (index, job) in self.snapshot.jobs.iter().enumerate().filter(|(_, j)| shown(j)) {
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
            ui.painter().rect_filled(r, radius::L, color::SURFACE());
            ui.painter().rect_stroke(r, radius::L, egui::Stroke::new(1_f32, color::STROKE()), egui::StrokeKind::Inside);
            let response = if job.status == "completed" {
                if response.hovered() { ui.painter().rect_filled(r, radius::L, color::SURFACE_STRONG()); }
                if response.double_clicked() { chosen = Some((JobAction::Play, index)); }
                response.on_hover_text("Double-click to play")
            } else { response };
            let _ = &response;
            let cover = Rect::from_min_size(Pos2::new(r.left() + 12., r.top() + 12.), Vec2::splat(52.));
            ui.painter().rect_filled(cover, radius::M, color::SKELETON());
            Self::cover(&job.track, cover.size()).corner_radius(radius::M).paint_at(ui, cover);
            let actions_width = if job.status == "completed" { 256. } else { 110. };
            let inset = 16.;
            let x = cover.right() + space::L;
            let max_w = r.right() - actions_width - x - space::L;
            let p = ui.painter();
            theme::paint_line(p, Pos2::new(x, cover.top() + 2.), egui::Align2::LEFT_TOP, &lyrics::clean(&job.track).0, font(Type::BodyStrong), color::TEXT(), max_w);
            theme::paint_line(p, Pos2::new(x, cover.top() + 22.), egui::Align2::LEFT_TOP, &presentation::artist(&job.track), font(Type::Label), color::TEXT_2(), max_w);
            let status = match job.status.as_str() { "queued" => "Waiting to download".into(), "downloading" => format!("Downloading · {:.0}%", job.progress), "converting" => "Preparing MP3…".into(), "completed" => "Saved · MP3".into(), "cancelled" => "Cancelled".into(), _ => "Download failed".into() };
            let status_color = if failed { color::DANGER() } else if job.status == "completed" { color::SUCCESS() } else { color::TEXT_3() };
            let sy = cover.top() + 42.;
            if active {
                let bar = Rect::from_min_size(Pos2::new(x, sy + 4.), Vec2::new(max_w.min(260.), 4.));
                p.rect_filled(bar, 2., color::STROKE_STRONG());
                p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * (job.progress / 100.).clamp(0., 1.), 4.)), 2., theme::accent(ui.ctx()));
                p.text(Pos2::new(bar.right() + space::M, bar.center().y), egui::Align2::LEFT_CENTER, status, font(Type::Caption), status_color);
            } else {
                p.text(Pos2::new(x, sy + 6.), egui::Align2::LEFT_CENTER, status, font(Type::Caption), status_color);
            }
            if !job.error.is_empty() {
                let rect = theme::paint_line(p, Pos2::new(x, sy + 20.), egui::Align2::LEFT_TOP, &job.error, font(Type::Caption), color::TEXT_3(), max_w);
                ui.interact(rect, egui::Id::new(("job-error", &job.key)), egui::Sense::hover()).on_hover_text(&job.error);
            }
            let mut actions = ui.new_child(egui::UiBuilder::new().id_salt(("download-actions", &job.key)).max_rect(Rect::from_min_max(Pos2::new(r.right() - actions_width, r.top()), r.max - Vec2::new(inset, 0.))).layout(Layout::right_to_left(Align::Center)));
            actions.spacing_mut().item_spacing.x = space::S;
            let h = Vec2::new(0., size::HIT);
            if job.status == "completed" {
                if icons::button(&mut actions, Icon::Trash, "Delete download").clicked() { chosen = Some((JobAction::Delete, index)); }
                if buttons::pill(&mut actions, Some(Icon::Folder), "Show", Kind::Ghost, h).on_hover_text("Show in folder").clicked() { chosen = Some((JobAction::Reveal, index)); }
                if buttons::pill(&mut actions, Some(Icon::Play), "Play", Kind::Secondary, h).clicked() { chosen = Some((JobAction::Play, index)); }
            } else if failed {
                if icons::button(&mut actions, Icon::Close, "Remove from the list").clicked() { chosen = Some((JobAction::Delete, index)); }
                if buttons::pill(&mut actions, Some(Icon::Refresh), "Retry", Kind::Secondary, h).clicked() { chosen = Some((JobAction::Retry, index)); }
            } else if buttons::pill(&mut actions, None, "Cancel", Kind::Ghost, h).clicked() {
                chosen = Some((JobAction::Cancel, index));
            }
        }
        let Some((action, index)) = chosen else { return };
        let Some(job) = self.snapshot.jobs.get(index) else { return };
        match action {
            JobAction::Play => { let (track, file) = (job.track.clone(), job.file.clone()); self.play(track, Some(file)); }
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
            JobAction::Delete => {
                if job.status == "completed" { self.confirm_delete_download = Some((job.key.clone(), lyrics::clean(&job.track).0)); } else {
                    #[cfg(feature = "desktop")] let _ = native::delete_download(job.key.clone());
                }
            }
        }
    }

    /// In-library lyrics page (the dock's lyrics button opens the immersive view; this remains for navigation history).
    pub(crate) fn lyrics_view(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Lyrics", Some("Lyrics provided by LRCLIB · matching depends on the recording"), self.lyrics_loading);
        ui.horizontal(|ui| {
            if buttons::pill(ui, Some(Icon::Refresh), "Refresh lyrics", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.fetch_lyrics(); }
            ui.add_space(space::S);
            buttons::switch(ui, &mut self.follow, "Follow playback");
            ui.add_space(space::S);
            let mut offset = self.lyrics_offset as f32;
            if buttons::value_slider(ui, "Timing offset", &mut offset, -90.0..=90.0, " s", 360.) { self.lyrics_offset = (offset as f64 * 10.).round() / 10.; }
        });
        ui.add_space(space::XL);
        self.lyrics_content(ui, false);
    }

    pub(crate) fn lyrics_content(&mut self, ui: &mut egui::Ui, immersive: bool) {
        if self.snapshot.current.is_none() {
            super::shell::empty_note(ui, Icon::Lyrics, "Nothing playing", "Play a song to see its lyrics.");
            return;
        }
        if self.lyrics_loading {
            ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(16.).color(color::TEXT_3())); ui.label(text("Finding the right words…", Type::Label)); });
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
            ui.label(text("Instrumental — let the music speak.", Type::Title).color(color::TEXT_2()));
            return;
        }
        if lyrics.synced {
            let position = self.snapshot.position + self.lyrics_offset;
            let active = lyrics::active_index(&lyrics.lines, position);
            let instrumental = lyrics::instrumental_at(&lyrics.lines, position);
            if immersive {
                ui.label(text(if instrumental { "Instrumental" } else if !can_follow && self.follow { "Scroll freely · tracking resumes shortly" } else { "Live lyrics" }, Type::Overline));
                ui.add_space(space::XL);
            }
            let size = if immersive { if ui.available_width() > 650. { 38. } else { 30. } } else { 26. };
            for (index, line) in lyrics.lines.iter().enumerate() {
                let focused = active == Some(index);
                let past = active.is_some_and(|a| index < a);
                let amount = ui.ctx().animate_bool_with_time(egui::Id::new(("lyric-highlight", &self.lyrics_key, index)), focused, ui.style().animation_time * 2.);
                // Solid greys keep every line readable (≥ 5.9:1); the sung line is brightest.
                let base = if past { color::TEXT_3() } else { color::TEXT_2() };
                let line_color = theme::mix(base, color::TEXT(), amount);
                let response = ui.add(egui::Label::new(egui::RichText::new(if line.text.trim().is_empty() { "•••" } else { &line.text }).size(size).family(theme::strong()).color(line_color).line_height(Some(size * 1.25))).wrap().sense(egui::Sense::click()));
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if focused && can_follow { response.scroll_to_me(Some(Align::Center)); }
                if response.clicked() {
                    #[cfg(feature = "desktop")] native::seek((line.time - self.lyrics_offset).max(0.));
                }
                ui.add_space(if immersive { 18. } else { 12. });
            }
        } else if !lyrics.plain.is_empty() {
            ui.label(text("Timing is unavailable for this version.", Type::Caption));
            ui.add_space(space::L);
            ui.label(text(lyrics.plain.as_str(), Type::Title).family(egui::FontFamily::Proportional).color(color::TEXT()).line_height(Some(30.)));
        } else {
            ui.label(text("Lyrics are unavailable for this recording.", Type::Label));
        }
    }
}

pub(crate) fn row_menu(ui: &mut egui::Ui, chosen: &mut Option<CardAction>, downloadable: bool, id: &str) {
    ui.set_min_width(212.);
    if buttons::menu_item(ui, Some(Icon::Next), "Play next").clicked() { *chosen = Some(CardAction::PlayNext); ui.close(); }
    if buttons::menu_item(ui, Some(Icon::Queue), "Add to queue").clicked() { *chosen = Some(CardAction::AddToQueue); ui.close(); }
    buttons::menu_separator(ui);
    let liked = crate::music::library::is_liked(id);
    if buttons::menu_item(ui, Some(if liked { Icon::HeartFilled } else { Icon::Heart }), if liked { "Remove from Liked music" } else { "Like" }).clicked() { *chosen = Some(CardAction::Like); ui.close(); }
    if buttons::menu_item(ui, Some(Icon::Plus), "Add to playlist…").clicked() { *chosen = Some(CardAction::AddToPlaylist); ui.close(); }
    if ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new(super::library::EDITABLE_COLLECTION))).unwrap_or(false)
        && buttons::menu_row(ui, Some(Icon::Trash), "Remove from this playlist", buttons::Accessory::None, true).clicked() { *chosen = Some(CardAction::RemoveFromPlaylist); ui.close(); }
    if downloadable {
        buttons::menu_separator(ui);
        if buttons::menu_item(ui, Some(Icon::Download), "Download MP3").clicked() { *chosen = Some(CardAction::Download); ui.close(); }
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
