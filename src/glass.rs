//! Frosted-glass backdrop: one full-window shader pass painted behind every egui layer.
//! It draws a dark, slowly drifting field of artwork-coloured light, and frosted panes
//! (blurred, lightly refracted, with a bright rim) under every floating panel: sidebar,
//! toolbar, content, rail, the full-screen bars and the Up next card.
//! Text and controls are drawn by egui on top, so they stay crisp. The shader caps how
//! bright the field and panes can get, which keeps text contrast at WCAG AA (see `glass.frag`).
use crate::gpu::{Program, Small};
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::Arc;

/// Edge of the smudged cover thumbnail, in pixels. It is blurred hard on the CPU, so the
/// GPU's linear filtering stretches it over the whole window without visible steps.
pub const SMUDGE: u32 = 64;

/// A tiny, heavily blurred square of a song's cover art: the backdrop while it plays.
pub struct Smudge {
    pub id: String,
    pub rgba: Vec<u8>,
}

impl Smudge {
    /// Crops the cover to its centre square (dropping the black bars of a 4:3 YouTube
    /// thumbnail first), shrinks it and blurs it until no detail is left, only colour.
    pub fn from_image(id: String, image: &image::DynamicImage) -> Self {
        let rgb = image.to_rgb8();
        let (w, h) = rgb.dimensions();
        // hqdefault: a 16:9 picture letterboxed inside 4:3. Keep the middle three quarters.
        let (y0, ch) = if w * 3 == h * 4 { (h / 8, h * 3 / 4) } else { (0, h) };
        let side = w.min(ch).max(1);
        let x0 = (w - side) / 2;
        let y0 = y0 + (ch - side) / 2;
        let square = image::imageops::crop_imm(&rgb, x0, y0, side, side).to_image();
        let small = image::imageops::resize(&square, SMUDGE, SMUDGE, image::imageops::FilterType::Triangle);
        let soft = image::imageops::blur(&one_light(small), 8.);
        let rgba = soft.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        Self { id, rgba }
    }
}

/// The picture in the light of its strongest colour and that colour's neighbours: blurred together,
/// opposite colours only make mud. A picture without colour stays as it is.
fn one_light(mut picture: image::RgbImage) -> image::RgbImage {
    // Hue from 0 to 6, how colourful, and how light.
    let parts = |p: &image::Rgb<u8>| {
        let [r, g, b] = p.0.map(|v| v as f32 / 255.);
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let c = most - least;
        let h = if c < 0.001 { 0. } else if most == r { ((g - b) / c).rem_euclid(6.) } else if most == g { (b - r) / c + 2. } else { (r - g) / c + 4. };
        (h, c, (most + least) * 0.5)
    };
    let mut hues = [0f32; 24];
    let (mut sum, mut all) = (0., 0.);
    for p in picture.pixels() {
        let (h, c, _) = parts(p);
        hues[(h * 4.) as usize % 24] += c * c;
        sum += c;
        all += 1.;
    }
    if sum / all < 0.05 { return picture; }
    let near = |n: usize| hues[(n + 23) % 24] * 0.6 + hues[n] + hues[(n + 1) % 24] * 0.6;
    let lead = (0..24).max_by(|a, b| near(*a).total_cmp(&near(*b))).unwrap_or(0) as f32 / 4. + 0.125;
    for p in picture.pixels_mut() {
        let (h, c, l) = parts(p);
        // How far round the circle it is from the leading colour, at most two thirds of a sixth.
        let away = (h - lead + 3.).rem_euclid(6.) - 3.;
        let kept = if away.abs() < 0.7 { c } else { c * 0.55 };
        let (h, c) = ((lead + away.clamp(-0.6, 0.6)).rem_euclid(6.), kept.max(0.22 * (1. - (2. * l - 1.).abs())));
        let x = c * (1. - (h % 2. - 1.).abs());
        let rgb = match h as u8 { 0 => [c, x, 0.], 1 => [x, c, 0.], 2 => [0., c, x], 3 => [0., x, c], 4 => [x, 0., c], _ => [c, 0., x] };
        // Light parts of a cover are paper, not lamps.
        let base = (l - c * 0.5).max(0.) * 0.55;
        p.0 = rgb.map(|v| ((v + base).clamp(0., 1.) * 255.) as u8);
    }
    picture
}

