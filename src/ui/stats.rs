//! "Your stats": what was listened to in a month or a year, and the yearly recap, which plays over
//! the window and can be saved as a video.
use crate::buttons::{self, Kind, Tip};
use crate::icons::{self, Icon};
use crate::recap::{self, Recap};
use crate::stats::{self, Period, Summary};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{lyrics, presentation, studio::Studio, video, SkewPlay};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Vec2};
use std::{path::PathBuf, sync::{mpsc, Arc}, time::{Duration, Instant}};

/// What a period was like, and how long was listened in the one before.
struct Shown { period: Period, all: Summary, before: f64, years: Vec<i32> }
enum News {
    Shown(Box<Shown>),
    /// A year's recap, unless there is too little to tell.
    Recap(i32, Option<Box<Recap>>),
    Saved(Result<PathBuf, String>),
}
/// The recap over the window.
struct Playing { recap: Arc<Recap>, art: recap::Art, time: f32, paused: bool }
/// A video on its way. Its pictures are drawn between those of the window.
struct Saving { studio: Studio, art: recap::Art, recap: Arc<Recap>, next: u32, held: Option<Vec<u8>>, to: Option<mpsc::SyncSender<Vec<u8>>>, music: bool }
const PACE: u32 = 30;
/// In pixels, as phones show videos.
const FILM: [u32; 2] = [1080, 1920];

pub(crate) struct State {
    period: Period,
    follower: stats::Follower,
    on: bool,
    /// The period that was last asked for, and as of which version.
    asked: Option<(Period, u64)>,
    shown: Option<Shown>,
    more: bool,
    opening: bool,
    playing: Option<Playing>,
    saving: Option<Saving>,
    music: bool,
    /// Where the last video or picture is, or why there is none.
    saved: Option<Result<PathBuf, String>>,
    news: (mpsc::Sender<News>, mpsc::Receiver<News>),
}
impl Default for State {
    fn default() -> Self {
        let (year, month, _) = stats::today();
        Self { period: Period { year, month }, follower: Default::default(), on: stats::on(), asked: None, shown: None, more: false, opening: false, playing: None, saving: None, music: true, saved: None, news: mpsc::channel() }
    }
}
impl State { pub fn covers_window(&self) -> bool { self.playing.is_some() } }

/// Previews make the recap's video instead of a picture of the window: --preview-film <file>.
fn film_asked() -> Option<PathBuf> { let mut args = std::env::args().skip_while(|a| a != "--preview-film"); args.next()?; args.next().map(Into::into) }
fn tests() -> bool { crate::saver::on() || ["--render-preview", "--online-check", "--bridge-check"].iter().any(|f| crate::trace::flag(f)) }

impl SkewPlay {
    /// Counts the music that plays now.
    pub(crate) fn count_listening(&mut self) {
        if !self.stats.on || tests() { return; }
        let s = &self.snapshot;
        let song = s.current.as_ref().filter(|t| s.audio.loaded_track == t.id && !s.preparing).map(|t| (t, if s.duration > 0. { s.duration } else { t.seconds as f64 }));
        let sounds = s.playing && !s.waiting;
        if let Some(listen) = self.stats.follower.follow(song, sounds.then_some(s.position), s.speed() as f64, Instant::now(), stats::now()) { stats::write(&listen); }
    }
    /// Writes down what was heard of the song that still plays.
    pub(crate) fn keep_listening(&mut self) {
        if let Some(listen) = self.stats.follower.take(stats::now()).filter(|_| self.stats.on && !tests()) { stats::write(&listen); }
    }
    pub(crate) fn open_stats(&mut self) {
        self.keep_listening();
        self.show_page("stats");
    }

