//! Draws pictures away from the window, with the same egui code that draws in it: for films and
//! pictures to share. It has fonts and textures of its own and uses the window's OpenGL, so it
//! may only be used while the window updates.
use eframe::{egui, egui_glow, glow::{self, HasContext}};
use std::sync::Arc;

pub struct Studio {
    pub ctx: egui::Context,
    painter: egui_glow::Painter,
    target: glow::Framebuffer,
    texture: glow::Texture,
    size: [u32; 2],
    scale: f32,
    /// Its own pictures of the letters that `script` shapes.
    letters: crate::script::Letters,
}

impl Studio {
    /// Pictures of `size` pixels, `scale` of them to a point.
    pub fn new(gl: &Arc<glow::Context>, size: [u32; 2], scale: f32, look: crate::ui::look::Look) -> Result<Self, String> {
        let painter = egui_glow::Painter::new(gl.clone(), "", None, false).map_err(|e| e.to_string())?;
        if size[0].max(size[1]) as usize > painter.max_texture_side() { return Err("This computer's graphics can't draw a picture of this size".into()); }
        let (texture, target) = unsafe {
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, size[0] as i32, size[1] as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            let target = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
            let whole = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            if !whole { gl.delete_framebuffer(target); gl.delete_texture(texture); return Err("This computer's graphics can't draw away from the window".into()); }
            (texture, target)
        };
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx, look);
        crate::theme::apply_style(&ctx, false);
        let mut studio = Self { ctx, painter, target, texture, size, scale, letters: Default::default() };
        // The scale and the fonts are there from the second picture on.
        studio.draw(0., |_, _| {});
        Ok(studio)
    }
    /// Draws one picture, `time` seconds into the film. `draw` paints all of the rect it gets.
    pub fn draw(&mut self, time: f64, draw: impl FnOnce(&egui::Painter, egui::Rect)) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(self.size[0] as f32, self.size[1] as f32) / self.scale);
        let mut input = egui::RawInput { screen_rect: Some(screen), time: Some(time), max_texture_side: Some(self.painter.max_texture_side()), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.scale);
        self.letters.swap();
        let mut draw = Some(draw);
        let out = self.ctx.run(input, |ctx| if let Some(draw) = draw.take() { draw(&ctx.layer_painter(egui::LayerId::background()), screen); });
        self.letters.swap();
        let shapes = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let gl = self.painter.gl().clone();
        unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.target)); }
        self.painter.clear(self.size, [0., 0., 0., 1.]);
        self.painter.paint_and_update_textures(self.size, out.pixels_per_point, &shapes, &out.textures_delta);
        unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, None); }
    }
    /// The picture drawn last: red, green, blue and opacity, from the top left.
    pub fn pixels(&self) -> Vec<u8> {
        let gl = self.painter.gl();
        let [w, h] = self.size.map(|s| s as usize);
        let mut pixels = vec![0; w * h * 4];
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.target));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut pixels)));
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        // OpenGL starts at the foot.
        let (upper, lower) = pixels.split_at_mut(h / 2 * w * 4);
        for (a, b) in upper.chunks_exact_mut(w * 4).zip(lower.rchunks_exact_mut(w * 4)) { a.swap_with_slice(b); }
        pixels
    }
}
impl Drop for Studio {
    fn drop(&mut self) {
        let gl = self.painter.gl().clone();
        unsafe { gl.delete_framebuffer(self.target); gl.delete_texture(self.texture); }
        self.painter.destroy();
    }
}
