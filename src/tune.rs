//! The music of the yearly recap, made here from nothing, so that a video with it can be shared
//! anywhere. It is written for the recap's scenes: 24 bars of 120 beats a minute, with what falls
//! heavily in the picture falling heavily in the sound.
use std::f32::consts::{PI, TAU};

const RATE: f32 = crate::video::RATE as f32;
const BEAT: f32 = 0.5;
const BARS: usize = 24;
type Stereo = [f32; 2];

fn pitch(note: f32) -> f32 { 440. * ((note - 69.) / 12.).exp2() }
fn at(bar: f32, beat: f32) -> usize { ((bar * 4. + beat) * BEAT * RATE) as usize }
struct Noise(u32);
impl Noise { fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; self.0 as f32 / u32::MAX as f32 * 2. - 1. } }
/// A filter that gives what lies below, around and above a frequency.
#[derive(Clone, Copy, Default)]
struct Filter { a: f32, b: f32 }
impl Filter {
    fn run(&mut self, x: f32, cut: f32, ring: f32) -> [f32; 3] {
        let g = (PI * (cut / RATE).min(0.45)).tan();
        let k = 2. - 1.9 * ring;
        let h = (x - (g + k) * self.a - self.b) / (1. + g * (g + k));
        let band = g * h + self.a;
        self.a = g * h + band;
        let low = g * band + self.b;
        self.b = g * band + low;
        [low, band, h]
    }
}
/// A saw without the harsh step.
fn saw(phase: f32, step: f32) -> f32 {
    let bend = |t: f32| if t < step { let t = t / step; 2. * t - t * t - 1. } else if t > 1. - step { let t = (t - 1.) / step; t * t + 2. * t + 1. } else { 0. };
    2. * phase - 1. - bend(phase)
}
/// A room: sound that goes round between eight walls.
struct Room { lines: Vec<(Vec<f32>, usize, f32)> }
impl Room {
    fn new() -> Self { Self { lines: [1557, 1949, 2333, 2797, 3163, 3559, 4001, 4523].map(|n| (vec![0.; n], 0, 0.)).to_vec() } }
    fn run(&mut self, x: Stereo, stay: f32) -> Stereo {
        let mut out = [0f32; 8];
        for (o, l) in out.iter_mut().zip(&self.lines) { *o = l.0[l.1]; }
        let all = out.iter().sum::<f32>() * 0.25;
        for (i, l) in self.lines.iter_mut().enumerate() {
            let back = (out[i] - all) * stay;
            l.2 += (back - l.2) * 0.42;
            let at = l.1;
            l.0[at] = x[i % 2] * 0.35 + l.2;
            l.1 = (at + 1) % l.0.len();
        }
        [out[0] - out[2] + out[4] - out[6], out[1] - out[3] + out[5] - out[7]].map(|v| v * 0.5)
    }
}

