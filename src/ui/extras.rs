//! Sleep timer, keyboard shortcuts, text size, update notice and the mini player.
use super::overlays::dialog_frame;
use crate::buttons::{self, Kind};
use crate::icons::{self, Icon};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::Nigtube;
#[cfg(feature = "desktop")]
use crate::native;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Vec2};

/// Smallest and largest text size (zoom) offered in Settings.
pub const ZOOM_MIN: f32 = 0.8;
pub const ZOOM_MAX: f32 = 1.3;
/// The main window's smallest size, in points (it grows with the text size).
pub const WINDOW_MIN: [f32; 2] = [1040., 700.];
/// Mini player window size, in points.
pub const MINI_SIZE: [f32; 2] = [540., 232.];

/// Choices in the sleep timer menu, in minutes.
pub const SLEEP_MINUTES: [u64; 6] = [15, 30, 45, 60, 90, 120];

/// Every shortcut, as shown in the shortcuts list: keys, then what they do.
pub const SHORTCUTS: [(&str, &str); 18] = [
    ("Space", "Play or pause"),
    ("Ctrl →", "Next song"),
    ("Ctrl ←", "Previous song"),
    ("Shift →", "Forward 10 seconds"),
    ("Shift ←", "Back 10 seconds"),
    ("Ctrl ↑", "Volume up"),
    ("Ctrl ↓", "Volume down"),
    ("M", "Mute or unmute"),
    ("L", "Like the current song"),
    ("Q", "Show or hide the queue"),
    ("Ctrl K", "Search"),
    ("Ctrl L", "Full-screen lyrics"),
    ("F11", "Full-screen player"),
    ("Ctrl M", "Mini player"),
    ("Ctrl ,", "Settings"),
    ("Ctrl + / Ctrl −", "Larger or smaller text (Ctrl 0 resets)"),
    ("Ctrl Shift P", "Start or end a private session"),
    ("F1 or ?", "This list"),
];

