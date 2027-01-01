//! Settings: the glass style, motion, how Now Playing opens, and where downloads are saved.
use crate::buttons::Tip;
use crate::buttons::{self, Kind};
use crate::icons::Icon;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::SkewPlay;
use eframe::egui::{self, Pos2, Rect, Vec2};

impl SkewPlay {
    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        super::page_header(ui, "Settings", Some("Look, playback and downloads"), false);
        let before = (self.liquid, self.live, self.fullscreen_now_playing, self.lyrics_style);

        section(ui, "Design");
        note(ui, "How the whole window is laid out. Ctrl B changes it from anywhere.");
        ui.add_space(space::M);
        if let Some(look) = super::look::picker(ui, self.look) { let ctx = ui.ctx().clone(); self.set_look(&ctx, look); }

        section(ui, "Glass style");
        if self.shader.is_none() {
            note(ui, "Glass needs OpenGL 3.3 graphics, so SkewPlay is using solid panels on this computer.");
        } else {
            note(ui, "How the floating panels look. While a song plays, its cover, blurred, lights the backdrop behind them.");
            ui.add_space(space::M);
            let width = ui.available_width().min(760.);
            let card_w = ((width - space::L) * 0.5).max(220.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::L;
                if style_card(ui, card_w, "Frosted glass", "Milky, softly blurred panels that keep the focus on text.", !self.liquid, false) { self.liquid = false; }
                if style_card(ui, card_w, "Liquid glass", "Clear panels with lens-like edges that bend and catch the light.", self.liquid, true) { self.liquid = true; }
            });
        }
        ui.add_space(space::XL);
        buttons::switch(ui, &mut self.live, "Animations");
        note(ui, "Turn off to stop playing indicators, loading shimmer and transitions from moving.");
        ui.add_space(space::M);
        if buttons::pill(ui, None, "Replay logo intro", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() {
            self.intro_started = None;
            self.intro_finished = false;
        }

        section(ui, "Now Playing");
        buttons::switch(ui, &mut self.fullscreen_now_playing, "Open Now Playing in full screen");
        note(ui, "Off, Now Playing opens inside the window. Press F11 or the Full screen button at any time; Esc leaves full screen.");
        ui.add_space(space::M);
        ui.label(text("Lyrics style", Type::BodyStrong));
        ui.add_space(space::S);
        buttons::select(ui, 240., self.lyrics_style.name(), "Lyrics style", |ui| {
            for style in super::kinetic::Style::all() { if buttons::select_option(ui, self.lyrics_style == style, style.name()).clicked() { self.lyrics_style = style; } }
        });
        note(ui, "How the words of the playing song are shown. Every style fills the whole view, in the window as in full screen.");
        if self.lyrics_style.moves() {
            ui.add_space(space::M);
            let before = self.lyrics_face;
            buttons::select(ui, 240., self.lyrics_face.name(), "Lyrics type", |ui| {
                for face in super::kinetic::Face::all() { if buttons::select_option(ui, self.lyrics_face == face, face.name()).clicked() { self.lyrics_face = face; } }
            });
            if before != self.lyrics_face { self.save_preferences(); }
            note(ui, "Match the song picks a font and movements that suit what a song says and how fast it is sung. The same song always looks the same.");
        }
        ui.add_space(space::M);
        if buttons::switch(ui, &mut self.lock_lyrics, "Lyrics on the lock screen").changed() { self.save_preferences(); }
        note(ui, "While the PC is locked, the player on the lock screen shows the line being sung as it is sung. Songs without timed lyrics show their name.");
        #[cfg(feature = "desktop")]
        { ui.add_space(space::M); self.resting_settings(ui); }
        #[cfg(feature = "desktop")]
        { ui.add_space(space::M); self.desktop_lyrics_settings(ui); }

        ui.add_space(space::M);
        let deep = self.deep_lyrics;
        buttons::switch(ui, &mut self.deep_lyrics, "3D letters");
        if deep != self.deep_lyrics { self.save_preferences(); }
        note(ui, "Gives lyrics sides, light and a shadow. Words that move leave a blur behind them while Animations is on.");
        ui.add_space(space::M);
        let glow = self.glow_lyrics;
        buttons::switch(ui, &mut self.glow_lyrics, "Glow");
        if glow != self.glow_lyrics { self.save_preferences(); }
        note(ui, "Words light up in the song's colour as they are sung, and stressed ones more.");
        ui.add_space(space::M);
        let moving = (self.living_cover, self.edge_light);
        buttons::switch(ui, &mut self.living_cover, "Living cover");
        note(ui, "In Now Playing with moving lyrics, the album cover opens to the whole screen and drifts and ripples with the song. Off saves graphics power.");
        ui.add_space(space::M);
        buttons::switch(ui, &mut self.edge_light, "Light around the edge");
        if moving != (self.living_cover, self.edge_light) { self.save_preferences(); }
        note(ui, "A light in the cover's colours runs around the edge of the screen and follows the beat.");
        ui.add_space(space::M);
        let mut censor = self.censor;
        buttons::switch(ui, &mut censor, "Censor swear words in lyrics");
        if censor != self.censor { self.set_censor(censor); }
        note(ui, "Shows them as f***. The song itself is not changed.");
        ui.add_space(space::M);
        let mut on = self.translate;
        buttons::switch(ui, &mut on, "Translate lyrics");
        if on != self.translate { self.set_translation(on, None); }
        note(ui, "Shows each line in your language under the original. Free, with nothing to set up. The words of the songs you play are sent to Google Translate.");
        if self.translate {
            ui.add_space(space::S);
            let mut chosen = None;
            buttons::select(ui, 240., crate::translate::name(&self.translate_to).unwrap_or_default(), "Language", |ui| {
                for (code, name) in crate::translate::LANGUAGES { if buttons::select_option(ui, code == self.translate_to, name).clicked() { chosen = Some(code); } }
            });
            if chosen.is_some() { self.set_translation(true, chosen); }
            #[cfg(feature = "desktop")]
            buttons::disclosure(ui, ui.id().with("translation-key"), "Use your own Google key", |ui| self.translation_key(ui));
        }

        ui.add_space(space::M);
        let mut native = self.native_lyrics;
        buttons::switch(ui, &mut native, "Native lyrics");
        if native != self.native_lyrics { self.set_native_lyrics(native); }
        note(ui, "Off, Hindi, Telugu, Tamil, Korean, Japanese, Russian and other lyrics are written in English letters, the way they sound, so that you can sing along. On, they keep their own letters. Chinese, kanji, Arabic, Hebrew and Thai are read by Google Translate, which is sent those lines.");

        section(ui, "Playback");
        let mut clean = self.clean;
        buttons::switch(ui, &mut clean, "Hide explicit songs");
        if clean != self.clean { self.set_clean(clean); }
        note(ui, "Leaves out songs that YouTube Music or Spotify marks as explicit, in lists, the queue and similar songs, and doesn't play them. Songs without that mark, such as your own files, stay.");
        ui.add_space(space::M);
        let autoplay = self.autoplay;
        buttons::switch(ui, &mut self.autoplay, "Keep playing similar songs");
        note(ui, "When the queue runs out, go on with songs like the last one.");
        if autoplay != self.autoplay { self.save_preferences(); }
        ui.add_space(space::M);
        #[cfg(feature = "desktop")]
        { self.stats_setting(ui); ui.add_space(space::M); }
        let mut fade = self.snapshot.audio.crossfade;
        if buttons::value_slider(ui, "Crossfade", &mut fade, 0.0..=crate::audio::MAX_CROSSFADE, " sec", 360.) {
            let fade = fade.round();
            self.snapshot.audio.crossfade = fade;
            #[cfg(feature = "desktop")] crate::native::crossfade(fade);
        }
        note(ui, if self.snapshot.audio.mixing { "Smooth mixing chooses how long songs fade into each other. Your own length is used again once it is off." } else { "How long one song fades into the next. At 0 they play one after the other." });
        ui.add_space(space::M);
        let mut mixing = self.snapshot.audio.mixing;
        if buttons::switch(ui, &mut mixing, "Smooth mixing").changed() {
            self.snapshot.audio.mixing = mixing;
            #[cfg(feature = "desktop")] crate::native::mixing(mixing);
        }
        note(ui, "Goes over from song to song like a DJ: on the beat, with the tempos matched when they are close, and without the silence and slow fades in between. Songs of one album follow each other without a gap. Spotify's player fades its own songs, and mixes them on the beat in playlists Spotify has prepared for it.");
        ui.add_space(space::M);
        let mut delay = self.sound_delay();
        if buttons::value_slider(ui, "Sound delay", &mut delay, 0.0..=500.0, " ms", 360.) { self.set_sound_delay((delay / 10.).round() * 10.); }
        note(ui, "Wireless headphones and speakers play a moment late, so lyrics can run ahead of them. Raise this until the words match; it is remembered for each output.");
        ui.add_space(space::M);
        let mut even = self.snapshot.audio.shape.even;
        if buttons::switch(ui, &mut even, "Even volume between songs").changed() { self.reshape(|s| s.even = even); }
        note(ui, "Turns loud songs down, and quiet ones up, so you needn't reach for the volume at every song. Songs are measured before they play; Spotify's player levels its own to the same loudness. Off, each song plays as loud as it was released.");

        #[cfg(feature = "desktop")]
        {
            ui.add_space(space::M);
            self.headphone_row(ui);
            section(ui, "Lights");
            self.lights_settings(ui);
        }

        #[cfg(feature = "desktop")]
        {
            section(ui, "Spotify");
            self.spotify_settings(ui);
        }

        #[cfg(feature = "desktop")]
        {
            section(ui, "Playlists and artists");
            if buttons::pill(ui, None, "Move a playlist", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { self.open_transfer(crate::transfer::Side::Spotify); }
            note(ui, "Copies a playlist or your liked songs from Spotify to YouTube Music, or back. The original stays as it is.");
            ui.add_space(space::M);
            super::releases::releases_switch(ui);
            note(ui, "Once a day, SkewPlay looks for new albums and singles of the artists you follow on YouTube Music and Spotify. You find them under Library, New releases.");
        }

        section(ui, "Downloads");
        ui.label(text("Save downloads to", Type::BodyStrong));
        ui.add_space(space::XXS);
        ui.add(egui::Label::new(text(self.snapshot.folder.clone(), Type::Label)).truncate());
        ui.add_space(space::M);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if cfg!(windows) && buttons::pill(ui, Some(Icon::Folder), "Change folder…", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { self.choose_download_folder(); }
            if buttons::pill(ui, None, "Open folder", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() {
                #[cfg(feature = "desktop")] crate::native::folder();
            }
            #[cfg(feature = "desktop")]
            if crate::native::custom_download_folder() && buttons::pill(ui, None, "Use Downloads folder", Kind::Ghost, Vec2::new(0., size::HIT_L)).clicked() {
                crate::native::set_download_folder(None);
                self.snapshot = crate::native::snapshot();
            }
        });
        note(ui, "Songs are saved as M4A (AAC audio), which SkewPlay and most music players open. Songs already saved stay where they are.");

        if cfg!(windows) || self.preview_path.is_some() {
            section(ui, "Windows");
            let before = self.background;
            buttons::switch(ui, &mut self.background, "Keep playing when the window is closed");
            if before != self.background { self.save_preferences(); }
            note(ui, "Closing the window then leaves SkewPlay as an icon by the clock. Click the icon to open it again, or right-click it to pause, skip or quit.");
            ui.add_space(space::M);
            let mut start = self.with_windows;
            if buttons::switch(ui, &mut start, "Start with Windows").changed() {
                #[cfg(all(windows, feature = "desktop"))]
                match crate::tray::start_with_windows(start) {
                    Ok(()) => self.with_windows = start,
                    Err(e) => self.error = format!("Couldn't change what starts with Windows: {e}"),
                }
            }
            note(ui, "When you sign in, SkewPlay waits by the clock without opening its window.");
            ui.add_space(space::M);
            if buttons::pill(ui, None, "Quit SkewPlay", Kind::Secondary, Vec2::new(0., size::HIT_L)).clicked() { self.quit(ui.ctx()); }
        }

        #[cfg(feature = "desktop")]
        {
            section(ui, "Phone remote");
            self.remote_section(ui);

            section(ui, "Discord and Last.fm");
            self.services_section(ui);
        }

        section(ui, "Keyboard shortcuts");
        super::keys::list(ui);
        #[cfg(feature = "desktop")]
        { ui.add_space(space::L); self.hotkey_settings(ui); }

        #[cfg(feature = "desktop")]
        self.updates_section(ui);

        if before != (self.liquid, self.live, self.fullscreen_now_playing, self.lyrics_style) { self.save_preferences(); }
    }

    #[cfg(feature = "desktop")]
    fn updates_section(&mut self, ui: &mut egui::Ui) {
        use crate::update::{self, State};
        section(ui, "Updates");
        let build = update::BUILD;
        ui.label(text(if build == "dev" { "Development build".to_string() } else { format!("SkewPlay build {build}") }, Type::BodyStrong));
        ui.add_space(space::XS);
        let state = update::state();
        let busy = matches!(state, State::Checking | State::Downloading(..) | State::Installing(_));
        if busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(150)); }
        match &state {
            State::Idle => note(ui, "SkewPlay looks for a newer build at start and every few hours."),
            State::Checking => note(ui, "Checking for updates…"),
            State::UpToDate => note(ui, "You have the newest build."),
            State::Available(r) => {
                ui.label(text(format!("Build {} is available", r.build), Type::Body).color(theme::accent(ui.ctx())));
                if !r.notes.is_empty() { note(ui, &r.notes); }
            }
            State::Downloading(r, p) => {
                note(ui, &format!("Downloading build {}… {:.0}%", r.build, p * 100.));
                ui.add_space(space::XS);
                let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(420.), 6.), egui::Sense::hover());
                ui.painter().rect_filled(bar, 3., color::SURFACE_STRONG);
                ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * p, bar.height())), 3., theme::accent(ui.ctx()));
            }
            State::Installing(r) => note(ui, &format!("Installing build {}. SkewPlay closes and opens again in a moment.", r.build)),
            State::Failed(e) | State::Stopped(_, e) => { ui.add(egui::Label::new(text(e.clone(), Type::Caption).color(color::DANGER)).wrap()); }
        }
        ui.add_space(space::M);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if let State::Available(release) | State::Stopped(release, _) = &state {
                if buttons::pill(ui, Some(Icon::Download), if matches!(state, State::Stopped(..)) { "Try again" } else { "Update now" }, Kind::Primary, Vec2::new(0., size::HIT_L)).tip("Downloads the update, then restarts SkewPlay. Settings, history and downloads are kept.").clicked() {
                    self.install_update(release.clone());
                }
            }
            let can_check = build != "dev" && !busy;
            if ui.add_enabled_ui(can_check, |ui| buttons::pill(ui, Some(Icon::Refresh), "Check for updates", Kind::Secondary, Vec2::new(0., size::HIT_L))).inner.clicked() {
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || { update::check(); ctx.request_repaint(); });
            }
        });
        ui.add_space(space::M);
        let before = self.auto_update;
        buttons::switch(ui, &mut self.auto_update, "Check for updates automatically");
        if before != self.auto_update {
            update::AUTO.store(self.auto_update, std::sync::atomic::Ordering::Relaxed);
            self.save_preferences();
        }
        if crate::crash::log_file().is_file() {
            ui.add_space(space::S);
            if buttons::pill(ui, Some(Icon::Folder), "Show crash log", Kind::Ghost, Vec2::new(0., size::HIT_L)).tip("What went wrong when SkewPlay last had a problem. It stays on this computer.").clicked() { crate::native::reveal(crate::crash::log_file().to_string_lossy().into()); }
        }
        note(ui, "Updates come from skewplay.vercel.app. Each one is checked against its SHA-256 before it runs, and keeps your settings, history and downloads. The song finder, yt-dlp, is kept current from its makers' GitHub page.");
    }

    /// Downloads and starts an update off the UI thread; SkewPlay closes once the installer runs.
    #[cfg(feature = "desktop")]
    pub(crate) fn install_update(&mut self, release: crate::update::Release) {
        if !crate::update::begin(&release) { return; }
        let tx = self.tx.clone();
        std::thread::spawn(move || { let _ = tx.send(match crate::update::install(release) { Ok(()) => crate::Message::UpdateInstalling, Err(e) => crate::Message::UpdateStopped(e) }); });
    }

    /// What the update button in the top row says, while there is an update: its words, and how far
    /// the download is.
    #[cfg(feature = "desktop")]
    fn update_offer() -> Option<(crate::update::Release, String, Option<f32>, String)> {
        use crate::update::State;
        Some(match crate::update::state() {
            State::Available(r) => { let tip = format!("Installs build {}. SkewPlay closes for a moment and opens again by itself.", r.build); (r, "Update".into(), None, tip) }
            State::Downloading(r, p) => { let tip = format!("Downloading build {}", r.build); (r, format!("Updating {:.0}%", p * 100.), Some(p), tip) }
            State::Installing(r) => (r, "Restarting…".into(), Some(1.), "SkewPlay opens again in a moment".into()),
            State::Stopped(r, e) => (r, "Try again".into(), None, e),
            _ => return None,
        })
    }
    /// How wide that button is. Its width doesn't change while the download runs.
    #[cfg(feature = "desktop")]
    pub(crate) fn update_width(ctx: &egui::Context, height: f32) -> Option<f32> {
        let (_, words, part, _) = Self::update_offer()?;
        Some(if part.is_some() { buttons::pill_width_in(ctx, true, "Updating 100%", height) } else { buttons::pill_width_in(ctx, true, &words, height) })
    }
    /// Downloads and installs the update where it stands, and shows how far it is.
    #[cfg(feature = "desktop")]
    pub(crate) fn update_button(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let Some((release, words, part, tip)) = Self::update_offer() else { return };
        let Some(part) = part else {
            if buttons::pill(ui, Some(Icon::Download), &words, Kind::Primary, size).tip(tip).clicked() { self.install_update(release); }
            return;
        };
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        let (r, hover) = ui.allocate_exact_size(size, egui::Sense::hover());
        let round = r.height() * 0.5;
        let p = ui.painter();
        p.rect_filled(r, round, color::SURFACE_STRONG);
        // The part that is there already, cut to the button's round shape.
        let shown = ui.ctx().animate_value_with_time(egui::Id::new("update-part"), part, ui.style().animation_time * 3.);
        let done = Rect::from_min_max(r.min, egui::Pos2::new(r.left() + r.width() * shown, r.bottom()));
        p.with_clip_rect(ui.clip_rect().intersect(done)).rect_filled(r, round, theme::mix(color::SURFACE_STRONG, theme::accent(ui.ctx()), 0.45));
        theme::paint_line(p, r.center(), egui::Align2::CENTER_CENTER, &words, font(Type::BodyStrong), color::TEXT, r.width() - 16.);
        hover.tip(tip);
    }

    /// Shows the words in their own letters, or as they sound in Latin ones.
    pub(crate) fn set_native_lyrics(&mut self, on: bool) {
        self.native_lyrics = on;
        self.romanizing.clear();
        self.save_preferences();
        if let Some(whole) = crate::lyrics::kept(&self.lyrics_key).filter(|_| self.lyrics.is_some()) { self.lyrics = Some(self.shown(whole)); }
    }

    /// Turns the lyrics' translation on or off, or picks its language; also tries again after an error.
    pub(crate) fn set_translation(&mut self, on: bool, language: Option<&str>) {
        self.translate = on;
        if let Some(language) = language { self.translate_to = language.to_owned(); }
        self.translating = None;
        self.translate_error.clear();
        self.save_preferences();
    }

    /// Opens the system folder picker off the UI thread; the choice arrives as a message.
    pub(crate) fn choose_download_folder(&mut self) {
        #[cfg(feature = "desktop")]
        {
            let tx = self.tx.clone();
            std::thread::spawn(move || { let _ = tx.send(crate::Message::Folder(crate::native::pick_download_folder())); });
        }
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(space::XXL);
    ui.label(text(title, Type::Title));
    ui.add_space(space::S);
}