/// Up to eight floating panes: `[x, y, width, height]` in points, and a corner radius each.
pub const PANES: usize = 8;

pub struct Glass {
    /// One program for each part (see `glass.frag`), made when it is first needed.
    parts: [Option<Program>; 5],
    /// Uploaded cover smudges, by track id. Only the two in use are kept.
    art: HashMap<String, glow::Texture>,
    /// What was drawn behind the pane that is being drawn, copied off the screen, its size, and
    /// the small picture it is blurred into.
    behind: Option<(glow::Texture, [i32; 2])>,
    blurred: Option<Small>,
    /// The field behind everything, drawn small, and what it was drawn from.
    field: Option<Small>,
    drawn: Option<(Vec<f32>, [Option<glow::Texture>; 2])>,
    /// Whether this graphics card can draw into small pictures.
    small: bool,
}

const FIELD: usize = 3;
const BLUR: usize = 4;
fn part(gl: &glow::Context, n: usize) -> Result<Program, String> {
    Program::new(gl, &format!("#define PART {n}\n{}", include_str!("glass.frag")))
}

/// What one pass draws.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pass {
    /// The backdrop, with the panes set into it.
    Window,
    /// The first pane, as glass over everything drawn so far.
    Over,
    /// The backdrop once more along the top and bottom, so that what scrolls there melts away:
    /// solid until the first height and gone at the second, gone at the third and solid from the last.
    Melt([f32; 4]),
}

/// Everything the shader needs for one frame.
#[derive(Clone)]
pub struct Frame {
    pub size: [f32; 2],
    pub time: f32,
    pub pointer: [f32; 2],
    pub accent: [f32; 3],
    pub secondary: [f32; 3],
    /// 0 for the library, 1 for the full-screen player (broad ambient artwork light).
    pub immersive: f32,
    /// 0 frosted glass, 1 liquid glass.
    pub liquid: f32,
    pub panes: [[f32; 4]; PANES],
    pub radii: [f32; PANES],
    /// The playing song's smudged cover, and the one it is fading in over.
    pub art: Option<Arc<Smudge>>,
    pub art_before: Option<Arc<Smudge>>,
    /// 0 shows `art_before`, 1 shows `art` (the crossfade between songs).
    pub art_mix: f32,
    /// How much of the cover backdrop shows: 0 none (stopped), 1 all (playing).
    pub art_amount: f32,
    pub pass: Pass,
    pub alpha: f32,
    /// Darkens the backdrop and the glass, 0 to 1.
    pub dim: f32,
}

