//! Now Playing: the cover (or the online player's video) and the song, with the lyrics beside
//! them. What floats over them leaves while nobody moves the pointer.
use super::kinetic::{Face, Style};
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use super::look::Look;
use super::shell::Shell;
use crate::{lyrics, presentation, SkewPlay};
use eframe::egui::{self, Align, Layout, Pos2, Rect, Vec2};

/// The two ends of the top row: the way back, and the lyrics' tools. In Mosaic the pill is in the
/// middle, and they keep clear of it so that all three can be clicked.
fn tools_ends(look: Look, shell: &Shell) -> (Rect, Rect) {
    if look == Look::Afterglow { return shell.head.split_left_right_at_fraction(0.25); }
    let (top, bottom) = (shell.head.top() + 7., shell.head.bottom() - 7.);
    // Beside a wide pill they move closer to the window's edges.
    let beside = shell.head.left() - 10. - shell.page.left();
    let edge = shell.side.min(beside - 124.).max(6.);
    (Rect::from_min_max(Pos2::new(shell.page.left() + edge, top), Pos2::new(shell.head.left() - 10., bottom)),
     Rect::from_min_max(Pos2::new(shell.head.right() + 10., top), Pos2::new(shell.page.right() - edge, bottom)))
}

impl SkewPlay {
    /// Whether the window is in operating-system full screen right now.
    pub(crate) fn os_fullscreen(ctx: &egui::Context) -> bool {
        static PREVIEW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *PREVIEW.get_or_init(|| std::env::args().any(|a| a == "--preview-fullscreen")) || ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
    }

