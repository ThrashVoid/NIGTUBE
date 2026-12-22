//! Painted controls shared by every screen. Hit areas stay fixed while hover/press animate.
use crate::icons::{self, Icon};
use crate::theme::{color, font, radius, size, space, state, Type, FOCUS_GAP, FOCUS_WIDTH};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

fn states(ui: &egui::Ui, response: &egui::Response) -> (bool, f32, f32) {
    let enabled = ui.is_enabled() && response.enabled();
    let duration = ui.style().animation_time;
    let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), enabled && response.hovered(), duration);
    let down = ui.ctx().animate_bool_with_time(response.id.with("press"), enabled && response.is_pointer_button_down_on(), duration * 0.6);
    (enabled, hover, down)
}

/// Keyboard focus: a 2 px light-blue ring set 2 px outside the control, so it is never
/// confused with hover or selection and never hidden by the control's own fill.
pub fn focus_ring(ui: &egui::Ui, response: &egui::Response, r: Rect, rounding: f32) {
    if ui.is_enabled() && response.has_focus() {
        ui.painter().rect_stroke(r.expand(FOCUS_GAP), rounding + FOCUS_GAP, Stroke::new(FOCUS_WIDTH, color::FOCUS), egui::StrokeKind::Outside);
    }
}

/// Focus ring drawn inside the bounds, for rows that sit flush against their neighbours.
fn focus_ring_inside(ui: &egui::Ui, response: &egui::Response, r: Rect, rounding: f32) {
    if ui.is_enabled() && response.has_focus() {
        ui.painter().rect_stroke(r, rounding, Stroke::new(FOCUS_WIDTH, color::FOCUS), egui::StrokeKind::Inside);
    }
}

/// A flat tint laid over an opaque surface for hover / pressed / selected states.
/// The tint is a state layer, not a translucent panel: it never reveals content behind the surface.
fn state_layer(amount: f32) -> Color32 {
    Color32::from_white_alpha((amount.clamp(0., 1.) * 36.) as u8)
}

/// Shared hover / pressed / selected / focus states for painted rows and icon buttons.
pub fn surface(ui: &egui::Ui, r: Rect, response: &egui::Response, selected: bool, rounding: f32) {
    let (enabled, hover, down) = states(ui, response);
    // Selected is a clear fill; hover is a light wash, so the two never look alike.
    let amount = if enabled { (if selected { 0.75 } else { 0. }) + hover * 0.25 + down * 0.2 } else if selected { 0.4 } else { 0. };
    if amount > 0.01 {
        ui.painter().rect_filled(r, rounding, state_layer(amount));
    }
    if r.height() > size::HIT_L { focus_ring_inside(ui, response, r, rounding) } else { focus_ring(ui, response, r, rounding) }
}

/// Liquid glass: a clear lens whose edges catch the light. It is not frosted, so nothing
/// behind it is blurred: the centre stays nearly clear, the rim thickens and brightens toward
/// the light, and a soft caustic gathers along the lower inside edge. The light leans toward
/// the pointer while it is over the control, and pressing squeezes the lens like a drop of
/// liquid. Only the painted shape moves; the hit area never does.
pub struct Liquid {
    /// The glass colour. White makes clear glass; the primary colour makes milky glass.
    pub tint: Color32,
    /// How much tint sits at the rim (0–1). The centre carries about 40 % of it.
    pub body: f32,
    pub hover: f32,
    pub down: f32,
    /// Pointer position, when it is over the control.
    pub pointer: Option<Pos2>,
}

/// The lens's painted bounds for its hover and press state: it swells a little on hover and
/// squashes on press, wider and shorter, so it reads as liquid rather than a hard key.
fn liquid_bounds(r: Rect, hover: f32, down: f32) -> Rect {
    let grow = 1. + hover * 0.03;
    let sx = grow + down * 0.05;
    let sy = grow - down * 0.07;
    Rect::from_center_size(r.center(), Vec2::new(r.width() * sx, r.height() * sy))
}

fn unmultiplied(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (alpha.clamp(0., 1.) * 255.) as u8)
}

