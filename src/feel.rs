//! How fast a song is and how it feels, told from its sound: the speed from how evenly its notes
//! strike, the strength from how loud, bright and busy it is, and whether it sounds glad or sad
//! from its key, its speed and its brightness. Songs on this computer are listened to in the
//! background, others while they play. What was found is kept, so each is heard only once.
use crate::{fourier::{Fourier, C}, hold::Hold};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, AtomicU64, Ordering::SeqCst}, Mutex}, time::{Duration, Instant}};

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feel {
    /// Beats a minute, or 0 for music without a steady beat.
    pub bpm: f32,
    /// From still (0) to wild (1), and from dark (0) to bright (1).
    pub energy: f32,
    pub glad: f32,
    /// How many seconds of it were heard.
    pub secs: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mood { Happy, Intense, Calm, Moody }
impl Mood {
    pub const ALL: [Mood; 4] = [Mood::Happy, Mood::Intense, Mood::Calm, Mood::Moody];
    pub fn name(self) -> &'static str { match self { Self::Happy => "Happy", Self::Intense => "Intense", Self::Calm => "Calm", Self::Moody => "Moody" } }
    /// The strength and gladness in its middle.
    fn middle(self) -> (f32, f32) { match self { Self::Happy => (0.72, 0.78), Self::Intense => (0.85, 0.22), Self::Calm => (0.22, 0.72), Self::Moody => (0.25, 0.22) } }
}
impl Feel {
    pub fn mood(&self) -> Mood {
        match (self.energy >= 0.5, self.glad >= 0.5) { (true, true) => Mood::Happy, (true, false) => Mood::Intense, (false, true) => Mood::Calm, (false, false) => Mood::Moody }
    }
    /// How well it stands for a mood, 1 at best.
    pub fn fits(&self, mood: Mood) -> f32 {
        let (energy, glad) = mood.middle();
        1. - ((self.energy - energy).powi(2) + (self.glad - glad).powi(2)).sqrt()
    }
}

/// Samples a second it listens at, about: enough for beats and harmony.
const RATE: u32 = 11_025;
const FRAME: usize = 1024;
const HOP: usize = 128;
const TONES: usize = 4096;
const BANDS: usize = 24;
/// The shortest time that says something about a song, and the longest it listens.
const LEAST: f32 = 25.;
const MOST: f32 = 600.;

/// Takes in a song's sound, in pieces of any size.
pub struct Ear {
    channels: usize,
    /// So many frames become one sample, by their mean.
    thin: usize,
    rate: f32,
    sum: f32,
    count: usize,
    sound: Vec<f32>,
    /// Where the next short and the next long look at the sound begin.
    at: usize,
    tones_at: usize,
    window: Vec<f32>,
    long: Vec<f32>,
    fourier: [Fourier; 2],
    work: Vec<C>,
    /// The bands of the two frames before.
    last: [[f32; BANDS]; 2],
    edges: [usize; BANDS + 1],
    strikes: Vec<f32>,
    loud: Vec<f32>,
    /// How loud it has been of late: strikes count by that, so that a quiet copy of a song is no calmer song.
    usual: f32,
    bright: (f64, f64),
    chroma: [f64; 12],
    /// How often its harmony was a major and a minor chord.
    chords: [f64; 2],
}
impl Ear {
    pub fn new(channels: usize, rate: u32) -> Self {
        let thin = ((rate as f32 / RATE as f32).round() as usize).max(1);
        let rate = rate as f32 / thin as f32;
        let hann = |n: usize| (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
        // Bands as wide as the ear's: even steps in pitch, at least one tone each.
        let mut edges = [0; BANDS + 1];
        let top = (rate * 0.46).min(5000.);
        for i in 0..=BANDS {
            let hz = 40. * (top / 40.).powf(i as f32 / BANDS as f32);
            edges[i] = ((hz * FRAME as f32 / rate).round() as usize).max(if i == 0 { 1 } else { edges[i - 1] + 1 }).min(FRAME / 2);
        }
        Self { channels: channels.max(1), thin, rate, sum: 0., count: 0, sound: Vec::new(), at: 0, tones_at: 0, window: hann(FRAME), long: hann(TONES), fourier: [Fourier::new(FRAME), Fourier::new(TONES)], work: vec![C(0., 0.); TONES], last: [[0.; BANDS]; 2], edges, strikes: Vec::new(), loud: Vec::new(), usual: 0., bright: (0., 0.), chroma: [0.; 12], chords: [0.; 2] }
    }
    pub fn heard(&self) -> f32 { self.strikes.len() as f32 * HOP as f32 / self.rate }
    pub fn hear(&mut self, piece: &[f32]) {
        if self.heard() > MOST { return; }
        for frame in piece.chunks_exact(self.channels) {
            self.sum += frame.iter().sum::<f32>() / self.channels as f32;
            self.count += 1;
            if self.count == self.thin { self.sound.push(self.sum / self.thin as f32); (self.sum, self.count) = (0., 0); }
        }
        while self.at + FRAME <= self.sound.len() { self.beat(); self.at += HOP; }
        while self.tones_at + TONES <= self.sound.len() { self.tone(); self.tones_at += TONES / 2; }
        let done = self.at.min(self.tones_at);
        if done > 8 * TONES { self.sound.drain(..done); self.at -= done; self.tones_at -= done; }
    }
    fn beat(&mut self) {
        let sound = &self.sound[self.at..self.at + FRAME];
        for ((c, v), w) in self.work.iter_mut().zip(sound).zip(&self.window) { *c = C(v * w, 0.); }
        self.fourier[0].forward(&mut self.work[..FRAME]);
        let power = |i: usize| self.work[i].0 * self.work[i].0 + self.work[i].1 * self.work[i].1;
        let loud = sound.iter().map(|v| v * v).sum::<f32>() / FRAME as f32;
        self.usual = if loud > self.usual { self.usual + (loud - self.usual) * 0.05 } else { self.usual + (loud - self.usual) * 0.001 };
        let scale = 0.9 / self.usual.max(1e-6).sqrt();
        let mut bands = [0.; BANDS];
        for (b, band) in bands.iter_mut().enumerate() {
            let sum: f32 = (self.edges[b]..self.edges[b + 1]).map(power).sum();
            // Equal steps in loudness, above what is as good as silence.
            *band = (1. + sum.sqrt() * scale).ln();
        }
        let strike: f32 = bands.iter().enumerate().map(|(i, v)| (v - self.last[0][i].max(self.last[1][i] * 0.9)).max(0.)).sum();
        self.strikes.push(if self.loud.len() < 2 { 0. } else { strike / BANDS as f32 });
        self.last = [self.last[1], bands];
        let hz = self.rate / FRAME as f32;
        for i in 2..FRAME / 2 { let p = power(i).sqrt() as f64; self.bright.0 += p * (i as f32 * hz) as f64; self.bright.1 += p; }
        self.loud.push(loud);
    }
    fn tone(&mut self) {
        let sound = &self.sound[self.tones_at..self.tones_at + TONES];
        for ((c, v), w) in self.work.iter_mut().zip(sound).zip(&self.long) { *c = C(v * w, 0.); }
        self.fourier[1].forward(&mut self.work);
        let hz = self.rate / TONES as f32;
        let size = |i: usize| (self.work[i].0.powi(2) + self.work[i].1.powi(2)).sqrt();
        let (from, to) = ((110. / hz) as usize, ((1800. / hz) as usize).min(TONES / 2 - 2));
        let mut chroma = [0f64; 12];
        for i in from..to {
            // Tones stand out from what is beside them; drums don't.
            let v = size(i);
            if v < size(i - 1) || v < size(i + 1) { continue; }
            let around = (size(i - 2) + size(i + 2)) * 0.5;
            if v < around * 2. { continue; }
            let (a, b) = (size(i - 1), size(i + 1));
            let exact = i as f32 + 0.5 * (b - a) / (2. * v - a - b).max(1e-9);
            let note = 69. + 12. * (exact * hz / 440.).log2();
            chroma[(note.round() as i32).rem_euclid(12) as usize] += v as f64;
        }
        let all: f64 = chroma.iter().sum();
        if all > 1e-3 {
            let chord = |third: usize| (0..12).map(|r| chroma[r] + chroma[(r + third) % 12] + chroma[(r + 7) % 12]).fold(0., f64::max);
            let (major, minor) = (chord(4), chord(3));
            if major.max(minor) > all * 0.5 { self.chords[(minor > major) as usize] += 1.; }
            for (sum, v) in self.chroma.iter_mut().zip(chroma) { *sum += v / all; }
        }
    }
    pub fn feel(&self) -> Option<Feel> {
        let secs = self.heard();
        // Silence has no feeling.
        let mut loud: Vec<f32> = self.loud.iter().copied().filter(|v| *v > 1e-6).collect();
        if secs < LEAST || loud.len() * 4 < self.loud.len() { return None; }
        loud.sort_by(f32::total_cmp);
        // The louder half, as quiet beginnings say little about a song.
        let top = &loud[loud.len() / 2..];
        let db = 10. * (top.iter().sum::<f32>() / top.len() as f32).log10();
        let (bpm, steady) = self.speed();
        let busy = self.strikes.iter().sum::<f32>() / self.strikes.len() as f32;
        let bright = (self.bright.0 / self.bright.1.max(1e-9)) as f32;
        let part = |v: f32, low: f32, high: f32| ((v - low) / (high - low)).clamp(0., 1.);
        let energy = 0.25 * part(db, -25., -10.) + 0.45 * part(busy, 0.068, 0.155) + 0.2 * part(bright, 600., 2000.) + 0.1 * part(bpm, 80., 150.);
        // Bright sounds glad, but loud and shrill sounds wild.
        let wild = part(bright, 1700., 2300.) * part(db, -16., -10.);
        let glad = 0.5 + 0.42 * self.major() + if steady { 0.12 * (part(bpm, 75., 135.) * 2. - 1.) } else { 0. } + 0.1 * (part(bright, 500., 1500.) * 2. - 1.) - 0.55 * wild;
        Some(Feel { bpm: if steady { (bpm * 10.).round() / 10. } else { 0. }, energy: energy.clamp(0., 1.), glad: glad.clamp(0., 1.), secs })
    }
    /// From -1 for a minor key to 1 for a major one, by how well its tones fit the best of each.
    fn major(&self) -> f32 {
        // Krumhansl and Kessler's ratings of how well each tone fits a key.
        const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
        const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
        let alike = |key: &[f64; 12], turn: usize| {
            let (ma, mb) = (self.chroma.iter().sum::<f64>() / 12., key.iter().sum::<f64>() / 12.);
            let (mut ab, mut aa, mut bb) = (0., 1e-9, 1e-9);
            for i in 0..12 { let (a, b) = (self.chroma[(i + turn) % 12] - ma, key[i] - mb); ab += a * b; aa += a * a; bb += b * b; }
            ab / (aa * bb as f64).sqrt()
        };
        let best = |key| (0..12).map(|t| alike(key, t)).fold(-1., f64::max);
        let key = ((best(&MAJOR) - best(&MINOR)) / 0.2).clamp(-1., 1.);
        // Most songs in major have some minor chords, and the other way round.
        let all = self.chords[0] + self.chords[1];
        let chords = if all < 8. { 0. } else { ((self.chords[0] / all - 0.52) * 2.6).clamp(-1., 1.) };
        (0.5 * (key + chords)) as f32
    }
    /// Beats a minute, and whether there is a beat at all.
    fn speed(&self) -> (f32, bool) {
        let pace = self.rate / HOP as f32;
        // What strikes harder than the half second around it.
        let half = (pace * 0.25) as usize;
        let n = self.strikes.len();
        let mut total = vec![0f64; n + 1];
        for i in 0..n { total[i + 1] = total[i] + self.strikes[i] as f64; }
        let hits: Vec<f32> = (0..n).map(|i| { let (a, b) = (i.saturating_sub(half), (i + half + 1).min(n)); (self.strikes[i] - ((total[b] - total[a]) / (b - a) as f64) as f32).max(0.) }).collect();
        let mean = hits.iter().sum::<f32>() / n.max(1) as f32;
        let hits: Vec<f32> = hits.iter().map(|h| h - mean).collect();
        let longest = ((8.2 * 60. / SLOW * pace) as usize + 2).min(n / 2);
        let like: Vec<f32> = (0..=longest).map(|lag| hits.iter().zip(&hits[lag..]).map(|(a, b)| a * b).sum::<f32>() / (n - lag).max(1) as f32).collect();
        if longest < pace as usize || like[0] <= 1e-9 { return (0., false); }
        // Between two steps, and a little to either side, since people don't play like clocks.
        let at = |lag: f32| { let i = lag as usize; if i + 1 > longest { return 0.; } let t = lag - i as f32; (like[i] * (1. - t) + like[i + 1] * t) / like[0] };
        let wide = |lag: f32| at(lag).max(at(lag - 0.7)).max(at(lag + 0.7));
        let comb = |bpm: f32| {
            let beat = 60. / bpm * pace;
            let on = (wide(beat) + wide(2. * beat) * 1.1 + wide(3. * beat) * 0.6 + wide(4. * beat) * 1.3) / 4.;
            // Beats that are felt are where most people would tap: seldom far from two a second.
            let usual = (-0.5 * ((bpm / 116.).log2() / 0.62).powi(2)).exp();
            (on, on.max(0.) * (0.25 + 0.75 * usual))
        };
        let mut best = (0., 0., 0.);
        let mut bpm = SLOW;
        while bpm <= FAST { let (on, score) = comb(bpm); if score > best.1 { best = (bpm, score, on); } bpm *= 1.004; }
        if best.1 <= 0. { return (0., false); }
        // Three half beats fit an even row of notes as well as a beat does; then two in a row tell.
        let faster = best.0 * 1.5;
        let beat = |bpm: f32| 60. / bpm * pace;
        if faster < FAST && wide(beat(faster)) + wide(2. * beat(faster)) > (wide(beat(best.0)) + wide(2. * beat(best.0))) * 0.92 { best = (faster, best.1, comb(faster).0); }
        // Where every other strike is another kind, those of one kind are the beat.
        let slower = best.0 / 2.;
        if slower >= SLOW && wide(beat(best.0)) < wide(beat(slower)) * 0.6 { best = (slower, best.1, comb(slower).0); }
        // Eight beats on, the same small error is eight times as large.
        let (mut exact, mut most) = (best.0, f32::MIN);
        for i in -60..=60 {
            let bpm = best.0 * (1. + i as f32 * 0.0005);
            let beat = 60. / bpm * pace;
            let sum = at(4. * beat) + at(8. * beat) - (i as f32 * 0.002).abs() * 0.1;
            if sum > most { (exact, most) = (bpm, sum); }
        }
        (exact, best.2 > 0.1)
    }
}
pub const SLOW: f32 = 60.;
pub const FAST: f32 = 190.;

/// Every song heard so far, by its id.
#[derive(Default)]
struct Kept { all: HashMap<String, Feel>, loaded: bool, saving: bool }
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
static VERSION: AtomicU64 = AtomicU64::new(0);
/// More than anyone listens to; past it the file starts anew.
const KEEP: usize = 60_000;
fn file() -> PathBuf { crate::native::data_dir().join("song-feel.json") }
fn kept<R>(then: impl FnOnce(&mut HashMap<String, Feel>, &mut bool) -> R) -> R {
    let mut kept = KEPT.hold();
    let kept = kept.get_or_insert_with(Kept::default);
    if !std::mem::replace(&mut kept.loaded, true) && !cfg!(test) { kept.all = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(); }
    then(&mut kept.all, &mut kept.saving)
}
/// Goes up whenever something was learned.
pub fn version() -> u64 { VERSION.load(SeqCst) }
pub fn all() -> HashMap<String, Feel> { kept(|all, _| all.clone()) }
pub fn of(id: &str) -> Option<Feel> { kept(|all, _| all.get(id).copied()) }
/// Notes how a song feels, unless more of it was heard before.
pub fn learn(id: &str, feel: Feel) {
    let save = kept(|all, saving| {
        if id.is_empty() || all.get(id).is_some_and(|f| f.secs >= feel.secs) { return false; }
        if all.len() >= KEEP { all.clear(); }
        all.insert(id.to_owned(), feel);
        VERSION.fetch_add(1, SeqCst);
        !std::mem::replace(saving, true)
    });
    if !save || cfg!(test) { return; }
    // Several songs in a row are written down together.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(4));
        let all = kept(|all, saving| { *saving = false; all.clone() });
        if let Ok(bytes) = serde_json::to_vec(&all) { let _ = crate::store::write(&file(), &bytes); }
    });
}

