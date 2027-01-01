//! Even volume between songs: how loud a song is, and the gain that brings it to the same level
//! as the others. Loudness is measured the way broadcasters and streaming services do it
//! (ITU-R BS.1770: a filter shaped like hearing, and quiet passages left out), so a song that
//! merely peaks high does not count as loud.
use crate::hold::Hold;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

/// The level every song is brought to: the one YouTube plays at.
const TARGET: f32 = -14.;
/// What an unknown song is taken for until it has been heard for a while: most releases of the
/// last decades are about this loud.
const ASSUMED: f32 = -10.;
/// Quiet songs are raised at most this much, so that noise and hiss don't come up: enough for
/// music as quiet as broadcasts are (−23 LUFS). What peaks too high then is held down.
const MAX_BOOST: f32 = 9.;
const MAX_CUT: f32 = -24.;
/// How many seconds of listening YouTube's own figure for a song is worth.
const GIVEN: f32 = 150.;

/// A song's loudness in LUFS, and how many seconds of it that was measured on.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Loudness {
    pub lufs: f32,
    pub secs: f32,
}
impl Loudness {
    /// From how much louder than its own target YouTube says a song is.
    pub fn from_youtube(db: f32) -> Option<Self> {
        (db.is_finite() && (-40. ..=20.).contains(&db)).then_some(Self { lufs: TARGET + db, secs: GIVEN })
    }
    /// From the gain a file's tags ask for to be as loud as others (ReplayGain 2, which aims at −18 LUFS).
    pub fn from_gain(db: f32) -> Option<Self> {
        (db.is_finite() && (-24. ..=30.).contains(&db)).then_some(Self { lufs: -18. - db, secs: GIVEN })
    }
}

#[derive(Clone, Copy, Default)]
struct Filter { b: [f64; 3], a: [f64; 2], z: [f64; 2] }
impl Filter {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}
/// The two filters of BS.1770 for any sample rate: the head's lift of the treble, then the
/// ear's deafness to deep bass.
fn weighting(rate: u32) -> [Filter; 2] {
    let (k, q) = ((std::f64::consts::PI * 1681.974450955533 / rate as f64).tan(), 0.7071752369554196);
    let high = 10f64.powf(3.999843853973347 / 20.);
    let mid = high.powf(0.4996667741545416);
    let a0 = 1. + k / q + k * k;
    let shelf = Filter {
        b: [(high + mid * k / q + k * k) / a0, 2. * (k * k - high) / a0, (high - mid * k / q + k * k) / a0],
        a: [2. * (k * k - 1.) / a0, (1. - k / q + k * k) / a0],
        z: [0.; 2],
    };
    let (k, q) = ((std::f64::consts::PI * 38.13547087602444 / rate as f64).tan(), 0.5003270373238773);
    let a0 = 1. + k / q + k * k;
    [shelf, Filter { b: [1., -2., 1.], a: [2. * (k * k - 1.) / a0, (1. - k / q + k * k) / a0], z: [0.; 2] }]
}

const BINS: usize = 1000;
/// Measures a song while it plays, in constant memory: 400 ms windows, four to a window's
/// length, sorted by loudness into steps of 0.1 LU from −70 up.
struct Meter {
    channels: usize,
    filters: Vec<[Filter; 2]>,
    /// Energy of the step being filled, and of the three before it.
    sum: f64,
    frames: usize,
    step: usize,
    last: [f64; 3],
    steps: usize,
    windows: Vec<u32>,
    latest: Option<Loudness>,
}
fn energy(bin: usize) -> f64 { 10f64.powf((-70. + (bin as f64 + 0.5) / 10. + 0.691) / 10.) }
impl Meter {
    fn new(channels: usize, rate: u32) -> Self {
        Self { channels, filters: vec![weighting(rate); channels], sum: 0., frames: 0, step: (rate as usize / 10).max(1), last: [0.; 3], steps: 0, windows: vec![0; BINS], latest: None }
    }
    fn push(&mut self, block: &[f32]) {
        for frame in block.chunks_exact(self.channels) {
            for (v, [shelf, bass]) in frame.iter().zip(&mut self.filters) {
                let y = bass.run(shelf.run(*v as f64));
                self.sum += y * y;
            }
            self.frames += 1;
            if self.frames == self.step { self.finish_step(); }
        }
    }
    fn finish_step(&mut self) {
        let step = self.sum / self.frames as f64;
        (self.sum, self.frames) = (0., 0);
        self.steps += 1;
        if self.steps >= 4 {
            let window = (step + self.last.iter().sum::<f64>()) / 4.;
            let lufs = -0.691 + 10. * window.max(1e-12).log10();
            if lufs > -70. { self.windows[(((lufs + 70.) * 10.) as usize).min(BINS - 1)] += 1; }
        }
        self.last = [self.last[1], self.last[2], step];
        if self.steps % 10 == 0 { self.latest = self.measure(); }
    }
    /// The mean of all windows that are not more than 10 LU quieter than the rest.
    fn measure(&self) -> Option<Loudness> {
        let mean = |from: usize| {
            let (total, count) = self.windows.iter().enumerate().skip(from).filter(|(_, n)| **n > 0).fold((0., 0u64), |(t, c), (i, n)| (t + energy(i) * *n as f64, c + *n as u64));
            (count > 0).then(|| (-0.691 + 10. * (total / count as f64).log10(), count))
        };
        let (all, _) = mean(0)?;
        let (lufs, count) = mean((((all - 10. + 70.) * 10.).max(0.) as usize).min(BINS - 1))?;
        Some(Loudness { lufs: lufs as f32, secs: count as f32 / 10. })
    }
}