pub fn liquid(painter: &egui::Painter, r: Rect, rounding: f32, glass: &Liquid) {
    let Liquid { tint, body, hover, down, pointer } = *glass;
    if body <= 0.005 { return; }
    let r = liquid_bounds(r, hover, down);
    let rounding = rounding.min(r.height() * 0.5).min(r.width() * 0.5);
    let c = r.center();
    let vis = (body / 0.2).min(1.);
    // A soft contact shadow lifts the lens off the surface; it tightens as the lens is pressed.
    for (i, a) in [(3., 10.), (2., 16.), (1., 22.)] {
        let lift = (1. - down * 0.6) * vis;
        painter.rect_filled(r.translate(Vec2::new(0., i * 0.8 * (1. - down * 0.5))).expand(i), rounding + i, Color32::from_black_alpha((a * lift) as u8));
    }
    // Light comes from the upper left, leaning toward the pointer while it is near.
    let mut light = Vec2::new(-0.55, -0.85).normalized();
    if let Some(p) = pointer {
        let to = (p - c) / (r.size() * 0.5).max(Vec2::splat(1.));
        if to.length() > 0.05 { light = (light * (1. - hover * 0.7) + to.normalized() * hover * 0.7).normalized(); }
    }
    let half = (r.size() * 0.5).max(Vec2::splat(1.));
    let facing = move |p: Pos2| { let n = (p - c) / half; if n.length() < 1e-3 { 0. } else { n.normalized().dot(light) } };
    // Body: a fan from a nearly clear centre to a denser, light-catching rim.
    let mut outline = Vec::new();
    egui::epaint::tessellator::path::rounded_rectangle(&mut outline, r, egui::epaint::CornerRadiusF32::same(rounding));
    let mut mesh = egui::epaint::Mesh::default();
    // The body is painted as rings from the rim inward, so the light can vary across it:
    // a sheen across the upper half, a caustic gathered along the lower edge, and a rim that
    // thickens where it faces the light. Clear glass keeps a nearly clear centre; milky glass
    // (the primary colour) stays dense, so dark text and glyphs on it keep their contrast.
    let milky = body > 0.5;
    let smooth = |a: f32, b: f32, x: f32| { let t = ((x - a) / (b - a)).clamp(0., 1.); t * t * (3. - 2. * t) };
    let field = move |p: Pos2, e: f32| -> Color32 {
        let k = facing(p);
        let y = ((p.y - r.top()) / r.height()).clamp(0., 1.);
        let sheen = smooth(0.58, 0.04, y);
        let caustic = smooth(0.55, 1., y) * e * e;
        let rim = k.max(0.) * e.powi(6);
        if milky {
            let base = icons::lerp(tint, Color32::from_rgb(206, 210, 217), 0.55);
            let base = icons::lerp(base, Color32::WHITE, (sheen * 0.85 + rim * 0.6).min(1.));
            let base = icons::lerp(base, Color32::from_rgb(232, 235, 240), caustic * 0.8);
            unmultiplied(base, body)
        } else {
            let a = 0.38 + e * e * 0.45 + sheen * 0.35 + caustic * (0.6 + hover * 0.3) + rim * 0.5;
            unmultiplied(tint, body * a)
        }
    };
    let edge = move |p: Pos2| field(p, 1.);
    const RINGS: [f32; 4] = [1., 0.8, 0.55, 0.3];
    let n = outline.len() as u32;
    for e in RINGS {
        for p in &outline { let q = c + (*p - c) * e; mesh.colored_vertex(q, field(q, e)); }
    }
    for ring in 0..RINGS.len() as u32 - 1 {
        for i in 0..n {
            let (a, b) = (ring * n + i, ring * n + (i + 1) % n);
            mesh.add_triangle(a, b, a + n);
            mesh.add_triangle(b, b + n, a + n);
        }
    }
    let centre = mesh.vertices.len() as u32;
    mesh.colored_vertex(c, field(c, 0.));
    let last = (RINGS.len() as u32 - 1) * n;
    for i in 0..n { mesh.add_triangle(centre, last + i, last + (i + 1) % n); }
    painter.add(egui::Shape::mesh(mesh));
    // The fan has hard edges, so trace them once with an anti-aliased line in the same colours.
    painter.add(egui::Shape::Path(egui::epaint::PathShape { points: outline.clone(), closed: true, fill: Color32::TRANSPARENT, stroke: egui::epaint::PathStroke::new_uv(1_f32, move |_, p| edge(p)) }));
    // Rim: thick and bright where it faces the light, a fainter back-light opposite.
    let strength = (0.75 + hover * 0.25 + down * 0.15) * vis;
    let rim = egui::epaint::PathStroke::new_uv(1.25_f32, move |_, p| {
        let k = facing(p);
        let a = k.max(0.).powf(1.6) * 0.85 + (-k).max(0.).powf(2.2) * 0.4 + 0.1;
        Color32::from_white_alpha((a * strength * 200.) as u8)
    });
    painter.add(egui::Shape::Path(egui::epaint::PathShape { points: outline.clone(), closed: true, fill: Color32::TRANSPARENT, stroke: rim }));
    // A second, inner edge on the lit side gives the glass its thickness.
    let inner = r.shrink(1.75);
    if inner.width() > 4. && inner.height() > 4. {
        let mut edge = Vec::new();
        egui::epaint::tessellator::path::rounded_rectangle(&mut edge, inner, egui::epaint::CornerRadiusF32::same((rounding - 1.75).max(0.)));
        let glint = egui::epaint::PathStroke::new_uv(1_f32, move |_, p| {
            let k = facing(p);
            Color32::from_white_alpha(((k - 0.35).max(0.) * 1.5 * strength * 110.) as u8)
        });
        painter.add(egui::Shape::Path(egui::epaint::PathShape { points: edge, closed: true, fill: Color32::TRANSPARENT, stroke: glint }));
    }
}

/// Liquid glass for an icon or round button: clear glass that appears on hover and stays for
/// the selected state, so a resting toolbar is calm and the lens shows where the pointer is.
pub fn glass_surface(ui: &egui::Ui, r: Rect, response: &egui::Response, selected: bool, rounding: f32) {
    let (enabled, hover, down) = states(ui, response);
    let shown = if enabled { (if selected { 1_f32 } else { 0. }).max(hover).max(down) } else if selected { 0.6 } else { 0. };
    let body = shown * (0.13 + hover * 0.03 + down * 0.04);
    let pointer = if response.hovered() { ui.ctx().pointer_hover_pos() } else { None };
    liquid(ui.painter(), r, rounding, &Liquid { tint: Color32::WHITE, body, hover, down, pointer });
    if hover > 0.01 && hover < 0.99 || down > 0.01 && down < 0.99 { ui.ctx().request_repaint(); }
    focus_ring(ui, response, r, rounding);
}

/// The one high-emphasis action on a surface: a light pill with dark text, neutral so it
/// never fights the artwork colour.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    /// Transparent until hovered.
    Ghost,
}

/// Width a pill needs for its label and optional icon.
pub fn pill_width(ui: &egui::Ui, icon: bool, label: &str, height: f32) -> f32 {
    let text = ui.fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font(Type::BodyStrong), Color32::WHITE).size().x);
    let pad = (height * 0.5).max(space::L);
    text + 2. * pad + if icon { size::ICON_S + space::S } else { 0. }
}

