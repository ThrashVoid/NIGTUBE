//! Design tokens for the desktop UI: spacing, radii, sizes, type scale and colour.
//! Every visual constant used by the drawing code lives here so screens stay consistent.
use eframe::egui::{self, Color32, FontFamily, FontId, RichText};

/// 4-point spacing scale.
pub mod space {
    pub const XXS: f32 = 2.;
    pub const XS: f32 = 4.;
    pub const S: f32 = 8.;
    pub const M: f32 = 12.;
    pub const L: f32 = 16.;
    pub const XL: f32 = 24.;
    pub const XXL: f32 = 32.;
    pub const XXXL: f32 = 48.;
    /// Horizontal gutter between cards in a grid or shelf.
    pub const GUTTER: f32 = 20.;
    /// Vertical rhythm between Home shelves.
    pub const SECTION: f32 = 40.;
}

/// Corner radii. Artwork uses `M`; floating surfaces use `XL`.
pub mod radius {
    pub const XS: f32 = 4.;
    pub const S: f32 = 6.;
    pub const M: f32 = 8.;
    pub const L: f32 = 12.;
    pub const XL: f32 = 16.;
    pub const XXL: f32 = 24.;
}

/// Control and layout dimensions (hit targets are never smaller than `HIT`).
pub mod size {
    pub const HIT: f32 = 32.;
    pub const HIT_L: f32 = 36.;
    pub const ICON: f32 = 18.;
    pub const ICON_S: f32 = 16.;
    pub const NAV_ROW: f32 = 38.;
    pub const ROW: f32 = 56.;
    pub const ROW_COVER: f32 = 40.;
    pub const TOOLBAR: f32 = 52.;
    pub const PLAYER: f32 = 80.;
    pub const PLAY: f32 = 40.;
    pub const CARD_MIN: f32 = 164.;
}

pub mod color {
    use eframe::egui::Color32;
    pub const CANVAS: Color32 = Color32::from_rgb(10, 11, 14);
    pub const TEXT: Color32 = Color32::from_rgb(242, 242, 245);
    pub const TEXT_2: Color32 = Color32::from_rgb(166, 168, 178);
    pub const TEXT_3: Color32 = Color32::from_rgb(142, 145, 156);
    pub const TEXT_DISABLED: Color32 = Color32::from_rgb(92, 94, 104);
    /// Opaque raised surface for popovers, dialogs, menus and toasts.
    pub const RAISED: Color32 = Color32::from_rgb(23, 24, 30);
    pub const SURFACE: Color32 = Color32::from_rgba_premultiplied(11, 11, 11, 11);
    pub const SURFACE_STRONG: Color32 = Color32::from_rgba_premultiplied(18, 18, 18, 18);
    pub const STROKE: Color32 = Color32::from_rgba_premultiplied(16, 16, 16, 16);
    pub const STROKE_STRONG: Color32 = Color32::from_rgba_premultiplied(34, 34, 34, 34);
    pub const SKELETON: Color32 = Color32::from_rgba_premultiplied(12, 12, 12, 12);
    pub const PRIMARY: Color32 = Color32::from_rgb(244, 244, 247);
    pub const ON_PRIMARY: Color32 = Color32::from_rgb(14, 14, 18);
    pub const DANGER: Color32 = Color32::from_rgb(255, 138, 138);
    pub const SUCCESS: Color32 = Color32::from_rgb(126, 220, 166);
    pub const FOCUS: Color32 = Color32::from_rgba_premultiplied(190, 190, 190, 190);
}

/// Type scale. Two weights only: regular and semibold ("bold" family).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Type {
    /// Page titles.
    Display,
    /// Large hero titles (full-screen player, collection header).
    Hero,
    /// Hero title on narrow layouts.
    HeroCompact,
    /// Section headings (shelves, panels).
    Title,
    /// Small headings (rail sections, dialogs).
    Headline,
    /// Compact panel and menu headings.
    Subhead,
    Body,
    BodyStrong,
    /// Secondary metadata (artists, descriptions).
    Label,
    Caption,
    /// Small uppercase eyebrow labels. Use sparingly.
    Overline,
}

pub fn strong() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn font(t: Type) -> FontId {
    match t {
        Type::Hero => FontId::new(44., strong()),
        Type::HeroCompact => FontId::new(34., strong()),
        Type::Display => FontId::new(30., strong()),
        Type::Title => FontId::new(20., strong()),
        Type::Headline => FontId::new(16., strong()),
        Type::Subhead => FontId::new(15., strong()),
        Type::Body => FontId::proportional(14.),
        Type::BodyStrong => FontId::new(14., strong()),
        Type::Label => FontId::proportional(13.),
        Type::Caption => FontId::proportional(12.),
        Type::Overline => FontId::new(11., strong()),
    }
}

