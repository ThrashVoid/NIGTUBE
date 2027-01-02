use crate::hold::Hold;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub enabled: bool,
    pub preset: String,
    pub bands: [f32; 10],
    pub preamp: f32,
    pub bass: f32,
    pub treble: f32,
    pub voice: f32,
    pub width: f32,
    pub reverb: f32,
    pub stabilizer: bool,
    pub night: bool,
    pub limiter: bool,
}
impl Default for Effects {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: "Flat".into(),
            bands: [0.; 10],
            preamp: 0.,
            bass: 0.,
            treble: 0.,
            voice: 0.,
            width: 0.,
            reverb: 0.,
            stabilizer: false,
            night: false,
            limiter: true,
        }
    }
}
pub const FREQUENCIES: [f32; 10] = [
    31., 62., 125., 250., 500., 1000., 2000., 4000., 8000., 16000.,
];
pub const PRESETS: [&str; 14] = [
    "Flat",
    "Music",
    "Movie",
    "Gaming",
    "Communication",
    "Smart",
    "Bass boost",
    "Vocal",
    "Treble boost",
    "Rock",
    "Pop",
    "Jazz",
    "Classical",
    "Electronic",
];
impl Effects {
    pub fn preset(name: &str) -> Self {
        let mut e = Self {
            enabled: true,
            preset: name.into(),
            preamp: -3.,
            ..Self::default()
        };
        match name {
            "Music" => {
                e.bands = [2., 2., 1., 0., -1., 0., 1., 1., 2., 1.];
            }
            "Movie" => {
                e.bass = 3.;
                e.voice = 2.;
                e.width = 0.3;
                e.reverb = 0.08;
                e.stabilizer = true;
            }
            "Gaming" => {
                e.bands = [-2., -2., -1., 0., 1., 2., 3., 2., 0., 0.];
                e.width = 0.25;
            }
            "Communication" => {
                e.bands = [-8., -6., -3., 0., 2., 3., 3., 1., -2., -4.];
                e.voice = 2.;
                e.stabilizer = true;
            }
            "Smart" => {
                e.stabilizer = true;
            }
            "Bass boost" => {
                e.bands = [5., 5., 3., 1., 0., 0., 0., 0., 0., 0.];
                e.preamp = -6.;
            }
            "Vocal" => {
                e.bands = [-3., -2., -1., 0., 2., 3., 3., 1., 0., -1.];
            }
            "Treble boost" => {
                e.bands = [0., 0., 0., 0., 0., 0., 1., 3., 4., 3.];
                e.preamp = -4.;
            }
            "Rock" => {
                e.bands = [4., 3., 2., 0., -2., -1., 1., 3., 4., 3.];
                e.preamp = -5.;
            }
            "Pop" => {
                e.bands = [-1., 1., 3., 3., 1., -1., -1., 0., 1., 2.];
                e.preamp = -4.;
            }
            "Jazz" => {
                e.bands = [2., 2., 1., 1., -1., -1., 0., 1., 2., 2.];
            }
            "Classical" => {
                e.bands = [2., 2., 1., 0., -1., -1., 0., 1., 2., 2.];
            }
            "Electronic" => {
                e.bands = [5., 4., 2., 0., -1., 0., 1., 2., 4., 3.];
                e.preamp = -6.;
            }
            _ => {
                e.preamp = 0.;
                e.preset = "Flat".into();
            }
        }
        e
    }
    pub fn sanitize(&mut self) {
        fn clamp(v: f32, min: f32, max: f32) -> f32 {
            if v.is_finite() {
                v.clamp(min, max)
            } else {
                0.
            }
        }
        for g in &mut self.bands {
            *g = clamp(*g, -12., 12.);
        }
        self.preamp = clamp(self.preamp, -18., 6.);
        self.bass = clamp(self.bass, 0., 12.);
        self.treble = clamp(self.treble, 0., 12.);
        self.voice = clamp(self.voice, 0., 6.);
        self.width = clamp(self.width, 0., 1.);
        self.reverb = clamp(self.reverb, 0., 0.5);
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub devices: Vec<Device>,
    pub selected: String,
    pub active: String,
    pub loaded_track: String,
    pub applied_volume: f32,
    pub format: String,
    pub error: String,
    pub effects: Effects,
    pub crossfade: f32,
    pub mixing: bool,
    pub shape: Shape,
    /// Lossless songs are to go straight to the sound card, and one does now.
    pub exact: bool,
    pub straight: bool,
    /// Why it doesn't, though it was asked to.
    pub note: String,
    /// What Windows' volume leaves of such a song's sound.
    pub turned: f32,
    /// What the loaded song's file holds.
    pub quality: Quality,
}
/// What a music file holds.
#[derive(Clone, Default, PartialEq, Hash, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Quality { pub kind: String, pub lossless: bool, /** 0 where that means nothing. */ pub bits: u8, pub rate: u32, pub kbps: u32 }
impl Quality {
    /// As people write it: FLAC · 24-bit · 96 kHz, or MP3 · 320 kbps.
    pub fn label(&self) -> Option<String> {
        if self.kind.is_empty() { return None; }
        Some(if self.lossless { format!("{} · {}-bit · {}", self.kind, self.bits, khz(self.rate)) } else if self.kbps > 0 { format!("{} · {} kbps", self.kind, self.kbps) } else { self.kind.clone() })
    }
}
pub fn khz(rate: u32) -> String { format!("{} kHz", rate as f32 / 1000.) }
impl Status {
    /// What changes the sound of a song that goes straight to the sound card, besides its headphones' settings.
    pub fn changes(&self) -> Vec<&'static str> {
        let all = [(self.applied_volume < 1., "the volume here"), (self.turned < 1., "Windows’ volume"), (self.effects.enabled, "effects"), (self.shape.even, "even volume"), (self.shape.speed != 1., "the speed"), (self.shape.karaoke > 0., "karaoke")];
        all.into_iter().filter(|c| c.0).map(|c| c.1).collect()
    }
}
/// How songs are played.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub speed: f32,
    /// Another speed leaves the pitch as it is; off, it moves with the speed, like a record's.
    pub keep_pitch: bool,
    /// Loud and quiet songs are brought to the same volume.
    pub even: bool,
    /// How far the singer is turned down, from 0 to 1. Every start begins without.
    #[serde(skip_deserializing)]
    pub karaoke: f32,
}
impl Default for Shape {
    fn default() -> Self { Self { speed: 1., keep_pitch: true, even: true, karaoke: 0. } }
}
/// The slowest and fastest speed offered.
pub const SPEEDS: std::ops::RangeInclusive<f32> = 0.5..=2.;
impl Shape {
    /// The speed as people write it: 1×, 1.25×.
    pub fn speed_label(speed: f32) -> String { format!("{}×", (speed * 100.).round() / 100.) }
    pub fn sanitize(&mut self) { self.speed = if self.speed.is_finite() { self.speed.clamp(*SPEEDS.start(), *SPEEDS.end()) } else { 1. }; self.karaoke = if self.karaoke.is_finite() { self.karaoke.clamp(0., 1.) } else { 0. }; }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub output: String,
    pub volume: f32,
    pub effects: Effects,
    /// Seconds one song takes to fade into the next; 0 plays them one after the other.
    pub crossfade: f32,
    /// Songs go over into each other on the beat, as it suits the two of them.
    pub mixing: bool,
    pub shape: Shape,
    /// Lossless songs go straight to the sound card, at their own rate. Other apps are silent meanwhile.
    pub exact: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            output: String::new(),
            volume: 0.8,
            effects: Effects::default(),
            crossfade: 0.,
            mixing: false,
            shape: Shape::default(),
            exact: false,
        }
    }
}
/// The longest crossfade offered.
pub const MAX_CROSSFADE: f32 = 12.;
/// How Spotify's own player goes over from song to song, for it mixes them itself: seconds, or 0.
pub fn elsewhere(crossfade: f32, mixing: bool) -> f32 { if mixing && crossfade < 1. { 6. } else if crossfade < 1. { 0. } else { crossfade } }

