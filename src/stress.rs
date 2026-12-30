//! How hard the singer leans on a word, so that the lyrics can lean on it too. SkewPlay hears it
//! in the sound it plays: a voice is mostly in the middle of a recording, between 250 and 3500 Hz,
//! and a stressed word stands out from what came before it. Spotify's player keeps its sound to
//! itself, so there only the timing and spelling of the words tell.
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

/// Steps a second, and how many are kept, for outputs that sound late.
const RATE: usize = 50;
const KEPT: usize = 64;
static HEARD: [AtomicU32; KEPT] = [const { AtomicU32::new(0) }; KEPT];
static BEATS: [AtomicU32; KEPT] = [const { AtomicU32::new(0) }; KEPT];
static STEP: AtomicUsize = AtomicUsize::new(0);

/// The stress heard `delay` seconds ago, from 0 to 1.
pub fn heard(delay: f32) -> f32 { recall(&HEARD, delay) }
/// How hard the drums and the bass struck `delay` seconds ago, from 0 to 1.
pub fn beat(delay: f32) -> f32 { recall(&BEATS, delay) }
fn recall(kept: &[AtomicU32; KEPT], delay: f32) -> f32 {
    let back = ((delay.max(0.) * RATE as f32) as usize).min(KEPT - 2);
    f32::from_bits(kept[(STEP.load(Relaxed) + KEPT - back) % KEPT].load(Relaxed))
}
fn tell(stress: f32, beat: f32) {
    let next = (STEP.load(Relaxed) + 1) % KEPT;
    HEARD[next].store(stress.to_bits(), Relaxed);
    BEATS[next].store(beat.to_bits(), Relaxed);
    STEP.store(next, Relaxed);
}

