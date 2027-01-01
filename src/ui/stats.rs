//! "Your stats": what was listened to in a month or a year, and the yearly recap, which plays over
//! the window and can be saved as a video.
use crate::buttons::{self, Kind, Tip};
use crate::icons::{self, Icon};
use crate::recap::{self, Hero, Recap};
use crate::stats::{self, Period, Summary};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{lyrics, presentation, studio::Studio, video, SkewPlay};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Vec2};
use std::{path::PathBuf, sync::{mpsc, Arc}, time::{Duration, Instant}};

/// What a period was like, and how long was listened in the one before.
struct Shown { period: Period, all: Summary, before: f64, years: Vec<i32> }
enum News {
    Shown(Box<Shown>),
    /// The record of a period, made after its numbers: its cover may take a moment.
    Hero(Period, Box<Hero>),
    /// A year's recap, unless there is too little to tell.
    Recap(i32, Option<Box<Recap>>),
    Saved(Result<PathBuf, String>),
}
/// The recap over the window.
struct Playing { recap: Arc<Recap>, art: recap::Art, time: f32, paused: bool }
/// A video on its way. Its pictures are drawn between those of the window.
struct Saving { studio: Studio, art: recap::Art, recap: Arc<Recap>, next: u32, held: Option<Vec<u8>>, to: Option<mpsc::SyncSender<Vec<u8>>>, music: bool }
const PACE: u32 = 60;
/// In pixels, as phones show videos.
const FILM: [u32; 2] = [1080, 1920];

