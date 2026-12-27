use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
#[path = "brand_pixels.rs"]
mod pixels;

pub fn icon() -> egui::IconData {
    egui::IconData { rgba: pixels::rgba(256), width: 256, height: 256 }
}
pub fn texture(ctx: &egui::Context) -> egui::TextureHandle {
    ctx.load_texture("skewplay-brand", egui::ColorImage::from_rgba_unmultiplied([256, 256], &pixels::rgba(256)), egui::TextureOptions::LINEAR)
}

// A native, silent logo reveal: no media decoder, browser or external video.
// Beats (seconds): the tallest bar zooms out of the screen into place (0-0.7),
// the other two spring up like meter bars (0.5-1.05), the disc and its ring
// draw in (0.62-1.12), the mark slides aside as the name slides out from
// behind it (1.02-1.56), then everything fades into the app (1.78-2.2).
pub const INTRO_SECONDS: f32 = 2.2;
pub fn intro(ctx: &egui::Context, _logo: &egui::TextureHandle, time: f32, motion: bool) -> bool {
    let duration = if motion { INTRO_SECONDS } else { 0.25 };
    if time >= duration { return false; }
    if time > 0.12 && ctx.input(|i| i.pointer.any_click() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))) { return false; }
    // With motion off, show the finished lockup briefly instead of animating it.
    let t = if motion { time } else { 1.7 };
    let fade = if motion { 1. - smooth((time - 1.78) / 0.42) } else { 1. };
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("brand-intro"))
        .fixed_pos(screen.min).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.set_min_size(screen.size());
            ui.interact(screen, egui::Id::new("intro-input"), egui::Sense::click());
            paint(ui.painter(), screen, t, fade);
        });
    ctx.request_repaint_after(std::time::Duration::from_millis(8));
    true
}

fn smooth(x: f32) -> f32 { let x = x.clamp(0., 1.); x * x * (3. - 2. * x) }
fn out_expo(x: f32) -> f32 { let x = x.clamp(0., 1.); if x >= 1. { 1. } else { 1. - 2f32.powf(-10. * x) } }
fn in_out_cubic(x: f32) -> f32 { let x = x.clamp(0., 1.); if x < 0.5 { 4. * x * x * x } else { 1. - (-2. * x + 2.).powi(3) / 2. } }
fn out_cubic(x: f32) -> f32 { 1. - (1. - x.clamp(0., 1.)).powi(3) }
/// Damped spring from 0 to 1 with one visible overshoot, `x` in seconds.
fn spring(x: f32) -> f32 { if x <= 0. { 0. } else { 1. - (-7.5 * x).exp() * (16. * x).cos() } }
fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn tint(rgb: [u8; 3], alpha: f32) -> Color32 { Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], (alpha.clamp(0., 1.) * 255.) as u8) }

fn paint(p: &egui::Painter, screen: Rect, t: f32, fade: f32) {
    const INK: [u8; 3] = [250, 250, 250];
    p.rect_filled(screen, 0., tint([10, 11, 14], fade));
    // Lockup geometry from the 512-unit logo: disc r=238, bars 53.2 wide at
    // x = 168.9 / 256 / 342.9, heights 250.9 / 179.2 / 107.5, centred vertically.
    let d = (screen.height() * 0.2).clamp(96., 148.);
    let unit = d / 476.;
    let word_font = egui::FontId::new(d * 0.36, crate::theme::strong());
    let word = p.layout_job({
        let mut job = egui::text::LayoutJob::default();
        job.append("SkewPlay", 0., egui::TextFormat { font_id: word_font, color: tint(INK, fade), extra_letter_spacing: d * 0.045, ..Default::default() });
        job
    });
    let gap = d * 0.22;
    let slide = out_cubic((t - 1.02) / 0.54);
    let centre_y = screen.center().y - d * 0.12;
    let mark_x = lerp(screen.center().x, screen.center().x - (gap + word.size().x) * 0.5, slide);
    let mark = Pos2::new(mark_x, centre_y);
    // Disc and ring behind the bars.
    let disc = out_expo((t - 0.62) / 0.5);
    if disc > 0. {
        p.circle_filled(mark, d * 0.5 * lerp(0.86, 1., disc), tint([18, 18, 18], disc * fade));
        let sweep = smooth((t - 0.66) / 0.46);
        let points: Vec<Pos2> = (0..=96).map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * sweep * i as f32 / 96.;
            mark + Vec2::angled(a) * (d * 0.5)
        }).collect();
        if sweep > 0. { p.add(egui::Shape::line(points, egui::Stroke::new(unit * 3.5, tint([255, 255, 255], 0.22 * fade)))); }
    }
    // Bars.
    let bars = [(-86.9_f32, 250.9_f32), (0., 179.2), (86.9, 107.5)];
    let width = 53.2 * unit;
    for (i, (offset, height)) in bars.into_iter().enumerate() {
        let home = mark + Vec2::new(offset * unit, 0.);
        let (centre, size) = if i == 0 {
            // Starts as a giant bar filling the screen and zooms out into place.
            // Interpolate the zoom geometrically so it reads as an even camera
            // pull-back, easing in and out of the move.
            let z = in_out_cubic(t / 0.7);
            let start = (screen.width() * 0.22 / width).max(1.);
            let scale = start.powf(1. - z);
            (Pos2::new(lerp(screen.center().x, home.x, z), lerp(screen.center().y, home.y, z)), Vec2::new(width, height * unit) * scale)
        } else {
            let grow = spring(t - 0.5 - (i as f32 - 1.) * 0.1).max(0.);
            (home, Vec2::new(width, (height * unit * grow).max(if grow > 0. { width } else { 0. })))
        };
        if size.y <= 0. { continue; }
        let alpha = if i == 0 { 1. } else { smooth((t - 0.5 - (i as f32 - 1.) * 0.1) / 0.08) };
        p.rect_filled(Rect::from_center_size(centre, size), size.x * 0.5, tint(INK, alpha * fade));
    }
    // Name slides out from behind the mark.
    if slide > 0. {
        let edge = mark.x + d * 0.5;
        let final_left = edge + gap;
        let left = lerp(edge - word.size().x * 0.9, final_left, slide);
        let clip = Rect::from_min_max(Pos2::new(edge + 1., screen.top()), screen.max);
        p.with_clip_rect(clip).galley(Pos2::new(left, centre_y - word.size().y * 0.5), word, tint(INK, fade));
    }
    let hint = smooth((t - 0.5) / 0.4) * fade;
    p.text(Pos2::new(screen.center().x, screen.bottom() - 34.), egui::Align2::CENTER_CENTER, "Click or press any key to skip",
        egui::FontId::proportional(11.), tint([145, 145, 145], 0.5 * hint));
}
