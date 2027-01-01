//! Ready equalizer settings for headphone models, which even out how each of them sounds. They
//! come from OPRA (assets/headphones/README.md), and are remembered for each sound output.
//! They work before, and apart from, the effects people choose.
use crate::hold::Hold;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{atomic::{AtomicU64, Ordering::Relaxed}, Arc, Mutex};

static DATA: &[u8] = include_bytes!("../assets/headphones/presets.bin");
/// The most filters one of them has.
const FILTERS: usize = 10;

/// Reads the file made by scripts/headphones.py, which describes it.
#[derive(Clone, Copy)]
struct Reader(&'static [u8]);
impl Reader {
    fn bytes(&mut self, n: usize) -> Option<&'static [u8]> { let (a, b) = self.0.split_at_checked(n)?; self.0 = b; Some(a) }
    fn byte(&mut self) -> Option<u8> { self.bytes(1).map(|b| b[0]) }
    fn text(&mut self) -> Option<&'static str> { let n = self.byte()? as usize; std::str::from_utf8(self.bytes(n)?).ok() }
}
/// One set of settings in the file.
#[derive(Clone, Copy, Debug)]
pub struct Entry { pub model: &'static str, pub variant: &'static str, source: u8, level: i16, filters: &'static [u8] }
impl Iterator for Reader {
    type Item = Entry;
    fn next(&mut self) -> Option<Entry> {
        let (model, variant, source) = (self.text()?, self.text()?, self.byte()?);
        let level = self.bytes(2)?;
        let count = self.byte()? as usize;
        Some(Entry { model, variant, source, level: i16::from_le_bytes([level[0], level[1]]), filters: self.bytes(count * 7)? })
    }
}
fn open() -> (Vec<&'static str>, Reader) {
    let mut r = Reader(DATA);
    let count = r.bytes(6).filter(|h| h[..5] == *b"SKHP\x01").map_or(0, |h| h[5]);
    let sources = (0..count).map_while(|_| r.text()).collect();
    (sources, r)
}
impl Entry {
    /// Who made and who measured it.
    pub fn credit(&self) -> &'static str { open().0.get(self.source as usize).copied().unwrap_or_default() }
    pub fn curve(&self) -> Curve {
        let filters: Vec<Filter> = self.filters.chunks_exact(7).map(|f| {
            let at = |i: usize| [f[i], f[i + 1]];
            Filter { kind: f[0], hz: u16::from_le_bytes(at(1)) as f32, gain: i16::from_le_bytes(at(3)) as f32 / 100., q: (u16::from_le_bytes(at(5)) as f32 / 100.).max(0.05) }
        }).collect();
        let mut curve = Curve { level: self.level as f32 / 100., filters };
        // Never louder than the song at any pitch, so nothing is cut off at the top.
        let peak = (0..=400).map(|i| curve.response(20. * 1000f32.powf(i as f32 / 400.))).fold(f32::MIN, f32::max);
        curve.level -= peak.max(0.);
        curve
    }
}
pub fn all() -> impl Iterator<Item = Entry> { open().1 }

/// Letters and digits only, so "wh1000xm4" finds the WH-1000XM4.
fn squash(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }
/// The models whose names hold every word of the question, the closest first, and how many there
/// are in all. A model's own settings come before those for its variants.
pub fn find(question: &str, most: usize) -> (Vec<Entry>, usize) {
    let words: Vec<String> = question.split_whitespace().map(squash).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { return (Vec::new(), 0); }
    let whole = words.concat();
    let mut found: Vec<(u8, bool, usize, usize, Entry)> = all().enumerate().filter_map(|(i, e)| {
        let model = squash(e.model);
        let name = format!("{model}{}", squash(e.variant));
        if !words.iter().all(|w| name.contains(w.as_str())) { return None; }
        let rank = if model == whole || model.ends_with(&whole) { 0 } else if words.iter().all(|w| model.contains(w.as_str())) { 1 } else { 2 };
        Some((rank, !e.variant.is_empty(), model.len(), i, e))
    }).collect();
    found.sort_by_key(|f| (f.0, f.1, f.2, f.3));
    let count = found.len();
    (found.into_iter().take(most).map(|f| f.4).collect(), count)
}
/// The model an output is named after, such as "Headphones (WH-1000XM4 Stereo)".
pub fn guess(output: &str) -> Option<Entry> {
    // Words that say what it is, not which.
    const PLAIN: [&str; 9] = ["headphones", "headphone", "headset", "earphones", "speakers", "stereo", "audio", "handsfree", "bluetooth"];
    let output = PLAIN.iter().fold(squash(output), |o, word| o.replace(word, " "));
    all().filter_map(|e| {
        let full = squash(e.model);
        // Outputs rarely name the maker.
        let name = e.model.split_once(' ').map(|(_, name)| squash(name)).unwrap_or_default();
        let fits = |n: &str| n.len() >= 6 && output.contains(n);
        let digits = name.chars().any(|c| c.is_ascii_digit()) && name.chars().any(|c| c.is_alphabetic());
        let length = if fits(&full) { full.len() } else if fits(&name) && (digits || name.len() >= 9) { name.len() } else { return None };
        Some(((length, e.variant.is_empty()), e))
    }).max_by_key(|(rank, _)| *rank).map(|(_, e)| e)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Filter { kind: u8, hz: f32, gain: f32, q: f32 }
#[derive(Clone, Debug, PartialEq)]
pub struct Curve { level: f32, filters: Vec<Filter> }
impl Curve {
    /// How much a pitch is raised or lowered, in decibels.
    pub fn response(&self, hz: f32) -> f32 {
        const RATE: f32 = 96000.;
        self.level + self.filters.iter().map(|f| Biquad::new(*f, RATE).response(hz, RATE)).sum::<f32>()
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad { b: [f64; 3], a: [f64; 2], z: [[f64; 2]; 2] }
impl Biquad {
    /// The usual filters of Robert Bristow-Johnson's Audio EQ Cookbook, which the settings are made for.
    fn new(f: Filter, rate: f32) -> Self {
        let plain = Self { b: [1., 0., 0.], ..Self::default() };
        if f.hz <= 0. || f.hz >= rate * 0.49 { return plain; }
        let w = std::f64::consts::TAU * f.hz as f64 / rate as f64;
        let (a, cos, alpha) = (10f64.powf(f.gain as f64 / 40.), w.cos(), w.sin() / (2. * f.q as f64));
        let (b, d) = match f.kind {
            0 => ([1. + alpha * a, -2. * cos, 1. - alpha * a], [1. + alpha / a, -2. * cos, 1. - alpha / a]),
            kind => {
                // A high shelf is a low one with the sign of the cosine turned.
                let s = if kind == 1 { 1. } else { -1. };
                let (c, k) = (cos * s, 2. * a.sqrt() * alpha);
                ([a * ((a + 1.) - (a - 1.) * c + k), s * 2. * a * ((a - 1.) - (a + 1.) * c), a * ((a + 1.) - (a - 1.) * c - k)],
                 [(a + 1.) + (a - 1.) * c + k, s * -2. * ((a - 1.) + (a + 1.) * c), (a + 1.) + (a - 1.) * c - k])
            }
        };
        Self { b: b.map(|v| v / d[0]), a: [d[1] / d[0], d[2] / d[0]], ..plain }
    }
    fn tick(&mut self, side: usize, x: f64) -> f64 {
        let z = &mut self.z[side];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
    fn response(&self, hz: f32, rate: f32) -> f32 {
        let w = std::f64::consts::TAU * hz as f64 / rate as f64;
        let size = |c: [f64; 3]| { let (re, im) = (c[0] + c[1] * w.cos() + c[2] * (2. * w).cos(), c[1] * w.sin() + c[2] * (2. * w).sin()); re * re + im * im };
        (10. * (size(self.b) / size([1., self.a[0], self.a[1]])).log10()) as f32
    }
}

/// What plays is changed by this, if by anything. The number tells the sound that it is new.
struct Desk { curve: Mutex<Option<Arc<Curve>>>, changes: AtomicU64 }
impl Desk {
    const fn new() -> Self { Self { curve: Mutex::new(None), changes: AtomicU64::new(0) } }
    fn apply(&self, curve: Option<Curve>) { *self.curve.hold() = curve.map(Arc::new); self.changes.fetch_add(1, Relaxed); }
}
static ACTIVE: Desk = Desk::new();

#[derive(Clone, Copy)]
struct Chain { level: f64, filters: [Biquad; FILTERS], count: usize }
impl Chain {
    fn new(curve: &Curve, rate: f32) -> Self {
        let mut filters = [Biquad::default(); FILTERS];
        let count = curve.filters.len().min(FILTERS);
        for (to, f) in filters.iter_mut().zip(&curve.filters) { *to = Biquad::new(*f, rate); }
        Self { level: 10f64.powf(curve.level as f64 / 20.), filters, count }
    }
    fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        let mut side = 0;
        input.map(|x| {
            let y = self.filters[..self.count].iter_mut().fold(x as f64 * self.level, |v, f| f.tick(side, v));
            side += 1;
            if y.is_finite() { y as f32 } else { 0. }
        })
    }
}
/// Changes the sound on its way out.
pub struct Stage { desk: &'static Desk, rate: f32, seen: u64, now: Option<Chain>, before: Option<Chain>, mix: f32, frames: u32 }
impl Stage {
    pub fn new(rate: u32) -> Self { Self::at(&ACTIVE, rate) }
    fn at(desk: &'static Desk, rate: u32) -> Self {
        // Read first: a change after it is then seen again, not missed.
        let seen = desk.changes.load(Relaxed);
        Self { desk, rate: rate.max(1) as f32, seen, now: desk.curve.hold().as_ref().map(|c| Chain::new(c, rate.max(1) as f32)), before: None, mix: 1., frames: 0 }
    }
    pub fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        self.frames = self.frames.wrapping_add(1);
        if self.frames % 256 == 0 && self.mix >= 1. {
            let changes = self.desk.changes.load(Relaxed);
            // The window may hold it this moment; then the next look finds it.
            if changes != self.seen { if let Ok(curve) = self.desk.curve.try_lock() {
                self.seen = changes;
                self.before = std::mem::replace(&mut self.now, curve.as_ref().map(|c| Chain::new(c, self.rate)));
                self.mix = 0.;
            } }
        }
        let new = self.now.as_mut().map_or(input, |c| c.frame(input));
        if self.mix >= 1. { return new; }
        // One fades into the other within 30 ms, so a change doesn't click.
        let old = self.before.as_mut().map_or(input, |c| c.frame(input));
        let t = self.mix;
        self.mix += 1. / (self.rate * 0.03);
        if self.mix >= 1. { self.before = None; }
        [0, 1].map(|i| old[i] + (new[i] - old[i]) * t)
    }
    /// Forgets the sound so far, after a jump to elsewhere in the song.
    pub fn reset(&mut self) { for c in [&mut self.now, &mut self.before].into_iter().flatten() { for f in &mut c.filters { f.z = Default::default(); } } }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice { pub model: String, #[serde(default)] pub variant: String, pub on: bool }
impl Choice {
    pub fn entry(&self) -> Option<Entry> { all().find(|e| e.model == self.model && e.variant == self.variant) }
}
/// The headphones chosen for each output, and the window to choose them in.
#[derive(Default)]
pub struct Headphones {
    /// By the name of the output.
    chosen: BTreeMap<String, Choice>,
    /// The output in use, its choice and its curve as applied.
    output: String,
    pub curve: Option<Curve>,
    pub credit: &'static str,
    pub picker: Option<Picker>,
    /// Off for previews, which must not change what is saved.
    saves: bool,
}
pub struct Picker { pub question: String, pub asked: Option<String>, pub found: Vec<Entry>, pub count: usize, pub guess: Option<Entry>, pub fresh: bool }
fn file() -> std::path::PathBuf { crate::native::data_dir().join("headphones.json") }
impl Headphones {
    pub fn load(saves: bool) -> Self {
        let chosen = if saves { std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() } else { Default::default() };
        Self { chosen, saves, ..Self::default() }
    }
    /// Uses what was chosen for an output once sound goes there.
    pub fn follow(&mut self, output: &str) {
        if output.is_empty() || output == self.output { return; }
        self.output = output.into();
        self.refresh();
    }
    fn refresh(&mut self) {
        let entry = self.choice().and_then(Choice::entry);
        self.curve = entry.map(|e| e.curve());
        self.credit = entry.map_or("", |e| e.credit());
        ACTIVE.apply(self.curve.clone().filter(|_| self.choice().is_some_and(|c| c.on)));
    }
    pub fn output(&self) -> &str { &self.output }
    pub fn choice(&self) -> Option<&Choice> { self.chosen.get(&self.output) }
    pub fn choose(&mut self, entry: Option<Entry>) {
        match entry {
            Some(e) => { self.chosen.insert(self.output.clone(), Choice { model: e.model.into(), variant: e.variant.into(), on: true }); }
            None => { self.chosen.remove(&self.output); }
        }
        self.changed();
    }
    pub fn turn(&mut self, on: bool) { if let Some(c) = self.chosen.get_mut(&self.output) { c.on = on; } self.changed(); }
    fn changed(&mut self) {
        self.refresh();
        if self.saves { if let Ok(text) = serde_json::to_vec(&self.chosen) { let _ = crate::store::write(&file(), &text); } }
    }
    pub fn ask(&mut self) {
        let guess = guess(&self.output);
        self.picker = Some(Picker { question: String::new(), asked: None, found: Vec::new(), count: 0, guess, fresh: true });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_whole_file_reads_and_no_curve_is_louder_than_the_song() {
        let (sources, mut r) = open();
        let mut count = 0;
        for e in r.by_ref() {
            count += 1;
            assert!(!e.model.is_empty() && (e.source as usize) < sources.len() && e.filters.len() <= FILTERS * 7, "{e:?}");
            let c = e.curve();
            for f in &c.filters { assert!(f.kind < 3 && (5. ..=20000.).contains(&f.hz) && f.gain.abs() <= 30. && f.q <= 20., "{e:?} {f:?}"); }
        }
        assert!(r.0.is_empty() && count > 6000, "{count} read, {} bytes left", r.0.len());
        for e in all().step_by(50) { let c = e.curve(); for i in 0..200 { let db = c.response(20. * 1000f32.powf(i as f32 / 200.)); assert!(db.is_finite() && db < 0.1, "{e:?} {db}"); } }
    }
    #[test]
    fn models_are_found_however_they_are_typed() {
        for q in ["wh1000xm4", "WH-1000XM4", "sony xm4", "Sony WH 1000 XM4"] {
            let (found, _) = find(q, 8);
            assert!(found.iter().any(|e| e.model.contains("WH-1000XM4")), "{q}: {found:?}");
        }
        assert_eq!(find("hd 650", 8).0[0].model, "Sennheiser HD 650");
        assert_eq!(find("  ", 8).1, 0);
        assert_eq!(find("nosuchheadphone", 8).1, 0);
    }
    #[test]
    fn outputs_named_after_headphones_are_recognised() {
        assert!(guess("Headphones (WH-1000XM4 Stereo)").unwrap().model.contains("WH-1000XM4"));
        assert_eq!(guess("Headphones (Ana's AirPods Pro)").unwrap().model, "Apple AirPods Pro");
        for plain in ["Speakers (Realtek(R) Audio)", "Headphones (Realtek(R) Audio)", "LG ULTRAWIDE (NVIDIA High Definition Audio)", "Headset (Bluetooth)", "USB Audio Device", ""] {
            assert!(guess(plain).is_none(), "{plain}: {:?}", guess(plain));
        }
    }
    #[test]
    fn the_sound_gets_the_gain_the_curve_says() {
        let curve = find("Sennheiser HD 650", 1).0[0].curve();
        for (rate, hz) in [(48000u32, 40f32), (48000, 1000.), (44100, 3000.), (44100, 9000.)] {
            let mut chain = Chain::new(&curve, rate as f32);
            let (mut i, mut o) = (0f64, 0f64);
            for n in 0..rate {
                let x = (std::f32::consts::TAU * hz * n as f32 / rate as f32).sin() * 0.3;
                let y = chain.frame([x, 0.]);
                assert_eq!(y[1], 0.);
                if n > rate / 2 { i += (x * x) as f64; o += (y[0] * y[0]) as f64; }
            }
            let (heard, want) = ((10. * (o / i).log10()) as f32, curve.response(hz));
            assert!((heard - want).abs() < if hz > 5000. { 0.6 } else { 0.1 }, "{hz} Hz at {rate}: {heard} dB, not {want}");
        }
    }
    #[test]
    fn a_change_fades_in_and_nothing_chosen_changes_nothing() {
        static DESK: Desk = Desk::new();
        let mut stage = Stage::at(&DESK, 48000);
        assert_eq!(stage.frame([0.25, -0.5]), [0.25, -0.5]);
        DESK.apply(Some(find("Sennheiser HD 650", 1).0[0].curve()));
        let (mut last, mut jump, mut out) = (0f32, 0f32, [0f32; 2]);
        for n in 0..9600 {
            let x = (n as f32 * 0.02).sin() * 0.5;
            out = stage.frame([x, x]);
            if n > 0 { jump = jump.max((out[0] - last).abs()); }
            last = out[0];
        }
        assert!(stage.now.is_some() && stage.mix >= 1. && jump < 0.02, "jump of {jump}, {out:?}");
        DESK.apply(None);
        for _ in 0..9600 { stage.frame([0.1, 0.1]); }
        assert_eq!(stage.frame([0.25, -0.5]), [0.25, -0.5]);
    }
    #[test]
    fn every_output_keeps_its_own() {
        let mut h = Headphones { output: "A".into(), ..Default::default() };
        h.chosen.insert("B".into(), Choice { model: "Sennheiser HD 650".into(), variant: String::new(), on: false });
        assert!(h.choice().is_none());
        h.output = "B".into();
        assert!(h.choice().unwrap().entry().is_some());
        h.choose(None);
        assert!(h.choice().is_none() && h.chosen.is_empty());
    }
}