pub(crate) struct State {
    period: Period,
    follower: stats::Follower,
    on: bool,
    /// The period that was last asked for, and as of which version.
    asked: Option<(Period, u64)>,
    shown: Option<Shown>,
    /// Whose it is, and since when it is there.
    hero: Option<(Period, Hero, Instant)>,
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
        // Previews name theirs: --preview-period 2026 or 2026-12.
        let mut args = std::env::args().skip_while(|a| a != "--preview-period").skip(1);
        let asked = args.next().and_then(|a| { let (year, month) = a.split_once('-').unwrap_or((&a, "0")); Some(Period { year: year.parse().ok()?, month: month.parse().ok()? }) });
        Self { period: asked.unwrap_or(Period { year, month }), follower: Default::default(), on: stats::on(), asked: None, shown: None, hero: None, more: false, opening: false, playing: None, saving: None, music: true, saved: None, news: mpsc::channel() }
    }
}
impl State {
    pub fn covers_window(&self) -> bool { self.playing.is_some() }
    /// A video is being made, between the window's own pictures. It goes on behind other windows.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn saves(&self) -> bool { self.saving.is_some() }
}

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
            let all = stats::add_up(&listens, period);
            let _ = to.send(News::Shown(Box::new(Shown { period, all: all.clone(), before, years: stats::years() })));
            ctx.request_repaint();
            if all.seconds >= 1. { let _ = to.send(News::Hero(period, Box::new(Hero::new(&all)))); ctx.request_repaint(); }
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
                News::Hero(period, hero) => if period == self.stats.period {
                    // One that only heard a song more goes on as it is.
                    let since = self.stats.hero.as_ref().filter(|h| h.0 == period).map_or(Instant::now(), |h| h.2);
                    self.stats.hero = Some((period, *hero, since));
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
            // Or single pictures of it: --preview-film <folder>/ --preview-recap 1,2.5,…
            if let (Some(playing), Some(folder), Some(gl)) = (&self.stats.playing, film_asked().filter(|p| p.is_dir()), frame.gl()) {
                let args: Vec<String> = std::env::args().collect();
                let times = args.iter().position(|a| a == "--preview-recap").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();
                let mut studio = Studio::new(gl, FILM.map(|s| s / 2), FILM[0] as f32 / 720., self.look).expect("a studio");
                let art = recap::Art::new(&studio.ctx, &playing.recap);
                for time in times.split(',').filter_map(|t| t.parse::<f32>().ok()) {
                    studio.draw(time as f64, |p, r| recap::paint(p, r, &playing.recap, &art, time));
                    let _ = image::save_buffer(folder.join(format!("{time:06.2}.png")), &studio.pixels(), FILM[0] / 2, FILM[1] / 2, image::ColorType::Rgba8);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                self.stats.saved = Some(Ok(folder));
                return;
            }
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
                let mut film = video::Film::create(&path, video::Shape { size: FILM, pace: PACE }, if music { crate::tune::make(recap::LENGTH) } else { Vec::new() })?;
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
        let Some((recap, at)) = self.stats.playing.as_ref().map(|p| (p.recap.clone(), p.recap.best(p.time))) else { return };
        let drawn = frame.gl().ok_or_else(|| "The picture needs OpenGL".to_owned()).and_then(|gl| Studio::new(gl, FILM, FILM[0] as f32 / 360., self.look)).map(|mut studio| {
            let art = recap::Art::new(&studio.ctx, &recap);
            studio.draw(1., |p, r| recap::paint(p, r, &recap, &art, at));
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
            let ink = Color32::WHITE;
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
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, words.clone()));
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).tip(words).clicked() { pause(&mut playing); }
                    if icons::sized(ui, Icon::Previous, "Scene before", false, size::HIT_L, size::ICON).clicked() { go = Some(true); }
                    if icons::sized(ui, Icon::Next, "Next scene", false, size::HIT_L, size::ICON).clicked() { go = Some(false); }
                }); }
                1 => if saving.is_none() { buttons::switch(&mut side, &mut self.stats.music, "Music in the video").tip("SkewPlay's own tune. Turn it off to put a song of your choice under the video where you share it."); },
                2 => { side.horizontal_wrapped(|ui| match saving {
                    None => {
                        if buttons::pill(ui, Some(Icon::Download), "Save video", Kind::Primary, tall).clicked() { video = true; }
                        if buttons::pill(ui, None, "Save this page as picture", Kind::Secondary, tall).clicked() { picture = true; }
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
        let top = ui.cursor().min;
        super::page_header(ui, "Your stats", Some("Counted by SkewPlay, and kept on this computer only"), false);
        let mut to = None;
        // Beside the title where there is room, else below it.
        let wide = if period.month > 0 { 384. } else { 298. };
        let beside = ui.available_width() > wide + 330.;
        let place = if beside { Rect::from_min_size(Pos2::new(top.x + ui.available_width() - wide, top.y + 6.), Vec2::new(wide, size::HIT)) } else { Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), size::HIT)) };
        let mut row = ui.new_child(egui::UiBuilder::new().id_salt("stats-period").max_rect(place).layout(if beside { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) }));
        // As wide as what is in it, so that it ends where the page does.
        row.scope(|ui| { ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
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
        }); });
        if !beside { ui.add_space(size::HIT); }
        if let Some(to) = to { self.stats.period = to; self.stats.more = false; self.load_stats(&ctx); }
        if !beside { ui.add_space(space::L); }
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
        let recap = shown.years.contains(&year).then_some(year);
        if self.preview_path.is_some() && crate::trace::flag("--preview-recap") && self.stats.playing.is_none() { if let Some(year) = recap { self.open_recap(&ctx, year); } }
        if all.seconds < 1. {
            ui.add_space(space::XXL);
            let (title, words) = if !self.stats.on { ("Stats are turned off", "Turn on Keep listening stats in Settings, and SkewPlay counts what you play from then on.") } else { ("No music here yet", "Play something, and SkewPlay counts your songs, artists and hours from now on.") };
            super::shell::empty_note(ui, Icon::Music, title, words);
            if let Some(year) = recap {
                ui.add_space(space::L);
                let wide = buttons::pill_width(ui, true, &self.recap_words(year), size::HIT_L);
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::HIT_L), egui::Sense::hover());
                self.recap_button(ui, Rect::from_center_size(r.center(), Vec2::new(wide, size::HIT_L)), year);
            }
            return;
        }
        self.hero(ui, shown, recap);
        ui.add_space(space::XL);
        figures(ui, &[
            (all.plays as u64, if all.plays == 1 { "play" } else { "plays" }, "Songs you heard at least half of"),
            (all.songs.len() as u64, if all.songs.len() == 1 { "song" } else { "songs" }, "Different songs"),
            (all.artists.len() as u64, if all.artists.len() == 1 { "artist" } else { "artists" }, "Different artists"),
            (all.streak() as u64, if all.streak() == 1 { "day in a row" } else { "days in a row" }, "The longest run of days with music"),
        ]);
        ui.add_space(space::XXL);

        let (mut chosen, mut artist) = (None, None);
        let width = ui.available_width();
        super::home::shelf_title(ui, "Top songs");
        ui.add_space(space::M);
        // The first one large, those after it beside it or below.
        let two = width > 680.;
        let others = all.songs.iter().enumerate().take(5).skip(1);
        let high = if two { (width * 0.30).clamp(220., 330.) } else { (width * 0.5).clamp(180., 260.) };
        let (r, _) = ui.allocate_exact_size(Vec2::new(width, high + 76.), egui::Sense::hover());
        let left = if two { Rect::from_min_size(r.min, Vec2::new(high * 1.36, r.height())) } else { r };
        if let Some(song) = all.songs.first() { let response = first(ui, left, high, &song.track, &heard(song), self.playing_now(&song.track)); self.song_menu(&response, &song.track, &mut chosen); }
        if two {
            let tall = (r.height() / 4.).min(96.);
            for (i, song) in others {
                let at = Rect::from_min_size(Pos2::new(left.right() + space::XL, r.top() + (r.height() - 4. * tall) * 0.5 + (i - 1) as f32 * tall), Vec2::new(r.right() - left.right() - space::XL, tall)).shrink2(Vec2::new(0., 3.));
                let response = ranked(ui, at, i, &song.track, &heard(song), self.playing_now(&song.track));
                self.song_menu(&response, &song.track, &mut chosen);
            }
        } else {
            for (i, song) in others {
                let (at, _) = ui.allocate_exact_size(Vec2::new(width, 84.), egui::Sense::hover());
                let response = ranked(ui, at.shrink2(Vec2::new(0., 3.)), i, &song.track, &heard(song), self.playing_now(&song.track));
                self.song_menu(&response, &song.track, &mut chosen);
            }
        }
        ui.add_space(space::XXL);

        super::home::shelf_title(ui, "Top artists");
        ui.add_space(space::M);
        let columns = if width > 680. { 5 } else { 3 };
        let top = all.artists.len().min(if columns == 3 { 6 } else { 5 });
        let wide = (width - space::M * (columns - 1) as f32) / columns as f32;
        for (row, line) in all.artists[..top].chunks(columns).enumerate() {
            let (r, _) = ui.allocate_exact_size(Vec2::new(width, (wide * 1.34).round()), egui::Sense::hover());
            for (i, one) in line.iter().enumerate() {
                let at = Rect::from_min_size(Pos2::new(r.left() + i as f32 * (wide + space::M), r.top()), Vec2::new(wide, r.height()));
                if poster(ui, at, row * columns + i, one).clicked() { artist = Some(one.name.clone()); }
            }
            ui.add_space(space::M - ui.spacing().item_spacing.y);
        }

        // Those after them, for who wants to know.
        if all.songs.len() > 5 || all.artists.len() > top {
            ui.add_space(space::M);
            if self.stats.more {
                let two = width > 760.;
                let wide = if two { (width - space::XL) * 0.5 } else { width };
                let songs = |ui: &mut egui::Ui, chosen: &mut Option<_>| {
                    ui.set_width(wide);
                    for (i, song) in all.songs.iter().enumerate().take(50).skip(5) {
                        let response = row(ui, ("song", i), i, &song.track, &lyrics::clean(&song.track).0, &presentation::artist(&song.track), &heard(song), self.playing_now(&song.track)).tip(stats::time(song.seconds));
                        self.song_menu(&response, &song.track, chosen);
                    }
                };
                let artists = |ui: &mut egui::Ui, chosen: &mut Option<_>| {
                    ui.set_width(wide);
                    for (i, one) in all.artists.iter().enumerate().take(50).skip(top) {
                        let cover = crate::model::Track { image: one.image.clone(), ..Default::default() };
                        if row(ui, ("artist", i), i, &cover, &one.name, &stats::counted(one.plays as u64, "play", "plays"), &stats::time(one.seconds), false).clicked() { *chosen = Some(one.name.clone()); }
                    }
                };
                if two { ui.horizontal_top(|ui| { ui.spacing_mut().item_spacing.x = space::XL; ui.vertical(|ui| songs(ui, &mut chosen)); ui.vertical(|ui| artists(ui, &mut artist)); }); }
                else { songs(ui, &mut chosen); ui.add_space(space::XL); artists(ui, &mut artist); }
                ui.add_space(space::M);
            }
            if buttons::pill(ui, None, if self.stats.more { "Show fewer" } else { "Show more songs and artists" }, Kind::Secondary, Vec2::new(0., size::HIT)).clicked() { self.stats.more = !self.stats.more; }
        }
        ui.add_space(space::XXL);

        super::home::shelf_title(ui, "When you listened");
        ui.add_space(space::M);
        let hero = self.stats.hero.as_ref().filter(|h| h.0 == period).map(|h| &h.1);
        let two = width > 760.;
        let wide = if two { ((width - space::L) * 0.62).round() } else { width };
        let (r, _) = ui.allocate_exact_size(Vec2::new(width, 290.), egui::Sense::hover());
        chart(ui, Rect::from_min_size(r.min, Vec2::new(wide, r.height())), shown, now, self.live, hero.map_or(theme::accent(&ctx), Hero::light));
        let r = if two { Rect::from_min_max(Pos2::new(r.left() + wide + space::L, r.top()), r.max) } else { ui.add_space(space::L); ui.allocate_exact_size(Vec2::new(width, 290.), egui::Sense::hover()).0 };
        day(ui, r, &all.hours, hero);

        if let Some((action, track)) = chosen { self.row_action(action, track); }
        // An artist's music is a search away, on whichever service it is.
        if let Some(name) = artist { self.query = name; self.search(); ctx.request_repaint(); }
    }
    fn playing_now(&self, track: &crate::model::Track) -> bool { self.snapshot.current.as_ref().is_some_and(|t| t.id == track.id) }
    /// What a click on a song does, and its menu.
    fn song_menu(&self, response: &egui::Response, track: &crate::model::Track, chosen: &mut Option<(super::home::CardAction, crate::model::Track)>) {
        if response.clicked() { *chosen = Some((super::home::CardAction::Open, track.clone())); }
        let mut action = None;
        egui::Popup::context_menu(response).show(|ui| super::lists::row_menu(ui, &mut action, self.menu_for(track)));
        if let Some(action) = action { *chosen = Some((action, track.clone())); }
    }

    /// The period's record with its days around it, and how long was listened.
    fn hero(&mut self, ui: &mut egui::Ui, shown: &Shown, recap: Option<i32>) {
        let (all, period) = (&shown.all, shown.period);
        let width = ui.available_width();
        let (r, _) = ui.allocate_exact_size(Vec2::new(width, (width * 0.40).clamp(330., 430.)), egui::Sense::hover());
        let response = ui.interact(r, ui.id().with("hero"), egui::Sense::hover());
        // Behind the record until it is there.
        ui.painter().rect_filled(r, radius::XXL, color::FIELD);
        let Some((_, hero, since)) = self.stats.hero.as_ref().filter(|h| h.0 == period) else { return };
        let t = if self.live { since.elapsed().as_secs_f32() } else { 99. };
        if t < Hero::COMES { ui.ctx().request_repaint(); }
        let over = response.hover_pos().filter(|_| t >= Hero::COMES).and_then(|p| hero.day(r, p));
        let foot = r.top() + hero.paint(ui.painter(), r, radius::XXL, t, over);
        let words = (t * 2.5 - 0.6).clamp(0., 1.);
        let (ink, x, w) = (Color32::WHITE, r.left() + 32., r.width() * 0.5);
        let p = ui.painter();
        let line = theme::paint_line(p, Pos2::new(x, foot + 14.), Align2::LEFT_TOP, hero.unit, egui::FontId::new(24., theme::lyric()), ink.gamma_multiply(words), w);
        let more = all.seconds - shown.before;
        // What isn't over yet can't be held against what is.
        let (year, month, _) = stats::today();
        let running = period.year == year && (period.month == 0 || period.month == month);
        let under = if running || shown.before < 60. { format!("On {}{}", stats::counted(all.active() as u64, "day", "days"), if running { " so far" } else { "" }) } else if more.abs() < 60. { format!("As much as in {}", period.step(-1).name()) } else { format!("{} {} than in {}", stats::time(more.abs()), if more > 0. { "more" } else { "less" }, period.step(-1).name()) };
        theme::paint_line(p, Pos2::new(x, line.bottom() + 4.), Align2::LEFT_TOP, &under, font(Type::Body), ink.gamma_multiply(words * 0.78), w);
        // The day under the pointer, in the corner above the record, so that nothing covers the beams.
        let day = over.map(|d| (d, all.days[d]));
        if let Some((d, seconds)) = day {
            let (_, month, date) = stats::date(period.days().0 + d as i64);
            let at = Pos2::new(r.right() - 28., r.top() + 22.);
            let name = p.text(at, Align2::RIGHT_TOP, format!("{date} {}", stats::MONTHS[month as usize - 1]), egui::FontId::new(20., theme::lyric()), ink);
            p.text(Pos2::new(at.x, name.bottom() + 2.), Align2::RIGHT_TOP, if seconds < 1. { "No music".to_owned() } else { stats::time(seconds) }, font(Type::Body), ink.gamma_multiply(0.8));
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{} of music, {under}", stats::time(all.seconds))));
        if let Some(year) = recap {
            let wide = buttons::pill_width(ui, true, &self.recap_words(year), size::HIT_L);
            self.recap_button(ui, Rect::from_min_size(Pos2::new(r.left() + 28., r.bottom() - 28. - size::HIT_L), Vec2::new(wide, size::HIT_L)), year);
        }
    }
    fn recap_words(&self, year: i32) -> String { if self.stats.opening { "Opening…".into() } else { format!("Play your {year} recap") } }
    /// The way to a year's recap.
    fn recap_button(&mut self, ui: &mut egui::Ui, r: Rect, year: i32) {
        let ctx = ui.ctx().clone();
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("recap-open").max_rect(r));
        if buttons::pill(&mut child, Some(Icon::Play), &self.recap_words(year), Kind::Primary, r.size()).clicked() { self.open_recap(&ctx, year); }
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

fn poster_font(size: f32) -> egui::FontId { egui::FontId::new(size, egui::FontFamily::Name("poster".into())) }
/// Poster capitals in one line, as large as `tall` where they fit `wide`. Writing that the poster's
/// letters don't have comes in the usual bold ones.
fn capitals(p: &egui::Painter, at: Pos2, align: Align2, words: &str, tall: f32, wide: f32, ink: Color32) -> Rect {
    if crate::script::needs(words) { return theme::paint_line(p, at, align, words, egui::FontId::new(tall * 0.8, theme::lyric()), ink, wide); }
    let words = words.to_uppercase();
    let long = p.layout_no_wrap(words.clone(), poster_font(tall), ink).size().x;
    theme::paint_line(p, at, align, &words, poster_font((tall * (wide / long.max(1.)).min(1.)).max(tall * 0.55).floor()), ink, wide)
}
/// How often a song was played, or for how long where no play was whole.
fn heard(song: &stats::Song) -> String { if song.plays > 0 { stats::counted(song.plays as u64, "play", "plays") } else { stats::time(song.seconds) } }

/// Large numbers beside each other, each over what it counts.
fn figures(ui: &mut egui::Ui, all: &[(u64, &str, &str)]) {
    let columns = if ui.available_width() > 560. { 4 } else { 2 };
    let wide = ui.available_width() / columns as f32;
    for row in all.chunks(columns) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 92.), egui::Sense::hover());
        for (i, (value, label, what)) in row.iter().enumerate() {
            let r = Rect::from_min_size(r.min + Vec2::new(i as f32 * wide, 0.), Vec2::new(wide, r.height()));
            let words = stats::count(*value);
            // Figures stand on one line, whatever room the font leaves around them.
            capitals(ui.painter(), Pos2::new(r.left(), r.top() + 64.), Align2::LEFT_BOTTOM, &words, 54., wide - space::L, color::TEXT);
            theme::paint_line(ui.painter(), Pos2::new(r.left(), r.top() + 66.), Align2::LEFT_TOP, label, font(Type::Label), color::TEXT_2, wide - space::L);
            let response = ui.interact(r, ui.id().with(("figure", *label)), egui::Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{words} {label}")));
            response.tip(*what);
        }
    }
}

