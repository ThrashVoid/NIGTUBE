//! A song's sound on its way to the effects: brought to an even volume (see `levels`) and
//! played at the speed wanted, with or without its pitch. At another speed a song no longer runs
//! with the sound card's clock, so it keeps its own here. It also comes out at the sound card's
//! sample rate: rodio's own conversion starts over with every packet of a song and draws straight
//! lines between samples, which leaves noise only some 20 dB below the treble.
use crate::audio::Shape;
use crate::feed::{Got, Supply};
use crate::levels::{Level, Loudness};
use std::sync::{atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}}, Arc, OnceLock};
use std::time::{Duration, Instant};

/// How songs are to be played, shared with every song that sounds.
pub struct Control { speed: AtomicU32, keep_pitch: AtomicBool, even: AtomicBool, karaoke: AtomicU32 }
impl Control {
    pub fn new(shape: Shape) -> Self {
        Self { speed: AtomicU32::new(shape.speed.to_bits()), keep_pitch: AtomicBool::new(shape.keep_pitch), even: AtomicBool::new(shape.even), karaoke: AtomicU32::new(shape.karaoke.to_bits()) }
    }
    pub fn set(&self, shape: Shape) {
        self.speed.store(shape.speed.to_bits(), Relaxed);
        self.keep_pitch.store(shape.keep_pitch, Relaxed);
        self.even.store(shape.even, Relaxed);
        self.karaoke.store(shape.karaoke.to_bits(), Relaxed);
    }
    fn get(&self) -> Shape {
        Shape { speed: f32::from_bits(self.speed.load(Relaxed)), keep_pitch: self.keep_pitch.load(Relaxed), even: self.even.load(Relaxed), karaoke: f32::from_bits(self.karaoke.load(Relaxed)) }
    }
}
/// What a song tells the player: where it is, in its own seconds, and how loud it turned out.
#[derive(Default)]
pub struct Clock { position: AtomicU64, noted: AtomicU64, moves: AtomicU32, waiting: AtomicBool, lufs: AtomicU32, secs: AtomicU32, told: AtomicU64 }
/// Nanoseconds since the first look at this clock.
fn nanos() -> u64 { static START: OnceLock<Instant> = OnceLock::new(); START.get_or_init(Instant::now).elapsed().as_nanos() as u64 }
impl Clock {
    pub fn position(&self) -> f64 { f64::from_bits(self.position.load(Relaxed)) }
    /// The position, and how many seconds ago it was right. The sound card takes sound in gulps:
    /// between two of them `position` stands still, though the song goes on.
    pub fn reading(&self) -> (f64, f64) {
        loop {
            let noted = self.noted.load(Acquire);
            let position = self.position();
            if self.noted.load(Acquire) != noted { continue; }
            // Not heard from for longer than a gulp lasts: it was paused, or never began.
            let ago = nanos().saturating_sub(noted) as f64 / 1e9;
            return (position, if noted == 0 || ago > 0.25 { 0. } else { ago });
        }
    }
    /// The last move to another place that `position` knows about.
    pub fn moves(&self) -> u32 { self.moves.load(Acquire) }
    /// The song's sound isn't there yet.
    pub fn waiting(&self) -> bool { self.waiting.load(Relaxed) }
    fn set(&self, position: f64) { self.position.store(position.to_bits(), Release); self.noted.store(nanos(), Release); }
    /// How loud the song is was found out while it plays already.
    pub fn tell(&self, loudness: Loudness) { self.told.store((loudness.lufs.to_bits() as u64) << 32 | loudness.secs.to_bits() as u64, Relaxed); }
    fn told(&self) -> Option<Loudness> {
        if self.told.load(Relaxed) == 0 { return None; }
        let told = self.told.swap(0, Relaxed);
        Some(Loudness { lufs: f32::from_bits((told >> 32) as u32), secs: f32::from_bits(told as u32) })
    }
    pub fn heard(&self) -> Option<Loudness> {
        let secs = f32::from_bits(self.secs.load(Relaxed));
        (secs > 0.).then(|| Loudness { lufs: f32::from_bits(self.lufs.load(Relaxed)), secs })
    }
}

/// Frames between two looks at the clock.
const TICK: usize = 128;
/// Frames over which sound dies away or comes back around a gap, so that it doesn't click.
const EASE: usize = 256;

