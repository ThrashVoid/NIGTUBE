//! Keeps a friend's player in step with the room. Small differences are made up by playing a
//! little faster or slower, which nobody hears; only large ones by a jump, which everybody would.
use std::collections::VecDeque;

/// Nobody hears less than this between two rooms, let alone two houses.
const CLOSE: f64 = 0.035;
const THERE: f64 = 0.012;
const FAR: f64 = 0.35;
/// The most the speed is changed by.
const MOST: f64 = 0.04;
/// Readings that have to agree, so that one that came late moves nothing.
const READINGS: usize = 5;
/// After a jump, what the player says needs this long to settle, and a player that isn't
/// SkewPlay's own longer. That one also can't be nudged, and tells its place only roughly.
const SETTLE: f64 = 0.7;
const SETTLE_ELSE: f64 = 6.;
const FAR_ELSE: f64 = 0.8;

#[derive(Debug, PartialEq)]
pub enum Step { Stay, Speed(f32), Jump(f64) }
#[derive(Default)]
pub struct Steady { readings: VecDeque<f64>, rests: f64, jumped: bool, lead: f64, trim: f64 }
impl Steady {
    /// The player was put somewhere at `time`, and readings mean nothing for a moment.
    pub fn moved(&mut self, time: f64) { self.readings.clear(); self.rests = time; self.jumped = true; }
    /// How far ahead to jump, since the sound needs a moment to go on.
    pub fn lead(&self) -> f64 { self.lead }
    pub fn trim(&self) -> f32 { (1. + self.trim) as f32 }
    /// The player is `off` seconds ahead of the room, by a clock that says `time`.
    pub fn step(&mut self, time: f64, off: f64, own: bool) -> Step {
        if !off.is_finite() || time - self.rests < if own { SETTLE } else { SETTLE_ELSE } { return Step::Stay; }
        if self.readings.len() == READINGS { self.readings.pop_front(); }
        self.readings.push_back(off);
        if self.readings.len() < READINGS { return Step::Stay; }
        let mut sorted: Vec<f64> = self.readings.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let off = sorted[READINGS / 2];
        // What is still missing after a jump is what the next one has to allow for.
        if std::mem::take(&mut self.jumped) && off.abs() < 3. { self.lead = (self.lead - off).clamp(0., 2.); }
        if off.abs() > if own { FAR } else { FAR_ELSE } { self.trim = 0.; return Step::Jump(self.lead); }
        if !own { return Step::Stay; }
        let close = if self.trim == 0. { CLOSE } else { THERE };
        let trim = if off.abs() < close || off * self.trim > 0. { 0. } else {
            // In steps, so that the speed isn't touched at every reading.
            ((-off / 2.).clamp(-MOST, MOST) * 200.).round().clamp(-8., 8.) / 200.
        };
        let trim = if trim == 0. && off.abs() >= close && off * self.trim <= 0. { -off.signum() * 0.005 } else { trim };
        if trim == self.trim { return Step::Stay; }
        self.trim = trim;
        Step::Speed(self.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A player that starts `off` and needs `slow` seconds after a jump. Returns how far off it
    /// is at the end, the jumps it took, and how often its speed changed.
    fn run(mut off: f64, slow: f64, noise: f64, own: bool, seconds: f64) -> (f64, usize, usize) {
        let (mut s, mut time, mut jumps, mut turns, mut n) = (Steady::default(), 10., 0, 0, 0_u32);
        s.moved(time);
        while time < 10. + seconds {
            time += 0.12;
            off += 0.12 * s.trim;
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            match s.step(time, off + noise * (n as f64 / u32::MAX as f64 - 0.5), own) {
                Step::Jump(lead) => { off = lead - slow; jumps += 1; s.moved(time); }
                Step::Speed(_) => turns += 1,
                Step::Stay => {}
            }
        }
        (off, jumps, turns)
    }
    #[test]
    fn a_player_gets_in_step_and_stays() {
        for off in [-0.3, -0.12, 0.08, 0.34] {
            let (left, jumps, turns) = run(off, 0., 0.01, true, 30.);
            assert!(left.abs() < 0.03 && jumps == 0 && turns < 12, "{off}: {left} {jumps} {turns}");
        }
        assert_eq!(run(0.02, 0., 0.02, true, 60.).2, 0, "close enough is left alone");
    }
    #[test]
    fn jumps_learn_how_long_the_sound_takes() {
        let (left, jumps, _) = run(-20., 1.2, 0.01, true, 30.);
        assert!(left.abs() < 0.05 && jumps == 2, "{left} {jumps}");
        // One that can't be nudged settles for about right, and doesn't jump about.
        let (left, jumps, turns) = run(5., 0.9, 0.3, false, 120.);
        assert!(left.abs() < 0.8 && jumps <= 2 && turns == 0, "{left} {jumps}");
    }
    #[test]
    fn one_late_reading_moves_nothing() {
        let mut s = Steady::default();
        for i in 0..40 { assert_eq!(s.step(10. + i as f64 * 0.12, if i == 20 || i == 21 { 2. } else { 0. }, true), Step::Stay); }
    }
}
