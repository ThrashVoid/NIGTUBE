//! Singing and practising along: the singer turned down, the song slower, one part of it over and
//! over. And the timers, which put its person to sleep and wake them.
use super::overlays::{dialog_frame, dialog_title};
use crate::buttons::{self, Kind, Tip};
use crate::icons::{self, Icon};
use crate::theme::{color, font, size, space, text, Type};
use crate::{alarm, lyrics, Sleep, SkewPlay};
use eframe::egui::{self, Color32, Vec2};
use std::time::{Duration, Instant};

/// The part of the song that is played over and over, and the song it belongs to.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Loop { pub id: String, pub from: Option<f64>, pub to: Option<f64> }
impl Loop {
    /// Where to go back to, once its end is reached. `before`: where the song was a moment ago, so
    /// that a jump to after the part, which its person made, is left alone.
    pub fn back(&self, before: f64, now: f64) -> Option<f64> {
        let (from, to) = (self.from?, self.to?);
        (now >= to && before < to + 0.3 && before >= from - 0.5).then_some(from)
    }
    fn set(&mut self, from: Option<f64>, to: Option<f64>) {
        if let Some(f) = from { self.from = Some(f); if self.to.is_some_and(|t| t < f + 0.5) { self.to = None; } }
        if let Some(t) = to { self.to = Some(t); if self.from.is_none_or(|f| f > t - 0.5) { self.from = Some(0.); } }
    }
}

