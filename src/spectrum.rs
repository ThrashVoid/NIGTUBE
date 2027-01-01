//! What the music looks like: how loud every pitch is, over the last few seconds, for the
//! visualizer. The thread that makes the sound only leaves its samples here, and only while
//! someone looks; everything else is worked out by the one who looks.
use crate::fourier::{Fourier, C};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};

/// Samples that are kept: more than a second at the usual rates, for outputs that sound late.
const KEPT: usize = 1 << 16;
static RING: [AtomicU32; KEPT] = [const { AtomicU32::new(0) }; KEPT];
static HEAD: AtomicUsize = AtomicUsize::new(0);
static PER_SECOND: AtomicU32 = AtomicU32::new(48_000);
static WATCHED: AtomicBool = AtomicBool::new(false);
/// Each song has an ear of its own. While one song goes over into the next, the newer is heard.
static EARS: AtomicUsize = AtomicUsize::new(0);

/// Whether anyone looks. Nothing is kept otherwise.
pub fn watch(on: bool) { WATCHED.store(on, Relaxed); }

#[derive(Default)]
pub struct Ear { number: usize }
impl Ear {
    pub fn hear(&mut self, [l, r]: [f32; 2], rate: u32) {
        if !WATCHED.load(Relaxed) { return; }
        if self.number == 0 { self.number = EARS.fetch_add(1, Relaxed) + 1; PER_SECOND.store(rate.max(8000), Relaxed); }
        if self.number != EARS.load(Relaxed) { return; }
        let pack = |v: f32| (v.clamp(-1., 1.) * 32767.) as i16 as u16 as u32;
        let at = HEAD.load(Relaxed);
        RING[at % KEPT].store(pack(l) << 16 | pack(r), Relaxed);
        HEAD.store(at.wrapping_add(1), Release);
    }
}
fn sample(at: usize) -> f32 {
    let v = RING[at % KEPT].load(Relaxed);
    ((v >> 16) as u16 as i16 as f32 + v as u16 as i16 as f32) / 65534.
}

/// How many parts the heard pitches are split into, each as wide to the ear as the next.
pub const BANDS: usize = 64;
/// The places one moment is drawn with: the bands, and smooth curves between them.
pub const WIDE: usize = 256;
/// How many moments are remembered, and how many there are in a second.
pub const ROWS: usize = 128;
pub const PACE: f32 = 30.;
const LONG: usize = 4096;
const SHORT: usize = 1024;

/// Follows the sound and keeps what it was like.
pub struct Watcher {
    long: Fourier,
    short: Fourier,
    /// Where in the samples it reads.
    at: f64,
    /// Every band now, 0 to 1.
    pub bands: [f32; BANDS],
    /// The loudest it was of late, in decibels.
    top: f32,
    /// The moments as they are drawn, `WIDE` values each, in a ring. The one after `head` is now.
    pub rows: Vec<f32>,
    /// How many moments there have been.
    pub head: f32,
    /// Low, middle and high, and all of it over the last seconds.
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub full: f32,
    /// A beat: 1 as it strikes, then it fades.
    pub beat: f32,
    usual: f32,
    buffer: Vec<C>,
    drift: f32,
}
impl Default for Watcher {
    fn default() -> Self {
        Self { long: Fourier::new(LONG), short: Fourier::new(SHORT), at: 0., bands: [0.; BANDS], top: -38., rows: vec![0.; WIDE * ROWS], head: 0., low: 0., mid: 0., high: 0., full: 0., beat: 0., usual: 0., buffer: vec![C::default(); LONG], drift: 0. }
    }
}

/// Where a band begins, in hertz.
fn edge(band: usize) -> f32 { 38. * (15_000f32 / 38.).powf(band as f32 / BANDS as f32) }