/// Hero step for the available width: full size when wide, compact otherwise.
pub fn hero_for(width: f32, wide_from: f32) -> Type {
    if width > wide_from { Type::Hero } else { Type::HeroCompact }
}

pub fn default_color(t: Type) -> Color32 {
    match t {
        Type::Label => color::TEXT_2,
        Type::Caption | Type::Overline => color::TEXT_3,
        _ => color::TEXT,
    }
}

/// Styled text for a step of the type scale.
pub fn text(s: impl Into<String>, t: Type) -> RichText {
    let s: String = s.into();
    let f = font(t);
    let rich = if t == Type::Overline { RichText::new(s.to_uppercase()).extra_letter_spacing(0.9) } else { RichText::new(s) };
    let rich = rich.font(f).color(default_color(t));
    if matches!(t, Type::Display | Type::Hero | Type::HeroCompact) { rich.extra_letter_spacing(-0.4) } else { rich }
}

/// Paints one line of text, eliding with an ellipsis past `max_width`. Returns the painted rect.
pub fn paint_line(painter: &egui::Painter, pos: egui::Pos2, align: egui::Align2, s: &str, f: FontId, color: Color32, max_width: f32) -> egui::Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), f, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(8.));
    let galley = painter.layout_job(job);
    let rect = align.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

/// Soft, layered drop shadow for artwork: a tight contact shadow plus a wide ambient blur.
/// `depth` is the blur radius of the ambient layer; the shadow stays within about
/// `0.75 * depth` below and `0.3 * depth` beside the rect, so regions need that much margin.
pub fn art_shadow(painter: &egui::Painter, rect: egui::Rect, rounding: f32, depth: f32) {
    let ambient = egui::Shadow { offset: [0, (depth * 0.45) as i8], blur: depth as u8, spread: 0, color: Color32::from_black_alpha(96) };
    painter.add(ambient.as_shape(rect.shrink(depth * 0.2), rounding));
    let contact = egui::Shadow { offset: [0, 3], blur: 10, spread: 0, color: Color32::from_black_alpha(56) };
    painter.add(contact.as_shape(rect.shrink(2.), rounding));
}

const ACCENT_ID: &str = "nigtube-ui-accent";

/// Derives a legible UI accent from the artwork palette: same hue, controlled saturation and brightness.
pub fn accent_from(rgb: [f32; 3]) -> Color32 {
    let max = rgb.into_iter().fold(0., f32::max);
    let min = rgb.into_iter().fold(1., f32::min);
    let d = max - min;
    let h = if d < 1e-4 {
        0.
    } else if max == rgb[0] {
        ((rgb[1] - rgb[2]) / d).rem_euclid(6.)
    } else if max == rgb[1] {
        (rgb[2] - rgb[0]) / d + 2.
    } else {
        (rgb[0] - rgb[1]) / d + 4.
    } / 6.;
    let s = if max > 0. { d / max } else { 0. };
    let s = if s < 0.12 { 0. } else { s.clamp(0.38, 0.66) };
    let hsva = egui::ecolor::Hsva::new(h, s, 1.0, 1.);
    let [r, g, b] = hsva.to_srgb();
    Color32::from_rgb(r, g, b)
}

pub fn set_accent(ctx: &egui::Context, rgb: [f32; 3]) {
    let c = accent_from(rgb);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ACCENT_ID), c));
    if ctx.style().visuals.selection.bg_fill != c.gamma_multiply(0.55) {
        ctx.style_mut(|s| {
            s.visuals.selection.bg_fill = c.gamma_multiply(0.55);
        });
    }
}

/// The artwork-derived accent for indicators (active state, progress, now-playing marks).
pub fn accent(ctx: &egui::Context) -> Color32 {
    ctx.data(|d| d.get_temp(egui::Id::new(ACCENT_ID))).unwrap_or(Color32::from_rgb(190, 160, 255))
}