/// Listens to the sound on its way out.
pub struct Listener { low: [f32; 2], high: [f32; 2], soft: [f32; 2], frames: usize, size: usize, sum: [f32; 2], usual: f32, spread: f32, steps: u32, bass: Bass }
/// The low end of the sound: its level now, how loud it usually is, and how hard it last struck.
#[derive(Default)]
struct Bass { deep: f32, pole: f32, sum: f32, usual: f32, loud: f32, beat: f32 }
impl Listener {
    pub fn new(rate: u32) -> Self {
        let pole = |hz: f32| 1. - (-std::f32::consts::TAU * hz / rate.max(8000) as f32).exp();
        Self { low: [0.; 2], high: [0.; 2], soft: [pole(250.), pole(3500.)], frames: 0, size: (rate as usize / RATE).max(1), sum: [0.; 2], usual: -60., spread: 3., steps: 0, bass: Bass { pole: pole(130.), ..Default::default() } }
    }
    pub fn hear(&mut self, frame: [f32; 2]) { if let Some(stress) = self.step(frame) { tell(stress, self.bass.beat); } }
    fn step(&mut self, [l, r]: [f32; 2]) -> Option<f32> {
        // The middle of the recording and its sides, without the bass and the hiss.
        for (i, v) in [(l + r) * 0.5, (l - r) * 0.5].into_iter().enumerate() {
            self.low[i] += (v - self.low[i]) * self.soft[0];
            self.high[i] += (v - self.low[i] - self.high[i]) * self.soft[1];
            self.sum[i] += self.high[i] * self.high[i];
        }
        self.bass.deep += ((l + r) * 0.5 - self.bass.deep) * self.bass.pole;
        self.bass.sum += self.bass.deep * self.bass.deep;
        self.frames += 1;
        if self.frames < self.size { return None; }
        let voice = (self.sum[0] - self.sum[1]).max(0.) / self.frames as f32;
        (self.frames, self.sum) = (0, [0.; 2]);
        self.bass.step();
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

impl Bass {
    /// Every fiftieth of a second: a beat is bass that is louder than it was just before, measured
    /// by how loud this song's bass gets.
    fn step(&mut self) {
        let now = (std::mem::take(&mut self.sum)).sqrt();
        self.loud = (self.loud * 0.9985).max(now);
        let over = (now - self.usual) / (self.loud * 0.45).max(0.02);
        self.usual += (now - self.usual) * if now > self.usual { 0.10 } else { 0.16 };
        self.beat = (self.beat * 0.86).max(over.clamp(0., 1.));
    }
}

struct Letter { line: usize, at: usize, force: f32, speed: f32 }
/// How hard each letter on the screen is being sung. The voice runs through a word and lifts the
/// letters it passes; each hangs on a spring of its own, so it is struck, overshoots a little and
/// falls back after the voice has moved on.
#[derive(Default)]
pub struct Stressed(Vec<Letter>);
/// The word being sung: its line, its letters from..to, the one the voice is on, and how hard.
pub struct Voice { pub line: usize, pub from: usize, pub to: usize, pub at: f32, pub force: f32 }
impl Stressed {
    pub fn step(&mut self, voice: Option<Voice>, dt: f32) {
        // How many letters away the voice is still felt.
        const REACH: f32 = 1.5;
        let felt = |line: usize, at: usize| voice.as_ref().filter(|v| v.line == line && (v.from..v.to).contains(&at)).map_or(0., |v| v.force * (-((at as f32 + 0.5 - v.at) / REACH).powi(2)).exp());
        if let Some(v) = &voice {
            for at in v.from..v.to { if felt(v.line, at) > 0.02 && !self.0.iter().any(|l| (l.line, l.at) == (v.line, at)) { self.0.push(Letter { line: v.line, at, force: 0., speed: 0. }); } }
        }
        for l in &mut self.0 {
            let goal = felt(l.line, l.at);
            // Struck fast, let go slowly.
            let (stiff, damp) = if goal > l.force { (1100., 0.5) } else { (130., 0.75) };
            let mut left = dt.min(0.1);
            while left > 0. {
                let h = left.min(1. / 240.);
                l.speed += (stiff * (goal - l.force) - 2. * damp * f32::sqrt(stiff) * l.speed) * h;
                l.force += l.speed * h;
                left -= h;
            }
            l.force = l.force.clamp(-0.15, 1.35);
        }
        self.0.retain(|l| l.force.abs() > 0.004 || l.speed.abs() > 0.05 || felt(l.line, l.at) > 0.02);
    }
    fn of(&self, line: usize, at: usize) -> f32 { self.0.iter().find(|l| (l.line, l.at) == (line, at)).map_or(0., |l| l.force) }
    /// The force on `count` letters of a line, from its letter `from` on. Empty when there is none.
    pub fn word(&self, line: usize, from: usize, count: usize) -> Vec<f32> {
        if !self.0.iter().any(|l| l.line == line && (from..from + count).contains(&l.at)) { return Vec::new(); }
        (from..from + count).map(|at| self.of(line, at)).collect()
    }
    pub fn any(&self) -> bool { !self.0.is_empty() }
}
/// The force at a place between letters, so that neighbours bulge as one piece.
pub fn at(forces: &[f32], place: f32) -> f32 {
    let of = |i: i32| if i < 0 { 0. } else { forces.get(i as usize).copied().unwrap_or(0.) };
    let (i, part) = ((place - 0.5).floor(), (place - 0.5).rem_euclid(1.));
    of(i as i32) * (1. - part) + of(i as i32 + 1) * part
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
    fn drums_are_beats_and_a_steady_bass_is_not() {
        let listen = |drum: bool| {
            let mut ear = Listener::new(48000);
            let (mut on, mut off) = (0f32, 0f32);
            for i in 0..48000 * 6 {
                let t = i as f32 / 48000.;
                let within = t % 0.5;
                let v = (t * 55. * std::f32::consts::TAU).sin() * if drum { 0.5 * (-within * 14.).exp() } else { 0.3 };
                if ear.step([v, v]).is_some() && t > 3. { if within < 0.08 { on = on.max(ear.bass.beat); } else if within > 0.4 { off = off.max(ear.bass.beat); } }
            }
            (on, off)
        };
        let (on, off) = listen(true);
        assert!(on > 0.7 && off < 0.35, "{on} and {off} between");
        assert!(listen(false).0 < 0.2);
    }
    #[test]
    fn stress_moves_on_with_the_words() {
        let mut s = Stressed::default();
        let sing = |s: &mut Stressed, at: f32, frames: usize| for _ in 0..frames { s.step(Some(Voice { line: 3, from: 0, to: 8, at, force: 1. }), 1. / 60.); };
        sing(&mut s, 1.5, 12);
        // The letter that is sung stands out, those beside it less, and far ones not.
        assert!(s.of(3, 1) > 0.9 && (0.4..0.95).contains(&s.of(3, 2)) && s.of(3, 6) < 0.02, "{:?}", s.word(3, 0, 8));
        assert!(s.of(4, 1) == 0. && s.word(3, 8, 3).is_empty());
        sing(&mut s, 6.5, 9);
        assert!(s.of(3, 6) > 0.8 && s.of(3, 1) < 0.6 && s.of(3, 1) > 0.02, "{:?}", s.word(3, 0, 8));
        for _ in 0..180 { s.step(None, 1. / 60.); }
        assert!(!s.any());
    }
    #[test]
    fn letters_bulge_as_one_piece() {
        let forces = [0., 1., 0.5];
        assert_eq!((at(&forces, 1.5), at(&forces, 2.), at(&forces, 3.), at(&forces, 9.), at(&[], 1.)), (1., 0.75, 0.25, 0., 0.));
    }
    #[test]
    fn written_stress() {
        assert!(written("NOW", "give it to me NOW", false) > 0. && written("NOW", "NOW", false) == 0. && written("I", "I am", false) == 0. && written("go", "go", true) > 0.);
    }
}
