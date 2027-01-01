//! Goes over from one song to the next. `plan` decides how, like a DJ: on the beat, for whole
//! bars, and out of the way of silence and slow fades. `Deck` carries it out, both songs in one
//! place, so that their beats meet to the sample. Only one song at a time has the bass: two kick
//! drums or bass lines at once sound muddy.
use crate::beats::Edge;
use crate::feed::Supply;
use crate::hold::Hold;
use crate::tempo::SongSource;
use std::sync::{atomic::{AtomicBool, Ordering::{Acquire, Release}}, Arc, Mutex};

/// How songs follow one another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    /// Fading over so many seconds, always the same.
    Fade(f64),
    /// As the two songs ask for.
    Smooth,
    /// Without a gap, and nothing changed: songs of an album.
    Follow,
}
/// Where and how the next song comes in. Places in the song that ends are in its own seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// Where the next song begins to sound, for how long the two sound together, and where the
    /// one that ends must be gone.
    pub from: f64,
    pub secs: f64,
    pub last: f64,
    /// Where the next song is started, in its seconds.
    pub start: f64,
    /// How much faster the next song plays until the other one is gone.
    pub bend: f64,
    /// Seconds from one bar to the next: a mix that can't begin in time waits for the next one.
    pub bar: f64,
    /// The part of the mix in which the bass goes over, in its middle. 0: with everything else.
    pub swap: f64,
}
/// The most a song's tempo is changed to meet another's.
const BEND: f64 = 1.08;
/// How long two songs sound together, if it can be chosen.
const TOGETHER: f64 = 8.;
/// Seconds over which a song gets back to its own tempo.
const GLIDE: f64 = 8.;
/// Where the bass ends.
const BASS: f32 = 170.;

/// Plans the way from a song of `length` seconds, whose end is `a`, to one that begins like `b`.
/// `None`: the next one starts once this one is over.
pub fn plan(style: Style, length: f64, a: Option<&Edge>, b: Option<&Edge>) -> Option<Plan> {
    let plain = |from: f64, secs: f64, start: f64| Plan { from, secs, last: from + secs, start, bend: 1., bar: 0., swap: 0. };
    if !length.is_finite() || length <= 0. { return None; }
    match style {
        // Further than any song goes: the next one begins when this one has ended.
        Style::Follow => return Some(plain(f64::INFINITY, 0., 0.)),
        Style::Fade(secs) => return (secs >= 0.5 && length > secs * 3. + 10.).then(|| plain(length - secs, secs, 0.)),
        Style::Smooth => {}
    }
    if length < 40. { return Some(plain(f64::INFINITY, 0., 0.)); }
    // An ending that doesn't belong to this length is of some other version of the song.
    let a = a.filter(|a| a.full > length * 0.5 && a.to < length + 3.);
    let start = b.map_or(0., |b| (b.from - 0.02).max(0.));
    let Some(a) = a else { return Some(Plan { swap: 0.3, ..plain(length - 5., 4., start) }) };
    let end = if a.cold() { a.to } else { a.full };
    if let Some((beat, next, edge)) = a.beat.zip(b.and_then(|b| b.beat)).zip(b).map(|((a, b), e)| (a, b, e)) {
        // A song may be counted at half or double its tempo.
        let bend = [0.5, 1., 2.].map(|times| next.every * times / beat.every).into_iter().min_by(|a, b| a.ln().abs().total_cmp(&b.ln().abs())).unwrap_or(1.);
        if (1. / BEND..=BEND).contains(&bend) {
            let bar = beat.every * 4.;
            let bars = [1., 2., 4., 8.].into_iter().min_by(|a, b| (a * bar / TOGETHER).ln().abs().total_cmp(&(b * bar / TOGETHER).ln().abs())).unwrap_or(4.);
            // A song that plays at full strength to its last moment isn't covered for long.
            let secs = bar * if a.cold() { (bars / 2f64).max(1.) } else { bars };
            let out = beat.bar + ((end + 0.15 - beat.bar) / bar).floor() * bar;
            // The next song's first bar; what it plays before that is heard as well.
            let long = next.every * 4.;
            let first = next.bar + ((edge.from - 0.06 - next.bar) / long).ceil() * long;
            let start = (edge.from - 0.02).clamp(0., first.max(0.));
            let from = out - secs - (first - start) / bend;
            return Some(Plan { from, secs: out - from, last: a.to.max(out), start, bend, bar, swap: beat.every / (out - from) });
        }
    }
    let secs = if a.cold() { 2.5 } else { 6. };
    let mut from = end - secs;
    // At least it begins with a bar.
    if let Some(beat) = a.beat { let bar = beat.every * 4.; from = beat.bar + ((from + 0.1 - beat.bar) / bar).floor() * bar; }
    Some(Plan { swap: 0.3, ..plain(from, end - from, start) })
}