/// How much of each part plays in a bar: kick, clap, hats, bass, chords, plucks, and how open the chords are.
const PLAN: [[f32; 7]; BARS] = [
    // The grooves; the year.
    [0., 0., 0., 0., 0.35, 0., 0.05], [1., 0., 0., 0.7, 1., 0.0, 0.60],
    // The days come round, and the longest one.
    [1., 0., 0.5, 0.8, 0.35, 0.7, 0.16], [1., 0.8, 0.8, 0.9, 0.5, 0.9, 0.28], [1., 0.8, 0.8, 1., 1., 0.5, 0.75],
    // The artist, the name, the others.
    [1., 0.9, 0.9, 1., 0.9, 0., 0.50], [1., 0.9, 0.6, 1., 1., 0., 0.95], [1., 0.9, 1., 1., 0.7, 0.9, 0.55],
    // Five, four, three, two.
    [1., 0., 0.4, 0.8, 0.5, 0.4, 0.15], [1., 0.7, 0.6, 0.8, 0.6, 0.6, 0.28], [1., 0.8, 0.8, 0.9, 0.7, 0.8, 0.42], [0.6, 0.8, 1., 0.5, 0.8, 1., 0.62],
    // One.
    [1., 1., 1., 1., 1., 1., 1.], [1., 1., 1., 1., 1., 1., 0.9],
    // A day runs by; its hour.
    [0., 0., 0.35, 0., 0.5, 0.9, 0.18], [0.5, 0., 0.3, 0.6, 0.9, 0.6, 0.40], [0.7, 0.5, 0.7, 0.7, 0.6, 1., 0.50],
    // The wall.
    [1., 1., 1., 1., 0.9, 0.8, 0.75], [1., 1., 1., 1., 0.9, 0.9, 0.80], [1., 1., 1., 1., 1., 1., 0.90],
    // The page to keep.
    [1., 1., 1., 1., 1., 1., 1.], [1., 1., 1., 1., 1., 1., 0.8], [0., 0., 0.3, 0.5, 0.8, 0.8, 0.45], [0., 0., 0., 0.4, 0.8, 0.3, 0.2],
];
/// F minor 9, D flat major 7, A flat with its ninth, E flat: a bass note and five voices each.
const CHORDS: [[f32; 6]; 4] = [[29., 56., 60., 63., 67., 72.], [25., 56., 60., 65., 68., 72.], [32., 55., 60., 63., 67., 70.], [27., 55., 58., 63., 65., 70.]];
/// Bars that begin with something heavy, and how heavy.
const HITS: [(f32, f32); 14] = [(1., 1.), (2., 0.5), (4., 0.9), (5., 0.9), (6., 0.7), (7., 0.45), (8., 0.5), (12., 1.2), (13., 0.6), (15., 0.9), (17., 0.9), (18., 0.5), (19., 0.5), (20., 1.1)];
/// Where the tension rises: from a bar to another.
const RISES: [(f32, f32, f32); 6] = [(0., 1., 0.9), (3.25, 4., 0.5), (10., 12., 1.), (14., 15., 0.7), (16., 17., 0.7), (19.25, 20., 0.6)];

