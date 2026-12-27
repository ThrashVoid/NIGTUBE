//! How hard the singer leans on a word, so that the lyrics can lean on it too. SkewPlay hears it
//! in the sound it plays: a voice is mostly in the middle of a recording, between 250 and 3500 Hz,
//! and a stressed word stands out from what came before it. Spotify's player keeps its sound to
//! itself, so there only the timing and spelling of the words tell.
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

/// Steps a second, and how many are kept, for outputs that sound late.
const RATE: usize = 50;
const KEPT: usize = 64;
static HEARD: [AtomicU32; KEPT] = [const { AtomicU32::new(0) }; KEPT];
static STEP: AtomicUsize = AtomicUsize::new(0);

/// The stress heard `delay` seconds ago, from 0 to 1.
pub fn heard(delay: f32) -> f32 {
    let back = ((delay.max(0.) * RATE as f32) as usize).min(KEPT - 2);
    f32::from_bits(HEARD[(STEP.load(Relaxed) + KEPT - back) % KEPT].load(Relaxed))
}
fn tell(stress: f32) {
    let next = (STEP.load(Relaxed) + 1) % KEPT;
    HEARD[next].store(stress.to_bits(), Relaxed);
    STEP.store(next, Relaxed);
}

/// Listens to the sound on its way out.
pub struct Listener { low: [f32; 2], high: [f32; 2], soft: [f32; 2], frames: usize, size: usize, sum: [f32; 2], usual: f32, spread: f32, steps: u32 }
impl Listener {
    pub fn new(rate: u32) -> Self {
        let pole = |hz: f32| 1. - (-std::f32::consts::TAU * hz / rate.max(8000) as f32).exp();
        Self { low: [0.; 2], high: [0.; 2], soft: [pole(250.), pole(3500.)], frames: 0, size: (rate as usize / RATE).max(1), sum: [0.; 2], usual: -60., spread: 3., steps: 0 }
    }
    pub fn hear(&mut self, frame: [f32; 2]) { if let Some(stress) = self.step(frame) { tell(stress); } }
    fn step(&mut self, [l, r]: [f32; 2]) -> Option<f32> {
        // The middle of the recording and its sides, without the bass and the hiss.
        for (i, v) in [(l + r) * 0.5, (l - r) * 0.5].into_iter().enumerate() {
            self.low[i] += (v - self.low[i]) * self.soft[0];
            self.high[i] += (v - self.low[i] - self.high[i]) * self.soft[1];
            self.sum[i] += self.high[i] * self.high[i];
        }
        self.frames += 1;
        if self.frames < self.size { return None; }
        let voice = (self.sum[0] - self.sum[1]).max(0.) / self.frames as f32;
        (self.frames, self.sum) = (0, [0.; 2]);
        let level = 10. * (voice + 1e-7).log10();
        // Compared with the last few seconds, quiet moments left out.
        if level < -52. { return Some(0.); }
        self.steps += 1;
        let ease = (1. / self.steps as f32).max(1. / (6. * RATE as f32));
        let over = level - self.usual;
        self.usual += over * ease;
        self.spread += (over.abs() - self.spread) * ease;
        if self.steps < RATE as u32 { return Some(0.); }
        Some(((over - self.spread * 0.9) / (self.spread * 1.6).max(2.5)).clamp(0., 1.))
    }
}

/// The words on the screen that are stressed or were a moment ago, by line and first letter.
#[derive(Default)]
pub struct Stressed(Vec<(usize, usize, f32)>);
impl Stressed {
    /// Moves on by `dt` seconds, with `now` the word being sung and how hard.
    pub fn step(&mut self, now: Option<(usize, usize, f32)>, dt: f32) {
        for w in &mut self.0 { if now.is_none_or(|n| (n.0, n.1) != (w.0, w.1)) { w.2 *= (-dt / 0.16).exp(); } }
        if let Some((line, from, goal)) = now {
            let i = self.0.iter().position(|w| (w.0, w.1) == (line, from)).unwrap_or_else(|| { self.0.push((line, from, 0.)); self.0.len() - 1 });
            let own = &mut self.0[i].2;
            // Up at once, down gently, so that it follows the voice without trembling.
            *own += (goal - *own) * (1. - (-dt / if goal > *own { 0.045 } else { 0.22 }).exp());
        }
        self.0.retain(|w| w.2 > 0.004 || now.is_some_and(|n| (n.0, n.1) == (w.0, w.1)));
    }
    pub fn of(&self, line: usize, from: usize) -> f32 { self.0.iter().find(|w| (w.0, w.1) == (line, from)).map_or(0., |w| w.2) }
    pub fn any(&self) -> bool { self.0.iter().any(|w| w.2 > 0.01) }
}

/// How much a word asks for stress by itself: held, in capitals, or shouted.
pub fn written(word: &str, line: &str, held: bool) -> f32 {
    let capitals = word.chars().filter(|c| c.is_uppercase()).count() > 1 && !word.chars().any(char::is_lowercase) && line.chars().any(char::is_lowercase);
    if held { 0.75 } else if capitals || word.ends_with('!') { 0.6 } else { 0. }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Stress over a tone in the middle that is `loud` between 4 and 4.4 seconds.
    fn listen(loud: f32, side: bool) -> (f32, f32) {
        let mut ear = Listener::new(48000);
        let (mut during, mut before) = (0f32, 0f32);
        for i in 0..48000 * 5 {
            let t = i as f32 / 48000.;
            // A voice is never quite steady.
            let own = 0.1 * (1. + 0.25 * (t * 19.).sin()) * if (4. ..4.4).contains(&t) { loud } else { 1. };
            let v = (t * 700. * std::f32::consts::TAU).sin();
            let beat = if side && (4. ..4.4).contains(&t) { 0.5 * (t * 900. * std::f32::consts::TAU).sin() } else { 0. };
            if let Some(s) = ear.step([v * own + beat, v * own - beat]) { if (4.05..4.4).contains(&t) { during = during.max(s); } else if t > 2. && t < 4. { before = before.max(s); } }
        }
        (during, before)
    }
    #[test]
    fn a_louder_word_is_stressed_and_an_even_voice_is_not() {
        let (during, before) = listen(2.2, false);
        assert!(during > 0.7 && before < 0.35, "{during} after {before}");
        assert!(listen(1., false).0 < 0.35);
        // Something loud at the sides isn't the singer.
        assert!(listen(1., true).0 < 0.35);
    }
    #[test]
    fn stress_moves_on_with_the_words() {
        let mut s = Stressed::default();
        for _ in 0..12 { s.step(Some((3, 0, 1.)), 1. / 60.); }
        assert!(s.of(3, 0) > 0.9);
        for _ in 0..12 { s.step(Some((3, 5, 0.5)), 1. / 60.); }
        assert!(s.of(3, 5) > 0.45 && s.of(3, 0) < 0.4 && s.of(3, 0) > 0.05);
        for _ in 0..120 { s.step(None, 1. / 60.); }
        assert!(!s.any());
    }
    #[test]
    fn written_stress() {
        assert!(written("NOW", "give it to me NOW", false) > 0. && written("NOW", "NOW", false) == 0. && written("I", "I am", false) == 0. && written("go", "go", true) > 0.);
    }
}