/// The song heard most: its cover in front of its place, and its name below.
fn first(ui: &mut egui::Ui, r: Rect, side: f32, track: &crate::model::Track, value: &str, now: bool) -> egui::Response {
    let response = ui.interact(r, ui.id().with(("song", 0)), egui::Sense::click());
    let p = ui.painter();
    // The cover hides a part of the figure, as in the recap.
    p.text(Pos2::new(r.left() - 2., r.top() + side * 0.5), Align2::LEFT_CENTER, "1", poster_font((side * 1.02).round()), color::TEXT);
    let at = Rect::from_min_size(Pos2::new(r.left() + side * 0.27, r.top()), Vec2::splat(side));
    let grown = ui.ctx().animate_bool_with_time(response.id.with("over"), response.hovered(), 0.16);
    let at = at.translate(Vec2::new(0., -3. * grown));
    theme::art_shadow(p, at, radius::M, 34.);
    p.rect_filled(at, radius::M, color::SKELETON);
    SkewPlay::cover(track, at.size()).corner_radius(radius::M).paint_at(ui, at);
    let (title, by) = (lyrics::clean(track).0, presentation::artist(track));
    let p = ui.painter();
    let end = theme::paint_line(p, Pos2::new(at.right(), r.top() + side + 42.), Align2::RIGHT_TOP, value, font(Type::Label), color::TEXT_2, 110.);
    theme::paint_title(p, Pos2::new(r.left(), r.top() + side + 12.), Align2::LEFT_TOP, &title, 21., if now { theme::accent(ui.ctx()) } else { color::TEXT }, at.right() - r.left());
    theme::paint_line(p, Pos2::new(r.left(), r.top() + side + 42.), Align2::LEFT_TOP, &by, font(Type::Label), color::TEXT_2, end.left() - r.left() - space::M);
    buttons::focus_ring(ui, &response, r, radius::M);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{title}, {by}, {value}")));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// The songs after it: the place as a poster figure, half behind the cover.
fn ranked(ui: &mut egui::Ui, r: Rect, place: usize, track: &crate::model::Track, value: &str, now: bool) -> egui::Response {
    let response = ui.interact(r, ui.id().with(("song", place)), egui::Sense::click());
    buttons::surface(ui, r, &response, now, radius::L);
    let side = r.height() - 14.;
    let p = ui.painter();
    p.text(Pos2::new(r.left() + 12., r.center().y), Align2::LEFT_CENTER, (place + 1).to_string(), poster_font((side * 0.96).round()), color::TEXT);
    let at = Rect::from_min_size(Pos2::new(r.left() + 12. + side * 0.38, r.center().y - side * 0.5), Vec2::splat(side));
    p.rect_filled(at, radius::S, color::SKELETON);
    SkewPlay::cover(track, at.size()).corner_radius(radius::S).paint_at(ui, at);
    let (title, by) = (lyrics::clean(track).0, presentation::artist(track));
    let p = ui.painter();
    let end = theme::paint_line(p, Pos2::new(r.right() - 16., r.center().y), Align2::RIGHT_CENTER, value, font(Type::Label), color::TEXT_2, 110.);
    let x = at.right() + space::L;
    let w = end.left() - space::M - x;
    theme::paint_line(p, Pos2::new(x, r.center().y), Align2::LEFT_BOTTOM, &title, font(Type::Headline), if now { theme::accent(ui.ctx()) } else { color::TEXT }, w);
    theme::paint_line(p, Pos2::new(x, r.center().y + 3.), Align2::LEFT_TOP, &by, font(Type::Label), color::TEXT_2, w);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{title}, {by}, {value}")));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// An artist as a poster: the cover of their song heard most, and their name over its foot.
fn poster(ui: &mut egui::Ui, r: Rect, place: usize, one: &stats::Artist) -> egui::Response {
    let response = ui.interact(r, ui.id().with(("artist", place)), egui::Sense::click());
    ui.painter().rect_filled(r, radius::L, color::SKELETON);
    // The middle of the square cover, a little closer under the pointer.
    let near = 1. - 0.05 * ui.ctx().animate_bool_with_time(response.id.with("over"), response.hovered(), 0.2);
    let part = Vec2::new(r.width() / r.height(), 1.) * near;
    let cover = crate::model::Track { image: one.image.clone(), ..Default::default() };
    SkewPlay::cover(&cover, Vec2::splat(r.height())).uv(Rect::from_center_size(Pos2::new(0.5, 0.5), part)).corner_radius(radius::L).paint_at(ui, r);
    let p = ui.painter();
    theme::foot_shade(p, r, radius::L, 0.72);
    let (x, w, ink) = (r.left() + 14., r.width() - 28., Color32::WHITE);
    let time = theme::paint_line(p, Pos2::new(x, r.bottom() - 13.), Align2::LEFT_BOTTOM, &stats::time(one.seconds), font(Type::Label), ink.gamma_multiply(0.8), w);
    // As in the recap the name stands in lines; they are all as large as the longest lets them be.
    let lines = if crate::script::needs(&one.name) { vec![one.name.clone()] } else { recap::lines(&one.name) };
    let longest = lines.iter().map(|l| p.layout_no_wrap(l.to_uppercase(), poster_font(30.), ink).size().x).fold(1., f32::max);
    let tall = (30. * w / longest).clamp(17., (r.width() * 0.22).min(40.)).floor();
    let mut y = time.top() - 3.;
    for line in lines.iter().rev() { capitals(p, Pos2::new(x, y), Align2::LEFT_BOTTOM, line, tall, w, ink); y -= (tall * 1.16).round(); }
    buttons::focus_ring(ui, &response, r, radius::L);
    let words = format!("{}, {}, {}", one.name, stats::counted(one.plays as u64, "play", "plays"), stats::time(one.seconds));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, words.clone()));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).tip(stats::counted(one.plays as u64, "play", "plays"))
}
/// The hours of the day, under the sky of the one with the most music.
fn day(ui: &mut egui::Ui, r: Rect, all: &[f64; 24], hero: Option<&Hero>) {
    ui.painter().rect_filled(r, radius::XL, color::FIELD);
    let Some(hero) = hero else { return };
    hero.sky(ui.painter(), r, radius::XL);
    let ink = Color32::WHITE;
    ui.painter().text(r.min + Vec2::new(22., 20.), Align2::LEFT_TOP, "Your hour", font(Type::BodyStrong), ink);
    let plot = Rect::from_min_max(Pos2::new(r.left() + 22., r.bottom() - 110.), Pos2::new(r.right() - 22., r.bottom() - 38.));
    let most = all.iter().copied().fold(1., f64::max);
    let peak = all.iter().position(|v| *v == most);
    let slot = plot.width() / 24.;
    for (i, value) in all.iter().enumerate() {
        let middle = plot.left() + (i as f32 + 0.5) * slot;
        let column = Rect::from_center_size(Pos2::new(middle, plot.center().y), Vec2::new(slot, plot.height() + 24.));
        let response = ui.interact(column, ui.id().with(("hour", i)), egui::Sense::hover());
        let high = ((value / most) as f32 * plot.height()).max(2.);
        let half = (slot * 0.5 - 1.).min(7.);
        let bar = Rect::from_min_max(Pos2::new(middle - half, plot.bottom() - high), Pos2::new(middle + half, plot.bottom()));
        let round = 4f32.min(high).min(half) as u8;
        ui.painter().rect_filled(bar, egui::CornerRadius { nw: round, ne: round, sw: 0, se: 0 }, ink.gamma_multiply(if peak == Some(i) || response.hovered() { 1. } else { 0.5 }));
        if i % 6 == 0 { ui.painter().text(Pos2::new(middle, plot.bottom() + 9.), Align2::CENTER_TOP, ["12 am", "6 am", "12 pm", "6 pm"][i / 6], font(Type::Caption), ink.gamma_multiply(0.85)); }
        let words = format!("Between {}: {}", hours(i), stats::time(*value));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, words.clone()));
        if response.hovered() { response.tip(words); }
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
fn chart(ui: &mut egui::Ui, r: Rect, shown: &Shown, now: (i32, u32, u32), live: bool, accent: Color32) {
    let (all, period) = (&shown.all, shown.period);
    let values: &[f64] = if period.month == 0 { &all.months } else { &all.days };
    card(ui, r);
    let p = ui.painter();
    p.text(r.min + Vec2::new(18., 16.), Align2::LEFT_TOP, if period.month == 0 { "By month" } else { "By day" }, font(Type::BodyStrong), color::TEXT);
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