impl Watcher {
    /// Goes on by `dt` seconds with the sound that left `delay` seconds ago.
    pub fn listen(&mut self, dt: f32, delay: f32) {
        let rate = PER_SECOND.load(Relaxed) as f64;
        let head = HEAD.load(Acquire) as f64;
        // Sound is made in gulps, so it reads on evenly a little behind and is only steered.
        let goal = head - (0.045 + delay.max(0.) as f64) * rate;
        self.at += dt as f64 * rate;
        let off = goal - self.at;
        if off.abs() > 0.2 * rate { self.at = goal; } else { self.at += off * 0.06; }
        let end = self.at.min(head).max(0.) as usize;
        // So long ago that it was written over, or nothing came for a while: silence.
        let stale = self.at > head + 0.05 * rate || end < LONG || head as usize - end.min(head as usize) + LONG > KEPT;
        self.step(dt, rate as f32, &|back| if stale { 0. } else { sample(end - back) });
    }
    /// Goes on by `dt` seconds. `sound` gives the sample that many before now.
    pub fn step(&mut self, dt: f32, rate: f32, sound: &dyn Fn(usize) -> f32) {
        // The short look is quick, as drums are, and the long one tells low notes apart.
        let mut power = [0f32; BANDS];
        let split = 500.;
        for (size, below) in [(LONG, true), (SHORT, false)] {
            let mut weight = 0.;
            for i in 0..size {
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * (i as f32 + 0.5) / size as f32).cos();
                weight += w * w;
                self.buffer[i] = C(sound(size - i) * w, 0.);
            }
            if below { &self.long } else { &self.short }.forward(&mut self.buffer[..size]);
            let bin = rate / size as f32;
            let of = |i: usize, b: &[C]| { let c = b[i.min(size / 2 - 1)]; (c.0 * c.0 + c.1 * c.1) * 2. / (weight * size as f32) };
            for (band, out) in power.iter_mut().enumerate() {
                let (from, to) = (edge(band), edge(band + 1));
                if (from < split) != below { continue; }
                let (a, b) = (from / bin, to / bin);
                // A band narrower than a step takes its share of it.
                *out = if b - a < 1.5 {
                    let m = (a + b) * 0.5; let i = m.floor();
                    (of(i as usize, &self.buffer) * (1. - (m - i)) + of(i as usize + 1, &self.buffer) * (m - i)) * (b - a).max(0.35)
                } else { (a.round() as usize..b.round() as usize).map(|i| of(i, &self.buffer)).sum() };
            }
        }
        // High notes carry less and are heard as well.
        let loud: [f32; BANDS] = std::array::from_fn(|i| 10. * (power[i] + 1e-9).log10() + 8. * i as f32 / BANDS as f32);
        let most = loud.iter().copied().fold(-90., f32::max);
        // Quiet songs fill the picture too, but silence doesn't.
        self.top = if most > self.top { self.top + (most - self.top) * (1. - (-dt * 6.).exp()) } else { (self.top - 1.1 * dt).max(-46.) };
        let now: [f32; BANDS] = std::array::from_fn(|i| {
            let v = ((loud[i] - self.top + 36.) / 36.).clamp(0., 1.08);
            // Some way between what the ear takes it for and what stands out on a screen.
            v * v * (1.6 - 0.6 * v)
        });
        self.take(dt, now);
    }
    /// For music that isn't heard here: slow swells that only belong to the time.
    pub fn dream(&mut self, dt: f32, playing: bool) {
        if playing { self.drift += dt; }
        let t = self.drift;
        let now = std::array::from_fn(|i| {
            let x = i as f32 / BANDS as f32;
            if !playing { return 0.; }
            let swell = 0.5 + 0.5 * (t * 0.9 + x * 7.).sin() * (t * 0.37 - x * 4.).cos();
            (0.12 + 0.34 * swell * (0.6 + 0.4 * (t * 1.7 + x * 19.).sin())) * (1. - 0.45 * x)
        });
        self.take(dt, now);
    }
    fn take(&mut self, dt: f32, now: [f32; BANDS]) {
        for (band, new) in self.bands.iter_mut().zip(now) {
            let rate = if new > *band { 38. } else { 7.5 };
            *band += (new - *band) * (1. - (-dt * rate).exp());
        }
        let mean = |from: usize, to: usize| self.bands[from..to].iter().sum::<f32>() / (to - from) as f32;
        (self.low, self.mid, self.high) = (mean(0, 16), mean(16, 42), mean(42, BANDS));
        let all = mean(0, BANDS);
        self.full += (all - self.full) * (1. - (-dt * 0.9).exp());
        // A beat is a jump of the low end over what it usually is.
        let kick = now[2..13].iter().sum::<f32>() / 11.;
        let over = kick - self.usual;
        self.usual += over * (1. - (-dt * if over > 0. { 5. } else { 9. }).exp());
        self.beat = (self.beat * (-dt * 5.5).exp()).max((over * 2.6 - 0.15).clamp(0., 1.));
        let row = self.curve();
        let before = self.head as usize;
        self.head += dt * PACE;
        // The numbers stay small enough to be exact.
        if self.head > 64. * ROWS as f32 { self.head -= 32. * ROWS as f32; }
        let after = self.head as usize;
        // Moments that were passed over get what is now, and the next one is written anew until it is over.
        for i in (if after < before { after } else { before + 1 })..=after + 1 { self.rows[i % ROWS * WIDE..][..WIDE].copy_from_slice(&row); }
    }
    /// The bands as a smooth curve.
    fn curve(&self) -> [f32; WIDE] {
        let of = |i: i32| self.bands[i.clamp(0, BANDS as i32 - 1) as usize];
        std::array::from_fn(|n| {
            let x = (n as f32 + 0.5) / WIDE as f32 * BANDS as f32 - 0.5;
            let (i, t) = (x.floor() as i32, x - x.floor());
            // Cubic, without corners.
            let (a, b, c, d) = (of(i - 1), of(i), of(i + 1), of(i + 2));
            ((1. - t).powi(3) * a + (3. * t * t * t - 6. * t * t + 4.) * b + (-3. * t * t * t + 3. * t * t + 3. * t + 1.) * c + t * t * t * d) / 6.
        })
    }
    /// Something is still seen of the last sound.
    pub fn moves(&self) -> bool { self.full > 0.004 || self.bands.iter().any(|b| *b > 0.004) }
}