/// Measures sound that isn't being played.
pub struct Scale(Meter);
impl Scale {
    pub fn new(channels: usize, rate: u32) -> Self { Self(Meter::new(channels, rate)) }
    pub fn push(&mut self, sound: &[f32]) { self.0.push(sound); }
    pub fn loudness(&self) -> Option<Loudness> { self.0.measure().filter(|l| l.secs >= 3.) }
}

/// Frames that share one step of the peak limiter.
const CHUNK: usize = 128;
/// The highest peak a raised song may reach.
const CEILING: f32 = 0.98;

/// Brings a song to the common level, a block at a time.
pub struct Level {
    channels: usize,
    rate: u32,
    even: bool,
    /// The switch was just moved: go to the new level at once rather than gradually.
    moved: bool,
    known: Option<Loudness>,
    meter: Meter,
    /// The gain now, in dB.
    db: f32,
    /// The limiter works one chunk ahead: the chunk waiting, the gain it needs, and the gain
    /// it starts at.
    held: Vec<f32>,
    need: f32,
    edge: f32,
    ahead: Vec<f32>,
}
impl Level {
    pub fn new(channels: usize, rate: u32, even: bool, known: Option<Loudness>) -> Self {
        let mut level = Self { channels, rate, even, moved: false, known, meter: Meter::new(channels, rate), db: 0., held: Vec::new(), need: 1., edge: 1., ahead: Vec::new() };
        level.db = level.wanted();
        level
    }
    pub fn set(&mut self, even: bool) {
        if even != self.even { self.even = even; self.moved = true; }
    }
    /// The song's loudness has just been found out. At its very beginning (`early`) it is brought
    /// to its level at once, before an ear has got used to the wrong one.
    pub fn tell(&mut self, loudness: Loudness, early: bool) {
        if self.known.is_some_and(|k| k.secs >= loudness.secs) { return; }
        self.known = Some(loudness);
        self.moved |= early;
    }
    /// What the song turned out to be, once enough of it was heard.
    pub fn heard(&self) -> Option<Loudness> { self.meter.latest.filter(|l| l.secs >= 30.) }
    /// Frames taken in but not given back yet.
    pub fn held(&self) -> usize { self.held.len() / self.channels }
    /// After a jump within the song.
    pub fn reset(&mut self) { self.held.clear(); self.edge = 1.; }

