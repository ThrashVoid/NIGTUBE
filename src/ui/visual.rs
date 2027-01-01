//! The visualizer in Now Playing: it has the stage while a song has no words, or when it is asked
//! for, and moves with what is heard.
use crate::buttons::{self, Tip};
use crate::icons::{self, Icon};
use crate::spectrum::{self, Watcher};
use crate::theme::space;
use crate::visual::{Engine, Frame, Look};
use crate::{hold::Hold, SkewPlay};
use eframe::egui::{self, Rect};
use std::sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex};

pub(crate) struct State {
    /// `None` leaves it to the song.
    look: Option<Look>,
    /// Songs without words get it by themselves.
    auto: bool,
    /// Turned on or off by hand, for the song with this id.
    asked: Option<(String, bool)>,
    watcher: Option<Box<Watcher>>,
    time: f32,
    /// How fast it moves, which eases to nothing when the song is paused.
    speed: f32,
    /// How much of the stage it has, 0 to 1.
    pub shown: f32,
    /// A share of the pixels, less on a computer that can't keep up, and for how long it couldn't.
    quality: f32,
    late: f32,
    engine: Arc<Mutex<Option<Engine>>>,
    /// When it was last in sight.
    seen: Option<std::time::Instant>,
    /// This computer's graphics can't draw it.
    failed: Arc<AtomicBool>,
}
impl State {
    pub fn load(preferences: &serde_json::Value) -> Self {
        Self { look: preferences["visual"].as_str().and_then(Look::from_key), auto: preferences["visualAuto"].as_bool().unwrap_or(true), asked: None, watcher: None, time: 20., speed: 1., shown: 0., quality: 1., late: 0., engine: Default::default(), seen: None, failed: Default::default() }
    }
    pub fn save(&self) -> (&'static str, bool) { (self.look.map_or("match", Look::key), self.auto) }
    pub fn destroy(&mut self, gl: &eframe::glow::Context) { if let Some(engine) = self.engine.hold().take() { engine.destroy(gl); } }
}

impl SkewPlay {
    /// The song that plays is known to have no words to show.
    fn wordless(&self) -> bool {
        !self.lyrics_loading && (!self.lyrics_error.is_empty() || self.lyrics.as_ref().is_some_and(|l| l.instrumental || l.lines.is_empty() && l.plain.trim().is_empty()))
    }
    /// Whether the visualizer should have the stage.
    pub(crate) fn visual_wanted(&self, ctx: &egui::Context) -> bool {
        let Some(track) = &self.snapshot.current else { return false };
        if !self.on_stage(ctx) || self.visual.failed.load(Relaxed) { return false; }
        match &self.visual.asked { Some((id, on)) if *id == track.id => *on, _ => self.visual.auto && self.wordless() }
    }
    /// Turns it on or off for the song that plays.
    pub(crate) fn toggle_visual(&mut self, ctx: &egui::Context) {
        let on = !self.visual_wanted(ctx);
        if let Some(track) = &self.snapshot.current { self.visual.asked = Some((track.id.clone(), on)); }
        if on && self.visual.failed.load(Relaxed) { self.show_notice("This computer's graphics can't draw the visualizer", None); }
    }
    /// Works out how much of the stage it has now. Its part of the lyrics is the rest.
    pub(crate) fn visual_step(&mut self, ctx: &egui::Context) -> f32 {
        let wanted = self.visual_wanted(ctx);
        let t = ctx.animate_bool_with_time(egui::Id::new("visual-shown"), wanted, if self.live { 0.7 } else { 0. });
        self.visual.shown = t * t * (3. - 2. * t);
        if self.visual.shown <= 0. { self.visual_rest(); }
        self.visual.shown
    }
    /// Nothing of it is in sight, so it doesn't listen.
    pub(crate) fn visual_rest(&mut self) {
        if self.visual.watcher.take().is_some() { spectrum::watch(false); self.visual.quality = 1.; self.visual.late = 0.; }
        self.visual.shown = 0.;
    }
    /// Gives the graphics card's memory back a while after it was last in sight. Every frame.
    pub(crate) fn visual_free(&mut self, frame: &eframe::Frame) {
        if self.visual.seen.is_none_or(|t| t.elapsed().as_secs() < 20) { return; }
        self.visual.seen = None;
        if let Some(gl) = frame.gl() { self.visual.destroy(gl); }
    }
    pub(crate) fn visual_view(&mut self, ctx: &egui::Context, screen: Rect) {
        let Some(track) = self.snapshot.current.clone() else { return };
        self.want_picture(ctx, &track);
        let dt = ctx.input(|i| i.stable_dt).clamp(0.0001, 0.1);
        let playing = self.snapshot.playing;
        let sample = self.preview_fixture.as_ref().and_then(|f| f["visual_at"].as_f64());
        let v = &mut self.visual;
        v.seen = Some(std::time::Instant::now());
        if let Some(at) = sample {
            if v.watcher.is_none() { v.watcher = Some(Box::new(Watcher::sample(at as f32))); v.time = 20. + at as f32; }
        } else {
            let watcher = v.watcher.get_or_insert_with(|| { spectrum::watch(true); Default::default() });
            // Spotify's player keeps its sound to itself: then it only moves with the time.
            if self.snapshot.spotify { watcher.dream(dt, playing); } else { watcher.listen(dt, self.sound_delays.get(&self.snapshot.audio.active).copied().filter(|d| d.is_finite()).unwrap_or(0.) / 1000.); }
            v.speed += (if playing { 1. } else { 0. } - v.speed) * (1. - (-dt * 2.5).exp());
            if self.live { v.time += dt * v.speed * (0.75 + 0.9 * watcher.full); }
        }
        // Where the pictures come too slowly for a second, they get smaller.
        if self.live && playing && v.shown >= 1. && sample.is_none() {
            v.late = if dt > 1. / 42. { v.late + dt } else { (v.late - dt * 0.5).max(0.) };
            if v.late > 1. && v.quality > 0.3 { v.quality *= 0.7; v.late = 0.; }
        }
        let Some(w) = &v.watcher else { return };
        let living = &mut self.living;
        living.cover_step(dt, self.live);
        let third = self.third.unwrap_or_else(|| { let [r, g, b, _] = crate::theme::mix(crate::theme::accent_from(self.accent), crate::theme::accent_from(self.secondary), 0.5).to_array(); [r, g, b].map(|c| c as f32 / 255.) });
        let frame = Frame {
            look: v.look.unwrap_or_else(|| Look::of(&track.id)), time: v.time, rows: Arc::new(w.rows.clone()), head: w.head,
            now: living.now.clone().filter(|_| !track.image.is_empty()), before: living.before.clone(), mix: living.mix, colours: [self.accent, self.secondary, third],
            levels: [w.low, w.mid, w.high, w.full, w.beat], alpha: v.shown, quality: v.quality,
        };
        let still = !playing && v.speed < 0.01 && !w.moves() && living.mix >= 1. && v.shown >= 1.;
        let (engine, failed) = (v.engine.clone(), v.failed.clone());
        ctx.layer_painter(egui::LayerId::background()).add(egui::PaintCallback {
            rect: screen,
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
                let mut engine = engine.hold();
                let gl = painter.gl();
                let place = info.viewport_in_pixels();
                let drawn = match &mut *engine { Some(e) => e.paint(gl, &frame, [place.left_px, place.from_bottom_px, place.width_px, place.height_px]), None => match Engine::new(gl) { Ok(mut e) => { let r = e.paint(gl, &frame, [place.left_px, place.from_bottom_px, place.width_px, place.height_px]); *engine = Some(e); r } Err(e) => Err(e) } };
                if let Err(why) = drawn { if !failed.swap(true, Relaxed) { eprintln!("Visualizer unavailable: {why}"); } }
            })),
        });
        if self.live && !still { ctx.request_repaint(); }
    }

    /// Its button among the lyrics' tools.
    pub(crate) fn visual_button(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        if !self.on_stage(ctx) { return; }
        let on = self.visual_wanted(ctx);
        if icons::toggle(ui, Icon::Visual, if on { "Hide the visualizer (V)" } else { "Visualizer (V)" }, on).clicked() { self.toggle_visual(ctx); }
    }
    /// Its part of the lyrics settings.
    pub(crate) fn visual_menu(&mut self, ui: &mut egui::Ui) {
        buttons::menu_heading(ui, "Visualizer");
        let before = (self.visual.look, self.visual.auto);
        let choices: Vec<(Option<Look>, &str)> = std::iter::once((None, "Match the song")).chain(Look::ALL.map(|l| (Some(l), l.name()))).collect();
        ui.columns(3, |sides| for (side, choices) in sides.iter_mut().zip(choices.chunks(2)) {
            for &(look, name) in choices { if buttons::menu_choice(side, self.visual.look == look, name).clicked() { self.visual.look = look; } }
        });
        ui.horizontal(|ui| { ui.add_space(space::S); buttons::switch(ui, &mut self.visual.auto, "Show it for songs without lyrics") }).inner.tip("It moves with what you hear. Spotify keeps its sound to itself, so there it only drifts.");
        if before != (self.visual.look, self.visual.auto) { self.save_preferences(); }
    }
    /// Previews choose a look: "visual" in the fixture.
    pub(crate) fn preview_visual(&mut self, key: &str) {
        self.visual.look = Look::from_key(key);
        if let Some(track) = &self.snapshot.current { self.visual.asked = Some((track.id.clone(), true)); }
    }
}