pub struct SongSource<S> {
    source: S,
    control: Arc<Control>,
    clock: Arc<Clock>,
    channels: usize,
    /// Samples a second in the song, and as it leaves here.
    rate: u32,
    out_rate: u32,
    level: Level,
    stretch: Stretch,
    /// A little faster or slower than asked for, at the same pitch, to keep another song's beat.
    bend: f64,
    resample: Resample, singer: crate::karaoke::Singer,
    block: Vec<f32>,
    stretched: Vec<f32>,
    out: Vec<f32>,
    at: usize,
    /// Song seconds at the start and at the end of `out`.
    from: f64,
    to: f64,
    /// Where reading began, in seconds, and the frames read since.
    base: f64,
    read: u64,
    /// The song has no more sound; nothing is left here either.
    ended: bool,
    done: bool,
    /// The last frame that sounded, and the frames since a gap in the song.
    last: Vec<f32>,
    back: usize,
}
impl<S: Supply> SongSource<S> {
    /// `out_rate`: the sample rate of the sound card. `known`: how loud the song is, if it is.
    pub fn new(source: S, out_rate: u32, control: Arc<Control>, clock: Arc<Clock>, known: Option<Loudness>) -> Self {
        let (channels, rate) = (source.channels(), source.rate());
        let even = control.get().even;
        Self {
            level: Level::new(channels, rate, even, known),
            stretch: Stretch::new(channels, rate),
            bend: 1.,
            resample: Resample::new(channels),
            singer: crate::karaoke::Singer::new(out_rate.max(1)),
            source, control, clock, channels, rate, out_rate: out_rate.max(1),
            block: Vec::new(), stretched: Vec::new(), out: Vec::new(), at: 0,
            from: 0., to: 0., base: 0., read: 0, ended: false, done: false,
            last: vec![0.; channels], back: EASE,
        }
    }
    pub fn bend(&mut self, by: f64) { self.bend = by; }
    /// Where in the song the next frame is from, in its seconds.
    pub fn place(&self) -> f64 { if self.out.is_empty() { self.to } else { self.from + (self.to - self.from) * (self.at as f64 / self.out.len() as f64) } }
    /// Gets the first piece ready without playing it: false while there is none.
    pub fn prime(&mut self) -> bool {
        if self.at < self.out.len() { return true; }
        self.fill();
        if !self.clock.waiting() { return true; }
        // The silence that stands in for sound on its way needn't be heard.
        self.out.clear();
        (self.at, self.back) = (0, EASE);
        false
    }
    /// The next frame, brought to two channels.
    pub fn frame(&mut self) -> Option<[f32; 2]> {
        let first = self.next()?;
        match self.channels {
            1 => Some([first; 2]),
            2 => Some([first, self.next()?]),
            n => {
                let mut all = [first, 0., 0., 0., 0., 0., 0., 0.];
                for i in 1..n { let v = self.next()?; if let Some(slot) = all.get_mut(i) { *slot = v; } }
                // Front, centre, then those behind; the deep one is left out, as it is usually.
                let (centre, back) = if n >= 5 { (all[2], [all[n - 2], all[n - 1]]) } else if n == 3 { (all[2], [0.; 2]) } else { (0., [all[2], all[3]]) };
                Some([0, 1].map(|i| (all[i] + (centre + back[i]) * std::f32::consts::FRAC_1_SQRT_2) * 0.6))
            }
        }
    }
    /// Song seconds that go by in a second.
    pub fn speed(&self) -> f64 { self.control.get().speed as f64 * self.bend }
    pub fn out_rate(&self) -> u32 { self.out_rate }
    /// The song goes on somewhere else.
    fn moved(&mut self, moves: u32, place: f64) {
        self.level.reset();
        self.stretch.reset();
        self.resample.reset();
        self.singer.reset();
        (self.base, self.read, self.ended, self.from, self.to) = (place, 0, false, place, place);
        self.clock.set(place);
        self.clock.moves.store(moves, Release);
        self.back = 0;
    }
    /// Quiet for a moment, after the last sound has died away. The song stands still.
    fn gap(&mut self) {
        self.back = 0;
        self.from = self.to;
        for i in 1..=EASE {
            let left = 1. - i as f32 / EASE as f32;
            self.out.extend(self.last.iter().map(|v| v * left));
        }
        self.last.fill(0.);
    }
    /// Sound that follows a gap comes back gently.
    fn ease(&mut self) {
        if self.back < EASE {
            for frame in self.out.chunks_exact_mut(self.channels) {
                if self.back == EASE { break; }
                self.back += 1;
                for v in frame { *v *= self.back as f32 / EASE as f32; }
            }
        }
        if let Some(frame) = self.out.rchunks_exact(self.channels).next() { self.last.copy_from_slice(frame); }
    }
    /// The next piece of sound.
    fn fill(&mut self) {
        self.out.clear();
        self.at = 0;
        self.from = self.to;
        let shape = self.control.get();
        let speed = shape.speed as f64;
        self.stretch.speed = if shape.keep_pitch { speed } else { 1. } * self.bend;
        self.resample.set(if shape.keep_pitch { 1. } else { speed } * self.rate as f64 / self.out_rate as f64);
        self.level.set(shape.even);
        if let Some(loudness) = self.clock.told() { self.level.tell(loudness, self.to - self.base < 1.5); }
        while self.out.is_empty() && !self.done {
            self.done = self.ended;
            self.block.clear();
            match self.source.read(&mut self.block) {
                Got::Sound => {}
                Got::End => self.ended = true,
                Got::Moved(moves, place) => {
                    self.done = false;
                    self.moved(moves, place);
                    // Whatever sounded until now ends here.
                    if self.last.iter().any(|v| *v != 0.) { self.gap(); return; }
                    continue;
                }
                Got::Waiting => { self.clock.waiting.store(true, Relaxed); self.gap(); return; }
            }
            self.clock.waiting.store(false, Relaxed);
            self.read += (self.block.len() / self.channels) as u64;
            self.level.process(&mut self.block, self.ended);
            self.stretched.clear();
            self.stretch.push(&self.block, self.ended, &mut self.stretched);
            self.resample.push(&self.stretched, self.ended, &mut self.out);
            if self.channels == 2 { self.singer.process(&mut self.out, shape.karaoke, self.ended); }
        }
        let singing = self.singer.held() as f64 / self.out_rate as f64 * self.rate as f64 * speed * self.bend;
        let waiting = self.level.held() as f64 + self.stretch.held() + self.resample.held() * self.stretch.speed + singing;
        self.to = self.base + ((self.read as f64 - waiting) / self.rate as f64).max(0.);
        self.ease();
        if let Some(l) = self.level.heard() {
            self.clock.lufs.store(l.lufs.to_bits(), Relaxed);
            self.clock.secs.store(l.secs.to_bits(), Relaxed);
        }
    }
}
impl<S: Supply> Iterator for SongSource<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.at == self.out.len() {
            if !self.done { self.fill(); }
            if self.out.is_empty() || self.at == self.out.len() { self.clock.set(self.to); return None; }
        }
        if self.at % (TICK * self.channels) == 0 { self.clock.set(self.from + (self.to - self.from) * (self.at as f64 / self.out.len() as f64)); }
        self.at += 1;
        Some(self.out[self.at - 1])
    }
}
impl<S: Supply> rodio::Source for SongSource<S> {
    // The song never changes its format, but a player that is told so would go on reading the
    // next song with this one's: a short span lets it notice.
    fn current_span_len(&self) -> Option<usize> { Some(if self.done && self.at == self.out.len() { 0 } else { 1024 * self.channels - self.at % self.channels }) }
    fn channels(&self) -> u16 { self.channels as u16 }
    fn sample_rate(&self) -> u32 { self.out_rate }
    /// Songs move through their `Feed`, which doesn't keep anyone waiting.
    fn total_duration(&self) -> Option<Duration> { None }
}