/// The way to a deck that is playing.
pub struct Line<S> { next: Mutex<Option<(SongSource<S>, Plan)>>, news: AtomicBool, begun: AtomicBool, settle: AtomicBool }
impl<S> Default for Line<S> { fn default() -> Self { Self { next: Mutex::new(None), news: AtomicBool::new(false), begun: AtomicBool::new(false), settle: AtomicBool::new(false) } } }
impl<S> Line<S> {
    /// The song to go over to, in place of any that waits already.
    pub fn follow(&self, song: SongSource<S>, plan: Plan) {
        self.begun.store(false, Release);
        let before = self.next.hold().replace((song, plan));
        self.news.store(true, Release);
        drop(before);
    }
    /// The song that waited can be heard.
    pub fn begun(&self) -> bool { self.begun.load(Acquire) }
    /// Ends a mix that is going on within a moment: the new song is on its own.
    pub fn settle(&self) { self.settle.store(true, Release); }
}

struct Next<S> { song: SongSource<S>, plan: Plan, ready: bool, /** How far the mix is, from 0 to 1, and how much further with each frame. */ at: Option<(f64, f64)>, bass: [Bass; 2] }
/// What sounds: a song, and for a while the next one with it.
pub struct Deck<S> {
    song: SongSource<S>,
    next: Option<Next<S>>,
    line: Arc<Line<S>>,
    /// The tempo the song came in with, and how far it is on the way back to its own.
    glide: Option<(f64, f64)>,
    /// Turned down where two songs together are too loud for the output.
    gain: f32,
    mixing: bool,
    look: usize,
    rate: f64,
    held: Option<f32>,
    span: usize,
    over: bool,
}
/// Frames between two looks at what has changed.
const LOOK: usize = 64;
impl<S: Supply> Deck<S> {
    pub fn new(song: SongSource<S>, line: Arc<Line<S>>) -> Self {
        let rate = song.out_rate() as f64;
        Self { song, next: None, line, glide: None, gain: 1., mixing: false, look: 0, rate, held: None, span: 0, over: false }
    }
    fn attend(&mut self) {
        // One that is coming in already isn't interrupted.
        if self.next.as_ref().is_none_or(|n| n.at.is_none()) && self.line.news.swap(false, Acquire) {
            // Never waits: if the line is busy it is looked at again.
            match self.line.next.try_lock() {
                Ok(mut next) => if let Some((song, plan)) = next.take() {
                    self.next = Some(Next { song, plan, ready: false, at: None, bass: [Bass::new(self.rate), Bass::new(self.rate)] });
                },
                Err(_) => self.line.news.store(true, Release),
            }
        }
        if self.line.settle.swap(false, Acquire) {
            if let Some((at, step)) = self.next.as_mut().and_then(|n| n.at.as_mut()) { *step = step.max((1. - *at) / (0.12 * self.rate)); }
        }
        if let Some((bend, gone)) = &mut self.glide {
            *gone += LOOK as f64 / self.rate / GLIDE;
            if *gone >= 1. { self.song.bend(1.); self.glide = None; } else { self.song.bend(1. + (*bend - 1.) * (1. - *gone)); }
        }
        let place = self.song.place();
        if let Some(next) = self.next.as_mut().filter(|n| n.at.is_none() && !n.ready && (n.plan.from - place < 2. || n.plan.from == f64::INFINITY)) {
            next.song.bend(next.plan.bend);
            next.ready = next.song.prime();
        }
    }
    /// Whether the next song comes in with this frame. A place missed, because it wasn't ready
    /// or the song was moved, is made up for with the next bar.
    fn begins(&mut self) -> bool {
        let Some(next) = self.next.as_mut() else { return false };
        let (plan, place) = (&mut next.plan, self.song.place());
        if place < plan.from { return false; }
        let end = plan.from + plan.secs;
        if !next.ready || place - plan.from > 0.01 * self.song.speed().max(1.) {
            if plan.bar > 0. {
                while plan.from < place { plan.from += plan.bar; }
                // Not before the end any more: then without a beat, but still in time.
                if end - plan.from < 1. { *plan = Plan { bar: 0., from: place, secs: (plan.last - place).clamp(0.1, 2.5), ..*plan }; } else { plan.secs = end - plan.from; }
                return false;
            }
            plan.secs = (end.min(plan.last) - place).max(0.1);
            plan.from = place;
            if !next.ready { return false; }
        }
        let speed = self.song.speed().max(0.1);
        next.at = Some((0., 1. / (plan.secs / speed * self.rate).max(1.)));
        self.mixing = true;
        self.line.begun.store(true, Release);
        true
    }
    /// The next song has the output to itself.
    fn hand_over(&mut self) {
        let Some(next) = self.next.take() else { return };
        self.glide = (next.plan.bend != 1.).then_some((next.plan.bend, 0.));
        self.song = next.song;
        if next.at.is_none() { self.line.begun.store(true, Release); }
    }
    fn frame(&mut self) -> Option<[f32; 2]> {
        if self.look == 0 { self.attend(); self.look = LOOK; }
        self.look -= 1;
        if self.next.as_ref().is_some_and(|n| n.at.is_none()) { self.begins(); }
        let Some((next, (at, step))) = self.next.as_mut().and_then(|n| { let at = n.at?; Some((n, at)) }) else {
            let sound = match self.song.frame() {
                Some(sound) => sound,
                // Over, and the next song follows without a gap.
                None if self.next.is_some() => { self.hand_over(); self.song.frame()? }
                None => return None,
            };
            return Some(if self.mixing { self.tame(sound) } else { sound });
        };
        let (old, new) = (self.song.frame(), next.song.frame());
        if old.is_none() && new.is_none() { self.hand_over(); return None; }
        // Together they stay as loud as each is alone, above the bass and in it.
        let turn = |t: f64| { let (into, out) = (t.clamp(0., 1.) * std::f64::consts::FRAC_PI_2).sin_cos(); [out as f32, into as f32] };
        let high = turn(at);
        let low = if next.plan.swap > 0. { turn((at - 0.5) / next.plan.swap + 0.5) } else { high };
        let mut sum = [0f32; 2];
        for (i, sound) in [old, new].into_iter().enumerate() {
            let sound = sound.unwrap_or_default();
            let bass = next.bass[i].frame(sound);
            for c in 0..2 { sum[c] += sound[c] * high[i] + bass[c] * (low[i] - high[i]); }
        }
        let at = at + step;
        next.at = Some((at, step));
        if at >= 1. { self.hand_over(); }
        Some(self.tame(sum))
    }
    fn tame(&mut self, sound: [f32; 2]) -> [f32; 2] {
        let peak = sound[0].abs().max(sound[1].abs()) * self.gain;
        if peak > 1. && self.next.is_some() { self.gain /= peak; } else { self.gain += (1. - self.gain) * (5. / self.rate) as f32; }
        if self.gain > 0.9999 && self.next.is_none() { (self.gain, self.mixing) = (1., false); }
        sound.map(|v| v * self.gain)
    }
}
impl<S: Supply> Iterator for Deck<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.span = self.span.wrapping_add(1);
        if let Some(right) = self.held.take() { return Some(right); }
        let Some([left, right]) = self.frame() else { self.over = true; return None };
        self.held = Some(right);
        Some(left)
    }
}
impl<S: Supply> rodio::Source for Deck<S> {
    // Short, so that a player of several sounds notices when this one is over.
    fn current_span_len(&self) -> Option<usize> { Some(if self.over { 0 } else { 2048 - self.span % 2048 }) }
    fn channels(&self) -> u16 { 2 }
    fn sample_rate(&self) -> u32 { self.rate as u32 }
    fn total_duration(&self) -> Option<std::time::Duration> { None }
}

