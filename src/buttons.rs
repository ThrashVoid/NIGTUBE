//! Painted controls shared by every screen. Hit areas stay fixed while hover/press animate.
use crate::icons::{self, Icon};
use crate::theme::{color, font, radius, size, space, Type, FOCUS_GAP, FOCUS_WIDTH};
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
    let on = ui.ctx().animate_bool_with_time(response.id.with("on"), selected, ui.style().animation_time * 2.);
    let amount = if enabled { on * 0.75 + hover * 0.25 + down * 0.2 } else { on * 0.4 };
    if amount > 0.01 {
        ui.painter().rect_filled(r, rounding, state_layer(amount));
    }
    if r.height() > size::HIT_L { focus_ring_inside(ui, response, r, rounding) } else { focus_ring(ui, response, r, rounding) }
}

/// The mark on the chosen one of several buttons. When another one is chosen it flows over to
/// it: the edge in front leaves first and the one behind follows, so it stretches on the way.
#[derive(Clone, Copy, Debug)]
pub struct Glide { pub rect: Rect, /** How far it is there, 0 to 1. */ pub shown: f32 }
#[derive(Clone, Copy)]
struct GlideState { key: u64, from: Rect, to: Rect, at: f64, shown: f32, on: bool, since: f64 }
/// How long it is under way, as a multiple of the usual transition.
const GLIDE: f32 = 4.6;
impl GlideState {
    fn now(&self, time: f64, long: f32) -> Glide {
        let t = if long <= 0. { 1. } else { ((time - self.at) as f32 / long).clamp(0., 1.) };
        let fade = if long <= 0. { 1. } else { ((time - self.since) as f32 / (long * 0.5)).clamp(0., 1.) };
        Glide { rect: between(self.from, self.to, t), shown: if self.on { self.shown + (1. - self.shown) * fade } else { self.shown * (1. - fade) } }
    }
}
/// The mark on its way between two buttons, `t` from 0 to 1.
fn between(from: Rect, to: Rect, t: f32) -> Rect {
    if t >= 1. { return to; }
    let first = 1. - (1. - t).powi(5);
    let last = 1. - (1. - (t * 1.12 - 0.12).max(0.)).powi(3);
    let side = |a: f32, b: f32, leads: bool| a + (b - a) * if leads { first } else { last };
    let (right, down) = (to.center().x >= from.center().x, to.center().y >= from.center().y);
    Rect::from_min_max(
        Pos2::new(side(from.left(), to.left(), !right), side(from.top(), to.top(), !down)),
        Pos2::new(side(from.right(), to.right(), right), side(from.bottom(), to.bottom(), down)),
    )
}
impl Glide {
    /// Where the mark `id` is, now that it belongs on the button `key` at `to`. A button that only
    /// moved (the window changed) takes its mark along.
    pub fn to(ctx: &egui::Context, id: egui::Id, key: u64, to: Rect) -> Self { Self::step(ctx, id, Some((key, to))).unwrap_or(Self { rect: to, shown: 1. }) }
    /// The mark goes, as nothing is chosen.
    pub fn off(ctx: &egui::Context, id: egui::Id) -> Option<Self> { Self::step(ctx, id, None) }
    /// Where it was last sent, and is by now.
    fn last(ctx: &egui::Context, id: egui::Id) -> Option<Self> {
        let state: GlideState = ctx.data(|d| d.get_temp(id))?;
        Some(state.now(ctx.input(|i| i.time), ctx.style().animation_time * GLIDE))
    }
    fn step(ctx: &egui::Context, id: egui::Id, goal: Option<(u64, Rect)>) -> Option<Self> {
        let time = ctx.input(|i| i.time);
        let long = ctx.style().animation_time * GLIDE;
        let old: Option<GlideState> = ctx.data(|d| d.get_temp(id));
        let state = match (old, goal) {
            (None, None) => return None,
            (None, Some((key, to))) => GlideState { key, from: to, to, at: time - 9., shown: 1., on: true, since: time - 9. },
            (Some(s), None) if s.on => GlideState { shown: s.now(time, long).shown, on: false, since: time, ..s },
            (Some(s), None) => s,
            (Some(s), Some((key, to))) => {
                let now = s.now(time, long);
                if !s.on && now.shown < 0.02 { GlideState { key, from: to, to, at: time - 9., shown: 0., on: true, since: time } }
                else if s.key != key { GlideState { key, from: now.rect, to, at: time, shown: now.shown, on: true, since: if s.on { s.since } else { time } } }
                else {
                    let by = to.center() - s.to.center();
                    let back = if s.on { (s.shown, s.since) } else { (now.shown, time) };
                    GlideState { from: if s.to == to { s.from } else { s.from.translate(by) }, to, shown: back.0, since: back.1, on: true, ..s }
                }
            }
        };
        ctx.data_mut(|d| d.insert_temp(id, state));
        if long > 0. && time - state.at.max(state.since) < long as f64 { ctx.request_repaint(); }
        Some(state.now(time, long))
    }
    /// How much of `r` it covers, 0 to 1: what is on it takes its colour from that.
    pub fn over(&self, r: Rect) -> f32 {
        let both = self.rect.intersect(r);
        if !both.is_positive() { return 0.; }
        (both.area() / r.area().max(1.)).clamp(0., 1.) * self.shown
    }
}

