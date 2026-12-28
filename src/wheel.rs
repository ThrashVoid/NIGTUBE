//! Scrolling with the wheel or a touchpad: further for each notch than egui goes by itself,
//! further still when the wheel is spun, and in one glide instead of a jump for every notch.
use eframe::egui::{Event, Modifiers, MouseWheelUnit, RawInput, Vec2};
use std::time::Instant;

/// How far one notch goes, in points: about three lines of text, as elsewhere in Windows.
const NOTCH: f32 = 112.;
/// How quickly the page follows: nine tenths of the way in 0.17 s.
const PULL: f32 = 23.;
/// Notches this close together, in seconds, are one spin, which gains up to `SPIN`.
const CLOSE: f32 = 0.11;
const SPIN: f32 = 2.2;
/// egui smooths steps of 8 points and more once more, which would only add delay.
const STEP: f32 = 7.5;

#[derive(Default)]
pub struct Wheel {
    left: Vec2,
    speed: Vec2,
    gain: f32,
    turned_at: Option<Instant>,
    stepped_at: Option<Instant>,
    modifiers: Modifiers,
    /// Notches turned since the last frame, for what counts them.
    pub notches: f32,
}

impl Wheel {
    /// Replaces the wheel's jumps by this frame's part of the glide. True while there is more to come.
    pub fn glide(&mut self, raw: &mut RawInput, smooth: bool) -> bool {
        let now = Instant::now();
        self.notches = 0.;
        let mut turned = Vec2::ZERO;
        raw.events.retain(|event| {
            let Event::MouseWheel { unit: MouseWheelUnit::Line, delta, modifiers } = event else { return true };
            // Ctrl with the wheel zooms.
            if modifiers.command || modifiers.ctrl { return true; }
            turned += *delta;
            self.modifiers = *modifiers;
            false
        });
        if turned != Vec2::ZERO {
            self.notches = turned.y;
            let since = self.turned_at.replace(now).map_or(f32::MAX, |t| (now - t).as_secs_f32());
            self.turn(turned, since);
        }
        if self.left == Vec2::ZERO { return false; }
        // After a rest the last frame is long gone: that time isn't part of the glide.
        let dt = self.stepped_at.replace(now).map_or(1., |t| (now - t).as_secs_f32());
        let step = if smooth { self.step(if dt > 0.1 { 1. / 60. } else { dt }) } else { self.speed = Vec2::ZERO; std::mem::take(&mut self.left) };
        let parts = (step.length() / STEP).ceil().max(1.);
        for _ in 0..parts as usize { raw.events.push(Event::MouseWheel { unit: MouseWheelUnit::Point, delta: step / parts, modifiers: self.modifiers }); }
        self.left != Vec2::ZERO
    }
    fn turn(&mut self, by: Vec2, since: f32) {
        // The other way: at once, not after the rest of the glide.
        if by.dot(self.left) < 0. { self.left = Vec2::ZERO; self.speed = Vec2::ZERO; self.gain = 1.; }
        // A touchpad sends small parts of a notch, and has its own way of going faster.
        let whole = by.abs().max_elem() >= 0.99;
        self.gain = if whole && since < CLOSE { (self.gain.max(1.) + 0.2).min(SPIN) } else { 1. };
        self.left += by * NOTCH * self.gain;
    }
    /// How far to go in `dt` seconds: a spring that never swings past its end.
    fn step(&mut self, dt: f32) -> Vec2 {
        let keep = (-PULL * dt).exp();
        let push = PULL * self.left - self.speed;
        let left = (self.left + push * dt) * keep;
        self.speed = (self.speed + PULL * push * dt) * keep;
        let gone = self.left - left;
        self.left = left;
        if self.left.length() < 0.4 && self.speed.length() < 12. { self.speed = Vec2::ZERO; return gone + std::mem::take(&mut self.left); }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn glide(wheel: &mut Wheel, dt: f32) -> Vec<f32> {
        let mut steps = Vec::new();
        while wheel.left != Vec2::ZERO { steps.push(wheel.step(dt).y); assert!(steps.len() < 1000); }
        steps
    }
    #[test]
    fn a_notch_glides_to_its_end_and_no_further() {
        for dt in [1. / 144., 1. / 60., 1. / 20.] {
            let mut wheel = Wheel::default();
            wheel.turn(Vec2::new(0., -1.), f32::MAX);
            let steps = glide(&mut wheel, dt);
            assert!((steps.iter().sum::<f32>() + NOTCH).abs() < 0.01 && steps.iter().all(|s| *s <= 0.), "{dt}: {steps:?}");
            let quick = steps.iter().take((0.2 / dt) as usize).sum::<f32>();
            assert!(quick < -0.85 * NOTCH, "{dt}: {quick}");
            // It speeds up and slows down instead of jumping.
            if dt < 0.01 { assert!(steps[0].abs() < steps[4].abs() && steps[4].abs() > steps[20].abs()); }
        }
    }
    #[test]
    fn spinning_goes_further_and_turning_back_is_immediate() {
        let mut slow = Wheel::default();
        let mut fast = Wheel::default();
        for _ in 0..8 { slow.turn(Vec2::new(0., -1.), 0.5); fast.turn(Vec2::new(0., -1.), 0.04); }
        assert!((slow.left.y + 8. * NOTCH).abs() < 0.1 && fast.left.y < 1.5 * slow.left.y);
        fast.step(0.016);
        fast.turn(Vec2::new(0., 1.), 0.04);
        assert!(fast.step(0.016).y > 0.);
        // A touchpad's small parts add up to the same.
        let mut pad = Wheel::default();
        for _ in 0..10 { pad.turn(Vec2::new(0., -0.1), 0.01); }
        assert!((pad.left.y + NOTCH).abs() < 0.1);
    }
    #[test]
    fn zooming_and_touch_are_left_alone() {
        let ctrl = Event::MouseWheel { unit: MouseWheelUnit::Line, delta: Vec2::new(0., 1.), modifiers: Modifiers::CTRL };
        let point = Event::MouseWheel { unit: MouseWheelUnit::Point, delta: Vec2::new(0., 3.), modifiers: Modifiers::NONE };
        let line = Event::MouseWheel { unit: MouseWheelUnit::Line, delta: Vec2::new(0., -1.), modifiers: Modifiers::NONE };
        let mut raw = RawInput { events: vec![ctrl.clone(), point.clone()], ..Default::default() };
        assert!(!Wheel::default().glide(&mut raw, true) && raw.events == [ctrl, point]);
        let mut raw = RawInput { events: vec![line], ..Default::default() };
        let mut wheel = Wheel::default();
        assert!(!wheel.glide(&mut raw, false), "without animations it is there at once");
        let all: f32 = raw.events.iter().map(|e| if let Event::MouseWheel { unit: MouseWheelUnit::Point, delta, .. } = e { delta.y } else { 0. }).sum();
        assert!((all + NOTCH).abs() < 0.01 && wheel.notches == -1.);
    }
}
