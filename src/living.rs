//! The living cover: behind moving lyrics the playing song's cover opens to the whole window,
//! where it wanders, ripples and runs into curtains of colour, and light runs around the
//! window's edge with the beat. One shader pass (`living.frag`) from one picture.
use crate::gpu::{Program, Small};
use eframe::glow::{self, HasContext};
use std::{collections::HashMap, sync::Arc};

/// The longest side a picture is kept at.
const SIDE: u32 = 768;

/// A song's cover, square.
pub struct Picture { pub id: String, side: u32, rgba: Vec<u8>, light: f32 }
impl Picture {
    pub fn new(id: String, image: image::DynamicImage) -> Self {
        let image = if image.width() > SIDE { image.resize_exact(SIDE, SIDE, image::imageops::FilterType::Triangle) } else { image };
        let side = image.width().min(image.height()).max(1);
        let rgba = image.crop_imm(0, 0, side, side).to_rgba8().into_raw();
        let mut sum = [0u64; 3];
        for p in rgba.chunks_exact(4) { for n in 0..3 { sum[n] += p[n] as u64; } }
        let [r, g, b] = sum.map(|s| (s as f32 / (side * side) as f32 / 255.).powf(2.2));
        Self { id, side, light: 0.2126 * r + 0.7152 * g + 0.0722 * b, rgba }
    }
}

/// How much of the cover runs into colours: a little here and there, all of it, or all of it and
/// dark as well, which suits lines that are read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Blur { Some, All, Calm }

/// What it does at the moment.
#[derive(Default)]
pub struct State {
    pub now: Option<Arc<Picture>>,
    pub before: Option<Arc<Picture>>,
    pub mix: f32,
    /// How far it has opened, 0 to 1 at an even pace.
    pub opened: f32,
    pub time: f32,
    /// How fast it moves, which eases to nothing when the song is paused.
    speed: f32,
    beat: f32,
    /// How much of the light at the edge there is.
    edge: f32,
    /// How much of the picture runs into colours: 0 here and there, 1 all of it; and how calm it is.
    soft: f32,
    calm: f32,
    /// The song whose cover is being fetched, and the window's frame it last was in sight.
    pub wanted: String,
    seen: u64,
}
impl State {
    /// A step of `dt` seconds. `pass` counts the window's frames.
    pub fn step(&mut self, dt: f32, pass: u64, playing: bool, beat: f32, edge: bool, blur: Blur, live: bool) {
        let (soft, calm) = match blur { Blur::Some => (0., 0.), Blur::All => (1., 0.), Blur::Calm => (1., 1.) };
        // It opens anew each time the view comes up.
        if pass > self.seen + 3 { self.opened = 0.; self.edge = 0.; self.speed = 1.; (self.soft, self.calm) = (soft, calm); }
        self.seen = pass;
        if !live { (self.opened, self.mix, self.edge, self.beat, self.soft, self.calm, self.before) = (1., 1., if edge { 1. } else { 0. }, 0., soft, calm, None); return; }
        let ease = |rate: f32| 1. - (-dt * rate).exp();
        self.speed += (if playing { 1. } else { 0. } - self.speed) * ease(2.5);
        self.time += dt * self.speed;
        self.beat = (self.beat * (-dt * 6.5).exp()).max(if playing { beat.clamp(0., 1.) } else { 0. } * ease(38.) + self.beat * (1. - ease(38.)));
        self.soft += (soft - self.soft) * ease(2.4);
        self.calm += (calm - self.calm) * ease(2.4);
        self.edge += (if edge { 1. } else { 0. } - self.edge) * ease(3.);
        if self.now.is_some() { self.opened = (self.opened + dt / 1.25).min(1.); self.mix = (self.mix + dt / 1.4).min(1.); }
        if self.mix >= 1. { self.before = None; }
    }
    /// Only brings the next song's cover in, for who draws it in another way.
    pub fn cover_step(&mut self, dt: f32, live: bool) {
        if self.now.is_some() { self.mix = if live { (self.mix + dt / 1.4).min(1.) } else { 1. }; }
        if self.mix >= 1. { self.before = None; }
    }
    /// Whether it still changes, so that another frame is needed.
    pub fn moves(&self, playing: bool) -> bool { playing || self.speed > 0.01 || self.now.is_some() && (self.opened < 1. || self.mix < 1.) }
    /// Shows `picture` from now on.
    pub fn show(&mut self, picture: Option<Arc<Picture>>) {
        // A cover that can't be had doesn't leave the last song's standing.
        let Some(picture) = picture else { (self.now, self.before) = (None, None); return };
        if self.now.as_ref().is_some_and(|p| p.id == picture.id) { return; }
        if self.now.is_none() { self.opened = 0.; }
        self.before = self.now.replace(picture);
        self.mix = if self.before.is_some() { 0. } else { 1. };
    }
    pub fn frame(&self, size: [f32; 2], first: [f32; 3], second: [f32; 3], cover: bool, alpha: f32) -> Frame {
        // Quick away from its small place, and slow to settle.
        let open = 1. - (1. - self.opened).powi(3);
        let open = open * open * (3. - 2. * open);
        Frame { size, time: self.time, now: self.now.clone().filter(|_| cover), before: self.before.clone(), mix: self.mix, open, shown: (self.opened * 6.).min(1.), beat: self.beat, edge: self.edge, first, second, soft: self.soft, calm: self.calm, alpha }
    }
}

