//! Frosted-glass backdrop: one full-window shader pass painted behind every egui layer.
//! It draws a dark, slowly drifting field of artwork-coloured light, and frosted panes
//! (blurred, lightly refracted, with a bright rim) under every floating panel: sidebar,
//! toolbar, content, rail, the full-screen bars and the Up next card.
//! Text and controls are drawn by egui on top, so they stay crisp. The shader caps how
//! bright the field and panes can get, which keeps text contrast at WCAG AA (see `glass.frag`).
use eframe::glow::{self, HasContext};

/// Up to eight floating panes: `[x, y, width, height]` in points, and a corner radius each.
pub const PANES: usize = 8;

pub struct Glass {
    program: glow::Program,
    vao: glow::VertexArray,
}

/// Everything the shader needs for one frame.
#[derive(Clone, Copy)]
pub struct Frame {
    pub size: [f32; 2],
    pub time: f32,
    pub pointer: [f32; 2],
    pub accent: [f32; 3],
    pub secondary: [f32; 3],
    /// 0 for the library, 1 for the full-screen player (broad ambient artwork light).
    pub immersive: f32,
    /// How much of the desktop shows through the window: 0 opaque, 1 the clearest setting.
    pub clear: f32,
    pub panes: [[f32; 4]; PANES],
    pub radii: [f32; PANES],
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
            Ok(Self { program, vao })
        }
    }

    pub fn paint(&self, gl: &glow::Context, f: &Frame) {
        unsafe {
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            let at = |name: &str| gl.get_uniform_location(self.program, name);
            gl.uniform_2_f32(at("u_size").as_ref(), f.size[0], f.size[1]);
            gl.uniform_2_f32(at("u_pointer").as_ref(), f.pointer[0], f.pointer[1]);
            gl.uniform_1_f32(at("u_time").as_ref(), f.time);
            gl.uniform_1_f32(at("u_immersive").as_ref(), f.immersive);
            gl.uniform_1_f32(at("u_clear").as_ref(), f.clear);
            gl.uniform_3_f32(at("u_accent").as_ref(), f.accent[0], f.accent[1], f.accent[2]);
            gl.uniform_3_f32(at("u_secondary").as_ref(), f.secondary[0], f.secondary[1], f.secondary[2]);
            let flat: Vec<f32> = f.panes.iter().flatten().copied().collect();
            gl.uniform_4_f32_slice(at("u_panes[0]").as_ref(), &flat);
            gl.uniform_1_f32_slice(at("u_radii[0]").as_ref(), &f.radii);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }

    pub fn destroy(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_program(self.program);
            gl.delete_vertex_array(self.vao)
        }
    }
}