pub fn pill(ui: &mut egui::Ui, icon: Option<Icon>, label: &str, kind: Kind, size: Vec2) -> egui::Response {
    let size = if size.x <= 0. { Vec2::new(pill_width(ui, icon.is_some(), label, size.y), size.y) } else { size };
    let (r, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let (enabled, hover, down) = states(ui, &response);
    let rounding = r.height() * 0.5;
    let pointer = if response.hovered() { ui.ctx().pointer_hover_pos() } else { None };
    // Primary is milky glass dense enough to keep dark text at 7:1; Secondary is clear glass
    // with a lit rim; Ghost turns into clear glass on hover.
    let (tint, body, fg) = match kind {
        Kind::Primary if enabled => (color::PRIMARY, 0.9 + hover * 0.05, color::ON_PRIMARY),
        Kind::Primary => (state::DISABLED, 1., color::TEXT_DISABLED),
        Kind::Secondary => (Color32::WHITE, if enabled { 0.1 + hover * 0.04 + down * 0.04 } else { 0.05 }, if enabled { color::TEXT } else { color::TEXT_DISABLED }),
        Kind::Ghost => (Color32::WHITE, (hover.max(down)) * (0.13 + down * 0.04), if enabled { icons::lerp(color::TEXT_2, color::TEXT, hover) } else { color::TEXT_DISABLED }),
    };
    let lens = if enabled { (hover, down) } else { (0., 0.) };
    liquid(ui.painter(), r, rounding, &Liquid { tint, body, hover: lens.0, down: lens.1, pointer });
    let body = liquid_bounds(r, lens.0, lens.1);
    focus_ring(ui, &response, r, rounding);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::BodyStrong), fg);
    let icon_w = if icon.is_some() { size::ICON_S + space::S } else { 0. };
    let start = body.center().x - (galley.size().x + icon_w) * 0.5;
    if let Some(icon) = icon {
        icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(start + size::ICON_S * 0.5, body.center().y), Vec2::splat(size::ICON_S)), icon, fg);
    }
    ui.painter().galley(Pos2::new(start + icon_w, body.center().y - galley.size().y * 0.5), galley, fg);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// Quiet text action ("Show all"): secondary text that brightens on hover.
pub fn link(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::BodyStrong), color::TEXT_2);
    let size = Vec2::new(galley.size().x + 2. * space::S, size::HIT);
    let _ = &galley;
    let (r, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let (enabled, hover, _) = states(ui, &response);
    let c = if enabled { icons::lerp(color::TEXT_2, color::TEXT, hover) } else { color::TEXT_DISABLED };
    ui.painter().rect_filled(r, radius::S, state_layer(hover * 0.35));
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, font(Type::BodyStrong), c);
    // Links are underlined on hover and focus, so they read as actions without relying on colour.
    if enabled && (hover > 0.5 || response.has_focus()) {
        let w = galley.size().x;
        ui.painter().hline(egui::Rangef::new(r.center().x - w * 0.5, r.center().x + w * 0.5), r.center().y + galley.size().y * 0.5, Stroke::new(1_f32, c));
    }
    focus_ring(ui, &response, r, radius::S);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// Filter chip / segmented choice.
pub fn chip(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::BodyStrong), color::TEXT);
    let (r, response) = ui.allocate_exact_size(Vec2::new(galley.size().x + 2. * space::L, size::HIT), egui::Sense::click());
    let (enabled, hover, down) = states(ui, &response);
    let rounding = r.height() * 0.5;
    let pointer = if response.hovered() { ui.ctx().pointer_hover_pos() } else { None };
    let (tint, body) = if selected { (color::PRIMARY, 0.9) } else { (Color32::WHITE, 0.08 + hover * 0.05) };
    liquid(ui.painter(), r, rounding, &Liquid { tint, body, hover, down, pointer });
    let fg = if selected { color::ON_PRIMARY } else if enabled { color::TEXT } else { color::TEXT_DISABLED };
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, font(Type::BodyStrong), fg);
    focus_ring(ui, &response, r, rounding);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, selected, label));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Segmented control. Returns the newly chosen index when it changes.
fn segment_widths(ui: &egui::Ui, options: &[&str]) -> Vec<f32> {
    options.iter().map(|o| ui.painter().layout_no_wrap(o.to_string(), font(Type::BodyStrong), color::TEXT).size().x + 2. * space::L).collect()
}

/// The width `segmented` will take for these options, so callers can centre it.
pub fn segmented_width(ui: &egui::Ui, options: &[&str]) -> f32 {
    segment_widths(ui, options).iter().sum::<f32>() + 8.
}

