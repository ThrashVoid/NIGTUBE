//! The visualizer: what a song looks like while it has no words to show. Each look is one shader
//! pass (`visual/*.frag`) made from the cover, its colours and the last seconds of the sound
//! (see `spectrum`).
use crate::living::Picture;
use crate::spectrum::{ROWS, WIDE};
use eframe::glow::{self, HasContext};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Look { Horizon, Silk, Paper, Mercury, Lamps }
impl Look {
    pub const ALL: [Self; 5] = [Self::Mercury, Self::Paper, Self::Silk, Self::Horizon, Self::Lamps];
    pub fn key(self) -> &'static str { match self { Self::Horizon => "horizon", Self::Silk => "silk", Self::Paper => "paper", Self::Mercury => "mercury", Self::Lamps => "lamps" } }
    pub fn name(self) -> &'static str { match self { Self::Horizon => "Moonrise", Self::Silk => "Silk", Self::Paper => "Papercut", Self::Mercury => "Liquid metal", Self::Lamps => "Light wall" } }
    pub fn from_key(key: &str) -> Option<Self> { Self::ALL.into_iter().find(|l| l.key() == key) }
    /// The look a song gets where that is left to it: always the same one.
    pub fn of(song: &str) -> Self {
        let n = song.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        Self::ALL[((n ^ n >> 32) % Self::ALL.len() as u64) as usize]
    }
    fn source(self) -> &'static str {
        match self { Self::Horizon => include_str!("visual/horizon.frag"), Self::Silk => include_str!("visual/silk.frag"), Self::Paper => include_str!("visual/paper.frag"), Self::Mercury => include_str!("visual/mercury.frag"), Self::Lamps => include_str!("visual/lamps.frag") }
    }
    /// How many pixels it is worked out for at most. Larger screens get it enlarged, which the
    /// soft ones don't show.
    fn most(self) -> f32 { if self == Self::Mercury { 1.0e6 } else { 2.3e6 } }
}

/// Everything a look needs for one frame.
#[derive(Clone)]
pub struct Frame {
    pub look: Look,
    /// Seconds it has moved.
    pub time: f32,
    /// The ring of moments and where it is, as `spectrum::Watcher` has them.
    pub rows: Arc<Vec<f32>>,
    pub head: f32,
    pub now: Option<Arc<Picture>>,
    pub before: Option<Arc<Picture>>,
    pub mix: f32,
    pub colours: [[f32; 3]; 3],
    /// Low, middle, high, all of it, and the beat.
    pub levels: [f32; 5],
    pub alpha: f32,
    /// A share of the pixels it would like, for slow computers.
    pub quality: f32,
}