#[cfg(feature = "desktop")]
mod dsp {
    use super::*;
    use std::sync::{Arc, Mutex};
    #[derive(Clone, Copy)]
    struct Coeff {
        b0: f32,
        b1: f32,
        b2: f32,
        a1: f32,
        a2: f32,
    }
    impl Default for Coeff {
        fn default() -> Self {
            Self {
                b0: 1.,
                b1: 0.,
                b2: 0.,
                a1: 0.,
                a2: 0.,
            }
        }
    }
    impl Coeff {
        fn peak(hz: f32, gain: f32, sr: f32) -> Self {
            if gain.abs() < 0.0001 {
                return Self::default();
            }
            let w = std::f32::consts::TAU * hz.min(sr * 0.45) / sr;
            let a = 10f32.powf(gain / 40.);
            let alpha = w.sin() / (2. * std::f32::consts::SQRT_2);
            let a0 = 1. + alpha / a;
            Self {
                b0: (1. + alpha * a) / a0,
                b1: -2. * w.cos() / a0,
                b2: (1. - alpha * a) / a0,
                a1: -2. * w.cos() / a0,
                a2: (1. - alpha / a) / a0,
            }
        }
        fn shelf(hz: f32, gain: f32, sr: f32, high: bool) -> Self {
            if gain.abs() < 0.0001 {
                return Self::default();
            }
            let a = 10f32.powf(gain / 40.);
            let w = std::f32::consts::TAU * hz.min(sr * 0.45) / sr;
            let c = w.cos();
            let k = 2. * a.sqrt() * w.sin() / 2. * 2f32.sqrt();
            let (b0, b1, b2, a0, a1, a2) = if high {
                (
                    a * ((a + 1.) + (a - 1.) * c + k),
                    -2. * a * ((a - 1.) + (a + 1.) * c),
                    a * ((a + 1.) + (a - 1.) * c - k),
                    (a + 1.) - (a - 1.) * c + k,
                    2. * ((a - 1.) - (a + 1.) * c),
                    (a + 1.) - (a - 1.) * c - k,
                )
            } else {
                (
                    a * ((a + 1.) - (a - 1.) * c + k),
                    2. * a * ((a - 1.) - (a + 1.) * c),
                    a * ((a + 1.) - (a - 1.) * c - k),
                    (a + 1.) + (a - 1.) * c + k,
                    -2. * ((a - 1.) + (a + 1.) * c),
                    (a + 1.) + (a - 1.) * c - k,
                )
            };
            Self {
                b0: b0 / a0,
                b1: b1 / a0,
                b2: b2 / a0,
                a1: a1 / a0,
                a2: a2 / a0,
            }
        }
        fn approach(&mut self, to: Self) {
            self.b0 += (to.b0 - self.b0) * 0.01;
            self.b1 += (to.b1 - self.b1) * 0.01;
            self.b2 += (to.b2 - self.b2) * 0.01;
            self.a1 += (to.a1 - self.a1) * 0.01;
            self.a2 += (to.a2 - self.a2) * 0.01;
        }
    }
    #[derive(Clone, Copy, Default)]
    struct Memory {
        z1: f32,
        z2: f32,
    }
    impl Memory {
        fn tick(&mut self, x: f32, c: Coeff) -> f32 {
            let y = c.b0 * x + self.z1;
            self.z1 = c.b1 * x - c.a1 * y + self.z2;
            self.z2 = c.b2 * x - c.a2 * y;
            y
        }
    }
    struct Delay {
        buffer: Vec<[f32; 2]>,
        index: usize,
        damped: [f32; 2],
    }
    pub struct Processor {
        settings: Effects,
        current: [Coeff; 13],
        target: [Coeff; 13],
        memory: [[Memory; 13]; 2],
        delays: Vec<Delay>,
        sr: f32,
        envelope: f32,
        gain: f32,
        preamp: f32,
        wet: f32,
    }
    impl Processor {
        pub fn new(sr: u32, effects: &Effects) -> Self {
            let mut p = Self {
                settings: Effects::default(),
                current: [Coeff::default(); 13],
                target: [Coeff::default(); 13],
                memory: [[Memory::default(); 13]; 2],
                delays: [0.0297, 0.0371, 0.0411, 0.0437]
                    .into_iter()
                    .map(|s| Delay {
                        buffer: vec![[0.; 2]; (sr as f32 * s).max(1.) as usize],
                        index: 0,
                        damped: [0.; 2],
                    })
                    .collect(),
                sr: sr as f32,
                envelope: 0.,
                gain: 1.,
                preamp: 1.,
                wet: 0.,
            };
            p.configure(effects);
            p.current = p.target;
            p.preamp = 10f32.powf(effects.preamp / 20.);
            p.wet = if effects.enabled { 1. } else { 0. };
            p
        }
        pub fn configure(&mut self, e: &Effects) {
            self.settings = e.clone();
            self.settings.sanitize();
            for (i, hz) in FREQUENCIES.iter().enumerate() {
                self.target[i] = Coeff::peak(*hz, self.settings.bands[i], self.sr);
            }
            self.target[10] = Coeff::shelf(110., self.settings.bass, self.sr, false);
            self.target[11] = Coeff::peak(2000., self.settings.voice, self.sr);
            self.target[12] = Coeff::shelf(6500., self.settings.treble, self.sr, true);
        }
        pub fn reset(&mut self) {
            self.memory = [[Memory::default(); 13]; 2];
            self.envelope = 0.;
            self.gain = 1.;
            for d in &mut self.delays {
                d.buffer.fill([0.; 2]);
                d.index = 0;
                d.damped = [0.; 2];
            }
        }
        pub fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
            let enabled = if self.settings.enabled { 1. } else { 0. };
            self.wet += (enabled - self.wet) * 0.002;
            if self.wet < 0.00001 && !self.settings.enabled {
                return input;
            }
            let mut out = input;
            for i in 0..13 {
                self.current[i].approach(self.target[i]);
                for (ch, v) in out.iter_mut().enumerate() {
                    *v = self.memory[ch][i].tick(*v, self.current[i]);
                }
            }
            self.preamp += (10f32.powf(self.settings.preamp / 20.) - self.preamp) * 0.002;
            for v in &mut out {
                *v *= self.preamp;
            }
            let mid = (out[0] + out[1]) * 0.5;
            let side = (out[0] - out[1]) * 0.5 * (1. + self.settings.width);
            out = [mid + side, mid - side];
            let mut tail = [0.; 2];
            for d in &mut self.delays {
                let delayed = d.buffer[d.index];
                for ch in 0..2 {
                    d.damped[ch] += 0.4 * (delayed[ch] - d.damped[ch]);
                    tail[ch] += delayed[ch] * 0.25;
                    d.buffer[d.index][ch] = out[ch] + d.damped[ch] * 0.58;
                }
                d.index = (d.index + 1) % d.buffer.len();
            }
            for ch in 0..2 {
                out[ch] = out[ch] * (1. - self.settings.reverb) + tail[ch] * self.settings.reverb;
            }
            let power = (out[0] * out[0] + out[1] * out[1]) * 0.5;
            let rate = if power > self.envelope { 0.01 } else { 0.00015 };
            self.envelope += rate * (power - self.envelope);
            let mut target = 1.;
            if self.settings.stabilizer || self.settings.night {
                let rms = self.envelope.sqrt().max(0.00001);
                let threshold = if self.settings.night { 0.08 } else { 0.25 };
                let ratio = if self.settings.night { 6. } else { 4. };
                if rms > threshold {
                    target = (threshold + (rms - threshold) / ratio) / rms;
                }
                if self.settings.stabilizer && !self.settings.night {
                    target *= 1.15;
                }
            }
            self.gain += (target - self.gain) * 0.001;
            for ch in 0..2 {
                out[ch] *= self.gain;
                if self.settings.limiter {
                    out[ch] = out[ch].clamp(-0.98, 0.98);
                }
                out[ch] = input[ch] * (1. - self.wet) + out[ch] * self.wet;
                if !out[ch].is_finite() {
                    out[ch] = 0.;
                }
            }
            out
        }
    }
    pub struct FxSource<S: rodio::Source> {
        source: S,
        shared: Arc<Mutex<Effects>>,
        settings: Effects,
        processor: Processor,
        ear: crate::stress::Listener,
        /// For the visualizer.
        eye: crate::spectrum::Ear,
        /// Evens out the headphones in use.
        headphones: crate::presets::Stage,
        pending: Vec<f32>,
        index: usize,
        frames: u32,
    }
    impl<S: rodio::Source> FxSource<S> {
        pub fn new(source: S, shared: Arc<Mutex<Effects>>) -> Self {
            let settings = shared.hold().clone();
            let processor = Processor::new(source.sample_rate(), &settings);
            let channels = source.channels() as usize;
            let ear = crate::stress::Listener::new(source.sample_rate());
            let headphones = crate::presets::Stage::new(source.sample_rate());
            Self {
                ear,
                eye: Default::default(),
                headphones,
                source,
                shared,
                settings,
                processor,
                pending: vec![0.; channels],
                index: channels,
                frames: 0,
            }
        }
    }
    impl<S: rodio::Source> Iterator for FxSource<S> {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if self.index == self.pending.len() {
                for v in &mut self.pending {
                    *v = self.source.next()?;
                }
                if self.frames % 256 == 0 {
                    if let Ok(e) = self.shared.try_lock() {
                        if *e != self.settings {
                            self.settings = e.clone();
                            self.processor.configure(&self.settings);
                        }
                    }
                }
                self.frames = self.frames.wrapping_add(1);
                let input = [
                    self.pending[0],
                    *self.pending.get(1).unwrap_or(&self.pending[0]),
                ];
                self.ear.hear(input);
                self.eye.hear(input, self.source.sample_rate());
                let output = self.processor.frame(self.headphones.frame(input));
                self.pending[0] = output[0];
                if self.pending.len() > 1 {
                    self.pending[1] = output[1];
                }
                self.index = 0;
            }
            let v = self.pending[self.index];
            self.index += 1;
            Some(v)
        }
    }
    impl<S: rodio::Source> rodio::Source for FxSource<S> {
        fn current_span_len(&self) -> Option<usize> {
            self.source
                .current_span_len()
                .map(|n| n + self.pending.len() - self.index)
        }
        fn channels(&self) -> u16 {
            self.source.channels()
        }
        fn sample_rate(&self) -> u32 {
            self.source.sample_rate()
        }
        fn total_duration(&self) -> Option<std::time::Duration> {
            self.source.total_duration()
        }
        fn try_seek(&mut self, pos: std::time::Duration) -> Result<(), rodio::source::SeekError> {
            self.source.try_seek(pos)?;
            self.index = self.pending.len();
            self.processor.reset();
            self.headphones.reset();
            Ok(())
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn bypass_is_exact() {
            let mut p = Processor::new(48000, &Effects::default());
            for i in 0..10000 {
                let f = [(i as f32 * 0.1).sin(), (i as f32 * 0.13).cos()];
                assert_eq!(p.frame(f), f);
            }
        }
        fn rms(e: Effects) -> f32 {
            let mut p = Processor::new(48000, &e);
            let mut sum = 0.;
            for i in 0..48000 {
                let v = (i as f32 * std::f32::consts::TAU * 1000. / 48000.).sin() * 0.05;
                let y = p.frame([v, v])[0];
                if i > 24000 {
                    sum += y * y;
                }
            }
            (sum / 23999.).sqrt()
        }
        #[test]
        fn eq_has_measurable_gain() {
            let flat = Effects {
                enabled: true,
                ..Default::default()
            };
            let base = rms(flat.clone());
            let mut boosted = flat;
            boosted.bands[5] = 6.;
            let ratio = rms(boosted) / base;
            assert!((1.9..2.1).contains(&ratio), "measured ratio {ratio}");
        }
        #[test]
        fn boosted_signal_stays_finite_and_limited() {
            let mut e = Effects::preset("Bass boost");
            e.preamp = 6.;
            e.width = 1.;
            e.reverb = 0.5;
            let mut p = Processor::new(44100, &e);
            for i in 0..100000 {
                let x = (i as f32 * 0.03).sin() * 8.;
                for y in p.frame([x, -x]) {
                    assert!(y.is_finite() && y.abs() <= 0.981);
                }
            }
        }
        #[test]
        fn source_seek_discards_buffered_samples() {
            use rodio::Source;
            let src = rodio::buffer::SamplesBuffer::new(2, 48000, vec![0.1; 48000 * 2]);
            let shared = Arc::new(Mutex::new(Effects::default()));
            let mut fx = FxSource::new(src, shared);
            assert_eq!(fx.next(), Some(0.1));
            fx.try_seek(std::time::Duration::from_secs(2)).unwrap();
            assert_eq!(fx.next(), None);
        }
    }
}
#[cfg(feature = "desktop")]
pub use dsp::FxSource;

/// Player gain uses an explicit integer-percent UI and a normalized audio gain.
pub fn volume_from_percent(percent:f32)->f32{if percent.is_finite(){percent.clamp(0.,100.)/100.}else{0.}}
pub fn volume_percent(gain:f32)->f32{if gain.is_finite(){(gain.clamp(0.,1.)*100.).round()}else{0.}}
#[cfg(test)]mod volume_tests{use super::*;
 #[test]fn every_percent_maps_to_the_matching_gain(){for p in 0..=100{let gain=volume_from_percent(p as f32);assert_eq!(volume_percent(gain),p as f32);assert!((gain-p as f32/100.).abs()<0.00001);}assert_eq!(volume_from_percent(0.),0.);assert_eq!(volume_from_percent(100.),1.);}
 #[test]fn invalid_and_out_of_range_volume_is_safe(){assert_eq!(volume_from_percent(-10.),0.);assert_eq!(volume_from_percent(200.),1.);assert_eq!(volume_from_percent(f32::NAN),0.);assert_eq!(volume_percent(f32::INFINITY),0.);}
}
