use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
#[path = "brand_pixels.rs"]
mod pixels;

pub fn icon() -> egui::IconData {
    egui::IconData { rgba: pixels::rgba(256), width: 256, height: 256 }
}
pub fn texture(ctx: &egui::Context) -> egui::TextureHandle {
    ctx.load_texture("nigtube-brand", egui::ColorImage::from_rgba_unmultiplied([256, 256], &pixels::rgba(256)), egui::TextureOptions::LINEAR)
}

// A native, silent intro: no media decoder, browser or external video assets.
pub fn intro(ctx: &egui::Context, _logo: &egui::TextureHandle, time: f32, motion: bool) -> bool {
    let duration = if motion { 1.8 } else { 0.25 };
    if time >= duration { return false; }
    if time > 0.12 && ctx.input(|i| i.pointer.any_click() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))) { return false; }
    let ease = |x: f32| { let x = x.clamp(0., 1.); x * x * (3. - 2. * x) };
    let fade = if motion { 1. - ease((time - 1.48) / 0.32) } else { 1. };
    let tint = |rgb: [u8; 3], alpha: f32| Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], (alpha * fade).clamp(0., 255.) as u8);
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("brand-intro"))
        .fixed_pos(screen.min).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.set_min_size(screen.size());
            ui.interact(screen, egui::Id::new("intro-input"), egui::Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(screen, 0., tint([8, 8, 8], 255.));
            let centre = screen.center() - Vec2::new(0., 24.);
            let size = 156.;
            for (i, (x, half)) in [(0.33_f32, 0.245_f32), (0.50, 0.175), (0.67, 0.105)].into_iter().enumerate() {
                let reveal = if motion { ease((time - i as f32 * 0.09) / 0.52) } else { 1. };
                let height = (half * 2. * size) * (0.18 + 0.82 * reveal);
                let bar = Rect::from_center_size(centre + Vec2::new((x - 0.5) * size, (1. - reveal) * 10.), Vec2::new(size * 0.104, height.max(size * 0.104)));
                p.rect_filled(bar, size * 0.052, tint([250, 250, 250], 255. * reveal));
            }
            let word = if motion { ease((time - 0.40) / 0.40) } else { 1. };
            for (i, ch) in "NIGTUBE".chars().enumerate() {
                p.text(centre + Vec2::new((i as f32 - 3.) * 19., 80.), egui::Align2::CENTER_CENTER, ch,
                    egui::FontId::new(23., egui::FontFamily::Name("bold".into())), tint([250, 250, 250], 255. * word));
            }
            p.text(Pos2::new(screen.center().x, screen.bottom() - 34.), egui::Align2::CENTER_CENTER, "Click or press any key to skip",
                egui::FontId::proportional(11.), tint([145, 145, 145], 130. * word));
        });
    ctx.request_repaint_after(std::time::Duration::from_millis(16));
    true
}
