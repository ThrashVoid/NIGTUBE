//! Lyric cards over Now Playing: which lines, which design, and out as a picture or a film.
use crate::buttons::{self, Kind, Tip};
use crate::cards::{self, Art, Card, Design, Form, Ground, Inks, Song};
use crate::hold::Hold;
use crate::icons::{self, Icon};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::{lyrics::{self, Line}, palette::Palette, presentation, studio::Studio, video, SkewPlay};
use eframe::egui::{self, Align2, Color32, Key, Modifiers, Pos2, Rect, Vec2};
use std::{ops::Range, path::PathBuf, sync::{mpsc, Arc, Mutex}, time::{Duration, Instant}};

/// As many lines as a card still shows well.
const MOST: usize = 4;
const PACE: u32 = 30;
/// How wide the choices beside the card are.
const SIDE: f32 = 340.;

/// The cards of one song, which stay that song's when the next one begins.
struct Open {
    song: Arc<Song>,
    /// Its cover is on the way.
    loading: bool,
    lines: Vec<Line>,
    /// When the line after each begins, for its words' pace.
    next: Vec<Option<f64>>,
    synced: bool,
    chosen: Range<usize>,
    /// The words that are chosen, and how long their film is.
    words: (Range<usize>, Arc<Vec<cards::Word>>, f32),
    film: bool,
    clock: f32,
    art: Option<Art>,
    /// The list goes to the line that is sung once.
    scroll: bool,
    note: Option<Note>,
}
enum Note { Saved(PathBuf), Copied, Failed(String) }
enum News { Song(Box<Song>), Saved(Result<PathBuf, String>) }
/// A film on its way. Its pictures are drawn between those of the window.
struct Saving { studio: Studio, art: Art, card: Card, next: u32, held: Option<Vec<u8>>, to: Option<mpsc::SyncSender<Vec<u8>>> }
impl Saving { fn all(&self) -> u32 { (self.card.length * PACE as f32).round() as u32 } }

pub(crate) struct State {
    design: Design,
    form: Form,
    signed: bool,
    tint: usize,
    open: Option<Open>,
    saving: Option<Saving>,
    ground: Arc<Mutex<Option<Ground>>>,
    news: (mpsc::Sender<News>, mpsc::Receiver<News>),
}
impl State {
    pub fn load(preferences: &serde_json::Value) -> Self {
        let p = &preferences["card"];
        Self { design: p["design"].as_str().and_then(Design::from_key).unwrap_or(Design::Poster), form: p["form"].as_str().and_then(Form::from_key).unwrap_or(Form::Story), signed: p["signed"].as_bool().unwrap_or(true), tint: 0, open: None, saving: None, ground: Default::default(), news: mpsc::channel() }
    }
    pub fn save(&self) -> serde_json::Value { serde_json::json!({"design": self.design.key(), "form": self.form.key(), "signed": self.signed}) }
    /// It lies over the whole window, and has the keyboard.
    pub fn covers_window(&self) -> bool { self.open.is_some() }
    pub fn destroy(&mut self, gl: &eframe::glow::Context) { self.saving = None; if let Some(g) = self.ground.hold().take() { g.destroy(gl); } }
}

/// What is chosen after a click on line `i`: a line beside the chosen ones joins them, one at
/// their end leaves them, and any other is chosen alone.
fn pick(now: &Range<usize>, i: usize) -> Range<usize> {
    if now.contains(&i) {
        if now.len() > 1 && i == now.start { return i + 1..now.end; }
        if now.len() > 1 && i + 1 == now.end { return now.start..i; }
    } else if now.len() < MOST {
        if i + 1 == now.start { return i..now.end; }
        if i == now.end { return now.start..i + 1; }
    }
    i..i + 1
}
/// A file in the person's own pictures or videos that isn't there yet.
fn place(title: &str, kind: &str) -> PathBuf {
    let title: String = title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let name = format!("{} lyrics", title.trim_end_matches(['.', ' ']));
    let folder = if kind == "png" { dirs::picture_dir() } else { dirs::video_dir() }.or_else(dirs::home_dir).unwrap_or_else(crate::native::data_dir).join("SkewPlay");
    (1..).map(|n| folder.join(if n == 1 { format!("{}.{kind}", name.trim()) } else { format!("{} ({n}).{kind}", name.trim()) })).find(|p| !p.exists()).unwrap_or_default()
}