impl SkewPlay {
    /// Whether SkewPlay makes the sound itself, and can change it: Spotify's and the online
    /// player keep it to themselves.
    pub(crate) fn own_sound(&self) -> bool {
        #[cfg(windows)]
        if crate::embedded::active() { return false; }
        !self.snapshot.spotify
    }
    /// Goes back to the start of the part, and looks at the alarm. Once a frame, and by the clock
    /// while there is no window.
    pub(crate) fn keep_time(&mut self, ctx: &egui::Context) {
        let id = self.snapshot.current.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        if self.looped.id != id { self.looped = Loop { id, ..Default::default() }; }
        let now = self.position();
        if self.snapshot.playing && !self.following() {
            if let Some(to) = self.looped.back(self.looped_at, now) { self.seek(to); self.looped_at = to; } else { self.looped_at = now; }
            if let Some(end) = self.looped.to.filter(|_| self.looped.from.is_some()) { ctx.request_repaint_after(Duration::from_secs_f64(((end - now) / self.snapshot.speed().max(0.1) as f64).clamp(0.01, 1.))); }
        } else { self.looped_at = now; }

        let clock = alarm::clock();
        let before = std::mem::replace(&mut self.alarm_seen, clock);
        if self.alarm.due(before, clock) { self.wake(); }
        if self.alarm.on { ctx.request_repaint_after(self.alarm.left(clock).min(Duration::from_secs(20))); }
        self.sink(ctx);
        if let Some((since, goal)) = self.waking {
            let songs = match &self.alarm_with { alarm::With::Queue => Some(Vec::new()), alarm::With::Songs(_, songs) => Some(songs.clone()), alarm::With::Smart(id) => { let id = *id; self.smart_songs(id) } };
            // Waking up doesn't wait for a list: then it goes on where it stopped.
            let songs = songs.or_else(|| (since.elapsed() > Duration::from_secs(8)).then(Vec::new));
            if let Some(songs) = songs {
                self.waking = None;
                self.rising = Some((Instant::now(), goal));
                match songs.iter().find(|t| self.allowed(t)).cloned() {
                    Some(first) => { self.queue.play_from(songs, &first); self.auto_started = false; self.failures = 0; self.start(first); }
                    None => self.play_pause(),
                }
            } else { ctx.request_repaint_after(Duration::from_millis(250)); }
        }
        if let Some((since, goal)) = self.rising {
            // Turned by hand in the meantime: then that is what is wanted.
            let now = crate::audio::volume_percent(self.snapshot.volume) as f32;
            if (now - self.risen).abs() > 1.5 && since.elapsed() > Duration::from_secs(1) || !self.snapshot.playing && since.elapsed() > Duration::from_secs(20) { self.rising = None; if !self.snapshot.playing { self.set_volume_percent(goal); } return; }
            let to = (goal * alarm::risen(since)).round();
            if to != now { self.set_volume_percent(to); self.risen = to; }
            if to >= goal { self.rising = None; } else { ctx.request_repaint_after(Duration::from_millis(500)); }
        }
    }
    /// Lets the music go out before the sleep timer pauses it, and puts the volume back after that.
    fn sink(&mut self, ctx: &egui::Context) {
        let left = match self.sleep { Some(Sleep::At(at)) => Some(at.saturating_duration_since(Instant::now())), _ => None };
        match (left, self.sinking) {
            (Some(left), held) if self.snapshot.playing && left < alarm::SINK => {
                let now = crate::audio::volume_percent(self.snapshot.volume) as f32;
                let (goal, last) = held.unwrap_or((now, now));
                // Turned by hand in the meantime: it goes on from there.
                let goal = if (now - last).abs() > 1.5 { (now / alarm::sunk(left).max(0.1)).min(100.) } else { goal };
                let to = (goal * alarm::sunk(left)).round();
                if to != now { self.set_volume_percent(to); }
                self.sinking = Some((goal, to));
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            (Some(left), None) if self.snapshot.playing => ctx.request_repaint_after(left.saturating_sub(alarm::SINK).min(Duration::from_secs(20))),
            // The timer was turned off, or has paused the music.
            (_, Some((goal, _))) => { self.sinking = None; self.set_volume_percent(goal); }
            _ => {}
        }
    }
    fn wake(&mut self) {
        alarm::stay_awake();
        if !self.alarm.daily { self.alarm.on = false; }
        self.save_preferences();
        self.set_alarm();
        self.sleep = None;
        if self.snapshot.playing { return; }
        let goal = (crate::audio::volume_percent(self.snapshot.volume) as f32).max(25.);
        self.risen = (goal * 0.08).round();
        self.set_volume_percent(self.risen);
        self.waking = Some((Instant::now(), goal));
        self.show_notice(&format!("It's {}. Time to get up.", self.alarm.label()), None);
    }
    pub(crate) fn set_alarm(&self) { alarm::wake_pc(self.alarm.on.then(|| self.alarm.left(alarm::clock()))); }

    pub(crate) fn practice_dialog(&mut self, ctx: &egui::Context) {
        if !self.practice || self.mini.is_some() { return; }
        let mut open = true;
        // Not in the way of the words: in the corner, over the player.
        egui::Window::new("Sing and practice").id(egui::Id::new("practice")).order(egui::Order::Foreground).title_bar(false).resizable(false).collapsible(false)
            .frame(dialog_frame(ctx)).anchor(egui::Align2::RIGHT_BOTTOM, [-28., -132.]).show(ctx, |ui| {
                ui.set_width(372.);
                dialog_title(ui, "Sing and practice", "", &mut open);
                let own = self.own_sound();
                ui.add_enabled_ui(own, |ui| {
                    let mut voice = (1. - self.snapshot.audio.shape.karaoke) * 100.;
                    if buttons::value_slider(ui, "Voice", &mut voice, 0.0..=100.0, "%", 372.) { self.reshape(|s| s.karaoke = 1. - (voice / 5.).round() * 0.05); }
                });
                small(ui, if own { "Turn the singer down to sing yourself. Some echo of the voice can stay, and a few instruments get softer with it." } else { "This song's sound comes from Spotify or the online player, which only let SkewPlay start, stop and move it." });
                ui.add_space(space::M);
                ui.add_enabled_ui(!self.snapshot.spotify, |ui| {
                    self.speed_slider(ui, 372.);
                    let mut keep = self.snapshot.audio.shape.keep_pitch;
                    if buttons::switch(ui, &mut keep, "Keep the pitch").changed() { self.reshape(|s| s.keep_pitch = keep); }
                });
                ui.add_space(space::M);
                ui.label(text("Repeat a part", Type::BodyStrong));
                ui.add_space(space::XS);
                let (now, playing) = (self.position(), self.snapshot.current.is_some());
                let line = self.lyrics.as_ref().filter(|l| l.synced).and_then(|l| {
                    let i = lyrics::active_index(&l.lines, self.lyrics_time())?;
                    let shift = self.lyrics_offset;
                    let end = l.lines.get(i + 1).map_or(self.snapshot.duration, |n| n.time - shift);
                    Some(((l.lines[i].time - shift - 0.15).max(0.), end))
                });
                ui.add_enabled_ui(playing, |ui| ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::XS;
                    let named = |what: &str, at: Option<f64>| at.map_or(what.to_owned(), |at| format!("{what} {}", crate::fmt(at)));
                    if buttons::chip(ui, &named("From", self.looped.from), self.looped.from.is_some()).tip("The part starts at this moment of the song").clicked() { self.looped.set(Some(now), None); }
                    if buttons::chip(ui, &named("To", self.looped.to), self.looped.to.is_some()).tip("The part ends at this moment of the song").clicked() { self.looped.set(None, Some(now)); }
                    if let Some((from, to)) = line { if buttons::chip(ui, "This line", false).tip("Repeats the line being sung").clicked() { self.looped.from = Some(from); self.looped.to = Some(to); } }
                    if self.looped.from.is_some() && buttons::chip(ui, "Whole song", false).clicked() { self.looped.from = None; self.looped.to = None; }
                }));
            });
        if !open || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) { self.practice = false; }
    }

    /// What the alarm plays.
    fn wake_with(&mut self, ui: &mut egui::Ui) {
        use alarm::With;
        let lists = self.smart_names();
        let named = match &self.alarm_with {
            With::Queue => "Where the music stopped".to_owned(),
            With::Smart(id) => lists.iter().find(|l| l.0 == *id).map_or("Where the music stopped".into(), |l| l.1.clone()),
            With::Songs(name, _) => name.clone(),
        };
        let mut next = None;
        buttons::select(ui, 380., &named, "Wake me with", |ui| {
            if buttons::select_option(ui, self.alarm_with == With::Queue, "Where the music stopped").clicked() { next = Some(With::Queue); }
            for (id, name) in &lists { if buttons::select_option(ui, self.alarm_with == With::Smart(*id), name).clicked() { next = Some(With::Smart(*id)); } }
            if let With::Songs(name, _) = &self.alarm_with { let _ = buttons::select_option(ui, true, name); }
            let songs: Vec<_> = self.queue.tracks.iter().filter(|t| !t.is_collection()).take(200).cloned().collect();
            if let Some(first) = songs.first() {
                let name = match songs.len() { 1 => lyrics::clean(first).0, n => format!("{} and {} more", lyrics::clean(first).0, n - 1) };
                if buttons::select_option(ui, false, "The queue as it is now").clicked() { next = Some(With::Songs(name, songs)); }
            }
        });
        if let Some(next) = next { self.alarm_with = next; }
    }
    pub(crate) fn timer_dialog(&mut self, ctx: &egui::Context) {
        if !self.timers || self.mini.is_some() { return; }
        let mut open = true;
        let before = self.alarm;
        let with = self.alarm_with.clone();
        let modal = egui::Modal::new(egui::Id::new("timers")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(380.);
            dialog_title(ui, "Sleep and wake", "", &mut open);
            ui.label(text("Pause the music", Type::BodyStrong));
            ui.add_space(space::XS);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(space::XS);
                for minutes in [15, 30, 45, 60, 90] { if buttons::chip(ui, &format!("{minutes} min"), false).clicked() { self.sleep = Some(Sleep::At(Instant::now() + Duration::from_secs(minutes * 60))); } }
                if buttons::chip(ui, "After this song", self.sleep == Some(Sleep::EndOfSong)).clicked() { self.sleep = Some(Sleep::EndOfSong); }
                if self.sleep.is_some() && buttons::chip(ui, "Turn off", false).clicked() { self.sleep = None; }
            });
            if let Some(Sleep::At(at)) = self.sleep { small(ui, &format!("Pausing in {} min.", at.saturating_duration_since(Instant::now()).as_secs().div_ceil(60).max(1))); }
            ui.add_space(space::XL);
            buttons::switch(ui, &mut self.alarm.on, "Wake me with music");
            if self.alarm.on {
                ui.add_space(space::S);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::S;
                    let mut turn = |ui: &mut egui::Ui, icon, what: &str, by: i32| if icons::button(ui, icon, what).clicked() { self.alarm = self.alarm.moved(by); };
                    turn(ui, Icon::ChevronDown, "An hour earlier", -60);
                    turn(ui, Icon::ChevronUp, "An hour later", 60);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(112., 44.), egui::Sense::hover());
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, self.alarm.label(), egui::FontId::new(36., font(Type::Title).family), color::TEXT);
                    let mut turn = |ui: &mut egui::Ui, icon, what: &str, by: i32| if icons::button(ui, icon, what).clicked() { self.alarm = self.alarm.moved(by); };
                    turn(ui, Icon::ChevronDown, "Five minutes earlier", -5);
                    turn(ui, Icon::ChevronUp, "Five minutes later", 5);
                });
                ui.add_space(space::S);
                buttons::switch(ui, &mut self.alarm.daily, "Every day");
                ui.add_space(space::S);
                self.wake_with(ui);
                ui.add_space(space::XS);
                small(ui, "Gets louder over a minute. SkewPlay has to be open, or closed to the clock. It asks Windows to wake the PC from sleep, which works where \"Allow wake timers\" is on in Windows' power options; it can't turn on a PC that is off.");
            }
            ui.add_space(space::M);
            if buttons::pill(ui, None, "Done", Kind::Primary, Vec2::new(0., size::HIT_L)).clicked() { open = false; }
        });
        if before != self.alarm || with != self.alarm_with { self.save_preferences(); self.set_alarm(); }
        if !open || modal.should_close() { self.timers = false; }
    }
}
fn small(ui: &mut egui::Ui, words: &str) { ui.add(egui::Label::new(text(words, Type::Caption)).wrap()); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_part_starts_over_at_its_end() {
        let mut l = Loop::default();
        assert_eq!(l.back(10., 11.), None);
        l.set(Some(30.), None);
        assert_eq!(l.back(39.9, 40.), None);
        l.set(None, Some(40.));
        assert_eq!(l.back(39.9, 40.01), Some(30.));
        // Moved to a later place by hand, and to an earlier one: both are left alone.
        assert!(l.back(35., 90.).is_some() && l.back(90., 90.1).is_none() && l.back(5., 5.1).is_none());
        // The end before the start means: from the beginning.
        l.set(None, Some(20.));
        assert_eq!((l.from, l.to), (Some(0.), Some(20.)));
        l.set(Some(50.), None);
        assert_eq!((l.from, l.to), (Some(50.), None));
    }
}
