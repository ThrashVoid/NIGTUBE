use eframe::glow::{self, HasContext};
pub struct Glass {
    program: glow::Program,
    vao: glow::VertexArray,
}
impl Glass {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let version = if cfg!(target_arch = "wasm32") {
                "#version 300 es\n"
            } else {
                "#version 330 core\n"
            };
            let program = gl.create_program()?;
            let vertex = gl.create_shader(glow::VERTEX_SHADER)?;
            let fragment = gl.create_shader(glow::FRAGMENT_SHADER)?;
            gl.shader_source(vertex,&format!("{version}out vec2 uv;void main(){{vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));uv=p;gl_Position=vec4(p*2.0-1.0,0,1);}}"));
            gl.shader_source(
                fragment,
                &format!("{version}{}", include_str!("liquid.frag")),
            );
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
    pub fn paint(
        &self,
        gl: &glow::Context,
        size: [f32; 2],
        time: f32,
        pointer: [f32; 2],
        accent: [f32; 3],
        secondary: [f32; 3],
        strength: f32,
        immersive: f32,
        panels: [[f32; 4]; 5],
    ) {
        unsafe {
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.uniform_2_f32(
                gl.get_uniform_location(self.program, "u_size").as_ref(),
                size[0],
                size[1],
            );
            gl.uniform_2_f32(
                gl.get_uniform_location(self.program, "u_pointer").as_ref(),
                pointer[0],
                pointer[1],
            );
            gl.uniform_1_f32(
                gl.get_uniform_location(self.program, "u_time").as_ref(),
                time,
            );
            gl.uniform_1_f32(
                gl.get_uniform_location(self.program, "u_strength").as_ref(),
                strength,
            );
            gl.uniform_1_f32(gl.get_uniform_location(self.program, "u_immersive").as_ref(), immersive);
            gl.uniform_3_f32(
                gl.get_uniform_location(self.program, "u_accent").as_ref(),
                accent[0],
                accent[1],
                accent[2],
            );
            gl.uniform_3_f32(
                gl.get_uniform_location(self.program, "u_secondary")
                    .as_ref(),
                secondary[0],
                secondary[1],
                secondary[2],
            );
            let flat: Vec<f32> = panels.into_iter().flatten().collect();
            gl.uniform_4_f32_slice(
                gl.get_uniform_location(self.program, "u_panels[0]")
                    .as_ref(),
                &flat,
            );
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