    /// Asks for the period on the page when it isn't there yet, or something new was heard.
    fn load_stats(&mut self, ctx: &egui::Context) {
        let wanted = (self.stats.period, stats::version());
        if self.stats.asked == Some(wanted) { return; }
        self.stats.asked = Some(wanted);
        let (period, to, ctx) = (wanted.0, self.stats.news.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let listens = stats::read(period.year);
            let last = period.step(-1);
            let before = if last.year == period.year { stats::add_up(&listens, last) } else { stats::add_up(&stats::read(last.year), last) }.seconds;
            let _ = to.send(News::Shown(Box::new(Shown { period, all: stats::add_up(&listens, period), before, years: stats::years() })));
            ctx.request_repaint();
        });
    }
    fn open_recap(&mut self, ctx: &egui::Context, year: i32) {
        if std::mem::replace(&mut self.stats.opening, true) { return; }
        self.stats.saved = None;
        let (to, ctx) = (self.stats.news.0.clone(), ctx.clone());
        std::thread::spawn(move || { let _ = to.send(News::Recap(year, Recap::make(year).map(Box::new))); ctx.request_repaint(); });
    }

    /// Takes in what threads found, shows the recap and goes on with its video. Every frame.
    pub(crate) fn stats_frame(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        while let Ok(news) = self.stats.news.1.try_recv() {
            match news {
                News::Shown(shown) => if shown.period == self.stats.period {
                    // The songs are the page's, so that one goes on to the next.
                    if self.nav.view.page == "stats" { self.nav.view.set_tracks(shown.all.songs.iter().take(50).map(|s| s.track.clone()).collect()); }
                    self.stats.shown = Some(*shown);
                },
                News::Recap(year, recap) => {
                    self.stats.opening = false;
                    match recap {
                        Some(recap) => self.stats.playing = Some(Playing { art: recap::Art::new(ctx, &recap), recap: Arc::new(*recap), time: 0., paused: false }),
                        None => self.show_notice(&format!("There isn't enough music in {year} for a recap yet"), None),
                    }
                }
                News::Saved(result) => {
                    self.stats.saving = None;
                    if film_asked().is_some() { println!("Film: {result:?}"); ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                    if self.stats.playing.is_none() { self.show_notice(&match &result { Ok(path) => format!("Saved to {}", path.display()), Err(e) => e.clone() }, None); }
                    self.stats.saved = Some(result);
                }
            }
        }
        if film_asked().is_some() && self.preview_path.is_some() {
            // Instead of a picture of the window, and once.
            self.preview_requested = true;
            if self.stats.playing.is_some() && self.stats.saving.is_none() && self.stats.saved.is_none() { self.save_video(ctx, frame); }
        }
        self.recap_view(ctx, frame);
        self.save_on(ctx);
    }

    /// Draws the next pictures of the video, as many as fit beside the window's own.
    fn save_on(&mut self, ctx: &egui::Context) {
        let Some(saving) = &mut self.stats.saving else { return };
        ctx.request_repaint();
        let Some(to) = &saving.to else { return };
        let started = Instant::now();
        let all = (recap::LENGTH * PACE as f32).round() as u32;
        while started.elapsed() < Duration::from_millis(12) {
            if saving.held.is_none() {
                // Nothing follows the last one: the maker finishes the film.
                if saving.next >= all { saving.to = None; return; }
                let time = saving.next as f32 / PACE as f32;
                saving.studio.draw(time as f64, |p, r| recap::paint(p, r, &saving.recap, &saving.art, time));
                saving.held = Some(saving.studio.pixels());
                saving.next += 1;
            }
            match to.try_send(saving.held.take().unwrap_or_default()) {
                Ok(()) => {}
                // It is still busy with the ones before.
                Err(mpsc::TrySendError::Full(picture)) => { saving.held = Some(picture); return; }
                // It failed, and says so itself.
                Err(_) => { saving.to = None; return; }
            }
        }
    }
    fn save_video(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(recap) = self.stats.playing.as_ref().map(|p| p.recap.clone()) else { return };
        self.stats.saved = None;
        let studio = match frame.gl().ok_or_else(|| "The video needs OpenGL".to_owned()).and_then(|gl| Studio::new(gl, FILM, FILM[0] as f32 / 360., self.look)) { Ok(s) => s, Err(e) => { self.stats.saved = Some(Err(e)); return; } };
        let (to, pictures) = mpsc::sync_channel::<Vec<u8>>(3);
        let (path, music, news, ctx) = (place(&format!("SkewPlay recap {}", recap.year), "mp4"), self.stats.music, self.stats.news.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let all = (recap::LENGTH * PACE as f32).round() as u32;
            let result = (|| {
                let mut film = video::Film::create(&path, video::Shape { size: FILM, pace: PACE }, if music { recap::tune() } else { Vec::new() })?;
                let mut count = 0;
                for picture in pictures { film.picture(&picture)?; count += 1; }
                // Given up half-way: the film goes away by itself.
                if count < all { return Ok(None); }
                film.finish().map(|()| Some(path))
            })();
            if let Some(result) = result.transpose() { let _ = news.send(News::Saved(result)); ctx.request_repaint(); }
        });
        self.stats.saving = Some(Saving { art: recap::Art::new(&studio.ctx, &recap), studio, recap, next: 0, held: None, to: Some(to), music });
    }
    fn save_picture(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(recap) = self.stats.playing.as_ref().map(|p| p.recap.clone()) else { return };
        let drawn = frame.gl().ok_or_else(|| "The picture needs OpenGL".to_owned()).and_then(|gl| Studio::new(gl, FILM, FILM[0] as f32 / 360., self.look)).map(|mut studio| {
            let art = recap::Art::new(&studio.ctx, &recap);
            studio.draw(1., |p, r| recap::paint(p, r, &recap, &art, recap::PICTURE));
            studio.pixels()
        });
        let (news, ctx, year) = (self.stats.news.0.clone(), ctx.clone(), recap.year);
        std::thread::spawn(move || {
            let result = drawn.and_then(|mut rgba| {
                for p in rgba.chunks_exact_mut(4) { p[3] = 255; }
                let path = place(&format!("SkewPlay {year}"), "png");
                if let Some(folder) = path.parent() { std::fs::create_dir_all(folder).map_err(|e| format!("Couldn't save the picture: {e}"))?; }
                image::save_buffer(&path, &rgba, FILM[0], FILM[1], image::ColorType::Rgba8).map_err(|e| format!("Couldn't save the picture: {e}"))?;
                Ok(path)
            });
            let _ = news.send(News::Saved(result));
            ctx.request_repaint();
        });
    }

    fn recap_view(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(mut playing) = self.stats.playing.take() else { return };
        // Previews stand still at a moment: --preview-recap <seconds>.
        let still = self.preview_path.as_ref().and_then(|_| { let args: Vec<String> = std::env::args().collect(); args.iter().position(|a| a == "--preview-recap").and_then(|i| args.get(i + 1)?.parse().ok()) });
        if let Some(at) = still { playing.time = at; playing.paused = true; }
        if !playing.paused { playing.time = (playing.time + ctx.input(|i| i.stable_dt).min(0.1)).min(recap::LENGTH); if playing.time < recap::LENGTH { ctx.request_repaint(); } }
        let over = playing.time >= recap::LENGTH;
        let screen = ctx.content_rect();
        let mut open = true;
        let (mut go, mut video, mut picture, mut stop) = (None, false, false, false);
        let pause = |playing: &mut Playing| if over { playing.time = 0.; playing.paused = false; } else { playing.paused = !playing.paused; };
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) { open = false; }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Space) { pause(&mut playing); }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) { go = Some(false); }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) { go = Some(true); }
        });
        egui::Area::new(egui::Id::new("recap")).order(egui::Order::Foreground).fixed_pos(screen.min).sense(egui::Sense::click()).show(ctx, |ui| {
            ui.set_min_size(screen.size());
            // The window takes the scene's colour, deep enough that its buttons stand out.
            let back = theme::mix(playing.recap.colour(playing.time), Color32::BLACK, 0.72);
            let id = ui.id().with("back");
            let back = Color32::from_rgb(
                ctx.animate_value_with_time(id.with(0), back.r() as f32, 0.5) as u8,
                ctx.animate_value_with_time(id.with(1), back.g() as f32, 0.5) as u8,
                ctx.animate_value_with_time(id.with(2), back.b() as f32, 0.5) as u8,
            );
            ui.painter().rect_filled(screen, 0., back);
            // The buttons stand beside the recap, or under it where there is no room.
            let beside = screen.width() > screen.height() * 1.15;
            let high = screen.height() - if beside { 2. * 28. } else { 28. + 230. };
            let wide = (high * 9. / 16.).min(screen.width() - 48.).round();
            let stage = Rect::from_min_size(Pos2::new((screen.center().x - wide * 0.5).round(), screen.top() + 28.), Vec2::new(wide, (wide * 16. / 9.).round()));
            recap::paint(ui.painter(), stage, &playing.recap, &playing.art, playing.time);
            // Rounded off in the colour around it.
            corners(ui.painter(), stage, radius::XL, back);
            // Which scene is on, and how far it is.
            let (track, done) = (stage.shrink2(Vec2::new(14., 0.)), playing.time / recap::LENGTH);
            let ink = playing.recap.ink(playing.time);
            for (from, long) in recap::parts() {
                let r = Rect::from_min_size(Pos2::new(track.left() + from * track.width() + 1.5, stage.top() + 12.), Vec2::new(long * track.width() - 3., 3.));
                ui.painter().rect_filled(r, 1.5, ink.gamma_multiply(0.3));
                let part = ((done - from) / long).clamp(0., 1.);
                if part > 0. { ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * part, 3.)), 1.5, ink); }
            }
            // A click on the left third goes back, one on the rest goes on.
            let click = ui.interact(stage, ui.id().with("stage"), egui::Sense::click());
            if click.clicked() { go = click.interact_pointer_pos().map(|p| p.x < stage.left() + stage.width() / 3.); }
            click.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Next scene"));

            // Beside the recap they end where it ends. Rows that wrap only stack well from the top, so their height is remembered.
            let height = ui.id().with("side-height");
            let high: f32 = ctx.data(|d| d.get_temp(height)).unwrap_or(160.);
            let side = if beside { Rect::from_min_max(Pos2::new(stage.right() + 32., (stage.bottom() - high).max(stage.top())), Pos2::new(screen.right() - 24., stage.bottom())) } else { Rect::from_min_max(Pos2::new(stage.left(), stage.bottom() + 14.), Pos2::new(screen.right() - 24., screen.bottom() - 12.)) };
            let mut side = ui.new_child(egui::UiBuilder::new().id_salt("recap-side").max_rect(side).layout(egui::Layout::top_down(egui::Align::Min)));
            side.spacing_mut().item_spacing = Vec2::splat(space::S);
            let tall = Vec2::new(0., size::HIT_L);
            let saving = self.stats.saving.as_ref().map(|s| (s.next as f32 / (recap::LENGTH * PACE as f32), s.to.is_none(), s.music));
            for row in if beside { [3, 2, 1, 0] } else { [0, 1, 2, 3] } { match row {
                0 => { side.horizontal(|ui| {
                    let words = if over { "Play again" } else if playing.paused { "Play" } else { "Pause" };
                    let (r, response) = ui.allocate_exact_size(Vec2::splat(size::HIT_L), egui::Sense::click());
                    buttons::glass_surface(ui, r, &response, false, size::HIT_L * 0.5);
                    if over { icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(size::ICON)), Icon::Refresh, color::TEXT); } else { icons::Change::of(ui.ctx(), response.id, !playing.paused).paint(ui.painter(), r.center(), size::ICON, color::TEXT); }
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, words));
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).tip(words).clicked() { pause(&mut playing); }
                    if icons::sized(ui, Icon::Previous, "Scene before", false, size::HIT_L, size::ICON).clicked() { go = Some(true); }
                    if icons::sized(ui, Icon::Next, "Next scene", false, size::HIT_L, size::ICON).clicked() { go = Some(false); }
                }); }
                1 => if saving.is_none() { buttons::switch(&mut side, &mut self.stats.music, "Music in the video").tip("SkewPlay's own tune. Turn it off to put a song of your choice under the video where you share it."); },
                2 => { side.horizontal_wrapped(|ui| match saving {
                    None => {
                        if buttons::pill(ui, Some(Icon::Download), "Save video", Kind::Primary, tall).clicked() { video = true; }
                        if buttons::pill(ui, None, "Save last page as picture", Kind::Secondary, tall).clicked() { picture = true; }
                    }
                    Some((part, ending, _)) => {
                        ui.label(text(if ending { "Finishing the video…".to_owned() } else { format!("Making the video… {:.0}%", part * 100.) }, Type::BodyStrong));
                        if buttons::pill(ui, None, "Stop", Kind::Ghost, tall).clicked() { stop = true; }
                    }
                }); }
                _ => match &self.stats.saved {
                    Some(Ok(path)) => { side.horizontal_wrapped(|ui| {
                        ui.add(egui::Label::new(text(format!("Saved as {}", path.file_name().unwrap_or_default().to_string_lossy()), Type::Label).color(color::TEXT)).wrap());
                        if buttons::pill(ui, Some(Icon::Folder), "Show in folder", Kind::Secondary, tall).clicked() { crate::native::reveal(path.to_string_lossy().into()); }
                    }); }
                    Some(Err(why)) => { side.add(egui::Label::new(text(why, Type::Label).color(color::DANGER)).wrap()); }
                    None => {}
                },
            } }
            let now = side.min_rect().height();
            if (now - high).abs() > 0.5 { ctx.data_mut(|d| d.insert_temp(height, now)); ctx.request_repaint(); }
            let mut corner = ui.new_child(egui::UiBuilder::new().id_salt("recap-close").max_rect(Rect::from_min_size(Pos2::new(screen.right() - 24. - size::HIT_L, screen.top() + 24.), Vec2::splat(size::HIT_L))));
            if icons::sized(&mut corner, Icon::Close, "Close", false, size::HIT_L, size::ICON).clicked() { open = false; }
        });
        if let Some(back) = go { playing.time = recap::jump(playing.time, back); }
        if open { self.stats.playing = Some(playing); }
        if video && self.stats.saving.is_none() { self.save_video(ctx, frame); }
        if picture { self.save_picture(ctx, frame); }
        // Without its pictures the maker stops too.
        if stop { self.stats.saving = None; }
    }

    pub(crate) fn stats_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.load_stats(&ctx);
        let now = stats::today();
        let period = self.stats.period;
        super::page_header(ui, "Your stats", Some("Counted by SkewPlay, and kept on this computer only"), false);
        let mut to = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if buttons::chip(ui, "Month", period.month > 0).clicked() && period.month == 0 { to = Some(Period { year: period.year, month: if period.year == now.0 { now.1 } else { 12 } }); }
            if buttons::chip(ui, "Year", period.month == 0).clicked() { to = Some(Period { month: 0, ..period }); }
            ui.add_space(space::M);
            let first = self.stats.shown.as_ref().and_then(|s| s.years.first().copied()).unwrap_or(now.0);
            let earlier = period.step(-1);
            let later = period.step(1);
            if ui.add_enabled_ui(earlier.year >= first, |ui| icons::button(ui, Icon::Back, "Earlier")).inner.clicked() { to = Some(earlier); }
            // As wide as the longest name, so the arrow stays under the pointer.
            let (r, _) = ui.allocate_exact_size(Vec2::new(if period.month > 0 { 138. } else { 52. }, size::HIT), egui::Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, period.name(), font(Type::BodyStrong), color::TEXT);
            let there = (later.year, later.month) <= (now.0, if period.month > 0 { now.1 } else { 0 });
            if ui.add_enabled_ui(there, |ui| icons::button(ui, Icon::Forward, "Later")).inner.clicked() { to = Some(later); }
        });
        if let Some(to) = to { self.stats.period = to; self.stats.more = false; self.load_stats(&ctx); }
        ui.add_space(space::L);
        // Until the new one is there, the one before stays.
        let Some(shown) = self.stats.shown.take() else { return };
        self.stats_body(ui, &shown, now);
        self.stats.shown = Some(shown);
    }

    fn stats_body(&mut self, ui: &mut egui::Ui, shown: &Shown, now: (i32, u32, u32)) {
        let ctx = ui.ctx().clone();
        let (all, period) = (&shown.all, shown.period);
        // In January the year that just ended is the one to look back on.
        let current = period == Period { year: now.0, month: now.1 };
        let year = if current && now.1 == 1 && shown.years.contains(&(period.year - 1)) { period.year - 1 } else { period.year };
        if shown.years.contains(&year) { self.recap_card(ui, year, year == now.0); ui.add_space(space::L); }
        if all.seconds < 1. {
            ui.add_space(space::XXL);
            let (title, words) = if !self.stats.on { ("Stats are turned off", "Turn on Keep listening stats in Settings, and SkewPlay counts what you play from then on.") } else { ("No music here yet", "Play something, and SkewPlay counts your songs, artists and hours from now on.") };
            super::shell::empty_note(ui, Icon::Music, title, words);
            return;
        }
        // The numbers.
        let gap = space::M;
        let tiles = [
            (stats::time(all.seconds), "Listened".to_owned(), if shown.before >= 60. { format!("{} in {}", stats::time(shown.before), period.step(-1).name()) } else { format!("On {}", stats::counted(all.active() as u64, "day", "days")) }),
            (stats::count(all.plays as u64), "Plays".to_owned(), "Half a song or more".to_owned()),
            (stats::count(all.songs.len() as u64), "Songs".to_owned(), all.peak_hour().map_or(String::new(), |h| format!("Most between {}", hours(h)))),
            (stats::count(all.artists.len() as u64), "Artists".to_owned(), if all.streak() > 1 { format!("{} days in a row with music", all.streak()) } else { String::new() }),
        ];
        let columns = if ui.available_width() > 720. { 4 } else { 2 };
        let wide = (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
        for row in tiles.chunks(columns) {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 108.), egui::Sense::hover());
            for (i, (value, label, more)) in row.iter().enumerate() {
                let r = Rect::from_min_size(r.min + Vec2::new(i as f32 * (wide + gap), 0.), Vec2::new(wide, r.height()));
                card(ui, r);
                let p = ui.painter();
                let (x, w) = (r.left() + 18., wide - 36.);
                theme::paint_line(p, Pos2::new(x, r.top() + 16.), Align2::LEFT_TOP, label, font(Type::Label), color::TEXT_2, w);
                theme::paint_line(p, Pos2::new(x, r.top() + 34.), Align2::LEFT_TOP, value, font(Type::Display), color::TEXT, w);
                theme::paint_line(p, Pos2::new(x, r.bottom() - 15.), Align2::LEFT_BOTTOM, more, font(Type::Caption), color::TEXT_3, w);
            }
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
        ui.add_space(space::S);
        chart(ui, shown, now, self.live);
        ui.add_space(space::XL);

        // Songs and artists, side by side where there is room.
        let most = if self.stats.more { 50 } else { 10 };
        let two = ui.available_width() > 760.;
        let gap = space::XL;
        let wide = if two { (ui.available_width() - gap) * 0.5 } else { ui.available_width() };
        let mut chosen = None;
        let mut artist = None;
        let songs = |ui: &mut egui::Ui, chosen: &mut Option<_>| {
            ui.set_width(wide);
            super::home::shelf_title(ui, "Top songs");
            ui.add_space(space::S);
            for (i, song) in all.songs.iter().take(most).enumerate() {
                let plays = if song.plays > 0 { stats::counted(song.plays as u64, "play", "plays") } else { stats::time(song.seconds) };
                let now = self.snapshot.current.as_ref().is_some_and(|t| t.id == song.track.id);
                let response = row(ui, ("song", i), i, &song.track, &lyrics::clean(&song.track).0, &presentation::artist(&song.track), &plays, now).tip(stats::time(song.seconds));
                if response.clicked() { *chosen = Some((super::home::CardAction::Open, song.track.clone())); }
                let mut action = None;
                egui::Popup::context_menu(&response).show(|ui| super::lists::row_menu(ui, &mut action, self.menu_for(&song.track)));
                if let Some(action) = action { *chosen = Some((action, song.track.clone())); }
            }
        };
        let artists = |ui: &mut egui::Ui, chosen: &mut Option<_>| {
            ui.set_width(wide);
            super::home::shelf_title(ui, "Top artists");
            ui.add_space(space::S);
            for (i, one) in all.artists.iter().take(most).enumerate() {
                let cover = crate::model::Track { image: one.image.clone(), ..Default::default() };
                let words = stats::counted(one.plays as u64, "play", "plays");
                if row(ui, ("artist", i), i, &cover, &one.name, &words, &stats::time(one.seconds), false).clicked() { *chosen = Some(one.name.clone()); }
            }
        };
        if two { ui.horizontal_top(|ui| { ui.spacing_mut().item_spacing.x = gap; ui.vertical(|ui| songs(ui, &mut chosen)); ui.vertical(|ui| artists(ui, &mut artist)); }); }
        else { songs(ui, &mut chosen); ui.add_space(space::XL); artists(ui, &mut artist); }
        if all.songs.len().max(all.artists.len()) > 10 {
            ui.add_space(space::M);
            if buttons::pill(ui, None, if self.stats.more { "Show fewer" } else { "Show more" }, Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.stats.more = !self.stats.more; }
        }
        if let Some((action, track)) = chosen { self.row_action(action, track); }
        // An artist's music is a search away, on whichever service it is.
        if let Some(name) = artist { self.query = name; self.search_for(crate::model::Kind::Songs, false); ctx.request_repaint(); }
    }

    /// The way to a year's recap.
    fn recap_card(&mut self, ui: &mut egui::Ui, year: i32, so_far: bool) {
        let ctx = ui.ctx().clone();
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 96.), egui::Sense::hover());
        let accent = theme::accent(&ctx);
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        p.rect_filled(r, radius::XL, theme::mix(color::FIELD, accent, 0.26));
        // A part of the record that the recap draws.
        let middle = Pos2::new(r.left() + 62., r.center().y);
        for i in 0..72 {
            let angle = i as f32 / 72. * std::f32::consts::TAU;
            let way = Vec2::new(angle.sin(), -angle.cos());
            let long = 4. + 13. * (0.5 + 0.5 * (i as f32 * 2.4).sin() * (i as f32 * 0.7).cos());
            p.line_segment([middle + way * 17., middle + way * (17. + long)], egui::Stroke::new(1.5_f32, accent));
        }
        let x = r.left() + 118.;
        let label = if self.stats.opening { "Opening…" } else { "Play recap" };
        let button = buttons::pill_width(ui, true, label, size::HIT_L);
        let w = r.right() - 24. - button - 16. - x;
        theme::paint_line(&p, Pos2::new(x, r.center().y - 1.), Align2::LEFT_BOTTOM, &format!("Your {year} recap"), font(Type::Title), color::TEXT, w);
        theme::paint_line(&p, Pos2::new(x, r.center().y + 4.), Align2::LEFT_TOP, if so_far { "The year so far, to watch or to share as a video" } else { "Your whole year, to watch or to share as a video" }, font(Type::Label), color::TEXT_2, w);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("recap-open").max_rect(Rect::from_min_size(Pos2::new(r.right() - 24. - button, r.center().y - size::HIT_L * 0.5), Vec2::new(button, size::HIT_L))));
        if buttons::pill(&mut child, Some(Icon::Play), label, Kind::Primary, Vec2::new(button, size::HIT_L)).clicked() || self.preview_path.is_some() && crate::trace::flag("--preview-recap") && self.stats.playing.is_none() { self.open_recap(&ctx, year); }
    }

    /// The switch in Settings.
    pub(crate) fn stats_setting(&mut self, ui: &mut egui::Ui) {
        if buttons::switch(ui, &mut self.stats.on, "Keep listening stats").changed() {
            stats::turn(self.stats.on);
            self.stats.follower = Default::default();
        }
        ui.add(egui::Label::new(text("Counts your songs, artists and hours for Your stats in the Library, and for the yearly recap. They stay on this computer.", Type::Caption)).wrap());
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if buttons::pill(ui, None, "Open stats", Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.open_stats(); }
            if buttons::pill(ui, Some(Icon::Trash), "Clear stats…", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { self.ask = Some(super::library::Ask::ClearStats); }
        });
    }
    pub(crate) fn clear_stats(&mut self) {
        self.stats.follower = Default::default();
        stats::forget();
        self.show_notice("Listening stats cleared", None);
    }
}