    fn wanted(&self) -> f32 {
        if !self.even { return 0.; }
        let lufs = match (self.known, self.meter.latest) {
            // A longer listen corrects what was known, but not over a trifle.
            (Some(known), Some(heard)) if heard.secs > known.secs && (heard.lufs - known.lufs).abs() > 1.5 => heard.lufs,
            (Some(known), _) => known.lufs,
            (None, Some(heard)) if heard.secs >= 30. => heard.lufs,
            // A quiet beginning says little about the song, a loud one does.
            (None, Some(heard)) if heard.secs >= 3. => heard.lufs.max(ASSUMED),
            _ => ASSUMED,
        };
        (TARGET - lufs).clamp(MAX_CUT, MAX_BOOST)
    }
    /// `ended`: nothing follows, so nothing is held back.
    pub fn process(&mut self, block: &mut Vec<f32>, ended: bool) {
        if !self.even && self.db == 0. && self.held.is_empty() { return; }
        if self.even { self.meter.push(block); }
        let wanted = self.wanted();
        let before = self.db;
        if wanted != before {
            let secs = (block.len() / self.channels) as f32 / self.rate as f32;
            // Slowly enough not to be noticed, and slower still when turning up.
            let pace = if self.moved { 30. } else if wanted < before { 1. } else { 0.25 };
            self.db = if wanted < before { (before - pace * secs).max(wanted) } else { (before + pace * secs).min(wanted) };
            if self.db == wanted { self.moved = false; }
        } else { self.moved = false; }
        let (from, to) = (10f32.powf(before / 20.), 10f32.powf(self.db / 20.));
        let frames = (block.len() / self.channels).max(1) as f32;
        for (i, frame) in block.chunks_exact_mut(self.channels).enumerate() {
            let gain = from + (to - from) * (i as f32 / frames);
            for v in frame { *v *= gain; }
        }
        if from > 1. || to > 1. || !self.held.is_empty() { self.limit(block, ended || from.max(to) <= 1.); }
    }
    /// Turns the gain down ahead of a peak and back up after it. Each chunk's gain runs in a
    /// straight line between two values that are both low enough for it, so no peak gets through.
    fn limit(&mut self, block: &mut Vec<f32>, all: bool) {
        self.ahead.clear();
        self.ahead.append(block);
        // Back up by 40 dB a second.
        let release = 10f32.powf(2. * CHUNK as f32 / self.rate as f32);
        let ahead = std::mem::take(&mut self.ahead);
        for chunk in ahead.chunks(CHUNK * self.channels) {
            let need = (CEILING / chunk.iter().fold(CEILING, |m, v| m.max(v.abs()))).min(1.);
            if self.held.is_empty() { self.edge = self.edge.min(need); } else { self.release(self.need.min(need).min(self.edge * release), block); }
            self.held.extend_from_slice(chunk);
            self.need = need;
        }
        self.ahead = ahead;
        if all && !self.held.is_empty() {
            self.release(self.need.min(self.edge * release), block);
            self.edge = 1.;
        }
    }
    /// Lets the waiting chunk go, its gain ending at `to`.
    fn release(&mut self, to: f32, out: &mut Vec<f32>) {
        let frames = (self.held.len() / self.channels).max(1) as f32;
        for (i, frame) in self.held.chunks_exact(self.channels).enumerate() {
            let gain = self.edge + (to - self.edge) * ((i + 1) as f32 / frames);
            out.extend(frame.iter().map(|v| v * gain));
        }
        self.held.clear();
        self.edge = to;
    }
}