pub fn segmented(ui: &mut egui::Ui, id: &str, options: &[&str], selected: usize) -> Option<usize> {
    let widths = segment_widths(ui, options);
    let total = widths.iter().sum::<f32>() + 8.;
    let (outer, _) = ui.allocate_exact_size(Vec2::new(total, size::HIT_L), egui::Sense::hover());
    ui.painter().rect_filled(outer, outer.height() * 0.5, color::FIELD);
    ui.painter().rect_stroke(outer, outer.height() * 0.5, Stroke::new(1_f32, color::CONTROL), egui::StrokeKind::Inside);
    let mut x = outer.left() + 4.;
    let mut chosen = None;
    let thumb_x = ui.ctx().animate_value_with_time(egui::Id::new((id, "thumb")), outer.left() + 4. + widths[..selected].iter().sum::<f32>(), ui.style().animation_time);
    let thumb = Rect::from_min_size(Pos2::new(thumb_x, outer.top() + 4.), Vec2::new(widths[selected], outer.height() - 8.));
    // The thumb is a milky glass lens that slides over the sunken track.
    let moving = (thumb_x - (outer.left() + 4. + widths[..selected].iter().sum::<f32>())).abs().min(24.) / 24.;
    liquid(ui.painter(), thumb, thumb.height() * 0.5, &Liquid { tint: color::PRIMARY, body: 0.9, hover: 0., down: moving * 0.6, pointer: None });
    for (i, (label, w)) in options.iter().zip(&widths).enumerate() {
        let r = Rect::from_min_size(Pos2::new(x, outer.top() + 4.), Vec2::new(*w, outer.height() - 8.));
        let response = ui.interact(r, egui::Id::new((id, i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let c = if i == selected { color::ON_PRIMARY } else if response.hovered() { color::TEXT } else { color::TEXT_2 };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *label, font(Type::BodyStrong), c);
        focus_ring_inside(ui, &response, r.shrink(1.), r.height() * 0.5);
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, i == selected, *label));
        if response.clicked() && i != selected {
            chosen = Some(i);
        }
        x += w;
    }
    chosen
}

/// Thin progress-style slider used for seek and volume. Shows a knob on hover/drag.
pub fn bar_slider(ui: &mut egui::Ui, id: egui::Id, value: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32, label: &str) -> egui::Response {
    bar_slider_from(ui, id, value, range, width, label, None)
}

/// A bar slider whose fill runs from `origin` (for example 0 dB on a −18…+6 range) to the
/// value, so a neutral setting shows no fill. `None` fills from the start of the range.
pub fn bar_slider_from(ui: &mut egui::Ui, id: egui::Id, value: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32, label: &str, origin: Option<f32>) -> egui::Response {
    // The painted track is 4 px; the target is the full 36 px row so it is easy to grab.
    let (r, mut response) = ui.allocate_exact_size(Vec2::new(width, size::HIT), egui::Sense::click_and_drag());
    let response_id = response.id;
    let _ = id;
    let enabled = ui.is_enabled() && response.enabled();
    let (lo, hi) = (*range.start(), *range.end());
    let span = (hi - lo).max(1e-6);
    let track = Rect::from_center_size(r.center(), Vec2::new(r.width() - 8., 4.));
    if enabled && (response.dragged() || response.clicked()) {
        if let Some(p) = response.interact_pointer_pos() {
            let t = ((p.x - track.left()) / track.width()).clamp(0., 1.);
            let next = lo + t * span;
            if (next - *value).abs() > f32::EPSILON {
                *value = next;
                response.mark_changed();
            }
        }
    }
    // Reached with Tab, the left and right arrows move it a fortieth at a time.
    if enabled && response.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(response_id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let steps = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32);
        let next = (*value + steps * span / 40.).clamp(lo, hi);
        if steps != 0. && next != *value { *value = next; response.mark_changed(); }
    }
    let active = enabled && (response.hovered() || response.dragged() || response.has_focus());
    let hover = ui.ctx().animate_bool_with_time(response_id.with("bar-hover"), active, ui.style().animation_time);
    let t = ((*value - lo) / span).clamp(0., 1.);
    let thick = 4. + hover;
    let track = Rect::from_center_size(r.center(), Vec2::new(track.width(), thick));
    // A translucent track takes on the tone of the pane under it instead of a cool grey.
    ui.painter().rect_filled(track, thick * 0.5, Color32::from_white_alpha(if enabled { 40 } else { 20 }));
    let fill_color = if !enabled { color::TEXT_DISABLED } else { icons::lerp(color::TEXT, crate::theme::accent(ui.ctx()), hover) };
    let x = |v: f32| track.left() + track.width() * v;
    let from = origin.map_or(0., |o| ((o - lo) / span).clamp(0., 1.));
    let filled = Rect::from_min_max(Pos2::new(x(from.min(t)), track.top()), Pos2::new(x(from.max(t)), track.bottom()));
    if origin.is_some() {
        ui.painter().vline(x(from), egui::Rangef::new(track.top() - 3., track.bottom() + 3.), Stroke::new(1_f32, color::TEXT_3));
    }
    if filled.width() > 0.5 {
        ui.painter().rect_filled(filled, thick * 0.5, fill_color);
    }
    if hover > 0.01 {
        let c = Pos2::new(x(t), track.center().y);
        ui.painter().circle_filled(c + Vec2::new(0., 1.), 7.5 * hover, Color32::from_black_alpha((90. * hover) as u8));
        ui.painter().circle_filled(c, 7. * hover, Color32::WHITE);
    }
    if enabled && response.has_focus() {
        let step = span / 20.;
        let delta = ui.input(|i| (i.key_pressed(egui::Key::ArrowRight) as i32 - i.key_pressed(egui::Key::ArrowLeft) as i32) as f32);
        if delta != 0. {
            *value = (*value + delta * step).clamp(lo, hi);
            response.mark_changed();
        }
        let ring = Rect::from_center_size(r.center(), Vec2::new(r.width(), 20.));
        ui.painter().rect_stroke(ring.expand(FOCUS_GAP), ring.height() * 0.5 + FOCUS_GAP, Stroke::new(FOCUS_WIDTH, color::FOCUS), egui::StrokeKind::Outside);
    }
    response.widget_info(|| egui::WidgetInfo::slider(enabled, *value as f64, label));
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// On/off switch with a trailing label. The off track is hollow and the on track is filled
/// with the accent, so the state stays readable even while the switch is disabled.
pub fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::Body), color::TEXT);
    let track = Vec2::new(34., 20.);
    let (r, mut response) = ui.allocate_exact_size(Vec2::new(track.x + space::S + 2. + galley.size().x, size::HIT), egui::Sense::click());
    let enabled = ui.is_enabled() && response.enabled();
    if enabled && response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let tr = Rect::from_min_size(Pos2::new(r.left(), r.center().y - track.y * 0.5), track);
    switch_track(ui, &response, tr, *on, enabled);
    focus_ring(ui, &response, tr, track.y * 0.5);
    ui.painter().galley(Pos2::new(tr.right() + space::S + 2., r.center().y - galley.size().y * 0.5), galley, if enabled { color::TEXT } else { color::TEXT_DISABLED });
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *on, label));
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// Paints a switch's track and knob in `tr` (34 × 20).
fn switch_track(ui: &egui::Ui, response: &egui::Response, tr: Rect, on: bool, enabled: bool) {
    let track = tr.size();
    let t = ui.ctx().animate_bool_with_time(response.id.with("switch"), on, ui.style().animation_time);
    let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), enabled && response.hovered(), ui.style().animation_time);
    let accent = crate::theme::accent(ui.ctx());
    let dim = if enabled { 1. } else { 0.7 };
    let off_fill = icons::lerp(color::FIELD, state::HOVER, hover);
    // Disabled but on: the accent at reduced strength, clearly "on, unavailable".
    let fill = icons::lerp(off_fill, if enabled { accent } else { accent.gamma_multiply(0.45) }, t);
    ui.painter().rect_filled(tr, track.y * 0.5, fill);
    // Off: an outlined track, so "off" never reads as a dim "on".
    ui.painter().rect_stroke(tr, track.y * 0.5, Stroke::new(1.5_f32, icons::lerp(if enabled { color::CONTROL } else { color::STROKE_STRONG }, Color32::TRANSPARENT, t)), egui::StrokeKind::Inside);
    let knob = Pos2::new(tr.left() + 10. + t * (track.x - 20.), tr.center().y);
    // One knob size with an even 3 px inset, on and off.
    let radius_k = 7.;
    // A dark knob on a light accent (pale gold, greyscale artwork) keeps 3:1 against the track.
    let knob_on = if crate::theme::luminance(accent) > 0.45 { color::ON_PRIMARY } else { Color32::WHITE };
    let knob_c = if enabled { icons::lerp(color::TEXT_2, knob_on, t) } else { color::TEXT_DISABLED };
    if t > 0.5 { ui.painter().circle_filled(knob + Vec2::new(0., 1.), radius_k, Color32::from_black_alpha((60. * dim) as u8)); }
    // A glass bead: the knob swells into clear glass while the switch is pressed or moving.
    let down = ui.ctx().animate_bool_with_time(response.id.with("press"), enabled && response.is_pointer_button_down_on(), ui.style().animation_time * 0.6);
    let travel = (t * (1. - t) * 4.).max(down);
    let bead = Rect::from_center_size(knob, Vec2::new(radius_k * 2. * (1. + travel * 0.45), radius_k * 2. * (1. + travel * 0.2)));
    if travel > 0.02 {
        ui.painter().circle_filled(knob, radius_k * (1. - travel * 0.25), knob_c.gamma_multiply(1. - travel * 0.6));
        liquid(ui.painter(), bead, bead.height() * 0.5, &Liquid { tint: Color32::WHITE, body: 0.1 + 0.15 * (1. - travel), hover: 0., down: 0., pointer: None });
        if travel < 0.99 { ui.ctx().request_repaint(); }
    } else {
        ui.painter().circle_filled(knob, radius_k, knob_c);
    }
}