/// Changes the speed of sound but not its pitch: takes pieces of the song at another pace than
/// it lays them down, each where it fits the one before best, and fades between them (WSOLA).
struct Stretch {
    channels: usize,
    rate: u32,
    speed: f64,
    /// Sound still to be used, from where the song is now.
    input: Vec<f32>,
    /// What followed the last piece in the song, to fade the next one in over. Empty while
    /// sound passes through untouched.
    tail: Vec<f32>,
    /// The part of a frame the last step was short of.
    carry: f64,
    /// How far behind the song's place pieces are taken from, in frames.
    lead: f64,
    overlap: usize,
}
impl Stretch {
    fn new(channels: usize, rate: u32) -> Self {
        Self { channels, rate, speed: 1., input: Vec::new(), tail: Vec::new(), carry: 0., lead: 0., overlap: (rate as usize / 100).max(1) }
    }
    fn reset(&mut self) { self.input.clear(); self.tail.clear(); (self.carry, self.lead) = (0., 0.); }
    fn held(&self) -> f64 { (self.input.len() / self.channels) as f64 - self.lead }
    /// Frames in one piece, and how far around its place a better fit is looked for: long pieces
    /// for slow playing, where they repeat, and short ones for fast.
    fn lengths(&self) -> (usize, usize) {
        let t = ((self.speed - 0.5) / 1.5).clamp(0., 1.);
        let frames = |ms: f64| (ms * self.rate as f64 / 1000.) as usize;
        (frames(90. - 50. * t).max(3 * self.overlap), frames(20. - 5. * t).max(1))
    }
    fn push(&mut self, new: &[f32], ended: bool, out: &mut Vec<f32>) {
        let ch = self.channels;
        if self.speed == 1. && self.tail.is_empty() && self.input.is_empty() { out.extend_from_slice(new); return; }
        self.input.extend_from_slice(new);
        while self.speed != 1. {
            let (piece, reach) = self.lengths();
            // Inside a piece the song runs at its own speed, and a piece may begin later than
            // its place. Taken from this much further back, notes are on time on average.
            let lead = reach as f64 * 0.5 + (1. - self.speed) * (piece - self.overlap) as f64 * 0.5;
            let step = (self.speed * (piece - self.overlap) as f64 + self.carry + self.lead - lead).max(0.);
            if self.input.len() / ch < (piece + reach).max(step.ceil() as usize) { break; }
            let start = if self.tail.is_empty() { 0 } else { self.best(reach) * ch };
            let (fade, end) = (self.overlap * ch, start + piece * ch);
            if self.tail.is_empty() { out.extend_from_slice(&self.input[start..end - fade]); } else {
                self.fade(start, out);
                out.extend_from_slice(&self.input[start + fade..end - fade]);
            }
            self.tail.clear();
            self.tail.extend_from_slice(&self.input[end - fade..end]);
            (self.carry, self.lead) = (step.fract(), lead);
            self.input.drain(..step as usize * ch);
        }
        if self.speed != 1. && !ended { return; }
        // Back to the song's own speed, or its last moments: join it where it fits, and from
        // there on it passes through.
        if !self.tail.is_empty() {
            let (_, reach) = self.lengths();
            let room = (self.input.len() / ch).saturating_sub(self.overlap);
            if room < reach && !ended { return; }
            if self.input.len() < self.tail.len() { out.append(&mut self.tail); } else {
                let start = self.best(reach.min(room)) * ch;
                self.fade(start, out);
                self.input.drain(..start + self.overlap * ch);
            }
        }
        out.append(&mut self.input);
        self.reset();
    }
    /// The tail fading out while the piece that begins at `start` fades in.
    fn fade(&self, start: usize, out: &mut Vec<f32>) {
        for (i, (old, new)) in self.tail.chunks_exact(self.channels).zip(self.input[start..].chunks_exact(self.channels)).enumerate() {
            let t = (i as f32 + 0.5) / self.overlap as f32;
            let into = t * t * (3. - 2. * t);
            out.extend(old.iter().zip(new).map(|(o, n)| o + (n - o) * into));
        }
    }
    /// The frame, up to `reach`, from which the song looks most like the tail. Looked for roughly
    /// at a quarter of the sample rate, then exactly around the best place.
    fn best(&self, reach: usize) -> usize {
        const COARSE: usize = 4;
        let ch = self.channels;
        let thin = |v: &[f32], by: usize| -> Vec<f32> { v.chunks_exact(by * ch).map(|c| c.iter().sum()).collect() };
        let look = |tail: &[f32], song: &[f32], from: usize, to: usize, middle: f32| {
            let mut best = (from, f32::MIN);
            for at in from..=to {
                let Some(piece) = song.get(at..at + tail.len()) else { break };
                let (mut like, mut power) = (0f32, 1e-9f32);
                for (a, b) in tail.iter().zip(piece) { like += a * b; power += b * b; }
                // Near-equal fits: the one closest to the middle keeps the beat steadier.
                let off = (at as f32 - middle) / middle.max(1.);
                let score = like / power.sqrt();
                let score = score - score.abs() * 0.05 * off * off;
                if score > best.1 { best = (at, score); }
            }
            best.0
        };
        let song = &self.input[..((reach + self.overlap) * ch).min(self.input.len())];
        let rough = look(&thin(&self.tail, COARSE), &thin(song, COARSE), 0, reach / COARSE, reach as f32 / COARSE as f32 * 0.5) * COARSE;
        look(&thin(&self.tail, 1), &thin(song, 1), rough.saturating_sub(COARSE), (rough + COARSE).min(reach), reach as f32 * 0.5)
    }
}