/// The light under an icon or round button: it comes on hover and stays for the selected state,
/// so a resting row of buttons is calm.
pub fn glass_surface(ui: &egui::Ui, r: Rect, response: &egui::Response, selected: bool, rounding: f32) {
    let (enabled, hover, down) = states(ui, response);
    let on = ui.ctx().animate_bool_with_time(response.id.with("on"), selected, ui.style().animation_time * 2.);
    let amount = if enabled { on * 30. + hover * 24. + down * 14. } else { on * 18. };
    // It opens out from the middle as it comes.
    let grown = on.max(hover).max(down);
    if amount > 0.5 { ui.painter().rect_filled(r.shrink(r.height() * 0.14 * (1. - grown) + 1.5 * down), rounding, Color32::from_white_alpha(amount as u8)); }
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
pub fn pill_width(ui: &egui::Ui, icon: bool, label: &str, height: f32) -> f32 { pill_width_in(ui.ctx(), icon, label, height) }
pub fn pill_width_in(ctx: &egui::Context, icon: bool, label: &str, height: f32) -> f32 {
    let text = ctx.fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font(Type::BodyStrong), Color32::WHITE).size().x);
    let pad = (height * 0.5).max(space::L);
    text + 2. * pad + if icon { size::ICON_S + space::S } else { 0. }
}

pub fn pill(ui: &mut egui::Ui, icon: Option<Icon>, label: &str, kind: Kind, size: Vec2) -> egui::Response {
    let size = if size.x <= 0. {
        // The button grows or shrinks when what it says changes.
        let id = ui.next_auto_id().with("pill-width");
        Vec2::new(ui.ctx().animate_value_with_time(id, pill_width(ui, icon.is_some(), label, size.y), ui.style().animation_time * 2.), size.y)
    } else { size };
    let (r, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let (enabled, hover, down) = states(ui, &response);
    let rounding = r.height() * 0.5;
    let white = |alpha: f32| Color32::from_white_alpha(alpha as u8);
    let (fill, fg) = match kind {
        Kind::Primary if enabled => (icons::lerp(color::PRIMARY, Color32::WHITE, hover), color::ON_PRIMARY),
        Kind::Primary => (white(26.), color::TEXT_DISABLED),
        Kind::Secondary => (white(if enabled { 28. + 16. * hover + 10. * down } else { 14. }), if enabled { color::TEXT } else { color::TEXT_DISABLED }),
        Kind::Ghost => (white(24. * hover + 14. * down), if enabled { icons::lerp(color::TEXT_2, color::TEXT, hover) } else { color::TEXT_DISABLED }),
    };
    // It gives a little under the pointer.
    let body = r.shrink2(Vec2::new(2., 1.5) * down);
    ui.painter().rect_filled(body, rounding, fill);
    focus_ring(ui, &response, r, rounding);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::BodyStrong), fg);
    let icon_w = if icon.is_some() { size::ICON_S + space::S } else { 0. };
    let start = body.center().x - (galley.size().x + icon_w) * 0.5;
    if let Some(icon) = icon {
        icons::Swap::of(ui.ctx(), response.id, icon).paint(ui.painter(), Rect::from_center_size(Pos2::new(start + size::ICON_S * 0.5, body.center().y), Vec2::splat(size::ICON_S)), fg);
    }
    let fg = fg.gamma_multiply(icons::fresh(ui.ctx(), response.id, label));
    ui.painter().with_clip_rect(ui.clip_rect().intersect(body)).galley(Pos2::new(start + icon_w, body.center().y - galley.size().y * 0.5), galley, fg);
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

/// The chips drawn in one row during this frame, and the place under them for their mark.
#[derive(Clone, Copy)]
struct ChipRow { pass: u64, id: egui::Id, under: egui::layers::ShapeIdx }