/// A full-width settings row: leading icon and label, with the switch at the end. The whole
/// row is one target, announced as a checkbox with its label.
pub fn switch_row(ui: &mut egui::Ui, on: &mut bool, icon: Icon, label: &str, width: f32) -> egui::Response {
    let (r, mut response) = ui.allocate_exact_size(Vec2::new(width, size::HIT_L), egui::Sense::click());
    let enabled = ui.is_enabled() && response.enabled();
    if enabled && response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    surface(ui, r, &response, false, crate::theme::radius::L);
    icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.left() + 20., r.center().y), Vec2::splat(size::ICON)), icon, color::TEXT_2);
    ui.painter().text(Pos2::new(r.left() + 44., r.center().y), egui::Align2::LEFT_CENTER, label, font(Type::Body), color::TEXT);
    let tr = Rect::from_min_size(Pos2::new(r.right() - 34. - 10., r.center().y - 10.), Vec2::new(34., 20.));
    switch_track(ui, &response, tr, *on, enabled);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *on, label));
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// Trailing mark on a menu row.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Accessory {
    #[default]
    None,
    /// The current choice in a select menu.
    Selected,
}

/// Height of one row in every popup, context menu and select menu.
pub const MENU_ROW: f32 = 36.;

/// Menu rows sit 2 pt apart, so their hover fills read as one list.
fn compact_menu(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y = 2.;
}

/// A row in a popup or context menu: optional leading icon, label and trailing accessory.
/// Rows fill the menu width; every menu in the app is built from these so they share one style.
pub fn menu_item(ui: &mut egui::Ui, icon: Option<Icon>, label: &str) -> egui::Response {
    menu_row(ui, icon, label, Accessory::None, false)
}

