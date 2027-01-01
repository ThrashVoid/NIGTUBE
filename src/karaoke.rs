//! Turns the singer down. A voice is almost always mixed to the middle of a recording, and most
//! instruments are spread to its sides: every moment is taken apart into its tones, and what is
//! the same left and right is taken out of those a voice is made of. The bass and the top, which
//! are in the middle too, stay. What can't be told apart goes with the voice: a snare in the
//! middle gets softer, and a voice with a lot of echo leaves some of it behind.
use crate::fourier::{C, Fourier};

const SIZE: usize = 4096;
const HOP: usize = SIZE / 4;

pub struct Singer { fourier: Fourier, window: Vec<f32>, rate: f32, heard: Vec<[f32; 2]>, sum: Vec<[f32; 2]>, waiting: Vec<[f32; 2]>, mask: Vec<f32>, work: Vec<C>, /** Of the silence before the first sound, still to be left out. */ skip: usize, running: bool, /** How far the voice is out. */ out: f32 }
impl Singer {
    pub fn new(rate: u32) -> Self {
        Self {
            fourier: Fourier::new(SIZE), rate: rate as f32, heard: Vec::new(), sum: Vec::new(), waiting: Vec::new(), mask: Vec::new(), work: Vec::new(), skip: 0, running: false, out: 0.,
            window: (0..SIZE).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos()).collect(),
        }
    }
    /// Frames that were taken in and haven't come out.
    pub fn held(&self) -> usize { if self.running { SIZE - HOP - self.skip.min(SIZE - HOP) + self.waiting.len() } else { 0 } }
    pub fn reset(&mut self) { self.running = false; self.waiting.clear(); self.out = 0.; }
    /// Sound in stereo, and how much of the voice goes, from 0 to 1. `end`: nothing comes after it.
    pub fn process(&mut self, sound: &mut Vec<f32>, less: f32, end: bool) {
        if !self.running {
            if less <= 0. { return; }
            self.running = true;
            self.skip = SIZE - HOP;
            self.heard.clear(); self.heard.resize(SIZE, [0.; 2]);
            self.sum.clear(); self.sum.resize(SIZE, [0.; 2]);
            self.mask.clear(); self.mask.resize(SIZE / 2 + 1, 0.);
            self.work.resize(SIZE, C::default());
        }
        self.waiting.extend(sound.chunks_exact(2).map(|f| [f[0], f[1]]));
        sound.clear();
        // The silence that pushes the last sound out isn't part of the song.
        let silence = if end { let n = self.held(); let whole = self.waiting.len() + SIZE - HOP; let whole = whole.next_multiple_of(HOP); self.waiting.resize(whole, [0.; 2]); self.held() - n } else { 0 };
        let mut at = 0;
        while self.waiting.len() - at >= HOP {
            if less <= 0. && self.out < 0.001 && !end { break; }
            self.step(at, less, sound);
            at += HOP;
        }
        self.waiting.drain(..at);
        if less <= 0. && self.out < 0.001 && !end {
            // The voice is back: the rest goes as it came.
            let rest = self.heard[HOP + self.skip.min(SIZE - HOP)..].iter().chain(&self.waiting).flatten();
            sound.extend(rest);
            self.reset();
        }
        if end { let more = self.held(); sound.truncate(sound.len().saturating_sub((silence.saturating_sub(more)) * 2)); self.reset(); }
    }
    fn step(&mut self, at: usize, less: f32, sound: &mut Vec<f32>) {
        self.heard.copy_within(HOP.., 0);
        self.heard[SIZE - HOP..].copy_from_slice(&self.waiting[at..at + HOP]);
        // Both sides at once: one as the real part, one as the imaginary.
        for ((w, f), k) in self.work.iter_mut().zip(&self.heard).zip(&self.window) { *w = C(f[0] * k, f[1] * k); }
        self.fourier.forward(&mut self.work);
        for i in 1..SIZE / 2 {
            let (a, b) = (self.work[i], self.work[SIZE - i]);
            let l = C((a.0 + b.0) * 0.5, (a.1 - b.1) * 0.5);
            let r = C((a.1 + b.1) * 0.5, (b.0 - a.0) * 0.5);
            let hz = i as f32 * self.rate / SIZE as f32;
            let voice = ramp(hz, 110., 190.) * (1. - 0.75 * ramp(hz, 9000., 13000.));
            // 1 where both sides are the same, 0 where they have nothing in common.
            let power = l.0 * l.0 + l.1 * l.1 + r.0 * r.0 + r.1 * r.1;
            let alike = if power > 1e-12 { 2. * (l.0 * r.0 + l.1 * r.1) / power } else { 0. };
            let goal = voice * ramp(alike, 0.55, 0.93);
            self.mask[i] += (goal - self.mask[i]) * if goal > self.mask[i] { 0.7 } else { 0.45 };
            let m = self.mask[i];
            let middle = C((l.0 + r.0) * 0.5 * m, (l.1 + r.1) * 0.5 * m);
            // What is left is what the sides differ by.
            let (l, r) = (C(l.0 - middle.0, l.1 - middle.1), C(r.0 - middle.0, r.1 - middle.1));
            self.work[i] = C(l.0 - r.1, l.1 + r.0);
            self.work[SIZE - i] = C(l.0 + r.1, r.0 - l.1);
        }
        self.fourier.back(&mut self.work);
        for ((s, w), k) in self.sum.iter_mut().zip(&self.work).zip(&self.window) { s[0] += w.0 * k / 1.5; s[1] += w.1 * k / 1.5; }
        let from = self.out;
        self.out += (less.clamp(0., 1.) - self.out).clamp(-0.12, 0.12);
        for i in 0..HOP {
            if self.skip > 0 { self.skip -= 1; continue; }
            let out = from + (self.out - from) * i as f32 / HOP as f32;
            for side in 0..2 { let dry = self.heard[i][side]; sound.push(dry + (self.sum[i][side] - dry) * out); }
        }
        self.sum.copy_within(HOP.., 0);
        self.sum[SIZE - HOP..].fill([0.; 2]);
    }
}
fn ramp(v: f32, from: f32, to: f32) -> f32 { let t = ((v - from) / (to - from)).clamp(0., 1.); t * t * (3. - 2. * t) }

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: u32 = 48000;
    /// A tone in the middle and one on the left.
    fn song(frames: usize) -> Vec<f32> { (0..frames).flat_map(|i| { let t = i as f32 / RATE as f32 * std::f32::consts::TAU; let (voice, side, bass) = ((t * 440.).sin() * 0.3, (t * 1300.).sin() * 0.2, (t * 60.).sin() * 0.2); [voice + side + bass, voice + bass] }).collect() }
    fn run(pieces: &[(usize, f32)]) -> Vec<f32> {
        let whole = song(pieces.iter().map(|p| p.0).sum());
        let (mut singer, mut out, mut at) = (Singer::new(RATE), Vec::new(), 0);
        for (i, (frames, less)) in pieces.iter().enumerate() {
            for part in whole[at * 2..(at + frames) * 2].chunks(700) { let mut part = part.to_vec(); singer.process(&mut part, *less, false); out.append(&mut part); }
            at += frames;
            if i + 1 == pieces.len() { let mut last = Vec::new(); singer.process(&mut last, *less, true); out.append(&mut last); }
            else { assert_eq!(out.len() / 2 + singer.held(), at); }
        }
        out
    }
    /// How much of a tone is on one side.
    fn tone(sound: &[f32], side: usize, hz: f32) -> f32 {
        let (mut a, mut b, n) = (0., 0., sound.len() / 2);
        for i in 0..n { let t = i as f32 / RATE as f32 * std::f32::consts::TAU * hz; a += sound[i * 2 + side] * t.sin(); b += sound[i * 2 + side] * t.cos(); }
        (a * a + b * b).sqrt() * 2. / n as f32
    }
    #[test]
    fn the_voice_goes_and_the_rest_stays() {
        let out = run(&[(96000, 1.)]);
        assert_eq!(out.len(), 96000 * 2);
        let calm = &out[48000..48000 + 96000];
        assert!(tone(calm, 0, 440.) < 0.02 && tone(calm, 1, 440.) < 0.02, "{}", tone(calm, 0, 440.));
        assert!(tone(calm, 0, 1300.) > 0.17 && tone(calm, 0, 60.) > 0.18 && tone(calm, 1, 60.) > 0.18);
    }
    #[test]
    fn nothing_is_lost_when_it_goes_on_and_off() {
        let whole = song(30000 + 60000 + 60000);
        let out = run(&[(30000, 0.), (60000, 1.), (60000, 0.)]);
        assert_eq!(out.len(), whole.len());
        // Before and after it is the song itself, to the sample.
        assert!(out[..58000].iter().zip(&whole).all(|(a, b)| a == b));
        assert!(out[230000..].iter().zip(&whole[230000..]).all(|(a, b)| a == b));
        // And no clicks between.
        assert!(out.chunks_exact(2).zip(out[2..].chunks_exact(2)).all(|(a, b)| (a[0] - b[0]).abs() < 0.12));
    }
}