pub struct Engine {
    vao: glow::VertexArray,
    looks: HashMap<Look, glow::Program>,
    copy: glow::Program,
    rows: glow::Texture,
    pictures: HashMap<String, glow::Texture>,
    small: Option<(glow::Framebuffer, glow::Texture, [i32; 2])>,
}
pub(crate) unsafe fn program(gl: &glow::Context, fragment: &str) -> Result<glow::Program, String> { unsafe {
    let version = if cfg!(target_arch = "wasm32") { "#version 300 es\n" } else { "#version 330 core\n" };
    let program = gl.create_program()?;
    let vertex = "out vec2 uv;void main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));uv=p;gl_Position=vec4(p*2.0-1.0,0,1);}";
    for (kind, source) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, &format!("{version}{source}"));
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) { let why = gl.get_shader_info_log(shader); gl.delete_shader(shader); gl.delete_program(program); return Err(why); }
        gl.attach_shader(program, shader);
        // It goes with the program.
        gl.delete_shader(shader);
    }
    gl.link_program(program);
    if !gl.get_program_link_status(program) { let why = gl.get_program_info_log(program); gl.delete_program(program); return Err(why); }
    Ok(program)
} }
impl Engine {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let copy = program(gl, include_str!("visual/copy.frag"))?;
            let rows = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(rows));
            for (key, value) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::REPEAT)] { gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32); }
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R16F as i32, WIDE as i32, ROWS as i32, 0, glow::RED, glow::FLOAT, glow::PixelUnpackData::Slice(None));
            gl.bind_texture(glow::TEXTURE_2D, None);
            Ok(Self { vao: gl.create_vertex_array()?, looks: HashMap::new(), copy, rows, pictures: HashMap::new(), small: None })
        }
    }
    fn picture(&mut self, gl: &glow::Context, picture: &Picture) -> Option<glow::Texture> {
        if let Some(t) = self.pictures.get(&picture.id) { return Some(*t); }
        let t = crate::living::upload(gl, picture)?;
        self.pictures.insert(picture.id.clone(), t);
        Some(t)
    }
    /// The smaller picture a look is drawn in before it is enlarged.
    unsafe fn small(&mut self, gl: &glow::Context, size: [i32; 2]) -> Option<(glow::Framebuffer, glow::Texture)> { unsafe {
        if let Some((target, texture, was)) = self.small { if was == size { return Some((target, texture)); } gl.delete_framebuffer(target); gl.delete_texture(texture); self.small = None; }
        let texture = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        for (key, value) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] { gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32); }
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, size[0], size[1], 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
        let target = gl.create_framebuffer().ok()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE { gl.delete_framebuffer(target); gl.delete_texture(texture); return None; }
        self.small = Some((target, texture, size));
        Some((target, texture))
    } }
    /// Draws into `place`: left, foot, width and height in pixels.
    pub fn paint(&mut self, gl: &glow::Context, f: &Frame, place: [i32; 4]) -> Result<(), String> {
        let [left, foot, w, h] = place;
        if w < 1 || h < 1 { return Ok(()); }
        let shader = match self.looks.get(&f.look) { Some(p) => *p, None => { let p = unsafe { program(gl, &format!("{}{}", include_str!("visual/common.glsl"), f.look.source())) }?; self.looks.insert(f.look, p); p } };
        let keep: Vec<&str> = [&f.now, &f.before].iter().filter_map(|p| p.as_ref().map(|p| p.id.as_str())).collect();
        self.pictures.retain(|k, t| keep.contains(&k.as_str()) || { unsafe { gl.delete_texture(*t) }; false });
        unsafe { gl.active_texture(glow::TEXTURE0); }
        let now = f.now.as_ref().and_then(|p| self.picture(gl, p));
        let before = f.before.as_ref().and_then(|p| self.picture(gl, p)).or(now);
        let share = (f.look.most() * f.quality / (w as f32 * h as f32)).sqrt().min(1.);
        let size = if share < 0.97 { [((w as f32 * share) as i32).max(16), ((h as f32 * share) as i32).max(16)] } else { [w, h] };
        unsafe {
            let screen = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            // Metal has hard edges, which are smoothed on the way to the screen.
            let small = if size != [w, h] || f.look == Look::Mercury { self.small(gl, size) } else { None };
            if let Some((target, _)) = small {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
                gl.disable(glow::SCISSOR_TEST);
                gl.disable(glow::BLEND);
                gl.viewport(0, 0, size[0], size[1]);
            } else { gl.bind_framebuffer(glow::FRAMEBUFFER, screen); gl.viewport(left, foot, w, h); }
            gl.use_program(Some(shader));
            gl.bind_vertex_array(Some(self.vao));
            let at = |name: &str| gl.get_uniform_location(shader, name);
            let size = if small.is_some() { size } else { [w, h] };
            gl.uniform_2_f32(at("u_size").as_ref(), size[0] as f32, size[1] as f32);
            let [low, mid, high, full, beat] = f.levels;
            for (name, value) in [("u_time", f.time), ("u_head", f.head), ("u_mix", f.mix), ("u_has", if now.is_some() { 1. } else { 0. }), ("u_low", low), ("u_mid", mid), ("u_high", high), ("u_full", full), ("u_beat", beat), ("u_alpha", f.alpha)] { gl.uniform_1_f32(at(name).as_ref(), value); }
            for (name, c) in ["u_first", "u_second", "u_third"].into_iter().zip(f.colours) { gl.uniform_3_f32(at(name).as_ref(), c[0], c[1], c[2]); }
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            for (unit, (name, texture)) in [("u_rows", Some(self.rows)), ("u_now", now), ("u_before", before)].into_iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                gl.bind_texture(glow::TEXTURE_2D, texture);
                if unit == 0 {
                    let bytes = std::slice::from_raw_parts(f.rows.as_ptr() as *const u8, f.rows.len() * 4);
                    gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, WIDE as i32, ROWS as i32, glow::RED, glow::FLOAT, glow::PixelUnpackData::Slice(Some(bytes)));
                }
                gl.uniform_1_i32(at(name).as_ref(), unit as i32);
            }
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            if let Some((_, texture)) = small {
                gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
                gl.enable(glow::SCISSOR_TEST);
                gl.enable(glow::BLEND);
                gl.viewport(left, foot, w, h);
                gl.use_program(Some(self.copy));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.uniform_1_i32(gl.get_uniform_location(self.copy, "u_picture").as_ref(), 0);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            for unit in [2, 1, 0] { gl.active_texture(glow::TEXTURE0 + unit); gl.bind_texture(glow::TEXTURE_2D, None); }
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
        Ok(())
    }
    pub fn destroy(self, gl: &glow::Context) {
        unsafe {
            for (_, t) in self.pictures { gl.delete_texture(t); }
            for (_, p) in self.looks { gl.delete_program(p); }
            if let Some((target, texture, _)) = self.small { gl.delete_framebuffer(target); gl.delete_texture(texture); }
            gl.delete_program(self.copy); gl.delete_texture(self.rows); gl.delete_vertex_array(self.vao);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn songs_get_a_look_of_their_own_and_keep_it() {
        for look in Look::ALL { assert_eq!(Look::from_key(look.key()), Some(look)); }
        let counts = (0..500).fold(HashMap::new(), |mut m, n| { *m.entry(Look::of(&format!("song{n}"))).or_insert(0) += 1; m });
        assert!(counts.len() == 5 && counts.values().all(|n| *n > 50), "{counts:?}");
        assert_eq!(Look::of("dQw4w9WgXcQ"), Look::of("dQw4w9WgXcQ"));
    }
}