pub fn menu_row(ui: &mut egui::Ui, icon: Option<Icon>, label: &str, accessory: Accessory, danger: bool) -> egui::Response {
    compact_menu(ui);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::Body), color::TEXT);
    let lead = if icon.is_some() { 40. } else { 14. };
    let trail = if accessory == Accessory::None { 12. } else { 36. };
    let desired = Vec2::new(lead + galley.size().x + trail, MENU_ROW);
    let response = ui.allocate_response(desired, egui::Sense::click());
    let r = response.rect;
    let (enabled, hover, _) = states(ui, &response);
    if hover > 0.01 || response.has_focus() {
        ui.painter().rect_filled(r, radius::M, state_layer(0.35 + 0.15 * hover));
    }
    let fg = if !enabled { color::TEXT_DISABLED } else if danger { color::DANGER } else { color::TEXT };
    let icon_fg = if !enabled { color::TEXT_DISABLED } else if danger { color::DANGER } else { icons::lerp(color::TEXT_2, color::TEXT, hover) };
    if let Some(icon) = icon {
        icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.left() + 20., r.center().y), Vec2::splat(size::ICON_S)), icon, icon_fg);
    }
    let max_w = r.width() - lead - trail;
    crate::theme::paint_line(ui.painter(), Pos2::new(r.left() + lead, r.center().y), egui::Align2::LEFT_CENTER, label, font(Type::Body), fg, max_w);
    match accessory {
        Accessory::Selected => icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.right() - 18., r.center().y), Vec2::splat(14.)), Icon::Check, crate::theme::accent(ui.ctx())),
        Accessory::None => {}
    }
    focus_ring_inside(ui, &response, r, radius::S);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// A caption heading inside a menu ("Account connected").
pub fn menu_heading(ui: &mut egui::Ui, label: &str) {
    compact_menu(ui);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::Caption), color::TEXT_3);
    let response = ui.allocate_response(Vec2::new(galley.size().x + 24., 26.), egui::Sense::hover());
    ui.painter().galley(Pos2::new(response.rect.left() + 12., response.rect.center().y + 1. - galley.size().y * 0.5), galley, color::TEXT_3);
}

/// Thin separator between groups of menu rows.
pub fn menu_separator(ui: &mut egui::Ui) {
    compact_menu(ui);
    let (r, _) = ui.allocate_exact_size(Vec2::new(1., 9.), egui::Sense::hover());
    let x = ui.max_rect().x_range();
    ui.painter().hline(egui::Rangef::new(x.min, x.max), r.center().y, Stroke::new(1_f32, color::STROKE));
}

/// Dropdown field with a chevron; opens a menu built from [`select_option`] rows.
pub fn select(ui: &mut egui::Ui, width: f32, selected: &str, label: &str, add_options: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(Vec2::new(width, size::HIT_L), egui::Sense::click());
    let popup_id = egui::Popup::default_response_id(&response);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let (enabled, hover, _) = states(ui, &response);
    ui.painter().rect_filled(r, radius::M, icons::lerp(color::FIELD, state::HOVER, hover));
    let stroke = if open { color::TEXT_2 } else { icons::lerp(color::CONTROL, color::TEXT_2, hover) };
    ui.painter().rect_stroke(r, radius::M, Stroke::new(1_f32, stroke), egui::StrokeKind::Inside);
    let fg = if enabled { color::TEXT } else { color::TEXT_DISABLED };
    crate::theme::paint_line(ui.painter(), Pos2::new(r.left() + space::M, r.center().y), egui::Align2::LEFT_CENTER, selected, font(Type::Body), fg, r.width() - space::M - 36.);
    icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.right() - 18., r.center().y), Vec2::splat(14.)), if open { Icon::ChevronUp } else { Icon::ChevronDown }, if enabled { color::TEXT_2 } else { color::TEXT_DISABLED });
    focus_ring(ui, &response, r, radius::M);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, enabled, label));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    egui::Popup::menu(&response).width(width).gap(space::XS).align(egui::RectAlign::BOTTOM_START).show(|ui| {
        ui.set_min_width(width - 12.);
        egui::ScrollArea::vertical().max_height(280.).show(ui, add_options);
    });
    response
}

/// One choice inside a [`select`] menu. Closes the menu when clicked.
pub fn select_option(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    let response = menu_row(ui, None, label, if selected { Accessory::Selected } else { Accessory::None }, false);
    if response.clicked() { ui.close(); }
    response
}

/// Disclosure row ("Advanced …"): a rotating chevron and label that reveals `add_body`.
pub fn disclosure(ui: &mut egui::Ui, id: egui::Id, label: &str, add_body: impl FnOnce(&mut egui::Ui)) {
    disclosure_with_default(ui, id, label, false, add_body)
}

/// A disclosure that starts expanded when `default_open` is true.
pub fn disclosure_with_default(ui: &mut egui::Ui, id: egui::Id, label: &str, default_open: bool, add_body: impl FnOnce(&mut egui::Ui)) {
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    let openness = state.openness(ui.ctx());
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::BodyStrong), color::TEXT);
    let (r, response) = ui.allocate_exact_size(Vec2::new(galley.size().x + 28. + space::M, size::HIT), egui::Sense::click());
    let (_, hover, _) = states(ui, &response);
    if hover > 0.01 { ui.painter().rect_filled(r.expand2(Vec2::new(4., 0.)), radius::S, state_layer(hover * 0.35)); }
    // Chevron pointing right, turning down as the body opens.
    let c = Pos2::new(r.left() + 12., r.center().y);
    let angle = openness * std::f32::consts::FRAC_PI_2;
    let rot = egui::emath::Rot2::from_angle(angle);
    let pts: Vec<Pos2> = [Vec2::new(-2.5, -5.), Vec2::new(2.5, 0.), Vec2::new(-2.5, 5.)].iter().map(|v| c + rot * *v).collect();
    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.6_f32, icons::lerp(color::TEXT_2, color::TEXT, hover))));
    ui.painter().galley(Pos2::new(r.left() + 28., r.center().y - galley.size().y * 0.5), galley, color::TEXT);
    focus_ring(ui, &response, r, radius::S);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, state.is_open(), label));
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { state.toggle(ui); }
    state.show_body_unindented(ui, |ui| {
        ui.add_space(space::XS);
        add_body(ui);
    });
}