    /// The top row of Now Playing: the way back at `ends.0`, and what the lyrics can do at `ends.1`.
    fn full_tools(&mut self, ctx: &egui::Context, ends: (Rect, Rect), shown: f32) {
        Self::region(ctx, "full-back", ends.0.expand(4.), egui::Margin::same(4), |ui| {
            ui.set_opacity(shown);
            ui.horizontal_centered(|ui| {
                let words = ends.0.width() >= 122.;
                let back = if words { buttons::pill(ui, Some(Icon::ChevronDown), "Library", Kind::Ghost, Vec2::new(0., size::HIT_L)).on_hover_text("Back to library (Esc)") } else { icons::button(ui, Icon::ChevronDown, "Back to library (Esc)") };
                if back.clicked() { self.close_full_player(ctx); }
            });
        });
        Self::region(ctx, "full-tools", ends.1.expand(4.), egui::Margin::same(4), |ui| {
            ui.set_opacity(shown);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.spacing_mut().item_spacing.x = space::XS; self.lyrics_tools(ctx, ui, ends.1.bottom()); });
        });
    }

    /// Full screen, the lyrics settings and what there is to say about these lyrics, from the
    /// right. Its menu opens under `below`.
    pub(crate) fn lyrics_tools(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, below: f32) {
        let fullscreen = Self::os_fullscreen(ctx);
        let (icon, label) = if fullscreen { (Icon::Collapse, "Exit full screen (F11)") } else { (Icon::Expand, "Full screen (F11)") };
        if icons::button(ui, icon, label).clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen)); }
                    let more = icons::button(ui, Icon::Lyrics, "Lyrics settings");
                    egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                        // Small screens can't show all of it at once.
                        let tall = (ctx.content_rect().bottom() - below - space::L).max(160.);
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
                            let before = (self.living_cover, self.edge_light);
                            ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut self.living_cover, "Living cover").on_hover_text("The album cover opens to the whole screen behind the lyrics and moves with the song."); });
                            ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut self.edge_light, "Light around the edge"); });
                            if before != (self.living_cover, self.edge_light) { self.save_preferences(); }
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
                        ui.add(egui::Label::new(text(note, Type::Caption)).truncate());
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
    }

    /// Now Playing in either design.
    pub(crate) fn full_player_view(&mut self, ctx: &egui::Context, screen: Rect, shell: Shell) {
        let fullscreen = Self::os_fullscreen(ctx);
        let step = ctx.style().animation_time;
        let opened = { let t = ctx.animate_bool_with_time(egui::Id::new("now-open"), true, step * 5.); 1. - (1. - t).powi(4) };
        // The online player's video has to stay in sight, with nothing over it.
        #[cfg(all(windows, feature = "desktop"))]
        let online = crate::embedded::active();
        #[cfg(not(all(windows, feature = "desktop")))]
        let online = false;
        // What floats over the lyrics leaves a moment after the pointer last moved, in the window as
        // in full screen, and is back as soon as it moves. The dock stays while it is pointed at.
        let on_dock = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| self.look == Look::Afterglow && shell.dock.contains(p));
        let resting = !online && self.live && self.snapshot.playing && self.snapshot.current.is_some() && ctx.input(|i| i.pointer.time_since_last_movement() > 2.5) && !on_dock && !egui::Popup::is_any_open(ctx) && !self.queue_open;
        let away = ctx.animate_bool_with_time(egui::Id::new("now-rest"), resting, if self.live { 0.45 } else { 0. });
        if fullscreen && away > 0.9 && resting { ctx.set_cursor_icon(egui::CursorIcon::None); }
        self.background(ctx, screen, &[]);
        let ends = tools_ends(self.look, &shell);
        // A click on these is for them and never for the song.
        let floats = if away > 0.5 { [Rect::NOTHING; 2] } else { [ends.0.union(ends.1).expand(4.).union(shell.head), shell.dock] };
        let has_song = self.snapshot.current.is_some();
        let stage = self.lyrics_style.moves() && !online && has_song;
        if self.look == Look::Mosaic && !online && !fullscreen {
            self.mosaic_now(ctx, &shell, |app, words| app.lyrics_in(ctx, words, fullscreen), opened);
        } else if stage {
            self.living_cover(ctx, screen, self.lyrics_style == Style::Wall);
            self.lyrics_stage(ctx, screen, &shell, away, fullscreen);
            self.tap_on(ctx, screen, &floats);
            self.tap_sign(ctx, screen.center());
        } else {
            self.cover_and_lyrics(ctx, &shell, opened, away, fullscreen, online, &floats);
        }
        if away < 0.98 {
            if self.look == Look::Afterglow || online || fullscreen {
                let up = Vec2::new(0., -90. * away);
                self.full_tools(ctx, (ends.0.translate(up), ends.1.translate(up)), 1. - away);
            }
            self.chrome(ctx, &shell, 1., away);
        }
    }

    /// The lyrics in the style that is chosen, in `words`.
    fn lyrics_in(&mut self, ctx: &egui::Context, words: Rect, fullscreen: bool) {
        // Full screen has no room for the thread's bubbles to matter: large lines take its place.
        let style = self.lyrics_style;
        if style.moves() { Self::region(ctx, "moving-lyrics", words, egui::Margin::ZERO, |ui| { self.moving_lyrics(ui, words, style); }); }
        else if style == Style::Thread && !fullscreen { Self::region(ctx, "thread-lyrics", words, egui::Margin::ZERO, |ui| { self.thread_lyrics(ui, words, false); }); }
        else { Self::region(ctx, "immersive-lyrics", words, egui::Margin::ZERO, |ui| { self.floating_lyrics(ui, words); }); }
    }

    /// The cover with the song under it at the left, and the lyrics beside them.
    #[allow(clippy::too_many_arguments)]
    fn cover_and_lyrics(&mut self, ctx: &egui::Context, shell: &Shell, opened: f32, away: f32, fullscreen: bool, online: bool, floats: &[Rect; 2]) {
        let Some(track) = self.snapshot.current.clone().or_else(|| self.featured()) else {
            Self::region(ctx, "main", shell.page, egui::Margin::ZERO, |ui| {
                ui.add_space(shell.page.height() * 0.38);
                super::shell::empty_note(ui, Icon::Music, "Nothing playing", "Pick a song from Home or search to start listening.");
            });
            return;
        };
        let page = shell.page;
        // Mosaic has no dock here, so its cover has room down to the foot.
        let foot = if self.look == Look::Mosaic { page.bottom() - 28. } else { shell.dock.top() - 20. };
        let (top, bottom) = (shell.head.bottom() + 14., foot + (page.bottom() - 40. - foot) * away);
        let under = if self.look == Look::Mosaic { 190. } else { 96. };
        let side = (page.width() * if fullscreen { 0.34 } else { 0.335 }).min(bottom - top - under).clamp(150., 680.);
        let start = page.left() + (page.width() * 0.066).max(shell.side);
        let cover = Rect::from_min_size(Pos2::new(start, top + ((bottom - top - side - under) * 0.5).max(0.)), Vec2::splat(side));
        // The cover grows out of the one in the dock.
        let from = self.dock_cover.filter(|_| opened < 1. && !online && self.look == Look::Afterglow);
        let at = from.map_or(cover, |f| Rect::from_min_max(f.min + (cover.min - f.min) * opened, f.max + (cover.max - f.max) * opened));
        let round = radius::L + (radius::XXL - radius::L) * opened;
        Self::region(ctx, "main", page, egui::Margin::ZERO, |ui| {
            theme::art_shadow(ui.painter(), at, round, 44.);
            ui.painter().rect_filled(at, round, color::SKELETON);
            if online { let mut place = ui.new_child(egui::UiBuilder::new().max_rect(cover)); self.featured_art(&mut place, &track, side, radius::XL); }
            else { Self::cover(&track, cover.size()).corner_radius(round).paint_at(ui, at); }
            ui.set_opacity(opened);
            let buttons_w = 2. * size::HIT + space::S;
            let y = cover.bottom() + 24.;
            let (title, _) = lyrics::clean(&track);
            let fresh = icons::fresh(ctx, egui::Id::new("now-title"), &title);
            let large = (side * 0.075).clamp(22., 38.);
            theme::paint_title(ui.painter(), Pos2::new(cover.left(), y + 10. * (1. - fresh)), egui::Align2::LEFT_TOP, &title, large, color::TEXT.gamma_multiply(fresh), side - buttons_w);
            let sub = if self.snapshot.preparing && !self.snapshot.playing { "Preparing audio…".to_owned() } else { presentation::artist(&track) };
            theme::paint_line(ui.painter(), Pos2::new(cover.left(), y + large * 1.3 + 4. + 10. * (1. - fresh)), egui::Align2::LEFT_TOP, &sub, egui::FontId::proportional(17.), color::TEXT_2.gamma_multiply(fresh), side - buttons_w);
            let mut more = ui.new_child(egui::UiBuilder::new().id_salt("now-song").max_rect(Rect::from_min_max(Pos2::new(cover.right() - buttons_w, y), Pos2::new(cover.right() + 8., y + size::HIT_L))).layout(Layout::right_to_left(Align::Center)));
            self.song_buttons(&mut more, &track);
            if !self.snapshot.current.is_some() {
                let mut play = ui.new_child(egui::UiBuilder::new().id_salt("now-start").max_rect(Rect::from_min_size(Pos2::new(cover.right() - 100., y + size::HIT_L), Vec2::new(100., size::HIT_L))).layout(Layout::right_to_left(Align::Center)));
                if play.add_enabled_ui(!self.snapshot.preparing, |ui| buttons::pill(ui, Some(Icon::Play), "Play", Kind::Primary, Vec2::new(0., size::HIT_L))).inner.clicked() { self.play_selection(track.clone()); }
            }
            if self.look == Look::Mosaic {
                let row = Rect::from_min_size(Pos2::new(cover.left(), y + 96.), Vec2::new(side, 56.));
                self.short_controls(ui, row);
            }
        });
        if fullscreen { self.tap_on(ctx, page, &[floats[0], floats[1], Rect::from_min_max(cover.left_bottom() - Vec2::new(8., 0.), Pos2::new(cover.right() + 8., bottom))]); self.tap_sign(ctx, page.center()); }
        let gap = (page.width() * 0.05).clamp(32., 110.);
        let words = Rect::from_min_max(Pos2::new(cover.right() + gap, shell.head.bottom() + if self.look == Look::Mosaic { 22. } else { 6. }), Pos2::new(page.right() - shell.side * 0.7, if self.look == Look::Mosaic { page.bottom() - 12. } else { shell.dock.top() - 6. + (page.bottom() - shell.dock.top()) * away }));
        self.lyrics_in(ctx, words, fullscreen);
    }

    /// The seek bar and the transport in one row, where no dock has them.
    fn short_controls(&mut self, ui: &mut egui::Ui, row: Rect) {
        use super::shell::{centred, transport};
        let has = self.snapshot.current.is_some();
        let mut seek = ui.new_child(egui::UiBuilder::new().id_salt("now-seek").max_rect(Rect::from_min_size(row.min - Vec2::new(4., 30.), Vec2::new(row.width() + 8., size::HIT))));
        self.seek_bar(&mut seek, row.width() + 8.);
        let y = row.center().y + 8.;
        let c = row.center().x;
        if transport(&mut centred(ui, "now-back", Pos2::new(c - 56., y), size::HIT_L), -1, has, self.snapshot.playing).clicked() { self.skip(-1); }
        if transport(&mut centred(ui, "now-play", Pos2::new(c, y), size::PLAY), 0, self.featured().is_some(), self.snapshot.playing).clicked() { self.play_pause(); }
        if transport(&mut centred(ui, "now-next", Pos2::new(c + 56., y), size::HIT_L), 1, has, self.snapshot.playing).clicked() { self.skip(1); }
        self.volume_button(&mut centred(ui, "now-volume", Pos2::new(row.right() - 14., y), size::HIT));
        self.queue_button(&mut centred(ui, "now-queue", Pos2::new(row.left() + 14., y), size::HIT), has);
    }

    /// Now Playing with the moving lyrics: they have the view to themselves. In full screen
    /// everything else goes a moment after the pointer last moved, and the song's name comes in.
    fn lyrics_stage(&mut self, ctx: &egui::Context, screen: Rect, shell: &Shell, away: f32, fullscreen: bool) {
        let mosaic = self.look == Look::Mosaic;
        let low = if mosaic { screen.bottom() - 20. } else { shell.dock.top() - 6. };
        let around = Rect::from_min_max(Pos2::new(screen.left() + shell.side, shell.head.bottom() + 8.), Pos2::new(screen.right() - shell.side, low));
        let whole = screen.shrink2(Vec2::new(screen.width() * 0.03, screen.height() * 0.03));
        let t = away * away * (3. - 2. * away);
        let area = Rect::from_min_max(around.min + (whole.min - around.min) * t, around.max + (whole.max - around.max) * t);
        const FOOT: f32 = 48.;
        let words = Rect::from_min_max(area.min, Pos2::new(area.right(), area.bottom() - FOOT - space::S));
        let foot = Rect::from_min_max(Pos2::new(area.left() + space::S, area.bottom() - FOOT), Pos2::new(area.right() - space::S, area.bottom()));
        self.lyrics_in(ctx, words, fullscreen);
        let Some(track) = self.snapshot.current.clone() else { return };
        Self::region(ctx, "lyrics-stage-song", foot, egui::Margin::ZERO, |ui| {
            // The dock says what plays while it is there.
            let named = if mosaic { 1. } else { t };
            if named > 0.01 {
                let cover = Rect::from_min_size(Pos2::new(foot.left(), foot.center().y - 24.), Vec2::splat(48.));
                Self::cover(&track, cover.size()).corner_radius(radius::M).tint(egui::Color32::WHITE.gamma_multiply(named)).paint_at(ui, cover);
                let (title, _) = lyrics::clean(&track);
                let half = foot.width() * 0.42 - 64.;
                theme::paint_line(ui.painter(), Pos2::new(cover.right() + space::M, foot.center().y - 11.), egui::Align2::LEFT_CENTER, &title, font(Type::Subhead), color::TEXT.gamma_multiply(named), half);
                theme::paint_line(ui.painter(), Pos2::new(cover.right() + space::M, foot.center().y + 11.), egui::Align2::LEFT_CENTER, &presentation::artist(&track), font(Type::Body), color::TEXT_2.gamma_multiply(named), half);
            }
            // What the line means, or what is sung next.
            let Some(lyrics) = self.lyrics.as_ref().filter(|l| l.synced) else { return };
            let now = lyrics::active_index(&lyrics.lines, self.lyrics_time());
            let meant = now.and_then(|i| self.translation()?.line(i)).map(|w| (w.to_owned(), color::TEXT));
            let next = lyrics.lines.get(now.map_or(0, |i| i + 1)).filter(|l| !l.text.trim().is_empty()).map(|l| (l.text.clone(), color::TEXT_3));
            if let Some((words, tone)) = meant.or(next) {
                let fresh = icons::fresh(ctx, egui::Id::new("stage-next"), &words);
                theme::paint_line(ui.painter(), Pos2::new(foot.right() - (foot.width() * 0.5) * (1. - named), foot.center().y), if named > 0.5 { egui::Align2::RIGHT_CENTER } else { egui::Align2::CENTER_CENTER }, &words, egui::FontId::proportional(17.), tone.gamma_multiply(fresh), foot.width() * 0.52);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_top_row_keeps_clear_of_the_pill() {
        for width in [900., 1060., 1240., 1280., 1366., 1536., 1920., 3440.] {
            let shell = super::super::shell::shell_layout(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 800.)), Look::Mosaic, false, 1.);
            let (back, tools) = tools_ends(Look::Mosaic, &shell);
            for end in [back, tools] { assert!(!end.expand(4.).intersects(shell.head) && shell.page.contains_rect(end) && end.width() >= 2. * size::HIT, "{width}: {end:?}"); }
        }
    }
}
