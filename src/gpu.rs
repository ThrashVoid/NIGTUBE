//! What the window's shader passes share: a program whose places for values are looked up once,
//! and small pictures of the graphics card that soft things are drawn into first.
use eframe::glow::{self, HasContext};
use std::collections::HashMap;

pub struct Program { pub id: glow::Program, pub vao: glow::VertexArray, places: HashMap<String, glow::UniformLocation> }
impl Program {
    /// A program that covers the whole target, with `uv` from 0 to 1, starting at the lower left.
    pub fn new(gl: &glow::Context, fragment: &str) -> Result<Self, String> {
        let version = if cfg!(target_arch = "wasm32") { "#version 300 es\n" } else { "#version 330 core\n" };
        unsafe {
            let id = gl.create_program()?;
            let mut made = Vec::new();
            for (kind, source) in [
                (glow::VERTEX_SHADER, format!("{version}out vec2 uv;void main(){{vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));uv=p;gl_Position=vec4(p*2.0-1.0,0,1);}}")),
                (glow::FRAGMENT_SHADER, format!("{version}{fragment}")),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, &source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) { return Err(gl.get_shader_info_log(shader)); }
                gl.attach_shader(id, shader);
                made.push(shader);
            }
            gl.link_program(id);
            if !gl.get_program_link_status(id) { return Err(gl.get_program_info_log(id)); }
            for shader in made { gl.detach_shader(id, shader); gl.delete_shader(shader); }
            let mut places = HashMap::new();
            for n in 0..gl.get_active_uniforms(id) {
                let Some(u) = gl.get_active_uniform(id, n) else { continue };
                if let Some(at) = gl.get_uniform_location(id, &u.name) { places.insert(u.name.trim_end_matches("[0]").to_owned(), at); }
            }
            Ok(Self { id, vao: gl.create_vertex_array()?, places })
        }
    }
    pub fn at(&self, name: &str) -> Option<&glow::UniformLocation> { self.places.get(name) }
    pub fn start(&self, gl: &glow::Context) { unsafe { gl.use_program(Some(self.id)); gl.bind_vertex_array(Some(self.vao)); } }
    pub fn draw(&self, gl: &glow::Context) { unsafe { gl.draw_arrays(glow::TRIANGLES, 0, 3) } }
    pub fn end(&self, gl: &glow::Context) { unsafe { gl.bind_vertex_array(None); gl.use_program(None); } }
    pub fn number(&self, gl: &glow::Context, name: &str, v: f32) { unsafe { gl.uniform_1_f32(self.at(name), v) } }
    pub fn picture(&self, gl: &glow::Context, name: &str, unit: u32, texture: Option<glow::Texture>) {
        unsafe {
            gl.active_texture(glow::TEXTURE0 + unit);
            gl.bind_texture(glow::TEXTURE_2D, texture);
            gl.uniform_1_i32(self.at(name), unit as i32);
        }
    }
    pub fn destroy(&self, gl: &glow::Context) { unsafe { gl.delete_program(self.id); gl.delete_vertex_array(self.vao) } }
}

/// Forgets the textures of the first few units again, as egui expects.
pub fn release(gl: &glow::Context, units: u32) {
    for unit in (0..units).rev() { unsafe { gl.active_texture(glow::TEXTURE0 + unit); gl.bind_texture(glow::TEXTURE_2D, None); } }
}

/// One or more pictures of the same size to draw into, with room for light finer than 8 bits.
pub struct Small { buffer: glow::Framebuffer, pub pictures: Vec<glow::Texture>, size: [i32; 2] }
impl Small {
    /// `None` where the graphics card can't draw into such pictures.
    pub fn new(gl: &glow::Context, count: usize, size: [i32; 2]) -> Option<Self> {
        unsafe {
            let before = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            let buffer = gl.create_framebuffer().ok()?;
            let mut small = Self { buffer, pictures: Vec::new(), size };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
            let mut which = Vec::new();
            for n in 0..count {
                let Ok(t) = gl.create_texture() else { break };
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                for (key, value) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
                }
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA16F as i32, size[0], size[1], 0, glow::RGBA, glow::HALF_FLOAT, glow::PixelUnpackData::Slice(None));
                which.push(glow::COLOR_ATTACHMENT0 + n as u32);
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0 + n as u32, glow::TEXTURE_2D, Some(t), 0);
                small.pictures.push(t);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.draw_buffers(&which);
            let good = small.pictures.len() == count && gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            gl.bind_framebuffer(glow::FRAMEBUFFER, before);
            if !good { small.destroy(gl); return None; }
            Some(small)
        }
    }
    pub fn size(&self) -> [i32; 2] { self.size }
    pub fn fits(&self, size: [i32; 2]) -> bool { self.size == size }
    /// Draws into the pictures, and leaves everything as egui had it.
    pub fn draw(&self, gl: &glow::Context, paint: impl FnOnce()) { self.draw_part(gl, self.size, paint) }
    /// The same, in the lower left part of them only.
    pub fn draw_part(&self, gl: &glow::Context, part: [i32; 2], paint: impl FnOnce()) {
        unsafe {
            let before = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            let (mut view, cut, blend) = ([0; 4], gl.is_enabled(glow::SCISSOR_TEST), gl.is_enabled(glow::BLEND));
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut view);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.buffer));
            gl.viewport(0, 0, part[0], part[1]);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            paint();
            gl.bind_framebuffer(glow::FRAMEBUFFER, before);
            gl.viewport(view[0], view[1], view[2], view[3]);
            if cut { gl.enable(glow::SCISSOR_TEST); }
            if blend { gl.enable(glow::BLEND); }
        }
    }
    pub fn destroy(&self, gl: &glow::Context) {
        unsafe { gl.delete_framebuffer(self.buffer); for t in &self.pictures { gl.delete_texture(*t) } }
    }
}

/// A size in pixels, divided by `by`, and never nothing.
pub fn shrunk(size: [i32; 2], by: i32) -> [i32; 2] { size.map(|v| ((v + by - 1) / by).max(1)) }