/// Labelled horizontal effect slider: label, bar and formatted value on one row.
pub fn value_slider(ui: &mut egui::Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, suffix: &str, width: f32) -> bool {
    value_slider_from(ui, label, value, range, suffix, width, None)
}

/// `value_slider` whose fill grows out of `origin`, for settings that can go either way.
pub fn value_slider_from(ui: &mut egui::Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, suffix: &str, width: f32, origin: Option<f32>) -> bool {
    let mut changed = false;
    ui.allocate_ui_with_layout(Vec2::new(width, size::HIT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = space::M;
        let (lr, _) = ui.allocate_exact_size(Vec2::new(96., 20.), egui::Sense::hover());
        crate::theme::paint_line(ui.painter(), lr.left_center(), egui::Align2::LEFT_CENTER, label, font(Type::Label), color::TEXT_2, 96.);
        let decimals = if (range.end() - range.start()) <= 2. { 2 } else if ["%", " sec"].contains(&suffix) { 0 } else { 1 };
        let readout = format!("{:.*}{}", decimals, *value, suffix);
        let bar_w = (width - 96. - 64. - 2. * space::M).max(60.);
        changed = bar_slider_from(ui, egui::Id::new(label), value, range, bar_w, label, origin).changed();
        let (vr, _) = ui.allocate_exact_size(Vec2::new(64., 20.), egui::Sense::hover());
        ui.painter().text(vr.right_center(), egui::Align2::RIGHT_CENTER, readout, font(Type::Label), color::TEXT_2);
    });
    changed
}

/// Vertical, zero-centred equalizer band slider.
pub fn eq_slider(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, height: f32, label: &str) -> egui::Response {
    let (r, mut response) = ui.allocate_exact_size(Vec2::new(size::HIT, height), egui::Sense::click_and_drag());
    let enabled = ui.is_enabled() && response.enabled();
    let (lo, hi) = (*range.start(), *range.end());
    let track = Rect::from_center_size(r.center(), Vec2::new(4., r.height() - 12.));
    let to_y = |v: f32| track.bottom() - (v - lo) / (hi - lo) * track.height();
    if enabled && (response.dragged() || response.clicked()) {
        if let Some(p) = response.interact_pointer_pos() {
            let v = lo + ((track.bottom() - p.y) / track.height()).clamp(0., 1.) * (hi - lo);
            let v = (v * 2.).round() / 2.;
            if (v - *value).abs() > f32::EPSILON { *value = v; response.mark_changed(); }
        }
    }
    if enabled && response.double_clicked() { *value = 0.; response.mark_changed(); }
    let hover = ui.ctx().animate_bool_with_time(response.id.with("eq-hover"), enabled && (response.hovered() || response.dragged()), ui.style().animation_time);
    let p = ui.painter();
    p.rect_filled(track, 2., if enabled { color::STROKE_STRONG } else { color::STROKE });
    let zero = to_y(0.);
    p.hline(Rect::from_center_size(Pos2::new(track.center().x, zero), Vec2::new(14., 1.)).x_range(), zero, Stroke::new(1_f32, color::CONTROL));
    let y = to_y(*value);
    let fill = if enabled { icons::lerp(Color32::from_gray(214), crate::theme::accent(ui.ctx()), 0.6 + 0.4 * hover) } else { color::TEXT_DISABLED };
    p.rect_filled(Rect::from_min_max(Pos2::new(track.left(), y.min(zero)), Pos2::new(track.right(), y.max(zero))), 2., fill);
    let knob = Pos2::new(track.center().x, y);
    p.circle_filled(knob + Vec2::new(0., 1.), 7.5, Color32::from_black_alpha(80));
    p.circle_filled(knob, 7. + hover, if enabled { Color32::WHITE } else { Color32::from_gray(120) });
    if enabled && response.has_focus() {
        let delta = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp) as i32 - i.key_pressed(egui::Key::ArrowDown) as i32) as f32);
        if delta != 0. { *value = (*value + delta * 0.5).clamp(lo, hi); response.mark_changed(); }
        p.circle_stroke(knob, 7. + FOCUS_GAP + FOCUS_WIDTH, Stroke::new(FOCUS_WIDTH, color::FOCUS));
    }
    response.widget_info(|| egui::WidgetInfo::slider(enabled, *value as f64, label));
    let response = response.on_hover_text(format!("{label}: {:+.1} dB · double-click to reset", *value));
    if enabled { response.on_hover_cursor(egui::CursorIcon::ResizeVertical) } else { response }
}

/// A small key-cap hint ("Ctrl K", "Esc").
pub fn keycap(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::Caption), color::TEXT_3);
    let (r, response) = ui.allocate_exact_size(Vec2::new(galley.size().x + 12., 20.), egui::Sense::hover());
    ui.painter().rect_filled(r, radius::XS + 1., color::SURFACE);
    ui.painter().rect_stroke(r, radius::XS + 1., Stroke::new(1_f32, color::STROKE), egui::StrokeKind::Inside);
    ui.painter().galley(r.center() - galley.size() * 0.5, galley, color::TEXT_3);
    response
}