/// The bass in a sound (a second-order low-pass).
struct Bass { b: f32, a: [f32; 2], z: [[f32; 2]; 2] }
impl Bass {
    fn new(rate: f64) -> Self {
        let w = std::f32::consts::TAU * BASS / rate as f32;
        let alpha = w.sin() * std::f32::consts::FRAC_1_SQRT_2;
        let a0 = 1. + alpha;
        Self { b: (1. - w.cos()) / 2. / a0, a: [-2. * w.cos() / a0, (1. - alpha) / a0], z: [[0.; 2]; 2] }
    }
    fn frame(&mut self, sound: [f32; 2]) -> [f32; 2] {
        let (b, a) = (self.b, self.a);
        let mut out = [0.; 2];
        for ((x, z), out) in sound.into_iter().zip(&mut self.z).zip(&mut out) {
            let y = b * x + z[0];
            z[0] = 2. * b * x - a[0] * y + z[1];
            z[1] = b * x - a[1] * y;
            *out = y;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::Shape;
    use crate::beats::{tests::{listen, Band, RATE}, Beat};
    use crate::feed::Got;
    use crate::tempo::{Clock, Control};
    /// A sound held in memory. `dry`: how often it says that nothing is there yet.
    struct Sound { samples: Vec<f32>, at: usize, dry: usize, jump: Option<f64> }
    impl Supply for Sound {
        fn channels(&self) -> usize { 2 }
        fn rate(&self) -> u32 { RATE }
        fn read(&mut self, out: &mut Vec<f32>) -> Got {
            if let Some(to) = self.jump.take() { self.at = (to * RATE as f64) as usize * 2; return Got::Moved(1, to); }
            if self.dry > 0 { self.dry -= 1; return Got::Waiting; }
            if self.at >= self.samples.len() { return Got::End; }
            let end = (self.at + 2048).min(self.samples.len());
            out.extend_from_slice(&self.samples[self.at..end]);
            self.at = end;
            Got::Sound
        }
    }
    fn control(speed: f32) -> Arc<Control> { Arc::new(Control::new(Shape { speed, even: false, ..Default::default() })) }
    fn song(samples: &[f32], start: f64, dry: usize, control: &Arc<Control>) -> (SongSource<Sound>, Arc<Clock>) {
        let clock = Arc::new(Clock::default());
        (SongSource::new(Sound { samples: samples.to_vec(), at: 0, dry, jump: (start > 0.).then_some(start) }, RATE, control.clone(), clock.clone(), None), clock)
    }
    fn mixed(a: &[f32], b: &[f32], plan: Plan, dry: usize, speed: f32) -> Vec<f32> {
        let (line, control) = (Arc::new(Line::default()), control(speed));
        let deck = Deck::new(song(a, 0., 0, &control).0, line.clone());
        line.follow(song(b, plan.start, dry, &control).0, plan);
        let out: Vec<f32> = deck.collect();
        assert!(line.begun());
        out
    }
    fn secs(sound: &[f32]) -> f64 { sound.len() as f64 / 2. / RATE as f64 }
    fn at(t: f64) -> usize { (t * RATE as f64) as usize * 2 }
    /// Loudest change from one sample to the next but one; a click stands far out.
    fn rough(s: &[f32]) -> f32 { s.chunks_exact(2).collect::<Vec<_>>().windows(3).map(|w| (w[2][0] - 2. * w[1][0] + w[0][0]).abs()).fold(0., f32::max) }
    fn edges(a: &[f32], b: &[f32]) -> (Option<Edge>, Option<Edge>) {
        let from = (secs(a) - 45.).max(0.);
        (listen(&a[at(from)..], from), listen(&b[..b.len().min(at(30.))], 0.))
    }
    /// When the kick drum strikes, in seconds: where its sound has come up to a third of its peak.
    fn kicks(s: &[f32], from: f64) -> Vec<f64> {
        let mut deep = [Bass::new(RATE as f64), Bass::new(RATE as f64)];
        let strength: Vec<f32> = s.chunks_exact(2).map(|f| { let b = deep[0].frame([f[0], f[1]]); deep[1].frame(b)[0].abs() }).collect();
        let steps: Vec<f32> = strength.chunks(44).map(|c| c.iter().fold(0f32, |m, v| m.max(*v))).collect();
        let top = steps.iter().fold(0f32, |m, v| m.max(*v));
        let (mut found, mut i) = (Vec::new(), 0);
        while i < steps.len() {
            if steps[i] < top * 0.15 { i += 1; continue; }
            let peak = steps[i..(i + 60).min(steps.len())].iter().fold(0f32, |m, v| m.max(*v));
            let hit = i + steps[i..].iter().position(|v| *v > peak / 3.).unwrap_or(0);
            found.push(from + hit as f64 * 44. / RATE as f64);
            i += 300;
        }
        found
    }

    #[test]
    fn the_beat_goes_through_from_one_song_to_the_next() {
        for (first, second) in [(120., 125.), (100., 96.5), (87., 174.)] {
            let a = Band { bpm: first, start: 0.3, bars: 24, drums: true, tune: true, key: 110. }.play();
            let b = Band { bpm: second, start: 0.7, bars: 16 * if second > 150. { 2 } else { 1 }, drums: true, tune: true, key: 98. }.play();
            let (ea, eb) = edges(&a, &b);
            let plan = plan(Style::Smooth, secs(&a), ea.as_ref(), eb.as_ref()).unwrap();
            assert!(plan.bar > 0. && (3.0..12.).contains(&plan.secs), "{first}/{second}: {plan:?}");
            // The drums alone: all kicks, from before the mix until it is over, keep the first song's beat.
            let drums = |bpm, start, bars| Band { bpm, start, bars, drums: true, tune: false, key: 1. }.play();
            let out = mixed(&drums(first, 0.3, 24), &drums(second, 0.7, 16 * if second > 150. { 2 } else { 1 }), plan, 3, 1.);
            let beat = 60. / first;
            let (from, to) = (plan.from - 4. * beat - 0.1, plan.from + plan.secs);
            let found = kicks(&out[at(from)..at(to + 0.1)], from);
            assert!(found.len() as f64 > (to - from) / beat / 2. * 0.8, "{first}/{second}: {} kicks", found.len());
            let worst = found.iter().map(|k| { let b = (k - found[0]) / beat * 2.; (b - b.round()) * beat / 2. }).fold(0f64, |m, v| if v.abs() > m.abs() { v } else { m });
            println!("{first}/{second}: {} kicks, the worst {:.1} ms off, {plan:?}", found.len(), worst * 1000.);
            assert!(worst.abs() < 0.014, "{first}/{second}: a beat {:.0} ms off", worst * 1000.);
            let out = mixed(&a, &b, plan, 3, 1.);
            // The old song untouched before, the new one after; no click and no hole in between.
            assert_eq!(out[..at(plan.from - 0.05)], a[..at(plan.from - 0.05)]);
            assert_eq!(out[out.len() - at(3.)..], b[b.len() - at(3.)..], "back at its own tempo");
            assert!(rough(&out) < rough(&a).max(rough(&b)) * 1.5);
            let level = |s: &[f32]| 10. * (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).log10();
            let usual = level(&a[at(5.)..at(20.)]);
            for i in 0..(plan.secs * 1. - 1.) as usize { let l = level(&out[at(plan.from + i as f64)..at(plan.from + i as f64 + 2. * beat)]); assert!((l - usual).abs() < 2.5, "{first}/{second}: {l} dB instead of {usual}"); }
        }
    }
    #[test]
    fn a_song_that_isnt_ready_waits_for_the_next_bar() {
        let a = Band { bpm: 120., start: 0., bars: 24, drums: true, tune: true, key: 110. }.play();
        let b = Band { bpm: 120., start: 0., bars: 12, drums: true, tune: true, key: 98. }.play();
        let plan = Plan { from: 30., secs: 8., last: 38., start: 0., bend: 1., bar: 2., swap: 0.06 };
        // Looked at every 64 frames: that many looks are about 2.9 seconds.
        let out = mixed(&a, &b, plan, 2000, 1.);
        assert_eq!(out[..at(30.9)], a[..at(30.9)], "not before it is there");
        assert!((secs(&out) - 32. - 24.).abs() < 0.03, "a bar later: {}", secs(&out));
    }
    #[test]
    fn songs_of_an_album_follow_without_a_gap() {
        let whole = Band { bpm: 110., start: 0., bars: 8, drums: true, tune: true, key: 110. }.play();
        let cut = at(7.3);
        assert_eq!(mixed(&whole[..cut], &whole[cut..], plan(Style::Follow, 200., None, None).unwrap(), 2, 1.), whole);
    }
    #[test]
    fn a_plain_fade_is_as_long_as_asked_and_never_too_loud() {
        let tone = |hz: f32| (0..RATE * 60).flat_map(|i| [(i as f32 * hz * std::f32::consts::TAU / RATE as f32).sin() * 0.95; 2]).collect::<Vec<f32>>();
        let plan = plan(Style::Fade(6.), 60., None, None).unwrap();
        for speed in [1f32, 1.5] {
            let out = mixed(&tone(200.), &tone(203.), plan, 1, speed);
            assert!((secs(&out) - 114. / speed as f64).abs() < 0.3, "{}", secs(&out));
            assert!(out.iter().all(|v| v.abs() <= 1.0001));
        }
    }
    #[test]
    fn plans_suit_the_songs() {
        let beat = |every: f64, bar: f64| Some(Beat { every, bar });
        let a = Edge { from: 150., to: 200., full: 194., beat: beat(0.5, 0.) };
        let b = Edge { from: 0.5, to: 30., full: 30., beat: beat(0.48, 0.5) };
        let go = |style, a: &Edge, b: &Edge| plan(style, 202., Some(a), Some(b)).unwrap();
        let p = go(Style::Smooth, &a, &b);
        assert_eq!((p.from + p.secs, p.bar), (194., 2.), "the fade-out and the silence are left out");
        assert!((p.bend - 0.96).abs() < 1e-9 && p.start == 0.48);
        // Too far apart for one beat: shorter, each at its own tempo, but on a bar.
        let p = go(Style::Smooth, &a, &Edge { beat: beat(0.42, 0.5), ..b });
        assert!(p.bend == 1. && p.bar == 0. && p.from % 2. == 0. && p.secs <= 8., "{p:?}");
        // It stops at once: hardly covered.
        let p = go(Style::Smooth, &Edge { full: 200., beat: None, ..a }, &b);
        assert_eq!((p.secs, p.last), (2.5, 200.));
        assert_eq!(plan(Style::Smooth, 0., None, None), None, "of unknown length");
        assert_eq!(plan(Style::Smooth, 25., Some(&a), None).unwrap().from, f64::INFINITY, "a jingle");
        assert_eq!((plan(Style::Fade(0.), 200., None, None), plan(Style::Fade(6.), 20., None, None)), (None, None));
    }
    #[test]
    fn settling_leaves_only_the_new_song() {
        let (a, b) = (Band { bpm: 120., start: 0., bars: 20, drums: true, tune: true, key: 110. }.play(), Band { bpm: 120., start: 0., bars: 12, drums: false, tune: true, key: 98. }.play());
        let (line, control) = (Arc::new(Line::default()), control(1.));
        let mut deck = Deck::new(song(&a, 0., 0, &control).0, line.clone());
        line.follow(song(&b, 0., 0, &control).0, Plan { from: 2., secs: 10., last: 12., start: 0., bend: 1., bar: 2., swap: 0.1 });
        let out: Vec<f32> = deck.by_ref().take(at(4.)).collect();
        line.settle();
        let rest: Vec<f32> = deck.take(at(3.)).collect();
        assert_eq!(rest[at(2.)..], b[at(4.)..at(5.)]);
        assert!(rough(&[&out[..], &rest].concat()) < rough(&a) * 1.3);
    }
}
