//! The room's clock, which is the host's, as each friend's app knows it. Both clocks run on; only
//! how far they are apart has to be found out, from messages that take their time on the way.
use std::collections::VecDeque;
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
struct Sample { trip: f64, apart: f64 }
pub struct Clock { start: Instant, samples: VecDeque<Sample> }
impl Default for Clock { fn default() -> Self { Self { start: Instant::now(), samples: VecDeque::new() } } }
impl Clock {
    /// Seconds on this computer's own clock.
    pub fn own(&self) -> f64 { self.start.elapsed().as_secs_f64() }
    /// Seconds on the room's.
    pub fn now(&self) -> f64 { self.own() + self.apart() }
    /// The one that was least held up on its way is nearest the truth.
    fn best(&self) -> Option<Sample> { self.samples.iter().copied().min_by(|a, b| a.trip.total_cmp(&b.trip)) }
    fn apart(&self) -> f64 { self.best().map_or(0., |s| s.apart) }
    /// Seconds a message takes there and back.
    #[cfg(test)]
    pub fn trip(&self) -> Option<f64> { self.best().map(|s| s.trip) }
    /// A question sent at `sent` by the own clock was answered at `there` by the room's.
    pub fn heard(&mut self, sent: f64, there: f64) { let back = self.own(); self.add(sent, there, back); }
    fn add(&mut self, sent: f64, there: f64, back: f64) {
        let trip = back - sent;
        if !(0. ..30.).contains(&trip) || !there.is_finite() { return; }
        // Old ones go, as clocks drift apart by some milliseconds an hour.
        if self.samples.len() >= 20 { self.samples.pop_front(); }
        self.samples.push_back(Sample { trip, apart: there - (sent + back) * 0.5 });
    }
    /// Another host, another clock.
    pub fn forget(&mut self) { self.samples.clear(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_up_messages_do_not_move_the_clock() {
        let mut c = Clock::default();
        // The room's clock is 100 s ahead. Most answers are held up on the way back.
        for (i, held) in [0.4, 0.09, 0.9, 0.3, 0.004, 0.25].into_iter().enumerate() {
            let sent = i as f64;
            c.add(sent, sent + 100. + 0.05, sent + 0.1 + held);
        }
        assert!((c.apart() - 100.).abs() < 0.005, "{}", c.apart());
        assert!((c.trip().unwrap() - 0.104).abs() < 1e-9);
        c.add(5., f64::NAN, 5.01);
        c.add(9., 1., 8.);
        assert_eq!(c.samples.len(), 6);
        c.forget();
        assert_eq!(c.trip().is_none(), c.apart() == 0.);
    }
}