/// A few bars of made-up music, for previews, which play none: drums, a bass and plucked chords.
pub fn sample_music(t: f32) -> f32 {
    use std::f32::consts::TAU;
    let (beat, bar) = (0.5, 2.);
    let pitch = |n: f32| 440. * ((n - 69.) / 12.).exp2();
    let chord = [[45., 57., 60., 64., 71.], [41., 57., 60., 65., 72.], [48., 55., 60., 64., 67.], [43., 55., 59., 62., 69.]][(t / bar) as usize % 4];
    let noise = |x: f32| { let v = (x * 12.9898).sin() * 43758.547; (v - v.floor()) * 2. - 1. };
    let k = t % beat;
    let kick = 0.55 * (-k * 9.).exp() * (TAU * (48. * k + 2.6 * (1. - (-k * 32.).exp()))).sin();
    let s = (t + beat) % (2. * beat);
    let snare = 0.16 * (-s * 17.).exp() * (noise(t) + (TAU * 190. * s).sin());
    let h = t % (beat * 0.5);
    let hat = 0.07 * (-h * 60.).exp() * (noise(t) - noise(t - 1. / 48_000.));
    let bass = 0.2 * (-(t % (beat * 0.75)) * 3.).exp() * { let a = TAU * pitch(chord[0]) * t; a.sin() + 0.4 * (2. * a).sin() + 0.2 * (3. * a).sin() };
    let e = beat * 0.5;
    let pluck: f32 = (0..3).map(|n| {
        let born = (t / e).floor() - n as f32;
        if born < 0. { return 0.; }
        let (age, f) = (t - born * e, pitch(chord[1 + (born as usize * 3 + 1) % 4] + if born as usize % 3 == 0 { 24. } else { 12. }));
        0.12 * (-age * 4.5).exp() * (1..7).map(|h| (TAU * f * h as f32 * age).sin() / h as f32 * (-age * h as f32 * 1.6).exp()).sum::<f32>()
    }).sum();
    let pad: f32 = chord[1..].iter().map(|n| { let a = TAU * pitch(*n) * t; 0.03 * (a.sin() + 0.5 * (2. * a).sin() + 0.3 * (4. * a).sin()) }).sum();
    kick + snare + hat + bass + pluck + pad
}
impl Watcher {
    /// As it is `at` seconds into the made-up music.
    pub fn sample(at: f32) -> Self {
        let (mut w, rate, pace) = (Self::default(), 48_000f32, 60f32);
        let from = (at - ROWS as f32 / PACE).max(0.);
        let first = (from * rate) as usize;
        let sound: Vec<f32> = (first..(at * rate) as usize + 1).map(|i| sample_music(i as f32 / rate)).collect();
        for frame in 1..=((at - from) * pace) as usize {
            let now = (frame as f32 / pace * rate) as usize;
            w.step(1. / pace, rate, &|back| if back > now { 0. } else { sound.get(now - back).copied().unwrap_or(0.) });
        }
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn play(w: &mut Watcher, seconds: f32, sound: impl Fn(f32) -> f32) {
        let rate = 48_000.;
        for frame in 0..(seconds * 60.) as usize { let now = (frame as f32 / 60. * rate) as usize; w.step(1. / 60., rate, &|back| if back > now { 0. } else { sound((now - back) as f32 / rate) }); }
    }
    fn highest(w: &Watcher) -> usize { (0..BANDS).max_by(|a, b| w.bands[*a].total_cmp(&w.bands[*b])).unwrap() }
    #[test]
    fn a_tone_stands_where_its_pitch_is() {
        for hertz in [90f32, 440., 3000., 9000.] {
            let mut w = Watcher::default();
            play(&mut w, 1., |t| 0.3 * (t * hertz * std::f32::consts::TAU).sin());
            let band = highest(&w);
            assert!(edge(band) * 0.85 < hertz && hertz < edge(band + 1) * 1.15, "{hertz} Hz in {band}: {}", edge(band));
            assert!(w.bands[band] > 0.7 && w.bands[(band + 20) % BANDS] < 0.15, "{:?}", w.bands);
        }
    }
    #[test]
    fn quiet_songs_fill_it_and_silence_does_not() {
        let mut w = Watcher::default();
        play(&mut w, 8., |t| 0.02 * (t * 440. * std::f32::consts::TAU).sin());
        assert!(w.bands[highest(&w)] > 0.55, "{}", w.bands[highest(&w)]);
        play(&mut w, 4., |_| 0.);
        assert!(!w.bands.iter().any(|b| *b > 0.01) && w.full < 0.05);
    }
    #[test]
    fn a_drum_is_a_beat() {
        let mut w = Watcher::default();
        let (mut on, mut off) = (0f32, 1f32);
        for frame in 0..360usize {
            let now = frame * 800;
            w.step(1. / 60., 48_000., &|back| { let t = now.saturating_sub(back) as f32 / 48_000.; let d = t % 0.5; 0.6 * (-d * 16.).exp() * (t * 60. * std::f32::consts::TAU).sin() });
            if frame > 180 { on = on.max(w.beat); off = off.min(w.beat); }
        }
        assert!(on > 0.6 && off < 0.25, "{on} {off}");
    }
    #[test]
    fn moments_are_kept_in_order() {
        let mut w = Watcher::default();
        for n in 0..90 { w.take(1. / 30., [if n < 60 { 0. } else { 1. }; BANDS]); }
        let ago = |rows: usize| w.rows[((w.head as usize + ROWS - rows) % ROWS) * WIDE + 9];
        assert!(ago(1) > 0.95 && ago(45) < 0.05 && ago(20) > 0.9, "{} {} {}", ago(1), ago(20), ago(45));
        // A long wait between two frames leaves no hole.
        w.take(0.4, [1.; BANDS]);
        assert!((0..12).all(|n| ago_of(&w, n) > 0.95));
        fn ago_of(w: &Watcher, rows: usize) -> f32 { w.rows[((w.head as usize + ROWS - rows) % ROWS) * WIDE + 9] }
    }
    #[test]
    fn samples_are_only_kept_while_someone_looks() {
        let mut ear = Ear::default();
        let before = HEAD.load(Relaxed);
        ear.hear([0.5, 0.5], 48_000);
        assert_eq!(HEAD.load(Relaxed), before);
        watch(true);
        for _ in 0..10 { ear.hear([0.5, -0.25], 48_000); }
        let mut next = Ear::default();
        next.hear([0.1, 0.1], 48_000);
        ear.hear([0.9, 0.9], 48_000);
        watch(false);
        let head = HEAD.load(Relaxed);
        assert!(head == before + 11 && (sample(head - 1) - 0.1).abs() < 1e-3 && (sample(head - 2) - 0.125).abs() < 1e-3);
    }
    /// Writes moments of the made-up music for trying shaders out: to the folder in SPECTRUM_DUMP.
    #[test]
    #[ignore = "writes files"]
    fn dump() {
        let Some(to) = std::env::var_os("SPECTRUM_DUMP") else { return };
        for (i, at) in [5.02f32, 9.27, 12.55].into_iter().enumerate() {
            let w = Watcher::sample(at);
            let mut out: Vec<f32> = vec![w.head, w.low, w.mid, w.high, w.full, w.beat, at, 0.];
            out.extend(&w.rows);
            std::fs::write(std::path::Path::new(&to).join(format!("{i}.f32")), out.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
            println!("{at}: {:?} {} {}", w.bands, w.beat, w.full);
        }
        // As many seconds of it as SPECTRUM_SECONDS says, 30 moments each, and its sound.
        let Some(long) = std::env::var("SPECTRUM_SECONDS").ok().and_then(|s| s.parse::<f32>().ok()) else { return };
        let (rate, pace) = (48_000f32, 60f32);
        let sound: Vec<f32> = (0..(long * rate) as usize).map(|i| sample_music(i as f32 / rate)).collect();
        let bytes = |v: &[f32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        std::fs::write(std::path::Path::new(&to).join("sound.f32"), bytes(&sound)).unwrap();
        let (mut w, mut out) = (Watcher::default(), Vec::new());
        for frame in 1..=(long * pace) as usize {
            let now = (frame as f32 / pace * rate) as usize;
            w.step(1. / pace, rate, &|back| if back > now { 0. } else { sound.get(now - back).copied().unwrap_or(0.) });
            if frame % 2 == 0 { out.extend(bytes(&[w.head, w.low, w.mid, w.high, w.full, w.beat, frame as f32 / pace, 0.])); out.extend(bytes(&w.rows)); }
        }
        std::fs::write(std::path::Path::new(&to).join("all.f32"), out).unwrap();
    }
}