/// Everything the shader needs for one frame.
#[derive(Clone)]
pub struct Frame { size: [f32; 2], time: f32, now: Option<Arc<Picture>>, before: Option<Arc<Picture>>, mix: f32, open: f32, shown: f32, beat: f32, edge: f32, first: [f32; 3], second: [f32; 3], soft: f32, calm: f32, alpha: f32 }

/// A cover as a texture, with smaller copies of it to blur from, mirrored past its edges.
pub fn upload(gl: &glow::Context, picture: &Picture) -> Option<glow::Texture> {
    unsafe {
        let t = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(t));
        for (key, value) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::MIRRORED_REPEAT), (glow::TEXTURE_WRAP_T, glow::MIRRORED_REPEAT)] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
        }
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, picture.side as i32, picture.side as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&picture.rgba)));
        gl.generate_mipmap(glow::TEXTURE_2D);
        gl.bind_texture(glow::TEXTURE_2D, None);
        Some(t)
    }
}

pub struct Living { program: Program, pictures: HashMap<String, glow::Texture>, rough: Option<Small>, small: bool }
impl Living {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        Ok(Self { program: Program::new(gl, include_str!("living.frag"))?, pictures: HashMap::new(), rough: None, small: true })
    }
    fn texture(&mut self, gl: &glow::Context, picture: &Picture) -> Option<glow::Texture> {
        if let Some(t) = self.pictures.get(&picture.id) { return Some(*t); }
        let t = upload(gl, picture)?;
        self.pictures.insert(picture.id.clone(), t);
        Some(t)
    }
    /// `screen` is the window's size in pixels.
    pub fn paint(&mut self, gl: &glow::Context, f: &Frame, screen: [i32; 2]) {
        let keep: Vec<&str> = [&f.now, &f.before].iter().filter_map(|p| p.as_ref().map(|p| p.id.as_str())).collect();
        let stale: Vec<String> = self.pictures.keys().filter(|k| !keep.contains(&k.as_str())).cloned().collect();
        for key in stale { if let Some(t) = self.pictures.remove(&key) { unsafe { gl.delete_texture(t) } } }
        unsafe { gl.active_texture(glow::TEXTURE0) }
        let now = f.now.as_ref().and_then(|p| self.texture(gl, p));
        let before = f.before.as_ref().and_then(|p| self.texture(gl, p)).or(now);
        if now.is_none() && f.edge < 0.001 { return; }
        let p = &self.program;
        p.start(gl);
        unsafe {
            gl.uniform_2_f32(p.at("u_size"), f.size[0], f.size[1]);
            for (name, value) in [("u_time", f.time), ("u_mix", f.mix), ("u_open", f.open), ("u_beat", f.beat), ("u_cover", if now.is_some() { f.shown } else { 0. }), ("u_edge", f.edge), ("u_alpha", f.alpha), ("u_soft", f.soft), ("u_calm", f.calm), ("u_rough_on", 0.)] { p.number(gl, name, value); }
            for (name, c) in [("u_first", f.first), ("u_second", f.second)] { gl.uniform_3_f32(p.at(name), c[0], c[1], c[2]); }
            let exposed = |p: &Option<Arc<Picture>>| p.as_ref().map(|p| 1. + ((0.095 / p.light.max(0.001)).clamp(0.08, 1.15) - 1.) * f.open);
            let first = exposed(&f.now).unwrap_or(1.);
            gl.uniform_2_f32(p.at("u_exposed"), first, exposed(&f.before).unwrap_or(first));
            p.picture(gl, "u_now", 0, now);
            p.picture(gl, "u_before", 1, before);
            for (n, name) in ["u_a", "u_b", "u_c"].into_iter().enumerate() { gl.uniform_1_i32(p.at(name), 2 + n as i32); }
            let size = crate::gpu::shrunk(screen, 4);
            if self.small && self.rough.as_ref().is_none_or(|s| !s.fits(size)) {
                if let Some(old) = self.rough.take() { old.destroy(gl); }
                gl.active_texture(glow::TEXTURE2);
                self.rough = Small::new(gl, 3, size);
                self.small = self.rough.is_some();
            }
            if let Some(rough) = &self.rough {
                gl.uniform_1_i32(p.at("u_rough"), 1);
                rough.draw(gl, || p.draw(gl));
                for (n, name) in ["u_a", "u_b", "u_c"].into_iter().enumerate() { p.picture(gl, name, 2 + n as u32, Some(rough.pictures[n])); }
                p.number(gl, "u_rough_on", 1.);
            }
            gl.uniform_1_i32(p.at("u_rough"), 0);
        }
        p.draw(gl);
        crate::gpu::release(gl, 5);
        self.program.end(gl);
    }
    pub fn destroy(&mut self, gl: &glow::Context) { for (_, t) in self.pictures.drain() { unsafe { gl.delete_texture(t) } } if let Some(small) = self.rough.take() { small.destroy(gl); } self.program.destroy(gl); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn picture(id: &str, w: u32, h: u32) -> Arc<Picture> { Arc::new(Picture::new(id.into(), image::DynamicImage::new_rgb8(w, h))) }
    #[test]
    fn pictures_are_square_and_not_larger_than_needed() {
        for (w, h, side) in [(1200, 1200, SIDE), (480, 480, 480), (300, 200, 200)] {
            let p = picture("a", w, h);
            assert_eq!((p.side, p.rgba.len()), (side, (side * side * 4) as usize));
        }
    }
    #[test]
    fn it_opens_moves_with_the_song_and_opens_anew() {
        let mut s = State::default();
        s.show(Some(picture("a", 8, 8)));
        for n in 0..200 { s.step(1. / 60., n + 10, true, 0.5, true, Blur::Some, true); }
        assert!(s.opened == 1. && s.time > 3. && s.beat > 0.3 && s.moves(true));
        // Paused, it comes to rest.
        for n in 200..500 { s.step(1. / 60., n + 10, false, 1., true, Blur::Some, true); }
        let at = s.time;
        s.step(1. / 60., 510, false, 1., true, Blur::Some, true);
        assert!(s.time - at < 0.001 && !s.moves(false));
        // The next song's cover comes in over this one, which is let go afterwards.
        s.show(Some(picture("b", 8, 8)));
        assert!(s.before.is_some() && s.mix == 0.);
        for n in 0..120 { s.step(1. / 60., n + 511, true, 0., true, Blur::Some, true); }
        assert!(s.before.is_none() && s.mix == 1.);
        s.step(1. / 60., 900, true, 0., true, Blur::Some, true);
        assert!(s.opened < 0.1);
        // Without animations it is simply there.
        s.step(1. / 60., 1900, true, 1., true, Blur::Some, false);
        assert!(s.opened == 1. && s.beat == 0.);
    }
}