/// The loudness of songs heard before, the latest last.
fn songs() -> &'static Mutex<Vec<(String, Loudness)>> {
    static SONGS: OnceLock<Mutex<Vec<(String, Loudness)>>> = OnceLock::new();
    SONGS.get_or_init(|| Mutex::new(std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
}
fn file() -> std::path::PathBuf { crate::native::data_dir().join("loudness.json") }
pub fn known(id: &str) -> Option<Loudness> {
    songs().hold().iter().rev().find(|(song, _)| song == id).map(|(_, l)| *l)
}
/// Notes how loud a song is, unless something better is known already. Writes the file on its
/// own thread: this is called where sound must not wait.
pub fn learn(id: &str, loudness: Loudness) {
    if id.is_empty() || !loudness.lufs.is_finite() { return; }
    let mut songs = songs().hold();
    if songs.iter().any(|(song, known)| song == id && known.secs >= loudness.secs) { return; }
    songs.retain(|(song, _)| song != id);
    songs.push((id.to_owned(), loudness));
    let extra = songs.len().saturating_sub(4000);
    songs.drain(..extra);
    drop(songs);
    std::thread::spawn(|| {
        let songs = self::songs().hold();
        if let Ok(bytes) = serde_json::to_vec(&*songs) { let _ = crate::store::write(&file(), &bytes); }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// `secs` of a stereo tone peaking at `peak`.
    fn tone(peak: f32, secs: f32) -> Vec<f32> {
        (0..(48000. * secs) as usize).flat_map(|i| { let v = (i as f32 * std::f32::consts::TAU * 1000. / 48000.).sin() * peak; [v, v] }).collect()
    }
    fn measured(meter: &mut Meter) -> f32 { meter.measure().unwrap().lufs }
    fn play(level: &mut Level, sound: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        for block in sound.chunks(1024) { let mut block = block.to_vec(); level.process(&mut block, false); out.append(&mut block); }
        let mut rest = Vec::new();
        level.process(&mut rest, true);
        out.append(&mut rest);
        out
    }
    fn loudness(sound: &[f32]) -> f32 { let mut m = Meter::new(2, 48000); m.push(sound); measured(&mut m) }

    #[test]
    fn agrees_with_the_standard() {
        // EBU Tech 3341: a stereo 1 kHz tone whose peaks are at −23 dBFS measures −23 LUFS.
        let quiet = 10f32.powf(-23. / 20.);
        assert!((loudness(&tone(quiet, 20.)) + 23.).abs() < 0.1, "{}", loudness(&tone(quiet, 20.)));
        // Also at the sample rate most songs have.
        let mut m = Meter::new(2, 44100);
        m.push(&(0..44100 * 5).flat_map(|i| { let v = (i as f32 * std::f32::consts::TAU * 1000. / 44100.).sin() * quiet; [v, v] }).collect::<Vec<_>>());
        assert!((measured(&mut m) + 23.).abs() < 0.1);
    }
    #[test]
    fn silence_and_quiet_passages_do_not_count() {
        let mut sound = tone(0.1, 10.);
        let alone = loudness(&sound);
        sound.extend(tone(0., 10.));
        sound.extend(tone(0.002, 10.));
        assert!((loudness(&sound) - alone).abs() < 0.3, "{} vs {alone}", loudness(&sound));
    }
    #[test]
    fn known_songs_come_out_equally_loud_from_the_first_second() {
        for peak in [0.8, 0.3, 0.12] {
            let sound = tone(peak, 6.);
            let known = Loudness { lufs: loudness(&sound), secs: GIVEN };
            let out = play(&mut Level::new(2, 48000, true, Some(known)), &sound);
            assert_eq!(out.len(), sound.len(), "nothing lost or added");
            assert!((loudness(&out) - TARGET).abs() < 0.2, "peak {peak}: {}", loudness(&out));
        }
    }
    #[test]
    fn raising_a_quiet_song_never_overshoots() {
        // Quiet, with sudden peaks that a raise of 9 dB would push far over the top.
        let mut sound = tone(0.1, 8.);
        for at in [30_001, 200_000, 200_130, 500_501] { for k in 0..40 { sound[at + k] = if k % 2 == 0 { 0.95 } else { -0.95 }; } }
        let out = play(&mut Level::new(2, 48000, true, Some(Loudness { lufs: -23., secs: GIVEN })), &sound);
        assert_eq!(out.len(), sound.len());
        assert!(out.iter().all(|v| v.abs() <= CEILING + 1e-4), "peak {}", out.iter().fold(0f32, |m, v| m.max(v.abs())));
        assert!((loudness(&out) - loudness(&sound) - MAX_BOOST).abs() < 0.6, "raised again within a quarter second of each peak");
    }
    #[test]
    fn an_unknown_loud_song_is_turned_down_and_a_quiet_start_is_not_turned_up() {
        let mut level = Level::new(2, 48000, true, None);
        let out = play(&mut level, &tone(0.9, 20.));
        assert!((loudness(&out[out.len() - 480_000..]) - TARGET).abs() < 0.5, "{}", loudness(&out[out.len() - 480_000..]));
        let mut level = Level::new(2, 48000, true, None);
        play(&mut level, &tone(0.02, 20.));
        assert_eq!(level.db, TARGET - ASSUMED, "a quiet intro must not be blown up");
        assert_eq!(level.heard(), None, "20 seconds are not enough to remember it by");
        play(&mut level, &tone(0.02, 20.));
        assert!(level.heard().is_some() && level.db > TARGET - ASSUMED);
    }
    #[test]
    fn what_is_found_out_early_counts_at_once() {
        let sound = tone(0.9, 1.);
        let mut level = Level::new(2, 48000, true, None);
        play(&mut level, &sound[..20_000]);
        let found = Loudness { lufs: -20., secs: 12. };
        level.tell(found, true);
        play(&mut level, &tone(0.1, 0.5));
        assert_eq!(level.db, 6., "there within half a second");
        level.tell(Loudness { lufs: -5., secs: 3. }, true);
        assert_eq!(level.known, Some(found), "the longer look counts");
        assert_eq!(Loudness::from_gain(-7.5).unwrap().lufs, -10.5);
        assert_eq!((Loudness::from_gain(f32::NAN), Loudness::from_gain(-60.)), (None, None));
    }
    #[test]
    fn off_is_exact_and_switching_is_smooth() {
        let sound = tone(0.5, 2.);
        assert_eq!(play(&mut Level::new(2, 48000, false, Some(Loudness { lufs: -6., secs: GIVEN })), &sound), sound);
        let mut level = Level::new(2, 48000, true, Some(Loudness { lufs: -6., secs: GIVEN }));
        let mut out = play(&mut level, &sound);
        level.set(false);
        out.extend(play(&mut level, &sound));
        assert_eq!(level.db, 0.);
        assert_eq!(out[out.len() - 1000..], sound[sound.len() - 1000..], "untouched again soon after");
        let steepest = sound.windows(3).map(|w| (w[2] - w[0]).abs()).fold(0., f32::max);
        assert!(out.windows(3).all(|w| (w[2] - w[0]).abs() < steepest * 1.1), "no click");
    }
    #[test]
    fn youtubes_figure_is_relative_to_its_target() {
        assert_eq!(Loudness::from_youtube(5.5).map(|l| l.lufs), Some(-8.5));
        assert_eq!(Loudness::from_youtube(f32::NAN), None);
        assert_eq!(Loudness::from_youtube(900.), None);
    }
}