/// Steps of the interpolation table between two samples.
const STEPS: usize = 128;
/// Frames kept before the current one for the interpolation to reach back to.
const BEHIND: usize = 48;
/// Changes the sample rate, or speed and pitch together like a record: reads between the samples
/// (windowed sinc), without the hiss that plain interpolation adds.
struct Resample {
    channels: usize,
    /// Song frames per frame that sounds.
    ratio: f64,
    /// The interpolation curve from its middle outward, and how many samples it reaches.
    curve: Vec<f32>,
    reach: usize,
    buffer: Vec<f32>,
    /// The next frame's place in `buffer`.
    at: f64,
}
impl Resample {
    fn new(channels: usize) -> Self { Self { channels, ratio: 1., curve: Vec::new(), reach: 0, buffer: Vec::new(), at: 0. } }
    fn reset(&mut self) { self.buffer.clear(); self.at = 0.; }
    fn held(&self) -> f64 { ((self.buffer.len() / self.channels) as f64 - self.at).max(0.) }
    fn set(&mut self, ratio: f64) {
        if ratio == self.ratio { return; }
        self.ratio = ratio;
        // Played faster, the highest notes would leave the audible range by folding back into
        // it: the curve widens to take them out.
        let cut = 0.95 / ratio.max(1.);
        self.reach = ((16. / cut).ceil() as usize).min(BEHIND - 2);
        let sinc = |x: f64| if x.abs() < 1e-9 { 1. } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
        self.curve = (0..=self.reach * STEPS + 1).map(|i| {
            let t = i as f64 / STEPS as f64;
            let edge = (t / self.reach as f64).min(1.);
            let window = 0.42 + 0.5 * (std::f64::consts::PI * edge).cos() + 0.08 * (2. * std::f64::consts::PI * edge).cos();
            (cut * sinc(cut * t) * window) as f32
        }).collect();
    }
    fn push(&mut self, new: &[f32], ended: bool, out: &mut Vec<f32>) {
        let ch = self.channels;
        self.buffer.extend_from_slice(new);
        let frames = self.buffer.len() / ch;
        if self.ratio == 1. {
            out.extend_from_slice(&self.buffer[(self.at.round() as usize).min(frames) * ch..]);
            self.at = frames as f64;
        }
        while self.ratio != 1. && if ended { self.at < frames as f64 } else { self.at as usize + self.reach < frames } {
            let (whole, part) = (self.at as usize, self.at.fract());
            let first = (whole + 1).saturating_sub(self.reach);
            let start = out.len();
            out.resize(start + ch, 0.);
            for (i, frame) in self.buffer[first * ch..(whole + self.reach + 1).min(frames) * ch].chunks_exact(ch).enumerate() {
                let far = ((first + i) as f64 - whole as f64 - part).abs() * STEPS as f64;
                let step = far as usize;
                if step + 1 >= self.curve.len() { continue; }
                let weight = self.curve[step] + (self.curve[step + 1] - self.curve[step]) * far.fract() as f32;
                for (sum, v) in out[start..].iter_mut().zip(frame) { *sum += v * weight; }
            }
            self.at += self.ratio;
        }
        let used = (self.at as usize).min(frames).saturating_sub(BEHIND);
        self.buffer.drain(..used * ch);
        self.at -= used as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;
    const RATE: u32 = 44100;
    /// A sound held in memory, which can be jumped around in, and can run dry.
    struct Sound { samples: Vec<f32>, at: usize, channels: usize, moves: u32, jump: Option<f64>, dry: usize }
    impl Sound { fn new(samples: Vec<f32>, channels: usize) -> Self { Self { samples, at: 0, channels, moves: 0, jump: None, dry: 0 } } }
    impl Supply for Sound {
        fn channels(&self) -> usize { self.channels }
        fn rate(&self) -> u32 { RATE }
        fn read(&mut self, out: &mut Vec<f32>) -> Got {
            if let Some(to) = self.jump.take() { self.moves += 1; self.at = (to * RATE as f64).round() as usize * self.channels; return Got::Moved(self.moves, to); }
            if self.dry > 0 { self.dry -= 1; return Got::Waiting; }
            if self.at >= self.samples.len() { return Got::End; }
            let end = (self.at + 700 * self.channels).min(self.samples.len());
            out.extend_from_slice(&self.samples[self.at..end]);
            self.at = end;
            Got::Sound
        }
    }
    fn tone(hz: f32, secs: f32) -> Vec<f32> {
        (0..(RATE as f32 * secs) as usize).flat_map(|i| { let v = (i as f64 * std::f64::consts::TAU * hz as f64 / RATE as f64).sin() as f32 * 0.4; [v, v * 0.5] }).collect()
    }
    /// A tune: a new note four times a second, each with overtones and its own decay.
    fn tune(secs: f32) -> Vec<f32> {
        (0..(RATE as f32 * secs) as usize).flat_map(|i| {
            let t = i as f64 / RATE as f64;
            let (note, into) = ((t * 4.) as usize, (t * 4.).fract() / 4.);
            let hz = [220., 277.2, 329.6, 440., 392., 329.6, 261.6, 293.7][note % 8];
            let v = (1..5).map(|k| (std::f64::consts::TAU * hz * k as f64 * into).sin() / k as f64).sum::<f64>() * (-into * 9.).exp() * (into * 400.).min(1.) * 0.3;
            [v as f32, v as f32 * 0.7]
        }).collect()
    }
    fn song(samples: Vec<f32>, speed: f32, keep_pitch: bool) -> (SongSource<Sound>, Arc<Control>, Arc<Clock>) {
        let control = Arc::new(Control::new(Shape { speed, keep_pitch, even: false, karaoke: 0. }));
        let clock = Arc::new(Clock::default());
        (SongSource::new(Sound::new(samples, 2), RATE, control.clone(), clock.clone(), None), control, clock)
    }
    fn left(samples: &[f32]) -> Vec<f32> { samples.iter().step_by(2).copied().collect() }
    /// The pitch, from how often the sound crosses zero.
    fn pitch(samples: &[f32]) -> f32 {
        let left = left(samples);
        let crossings: Vec<_> = left.windows(2).enumerate().filter(|(_, w)| w[0] < 0. && w[1] >= 0.).map(|(i, w)| i as f32 + w[0] / (w[0] - w[1])).collect();
        (crossings.len() - 1) as f32 * RATE as f32 / (crossings[crossings.len() - 1] - crossings[0])
    }
    /// The largest change in slope from one sample to the next: a click stands far out.
    fn roughness(samples: &[f32]) -> f32 { left(samples).windows(3).map(|w| (w[2] - 2. * w[1] + w[0]).abs()).fold(0., f32::max) }

    #[test]
    fn at_its_own_speed_a_song_is_untouched() {
        let sound = tune(3.);
        for keep_pitch in [true, false] {
            let (source, _, clock) = song(sound.clone(), 1., keep_pitch);
            assert_eq!(source.collect::<Vec<_>>(), sound);
            assert!((clock.position() - 3.).abs() < 1e-6);
        }
    }
    #[test]
    fn another_speed_keeps_the_pitch_or_moves_it() {
        for speed in [0.5f32, 0.75, 1.1, 1.25, 1.5, 2.] {
            let sound = tone(440., 3.);
            let (source, _, clock) = song(sound.clone(), speed, true);
            let out: Vec<_> = source.collect();
            let secs = out.len() as f32 / 2. / RATE as f32;
            assert!((secs - 3. / speed).abs() < 0.12, "{speed}×: {secs} s");
            assert!((pitch(&out) - 440.).abs() < 1.5, "{speed}×: {} Hz", pitch(&out));
            assert!(roughness(&out) < roughness(&sound) * 1.5, "{speed}×: a click, {} vs {}", roughness(&out), roughness(&sound));
            assert!((clock.position() - 3.).abs() < 1e-3, "{speed}×: ends at {}", clock.position());

            let (source, _, clock) = song(sound.clone(), speed, false);
            let out: Vec<_> = source.collect();
            assert!((out.len() as f32 / 2. / RATE as f32 - 3. / speed).abs() < 0.01);
            assert!((pitch(&out) - 440. * speed).abs() < 0.5, "{speed}×: {} Hz", pitch(&out));
            assert!((clock.position() - 3.).abs() < 1e-2);
        }
    }
    /// How far the noise is below a tone that should be alone, in dB, and the tone's peak.
    fn purity(out: &[f32], hz: f64, rate: f64) -> (f64, f64) {
        let w = std::f64::consts::TAU * hz / rate;
        // Take the tone out by least squares; what is left is the noise.
        let (mut ss, mut cc, mut sc, mut sy, mut cy, mut yy) = (0., 0., 0., 0., 0., 0.);
        for (i, v) in out.iter().enumerate() { let ((s, c), v) = ((w * i as f64).sin_cos(), *v as f64); ss += s * s; cc += c * c; sc += s * c; sy += s * v; cy += c * v; yy += v * v; }
        let det = ss * cc - sc * sc;
        let signal = ((sy * cc - cy * sc) * sy + (cy * ss - sy * sc) * cy) / det;
        (10. * (signal / (yy - signal).max(1e-12)).log10(), (signal / out.len() as f64 * 2.).sqrt())
    }
    #[test]
    fn like_a_record_it_stays_clean() {
        // A pure tone must come out as the pure tone of its new pitch, with nothing else.
        for (hz, speed) in [(1000f32, 1.25f32), (6000., 0.8), (9000., 1.5)] {
            let (source, _, _) = song(tone(hz, 1.), speed, false);
            let (db, peak) = purity(&left(&source.collect::<Vec<_>>())[4000..4000 + 16384], hz as f64 * speed as f64, RATE as f64);
            assert!(db > 70. && peak > 0.38, "{hz} Hz at {speed}×: noise {db:.0} dB down, peak {peak}");
        }
        // Played at double speed this one would be above hearing; it must not fold back.
        let (source, _, _) = song(tone(15000., 1.), 2., false);
        let out = left(&source.collect::<Vec<_>>());
        assert!(out[2000..20000].iter().all(|v| v.abs() < 0.004), "{}", out[2000..20000].iter().fold(0f32, |m, v| m.max(v.abs())));
    }
    #[test]
    fn meets_the_sound_card_at_its_own_sample_rate() {
        for (hz, out_rate) in [(1000f32, 48000u32), (8000., 48000), (15000., 48000), (1000., 96000), (10000., 32000)] {
            let clock = Arc::new(Clock::default());
            let control = Arc::new(Control::new(Shape { even: false, ..Default::default() }));
            let source = SongSource::new(Sound::new(tone(hz, 1.), 2), out_rate, control, clock.clone(), None);
            assert_eq!(source.sample_rate(), out_rate);
            let out = left(&source.collect::<Vec<_>>());
            assert!((out.len() as i64 - out_rate as i64).abs() <= 2, "{} frames for a second at {out_rate}", out.len());
            let (db, peak) = purity(&out[4000..4000 + 16384], hz as f64, out_rate as f64);
            assert!(db > 80. && (peak - 0.4).abs() < 0.01, "{hz} Hz to {out_rate}: noise {db:.0} dB down, peak {peak}");
            assert!((clock.position() - 1.).abs() < 1e-2);
        }
    }
    #[test]
    fn a_tune_keeps_its_beat() {
        // Notes must start where they should at the new speed: compare when each one is loudest.
        let onsets = |samples: &[f32]| -> Vec<f32> {
            let level: Vec<f32> = left(samples).chunks(221).map(|c| c.iter().map(|v| v * v).sum::<f32>()).collect();
            let mut found = Vec::new();
            for i in 4..level.len() - 1 { if level[i] > 3. * level[i - 4] && level[i] > 0.5 && found.last().is_none_or(|l| i - l > 12) { found.push(i); } }
            found.iter().map(|i| *i as f32 * 221. / RATE as f32).collect()
        };
        let original = onsets(&tune(10.));
        assert!(original.len() >= 36, "{}", original.len());
        for speed in [0.75f32, 1.25, 1.5] {
            let (source, _, _) = song(tune(10.), speed, true);
            let found = onsets(&source.collect::<Vec<_>>());
            let near = original.iter().filter(|t| found.iter().any(|f| (f - **t / speed).abs() < 0.02)).count();
            assert!(near * 10 >= original.len() * 9, "{speed}×: {near} of {} notes on the beat", original.len());
        }
    }
    #[test]
    fn changing_speed_while_playing_neither_clicks_nor_loses_the_place() {
        let sound = tune(12.);
        let limit = roughness(&sound) * 1.3;
        for keep_pitch in [true, false] {
            let (mut source, control, clock) = song(sound.clone(), 1., keep_pitch);
            let (mut out, mut expected) = (Vec::new(), 0.);
            for speed in [1f32, 1.25, 0.8, 2., 1.] {
                control.set(Shape { speed, keep_pitch, even: false, karaoke: 0. });
                let frames = RATE as usize * 3 / 2;
                out.extend(source.by_ref().take(frames * 2));
                expected += 1.5 * speed as f64;
                assert!((clock.position() - expected).abs() < 0.15, "{speed}×: at {} instead of {expected}", clock.position());
            }
            out.extend(source);
            assert!(roughness(&out) < limit * if keep_pitch { 1. } else { 2.2 }, "a click: {} over {limit}", roughness(&out));
            assert_eq!(out[out.len() - 20_000..], sound[sound.len() - 20_000..], "untouched again");
            assert!((clock.position() - 12.).abs() < 1e-6);
        }
    }
    #[test]
    fn jumping_moves_the_clock_and_doesnt_click() {
        let sound = tune(10.);
        let limit = roughness(&sound) * 1.5;
        for (speed, keep_pitch) in [(1., true), (1.5, true), (0.75, false)] {
            let (mut source, _, clock) = song(sound.clone(), speed, keep_pitch);
            let mut out: Vec<_> = source.by_ref().take(50_001).collect();
            source.source.jump = Some(6.);
            out.extend(source.by_ref().take(20_000));
            assert_eq!(clock.moves(), 1);
            assert!((clock.position() - 6.).abs() < 0.4, "at {}", clock.position());
            out.extend(source.by_ref());
            assert!(roughness(&out) < limit, "a click: {} over {limit}", roughness(&out));
            let rest = (out.len() - 50_001) as f32 / 2. / RATE as f32;
            assert!((rest - 4. / speed).abs() < 0.13, "{rest} s left at {speed}×");
            assert!((clock.position() - 10.).abs() < 1e-2);
        }
        // At its own speed, what follows is the song itself.
        let (mut source, _, _) = song(sound.clone(), 1., true);
        source.by_ref().take(9_000).for_each(drop);
        source.source.jump = Some(6.);
        let out: Vec<_> = source.collect();
        let tail = &sound[7 * RATE as usize * 2..];
        assert_eq!(&out[out.len() - tail.len()..], tail);
    }
    #[test]
    fn while_sound_is_missing_the_song_stands_still() {
        let sound = tune(6.);
        let limit = roughness(&sound) * 1.5;
        let (mut source, _, clock) = song(sound.clone(), 1., true);
        let mut out: Vec<_> = source.by_ref().take(RATE as usize * 4).collect();
        assert!(!clock.waiting() && (clock.position() - 2.).abs() < 0.02);
        source.source.dry = 100;
        let gap: Vec<_> = source.by_ref().take(20_000).collect();
        assert!(clock.waiting() && (clock.position() - 2.).abs() < 0.02, "at {}", clock.position());
        assert!(gap[4_000..].iter().all(|v| *v == 0.), "quiet");
        out.extend(gap);
        out.extend(source);
        assert!(!clock.waiting() && (clock.position() - 6.).abs() < 1e-6);
        assert!(roughness(&out) < limit, "a click: {} over {limit}", roughness(&out));
        assert_eq!(out[out.len() - 100_000..], sound[sound.len() - 100_000..], "nothing of the song is lost");
        assert_eq!(out.len(), sound.len() + 100 * EASE * 2);
    }
    #[test]
    fn mono_songs_and_very_short_ones_work() {
        let control = Arc::new(Control::new(Shape { speed: 1.5, keep_pitch: true, even: true, karaoke: 0. }));
        for length in [0, 1, 300, 5000, RATE as usize] {
            let clock = Arc::new(Clock::default());
            let samples: Vec<f32> = left(&tone(300., 1.)).into_iter().take(length).collect();
            let out: Vec<_> = SongSource::new(Sound::new(samples, 1), RATE, control.clone(), clock.clone(), None).collect();
            assert!(out.len() <= length && out.len() * 3 >= length, "{length} -> {}", out.len());
            assert!((clock.position() - length as f64 / RATE as f64).abs() < 1e-6);
        }
    }
}