/// Loads the UI fonts. Windows uses the installed Segoe UI (regular and Semibold); other
/// development platforms use Inter where present so previews keep the same two-weight hierarchy.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.families.insert(strong(), fonts.families[&FontFamily::Proportional].clone());
    #[cfg(feature = "desktop")]
    {
        let first = |paths: &[&str]| paths.iter().find_map(|p| std::fs::read(p).ok());
        let regular = first(&["C:/Windows/Fonts/segoeui.ttf", "/usr/share/fonts/opentype/inter/Inter-Regular.otf", "/usr/share/fonts/truetype/inter/Inter-Regular.ttf"]);
        let semibold = first(&["C:/Windows/Fonts/seguisb.ttf", "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf", "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf"]);
        if let Some(bytes) = regular {
            fonts.font_data.insert("UI".into(), egui::FontData::from_owned(bytes).into());
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "UI".into());
        }
        for (name, file) in [("Symbols", "C:/Windows/Fonts/seguisym.ttf"), ("Emoji", "C:/Windows/Fonts/seguiemj.ttf"), ("Indic", "C:/Windows/Fonts/Nirmala.ttc")] {
            if let Ok(bytes) = std::fs::read(file) {
                fonts.font_data.insert(name.into(), egui::FontData::from_owned(bytes).into());
                fonts.families.entry(FontFamily::Proportional).or_default().push(name.into());
            }
        }
        // Preserve egui's built-in fallbacks, including emoji, in every family.
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        if let Some(bytes) = semibold {
            fonts.font_data.insert("UI Semibold".into(), egui::FontData::from_owned(bytes).into());
            fallback.insert(0, "UI Semibold".into());
        }
        fonts.families.insert(strong(), fallback);
    }
    ctx.set_fonts(fonts);
}

/// Global egui style: dialogs, menus, inputs and scroll bars share the same tokens as painted controls.
pub fn apply_style(ctx: &egui::Context, live: bool) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(color::TEXT);
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = color::RAISED;
    v.window_stroke = egui::Stroke::new(1_f32, color::STROKE_STRONG);
    v.window_corner_radius = egui::CornerRadius::same(radius::XL as u8);
    v.window_shadow = egui::Shadow { offset: [0, 18], blur: 48, spread: 0, color: Color32::from_black_alpha(140) };
    v.popup_shadow = egui::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(120) };
    v.menu_corner_radius = egui::CornerRadius::same(radius::L as u8);
    v.extreme_bg_color = Color32::from_rgb(14, 15, 19);
    v.faint_bg_color = color::SURFACE;
    v.code_bg_color = color::SURFACE;
    v.hyperlink_color = color::TEXT;
    v.selection.bg_fill = Color32::from_rgb(110, 90, 160);
    v.selection.stroke = egui::Stroke::new(1.5_f32, color::FOCUS);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.striped = false;
    v.indent_has_left_vline = false;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1_f32, color::STROKE);
    v.widgets.noninteractive.fg_stroke.color = color::TEXT;
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(radius::M as u8);
    for (w, fill, fg) in [
        (&mut v.widgets.inactive, color::SURFACE_STRONG, Color32::from_gray(232)),
        (&mut v.widgets.hovered, Color32::from_white_alpha(30), Color32::WHITE),
        (&mut v.widgets.active, Color32::from_white_alpha(40), Color32::WHITE),
        (&mut v.widgets.open, Color32::from_white_alpha(30), Color32::WHITE),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = egui::Stroke::NONE;
        w.corner_radius = egui::CornerRadius::same(radius::S as u8);
        w.expansion = 0.;
        w.fg_stroke = egui::Stroke::new(1.5_f32, fg);
    }
    style.visuals = v;
    style.animation_time = if live { 0.12 } else { 0. };
    let sp = &mut style.spacing;
    sp.item_spacing = egui::vec2(space::S, space::S);
    sp.button_padding = egui::vec2(space::M, 6.);
    sp.interact_size = egui::vec2(40., 30.);
    sp.menu_margin = egui::Margin::same(6);
    sp.window_margin = egui::Margin::same(20);
    sp.slider_rail_height = 4.;
    sp.combo_height = 280.;
    sp.icon_width = 16.;
    sp.icon_width_inner = 8.;
    sp.tooltip_width = 320.;
    sp.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 6.,
        floating_width: 3.,
        floating_allocated_width: 0.,
        handle_min_length: 36.,
        bar_inner_margin: 4.,
        bar_outer_margin: 2.,
        foreground_color: true,
        dormant_background_opacity: 0.,
        active_background_opacity: 0.,
        interact_background_opacity: 0.08,
        dormant_handle_opacity: 0.,
        active_handle_opacity: 0.32,
        interact_handle_opacity: 0.6,
    };
    style.text_styles.insert(egui::TextStyle::Body, font(Type::Body));
    style.text_styles.insert(egui::TextStyle::Button, FontId::new(14., strong()));
    style.text_styles.insert(egui::TextStyle::Small, font(Type::Caption));
    style.text_styles.insert(egui::TextStyle::Heading, FontId::new(20., strong()));
    ctx.set_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accent_keeps_hue_and_stays_legible() {
        let red = accent_from([0.5, 0.05, 0.05]);
        assert!(red.r() > 240 && red.g() < 180);
        let grey = accent_from([0.3, 0.3, 0.31]);
        assert_eq!(grey.r(), grey.g());
        let dark_blue = accent_from([0.02, 0.05, 0.3]);
        assert!(dark_blue.b() > 240 && dark_blue.r() < 200, "dark artwork still yields a bright accent");
    }
}
