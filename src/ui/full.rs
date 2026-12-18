//! Full-screen Now Playing: artwork (and the embedded official player area) or lyrics, beside
//! the floating sidebar, which carries navigation and the player here too.
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::model::Track;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use super::shell::{Shell, FLOAT_GAP};
use crate::{lyrics, presentation, Nigtube};
use eframe::egui::{self, Align, Layout, Pos2, Rect, Vec2};

impl Nigtube {
    /// Shared top bar for both full-screen views.
    fn full_toolbar(&mut self, ctx: &egui::Context, top: Rect) {
        Self::region(ctx, "full-toolbar", top, super::margins::TOOLBAR, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                if buttons::pill(ui, Some(Icon::Back), "Library", Kind::Ghost, Vec2::new(0., size::HIT_L)).on_hover_text("Back to library (Esc)").clicked() {
                    self.close_full_player(ctx);
                }
                // Centre the switch on the bar itself, not on the space left after the back button.
                const VIEWS: [&str; 2] = ["Artwork", "Lyrics"];
                let segment_w = buttons::segmented_width(ui, &VIEWS);
                let left_gap = (top.center().x - segment_w * 0.5 - ui.cursor().left()).max(space::S);
                ui.add_space(left_gap);
                if let Some(choice) = buttons::segmented(ui, "full-view", &VIEWS, if self.full_lyrics { 1 } else { 0 }) {
                    if choice == 1 { self.open_lyrics(ctx); } else { self.full_lyrics = false; }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = space::XS;
                    if icons::button(ui, Icon::Audio, "Audio output & effects").clicked() { self.open_audio(); }
                    if self.full_lyrics {
                        let more = icons::button(ui, Icon::More, "Lyrics settings");
                        egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| {
                            ui.set_min_width(280.);
                            buttons::menu_heading(ui, "Lyrics");
                            ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut self.lyrics_thread, "Show as a text thread"); });
                            ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut self.follow, "Follow playback"); });
                            ui.horizontal(|ui| {
                                ui.add_space(space::S);
                                let mut offset = self.lyrics_offset as f32;
            if buttons::value_slider(ui, "Timing offset", &mut offset, -90.0..=90.0, " s", 260.) { self.lyrics_offset = (offset as f64 * 10.).round() / 10.; }
                            });
                            buttons::menu_separator(ui);
                            if buttons::menu_item(ui, Some(Icon::Refresh), "Refresh lyrics").clicked() { self.fetch_lyrics(); ui.close(); }
                        });
                        if self.follow && ui.input(|i| i.time) < self.lyrics_manual_until && buttons::pill(ui, None, "Resume follow", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() {
                            self.lyrics_manual_until = 0.;
                        }
                    }
                    ui.add_space(space::S);
                    ui.label(text("to exit", Type::Caption));
                    buttons::keycap(ui, "Esc");
                });
            });
        });
    }

    pub(crate) fn full_player_view(&mut self, ctx: &egui::Context, screen: Rect, layout: Shell, open: f32) {
        let top = layout.top;
        // The Up next card is laid out below, so its glass pane uses last frame's rect.
        let card = self.full_card.take().map(|r| (r, radius::XL)).unwrap_or((Rect::NOTHING, 0.));
        self.background(ctx, screen, &[(layout.sidebar, radius::XXL), (top, radius::XXL), card]);
        // The sidebar comes first, so Tab moves through it before the toolbar and the song.
        self.sidebar(ctx, layout.sidebar, open);
        self.full_toolbar(ctx, top);
        let area = Rect::from_min_max(Pos2::new(top.left() + 32., top.bottom() + 32.), Pos2::new(top.right() - 32., screen.bottom() - FLOAT_GAP - 32.));
        let Some(track) = self.snapshot.current.clone().or_else(|| self.featured()) else { return; };
        // Artwork column + info column, centred together as one composition.
        let info_w = (area.width() * 0.36).clamp(320., 520.);
        let gap = (area.width() * 0.06).clamp(40., 96.);
        let side = (area.height()).min(area.width() - info_w - gap).min(620.).max(200.);
        let total = side + gap + info_w;
        let left = area.center().x - total * 0.5;
        let cover = Rect::from_min_size(Pos2::new(left, area.center().y - side * 0.5), Vec2::splat(side));
        // The region keeps 40 pt around the artwork for its shadow without reaching the info column.
        Self::region(ctx, "full-artwork", cover.expand(40.), egui::Margin::same(40), |ui| {
            theme::art_shadow(ui.painter(), cover, radius::XXL, 40.);
            ui.painter().rect_filled(cover, radius::XXL, color::SKELETON);
            self.featured_art(ui, &track, side, radius::XXL);
        });
        let info = Rect::from_min_max(Pos2::new(cover.right() + gap, cover.top()), Pos2::new(cover.right() + gap + info_w, cover.bottom()));
        Self::region(ctx, "full-song-info", info.expand2(Vec2::new(24., 24.)), super::margins::DEFAULT, |ui| {
            self.full_info(ui, &track, info.height());
        });
    }

    fn full_info(&mut self, ui: &mut egui::Ui, track: &Track, height: f32) {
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
        let mut job = egui::text::LayoutJob::simple(title, font(theme::hero_for(width, 360.)), color::TEXT, width);
        job.wrap.max_rows = 2;
        ui.add(egui::Label::new(job).selectable(false));
        ui.add_space(space::S);
        ui.add(egui::Label::new(text(presentation::artist(track), Type::Title).color(color::TEXT_2).family(egui::FontFamily::Proportional)).truncate().selectable(false));
        ui.add_space(space::XL);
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
            if !track.id.starts_with("browse:") && buttons::pill(ui, Some(Icon::Download), "Download MP3", Kind::Secondary, h).clicked() { self.download(track.clone()); }
        });
        for error in [self.snapshot.error.clone(), self.snapshot.audio.error.clone()] {
            if !error.is_empty() {
                ui.add_space(space::S);
                ui.add(egui::Label::new(text(error, Type::Label).color(color::DANGER)).wrap());
            }
        }
        // Up next, as a card whose foot lines up with the artwork's (a glass pane when glass is on).
        let start = match self.queue.cursor { Some(c) if current => c + 1, _ => self.queue.tracks.len() };
        let used = ui.cursor().top() - ui.max_rect().top();
        let row = size::ROW;
        let gap = ui.spacing().item_spacing.y;
        let chrome = 20. + size::HIT + gap + space::XXL;
        let room = ((height - used - chrome) / (row + gap)).floor().clamp(0., 6.) as usize;
        let rows = room.min(self.queue.tracks.len().saturating_sub(start));
        if rows == 0 { return; }
        let card_h = 20. + size::HIT + rows as f32 * (row + gap);
        ui.add_space((height - used - card_h).max(space::XXL));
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
        if let Some(i) = play { if let Some(t) = self.queue.select(i) { self.play(t, None); } }
    }

    pub(crate) fn full_lyrics_view(&mut self, ctx: &egui::Context, screen: Rect, layout: Shell, open: f32) {
        let top = layout.top;
        self.full_card = None;
        self.background(ctx, screen, &[(layout.sidebar, radius::XXL), (top, radius::XXL)]);
        self.sidebar(ctx, layout.sidebar, open);
        self.full_toolbar(ctx, top);
        let bottom = screen.bottom() - FLOAT_GAP;
        if self.lyrics_thread {
            // The thread takes the whole stage: its own header names the song.
            let stage = Rect::from_min_max(Pos2::new(top.left(), top.bottom() + FLOAT_GAP + 8.), Pos2::new(top.right(), bottom));
            Self::region(ctx, "thread-lyrics", stage, egui::Margin::ZERO, |ui| {
                self.thread_lyrics(ui, stage);
            });
            return;
        }
        let area = Rect::from_min_max(Pos2::new(top.left() + 32., top.bottom() + 32.), Pos2::new(top.right() - 32., bottom - 32.));
        let left_width = (area.width() * 0.3).clamp(260., 400.);
        let left = Rect::from_min_size(area.min, Vec2::new(left_width, area.height()));
        let compact = area.height() < 560.;
        let side = (left_width - 24.).min((area.height() - 240.).clamp(140., 352.));
        // Centre the artwork, title and artist as one block beside the lyrics; the source note
        // sits at the column's foot so it never competes with the song.
        let block = side + space::XL + if compact { 56. } else { 96. } + space::XS + 28.;
        let lead = ((left.height() - block) * 0.5 - 24.).max(0.);
        Self::region(ctx, "lyrics-artwork", left, egui::Margin { left: 0, right: 24, top: 0, bottom: 0 }, |ui| {
            ui.add_space(lead);
            if let Some(track) = self.snapshot.current.clone().or_else(|| self.featured()) {
                let r = Rect::from_min_size(ui.cursor().min, Vec2::splat(side));
                theme::art_shadow(ui.painter(), r, radius::L, 24.);
                self.featured_art(ui, &track, side, radius::L);
                ui.add_space(space::XL);
                let (title, _) = lyrics::clean(&track);
                let mut job = egui::text::LayoutJob::simple(title, font(if compact { Type::Title } else { Type::Display }), color::TEXT, side.max(200.));
                job.wrap.max_rows = 2;
                ui.add(egui::Label::new(job).selectable(false));
                ui.add_space(space::XS);
                ui.label(text(presentation::artist(&track), Type::Headline).color(color::TEXT_2).family(egui::FontFamily::Proportional));
            }
        });
        let note = Rect::from_min_max(Pos2::new(left.left(), left.bottom() - 20.), left.max);
        Self::region(ctx, "lyrics-source", note, egui::Margin::ZERO, |ui| {
            ui.label(text("Lyrics from LRCLIB. Click a line to jump to it.", Type::Caption));
        });
        // The lyric column runs from under the top bar to the window's foot; lines fade out at its edges.
        let words = Rect::from_min_max(Pos2::new(left.right() + 40., top.bottom() + FLOAT_GAP + 12.), Pos2::new(area.right(), bottom));
        Self::region(ctx, "immersive-lyrics", words, egui::Margin::ZERO, |ui| {
            self.floating_lyrics(ui, words);
        });
    }
}
