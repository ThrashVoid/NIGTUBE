//! Now Playing: artwork (and the embedded official player area), the song and Up next, with
//! the lyrics beside them; in full screen the lyrics take the stage. The floating sidebar
//! carries navigation and the player here too.
use super::kinetic::{Face, Style};
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use super::shell::{Shell, FLOAT_GAP};
use crate::{lyrics, presentation, SkewPlay};
use eframe::egui::{self, Align, Layout, Pos2, Rect, Vec2};

impl SkewPlay {
    /// Whether the window is in operating-system full screen right now.
    pub(crate) fn os_fullscreen(ctx: &egui::Context) -> bool {
        static PREVIEW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *PREVIEW.get_or_init(|| std::env::args().any(|a| a == "--preview-fullscreen")) || ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
    }

    /// The top bar of Now Playing: back to the library, the lyrics settings and the
    /// full-screen switch (full screen is only ever entered from here, F11 or Settings).
    fn full_toolbar(&mut self, ctx: &egui::Context, top: Rect) {
        let fullscreen = Self::os_fullscreen(ctx);
        Self::region(ctx, "full-toolbar", top, super::margins::TOOLBAR, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                if buttons::pill(ui, Some(Icon::Back), "Library", Kind::Ghost, Vec2::new(0., size::HIT_L)).on_hover_text("Back to library (Esc)").clicked() {
                    self.close_full_player(ctx);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = space::XS;
                    let (icon, label) = if fullscreen { (Icon::Collapse, "Exit full screen (F11)") } else { (Icon::Expand, "Full screen (F11)") };
                    if buttons::pill(ui, Some(icon), if fullscreen { "Exit full screen" } else { "Full screen" }, Kind::Secondary, Vec2::new(0., size::HIT)).on_hover_text(label).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
                    }
                    let more = icons::button(ui, Icon::More, "Lyrics settings");
                    egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                        // Small screens can't show all of it at once.
                        let tall = (ctx.content_rect().bottom() - top.bottom() - space::L).max(160.);
                        egui::ScrollArea::vertical().max_height(tall).min_scrolled_height(tall).show(ui, |ui| {
                            ui.set_width(500.);
                            buttons::menu_heading(ui, "Lyrics style");
                            let styles: Vec<Style> = Style::all().collect();
                            ui.columns(3, |sides| for (side, styles) in sides.iter_mut().zip(styles.chunks(styles.len().div_ceil(3))) {
                                for &style in styles {
                                    if buttons::menu_choice(side, self.lyrics_style == style, style.name()).clicked() { self.lyrics_style = style; self.save_preferences(); }
                                }
                            });
                            if self.lyrics_style.moves() {
                                buttons::menu_heading(ui, "Type");
                                let faces: Vec<Face> = Face::all().collect();
                                ui.columns(3, |sides| for (side, faces) in sides.iter_mut().zip(faces.chunks(faces.len().div_ceil(3))) {
                                    for &face in faces {
                                        if buttons::menu_choice(side, self.lyrics_face == face, face.name()).clicked() { self.lyrics_face = face; self.save_preferences(); }
                                    }
                                });
                            }
                            buttons::menu_separator(ui);
                            let into = crate::translate::name(&self.translate_to).unwrap_or_default();
                            let mut on = self.translate;
                            ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut on, &format!("Translate into {into}")).on_hover_text("Sends the words of the songs you play to Google Translate. The language is in Settings."); });
                            if on != self.translate { self.set_translation(on, None); }
                            ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut self.follow, "Follow playback"); });
                            let deep = self.deep_lyrics;
                            ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut self.deep_lyrics, "3D letters"); });
                            if deep != self.deep_lyrics { self.save_preferences(); }
                            let glow = self.glow_lyrics;
                            ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut self.glow_lyrics, "Glow"); });
                            if glow != self.glow_lyrics { self.save_preferences(); }
                            let mut censor = self.censor;
                            ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut censor, "Censor swear words"); });
                            if censor != self.censor { self.set_censor(censor); }
                            ui.horizontal(|ui| {
                                ui.add_space(space::S);
                                let mut offset = self.lyrics_offset as f32;
                                if buttons::value_slider_from(ui, "This song", &mut offset, -20.0..=20.0, " s", 300., Some(0.)) { self.set_lyrics_offset((offset as f64 * 10.).round() / 10.); }
                            }).response.on_hover_text("Moves these lyrics against the song. Remembered for this song.");
                            ui.horizontal(|ui| {
                                ui.add_space(space::S);
                                let mut delay = self.sound_delay();
                                if buttons::value_slider(ui, "Sound delay", &mut delay, 0.0..=500.0, " ms", 300.) { self.set_sound_delay((delay / 10.).round() * 10.); }
                            }).response.on_hover_text("For wireless headphones and speakers, which play a moment late: raise it until the words match. Remembered for this output.");
                            buttons::menu_separator(ui);
                            if buttons::menu_item(ui, Some(Icon::Refresh), "Refresh lyrics").clicked() { self.fetch_lyrics(true); ui.close(); }
                        });
                    });
                    if let Some(note) = self.translation_note() {
                        ui.label(text(note, Type::Caption));
                        if !self.translate_error.is_empty() && buttons::pill(ui, None, "Try again", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { self.set_translation(true, None); }
                        ui.add_space(space::S);
                    }
                    if self.lyrics.as_ref().is_some_and(|l| l.loose && !l.unsure) && !self.lyrics_loading {
                        ui.label(text("Timed for another version", Type::Caption)).on_hover_text("These lyrics were timed for a longer or shorter version of this song, so they may drift. “This song” in the lyrics settings moves them.");
                        ui.add_space(space::S);
                    }
                    if self.lyrics.as_ref().is_some_and(|l| l.unsure) && !self.lyrics_loading {
                        ui.label(text("Lyrics matched by title only", Type::Caption)).on_hover_text("No lyrics site lists this song with its artist. These words are from a song with the same name and length, so they may not be this one's.");
                        ui.add_space(space::S);
                    }
                    if self.follow && ui.input(|i| i.time) < self.lyrics_manual_until && buttons::pill(ui, None, "Resume follow", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() {
                        self.lyrics_manual_until = 0.;
                    }
                    ui.add_space(space::S);
                    ui.label(text(if fullscreen { "to leave full screen" } else { "to go back" }, Type::Caption));
                    buttons::keycap(ui, "Esc");
                });
            });
        });
    }

    /// Now Playing: the artwork, the song and Up next in one column, the lyrics beside it.
    /// In full screen the lyrics take the stage, as in Apple Music: a wider, larger lyric
    /// column, and the artwork and song alone at the left, without the queue.
    pub(crate) fn full_player_view(&mut self, ctx: &egui::Context, screen: Rect, layout: Shell, open: f32) {
        let top = layout.top;
        let fullscreen = Self::os_fullscreen(ctx);
        // The moving styles take the whole view, except beside the online player, whose video has
        // to stay in sight.
        #[cfg(all(windows, feature = "desktop"))]
        let online = crate::embedded::active();
        #[cfg(not(all(windows, feature = "desktop")))]
        let online = false;
        if self.lyrics_style.moves() && !online && self.snapshot.current.is_some() { return self.lyrics_stage(ctx, screen, layout, open, fullscreen); }
        // The Up next card is laid out below, so its glass pane uses last frame's rect.
        let card = if fullscreen { self.full_card = None; (Rect::NOTHING, 0.) } else { self.full_card.take().map(|r| (r, radius::XL)).unwrap_or((Rect::NOTHING, 0.)) };
        self.background(ctx, screen, &[(layout.sidebar, radius::XXL), (top, radius::XXL), card]);
        // The sidebar comes first, so Tab moves through it before the toolbar and the song.
        self.sidebar(ctx, layout.sidebar, open, false);
        self.full_toolbar(ctx, top);
        let bottom = screen.bottom() - FLOAT_GAP;
        let area = Rect::from_min_max(Pos2::new(top.left() + 24., top.bottom() + 28.), Pos2::new(top.right() - 24., bottom - 24.));
        let Some(track) = self.snapshot.current.clone().or_else(|| self.featured()) else { return; };
        // On a short window the cover is small, with the song beside it, so Up next still fits.
        let short = !fullscreen && area.height() < 660.;
        let left_w = if fullscreen { (area.width() * 0.30).clamp(300., 500.) } else { (area.width() * 0.36).clamp(280., 440.) };
        let gap = if fullscreen { (area.width() * 0.05).clamp(40., 96.) } else { 40. };
        let left = Rect::from_min_size(area.min, Vec2::new(left_w, area.height()));
        // Artwork: in full screen it and the song sit centred in the column; otherwise at the
        // top, with Up next below them.
        let side = if fullscreen { left_w.min(area.height() * 0.56) } else if short { (left_w * 0.38).min(132.) } else { left_w.min((area.height() * 0.42).max(160.)) };
        let block = side + space::XL + 200.;
        let lead = if fullscreen { ((area.height() - block) * 0.5).max(0.) } else { 0. };
        let cover = Rect::from_min_size(Pos2::new(left.left(), left.top() + lead), Vec2::splat(side));
        Self::region(ctx, "full-artwork", cover.expand(32.), egui::Margin::same(32), |ui| {
            theme::art_shadow(ui.painter(), cover, radius::XL, 32.);
            ui.painter().rect_filled(cover, radius::XL, color::SKELETON);
            self.featured_art(ui, &track, side, radius::XL);
        });
        if short {
            let beside = Rect::from_min_max(Pos2::new(cover.right() + space::L, cover.top()), Pos2::new(left.right(), cover.bottom()));
            Self::region(ctx, "full-song-title", beside, egui::Margin::ZERO, |ui| { self.song_heading(ui, &track, Type::Title, Type::Body); });
        }
        let info = Rect::from_min_max(Pos2::new(left.left(), cover.bottom() + if short { space::L } else { space::XL }), Pos2::new(left.right(), area.bottom()));
        Self::region(ctx, "full-song-info", info, egui::Margin::ZERO, |ui| {
            self.full_info(ui, &track, info.height(), !fullscreen, !short);
        });
        if fullscreen { self.tap_on(ctx, screen, &[layout.sidebar, top, info]); self.tap_sign(ctx, screen.center()); }
        // Lyrics: from under the top bar to the window's foot; lines fade out at its edges.
        let words = Rect::from_min_max(Pos2::new(left.right() + gap, top.bottom() + FLOAT_GAP + 8.), Pos2::new(area.right(), bottom));
        // Full screen has no room for the thread's bubbles to matter: large lines take its place.
        if self.lyrics_style.moves() {
            let style = self.lyrics_style;
            Self::region(ctx, "moving-lyrics", words, egui::Margin::ZERO, |ui| { self.moving_lyrics(ui, words, style); });
        } else if self.lyrics_style == Style::Thread && !fullscreen {
            Self::region(ctx, "thread-lyrics", words, egui::Margin::ZERO, |ui| { self.thread_lyrics(ui, words, false); });
        } else {
            Self::region(ctx, "immersive-lyrics", words, egui::Margin::ZERO, |ui| { self.floating_lyrics(ui, words); });
        }
    }

    /// Now Playing with the moving lyrics: they have the view to themselves, over the song's name.
    /// In full screen everything else goes away a moment after the pointer last moved.
    fn lyrics_stage(&mut self, ctx: &egui::Context, screen: Rect, layout: Shell, open: f32, fullscreen: bool) {
        self.full_card = None;
        let resting = fullscreen && self.live && self.snapshot.playing && ctx.input(|i| i.pointer.time_since_last_movement() > 2.5) && !egui::Popup::is_any_open(ctx);
        // A click anywhere but on the bars pauses, and another goes on.
        let bars = if self.stage_bare { [Rect::NOTHING; 2] } else { [layout.sidebar, layout.top] };
        self.tap_on(ctx, screen, &bars);
        self.tap_sign(ctx, screen.center());
        let away = ctx.animate_bool_with_time(egui::Id::new("lyrics-stage-rest"), resting, if self.live { 0.35 } else { 0. });
        let (sidebar, top) = (layout.sidebar, layout.top);
        let gone = away > 0.5;
        self.stage_bare = gone;
        if gone {
            self.background(ctx, screen, &[(Rect::NOTHING, 0.), (Rect::NOTHING, 0.), (Rect::NOTHING, 0.)]);
            if resting { ctx.set_cursor_icon(egui::CursorIcon::None); }
        } else {
            self.background(ctx, screen, &[(sidebar, radius::XXL), (top, radius::XXL), (Rect::NOTHING, 0.)]);
            self.sidebar(ctx, sidebar, open, false);
            self.full_toolbar(ctx, top);
        }
        let around = Rect::from_min_max(Pos2::new(top.left(), top.bottom() + FLOAT_GAP), Pos2::new(top.right(), screen.bottom() - FLOAT_GAP));
        let whole = screen.shrink2(Vec2::new(screen.width() * 0.03, screen.height() * 0.03));
        let t = away * away * (3. - 2. * away);
        let area = Rect::from_min_max(around.min + (whole.min - around.min) * t, around.max + (whole.max - around.max) * t);
        const FOOT: f32 = 60.;
        let words = Rect::from_min_max(area.min, Pos2::new(area.right(), area.bottom() - FOOT - space::S));
        let foot = Rect::from_min_max(Pos2::new(area.left() + space::XL, area.bottom() - FOOT), Pos2::new(area.right() - space::XL, area.bottom()));
        let style = self.lyrics_style;
        Self::region(ctx, "moving-lyrics", words, egui::Margin::ZERO, |ui| { self.moving_lyrics(ui, words, style); });
        let Some(track) = self.snapshot.current.clone() else { return };
        Self::region(ctx, "lyrics-stage-song", foot, egui::Margin::ZERO, |ui| {
            let cover = Rect::from_min_size(Pos2::new(foot.left(), foot.center().y - 24.), Vec2::splat(48.));
            ui.put(cover, Self::cover(&track, cover.size()).corner_radius(radius::M));
            let (title, _) = lyrics::clean(&track);
            let half = foot.width() * 0.42 - 64.;
            theme::paint_line(ui.painter(), Pos2::new(cover.right() + space::M, foot.center().y - 11.), egui::Align2::LEFT_CENTER, &title, font(Type::Subhead), color::TEXT, half);
            theme::paint_line(ui.painter(), Pos2::new(cover.right() + space::M, foot.center().y + 11.), egui::Align2::LEFT_CENTER, &presentation::artist(&track), font(Type::Body), color::TEXT_2, half);
            // Across from it: what the line means, or what is sung next.
            let Some(lyrics) = self.lyrics.as_ref().filter(|l| l.synced) else { return };
            let now = lyrics::active_index(&lyrics.lines, self.lyrics_time());
            let meant = now.and_then(|i| self.translation()?.line(i)).map(|w| (w.to_owned(), color::TEXT));
            let next = lyrics.lines.get(now.map_or(0, |i| i + 1)).filter(|l| !l.text.trim().is_empty()).map(|l| (l.text.clone(), color::TEXT_3));
            if let Some((words, tone)) = meant.or(next) {
                theme::paint_line(ui.painter(), Pos2::new(foot.right(), foot.center().y), egui::Align2::RIGHT_CENTER, &words, egui::FontId::proportional(17.), tone, foot.width() * 0.52);
            }
        });
    }

    /// The state line, title and artist.
    fn song_heading(&self, ui: &mut egui::Ui, track: &Track, title_type: Type, artist_type: Type) {
        let current = self.snapshot.current.is_some();
        let width = ui.available_width();
        let state = if self.snapshot.preparing && !self.snapshot.playing { "Connecting to audio" } else if current { "Now playing" } else { "Ready to play" };
        ui.horizontal(|ui| {
            if current {
                let (r, _) = ui.allocate_exact_size(Vec2::new(12., 14.), egui::Sense::hover());
                buttons::equalizer(ui.painter(), Rect::from_center_size(r.center(), Vec2::new(11., 10.)), theme::accent(ui.ctx()), ui.input(|i| i.time), self.snapshot.playing && self.live);
                ui.add_space(space::XS);
            }
            ui.label(text(state, Type::Overline).color(theme::accent(ui.ctx())));
        });
        ui.add_space(space::S);
        let (title, _) = lyrics::clean(track);
        let title_font = if title_type == Type::Hero { theme::hero_for(width, 360.) } else { title_type };
        if crate::script::needs(&title) { 
            let laid = crate::script::Laid::new(ui.painter(), &title, &font(title_font), width);
            let (r, _) = ui.allocate_exact_size(laid.size(), egui::Sense::hover());
            crate::script::paint(ui.painter(), &laid, r.min, &[], 0., |_| color::TEXT);
        } else {
        let mut job = egui::text::LayoutJob::simple(title, font(title_font), color::TEXT, width);
        job.wrap.max_rows = 2;
        ui.add(egui::Label::new(job).selectable(false));
        }
        ui.add_space(space::S);
        ui.add(egui::Label::new(text(presentation::artist(track), artist_type).color(color::TEXT_2).family(egui::FontFamily::Proportional)).truncate().selectable(false));
        self.spotify_line(ui, track);
    }

    fn full_info(&mut self, ui: &mut egui::Ui, track: &Track, height: f32, queue: bool, heading: bool) {
        let current = self.snapshot.current.is_some();
        let width = ui.available_width();
        if heading {
            self.song_heading(ui, track, if queue { Type::Display } else { Type::Hero }, Type::Title);
            ui.add_space(space::XL);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            let h = Vec2::new(0., size::HIT_L + 2.);
            if !current && ui.add_enabled_ui(!self.snapshot.preparing, |ui| buttons::pill(ui, Some(Icon::Play), "Play", Kind::Primary, h)).inner.clicked() {
                self.play_selection(track.clone());
            }
            // The sidebar player already has the queue button, so only offer to add a song that isn't playing.
            if !current && !track.id.starts_with("browse:") && buttons::pill(ui, Some(Icon::Queue), "Add to queue", Kind::Secondary, h).clicked() {
                self.queue_add(track.clone(), false);
            }
            let menu = self.menu_for(track);
            if menu.online && !menu.saved && buttons::pill(ui, Some(Icon::Download), "Download", Kind::Secondary, h).clicked() { self.download(track.clone()); }
            if menu.saved && buttons::pill(ui, Some(Icon::Check), "Downloaded", Kind::Ghost, h).on_hover_text("Saved on this computer").clicked() { self.go_to(&ui.ctx().clone(), "downloads"); }
            if let Some(liked) = menu.liked {
                if buttons::pill(ui, Some(if liked { Icon::HeartFilled } else { Icon::Heart }), if liked { "Liked" } else { "Like" }, Kind::Secondary, h).clicked() { self.toggle_like(track.clone()); }
            }
        });
        for error in [self.snapshot.error.clone(), self.snapshot.audio.error.clone()] {
            if !error.is_empty() {
                ui.add_space(space::S);
                ui.add(egui::Label::new(text(error, Type::Label).color(color::DANGER)).wrap());
            }
        }
        if !queue { return; }
        // Up next, as a card filling the column's foot (a glass pane when glass is on).
        let start = match self.queue.cursor { Some(c) if current => c + 1, _ => self.queue.tracks.len() };
        let used = ui.cursor().top() - ui.max_rect().top();
        let row = size::ROW;
        let gap = ui.spacing().item_spacing.y;
        let chrome = 20. + size::HIT + gap + space::XXL;
        let room = ((height - used - chrome) / (row + gap)).floor().clamp(0., 8.) as usize;
        let rows = room.min(self.queue.tracks.len().saturating_sub(start));
        if rows == 0 { return; }
        let card_h = 20. + size::HIT + rows as f32 * (row + gap);
        ui.add_space(space::XL.min((height - used - card_h).max(0.)));
        let mut play = None;
        let mut open_queue = false;
        let glass = theme::glass();
        let shown = egui::Frame::NONE
            .fill(if glass { egui::Color32::TRANSPARENT } else { theme::mix(theme::stage_from(self.accent), color::FIELD, 0.6) })
            .stroke(if glass { egui::Stroke::NONE } else { egui::Stroke::new(1_f32, color::STROKE) })
            .corner_radius(radius::XL)
            .inner_margin(egui::Margin { left: 16, right: 8, top: 10, bottom: 10 })
            .show(ui, |ui| {
                ui.set_width(width - 24.);
                ui.horizontal(|ui| {
                    ui.set_height(size::HIT);
                    ui.label(text("Up next", Type::Subhead));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if buttons::link(ui, "See all").on_hover_text("Open the queue").clicked() { open_queue = true; }
                    });
                });
                for (index, t) in self.queue.tracks.iter().enumerate().skip(start).take(rows) {
                    if super::shell::compact_row(ui, t, row, false, ("full-next", index)).clicked() { play = Some(index); }
                }
            });
        if glass {
            if self.full_card != Some(shown.response.rect) { ui.ctx().request_repaint(); }
            self.full_card = Some(shown.response.rect);
        }
        if open_queue { self.queue_open = true; }
        if let Some(i) = play { self.play_queued(i); }
    }
}