impl SkewPlay {
    /// Whether this song has words to make a card of.
    pub(crate) fn has_card(&self) -> bool { self.snapshot.current.is_some() && !self.lyrics_loading && self.lyrics.as_ref().is_some_and(|l| !l.instrumental && l.shown_lines().iter().any(|l| !l.trim().is_empty())) }
    /// Opens with the line that is sung, or was last.
    pub(crate) fn open_cards(&mut self, ctx: &egui::Context) {
        let Some(track) = self.snapshot.current.clone().filter(|_| self.has_card()) else { return };
        let Some(lyrics) = &self.lyrics else { return };
        let all: Vec<Line> = if lyrics.synced { lyrics.lines.clone() } else { lyrics.plain.lines().map(|l| Line { text: l.into(), ..Default::default() }).collect() };
        let synced = lyrics.synced;
        let sung = if synced { lyrics::active_index(&all, self.lyrics_time()) } else { None }.unwrap_or(0);
        // Pauses are no words.
        let kept: Vec<usize> = (0..all.len()).filter(|i| all[*i].text.chars().any(char::is_alphanumeric)).collect();
        if kept.is_empty() { return; }
        let now = kept.iter().rposition(|i| *i <= sung).unwrap_or(0);
        let next = kept.iter().map(|i| all.get(i + 1).map(|l| l.time).filter(|_| synced)).collect();
        let lines = kept.iter().map(|i| all[*i].clone()).collect();
        let (title, _) = lyrics::clean(&track);
        let artist = presentation::artist(&track);
        let uri = Self::cover_url(&track, 768.);
        let id = track.id;
        let song = move |palette, cover, small| Song { id: id.clone(), title: title.clone(), artist: artist.clone(), palette, cover, small };
        let first = Arc::new(song(Palette { primary: self.accent, secondary: self.secondary, third: self.third }, None, None));
        self.cards.tint = 0;
        self.cards.open = Some(Open { song: first, loading: !uri.is_empty(), lines, next, synced, chosen: now..now + 1, words: (0..0, Default::default(), 0.), film: false, clock: 0., art: None, scroll: true, note: None });
        if uri.is_empty() { return; }
        let (to, ctx, known) = (self.cards.news.0.clone(), ctx.clone(), Palette { primary: self.accent, secondary: self.secondary, third: self.third });
        std::thread::spawn(move || {
            let image = crate::cover_loader::load(&uri).and_then(|c| image::RgbaImage::from_raw(c.size[0] as u32, c.size[1] as u32, c.pixels.iter().flat_map(|p| p.to_array()).collect()).map(image::DynamicImage::ImageRgba8));
            let made = match image {
                Some(image) => {
                    let small = image.thumbnail(256, 256).to_rgba8();
                    let small = egui::ColorImage::from_rgba_unmultiplied([small.width() as usize, small.height() as usize], &small);
                    song(Palette::from_image(&image), Some(Arc::new(crate::living::Picture::new(uri, image))), Some(small))
                }
                None => song(known, None, None),
            };
            let _ = to.send(News::Song(Box::new(made)));
            ctx.request_repaint();
        });
    }
    /// Takes in what threads made, goes on with a film and shows the cards. Every frame.
    pub(crate) fn cards_frame(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        while let Ok(news) = self.cards.news.1.try_recv() {
            match news {
                News::Song(song) => if let Some(open) = self.cards.open.as_mut().filter(|o| o.song.id == song.id) { open.song = Arc::new(*song); open.art = None; open.loading = false; },
                News::Saved(result) => {
                    self.cards.saving = None;
                    if self.preview_fixture.as_ref().is_some_and(|f| f["card"]["save"].is_string()) { println!("Card: {result:?}"); ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                    match &mut self.cards.open {
                        Some(open) => open.note = Some(match result { Ok(path) => Note::Saved(path), Err(why) => Note::Failed(why) }),
                        None => self.show_notice(&match &result { Ok(path) => format!("Saved to {}", path.display()), Err(e) => e.clone() }, None),
                    }
                }
            }
        }
        self.preview_card(ctx, frame);
        self.cards_view(ctx, frame);
        self.card_film_on(ctx);
        // The graphics card's memory goes back with the last card.
        if self.cards.open.is_none() && self.cards.saving.is_none() { if let (Some(g), Some(gl)) = (self.cards.ground.hold().take(), frame.gl()) { g.destroy(gl); } }
    }
    /// The card as it is chosen now.
    fn card(&self, open: &Open) -> Card {
        let s = &self.cards;
        Card { design: s.design, form: s.form, tint: s.tint, signed: s.signed, words: open.words.1.clone(), lines: open.words.0.len(), length: open.words.2, song: open.song.clone() }
    }

    /// Draws a card's picture away from the window.
    fn card_pixels(&self, frame: &eframe::Frame, card: &Card) -> Result<Vec<u8>, String> {
        let gl = frame.gl().ok_or("The picture needs OpenGL")?;
        let [w, h] = card.form.size();
        let mut studio = Studio::new(gl, [w, h], w.min(h) as f32 / 360., self.look)?;
        let art = Art::new(&studio.ctx, &card.song, self.cards.ground.clone());
        // Small covers are there from the second picture on.
        for _ in 0..2 { studio.draw(1., |p, r| cards::paint(p, r, card, &art, cards::PICTURE, 0.)); }
        let mut rgba = studio.pixels();
        for p in rgba.chunks_exact_mut(4) { p[3] = 255; }
        Ok(rgba)
    }
    fn save_card(&mut self, ctx: &egui::Context, frame: &eframe::Frame, card: &Card, path: PathBuf) {
        let drawn = self.card_pixels(frame, card);
        let (news, ctx, [w, h]) = (self.cards.news.0.clone(), ctx.clone(), card.form.size());
        std::thread::spawn(move || {
            let why = |e: &dyn std::fmt::Display| format!("Couldn't save the picture: {e}");
            let result = drawn.and_then(|rgba| {
                if let Some(folder) = path.parent() { std::fs::create_dir_all(folder).map_err(|e| why(&e))?; }
                image::save_buffer(&path, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| why(&e))?;
                Ok(path)
            });
            let _ = news.send(News::Saved(result));
            ctx.request_repaint();
        });
    }
    fn save_card_film(&mut self, ctx: &egui::Context, frame: &eframe::Frame, card: &Card, path: PathBuf) -> Result<(), String> {
        let size = card.form.size();
        let studio = Studio::new(frame.gl().ok_or("The video needs OpenGL")?, size, size[0].min(size[1]) as f32 / 360., self.look)?;
        let (to, pictures) = mpsc::sync_channel::<Vec<u8>>(3);
        let saving = Saving { art: Art::new(&studio.ctx, &card.song, self.cards.ground.clone()), studio, card: card.clone(), next: 0, held: None, to: Some(to) };
        let (all, news, ctx) = (saving.all(), self.cards.news.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = (|| {
                // Without sound: a song's recording isn't ours to hand on.
                let mut film = video::Film::create(&path, video::Shape { size, pace: PACE }, Vec::new())?;
                let mut count = 0;
                for picture in pictures { film.picture(&picture)?; count += 1; }
                // Given up half-way: the film goes away by itself.
                if count < all { return Ok(None); }
                film.finish().map(|()| Some(path))
            })();
            if let Some(result) = result.transpose() { let _ = news.send(News::Saved(result)); ctx.request_repaint(); }
        });
        self.cards.saving = Some(saving);
        Ok(())
    }
    /// Draws the next pictures of the film, as many as fit beside the window's own.
    fn card_film_on(&mut self, ctx: &egui::Context) {
        let Some(saving) = &mut self.cards.saving else { return };
        ctx.request_repaint();
        let all = saving.all();
        let Some(to) = &saving.to else { return };
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(12) {
            if saving.held.is_none() {
                // Nothing follows the last one: the maker finishes the film.
                if saving.next >= all { saving.to = None; return; }
                let time = saving.next as f32 / PACE as f32;
                let (card, art) = (&saving.card, &saving.art);
                if saving.next == 0 { saving.studio.draw(0., |p, r| cards::paint(p, r, card, art, 0., 0.)); }
                saving.studio.draw(time as f64, |p, r| cards::paint(p, r, card, art, time, 0.));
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

    fn cards_view(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(mut open) = self.cards.open.take() else { return };
        if open.words.0 != open.chosen {
            let (words, long) = cards::time(&open.lines[open.chosen.clone()], open.next[open.chosen.end - 1], open.synced);
            open.words = (open.chosen.clone(), Arc::new(words), long);
            open.clock = 0.;
        }
        let (mut stay, mut copy, mut save, mut stop) = (true, false, false, false);
        let before = (self.cards.design, self.cards.form, self.cards.signed);
        let was = (open.chosen.clone(), self.cards.design, self.cards.form, self.cards.tint, open.film);
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Escape) { stay = false; }
            if i.consume_key(Modifiers::COMMAND, Key::S) { save = true; }
            if i.events.iter().any(|e| matches!(e, egui::Event::Copy)) { copy = true; }
            let step = i.consume_key(Modifiers::NONE, Key::ArrowDown) as i32 - i.consume_key(Modifiers::NONE, Key::ArrowUp) as i32;
            if step != 0 { let at = (open.chosen.start as i32 + step).clamp(0, open.lines.len() as i32 - open.chosen.len() as i32) as usize; open.chosen = at..at + open.chosen.len(); open.scroll = true; }
            let step = i.consume_key(Modifiers::NONE, Key::ArrowRight) as usize + (Design::ALL.len() - 1) * i.consume_key(Modifiers::NONE, Key::ArrowLeft) as usize;
            if step > 0 { let at = Design::ALL.iter().position(|d| *d == self.cards.design).unwrap_or(0); self.cards.design = Design::ALL[(at + step) % Design::ALL.len()]; }
            if i.consume_key(Modifiers::NONE, Key::Space) { open.film = !open.film; }
        });
        if open.film { open.clock += ctx.input(|i| i.stable_dt).min(0.1); if open.clock > open.words.2 { open.clock = 0.; } ctx.request_repaint(); }
        if let Some(at) = self.preview_fixture.as_ref().and_then(|f| f["card"]["at"].as_f64()) { open.film = true; open.clock = at as f32; }
        let card = self.card(&open);
        let screen = ctx.content_rect();
        let inks = Inks::of(&card.song.palette, card.tint, card.design);
        // The window takes a little of the card's colour, deep enough that everything can be read.
        let tone = theme::mix(if matches!(card.design, Design::Poster | Design::Record) { inks.back } else { inks.pop }, Color32::from_rgb(13, 12, 15), 0.88);
        egui::Area::new(egui::Id::new("lyric-cards")).order(egui::Order::Foreground).fixed_pos(screen.min).sense(egui::Sense::click()).show(ctx, |ui| {
            ui.set_min_size(screen.size());
            let eased = |n: usize, v: u8| ctx.animate_value_with_time(ui.id().with(("back", n)), v as f32, 0.4) as u8;
            ui.painter().rect_filled(screen, 0., Color32::from_rgb(eased(0, tone.r()), eased(1, tone.g()), eased(2, tone.b())));
            if open.art.is_none() { open.art = Some(Art::new(ctx, &open.song, self.cards.ground.clone())); }
            let Some(art) = &open.art else { return };
            let t = if open.film { open.clock } else { cards::PICTURE };
            let side = Rect::from_min_max(Pos2::new(screen.right() - SIDE - 28., screen.top() + 22.), Pos2::new(screen.right() - 28., screen.bottom() - 24.));
            let left = Rect::from_min_max(Pos2::new(screen.left() + 28., screen.top() + 28.), Pos2::new(side.left() - 32., screen.bottom() - 24.));

            // The designs, each as this very card, under the card itself.
            let small = (left.height() * 0.13).clamp(60., 92.);
            let names = 20.;
            let strip = Rect::from_min_max(Pos2::new(left.left(), left.bottom() - small - names), left.max);
            let gap = 14.;
            let thumb = Vec2::new((small * 0.8).min((strip.width() - gap * 5.) / 6.), small);
            let start = strip.center().x - (thumb.x * 6. + gap * 5.) * 0.5;
            for (n, design) in Design::ALL.into_iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(start + n as f32 * (thumb.x + gap), strip.top()), thumb);
                let response = ui.interact(r.expand2(Vec2::new(gap * 0.5, 0.)).with_max_y(strip.bottom()), ui.id().with(("design", n)), egui::Sense::click());
                let on = ctx.animate_bool_with_time(response.id.with("on"), design == self.cards.design, 0.15);
                let over = ctx.animate_bool_with_time(response.id.with("over"), response.hovered(), 0.12);
                let r = r.translate(Vec2::new(0., -3. * over.max(on)));
                if !open.loading { cards::paint(ui.painter(), r, &Card { design, form: Form::Post, signed: false, ..card.clone() }, art, cards::PICTURE, 7.); } else { buttons::skeleton(ui.painter(), r, 7., ui.input(|i| i.time), true); }
                if on > 0. { ui.painter().rect_stroke(r.expand(3.), 10., egui::Stroke::new(2_f32, color::TEXT.gamma_multiply(on)), egui::StrokeKind::Outside); }
                ui.painter().text(Pos2::new(r.center().x, strip.bottom() + 2.), Align2::CENTER_BOTTOM, design.name(), font(Type::Caption), icons::lerp(color::TEXT_3, color::TEXT, on.max(over)));
                buttons::focus_ring(ui, &response, r.expand(3.), 10.);
                response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, design == self.cards.design, design.name()));
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.cards.design = design; }
            }

            let [w, h] = card.form.size().map(|v| v as f32);
            let room = Rect::from_min_max(left.min, Pos2::new(left.right(), strip.top() - 30.));
            let scale = (room.width() / w).min(room.height() / h);
            let stage = Rect::from_center_size(room.center(), Vec2::new((w * scale).round(), (h * scale).round()));
            let stage = Rect::from_min_size(stage.min.round(), stage.size());
            theme::art_shadow(ui.painter(), stage, radius::L, 40.);
            if open.loading { buttons::skeleton(ui.painter(), stage, radius::L, ui.input(|i| i.time), true); } else { cards::paint(ui.painter(), stage, &card, art, t, radius::L); }
            if open.film && !open.loading {
                let line = Rect::from_min_size(Pos2::new(stage.left(), stage.bottom() + 9.), Vec2::new(stage.width(), 3.));
                ui.painter().rect_filled(line, 1.5, Color32::from_white_alpha(36));
                ui.painter().rect_filled(line.with_max_x(line.left() + line.width() * (open.clock / open.words.2).clamp(0., 1.)), 1.5, color::TEXT);
            }

            // The choices beside it: what is done with the card stays at the foot.
            let mut head = ui.new_child(egui::UiBuilder::new().id_salt("card-head").max_rect(Rect::from_min_size(side.min, Vec2::new(SIDE, size::HIT_L))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            if icons::sized(&mut head, Icon::Close, "Close (Esc)", false, size::HIT_L, size::ICON).clicked() { stay = false; }
            theme::paint_line(ui.painter(), Pos2::new(side.left(), side.top() + size::HIT_L * 0.5), Align2::LEFT_CENTER, "Lyric card", font(Type::Title), color::TEXT, SIDE - 60.);
            let foot_id = ui.id().with("foot-high");
            let foot_high: f32 = ctx.data(|d| d.get_temp(foot_id)).unwrap_or(150.);
            let foot = Rect::from_min_max(Pos2::new(side.left(), side.bottom() - foot_high), side.max);
            let looks_high = 168.;
            let list = Rect::from_min_max(Pos2::new(side.left(), side.top() + size::HIT_L + 12.), Pos2::new(side.right(), foot.top() - looks_high - 2. * space::L));
            self.card_lines(ui, list, &mut open);
            let mut looks = ui.new_child(egui::UiBuilder::new().id_salt("card-looks").max_rect(Rect::from_min_size(Pos2::new(side.left(), list.bottom() + space::L), Vec2::new(SIDE, looks_high))).layout(egui::Layout::top_down(egui::Align::Min)));
            looks.spacing_mut().item_spacing = Vec2::splat(space::S);
            looks.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                for form in Form::ALL { if form_button(ui, form, form == self.cards.form) { self.cards.form = form; } }
            });
            looks.add_space(space::XS);
            looks.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::M;
                // A still has the cover's own colours.
                if card.design == Design::Film { ui.allocate_ui_with_layout(Vec2::new(SIDE, 34.), egui::Layout::left_to_right(egui::Align::Center), |ui| ui.label(text("In the cover's own colours", Type::Caption))); return; }
                for tint in 0..cards::TINTS {
                    let inks = Inks::of(&card.song.palette, tint, card.design);
                    let (r, response) = ui.allocate_exact_size(Vec2::splat(34.), egui::Sense::click());
                    let on = ctx.animate_bool_with_time(response.id.with("on"), tint == self.cards.tint, 0.15);
                    let (c, round) = (r.center(), 12.);
                    let paper = matches!(card.design, Design::Print | Design::Page);
                    ui.painter().circle_filled(c, round, if paper { inks.ink } else { inks.back });
                    ui.painter().circle_stroke(c, round, egui::Stroke::new(1_f32, Color32::from_white_alpha(70)));
                    if paper { ui.painter().circle_filled(c - Vec2::new(3.2, 0.), 4.6, inks.pop); ui.painter().circle_filled(c + Vec2::new(3.2, 0.), 4.6, inks.back); } else { ui.painter().circle_filled(c, 5., inks.pop); }
                    if on > 0. { ui.painter().circle_stroke(c, round + 3.5, egui::Stroke::new(2_f32, color::TEXT.gamma_multiply(on))); }
                    buttons::focus_ring(ui, &response, r, 17.);
                    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, tint == self.cards.tint, format!("Colours {}", tint + 1)));
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.cards.tint = tint; }
                }
            });
            looks.add_space(space::XS);
            buttons::switch(&mut looks, &mut self.cards.signed, "SkewPlay's name on the card");

            let mut foot_ui = ui.new_child(egui::UiBuilder::new().id_salt("card-foot").max_rect(foot).layout(egui::Layout::top_down(egui::Align::Min)));
            let ui = &mut foot_ui;
            ui.spacing_mut().item_spacing = Vec2::splat(space::S);
            let tall = Vec2::new(0., size::HIT_L);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                if buttons::chip(ui, "Picture", !open.film).clicked() { open.film = false; }
                if buttons::chip(ui, "Video", open.film).clicked() && !open.film { open.film = true; open.clock = 0.; }
            });
            let words = if open.film {
                let begins = open.lines[open.chosen.start].time.max(0.) as u32;
                if open.synced { format!("{:.0} seconds, no sound. Where you share it, add this song from {}:{:02}.", open.words.2, begins / 60, begins % 60) } else { format!("{:.0} seconds, no sound. Add the song where you share it.", open.words.2) }
            } else { let [w, h] = card.form.size(); format!("{w} × {h} pixels") };
            ui.add(egui::Label::new(text(words, Type::Caption)).wrap());
            ui.add_space(space::XS);
            match &self.cards.saving {
                Some(saving) => { ui.horizontal(|ui| {
                    ui.label(text(if saving.to.is_none() { "Finishing the video…".to_owned() } else { format!("Making the video… {:.0}%", saving.next as f32 / saving.all() as f32 * 100.) }, Type::BodyStrong));
                    if buttons::pill(ui, None, "Stop", Kind::Ghost, tall).clicked() { stop = true; }
                }); }
                None => { ui.add_enabled_ui(!open.loading, |ui| ui.horizontal(|ui| {
                    if buttons::pill(ui, Some(Icon::Download), if open.film { "Save video" } else { "Save picture" }, Kind::Primary, tall).tip("Ctrl S").clicked() { save = true; }
                    if !open.film && buttons::pill(ui, None, "Copy", Kind::Secondary, tall).tip("Copies the picture, to paste it into a chat (Ctrl C)").clicked() { copy = true; }
                })); }
            }
            match &open.note {
                Some(Note::Saved(path)) => { ui.horizontal(|ui| {
                    if buttons::pill(ui, Some(Icon::Folder), "Show in folder", Kind::Ghost, tall).clicked() { crate::native::reveal(path.to_string_lossy().into()); }
                    ui.add(egui::Label::new(text(format!("Saved as {}", path.file_name().unwrap_or_default().to_string_lossy()), Type::Caption)).truncate());
                }); }
                Some(Note::Copied) => { ui.label(text("Copied. Paste it where you like.", Type::Caption)); }
                Some(Note::Failed(why)) => { ui.add(egui::Label::new(text(why, Type::Caption).color(color::DANGER)).wrap()); }
                None => {}
            }
            let now = ui.min_rect().height();
            if (now - foot_high).abs() > 0.5 { ctx.data_mut(|d| d.insert_temp(foot_id, now)); ctx.request_repaint(); }
        });
        // What was saved was another card.
        if was != (open.chosen.clone(), self.cards.design, self.cards.form, self.cards.tint, open.film) { open.note = None; ctx.request_repaint(); }
        if before != (self.cards.design, self.cards.form, self.cards.signed) { self.save_preferences(); }
        if stop { self.cards.saving = None; }
        if save && !open.loading && self.cards.saving.is_none() {
            open.note = None;
            let title = open.song.title.clone();
            if !open.film { self.save_card(ctx, frame, &card, place(&title, "png")); }
            else if let Err(why) = self.save_card_film(ctx, frame, &card, place(&title, "mp4")) { open.note = Some(Note::Failed(why)); }
        }
        if copy && !open.film && !open.loading {
            open.note = Some(match self.card_pixels(frame, &card) {
                Ok(rgba) => { let [w, h] = card.form.size(); ctx.copy_image(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba)); Note::Copied }
                Err(why) => Note::Failed(why),
            });
        }
        if stay { self.cards.open = Some(open); }
    }

    /// The song's lines, to choose a few that follow each other.
    fn card_lines(&mut self, ui: &mut egui::Ui, place: Rect, open: &mut Open) {
        const ROW: f32 = 34.;
        ui.painter().rect_filled(place, radius::L, Color32::from_white_alpha(10));
        let inner = place.shrink(6.);
        let mut list = ui.new_child(egui::UiBuilder::new().id_salt("card-lines").max_rect(inner));
        list.set_clip_rect(inner.intersect(ui.clip_rect()));
        list.spacing_mut().item_spacing.y = 0.;
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if std::mem::take(&mut open.scroll) { scroll = scroll.vertical_scroll_offset((open.chosen.start as f32 * ROW - inner.height() * 0.5 + ROW).max(0.)); }
        let mut clicked = None;
        scroll.show_rows(&mut list, ROW, open.lines.len(), |ui, rows| {
            for i in rows {
                let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), egui::Sense::click());
                let chosen = open.chosen.contains(&i);
                if chosen {
                    // Lines that are chosen together are one block.
                    let (first, last) = ((i == open.chosen.start) as u8 * 9, (i + 1 == open.chosen.end) as u8 * 9);
                    ui.painter().rect_filled(r, egui::CornerRadius { nw: first, ne: first, sw: last, se: last }, Color32::from_white_alpha(34));
                } else if response.hovered() { ui.painter().rect_filled(r, 9., Color32::from_white_alpha(14)); }
                theme::paint_line(ui.painter(), Pos2::new(r.left() + 11., r.center().y), Align2::LEFT_CENTER, &open.lines[i].text, font(if chosen { Type::BodyStrong } else { Type::Body }), if chosen { color::TEXT } else { color::TEXT_2 }, r.width() - 22.);
                buttons::focus_ring(ui, &response, r, 9.);
                response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, chosen, &open.lines[i].text));
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { clicked = Some(i); }
            }
        });
        if let Some(i) = clicked { open.chosen = pick(&open.chosen, i); }
    }

    /// Its button among the lyrics' tools.
    pub(crate) fn cards_button(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        if self.has_card() && icons::button(ui, Icon::Card, "Make a lyric card (C)").clicked() { self.open_cards(ctx); }
    }

    /// Previews: "card" in the fixture opens it, {"design", "form", "tint", "lines": [from, to],
    /// "at": seconds of its film, "save": a file to make instead of a picture of the window}.
    fn preview_card(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(wanted) = self.preview_fixture.as_ref().map(|f| f["card"].clone()).filter(|c| c.is_object()) else { return };
        if self.cards.open.is_none() {
            if let Some(d) = wanted["design"].as_str().and_then(Design::from_key) { self.cards.design = d; }
            if let Some(f) = wanted["form"].as_str().and_then(Form::from_key) { self.cards.form = f; }
            self.open_cards(ctx);
            self.cards.tint = wanted["tint"].as_u64().unwrap_or(0) as usize % cards::TINTS;
            if let Some(open) = &mut self.cards.open { if let (Some(a), Some(b)) = (wanted["lines"][0].as_u64(), wanted["lines"][1].as_u64()) { open.chosen = (a as usize).min(open.lines.len() - 1)..(b as usize).min(open.lines.len()); } }
        }
        let Some(path) = wanted["save"].as_str().map(PathBuf::from) else {
            // The picture of the window waits for the cover.
            let (loading, id) = (self.cards.open.as_ref().is_some_and(|o| o.loading), egui::Id::new("card-waits"));
            if loading { self.preview_requested = true; ctx.data_mut(|d| d.insert_temp(id, true)); ctx.request_repaint(); } else if ctx.data_mut(|d| d.remove_temp::<bool>(id)).is_some() { self.preview_requested = false; ctx.request_repaint(); }
            return;
        };
        self.preview_requested = true;
        ctx.request_repaint();
        let Some(open) = self.cards.open.as_ref().filter(|o| !o.loading && !o.words.1.is_empty()) else { return };
        if self.cards.saving.is_some() || ctx.data(|d| d.get_temp::<bool>(egui::Id::new("card-made")).is_some()) { return; }
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("card-made"), true));
        let card = self.card(open);
        if path.extension().is_some_and(|e| e == "png") { self.save_card(ctx, frame, &card, path); } else if let Err(why) = self.save_card_film(ctx, frame, &card, path) { println!("Card: {why}"); }
    }
}