pub(crate) fn note(ui: &mut egui::Ui, words: &str) {
    ui.add_space(space::XXS);
    ui.add(egui::Label::new(text(words, Type::Caption)).wrap());
}

/// One glass style as a selectable card, with a small swatch of the look. Returns true when
/// clicked.
fn style_card(ui: &mut egui::Ui, width: f32, title: &str, words: &str, selected: bool, liquid: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::new(width, 112.), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, title));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
    let accent = theme::accent(ui.ctx());
    let p = ui.painter();
    p.rect_filled(r, radius::L, theme::card().0);
    p.rect_filled(r, radius::L, color::WELL.gamma_multiply(hover));
    p.rect_stroke(r, radius::L, egui::Stroke::new(if selected { 2_f32 } else { 1_f32 }, if selected { accent } else { theme::card().1 }), egui::StrokeKind::Inside);
    // Swatch: a pane over a coloured blur, frosted (milky) or liquid (clear, bright rim).
    let swatch = Rect::from_min_size(r.min + Vec2::new(16., 16.), Vec2::new(80., 80.));
    p.rect_filled(swatch, radius::M, accent.gamma_multiply(0.55));
    p.circle_filled(swatch.left_top() + Vec2::new(22., 24.), 20., theme::mix(accent, egui::Color32::WHITE, 0.3).gamma_multiply(0.7));
    let pane = swatch.shrink(12.);
    if liquid {
        p.rect_filled(pane, radius::M, egui::Color32::from_white_alpha(10));
        p.rect_stroke(pane, radius::M, egui::Stroke::new(2_f32, egui::Color32::from_white_alpha(150)), egui::StrokeKind::Inside);
        p.line_segment([pane.left_top() + Vec2::new(8., 3.), pane.right_top() + Vec2::new(-8., 3.)], egui::Stroke::new(1.5_f32, egui::Color32::from_white_alpha(200)));
    } else {
        p.rect_filled(pane, radius::M, egui::Color32::from_rgba_unmultiplied(210, 215, 225, 120));
        p.rect_stroke(pane, radius::M, egui::Stroke::new(1_f32, egui::Color32::from_white_alpha(70)), egui::StrokeKind::Inside);
    }
    let x = swatch.right() + 16.;
    let w = r.right() - x - 16.;
    theme::paint_line(p, Pos2::new(x, r.top() + 22.), egui::Align2::LEFT_TOP, title, font(Type::BodyStrong), color::TEXT, w - 24.);
    let galley = p.layout(words.to_owned(), font(Type::Caption), color::TEXT_2, w);
    p.galley(Pos2::new(x, r.top() + 46.), galley, color::TEXT_2);
    // Radio mark.
    let mark = Pos2::new(r.right() - 22., r.top() + 30.);
    p.circle_stroke(mark, 8., egui::Stroke::new(1.5_f32, if selected { accent } else { color::TEXT_3 }));
    if selected { p.circle_filled(mark, 4.5, accent); }
    buttons::focus_ring(ui, &response, r, radius::L);
    response.clicked()
}
