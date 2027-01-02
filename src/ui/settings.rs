//! Settings: the glass style, motion, how Now Playing opens, and where downloads are saved.
use crate::buttons::Tip;
use crate::buttons::{self, Glide, Kind};
use super::rows::{self, group, Row};
use crate::icons::Icon;
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::SkewPlay;
use eframe::egui::{self, Pos2, Rect, Vec2};

/// Settings' parts, as they are listed at its left.
const PARTS: [(&str, Icon); 8] = [("Look", Icon::Card), ("Lyrics", Icon::Lyrics), ("Playback", Icon::Play), ("Downloads", Icon::Download), ("Connections", Icon::Link), ("Phone and lights", Icon::Radio), ("Windows", Icon::Mini), ("Shortcuts and updates", Icon::Gear)];
fn shown() -> egui::Id { egui::Id::new("settings-part") }
/// The part that is open.
pub(crate) fn at(ctx: &egui::Context) -> usize { ctx.data(|d| d.get_temp(shown())).unwrap_or(0) }

impl SkewPlay {
    /// The parts at the left, which stay in place, and the open one beside them.
    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let id = egui::Id::new("settings-asked");
        let mut asked: String = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
        let view = ui.clip_rect();
        let whole = ui.available_rect_before_wrap();
        let narrow = whole.width() < 760.;
        let side = if narrow { 176. } else { 220. };
        let head = ctx.data(|d| d.get_temp::<f32>(egui::Id::new("page-top"))).unwrap_or(view.top() + 100.);
        let low = ctx.data(|d| d.get_temp::<f32>(egui::Id::new("page-low"))).unwrap_or(view.bottom() - 120.);
        let list = Rect::from_min_max(Pos2::new(whole.left(), head), Pos2::new(whole.left() + side, low.max(head + 300.)));

        let mut nav = ui.new_child(egui::UiBuilder::new().id_salt("settings-nav").max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
        nav.spacing_mut().item_spacing.y = 2.;
        nav.label(text("Settings", Type::Display));
        nav.add_space(space::M);
        let typed = buttons::field(&mut nav, egui::TextEdit::singleline(&mut asked).id(egui::Id::new("settings-find")).char_limit(40).desired_width(side - 32.).margin(egui::Margin::symmetric(16, 10)).font(font(Type::Body)).hint_text(egui::RichText::new("Find a setting").color(color::TEXT_3)));
        if typed.has_focus() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { asked.clear(); }
        nav.add_space(space::M);
        let high = ((list.bottom() - nav.cursor().top()) / PARTS.len() as f32 - 2.).clamp(30., 40.);
        let searching = !asked.trim().is_empty();
        let now = at(&ctx);
        for (i, (name, icon)) in PARTS.iter().enumerate() {
            let (r, response) = nav.allocate_exact_size(Vec2::new(side, high), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, i == now && !searching, *name));
            let hover = ctx.animate_bool_with_time(response.id, response.hovered(), nav.style().animation_time);
            if i == now && !searching {
                // The mark slides to the part that is opened.
                let mark = Glide::to(&ctx, egui::Id::new("settings-mark"), i as u64, r.translate(-list.min.to_vec2()));
                nav.painter().rect_filled(mark.rect.translate(list.min.to_vec2()), high * 0.5, egui::Color32::from_white_alpha(32));
            } else if hover > 0.01 { nav.painter().rect_filled(r, high * 0.5, egui::Color32::from_white_alpha((16. * hover) as u8)); }
            let tone = if i == now && !searching { color::TEXT } else { theme::mix(color::TEXT_2, color::TEXT, hover) };
            crate::icons::paint(nav.painter(), Rect::from_center_size(Pos2::new(r.left() + 22., r.center().y), Vec2::splat(size::ICON_S)), *icon, tone);
            theme::paint_line(nav.painter(), Pos2::new(r.left() + 42., r.center().y), egui::Align2::LEFT_CENTER, name, font(Type::BodyStrong), tone, side - 52.);
            buttons::focus_ring(&nav, &response, r, high * 0.5);
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { ctx.data_mut(|d| d.insert_temp(shown(), i)); asked.clear(); }
        }
        ctx.data_mut(|d| d.insert_temp(id, asked.clone()));