/// A new file in the Videos folder, or the one beside the person's other files. An older one of
/// the same name stays.
fn place(name: &str, kind: &str) -> PathBuf {
    if let Some(asked) = film_asked() { return asked; }
    let folder = if kind == "png" { dirs::picture_dir() } else { dirs::video_dir() }.or_else(dirs::home_dir).unwrap_or_else(crate::native::data_dir).join("SkewPlay");
    (1..).map(|n| folder.join(if n == 1 { format!("{name}.{kind}") } else { format!("{name} ({n}).{kind}") })).find(|p| !p.exists()).unwrap_or_default()
}
fn hours(hour: usize) -> String {
    let name = |h: usize| match h % 24 { 0 => "midnight".to_owned(), 12 => "noon".to_owned(), h if h < 12 => format!("{h} am"), h => format!("{} pm", h - 12) };
    format!("{} and {}", name(hour), name(hour + 1))
}
fn card(ui: &egui::Ui, r: Rect) {
    let (fill, rim) = theme::card();
    ui.painter().rect_filled(r, radius::XL, fill);
    ui.painter().rect_stroke(r, radius::XL, egui::Stroke::new(1_f32, rim), egui::StrokeKind::Inside);
}
/// Paints the corners around a rounded rect in the colour that is behind it.
fn corners(p: &egui::Painter, r: Rect, round: f32, colour: Color32) {
    for (corner, x, y) in [(r.left_top(), 1., 1.), (r.right_top(), -1., 1.), (r.left_bottom(), 1., -1.), (r.right_bottom(), -1., -1.)] {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(corner + Vec2::new(-x, -y), colour);
        for i in 0..=12 {
            let a = i as f32 / 12. * std::f32::consts::FRAC_PI_2;
            mesh.colored_vertex(corner + Vec2::new(x * round * (1. - a.cos()), y * round * (1. - a.sin())), colour);
            if i > 0 { mesh.add_triangle(0, i, i + 1); }
        }
        // A thin line over the edge of the mesh, which has steps.
        let edge: Vec<Pos2> = mesh.vertices[1..].iter().map(|v| v.pos).collect();
        p.add(egui::Shape::mesh(mesh));
        p.add(egui::Shape::line(edge, egui::Stroke::new(1.5_f32, colour)));
    }
}