/// A shape to choose, drawn as it is over its name.
fn form_button(ui: &mut egui::Ui, form: Form, on: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::new((SIDE - 18.) / 4., 64.), egui::Sense::click());
    let t = ui.ctx().animate_bool_with_time(response.id.with("on"), on, 0.15);
    let over = ui.ctx().animate_bool_with_time(response.id.with("over"), response.hovered(), 0.12);
    ui.painter().rect_filled(r, radius::M, Color32::from_white_alpha((10. + 12. * over + 24. * t) as u8));
    let [w, h] = form.size().map(|v| v as f32);
    let k = 24. / w.max(h);
    let tone = icons::lerp(color::TEXT_3, color::TEXT, t.max(over));
    ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(r.center().x, r.top() + 23.), Vec2::new(w, h) * k), 2.5, egui::Stroke::new(1.6_f32, tone), egui::StrokeKind::Inside);
    ui.painter().text(Pos2::new(r.center().x, r.bottom() - 8.), Align2::CENTER_BOTTOM, form.name(), font(Type::Caption), tone);
    buttons::focus_ring(ui, &response, r, radius::M);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, form.name()));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_join_and_leave() {
        assert_eq!(pick(&(4..5), 5), 4..6);
        assert_eq!(pick(&(4..6), 3), 3..6);
        assert_eq!(pick(&(3..6), 3), 4..6);
        assert_eq!(pick(&(3..6), 5), 3..5);
        // One in the middle, one far away and one too many are chosen alone.
        assert_eq!(pick(&(3..6), 4), 4..5);
        assert_eq!(pick(&(3..6), 20), 20..21);
        assert_eq!(pick(&(3..7), 7), 7..8);
        assert_eq!(pick(&(4..5), 4), 4..5);
    }
    #[test]
    fn files_get_names_that_windows_takes() {
        assert_eq!(place("AC/DC: \"Live\"?", "png").file_name().unwrap(), "AC DC Live lyrics.png");
        assert_eq!(place("...", "mp4").file_name().unwrap(), "lyrics.mp4");
    }
}
