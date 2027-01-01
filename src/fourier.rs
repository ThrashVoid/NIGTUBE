//! Takes sound apart into its tones and puts it together again.
#[derive(Clone, Copy, Default, Debug)]
pub struct C(pub f32, pub f32);
pub struct Fourier { turns: Vec<C>, swaps: Vec<(u32, u32)> }
impl Fourier {
    /// `size` has to be a power of two.
    pub fn new(size: usize) -> Self {
        let bits = size.trailing_zeros();
        Self {
            turns: (0..size / 2).map(|i| { let (s, c) = (-std::f64::consts::TAU * i as f64 / size as f64).sin_cos(); C(c as f32, s as f32) }).collect(),
            swaps: (0..size as u32).map(|i| (i, i.reverse_bits() >> (32 - bits))).filter(|(a, b)| a < b).collect(),
        }
    }
    pub fn forward(&self, v: &mut [C]) {
        let size = self.turns.len() * 2;
        let v = &mut v[..size];
        for &(a, b) in &self.swaps { v.swap(a as usize, b as usize); }
        let mut half = 1;
        while half < size {
            let stride = size / 2 / half;
            for group in v.chunks_exact_mut(half * 2) {
                let (low, high) = group.split_at_mut(half);
                for ((a, b), t) in low.iter_mut().zip(high).zip(self.turns.iter().step_by(stride)) {
                    let x = C(b.0 * t.0 - b.1 * t.1, b.0 * t.1 + b.1 * t.0);
                    (*a, *b) = (C(a.0 + x.0, a.1 + x.1), C(a.0 - x.0, a.1 - x.1));
                }
            }
            half *= 2;
        }
    }
    pub fn back(&self, v: &mut [C]) {
        for c in v.iter_mut() { *c = C(c.1, c.0); }
        self.forward(v);
        let n = v.len() as f32;
        for c in v.iter_mut() { *c = C(c.1 / n, c.0 / n); }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tone_is_found_and_comes_back() {
        let f = Fourier::new(64);
        let sound: Vec<C> = (0..64).map(|i| C((i as f32 * std::f32::consts::TAU * 5. / 64.).cos(), 0.)).collect();
        let mut v = sound.clone();
        f.forward(&mut v);
        assert!((v[5].0 - 32.).abs() < 1e-3 && v[6].0.abs() < 1e-3);
        f.back(&mut v);
        assert!(v.iter().zip(&sound).all(|(a, b)| (a.0 - b.0).abs() < 1e-5 && a.1.abs() < 1e-5));
    }
}