/// The music of `seconds`, left and right in turn.
pub fn make(seconds: f32) -> Vec<f32> {
    let length = (seconds * RATE) as usize;
    // What gives way to the kick, what doesn't, and what goes into the room.
    let (mut soft, mut hard, mut wet) = (vec![[0f32; 2]; length], vec![[0f32; 2]; length], vec![[0f32; 2]; length]);
    let mut noise = Noise(0x9E37_79B9);
    let plan = |bar: usize| PLAN[bar.min(BARS - 1)];
    let chord = |bar: usize| if bar >= 22 { CHORDS[0] } else { CHORDS[bar % 4] };

    // Chords: seven voices of detuned saws through a filter that opens with the picture.
    let mut phases = [[0f32; 5]; 5];
    for (i, p) in phases.iter_mut().flatten().enumerate() { *p = (i as f32 * 0.377).fract(); }
    let mut cuts = [[Filter::default(); 2]; 2];
    let mut open = 0.05;
    for i in 0..length {
        let now = i as f32 / RATE;
        let bar = (now / (4. * BEAT)) as usize;
        let beat = now / BEAT;
        let p = plan(bar);
        open += (p[6] - open) * 0.00012;
        let part = (beat % 4.) / 4.;
        let rising = if matches!(bar, 10 | 11 | 14 | 16) { part * 0.2 } else { 0. };
        // Held in the calm bars, struck off the beat in the others.
        let held = matches!(bar, 0 | 1 | 4 | 6 | 12 | 14 | 15 | 20 | 22..);
        let step = beat * 4.;
        let struck = { let n = step as usize % 16; let last = [0, 0, 0, 3, 3, 3, 6, 6, 6, 6, 10, 10, 10, 13, 13, 13][n]; (step % 16. - last as f32) / 4. * BEAT };
        let level = p[4] * if held { 1. } else { (-struck * 5.5).exp() * (struck * 400.).min(1.) };
        let voices = chord(bar);
        let mut sum = [0f32; 2];
        for (v, note) in voices[1..].iter().enumerate() {
            let base = pitch(*note) / RATE;
            for (d, phase) in phases[v].iter_mut().enumerate() {
                let off = (d as f32 - 2.) * 0.0042;
                let step = base * (1. + off);
                *phase = (*phase + step).fract();
                let s = saw(*phase, step);
                let pan = 0.5 + 0.22 * (d as f32 - 2.) * if v % 2 == 0 { 1. } else { -1. };
                sum[0] += s * (1. - pan);
                sum[1] += s * pan;
            }
        }
        let cut = 140. * ((open + rising) * 5.4 * if held { 1. } else { 0.72 + 0.28 * (-struck * 9.).exp() }).exp2().powf(1.16);
        for side in 0..2 {
            let low = cuts[0][side].run(sum[side], cut, 0.22)[0];
            let clean = cuts[1][side].run(low, 170., 0.)[2];
            let v = clean * 0.098 * level;
            soft[i][side] += v;
            wet[i][side] += v * 0.35;
        }
    }

    // The bass: a round tone with an edge, in eighths that leave room for the kick.
    let mut low = Filter::default();
    let (mut phase, mut under) = (0f32, 0f32);
    let mut note = pitch(29.);
    for i in 0..length {
        let now = i as f32 / RATE;
        let bar = (now / (4. * BEAT)) as usize;
        let p = plan(bar);
        let eighth = (now / BEAT * 2.) as usize % 8;
        let into = now % (BEAT * 0.5);
        let long = matches!(bar, 1 | 4 | 6 | 12 | 15 | 20 | 22..);
        let jump = if !long && matches!(eighth, 3 | 6) { 12. } else { 0. };
        let goal = pitch(chord(bar)[0] + jump);
        note += (goal - note) * 0.004;
        let step = note / RATE;
        phase = (phase + step).fract();
        under = (under + step * 0.5).fract();
        let level = p[3] * if long { 1. } else if eighth % 2 == 0 { 0.35 } else { (-into * 3.5).exp().min(into * 300.) };
        let edge = low.run(saw(phase, step) * 0.8 + saw((phase + 0.5).fract(), step) * 0.25, 190. + 900. * open_at(p[6]) * (-into * 9.).exp() + 200. * p[6], 0.3)[0];
        let v = ((phase * TAU).sin() * 0.55 + edge * 0.6) * level * 0.30;
        soft[i][0] += v;
        soft[i][1] += v;
    }
    let add = |to: &mut Vec<Stereo>, from: usize, n: usize, f: &mut dyn FnMut(f32) -> Stereo| {
        for i in 0..n { let Some(slot) = to.get_mut(from + i) else { break }; let v = f(i as f32 / RATE); slot[0] += v[0]; slot[1] += v[1]; }
    };
    let secs = |s: f32| (s * RATE) as usize;
    let mut duck = vec![1f32; length];

    for bar in 0..BARS {
        let p = plan(bar);
        // Plucks, sixteenths over the chord's notes, high up and thrown from side to side.
        if p[5] > 0. {
            let voices = chord(bar);
            for n in 0..16 {
                if [1, 0, 1, 1, 0, 1, 1, 0, 1, 1, 0, 1, 1, 0, 1, 0][n] == 0 { continue; }
                let note = voices[1 + [0, 2, 4, 1, 3, 2, 4, 3][(n * 3 + bar) % 8]] + if n % 5 == 2 { 24. } else { 12. };
                let step = pitch(note) / RATE;
                let (mut a, mut f) = (0f32, Filter::default());
                let pan = 0.5 + 0.32 * (n as f32 * 2.4).sin();
                let level = 0.125 * p[5] * [1., 0.6, 0.8, 0.7][n % 4];
                let mut voice = |t: f32| {
                    a = (a + step).fract();
                    let v = f.run(saw(a, step) * 0.6 + (a * TAU).sin() * 0.5, 500. + 5200. * (-t * 16.).exp() * (0.4 + p[6]), 0.35)[0] * (-t * 8.5).exp() * (t * 900.).min(1.) * level;
                    [v * (1. - pan) * 2., v * pan * 2.]
                };
                let from = at(bar as f32, n as f32 * 0.25);
                let mut kept = Vec::with_capacity(secs(0.5));
                add(&mut soft, from, secs(0.5), &mut |t| { let v = voice(t); kept.push(v); v });
                // Echoes, dotted, on the other side each time.
                for k in 1..4usize {
                    let fade = 0.42f32.powi(k as i32);
                    add(&mut wet, from + at(0., 0.75 * k as f32), kept.len(), &mut |t| { let v = kept[((t * RATE) as usize).min(kept.len() - 1)]; if k % 2 == 1 { [v[1] * fade, v[0] * fade] } else { v.map(|v| v * fade) } });
                }
            }
        }
        for beat in 0..4 {
            let from = at(bar as f32, beat as f32);
            // No kick on the last beat before the drop.
            if p[0] > 0. && !(bar == 11 && beat >= 2) {
                let mut turn = 0f32;
                let level = 0.68 * p[0];
                add(&mut hard, from, secs(0.34), &mut |t| {
                    turn += (46. + 120. * (-t * 32.).exp() + 300. * (-t * 210.).exp()) / RATE;
                    let v = ((turn * TAU).sin() * 1.35).tanh() * (1. - (t / 0.34)).max(0.).powf(0.9) * (-t * 4.5).exp() * level;
                    [v, v]
                });
                for (i, d) in duck.iter_mut().skip(from).take(secs(0.36)).enumerate() { let t = i as f32 / RATE / 0.36; *d = d.min(1. - 0.82 * p[0] * (1. - t).powf(1.6)); }
            }
            if p[1] > 0. && beat % 2 == 1 && !(bar == 11 && beat == 3) {
                let mut f = [Filter::default(); 2];
                let mut clap = |t: f32| {
                    let burst = if t < 0.030 { (-(t % 0.010) * 260.).exp() } else { (-(t - 0.030) * 21.).exp() };
                    [0, 1].map(|s| f[s].run(noise.next(), 1750., 0.45)[1] * burst * 0.66 * p[1])
                };
                let mut kept = Vec::new();
                add(&mut hard, from, secs(0.26), &mut |t| { let v = clap(t); kept.push(v); v });
                add(&mut wet, from, kept.len(), &mut |t| kept[((t * RATE) as usize).min(kept.len() - 1)].map(|v| v * 0.5));
            }
            if p[2] > 0. {
                for n in 0..4 {
                    let open = n == 2;
                    let level = p[2] * if open { 0.34 } else { [0.10, 0.15, 0., 0.17][n] };
                    let mut f = [Filter::default(); 2];
                    let fall = if open { 15. } else { 62. };
                    let swing = if n % 2 == 1 { 0.03 } else { 0. };
                    let pan = if n % 2 == 1 { 0.62 } else { 0.45 };
                    add(&mut hard, at(bar as f32, beat as f32 + n as f32 * 0.25 + swing), secs(0.20), &mut |t| { let v = f[0].run(noise.next(), 7800., 0.2)[2]; let v = f[1].run(v, 12500., 0.)[0] * (-t * fall).exp() * level; [v * (1. - pan) * 2., v * pan * 2.] });
                }
            }
        }
    }
    // The snare that runs towards the first place.
    for n in 0..24 {
        let beat = if n < 8 { n as f32 * 0.5 } else { 4. + (n - 8) as f32 * 0.25 };
        if beat >= 7.5 { break; }
        let level = 0.10 + 0.26 * beat / 8.;
        let mut f = Filter::default();
        add(&mut hard, at(10., beat), secs(0.12), &mut |t| { let v = (f.run(noise.next(), 2300. + 200. * beat, 0.3)[1] * 0.9 + (t * (190. + 9. * beat) * TAU).sin() * 0.5) * (-t * 30.).exp() * level; [v, v] });
    }
    // What counts up runs as quick ticks: the days, and the hours of a day.
    let mut ticks: Vec<(f32, f32)> = (0..56).map(|n| { let t = n as f32 / 56.; (at(2., 0.) as f32 / RATE + 3.5 * (t.asin() / (PI * 0.5)), 0.5 + 0.5 * t) }).collect();
    ticks.extend((0..18).map(|n| (at(14., 0.) as f32 / RATE + 0.25 + 1.55 * (n as f32 / 18.), 0.9)));
    for (from, level) in ticks { add(&mut hard, (from * RATE) as usize, secs(0.018), &mut |t| { let v = (t * 3900. * TAU).sin() * (-t * 420.).exp() * 0.085 * level; [v, v * 0.8] }); }

    for (from, to, much) in RISES {
        let (start, n) = (at(from, 0.), at(to, 0.) - at(from, 0.));
        let mut f = [Filter::default(); 2];
        let long = n as f32 / RATE;
        let mut turn = 0f32;
        add(&mut wet, start, n, &mut |t| {
            let k = t / long;
            turn += pitch(53. + 24. * k * k) / RATE;
            let tone = saw(turn.fract(), 0.01) * 0.10 * k * k;
            [0, 1].map(|s| (f[s].run(noise.next(), 260. * (k * 5.0).exp2(), 0.55)[1] * 0.42 * k.powf(1.8) + tone) * much * if k > 0.985 { (1. - k) / 0.015 } else { 1. })
        });
    }
    for (bar, much) in HITS {
        let from = at(bar, 0.);
        let mut turn = 0f32;
        add(&mut hard, from, secs(1.5), &mut |t| { turn += (33. + 52. * (-t * 7.).exp()) / RATE; let v = (turn * TAU).sin() * (-t * 2.9).exp() * 0.40 * much; [v, v] });
        let mut f = [Filter::default(); 2];
        add(&mut wet, from, secs(2.2), &mut |t| [0, 1].map(|s| f[s].run(noise.next(), 900. + 7600. * (-t * 2.6).exp(), 0.05)[0] * (-t * 2.5).exp() * 0.20 * much));
    }
    // The needle in the groove, before anything else.
    let mut f = Filter::default();
    add(&mut hard, 0, at(1., 0.), &mut |t| {
        let pop = if noise.next() > 0.99962 { noise.next() * 2.2 } else { 0. };
        let v = f.run(pop + noise.next() * 0.010, 3200., 0.3)[1] * (t * 3.).min(1.);
        [v, v * 0.7]
    });
    for (from, much) in [(0.15, 0.8), (1.0, 1.0)] { let mut turn = 0f32; add(&mut hard, secs(from), secs(0.9), &mut |t| { turn += (40. + 30. * (-t * 14.).exp()) / RATE; let v = (turn * TAU).sin() * (-t * 5.).exp() * 0.5 * much; [v, v] }); }

    let mut room = Room::new();
    let mut out = Vec::with_capacity(length * 2);
    let mut loud = 0f32;
    for i in 0..length {
        let back = room.run(wet[i], 0.83);
        let d = duck[i];
        let fade = ((length - i) as f32 / RATE / 1.8).min(1.);
        let sum = [0, 1].map(|s| soft[i][s] * d + (wet[i][s] * 0.45 + back[s] * 0.85) * (0.35 + 0.65 * d) + hard[i][s]);
        // Held together like a finished record: what is louder than the rest is taken down.
        let peak = sum[0].abs().max(sum[1].abs());
        loud += (peak - loud) * if peak > loud { 0.02 } else { 0.00012 };
        let hold = 1.55 / (1. + (loud - 0.32).max(0.) * 1.35);
        for v in sum { out.push((v * hold).tanh() * 0.90 * fade * fade.sqrt()); }
    }
    out
}
fn open_at(v: f32) -> f32 { v * v }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_is_whole_and_hits_with_the_scenes() {
        let all = make(48.);
        if let Ok(path) = std::env::var("SKEWPLAY_TEST_TUNE") { std::fs::write(path, all.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).unwrap(); }
        assert_eq!(all.len(), 48 * RATE as usize * 2);
        assert!(all.iter().all(|v| v.is_finite() && v.abs() <= 0.91));
        let loud = |from: f32, long: f32| { let part = &all[at(from, 0.) * 2..][..(long * RATE) as usize * 2]; (part.iter().map(|v| v * v).sum::<f32>() / part.len() as f32).sqrt() };
        // Quiet at first, loudest from the first place on, and silent at its very end.
        assert!(loud(0., 1.) < 0.7 * loud(1., 1.) && loud(12., 4.) > loud(14., 1.8) * 1.3 && loud(12., 4.) > 0.15, "{} {} {} {}", loud(0., 1.), loud(1., 1.), loud(12., 4.), loud(14., 1.8));
        assert!(all[all.len() - 200..].iter().all(|v| v.abs() < 0.01));
    }
}