impl Nigtube {
    /// Keyboard shortcuts that work anywhere outside text fields.
    pub(crate) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.intro_finished || ctx.wants_keyboard_input() { return; }
        let pressed = |m: egui::Modifiers, k: egui::Key| ctx.input_mut(|i| i.consume_key(m, k));
        use egui::{Key, Modifiers as M};
        if pressed(M::COMMAND, Key::ArrowRight) { self.skip(1); }
        if pressed(M::COMMAND, Key::ArrowLeft) { self.skip(-1); }
        if self.snapshot.current.is_some() {
            let step = |delta: f64, s: &Self| (s.snapshot.position + delta).clamp(0., s.snapshot.duration.max(0.));
            if pressed(M::SHIFT, Key::ArrowRight) {
                #[cfg(feature = "desktop")] native::seek(step(10., self));
                #[cfg(not(feature = "desktop"))] let _ = step(10., self);
            }
            if pressed(M::SHIFT, Key::ArrowLeft) {
                #[cfg(feature = "desktop")] native::seek(step(-10., self));
                #[cfg(not(feature = "desktop"))] let _ = step(-10., self);
            }
        }
        if pressed(M::COMMAND, Key::ArrowUp) { self.nudge_volume(5.); }
        if pressed(M::COMMAND, Key::ArrowDown) { self.nudge_volume(-5.); }
        if pressed(M::NONE, Key::M) { self.toggle_mute(); }
        if pressed(M::NONE, Key::L) {
            if let Some(track) = self.snapshot.current.clone() { self.toggle_like(&track); }
        }
        if pressed(M::NONE, Key::Q) { self.queue_open = !self.queue_open; }
        if pressed(M::COMMAND, Key::L) && self.snapshot.current.is_some() { self.open_lyrics(ctx); }
        if pressed(M::COMMAND, Key::M) { if self.mini { self.exit_mini(ctx); } else { self.enter_mini(ctx); } }
        if pressed(M::COMMAND, Key::Comma) { self.settings = !self.settings; }
        if pressed(M::COMMAND | M::SHIFT, Key::P) {
            self.private = !self.private;
            self.show_notice(if self.private { "Private session started" } else { "Private session ended" });
        }
        if pressed(M::NONE, Key::F1) || ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(t) if t == "?"))) { self.shortcuts_open = !self.shortcuts_open; }
    }

    fn nudge_volume(&mut self, delta: f32) {
        let percent = (crate::audio::volume_percent(self.snapshot.volume) + delta).clamp(0., 100.);
        self.set_volume(crate::audio::volume_from_percent(percent));
    }

    fn toggle_mute(&mut self) {
        match self.muted_volume.take() {
            Some(previous) => self.set_volume(previous),
            None if self.snapshot.volume > 0.001 => { self.muted_volume = Some(self.snapshot.volume); self.set_volume(0.); }
            None => self.set_volume(0.5),
        }
    }

    pub(crate) fn set_volume(&mut self, volume: f32) {
        self.snapshot.volume = volume;
        #[cfg(feature = "desktop")] native::volume(volume);
    }

    pub(crate) fn shortcuts_dialog(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_open { return; }
        let mut open = true;
        egui::Modal::new(egui::Id::new("shortcuts")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(460.);
            ui.horizontal(|ui| {
                ui.label(text("Keyboard shortcuts", Type::Title));
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| { if icons::button(ui, Icon::Close, "Close").clicked() { open = false; } });
            });
            ui.add_space(space::L);
            egui::ScrollArea::vertical().auto_shrink([false, true]).max_height((ctx.content_rect().height() - 200.).max(200.)).show(ui, |ui| {
                egui::Grid::new("shortcut-grid").num_columns(2).spacing([space::XL, space::S]).show(ui, |ui| {
                    for (keys, action) in SHORTCUTS {
                        ui.horizontal(|ui| { for key in keys.split(" / ") { buttons::keycap(ui, key); } });
                        ui.label(text(action, Type::Body));
                        ui.end_row();
                    }
                });
            });
        });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.shortcuts_open = false; }
    }

    // Sleep timer ---------------------------------------------------------------------------

    /// Minutes left on the sleep timer (rounded up), if one is set.
    pub(crate) fn sleep_left(&self) -> Option<u64> {
        self.sleep_until.map(|t| (t.saturating_duration_since(std::time::Instant::now()).as_secs() + 59) / 60)
    }

    /// Pauses playback when the timer runs out.
    pub(crate) fn sleep_tick(&mut self, ctx: &egui::Context) {
        let Some(until) = self.sleep_until else { return };
        if std::time::Instant::now() >= until {
            self.sleep_until = None;
            if self.snapshot.playing {
                #[cfg(feature = "desktop")] native::set_playing(false);
            }
            self.show_notice("Sleep timer ended; playback paused");
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    pub(crate) fn sleep_menu(&mut self, ui: &mut egui::Ui) {
        buttons::menu_heading(ui, "Sleep timer");
        let off = self.sleep_until.is_none() && !self.sleep_end_of_song;
        if buttons::menu_row(ui, None, "Off", if off { buttons::Accessory::Selected } else { buttons::Accessory::None }, false).clicked() {
            self.sleep_until = None;
            self.sleep_end_of_song = false;
            ui.close();
        }
        for minutes in SLEEP_MINUTES {
            let label = if minutes < 60 { format!("{minutes} minutes") } else if minutes == 60 { "1 hour".into() } else { format!("{} hours", minutes as f32 / 60.) };
            if buttons::menu_row(ui, None, &label, buttons::Accessory::None, false).clicked() {
                self.sleep_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(minutes * 60));
                self.sleep_end_of_song = false;
                self.show_notice(&format!("Sleep timer set for {label}"));
                ui.close();
            }
        }
        if buttons::menu_row(ui, None, "End of this song", if self.sleep_end_of_song { buttons::Accessory::Selected } else { buttons::Accessory::None }, false).clicked() {
            self.sleep_end_of_song = true;
            self.sleep_until = None;
            self.show_notice("Playback stops after this song");
            ui.close();
        }
        if let Some(left) = self.sleep_left() {
            ui.add_space(space::XS);
            ui.label(text(&format!("Pausing in {left} min"), Type::Caption));
        }
    }

    /// The dock's "More" menu: mini player, sleep timer, shortcuts and settings.
    pub(crate) fn dock_more(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let timer = self.sleep_until.is_some() || self.sleep_end_of_song;
        let tip = match self.sleep_left() { Some(m) => format!("More · sleep timer: {m} min left"), None if self.sleep_end_of_song => "More · stopping after this song".into(), None => "More".into() };
        let more = icons::toggle(ui, if timer { Icon::Moon } else { Icon::More }, &tip, timer);
        egui::Popup::menu(&more).align(egui::RectAlign::TOP_END).show(|ui| {
            ui.set_min_width(220.);
            if buttons::menu_item(ui, Some(Icon::MiniPlayer), "Mini player").clicked() { self.enter_mini(ctx); ui.close(); }
            if buttons::menu_item(ui, Some(Icon::Keyboard), "Keyboard shortcuts").clicked() { self.shortcuts_open = true; ui.close(); }
            if buttons::menu_item(ui, Some(Icon::Appearance), "Settings").clicked() { self.settings = true; ui.close(); }
            buttons::menu_separator(ui);
            self.sleep_menu(ui);
        });
    }

    // Text size ------------------------------------------------------------------------------

    /// Keeps the zoom factor, the setting and the window's minimum size in step. Ctrl + and
    /// Ctrl − (handled by egui) change the zoom directly; Settings changes `self.zoom`.
    pub(crate) fn follow_zoom(&mut self, ctx: &egui::Context) {
        if self.preview_path.is_some() && self.zoom_applied == 0. {
            self.zoom_applied = ctx.zoom_factor();
        }
        let live = ctx.zoom_factor();
        let applied = self.zoom_applied;
        if (live - applied).abs() > 0.001 && applied > 0. {
            // Keyboard zoom: adopt it, within the supported range.
            self.zoom = live.clamp(ZOOM_MIN, ZOOM_MAX);
        }
        let want = self.zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        if (want - applied).abs() > 0.001 || (live - want).abs() > 0.001 {
            ctx.set_zoom_factor(want);
            self.zoom_applied = want;
            if !self.mini { ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(WINDOW_MIN.into())); }
        }
    }

    // Update notice --------------------------------------------------------------------------

    pub(crate) fn update_banner(&mut self, ctx: &egui::Context) {
        let Some(release) = self.update.clone() else { return };
        if self.update_dismissed || self.mini { return; }
        let mut download = false;
        let mut later = false;
        egui::Area::new(egui::Id::new("update-banner")).order(egui::Order::Foreground).anchor(egui::Align2::RIGHT_TOP, [-24., 64.]).show(ctx, |ui| {
            super::overlays::panel_frame(ctx).inner_margin(egui::Margin::same(16)).show(ui, |ui| {
                ui.set_width(320.);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(32.), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 16., theme::accent(ctx).gamma_multiply(0.2));
                    icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(16.)), Icon::Update, theme::accent(ctx));
                    ui.vertical(|ui| {
                        ui.label(text(&format!("NIGTUBE {} is available", release.label()), Type::BodyStrong));
                        ui.label(text(&format!("You have {}. Download the installer and run it to update; your library and settings stay.", env!("CARGO_PKG_VERSION")), Type::Caption));
                    });
                });
                ui.add_space(space::M);
                ui.horizontal(|ui| {
                    download = buttons::pill(ui, Some(Icon::Download), "Download update", Kind::Primary, Vec2::new(0., size::HIT)).clicked();
                    later = buttons::pill(ui, None, "Later", Kind::Ghost, Vec2::new(0., size::HIT)).clicked();
                });
            });
        });
        if download {
            #[cfg(feature = "desktop")]
            let _ = webbrowser::open(&release.download);
            self.update_dismissed = true;
        }
        if later { self.update_dismissed = true; }
    }

    pub(crate) fn check_for_update(&mut self, manual: bool) {
        if self.preview_path.is_some() { return; }
        self.update_checking = true;
        #[cfg(feature = "desktop")]
        {
            let tx = self.tx.clone();
            std::thread::spawn(move || { let _ = tx.send(crate::Message::Update(crate::updates::check(), manual)); });
        }
        #[cfg(not(feature = "desktop"))]
        let _ = manual;
    }

    pub(crate) fn update_result(&mut self, result: Result<Option<crate::updates::Release>, String>, manual: bool) {
        self.update_checking = false;
        match result {
            Ok(Some(release)) => { self.update = Some(release); self.update_dismissed = false; }
            Ok(None) if manual => self.show_notice("You have the latest version of NIGTUBE"),
            Err(e) if manual => self.show_notice(&format!("Couldn't check for updates: {e}")),
            _ => {}
        }
    }

    // Mini player ----------------------------------------------------------------------------

    pub(crate) fn enter_mini(&mut self, ctx: &egui::Context) {
        if self.mini { return; }
        if self.full_player { self.close_full_player(ctx); }
        let (maximized, size) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().inner_rect.map(|r| r.size())));
        self.mini_restore = Some((maximized, size.unwrap_or(Vec2::new(1460., 960.))));
        self.mini = true;
        self.settings = false;
        self.queue_open = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(380., 200.)));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(MINI_SIZE.into()));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
    }

    pub(crate) fn exit_mini(&mut self, ctx: &egui::Context) {
        if !self.mini { return; }
        self.mini = false;
        let (maximized, size) = self.mini_restore.take().unwrap_or((true, Vec2::new(1460., 960.)));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(WINDOW_MIN.into()));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.max(Vec2::from(WINDOW_MIN))));
        if maximized { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true)); }
    }

    /// The whole window while the mini player is on: artwork, song, transport and seek bar.
    pub(crate) fn mini_view(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::new("mini-player")).fixed_pos(screen.min).order(egui::Order::Background).show(ctx, |ui| {
            ui.set_min_size(screen.size());
            ui.painter().rect_filled(screen, 0., color::CHROME());
            let pad = 12.;
            let side = (screen.height() - 2. * pad).clamp(120., 208.);
            let art = Rect::from_min_size(screen.min + Vec2::splat(pad), Vec2::splat(side));
            let track = self.snapshot.current.clone().or_else(|| self.snapshot.pending.clone());
            let mut art_ui = ui.new_child(egui::UiBuilder::new().id_salt("mini-art").max_rect(art));
            match &track {
                Some(t) => { self.featured_art(&mut art_ui, t, side, radius::L); }
                None => {
                    ui.painter().rect_filled(art, radius::L, color::SURFACE_STRONG());
                    icons::paint(ui.painter(), Rect::from_center_size(art.center(), Vec2::splat(28.)), Icon::Music, color::TEXT_3());
                }
            }
            let body = Rect::from_min_max(Pos2::new(art.right() + space::L, screen.top() + pad), screen.max - Vec2::splat(pad));
            // Top row: back to the full window, and like.
            let mut top = ui.new_child(egui::UiBuilder::new().id_salt("mini-top").max_rect(Rect::from_min_size(Pos2::new(body.right() - 2. * size::HIT, body.top()), Vec2::new(2. * size::HIT, size::HIT))).layout(Layout::right_to_left(Align::Center)));
            top.spacing_mut().item_spacing.x = 0.;
            if icons::button(&mut top, Icon::Expand, "Back to the full window (Ctrl M)").clicked() { self.exit_mini(ctx); }
            if let Some(t) = &track {
                let liked = crate::music::library::is_liked(&t.id);
                if icons::toggle(&mut top, if liked { Icon::HeartFilled } else { Icon::Heart }, if liked { "Remove from Liked music" } else { "Like" }, liked).clicked() { self.toggle_like(t); }
            }
            let text_w = body.width() - 2. * size::HIT - space::S;
            let (title, artist) = match &track {
                Some(t) => (crate::lyrics::clean(t).0, crate::presentation::artist(t)),
                None => ("Nothing playing".to_string(), "Pick a song in the full window".to_string()),
            };
            theme::paint_line(ui.painter(), Pos2::new(body.left(), body.top() + 4.), egui::Align2::LEFT_TOP, &title, font(Type::Title), color::TEXT(), text_w);
            theme::paint_line(ui.painter(), Pos2::new(body.left(), body.top() + 32.), egui::Align2::LEFT_TOP, &artist, font(Type::Label), color::TEXT_2(), body.width());
            // Transport, centred in the space under the title.
            let has = self.snapshot.current.is_some();
            let cluster_w = 2. * size::HIT_L + size::PLAY + 2. * space::M;
            let row = Rect::from_center_size(Pos2::new(body.center().x, body.bottom() - 58.), Vec2::new(cluster_w, size::PLAY + 4.));
            let mut controls = ui.new_child(egui::UiBuilder::new().id_salt("mini-transport").max_rect(row).layout(Layout::left_to_right(Align::Center)));
            controls.spacing_mut().item_spacing.x = space::M;
            if super::shell::transport(&mut controls, -1, has, self.snapshot.playing).clicked() { self.skip(-1); }
            if super::shell::transport(&mut controls, 0, has || track.is_some(), self.snapshot.playing).clicked() {
                #[cfg(feature = "desktop")] native::toggle();
            }
            if super::shell::transport(&mut controls, 1, has, self.snapshot.playing).clicked() { self.skip(1); }
            // Seek bar with times.
            let seek_y = body.bottom() - 10.;
            let time_c = if has { color::TEXT_3() } else { color::TEXT_DISABLED() };
            ui.painter().text(Pos2::new(body.left(), seek_y), egui::Align2::LEFT_CENTER, if has { crate::fmt(self.snapshot.position) } else { "–:––".into() }, font(Type::Caption), time_c);
            ui.painter().text(Pos2::new(body.right(), seek_y), egui::Align2::RIGHT_CENTER, if has && self.snapshot.duration > 0. { crate::fmt(self.snapshot.duration) } else { "–:––".into() }, font(Type::Caption), time_c);
            let seek = Rect::from_min_max(Pos2::new(body.left() + 40., seek_y - 12.), Pos2::new(body.right() - 40., seek_y + 12.));
            let mut seek_ui = ui.new_child(egui::UiBuilder::new().id_salt("mini-seek").max_rect(seek).layout(Layout::left_to_right(Align::Center)));
            let mut pos = if has { self.snapshot.position as f32 } else { 0. };
            let changed = seek_ui.add_enabled_ui(has && self.snapshot.duration > 0., |ui| buttons::bar_slider(ui, egui::Id::new("mini-seek-bar"), &mut pos, 0.0..=self.snapshot.duration.max(1.) as f32, seek.width(), "Seek")).inner.changed();
            if changed {
                #[cfg(feature = "desktop")] native::seek(pos as f64);
            }
        });
    }
}