/// A place in a top list.
#[allow(clippy::too_many_arguments)]
fn row(ui: &mut egui::Ui, id: (&str, usize), place: usize, cover: &crate::model::Track, title: &str, under: &str, value: &str, now: bool) -> egui::Response {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::ROW), egui::Sense::hover());
    let response = ui.interact(r, ui.id().with(id), egui::Sense::click());
    buttons::surface(ui, r, &response, now, radius::M);
    let p = ui.painter();
    p.text(Pos2::new(r.left() + 20., r.center().y), Align2::CENTER_CENTER, (place + 1).to_string(), font(Type::Label), color::TEXT_3);
    let at = Rect::from_min_size(Pos2::new(r.left() + 42., r.center().y - size::ROW_COVER * 0.5), Vec2::splat(size::ROW_COVER));
    // Artists are round, as they are everywhere.
    let round = if id.0 == "artist" { size::ROW_COVER * 0.5 } else { radius::S };
    p.rect_filled(at, round, color::SKELETON);
    SkewPlay::cover(cover, at.size()).corner_radius(round).paint_at(ui, at);
    let p = ui.painter();
    let end = theme::paint_line(p, Pos2::new(r.right() - 14., r.center().y), Align2::RIGHT_CENTER, value, font(Type::Label), color::TEXT_2, 110.);
    let (x, w) = (at.right() + space::M, end.left() - space::M - at.right() - space::M);
    theme::paint_line(p, Pos2::new(x, r.center().y - 1.), Align2::LEFT_BOTTOM, title, font(Type::Body), if now { theme::accent(ui.ctx()) } else { color::TEXT }, w);
    theme::paint_line(p, Pos2::new(x, r.center().y + 2.), Align2::LEFT_TOP, under, font(Type::Label), color::TEXT_2, w);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{title}, {under}, {value}")));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A step for the lines behind the bars: the largest of these that gives at least two of them.