/// Animated "now playing" bars. Static when `playing` is false or motion is reduced.
pub fn equalizer(painter: &egui::Painter, r: Rect, color: Color32, time: f64, playing: bool) {
    let bars = 3;
    let gap = r.width() * 0.16;
    let w = (r.width() - gap * (bars - 1) as f32) / bars as f32;
    for i in 0..bars {
        let phase = [0.0, 1.7, 0.9][i];
        let h = if playing { 0.35 + 0.65 * (0.5 + 0.5 * ((time * [7.1, 5.3, 6.2][i]) + phase).sin() as f32) } else { [0.45, 0.8, 0.6][i] };
        let x = r.left() + i as f32 * (w + gap);
        painter.rect_filled(Rect::from_min_max(Pos2::new(x, r.bottom() - r.height() * h), Pos2::new(x + w, r.bottom())), w * 0.35, color);
    }
}

/// Skeleton placeholder with a travelling shimmer (phase follows x so the wave sweeps left to right).
pub fn skeleton(painter: &egui::Painter, r: Rect, rounding: f32, time: f64, live: bool) {
    let wave = if live { 0.5 + 0.5 * ((time * 3.2) - (r.center().x as f64) / 140.).sin() as f32 } else { 0.3 };
    painter.rect_filled(r, rounding, icons::lerp(color::SKELETON, color::SURFACE_STRONG, wave));
}

/// Round avatar with the profile initial over an accent wash.
pub fn avatar(painter: &egui::Painter, centre: Pos2, diameter: f32, name: &str, accent: Color32) {
    painter.circle_filled(centre, diameter * 0.5, crate::theme::mix(color::CHROME, accent, 0.34));
    painter.circle_stroke(centre, diameter * 0.5 - 0.5, Stroke::new(1_f32, color::STROKE_STRONG));
    let initial = name.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    painter.text(centre, egui::Align2::CENTER_CENTER, initial, egui::FontId::new(diameter * 0.44, crate::theme::strong()), color::TEXT);
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_pressed_lens_squashes_around_its_centre() {
        let r = Rect::from_center_size(Pos2::new(50., 20.), Vec2::new(100., 40.));
        let rest = liquid_bounds(r, 0., 0.);
        let pressed = liquid_bounds(r, 1., 1.);
        assert_eq!(rest, r);
        assert!((pressed.center() - r.center()).length() < 1e-4);
        assert!(pressed.width() > r.width() && pressed.height() < r.height(), "pressing spreads the lens like a drop");
    }
    #[test]
    fn dark_text_stays_readable_on_the_shaded_part_of_milky_glass() {
        let lum = |c: Color32| crate::theme::luminance(c);
        // The darkest colour milky glass reaches, at its lower edge away from the light.
        let shade = icons::lerp(color::PRIMARY, Color32::from_rgb(206, 210, 217), 0.55);
        let ratio = (lum(shade) + 0.05) / (lum(color::ON_PRIMARY) + 0.05);
        assert!(ratio >= 7., "{ratio}");
    }
    #[test]
    fn disabled_primary_ignores_pointer_clicks() {
        let ctx=egui::Context::default();
        let mut fonts=egui::FontDefinitions::default();
        fonts.families.insert(egui::FontFamily::Name("bold".into()),fonts.families[&egui::FontFamily::Proportional].clone());
        ctx.set_fonts(fonts);
        let run=|events:Vec<egui::Event>| {
            let mut clicked=false;
            let _=ctx.run(egui::RawInput{screen_rect:Some(Rect::from_min_size(egui::Pos2::ZERO,Vec2::new(400.,200.))),events,..Default::default()},|ctx|{
                egui::CentralPanel::default().show(ctx,|ui|{clicked=ui.add_enabled_ui(false,|ui|pill(ui,None,"Play",Kind::Primary,Vec2::new(108.,38.))).inner.clicked();});
            });clicked
        };
        run(vec![egui::Event::PointerMoved(egui::Pos2::new(30.,25.))]);
        assert!(!run(vec![egui::Event::PointerButton{pos:egui::Pos2::new(30.,25.),button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]));
        assert!(!run(vec![egui::Event::PointerButton{pos:egui::Pos2::new(30.,25.),button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]));
    }
    #[test]
    fn primary_hover_press_release_and_focus_keep_hit_bounds_stable() {
        let ctx=egui::Context::default();
        let mut fonts=egui::FontDefinitions::default();
        fonts.families.insert(egui::FontFamily::Name("bold".into()),fonts.families[&egui::FontFamily::Proportional].clone());
        ctx.set_fonts(fonts);
        let frame=|events:Vec<egui::Event>,focus:bool| {
            let mut state=(Rect::NOTHING,false,false,false,false);
            let _=ctx.run(egui::RawInput{screen_rect:Some(Rect::from_min_size(egui::Pos2::ZERO,Vec2::new(400.,200.))),events,..Default::default()},|ctx|{
                egui::CentralPanel::default().show(ctx,|ui|{
                    let response=pill(ui,None,"Play",Kind::Primary,Vec2::new(108.,38.));
                    if focus{response.request_focus();}
                    state=(response.rect,response.hovered(),response.is_pointer_button_down_on(),response.clicked(),response.has_focus());
                });
            });state
        };
        let idle=frame(vec![],true);
        let hovered=frame(vec![egui::Event::PointerMoved(egui::Pos2::new(30.,25.))],false);
        assert!(hovered.1);assert!(hovered.4);
        let press=frame(vec![egui::Event::PointerButton{pos:egui::Pos2::new(30.,25.),button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}],false);
        assert!(press.2);assert!(!press.3);
        let release=frame(vec![egui::Event::PointerButton{pos:egui::Pos2::new(30.,25.),button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}],false);
        assert!(release.3);
        assert_eq!(idle.0,hovered.0);assert_eq!(idle.0,press.0);assert_eq!(idle.0,release.0);
    }
}