impl Nigtube {
    /// Settings → Playback: crossfade.
    pub(crate) fn playback_settings(&mut self, ui: &mut egui::Ui) {
        let mut seconds = self.crossfade;
        if buttons::value_slider(ui, "Crossfade", &mut seconds, 0.0..=12.0, " s", 320.) {
            self.crossfade = seconds.round();
        }
        #[cfg(feature = "desktop")] native::set_crossfade(self.crossfade);
        let note = if self.crossfade < 0.5 { "Off: songs follow each other with no gap.".to_string() } else { format!("Each song fades into the next over {} seconds.", self.crossfade) };
        ui.add(egui::Label::new(text(&format!("{note} Applies to songs NIGTUBE plays itself, not the YouTube player."), Type::Caption)).wrap());
    }

    /// Settings → Connections: Discord status and Last.fm.
    pub(crate) fn connection_settings(&mut self, ui: &mut egui::Ui) {
        let discord = crate::integrations::discord_available();
        ui.add_enabled_ui(discord, |ui| buttons::switch(ui, &mut self.discord_on, "Show what I'm playing on Discord"));
        ui.add_space(space::XS);
        ui.add(egui::Label::new(text(if discord { "Your Discord status shows “Listening to NIGTUBE” with the song. Needs the Discord app running on this PC." } else { "Not available in this build." }, Type::Caption)).wrap());
        ui.add_space(space::M);
        let lastfm = crate::integrations::lastfm_available();
        match self.lastfm_user.clone() {
            Some(name) => {
                buttons::switch(ui, &mut self.lastfm_on, &format!("Scrobble to Last.fm ({name})"));
                ui.add_space(space::XS);
                if buttons::link(ui, "Disconnect Last.fm").clicked() {
                    #[cfg(feature = "desktop")] crate::integrations::lastfm_disconnect();
                    self.lastfm_user = None;
                }
            }
            None => {
                let label = if self.lastfm_connecting { "Waiting for Last.fm…" } else { "Connect Last.fm" };
                if ui.add_enabled_ui(lastfm && !self.lastfm_connecting, |ui| buttons::pill(ui, None, label, Kind::Secondary, Vec2::new(0., size::HIT))).inner.clicked() {
                    self.lastfm_connecting = true;
                    #[cfg(feature = "desktop")]
                    {
                        let tx = self.tx.clone();
                        std::thread::spawn(move || { let _ = tx.send(crate::Message::LastFm(crate::integrations::lastfm_connect())); });
                    }
                }
                ui.add_space(space::XS);
                ui.add(egui::Label::new(text(if lastfm { "Opens Last.fm in your browser to allow NIGTUBE. Songs count after half their length or 4 minutes." } else { "Not available in this build." }, Type::Caption)).wrap());
            }
        }
        ui.add_space(space::XS);
        ui.label(text("Both pause during a private session.", Type::Caption));
    }