        let gap = if narrow { space::XL } else { 44. };
        let place = Rect::from_min_max(Pos2::new(whole.left() + side + gap, whole.top()), whole.max);
        let before = (self.liquid, self.live, self.fullscreen_now_playing, self.lyrics_style);
        let out = ui.scope_builder(egui::UiBuilder::new().max_rect(place).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            rows::begin(ui, &asked);
            if searching {
                for part in 0..PARTS.len() { ui.push_id(part, |ui| self.settings_part(ui, part)); }
                if rows::count(ui) == 0 { ui.add_space(space::XXXL); super::shell::empty_note(ui, Icon::Search, "No setting like that", "Try one word, such as glow, volume or phone."); }
            } else { ui.push_id(now, |ui| self.settings_part(ui, now)); }
        });
        let _ = out;
        if before != (self.liquid, self.live, self.fullscreen_now_playing, self.lyrics_style) { self.save_preferences(); }
    }

    fn settings_part(&mut self, ui: &mut egui::Ui, part: usize) {
        match part {
            0 => self.look_settings(ui),
            1 => self.lyrics_settings(ui),
            2 => self.playback_settings(ui),
            3 => self.download_settings(ui),
            #[cfg(feature = "desktop")]
            4 => {
                group(ui, "Spotify", |ui| self.spotify_settings(ui));
                group(ui, "Discord and Last.fm", |ui| self.services_section(ui));
                group(ui, "Playlists and artists", |ui| {
                    if Row::new("Move a playlist", "Copies a playlist or your liked songs from Spotify to YouTube Music, or back. The original stays as it is.").button(ui, "Choose one", Kind::Secondary) { self.open_transfer(crate::transfer::Side::Spotify); }
                    super::releases::releases_row(ui);
                });
            }
            #[cfg(feature = "desktop")]
            5 => {
                group(ui, "Phone remote", |ui| self.remote_section(ui));
                group(ui, "Lights", |ui| self.lights_settings(ui));
            }
            6 => self.windows_settings(ui),
            7 => {
                #[cfg(feature = "desktop")]
                self.updates_section(ui);
                #[cfg(feature = "desktop")]
                group(ui, "Everywhere", |ui| self.hotkey_settings(ui));
                group(ui, "While SkewPlay is in front", super::keys::list);
            }
            _ => {}
        }
    }

    fn look_settings(&mut self, ui: &mut egui::Ui) {
        rows::bare(ui, "Design", "look afterglow mosaic layout theme", |ui| {
            if let Some(look) = super::look::picker(ui, self.look) { let ctx = ui.ctx().clone(); self.set_look(&ctx, look); }
            ui.add_space(space::S);
            rows::note(ui, "How the whole window is laid out. Ctrl B changes it from anywhere.");
        });
        rows::bare(ui, "Glass", "frosted liquid panels style look", |ui| {
            if self.shader.is_none() { rows::note(ui, "Glass needs OpenGL 3.3 graphics, so SkewPlay is using solid panels on this computer."); return; }
            let card_w = ((ui.available_width() - space::L) * 0.5).max(200.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::L;
                if style_card(ui, card_w, "Frosted", "Milky, softly blurred panels that keep the focus on text.", !self.liquid, false) { self.liquid = false; }
                if style_card(ui, card_w, "Liquid", "Clear panels with edges that bend and catch the light.", self.liquid, true) { self.liquid = true; }
            });
        });
        group(ui, "Motion", |ui| {
            Row::new("Animations", "Transitions, moving lyrics and playing indicators.").switch(ui, &mut self.live);
            if Row::new("Logo intro", "What you see while SkewPlay starts.").button(ui, "Play it again", Kind::Secondary) {
                self.intro_started = None;
                self.intro_finished = false;
            }
        });
    }

    fn lyrics_settings(&mut self, ui: &mut egui::Ui) {
        use super::kinetic::{Face, Style};
        group(ui, "Style", |ui| {
            Row::new("Lyrics style", "How the words of the playing song are shown. Every style fills the whole view.").select(ui, self.lyrics_style.name(), |ui| {
                for style in Style::all() { if buttons::select_option(ui, self.lyrics_style == style, style.name()).clicked() { self.lyrics_style = style; } }
            });
            if self.lyrics_style.moves() {
                let before = self.lyrics_face;
                Row::new("Lyrics type", "Match the song picks a font that suits what a song says and how fast it is sung.").select(ui, self.lyrics_face.name(), |ui| {
                    for face in Face::all() { if buttons::select_option(ui, self.lyrics_face == face, face.name()).clicked() { self.lyrics_face = face; } }
                });
                if before != self.lyrics_face { self.save_preferences(); }
            }
            let before = (self.deep_lyrics, self.glow_lyrics, self.living_cover, self.edge_light);
            Row::new("3D letters", "Gives the words sides, light and a shadow.").switch(ui, &mut self.deep_lyrics);
            Row::new("Glow", "Words light up in the song's colour as they are sung, and stressed ones more.").switch(ui, &mut self.glow_lyrics);
            Row::new("Living cover", "The album cover opens to the whole view behind the words and moves with the song.").more("Off saves graphics power.").switch(ui, &mut self.living_cover);
            Row::new("Light around the edge", "A light in the cover's colours follows the beat.").switch(ui, &mut self.edge_light);
            if before != (self.deep_lyrics, self.glow_lyrics, self.living_cover, self.edge_light) { self.save_preferences(); }
            Row::new("Open Now Playing in full screen", "F11 and Esc change it at any time.").switch(ui, &mut self.fullscreen_now_playing);
        });
        group(ui, "Words", |ui| {
            let mut native = self.native_lyrics;
            Row::new("Native lyrics", "Off, Hindi, Korean, Japanese and other lyrics are in English letters, the way they sound, to sing along.")
                .more("On, they keep their own letters. Chinese, kanji, Arabic, Hebrew and Thai are read by Google Translate, which is sent those lines.").switch(ui, &mut native);
            if native != self.native_lyrics { self.set_native_lyrics(native); }
            let mut on = self.translate;
            Row::new("Translate lyrics", "Shows what each line means under it, in your language. Free, with nothing to set up.").more("The words of the songs you play are sent to Google Translate.").switch(ui, &mut on);
            if on != self.translate { self.set_translation(on, None); }
            if self.translate {
                let mut chosen = None;
                Row::new("Language of the translation", "").select(ui, crate::translate::name(&self.translate_to).unwrap_or_default(), |ui| {
                    for (code, name) in crate::translate::LANGUAGES { if buttons::select_option(ui, code == self.translate_to, name).clicked() { chosen = Some(code); } }
                });
                if chosen.is_some() { self.set_translation(true, chosen); }
                #[cfg(feature = "desktop")]
                rows::block(ui, "translation google key", |ui| buttons::disclosure(ui, ui.id().with("translation-key"), "Use your own Google key", |ui| self.translation_key(ui)));
            }
            let mut censor = self.censor;
            Row::new("Censor swear words", "Shows them as f***. The song itself is not changed.").switch(ui, &mut censor);
            if censor != self.censor { self.set_censor(censor); }
        });
        group(ui, "Outside the player", |ui| {
            if Row::new("Lyrics on the lock screen", "The player on the lock screen shows the line as it is sung.").more("Songs without timed lyrics show their name.").switch(ui, &mut self.lock_lyrics) { self.save_preferences(); }
            #[cfg(feature = "desktop")]
            self.resting_settings(ui);
            #[cfg(feature = "desktop")]
            self.desktop_lyrics_settings(ui);
        });
    }

    fn playback_settings(&mut self, ui: &mut egui::Ui) {
        group(ui, "From song to song", |ui| {
            let mut mixing = self.snapshot.audio.mixing;
            if Row::new("Smooth mixing", "Goes over from song to song like a DJ: on the beat, with matched tempos and no silence in between.")
                .more("Songs of one album follow each other without a gap. Spotify's player fades its own songs, and mixes them on the beat in playlists Spotify has prepared for it.").switch(ui, &mut mixing) {
                self.snapshot.audio.mixing = mixing;
                #[cfg(feature = "desktop")] crate::native::mixing(mixing);
            }
            let mut fade = self.snapshot.audio.crossfade;
            if Row::new("Crossfade", if mixing { "Smooth mixing chooses the length itself. Yours is used again once it is off." } else { "How long one song fades into the next. At 0 they play one after the other." }).slider(ui, &mut fade, 0.0..=crate::audio::MAX_CROSSFADE, " sec") {
                let fade = fade.round();
                self.snapshot.audio.crossfade = fade;
                #[cfg(feature = "desktop")] crate::native::crossfade(fade);
            }
            let autoplay = self.autoplay;
            Row::new("Keep playing similar songs", "When the queue runs out, goes on with songs like the last one.").switch(ui, &mut self.autoplay);
            if autoplay != self.autoplay { self.save_preferences(); }
            let mut clean = self.clean;
            Row::new("Hide explicit songs", "Leaves them out of lists, the queue and similar songs, and doesn't play them.").more("Goes by the mark that YouTube Music or Spotify gives a song. Songs without one, such as your own files, stay.").switch(ui, &mut clean);
            if clean != self.clean { self.set_clean(clean); }
        });
        group(ui, "Sound", |ui| {
            let mut even = self.snapshot.audio.shape.even;
            if Row::new("Even volume between songs", "Turns loud songs down and quiet ones up, so you needn't reach for the volume.").more("Songs are measured before they play. Spotify's player levels its own to the same loudness. Off, each song plays as loud as it was released.").switch(ui, &mut even) { self.reshape(|s| s.even = even); }
            self.exact_row(ui);
            let mut delay = self.sound_delay();
            if Row::new("Sound delay", "Wireless headphones play a moment late. Raise this until the lyrics match.").more("It is remembered for each output.").slider(ui, &mut delay, 0.0..=500.0, " ms") { self.set_sound_delay((delay / 10.).round() * 10.); }
            if Row::new("Equalizer, effects and headphones", "In the panel that the sliders button at the top opens.").button(ui, "Open", Kind::Secondary) { self.open_audio(); }
        });
        #[cfg(feature = "desktop")]
        group(ui, "Listening", |ui| self.stats_setting(ui));
    }

    fn download_settings(&mut self, ui: &mut egui::Ui) {
        group(ui, "Downloads", |ui| {
            let folder = self.snapshot.folder.clone();
            Row::new("Save songs to", &folder).tone(color::TEXT_2).more("They are M4A files, which most music players open. Songs already saved stay where they are.").show(ui, 260., |ui| {
                if (cfg!(windows) || self.preview_fixture.is_some()) && buttons::pill(ui, None, "Change…", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.choose_download_folder(); }
                if buttons::pill(ui, None, "Open folder", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() {
                    #[cfg(feature = "desktop")] crate::native::folder();
                }
            });
            #[cfg(feature = "desktop")]
            if crate::native::custom_download_folder() && Row::new("Back to the usual folder", "Saves new songs to Windows' Downloads folder again.").button(ui, "Use Downloads", Kind::Secondary) {
                crate::native::set_download_folder(None);
                self.snapshot = crate::native::snapshot();
            }
        });
    }

    fn windows_settings(&mut self, ui: &mut egui::Ui) {
        if !cfg!(windows) && self.preview_path.is_none() { return; }
        group(ui, "Windows", |ui| {
            let before = self.background;
            Row::new("Keep playing when the window is closed", "Closing it then leaves SkewPlay as an icon by the clock.").more("Click the icon to open it again, or right-click it to pause, skip or quit.").switch(ui, &mut self.background);
            if before != self.background { self.save_preferences(); }
            let mut start = self.with_windows;
            if Row::new("Start with Windows", "When you sign in, SkewPlay waits by the clock without opening its window.").switch(ui, &mut start) {
                #[cfg(all(windows, feature = "desktop"))]
                match crate::tray::start_with_windows(start) {
                    Ok(()) => self.with_windows = start,
                    Err(e) => self.error = format!("Couldn't change what starts with Windows: {e}"),
                }
            }
            if Row::new("Quit SkewPlay", "Stops the music and takes the icon away.").button(ui, "Quit", Kind::Secondary) { self.quit(ui.ctx()); }
        });
    }

    #[cfg(feature = "desktop")]
    fn updates_section(&mut self, ui: &mut egui::Ui) {
        use crate::update::{self, State};
        let build = update::BUILD;
        let state = update::state();
        let busy = matches!(state, State::Checking | State::Downloading(..) | State::Installing(_));
        if busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(150)); }
        let accent = theme::accent(ui.ctx());
        let (words, tone) = match &state {
            State::Idle => ("SkewPlay looks for a newer build at start and every few hours.".into(), color::TEXT_3),
            State::Checking => ("Checking for updates…".into(), color::TEXT_3),
            State::UpToDate => ("You have the newest build.".into(), color::TEXT_3),
            State::Available(r) => (format!("Build {} is there. {}", r.build, r.notes), accent),
            State::Downloading(r, p) => (format!("Downloading build {}… {:.0}%", r.build, p * 100.), accent),
            State::Installing(r) => (format!("Installing build {}. SkewPlay closes and opens again in a moment.", r.build), accent),
            State::Failed(e) | State::Stopped(_, e) => (e.clone(), color::DANGER),
        };
        group(ui, "Updates", |ui| {
            let name = if build == "dev" { "Development build".to_string() } else { format!("SkewPlay build {build}") };
            Row::new(&name, &words).tone(tone).more("Updates come from skewplay.vercel.app. Each one is checked against its SHA-256 before it runs, and keeps your settings, history and downloads. The song finder, yt-dlp, is kept current from its makers' GitHub page.").show(ui, 190., |ui| match &state {
                State::Available(release) | State::Stopped(release, _) => if buttons::pill(ui, Some(Icon::Download), if matches!(state, State::Stopped(..)) { "Try again" } else { "Update now" }, Kind::Primary, Vec2::new(0., size::HIT)).tip("Downloads the update, then restarts SkewPlay.").clicked() { self.install_update(release.clone()); },
                State::Downloading(_, p) => {
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(170., 6.), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 3., color::SURFACE_STRONG);
                    ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * p, bar.height())), 3., accent);
                }
                _ => if ui.add_enabled_ui(build != "dev" && !busy, |ui| buttons::pill(ui, None, "Check now", Kind::Secondary, Vec2::new(0., size::HIT))).inner.clicked() {
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || { update::check(); ctx.request_repaint(); });
                },
            });
            if Row::new("Check for updates automatically", "You choose when one is installed.").switch(ui, &mut self.auto_update) {
                update::AUTO.store(self.auto_update, std::sync::atomic::Ordering::Relaxed);
                self.save_preferences();
            }
            if crate::crash::log_file().is_file() && Row::new("Crash log", "What went wrong when SkewPlay last had a problem. It stays on this computer.").button(ui, "Show file", Kind::Ghost) { crate::native::reveal(crate::crash::log_file().to_string_lossy().into()); }
        });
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

/// One glass style as a selectable card, with a small swatch of the look. Returns true when
/// clicked.
fn style_card(ui: &mut egui::Ui, width: f32, title: &str, words: &str, selected: bool, liquid: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::new(width, 112.), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, title));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
    let accent = theme::accent(ui.ctx());
    let p = ui.painter();
    p.rect_filled(r, radius::XL, theme::group());
    p.rect_filled(r, radius::XL, color::WELL.gamma_multiply(hover));
    if selected { p.rect_stroke(r, radius::XL, egui::Stroke::new(2_f32, accent), egui::StrokeKind::Inside); }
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
    buttons::focus_ring(ui, &response, r, radius::XL);
    response.clicked()
}