/// Filter chip / segmented choice. The mark of the chosen one flows from chip to chip.
pub fn chip(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::BodyStrong), color::TEXT);
    let (r, response) = ui.allocate_exact_size(Vec2::new(galley.size().x + 2. * space::L, size::HIT), egui::Sense::click());
    let (enabled, hover, down) = states(ui, &response);
    let rounding = r.height() * 0.5;
    // A row goes by its first chip, so it is still the same row on the page that a chip opens.
    let (pass, at) = (ui.ctx().cumulative_pass_nr(), ui.unique_id().with("chip-row"));
    let known: Option<ChipRow> = ui.ctx().data(|d| d.get_temp(at));
    let row = known.filter(|c| c.pass == pass).unwrap_or_else(|| ChipRow { pass, id: egui::Id::new(("chips", label)), under: ui.painter().add(egui::Shape::Noop) });
    ui.ctx().data_mut(|d| d.insert_temp(at, row));
    let origin = ui.min_rect().min.to_vec2();
    let rest = r.translate(-origin);
    let mark = if selected {
        use std::hash::{Hash, Hasher};
        let mut key = std::collections::hash_map::DefaultHasher::new();
        label.hash(&mut key);
        let mark = Glide::to(ui.ctx(), row.id, key.finish(), rest);
        ui.painter().set(row.under, egui::epaint::RectShape::filled(mark.rect.translate(origin), mark.rect.height() * 0.5, color::PRIMARY.gamma_multiply(mark.shown)));
        Some(mark)
    } else { Glide::last(ui.ctx(), row.id) };
    let over = mark.map_or(0., |m| m.over(rest.shrink2(Vec2::new(space::M, 8.))));
    if over < 0.99 { ui.painter().rect_filled(r, rounding, Color32::from_white_alpha(((18. + 14. * hover + 10. * down) * (1. - over)) as u8)); }
    let fg = icons::lerp(if enabled { color::TEXT } else { color::TEXT_DISABLED }, color::ON_PRIMARY, over);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, font(Type::BodyStrong), fg);
    focus_ring(ui, &response, r, rounding);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, selected, label));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Thin progress-style slider used for seek and volume. Shows a knob on hover/drag.
pub fn bar_slider(ui: &mut egui::Ui, id: egui::Id, value: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32, label: &str) -> egui::Response {
    bar_slider_from(ui, id, value, range, width, label, None)
}

/// Words in a small bubble whose foot stands at `foot`, over the place `at` of `over`, while that is
/// pointed at or dragged. It is painted by hand: egui's own tooltip keeps the width of its last
/// words and breaks longer ones, and with a running clock in it shrinks to one letter a line.
pub fn bubble(ui: &egui::Ui, over: &egui::Response, at: f32, foot: f32, words: &str) {
    let ctx = ui.ctx();
    let shown = ctx.animate_bool_with_time(over.id.with("bubble"), over.hovered() || over.dragged(), ui.style().animation_time);
    if shown < 0.01 { return; }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, over.id.with("bubble")));
    let lay = |words: String| painter.layout_no_wrap(words, font(Type::Label), color::TEXT);
    // As wide as with the widest digits, so that it keeps still while the time runs.
    let size = lay(words.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect()).size() + Vec2::new(24., 12.);
    let screen = ctx.content_rect().shrink(6.);
    let r = Rect::from_center_size(Pos2::new(at, foot - size.y * 0.5 + 4. * (1. - shown)), size);
    let r = r.translate(Vec2::new((screen.left() - r.left()).max(0.) - (r.right() - screen.right()).max(0.), (screen.top() - r.top()).max(0.)));
    let fade = |c: Color32| c.gamma_multiply(shown);
    painter.rect(r, size.y * 0.5, fade(crate::theme::raised()), Stroke::new(1_f32, fade(crate::theme::rim())), egui::StrokeKind::Inside);
    let galley = lay(words.to_owned());
    painter.galley_with_override_text_color(r.center() - galley.size() * 0.5, galley, fade(color::TEXT));
}

const BARS: &str = "floating-bars";
/// Tells where the bars that float over the page are, for the tips of what is on them.
pub fn bars(ctx: &egui::Context, bars: [Rect; 2]) { ctx.data_mut(|d| d.insert_temp(egui::Id::new(BARS), bars)); }