fn step(most: f64) -> f64 { [200., 100., 50., 20., 10., 5., 2., 1., 0.5, 0.25].into_iter().map(|h| h * 3600.).find(|s| most / s >= 2.).unwrap_or(300.) }

/// How long was listened on each day of a month, or in each month of a year.
fn chart(ui: &mut egui::Ui, shown: &Shown, now: (i32, u32, u32), live: bool) {
    let (all, period) = (&shown.all, shown.period);
    let values: &[f64] = if period.month == 0 { &all.months } else { &all.days };
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 232.), egui::Sense::hover());
    card(ui, r);
    let p = ui.painter();
    p.text(r.min + Vec2::new(18., 16.), Align2::LEFT_TOP, if period.month == 0 { "Listening by month" } else { "Listening by day" }, font(Type::BodyStrong), color::TEXT);
    let plot = Rect::from_min_max(r.min + Vec2::new(64., 52.), r.max - Vec2::new(20., 36.));
    let most = values.iter().copied().fold(0., f64::max).max(600.);
    let step = step(most);
    let top = (most / step).ceil() * step;
    for i in 0..=(top / step) as usize {
        let (value, y) = (i as f64 * step, plot.bottom() - plot.height() * (i as f64 * step / top) as f32);
        p.hline(plot.x_range(), y, egui::Stroke::new(1_f32, color::STROKE));
        let label = if value == 0. { "0".into() } else if step >= 3600. { format!("{} h", stats::count((value / 3600.) as u64)) } else { format!("{:.0} min", value / 60.) };
        p.text(Pos2::new(plot.left() - 10., y), Align2::RIGHT_CENTER, label, font(Type::Caption), color::TEXT_3);
    }
    let slot = plot.width() / values.len() as f32;
    let accent = theme::accent(ui.ctx());
    let name = |i: usize| if period.month == 0 { stats::MONTHS[i].to_owned() } else { format!("{} {}", i + 1, stats::MONTHS[period.month as usize - 1]) };
    for (i, value) in values.iter().enumerate() {
        let middle = plot.left() + (i as f32 + 0.5) * slot;
        // Every month has its name; of the days, every fifth one that leaves the last some room.
        let label = if period.month == 0 { Some(stats::MONTHS[i][..3].to_owned()) } else if i == 0 || (i + 1) % 5 == 0 { Some((i + 1).to_string()) } else { None };
        if let Some(label) = label { p.text(Pos2::new(middle, plot.bottom() + 10.), Align2::CENTER_TOP, label, font(Type::Caption), color::TEXT_3); }
        let today = if period.month == 0 { (now.0, now.1) == (period.year, i as u32 + 1) } else { now == (period.year, period.month, i as u32 + 1) };
        if today { p.circle_filled(Pos2::new(middle, plot.bottom() + 30.), 2., color::TEXT_2); }
        // The whole column answers to the pointer, not only the bar.
        let column = Rect::from_min_max(Pos2::new(middle - slot * 0.5, plot.top() - 8.), Pos2::new(middle + slot * 0.5, plot.bottom() + 24.));
        let response = ui.interact(column, ui.id().with(("bar", i)), egui::Sense::hover());
        let id = egui::Id::new(("stats-bar", i, values.len()));
        let high = ui.ctx().animate_value_with_time(id, (value / top) as f32 * plot.height(), if live { 0.35 } else { 0. });
        if high > 0.5 {
            let bar = Rect::from_min_max(Pos2::new(middle - (slot * 0.5 - 1.).min(12.), plot.bottom() - high.max(2.)), Pos2::new(middle + (slot * 0.5 - 1.).min(12.), plot.bottom()));
            let round = 4f32.min(bar.height()).min(bar.width() * 0.5) as u8;
            p.rect_filled(bar, egui::CornerRadius { nw: round, ne: round, sw: 0, se: 0 }, if response.hovered() { theme::mix(accent, Color32::WHITE, 0.45) } else { accent });
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{}: {}", name(i), stats::time(*value))));
        if response.hovered() { response.tip(format!("{}: {}", name(i), stats::time(*value))); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_chart_has_a_few_round_lines() {
        for most in [600., 1500., 5400., 20_000., 200_000., 900_000.] {
            let lines = (most / step(most)).ceil();
            assert!((2. ..=6.).contains(&lines), "{most}: {lines}");
        }
    }
    #[test]
    fn hours_are_said_as_people_say_them() {
        assert_eq!([hours(0), hours(11), hours(23)], ["midnight and 1 am", "11 am and noon", "11 pm and midnight"]);
    }
}
