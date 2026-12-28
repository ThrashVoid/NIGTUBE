//! Frosted-glass backdrop: one full-window shader pass painted behind every egui layer.
//! It draws a dark, slowly drifting field of artwork-coloured light, and frosted panes
//! (blurred, lightly refracted, with a bright rim) under every floating panel: sidebar,
//! toolbar, content, rail, the full-screen bars and the Up next card.
//! Text and controls are drawn by egui on top, so they stay crisp. The shader caps how
//! bright the field and panes can get, which keeps text contrast at WCAG AA (see `glass.frag`).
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
        let soft = image::imageops::blur(&small, 3.2);
        let rgba = soft.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        Self { id, rgba }
    }
}

/// Up to eight floating panes: `[x, y, width, height]` in points, and a corner radius each.
pub const PANES: usize = 8;

pub struct Glass {
    program: glow::Program,
    vao: glow::VertexArray,
    /// Uploaded cover smudges, by track id. Only the two in use are kept.
    art: HashMap<String, glow::Texture>,
    /// What was drawn behind the pane that is being drawn, copied off the screen.
    behind: Option<glow::Texture>,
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
        unsafe {
            let version = if cfg!(target_arch = "wasm32") { "#version 300 es\n" } else { "#version 330 core\n" };
            let program = gl.create_program()?;
            let vertex = gl.create_shader(glow::VERTEX_SHADER)?;
            let fragment = gl.create_shader(glow::FRAGMENT_SHADER)?;
            gl.shader_source(vertex, &format!("{version}out vec2 uv;void main(){{vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));uv=p;gl_Position=vec4(p*2.0-1.0,0,1);}}"));
            gl.shader_source(fragment, &format!("{version}{}", include_str!("glass.frag")));
            for shader in [vertex, fragment] {
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader)
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            for shader in [vertex, fragment] {
                gl.detach_shader(program, shader);
                gl.delete_shader(shader)
            }
            let vao = gl.create_vertex_array()?;
            Ok(Self { program, vao, art: HashMap::new(), behind: None })
        }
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
        unsafe {
            if self.behind.is_none() {
                let t = gl.create_texture().ok()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                for (key, value) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
                }
                self.behind = Some(t);
            }
            gl.bind_texture(glow::TEXTURE_2D, self.behind);
            gl.copy_tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB8, left, low, right - left, high - low, 0);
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
        unsafe {
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            let at = |name: &str| gl.get_uniform_location(self.program, name);
            gl.uniform_2_f32(at("u_size").as_ref(), f.size[0], f.size[1]);
            gl.uniform_2_f32(at("u_pointer").as_ref(), f.pointer[0], f.pointer[1]);
            gl.uniform_1_f32(at("u_time").as_ref(), f.time);
            gl.uniform_1_f32(at("u_immersive").as_ref(), f.immersive);
            gl.uniform_1_f32(at("u_liquid").as_ref(), f.liquid);
            gl.uniform_3_f32(at("u_accent").as_ref(), f.accent[0], f.accent[1], f.accent[2]);
            gl.uniform_3_f32(at("u_secondary").as_ref(), f.secondary[0], f.secondary[1], f.secondary[2]);
            let flat: Vec<f32> = f.panes.iter().flatten().copied().collect();
            gl.uniform_4_f32_slice(at("u_panes[0]").as_ref(), &flat);
            gl.uniform_1_f32_slice(at("u_radii[0]").as_ref(), &f.radii);
            gl.uniform_1_i32(at("u_mode").as_ref(), match f.pass { Pass::Window => 0, Pass::Over => 1, Pass::Melt(_) => 2 });
            gl.uniform_1_f32(at("u_alpha").as_ref(), f.alpha);
            gl.uniform_1_f32(at("u_dim").as_ref(), f.dim);
            gl.uniform_1_f32(at("u_scale").as_ref(), scale);
            gl.uniform_1_i32(at("u_behind").as_ref(), 2);
            if let Some([x, y, w, h]) = behind { gl.uniform_4_f32(at("u_behind_at").as_ref(), x, y, w, h); }
            if let Pass::Melt([a, b, c, d]) = f.pass { gl.uniform_4_f32(at("u_melt").as_ref(), a, b, c, d); }
            let amount = if now.is_some() { f.art_amount } else { 0. };
            gl.uniform_1_f32(at("u_art").as_ref(), amount);
            gl.uniform_1_f32(at("u_art_mix").as_ref(), f.art_mix);
            for (unit, (name, texture)) in [("u_art_now", now), ("u_art_before", before)].into_iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                gl.bind_texture(glow::TEXTURE_2D, texture);
                gl.uniform_1_i32(at(name).as_ref(), unit as i32);
            }
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            for unit in [2, 1, 0] {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }

    pub fn destroy(&mut self, gl: &glow::Context) {
        unsafe {
            for (_, t) in self.art.drain() {
                gl.delete_texture(t)
            }
            if let Some(t) = self.behind.take() { gl.delete_texture(t) }
            gl.delete_program(self.program);
            gl.delete_vertex_array(self.vao)
        }
    }
}
