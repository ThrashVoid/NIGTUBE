//! Listens to the beginning or the end of a song for what is needed to go over from one song to
//! the next like a DJ would: where the sound really begins and ends, and where the beats and the
//! bars are. Takes the sound in as it is decoded and keeps only a small trace of it.
use crate::fourier::{C, Fourier};
use serde::{Deserialize, Serialize};

/// Samples looked at together, and from one look to the next, at 20 to 30 thousand a second.
const SIZE: usize = 512;
const HOP: usize = 128;
const BANDS: usize = 20;
/// Of those, the ones a kick drum and a bass are in.
const LOW: usize = 3;
/// Levels a second.
const LEVELS: usize = 20;
/// Slowest and fastest beat, in seconds.
const BEAT: (f64, f64) = (0.33, 0.9);

/// A steady beat.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beat {
    /// Seconds from one beat to the next.
    pub every: f64,
    /// Where a bar of four beats begins, in the song's seconds.
    pub bar: f64,
}
/// One end of a song. All places are in the song's own seconds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// Where the first sound is, and where the last one has died away.
    pub from: f64,
    pub to: f64,
    /// Until where it is about as loud as the rest: a song that fades out is over before its end.
    pub full: f64,
    pub beat: Option<Beat>,
}
impl Edge {
    /// It stops at once, rather than fading or ringing out.
    pub fn cold(&self) -> bool { self.to - self.full < 1.2 }
}