/// A song that is played, listened to on its way: on the thread that decodes it, which has time.
struct Heard { song: Box<dyn crate::feed::Decode>, ear: Ear, id: String }
impl crate::feed::Decode for Heard {
    fn channels(&self) -> usize { self.song.channels() }
    fn rate(&self) -> u32 { self.song.rate() }
    fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        let from = out.len();
        let more = self.song.read(out)?;
        self.ear.hear(&out[from..]);
        Ok(more)
    }
    fn seek(&mut self, to: f64) -> Result<(), String> { self.song.seek(to) }
    fn breaker(&self) -> Option<crate::feed::Breaker> { self.song.breaker() }
}
impl Drop for Heard { fn drop(&mut self) { if let Some(feel) = self.ear.feel() { learn(&self.id, feel); } } }
/// The song, listened to while it plays if it isn't known well yet.
pub fn listened(song: Box<dyn crate::feed::Decode>, id: &str) -> Box<dyn crate::feed::Decode> {
    if id.is_empty() || of(id).is_some_and(|f| f.secs >= ENOUGH) { return song; }
    Box::new(Heard { ear: Ear::new(song.channels(), song.rate()), id: id.to_owned(), song })
}

/// How much of a song on this computer is listened to.
const ENOUGH: f32 = 70.;
/// How far the listening in the background is: songs heard and songs asked for.
static DONE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static STUDYING: AtomicBool = AtomicBool::new(false);
pub fn progress() -> Option<(u64, u64)> { STUDYING.load(SeqCst).then(|| (DONE[0].load(SeqCst), DONE[1].load(SeqCst))) }
fn study_one(path: &Path) -> Option<Feel> {
    let (mut song, long) = crate::native::sound_of(path).ok()?;
    let mut ear = Ear::new(song.channels(), song.rate());
    // From where most songs are well under way.
    if long > ENOUGH as f64 * 1.5 && song.seek(long * 0.25).is_err() { song = crate::native::sound_of(path).ok()?.0; }
    let mut piece = Vec::new();
    while ear.heard() < ENOUGH { piece.clear(); if !song.read(&mut piece).ok()? { break; } ear.hear(&piece); }
    // What is too short or too quiet to tell isn't listened to again either.
    Some(ear.feel().unwrap_or(Feel { energy: 0.5, glad: 0.5, ..Default::default() }))
}
/// Listens to the songs on this computer that aren't known yet, one after the other, leaving the
/// computer to everything else most of the time. `wake` is called now and then, and at the end.
pub fn study(songs: Vec<(String, PathBuf)>, wake: impl Fn() + Send + 'static) {
    static TRIED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    if STUDYING.swap(true, SeqCst) { return; }
    let known = all();
    let tried = TRIED.hold();
    let new: Vec<_> = songs.into_iter().filter(|(id, _)| !known.contains_key(id) && !tried.contains(id)).collect();
    drop(tried);
    DONE[0].store(0, SeqCst);
    DONE[1].store(new.len() as u64, SeqCst);
    if new.is_empty() { STUDYING.store(false, SeqCst); return; }
    std::thread::spawn(move || {
        #[cfg(windows)]
        { use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN}; let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) }; }
        for (id, path) in new {
            let started = Instant::now();
            // A damaged file must not end the listening.
            match std::panic::catch_unwind(|| study_one(&path)).ok().flatten() { Some(feel) => learn(&id, feel), None => TRIED.hold().push(id) }
            DONE[0].fetch_add(1, SeqCst);
            wake();
            std::thread::sleep((started.elapsed() * 2).min(Duration::from_secs(3)));
        }
        STUDYING.store(false, SeqCst);
        wake();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Drums and chords at a speed: a low thud on every beat, a click between, and tones.
    fn song(bpm: f32, chords: &[[i32; 3]], loud: f32, rate: u32) -> Vec<f32> {
        let beat = 60. / bpm;
        (0..(rate as f32 * 45.) as usize).flat_map(|i| {
            let t = i as f32 / rate as f32;
            let (at, half) = (t % beat, (t + beat * 0.5) % beat);
            let thud = (std::f32::consts::TAU * 60. * at).sin() * (-at * 18.).exp();
            let click = ((i * 7919 % 101) as f32 / 50. - 1.) * (-half * 90.).exp() * 0.1;
            let chord = chords[(t / beat / 4.) as usize % chords.len()];
            let tones: f32 = chord.iter().map(|n| (std::f32::consts::TAU * 220. * 2f32.powf(*n as f32 / 12.) * t).sin()).sum::<f32>() * 0.12;
            let v = (thud * 0.5 + click + tones) * loud;
            [v, v]
        }).collect()
    }
    fn heard(sound: &[f32], rate: u32) -> Feel { let mut ear = Ear::new(2, rate); for piece in sound.chunks(3000) { ear.hear(piece); } ear.feel().unwrap() }
    const MAJOR: [[i32; 3]; 3] = [[3, 7, 10], [8, 12, 15], [10, 14, 17]];
    const MINOR: [[i32; 3]; 3] = [[0, 3, 7], [5, 8, 12], [7, 10, 14]];
    #[test]
    fn the_speed_is_found_at_any_sample_rate() {
        for (bpm, rate) in [(84., 44_100), (96., 48_000), (128., 44_100), (150., 22_050)] { let f = heard(&song(bpm, &MAJOR, 0.8, rate), rate); assert!((f.bpm - bpm).abs() < 0.7, "{bpm}: {f:?}"); }
    }
    #[test]
    fn glad_and_sad_keys_differ_and_volume_hardly_matters() {
        let (glad, sad) = (heard(&song(110., &MAJOR, 0.8, 44_100), 44_100), heard(&song(110., &MINOR, 0.8, 44_100), 44_100));
        assert!(glad.glad > 0.6 && sad.glad < 0.45, "{glad:?} {sad:?}");
        let quiet = heard(&song(110., &MAJOR, 0.3, 44_100), 44_100);
        assert!((quiet.energy - glad.energy).abs() < 0.17 && (quiet.bpm - glad.bpm).abs() < 0.2, "{quiet:?} {glad:?}");
    }
    #[test]
    fn silence_and_moments_say_nothing() {
        let mut ear = Ear::new(2, 44_100);
        ear.hear(&song(110., &MAJOR, 0.8, 44_100)[..44_100 * 2 * 10]);
        assert_eq!(ear.feel(), None);
        let mut ear = Ear::new(1, 44_100);
        ear.hear(&vec![0.; 44_100 * 40]);
        assert_eq!(ear.feel(), None);
    }
    #[test]
    fn more_of_a_song_counts_for_more() {
        learn("feel-test", Feel { bpm: 100., secs: 60., ..Default::default() });
        learn("feel-test", Feel { bpm: 50., secs: 30., ..Default::default() });
        assert_eq!(of("feel-test").map(|f| f.bpm), Some(100.));
    }
}