impl Glass {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let mut parts = [None, None, None, None, None];
        for n in 0..3 { parts[n] = Some(part(gl, n)?); }
        // Without these two it still works, only slower; a pane then is see-through, not blurred.
        for n in 3..5 { parts[n] = part(gl, n).map_err(|e| crate::trace::log("glass", e)).ok(); }
        let small = parts[FIELD].is_some();
        Ok(Self { parts, art: HashMap::new(), behind: None, blurred: None, field: None, drawn: None, small })
    }

    /// Uploads a smudge the first time it is needed, and frees ones no longer shown.
    fn texture(&mut self, gl: &glow::Context, smudge: &Smudge) -> Option<glow::Texture> {
        if let Some(t) = self.art.get(&smudge.id) {
            return Some(*t);
        }
        unsafe {
            let t = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            for (key, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
            }
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(
                glow::TEXTURE_2D, 0, glow::RGBA8 as i32, SMUDGE as i32, SMUDGE as i32, 0,
                glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&smudge.rgba)),
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            self.art.insert(smudge.id.clone(), t);
            Some(t)
        }
    }

    /// Copies the part of the screen under a pane, with smaller copies of it to blur from.
    /// Gives its corner and size in pixels.
    fn look_behind(&mut self, gl: &glow::Context, f: &Frame, scale: f32, screen: [i32; 2]) -> Option<[f32; 4]> {
        const ROOM: f32 = 40.;
        let [x, y, w, h] = f.panes[0];
        let left = (((x - ROOM) * scale) as i32).max(0);
        let right = (((x + w + ROOM) * scale) as i32).min(screen[0]);
        let low = screen[1] - (((y + h + ROOM) * scale) as i32).min(screen[1]);
        let high = screen[1] - (((y - ROOM) * scale) as i32).max(0);
        if right <= left || high <= low { return None; }
        let size = [right - left, high - low];
        unsafe {
            let t = match self.behind {
                Some((t, _)) => t,
                None => {
                    let t = gl.create_texture().ok()?;
                    gl.bind_texture(glow::TEXTURE_2D, Some(t));
                    for (key, value) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                        gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
                    }
                    t
                }
            };
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            // The room for it is kept while the pane keeps its size.
            if self.behind.is_some_and(|(_, s)| s == size) { gl.copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, left, low, size[0], size[1]); }
            else { gl.copy_tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB8, left, low, size[0], size[1], 0); }
            self.behind = Some((t, size));
            gl.generate_mipmap(glow::TEXTURE_2D);
        }
        Some([left as f32, low as f32, (right - left) as f32, (high - low) as f32])
    }

    /// `scale` is how many pixels a point has, and `screen` the window's size in pixels.
    pub fn paint(&mut self, gl: &glow::Context, f: &Frame, scale: f32, screen: [i32; 2]) {
        let keep: Vec<&str> = [&f.art, &f.art_before].iter().filter_map(|a| a.as_ref().map(|s| s.id.as_str())).collect();
        let stale: Vec<String> = self.art.keys().filter(|k| !keep.contains(&k.as_str())).cloned().collect();
        for key in stale {
            if let Some(t) = self.art.remove(&key) {
                unsafe { gl.delete_texture(t) }
            }
        }
        let now = f.art.as_ref().and_then(|s| self.texture(gl, s));
        let before = f.art_before.as_ref().and_then(|s| self.texture(gl, s));
        // With one cover, both slots show it; the crossfade only matters between two.
        let (now, before) = (now.or(before), before.or(now));
        unsafe { gl.active_texture(glow::TEXTURE2) }
        let behind = if f.pass == Pass::Over { self.look_behind(gl, f, scale, screen) } else { None };
        if f.pass == Pass::Over && behind.is_none() { return; }
        let amount = if now.is_some() { f.art_amount } else { 0. };
        let count = f.panes.iter().rposition(|p| p[2] >= 1.).map_or(0, |n| n + 1);
        let set = |p: &Program| unsafe {
            p.start(gl);
            gl.uniform_2_f32(p.at("u_size"), f.size[0], f.size[1]);
            gl.uniform_2_f32(p.at("u_pointer"), f.pointer[0], f.pointer[1]);
            for (name, v) in [("u_time", f.time), ("u_immersive", f.immersive), ("u_liquid", f.liquid), ("u_alpha", f.alpha), ("u_dim", f.dim), ("u_scale", scale), ("u_art", amount), ("u_art_mix", f.art_mix), ("u_field_on", 0.)] { p.number(gl, name, v); }
            gl.uniform_3_f32(p.at("u_accent"), f.accent[0], f.accent[1], f.accent[2]);
            gl.uniform_3_f32(p.at("u_secondary"), f.secondary[0], f.secondary[1], f.secondary[2]);
            let flat: Vec<f32> = f.panes.iter().flatten().copied().collect();
            gl.uniform_4_f32_slice(p.at("u_panes"), &flat);
            gl.uniform_1_f32_slice(p.at("u_radii"), &f.radii);
            gl.uniform_1_i32(p.at("u_count"), count as i32);
            if let Some([x, y, w, h]) = behind { gl.uniform_4_f32(p.at("u_behind_at"), x, y, w, h); }
            if let Pass::Melt([a, b, c, d]) = f.pass { gl.uniform_4_f32(p.at("u_melt"), a, b, c, d); }
            p.picture(gl, "u_art_now", 0, now);
            p.picture(gl, "u_art_before", 1, before);
            for (name, unit) in [("u_behind", 2), ("u_field", 3), ("u_ready", 4)] { gl.uniform_1_i32(p.at(name), unit); }
        };
        unsafe { gl.active_texture(glow::TEXTURE3) }
        if f.pass != Pass::Over && self.small { self.draw_field(gl, f, amount, [now, before], screen, &set); }
        let under = behind.and_then(|b| self.blur(gl, [b[2] as i32, b[3] as i32], if f.liquid > 0.5 { 2 } else { 4 }, scale, &set));
        let n = match f.pass { Pass::Window => 0, Pass::Over => 1, Pass::Melt(_) => 2 };
        let Some(p) = &self.parts[n] else { return };
        set(p);
        if let Some(small) = self.field.as_ref().filter(|_| f.pass != Pass::Over) {
            p.picture(gl, "u_field", 3, Some(small.pictures[0]));
            p.picture(gl, "u_ready", 4, Some(small.pictures[1]));
            p.number(gl, "u_field_on", 1.);
        }
        if let Some([_, _, w, h]) = behind {
            let (picture, size) = match under { Some((t, size)) => (Some(t), size.map(|v| v as f32)), None => (self.behind.map(|b| b.0), [w, h]) };
            p.picture(gl, "u_behind", 2, picture);
            unsafe { gl.uniform_2_f32(p.at("u_behind_part"), size[0], size[1]); }
        }
        p.draw(gl);
        p.end(gl);
        crate::gpu::release(gl, 5);
    }

    /// Draws the field behind everything, if it changed since the last time.
    fn draw_field(&mut self, gl: &glow::Context, f: &Frame, amount: f32, art: [Option<glow::Texture>; 2], screen: [i32; 2], set: &impl Fn(&Program)) {
        let size = crate::gpu::shrunk(screen, 8);
        if self.field.as_ref().is_none_or(|s| !s.fits(size)) {
            if let Some(old) = self.field.take() { old.destroy(gl); }
            (self.field, self.drawn) = (Small::new(gl, 2, size), None);
            self.small = self.field.is_some();
        }
        let (Some(small), Some(p)) = (&self.field, &self.parts[FIELD]) else { return };
        let mut from = vec![f.size[0], f.size[1], f.time, f.immersive, amount, f.art_mix, f.dim];
        from.extend(f.accent);
        from.extend(f.secondary);
        let from = (from, art);
        if self.drawn.as_ref() == Some(&from) { return; }
        set(p);
        small.draw(gl, || p.draw(gl));
        self.drawn = Some(from);
    }

    /// Blurs what is behind a pane, into a picture `by` times smaller. Gives it and how much of it is used.
    fn blur(&mut self, gl: &glow::Context, size: [i32; 2], by: i32, scale: f32, set: &impl Fn(&Program)) -> Option<(glow::Texture, [i32; 2])> {
        let p = self.parts[BLUR].as_ref()?;
        let size = crate::gpu::shrunk(size, by * (scale.round() as i32).max(1));
        // Panes of several sizes share it: it only grows.
        if self.blurred.as_ref().is_none_or(|s| s.size()[0] < size[0] || s.size()[1] < size[1]) {
            let had = self.blurred.as_ref().map_or([0, 0], |s| s.size());
            if let Some(old) = self.blurred.take() { old.destroy(gl); }
            self.blurred = Small::new(gl, 1, [0, 1].map(|n| (size[n].max(had[n]) + 31) / 32 * 32));
            if self.blurred.is_none() { self.parts[BLUR] = None; return None; }
        }
        let small = self.blurred.as_ref()?;
        set(p);
        p.picture(gl, "u_behind", 2, self.behind.map(|b| b.0));
        unsafe { gl.uniform_2_f32(p.at("u_behind_part"), size[0] as f32, size[1] as f32); }
        small.draw_part(gl, size, || p.draw(gl));
        Some((small.pictures[0], size))
    }

    pub fn destroy(&mut self, gl: &glow::Context) {
        unsafe {
            for (_, t) in self.art.drain() {
                gl.delete_texture(t)
            }
            if let Some((t, _)) = self.behind.take() { gl.delete_texture(t) }
        }
        for small in [self.field.take(), self.blurred.take()].into_iter().flatten() { small.destroy(gl); }
        for p in self.parts.iter().flatten() { p.destroy(gl); }
    }
}