    /// Keeps Discord and Last.fm up to date with what's playing.
    pub(crate) fn follow_integrations(&mut self) {
        if self.preview_path.is_some() { return; }
        let current = self.snapshot.current.clone().filter(|_| !self.private);
        // Discord
        #[cfg(feature = "desktop")]
        {
            if self.discord_on && self.discord.is_none() { self.discord = crate::integrations::Discord::start(); }
            if let Some(discord) = &self.discord {
                let now = crate::integrations::unix_now();
                let want = current.as_ref().filter(|_| self.discord_on && self.snapshot.playing && self.snapshot.duration > 0.).map(|t| {
                    let start = now.saturating_sub(self.snapshot.position as u64);
                    crate::integrations::Presence { title: crate::lyrics::clean(t).0, artist: crate::presentation::artist(t), image: t.image.clone(), start, end: start + self.snapshot.duration as u64 }
                });
                let same = match (&want, &self.discord_sent) {
                    (Some(a), Some(b)) => a.title == b.title && a.artist == b.artist && a.start.abs_diff(b.start) <= 2,
                    (None, None) => true,
                    _ => false,
                };
                if !same { discord.set(want.clone()); self.discord_sent = want; }
            }
        }
        // Last.fm
        let Some(track) = current.filter(|_| self.lastfm_on && self.lastfm_user.is_some()) else { self.listen = None; return };
        let now = std::time::Instant::now();
        if self.listen.as_ref().is_none_or(|l| l.0 != track.id) {
            self.listen = Some((track.id.clone(), crate::integrations::unix_now(), 0., false, false, now));
        }
        let (playing, duration) = (self.snapshot.playing, self.snapshot.duration);
        let Some(listen) = self.listen.as_mut() else { return };
        if playing { listen.2 += now.duration_since(listen.5).as_secs_f64().min(1.); }
        listen.5 = now;
        let (artist, title) = (crate::presentation::artist(&track), crate::lyrics::clean(&track).0);
        if playing && !listen.3 && listen.2 > 2. {
            listen.3 = true;
            #[cfg(feature = "desktop")] crate::integrations::lastfm_send(crate::integrations::Scrobble::NowPlaying { artist: artist.clone(), title: title.clone(), duration });
        }
        if let Some(after) = crate::integrations::scrobble_after(duration) {
            if !listen.4 && listen.2 >= after {
                listen.4 = true;
                #[cfg(feature = "desktop")] crate::integrations::lastfm_send(crate::integrations::Scrobble::Played { artist, title, started: listen.1, duration });
            }
        }
    }
}