pub struct Ear {
    start: f64,
    channels: usize,
    rate: f64,
    /// Samples of the song that make one here, those gathered, and their sum.
    every: usize,
    have: usize,
    sum: f32,
    heard: Vec<f32>,
    fourier: Fourier,
    window: Vec<f32>,
    work: Vec<C>,
    /// The band each tone belongs to.
    band: Vec<usize>,
    bands: Vec<[f32; BANDS]>,
    frames: usize,
    power: f64,
    step: usize,
    levels: Vec<f32>,
}
impl Ear {
    /// `start`: where in the song the sound that is pushed begins.
    pub fn new(channels: usize, rate: u32, start: f64) -> Self {
        let (channels, rate) = (channels.max(1), rate.max(8000));
        let every = (rate as usize / 20_000).max(1);
        let slow = rate as f64 / every as f64;
        // Even steps of pitch from 30 Hz to 10 kHz, each at least one tone wide.
        let mut band = vec![BANDS; SIZE / 2];
        let (mut of, mut edge) = (0, 1usize);
        for b in 0..BANDS {
            let upto = 30. * (10_000f64 / 30.).powf((b + 1) as f64 / BANDS as f64);
            let next = ((upto / slow * SIZE as f64).round() as usize).max(edge + 1).min(SIZE / 2);
            for i in edge..next { band[i] = of; }
            edge = next;
            of += 1;
        }
        Self {
            start, channels, rate: rate as f64, every, have: 0, sum: 0., heard: Vec::with_capacity(SIZE), fourier: Fourier::new(SIZE),
            window: (0..SIZE).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos()).collect(),
            work: vec![C::default(); SIZE], band, bands: Vec::new(), frames: 0, power: 0., step: rate as usize / LEVELS, levels: Vec::new(),
        }
    }
    pub fn push(&mut self, sound: &[f32]) {
        for frame in sound.chunks_exact(self.channels) {
            self.power += frame.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / self.channels as f64;
            self.frames += 1;
            if self.frames % self.step == 0 {
                self.levels.push((10. * (self.power / self.step as f64).max(1e-10).log10()) as f32);
                self.power = 0.;
            }
            self.sum += frame.iter().sum::<f32>();
            self.have += 1;
            if self.have == self.every {
                self.heard.push(self.sum / (self.every * self.channels) as f32);
                (self.sum, self.have) = (0., 0);
                if self.heard.len() == SIZE { self.look(); }
            }
        }
    }
    fn look(&mut self) {
        for ((w, v), k) in self.work.iter_mut().zip(&self.heard).zip(&self.window) { *w = C(v * k, 0.); }
        self.fourier.forward(&mut self.work);
        let mut bands = [0f32; BANDS];
        for (c, b) in self.work.iter().zip(&self.band).skip(1) { if *b < BANDS { bands[*b] += c.0 * c.0 + c.1 * c.1; } }
        // As loudness is felt, and with what is below some −50 dB as good as silent.
        let full = (SIZE as f32 / 4.).powi(2);
        for b in &mut bands { *b = (1. + 1e5 * *b / full).ln(); }
        self.bands.push(bands);
        self.heard.drain(..HOP);
    }
    /// What was heard; nothing if it was silence.
    pub fn done(self) -> Option<Edge> {
        let secs = self.frames as f64 / self.rate;
        // Evened out over a third of a second.
        let level = |i: usize| { let s = &self.levels[i.saturating_sub(3)..(i + 4).min(self.levels.len())]; s.iter().sum::<f32>() / s.len() as f32 };
        let smooth: Vec<f32> = (0..self.levels.len()).map(level).collect();
        let mut sorted = smooth.clone();
        sorted.sort_by(f32::total_cmp);
        let body = *sorted.get(sorted.len() * 7 / 10)?;
        if body < -60. { return None; }
        let at = |i: usize| self.start + i as f64 / LEVELS as f64;
        let floor = (body - 38.).max(-58.);
        let from = at(self.levels.iter().position(|l| *l > floor)?);
        let to = at(self.levels.iter().rposition(|l| *l > floor)? + 1).min(self.start + secs);
        let full = at(smooth.iter().rposition(|l| *l > body - 9.)? + 1).clamp(from, to);
        Some(Edge { from, to, full, beat: self.beat() })
    }
    /// The seconds of the song an onset found at a step of `bands` is at.
    fn time(&self, step: f64) -> f64 { self.start + (step * HOP as f64 + SIZE as f64 * 0.5 - HOP as f64 * 0.5) * self.every as f64 / self.rate }
    fn beat(&self) -> Option<Beat> {
        let per = self.rate / self.every as f64 / HOP as f64;
        let n = self.bands.len();
        if (n as f64) < 12. * per { return None; }
        // How much louder each band has become.
        let rise = |t: usize, bands: std::ops::Range<usize>| -> f32 { if t < 2 { 0. } else { bands.map(|b| (self.bands[t][b] - self.bands[t - 2][b]).max(0.)).sum() } };
        let all = sharpen((0..n).map(|t| rise(t, 0..BANDS)).collect(), per);
        let low = sharpen((0..n).map(|t| rise(t, 0..LOW)).collect(), per);
        let hits: Vec<f32> = all.iter().zip(&low).map(|(a, l)| a + l * 0.8).collect();
        let mean = hits.iter().sum::<f32>() / n as f32;
        if mean <= 0. { return None; }
        // How alike the song is to itself a beat later.
        let most = ((BEAT.1 * 4. * per) as usize + 2).min(n / 2);
        let alike: Vec<f32> = (0..most).map(|lag| hits[lag..].iter().zip(&hits).map(|(a, b)| (a - mean) * (b - mean)).sum::<f32>() / (n - lag) as f32).collect();
        let near = |lag: f64| { let i = lag as usize; if i + 1 >= most { return 0.; } let f = (lag - i as f64) as f32; alike[i] * (1. - f) + alike[i + 1] * f };
        let fits = |every: f64| -> f32 {
            let lag = every * per;
            // Most songs have between 90 and 150 beats a minute.
            let usual = (-0.5 * ((every / 0.5).log2() / 0.55).powi(2)).exp() as f32;
            (near(lag) + near(lag * 2.) * 0.8 + near(lag * 4.) * 0.8 + near(lag * 3.) * 0.3) * usual
        };
        let steps = ((BEAT.1 - BEAT.0) * per * 2.) as usize;
        let tries: Vec<(f64, f32)> = (0..=steps).map(|i| { let every = BEAT.0 + i as f64 / (per * 2.); (every, fits(every)) }).collect();
        let mut peaks: Vec<_> = (1..tries.len() - 1).filter(|i| tries[*i].1 > 0. && tries[*i].1 >= tries[i - 1].1 && tries[*i].1 > tries[i + 1].1).map(|i| tries[i]).collect();
        peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (rough, _) = *peaks.first()?;
        // Then exactly: the tempo at which all hits of the whole stretch fall on the same spot.
        let span = n as f64;
        let fine = rough / span / 3.;
        let width = (rough * 0.012 / fine) as i64;
        let (every, _) = (-width..=width).map(|i| rough + i as f64 * fine).map(|every| (every, fold(&hits, every * per, 0..n).1)).max_by(|a, b| a.1.total_cmp(&b.1))?;
        let (place, height) = fold(&hits, every * per, 0..n);
        // Every beat has to stand out, and the first and second half must agree on where it is.
        let clear = height / mean;
        let apart = |a: f64, b: f64| { let d = (a - b).abs() % (every * per); d.min(every * per - d) / per };
        let halves = [fold(&hits, every * per, 0..n / 2).0, fold(&hits, every * per, n / 2..n).0];
        crate::trace::log("beats", format_args!("{:.2} bpm, clear {clear:.2}, halves {:.0} ms apart", 60. / every, apart(halves[0], halves[1]) * 1000.));
        if clear < 3.2 || apart(halves[0], halves[1]) > 0.022 { return None; }
        let bar = self.bar(place, every * per, &low);
        Some(Beat { every, bar: self.time(bar) })
    }
    /// The step at which a bar begins, going by where chords change and the bass comes in.
    fn bar(&self, place: f64, every: f64, low: &[f32]) -> f64 {
        let n = self.bands.len();
        let beats = ((n as f64 - place) / every) as usize;
        let sound = |k: usize| -> [f32; BANDS] {
            // The part of a beat between the hits tells the chord.
            let (a, b) = ((place + (k as f64 + 0.2) * every) as usize, ((place + (k as f64 + 0.95) * every) as usize).min(n));
            let mut mean = [0.; BANDS];
            for t in a.min(b)..b { for (m, v) in mean.iter_mut().zip(&self.bands[t]) { *m += v / (b - a).max(1) as f32; } }
            mean
        };
        let sounds: Vec<_> = (0..beats).map(sound).collect();
        let mut news = vec![0f32; beats];
        for k in 1..beats { news[k] = sounds[k].iter().zip(&sounds[k - 1]).map(|(a, b)| (a - b).abs()).sum(); }
        let kicks: Vec<f32> = (0..beats).map(|k| { let t = (place + k as f64 * every).round() as usize; low[t.saturating_sub(2)..(t + 3).min(n)].iter().fold(0., |m: f32, v| m.max(*v)) }).collect();
        let usual = |v: &[f32]| (v.iter().sum::<f32>() / v.len().max(1) as f32).max(1e-6);
        let (a, b) = (usual(&news), usual(&kicks));
        let score = |j: usize| { let (sum, count) = (j..beats).step_by(4).fold((0., 0), |(s, c), k| (s + news[k] / a + 0.6 * kicks[k] / b, c + 1)); sum / count.max(1) as f32 };
        let best = (0..4).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(0);
        place + best as f64 * every
    }
}
/// Keeps what stands out from the moments around it, and brings it to a common size.
fn sharpen(rises: Vec<f32>, per: f64) -> Vec<f32> {
    let reach = (per * 0.25) as usize;
    let mut sums = vec![0f32; rises.len() + 1];
    for (i, v) in rises.iter().enumerate() { sums[i + 1] = sums[i] + v; }
    let mut out: Vec<f32> = rises.iter().enumerate().map(|(i, v)| {
        let (a, b) = (i.saturating_sub(reach), (i + reach + 1).min(rises.len()));
        (v - 1.2 * (sums[b] - sums[a]) / (b - a) as f32).max(0.)
    }).collect();
    let size = (out.iter().map(|v| v * v).sum::<f32>() / out.len().max(1) as f32).sqrt().max(1e-6);
    for v in &mut out { *v = (*v / size).min(4.); }
    out
}
/// Lays all beats of `every` steps over one another: the spot where the most hits fall, and how
/// many do.
fn fold(hits: &[f32], every: f64, part: std::ops::Range<usize>) -> (f64, f32) {
    let spots = every.ceil() as usize;
    let (mut sums, mut looks) = (vec![0f32; spots], vec![0f32; spots]);
    let (mut at, step) = ((part.start as f64 / every).fract() * spots as f64, spots as f64 / every);
    for hit in &hits[part] {
        // Shared between the two spots it lies between, so that no tempo fits by rounding alone.
        let (i, f) = (at as usize, at.fract() as f32);
        for (i, share) in [(i % spots, 1. - f), ((i + 1) % spots, f)] { sums[i] += hit * share; looks[i] += share; }
        at += step;
        if at >= spots as f64 { at -= spots as f64; }
    }
    for (sum, looks) in sums.iter_mut().zip(&looks) { *sum /= looks.max(0.5); }
    let at = |i: usize| sums[i % spots];
    // A hit is a few steps wide.
    let wide = |i: usize| (at(i + spots - 1) + 2. * at(i) + at(i + 1)) / 4.;
    let best = (0..spots).max_by(|a, b| wide(*a).total_cmp(&wide(*b))).unwrap_or(0);
    let (l, m, r) = (wide(best + spots - 1), wide(best), wide(best + 1));
    let off = if l + r < 2. * m { (0.5 * (l - r) / (l - 2. * m + r)) as f64 } else { 0. };
    ((best as f64 + off) * every / spots as f64, m)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub const RATE: u32 = 44100;
    /// A band: kick, snare, hi-hats, a bass line, chords that change with the bar and a voice
    /// that keeps to none of it. In stereo, `start` seconds of silence before the first bar.
    pub struct Band { pub bpm: f64, pub start: f64, pub bars: usize, pub drums: bool, pub tune: bool, pub key: f64 }
    impl Band {
        pub fn play(&self) -> Vec<f32> {
            let beat = 60. / self.bpm;
            let rate = RATE as f64;
            let secs = self.start + self.bars as f64 * 4. * beat;
            let mut noise = 12345u32;
            let mut hiss = move || { noise = noise.wrapping_mul(1664525).wrapping_add(1013904223); noise as f64 / u32::MAX as f64 * 2. - 1. };
            let tau = std::f64::consts::TAU;
            let (mut out, mut voice) = (Vec::new(), 0f64);
            for i in 0..(secs * rate) as usize {
                let t = i as f64 / rate - self.start;
                let calm = hiss() * 0.002;
                if t < 0. { out.extend([0f32; 2]); continue; }
                let (b, bar) = ((t / beat) as usize, (t / beat / 4.) as usize);
                let into = (t / beat).fract() * beat;
                let root = self.key * [1., 0.75, 0.8909, 1.3348][bar % 4];
                let mut v = calm;
                if self.drums {
                    if b % 2 == 0 { v += (tau * (50. * into + 4. * (1. - (-into * 40.).exp()))).sin() * (-into * 14.).exp() * 0.55; }
                    if b % 4 == 1 || b % 4 == 3 { v += (hiss() * 0.25 + (tau * 190. * into).sin() * 0.2) * (-into * 20.).exp(); }
                    let half = (t / beat * 2.).fract() * beat / 2.;
                    v += hiss() * 0.07 * (-half * 60.).exp();
                }
                if !self.tune { out.extend([v as f32; 2]); continue; }
                v += (tau * root * 0.5 * t).sin() * 0.14 * (1. - (-into * 80.).exp());
                let chord: f64 = [1., 1.26, 1.5, 2.].iter().map(|k| (tau * root * 2. * k * t).sin()).sum::<f64>() * 0.035;
                voice += (300. + 120. * (t * 1.7).sin() + 30. * (t * 31.).sin()) / rate;
                let sung = (0..5).map(|k| (tau * voice * (k + 1) as f64).sin() / (k + 1) as f64).sum::<f64>() * 0.07 * ((t * 0.83).sin() * 1.5).clamp(0., 1.);
                out.extend([(v + chord * 1.3 + sung) as f32, (v + chord * 0.7 + sung) as f32]);
            }
            out
        }
    }
    pub fn listen(sound: &[f32], start: f64) -> Option<Edge> {
        let mut ear = Ear::new(2, RATE, start);
        for block in sound.chunks(2048) { ear.push(block); }
        ear.done()
    }
    #[test]
    fn finds_the_beat_to_the_millisecond_and_the_bar() {
        for (bpm, start) in [(120., 0.5), (97.3, 0.), (128.4, 1.234), (84.7, 0.3), (174., 0.1)] {
            let sound = Band { bpm, start, bars: 16, drums: true, tune: true, key: 110. }.play();
            let edge = listen(&sound[..sound.len().min(RATE as usize * 60)], 10.).unwrap();
            let beat = edge.beat.unwrap_or_else(|| panic!("{bpm}: no beat"));
            let found = 60. / beat.every;
            let times = [1., 2., 0.5].into_iter().min_by(|a, b| (found * a / bpm - 1.).abs().total_cmp(&(found * b / bpm - 1.).abs())).unwrap();
            assert!((found * times / bpm - 1.).abs() < 4e-4, "{bpm}: found {found}");
            let every = 60. / bpm;
            let off = (beat.bar - 10. - start).rem_euclid(every);
            let off = if off > every / 2. { off - every } else { off };
            assert!(off.abs() < 0.008, "{bpm}: {:.1} ms off the beat", off * 1000.);
            if times == 1. {
                let bar = (beat.bar - 10. - start + every / 2.).rem_euclid(every * 4.);
                assert!(bar < every, "{bpm}: bar begins {:.1} beats late", bar / every);
            }
            assert!((edge.from - 10. - start).abs() < 0.06, "{bpm}: begins at {}", edge.from);
        }
    }
    #[test]
    fn says_nothing_about_music_without_a_beat() {
        assert_eq!(listen(&Band { bpm: 90., start: 0., bars: 1, drums: true, tune: true, key: 110. }.play(), 0.).unwrap().beat, None, "too short");
        // Held tones, and noise that comes and goes as it likes.
        let mut seed = 7u32;
        let (mut left, mut loud) = (0, 0f32);
        let sound: Vec<f32> = (0..RATE as usize * 30).flat_map(|i| {
            if left == 0 { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); left = 4000 + (seed >> 12) as usize % 40_000; loud = 0.3; }
            left -= 1; loud *= 0.9998;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = (seed as f32 / u32::MAX as f32 - 0.5) * loud + (i as f32 * 0.03).sin() * 0.1;
            [v, v]
        }).collect();
        assert_eq!(listen(&sound, 0.).unwrap().beat, None);
        assert_eq!(listen(&vec![0.; RATE as usize * 30], 0.), None, "silence");
    }
    #[test]
    fn tells_a_fade_from_a_cold_ending_and_leaves_silence_out() {
        let mut cold = Band { bpm: 120., start: 0., bars: 8, drums: true, tune: true, key: 110. }.play();
        let secs = cold.len() as f64 / 2. / RATE as f64;
        cold.extend(vec![0.; RATE as usize * 2 * 3]);
        let edge = listen(&cold, 100.).unwrap();
        assert!(edge.cold() && (edge.to - 100. - secs).abs() < 0.2, "{edge:?}");
        let mut faded = Band { bpm: 120., start: 0., bars: 16, drums: true, tune: true, key: 110. }.play();
        let (n, fade) = (faded.len(), RATE as usize * 2 * 10);
        for i in 0..fade { faded[n - fade + i] *= 10f32.powf(-50. * i as f32 / fade as f32 / 20.); }
        let edge = listen(&faded, 0.).unwrap();
        assert!(!edge.cold() && (22. ..26.).contains(&edge.full) && edge.to > 29., "{edge:?}");
    }
    #[test]
    #[ignore = "prints what is heard in the WAV file SKEWPLAY_BEATS, in stretches of 30 seconds"]
    fn hears_a_file() {
        let mut ears = Vec::new();
        let source = rodio::Decoder::new(std::io::BufReader::new(std::fs::File::open(std::env::var("SKEWPLAY_BEATS").unwrap()).unwrap())).unwrap();
        let (channels, rate) = (rodio::Source::channels(&source) as usize, rodio::Source::sample_rate(&source));
        let sound: Vec<f32> = source.collect();
        for (i, part) in sound.chunks(rate as usize * channels * 30).enumerate() {
            let started = std::time::Instant::now();
            let mut ear = Ear::new(channels, rate, i as f64 * 30.);
            ear.push(part);
            let edge = ear.done();
            println!("{}: {:?} bpm, {edge:?}, in {:?}", i * 30, edge.and_then(|e| e.beat).map(|b| 60. / b.every), started.elapsed());
            ears.push(edge);
        }
    }
}