/// What something is or does, said when the pointer rests on it: in the middle over it in the
/// lower half of the window and under it in the upper half, and clear of the bar it is on.
pub trait Tip { fn tip(self, words: impl Into<egui::WidgetText>) -> Self; }
impl Tip for egui::Response {
    fn tip(self, words: impl Into<egui::WidgetText>) -> Self {
        let low = self.rect.center().y > self.ctx.content_rect().center().y;
        let bars: [Rect; 2] = self.ctx.data(|d| d.get_temp(egui::Id::new(BARS))).unwrap_or([Rect::NOTHING; 2]);
        let bar = bars.into_iter().find(|b| b.contains(self.rect.center())).unwrap_or(self.rect);
        let gap = 8. + if low { self.rect.top() - bar.top() } else { bar.bottom() - self.rect.bottom() }.max(0.);
        let mut tip = egui::Tooltip::for_enabled(&self).gap(gap);
        tip.popup = tip.popup.align(if low { egui::RectAlign::TOP } else { egui::RectAlign::BOTTOM });
        tip.show(|ui| {
            // Without this it would keep the width of other words it showed before.
            ui.set_max_width(ui.spacing().tooltip_width);
            ui.label(words);
        });
        self
    }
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

/// The switch at the right end of a row that `response` works as a whole. True when it was turned.
pub fn switch_in(ui: &egui::Ui, response: &egui::Response, place: Rect, on: &mut bool, label: &str) -> bool {
    let enabled = ui.is_enabled() && response.enabled();
    let turned = enabled && response.clicked();
    if turned { *on = !*on; }
    let tr = Rect::from_min_size(Pos2::new(place.right() - 34., place.center().y - 10.), Vec2::new(34., 20.));
    switch_track(ui, response, tr, *on, enabled);
    focus_ring(ui, response, tr, 10.);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *on, label));
    if enabled && response.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    turned
}

/// Paints a switch's track and knob in `tr` (34 × 20).
fn switch_track(ui: &egui::Ui, response: &egui::Response, tr: Rect, on: bool, enabled: bool) {
    let track = tr.size();
    let t = ui.ctx().animate_bool_with_time(response.id.with("switch"), on, ui.style().animation_time * 2.);
    let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), enabled && response.hovered(), ui.style().animation_time);
    let accent = crate::theme::accent(ui.ctx());
    let dim = if enabled { 1. } else { 0.7 };
    let off_fill = color::WELL.gamma_multiply(1. + hover);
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
    // It stretches along its way while the switch is pressed or moving.
    let down = ui.ctx().animate_bool_with_time(response.id.with("press"), enabled && response.is_pointer_button_down_on(), ui.style().animation_time * 0.6);
    let travel = (t * (1. - t) * 4.).max(down);
    ui.painter().rect_filled(Rect::from_center_size(knob, Vec2::new(radius_k * 2. * (1. + travel * 0.4), radius_k * 2.)), radius_k, knob_c);
    if travel > 0.02 && travel < 0.99 { ui.ctx().request_repaint(); }
}

/// A line to type in: a pill like the buttons beside it.
pub fn field(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for w in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open, &mut widgets.noninteractive] { w.corner_radius = egui::CornerRadius::same(20); }
        ui.add(edit)
    }).inner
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
    let round = r.height() * 0.5;
    ui.painter().rect_filled(r, round, Color32::from_white_alpha((20. + 14. * hover) as u8));
    let stroke = if open { color::TEXT_2 } else { Color32::from_white_alpha((34. + 30. * hover) as u8) };
    ui.painter().rect_stroke(r, round, Stroke::new(1_f32, stroke), egui::StrokeKind::Inside);
    let fg = if enabled { color::TEXT } else { color::TEXT_DISABLED };
    crate::theme::paint_line(ui.painter(), Pos2::new(r.left() + space::L, r.center().y), egui::Align2::LEFT_CENTER, selected, font(Type::Body), fg, r.width() - space::L - 36.);
    icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.right() - 18., r.center().y), Vec2::splat(14.)), if open { Icon::ChevronUp } else { Icon::ChevronDown }, if enabled { color::TEXT_2 } else { color::TEXT_DISABLED });
    focus_ring(ui, &response, r, round);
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

/// One choice inside a menu that stays open, so several can be tried in turn.
pub fn menu_choice(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    menu_row(ui, None, label, if selected { Accessory::Selected } else { Accessory::None }, false)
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
        let decimals = if (range.end() - range.start()) <= 2. { 2 } else if ["%", " sec", " ms"].contains(&suffix) { 0 } else { 1 };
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
    let response = response.tip(format!("{label}: {:+.1} dB · double-click to reset", *value));
    if enabled { response.on_hover_cursor(egui::CursorIcon::ResizeVertical) } else { response }
}

/// A key named in a hint ("Ctrl K", "Esc"): bolder text, with no box around it.
pub fn keycap(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font(Type::Overline), color::TEXT_2);
    let (r, response) = ui.allocate_exact_size(Vec2::new((galley.size().x + 14.).max(24.), 24.), egui::Sense::hover());
    ui.painter().rect_filled(r, 7., Color32::from_white_alpha(20));
    ui.painter().galley(r.center() - galley.size() * 0.5, galley, color::TEXT_2);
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
    painter.rect_filled(r, rounding, Color32::from_white_alpha((11. + 12. * wave) as u8));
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
    fn dark_text_is_readable_on_the_primary_button() {
        let lum = |c: Color32| crate::theme::luminance(c);
        let ratio = (lum(color::PRIMARY) + 0.05) / (lum(color::ON_PRIMARY) + 0.05);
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