impl Nigtube {
    /// Plays every downloaded song from its MP3, in order or shuffled. Works offline.
    pub(crate) fn play_downloads(&mut self, shuffle: bool) {
        let tracks: Vec<_> = self.snapshot.jobs.iter().filter(|j| j.status == "completed").map(|j| (j.track.clone(), j.file.clone())).collect();
        if tracks.is_empty() { return; }
        let start = if shuffle { (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) as usize) % tracks.len() } else { 0 };
        let (first, file) = tracks[start].clone();
        self.queue.seed(tracks.into_iter().map(|(t, _)| t).collect(), &first);
        if shuffle != self.queue.shuffle { self.queue.toggle_shuffle(); }
        self.play(first, Some(file));
    }

    pub(crate) fn delete_download_dialog(&mut self, ctx: &egui::Context) {
        let Some((key, title)) = self.confirm_delete_download.clone() else { return };
        let mut close = false;
        egui::Modal::new(egui::Id::new("delete-download")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(380.);
            ui.label(text(&format!("Delete “{title}”?"), Type::Title));
            ui.add_space(space::S);
            ui.add(egui::Label::new(text("The MP3 is deleted from this computer. You can download it again any time.", Type::Body)).wrap());
            ui.add_space(space::L);
            ui.horizontal(|ui| {
                if buttons::pill(ui, Some(Icon::Trash), "Delete", Kind::Primary, Vec2::new(0., size::HIT)).clicked() {
                    #[cfg(feature = "desktop")]
                    match native::delete_download(key.clone()) {
                        Ok(()) => self.show_notice(&format!("Deleted {title}")),
                        Err(e) => self.show_notice(&e),
                    }
                    close = true;
                }
                if buttons::pill(ui, None, "Cancel", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { close = true; }
            });
        });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.confirm_delete_download = None; }
    }
}
