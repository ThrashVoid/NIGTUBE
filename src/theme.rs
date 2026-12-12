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

/// Length of hover, press and state transitions: short enough to feel immediate.
/// Every transition in the app is this, or a small multiple of it, so one switch
/// (Animations) turns them all off.
pub const MOTION: f32 = 0.08;

/// Applies the motion settings: transition length and scroll-into-view (lyric follow,
/// keyboard focus). With Animations off, both are instant.
pub fn set_motion(style: &mut egui::Style, live: bool) {
    style.animation_time = if live { MOTION } else { 0. };
    style.scroll_animation = if live { egui::style::ScrollAnimation::new(1600., egui::Rangef::new(0.08, 0.2)) } else { egui::style::ScrollAnimation::none() };
}

/// Corner radii. Artwork uses `M`; floating surfaces use `XL`.
pub mod radius {
    pub const XS: f32 = 4.;
    pub const S: f32 = 8.;
    pub const M: f32 = 10.;
    pub const L: f32 = 14.;
    pub const XL: f32 = 20.;
    pub const XXL: f32 = 28.;
}

/// Control and layout dimensions. Every pointer target is at least `HIT` square,
/// comfortably above the WCAG 2.2 minimum of 24 px.
pub mod size {
    pub const HIT: f32 = 36.;
    pub const HIT_L: f32 = 40.;
    pub const ICON: f32 = 18.;
    pub const ICON_S: f32 = 16.;
    pub const ROW: f32 = 56.;
    pub const ROW_COVER: f32 = 40.;
    pub const TOOLBAR: f32 = 56.;
    pub const PLAYER: f32 = 88.;
    pub const PLAY: f32 = 44.;
    pub const CARD_MIN: f32 = 164.;
}

/// Length of eased moves: the dock's selection indicator and the now-playing change.
pub const GLIDE: f32 = 0.28;

/// Ease-out cubic: fast start, gentle landing.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// Moves a value toward `target` with an ease-out curve over `duration` seconds. Retargeting
/// mid-move starts the new move from where the value is now, so it never jumps.
pub fn glide(ctx: &egui::Context, id: egui::Id, target: f32, duration: f32) -> f32 {
    let now = ctx.input(|i| i.time);
    let at = |(from, to, start): (f32, f32, f64)| {
        if duration <= 0. { return to; }
        from + (to - from) * ease_out(((now - start) as f32 / duration).clamp(0., 1.))
    };
    let Some(state) = ctx.data(|d| d.get_temp::<(f32, f32, f64)>(id)) else {
        ctx.data_mut(|d| d.insert_temp(id, (target, target, now)));
        return target;
    };
    let current = at(state);
    if (state.1 - target).abs() > f32::EPSILON {
        ctx.data_mut(|d| d.insert_temp(id, (current, target, now)));
        ctx.request_repaint();
        return current;
    }
    if duration > 0. && now - state.2 < duration as f64 { ctx.request_repaint(); }
    current
}

/// Length of the crossfade between the dark and light palettes, in seconds.
pub const THEME_FADE: f32 = 0.32;

/// Theme choice from Settings. `System` follows the Windows app mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}
impl Mode {
    pub const ALL: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];
    pub fn label(self) -> &'static str {
        match self { Mode::System => "System", Mode::Light => "Light", Mode::Dark => "Dark" }
    }
    pub fn key(self) -> &'static str {
        match self { Mode::System => "system", Mode::Light => "light", Mode::Dark => "dark" }
    }
    pub fn from_key(key: &str) -> Self {
        match key { "light" => Mode::Light, "dark" => Mode::Dark, _ => Mode::System }
    }
    /// Whether this choice resolves to the light palette right now.
    pub fn is_light(self, ctx: &egui::Context) -> bool {
        match self {
            Mode::Light => true,
            Mode::Dark => false,
            Mode::System => ctx.input(|i| i.raw.system_theme) == Some(egui::Theme::Light),
        }
    }
}

/// How far the interface is between the dark (0) and light (1) palette. Values in between
/// only occur during the short crossfade when the theme changes.
static LIGHT_AMOUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static CURRENT: std::sync::RwLock<Palette> = std::sync::RwLock::new(DARK);
pub fn set_light_amount(t: f32) {
    let t = t.clamp(0., 1.);
    LIGHT_AMOUNT.store(t.to_bits(), std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut p) = CURRENT.write() { *p = Palette::between(&DARK, &LIGHT_PALETTE, t); }
}
pub fn light_amount() -> f32 {
    f32::from_bits(LIGHT_AMOUNT.load(std::sync::atomic::Ordering::Relaxed))
}
pub fn is_light() -> bool {
    light_amount() > 0.5
}

/// Every colour of one theme. Solid and opaque: nothing in the interface is translucent or
/// blurred; hierarchy comes from three steps of grey plus a 1 px border.
/// Contrast (WCAG 2.1, checked in tests for both themes): TEXT ≥ 7:1, TEXT_2 and TEXT_3 ≥ 4.5:1
/// on every surface; CONTROL and FOCUS ≥ 3:1 against every surface they sit on.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub canvas: Color32,
    pub chrome: Color32,
    pub raised: Color32,
    pub field: Color32,
    pub text: Color32,
    pub text_2: Color32,
    pub text_3: Color32,
    pub text_disabled: Color32,
    pub surface: Color32,
    pub surface_strong: Color32,
    pub stroke: Color32,
    pub stroke_strong: Color32,
    pub control: Color32,
    pub skeleton: Color32,
    pub primary: Color32,
    pub on_primary: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub focus: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub selected: Color32,
    pub disabled: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const DARK: Palette = Palette {
    canvas: rgb(18, 20, 24),
    chrome: rgb(24, 27, 32),
    raised: rgb(32, 36, 43),
    field: rgb(14, 16, 19),
    text: rgb(241, 243, 246),
    text_2: rgb(184, 189, 199),
    text_3: rgb(154, 160, 172),
    text_disabled: rgb(98, 104, 116),
    surface: rgb(32, 36, 43),
    surface_strong: rgb(40, 45, 53),
    stroke: rgb(44, 49, 58),
    stroke_strong: rgb(64, 70, 81),
    control: rgb(116, 124, 138),
    skeleton: rgb(34, 38, 45),
    primary: rgb(241, 243, 246),
    on_primary: rgb(14, 16, 19),
    danger: rgb(255, 138, 138),
    success: rgb(126, 220, 166),
    focus: rgb(141, 185, 255),
    hover: rgb(37, 42, 49),
    pressed: rgb(46, 51, 59),
    selected: rgb(42, 47, 55),
    disabled: rgb(34, 38, 45),
};

pub const LIGHT_PALETTE: Palette = Palette {
    canvas: rgb(244, 245, 247),
    chrome: rgb(255, 255, 255),
    raised: rgb(255, 255, 255),
    field: rgb(236, 238, 242),
    text: rgb(17, 19, 23),
    text_2: rgb(64, 70, 82),
    text_3: rgb(88, 95, 108),
    text_disabled: rgb(160, 166, 176),
    surface: rgb(232, 235, 239),
    surface_strong: rgb(222, 226, 232),
    stroke: rgb(220, 224, 230),
    stroke_strong: rgb(196, 202, 211),
    control: rgb(118, 125, 138),
    skeleton: rgb(228, 231, 236),
    primary: rgb(17, 19, 23),
    on_primary: rgb(255, 255, 255),
    danger: rgb(180, 28, 28),
    success: rgb(20, 120, 64),
    focus: rgb(26, 92, 204),
    hover: rgb(234, 237, 241),
    pressed: rgb(224, 228, 234),
    selected: rgb(228, 232, 238),
    disabled: rgb(232, 235, 239),
};

impl Palette {
    /// Colour-by-colour blend of two palettes; used for the theme crossfade.
    pub fn between(a: &Palette, b: &Palette, t: f32) -> Palette {
        if t <= 0. { return *a; }
        if t >= 1. { return *b; }
        let m = |x, y| mix(x, y, t);
        Palette {
            canvas: m(a.canvas, b.canvas),
            chrome: m(a.chrome, b.chrome),
            raised: m(a.raised, b.raised),
            field: m(a.field, b.field),
            text: m(a.text, b.text),
            text_2: m(a.text_2, b.text_2),
            text_3: m(a.text_3, b.text_3),
            text_disabled: m(a.text_disabled, b.text_disabled),
            surface: m(a.surface, b.surface),
            surface_strong: m(a.surface_strong, b.surface_strong),
            stroke: m(a.stroke, b.stroke),
            stroke_strong: m(a.stroke_strong, b.stroke_strong),
            control: m(a.control, b.control),
            skeleton: m(a.skeleton, b.skeleton),
            primary: m(a.primary, b.primary),
            on_primary: m(a.on_primary, b.on_primary),
            danger: m(a.danger, b.danger),
            success: m(a.success, b.success),
            focus: m(a.focus, b.focus),
            hover: m(a.hover, b.hover),
            pressed: m(a.pressed, b.pressed),
            selected: m(a.selected, b.selected),
            disabled: m(a.disabled, b.disabled),
        }
    }
}

pub fn palette() -> Palette {
    CURRENT.read().map(|p| *p).unwrap_or(DARK)
}

/// The current theme's colours, by role.
#[allow(non_snake_case)]
pub mod color {
    use super::palette;
    use eframe::egui::Color32;
    /// Main content area.
    pub fn CANVAS() -> Color32 { palette().canvas }
    /// Fixed chrome: now-playing rail and the dock.
    pub fn CHROME() -> Color32 { palette().chrome }
    /// Popovers, dialogs, menus, toasts and cards that sit above the canvas.
    pub fn RAISED() -> Color32 { palette().raised }
    /// Text fields and other inputs (a recessed well).
    pub fn FIELD() -> Color32 { palette().field }
    pub fn TEXT() -> Color32 { palette().text }
    pub fn TEXT_2() -> Color32 { palette().text_2 }
    pub fn TEXT_3() -> Color32 { palette().text_3 }
    pub fn TEXT_DISABLED() -> Color32 { palette().text_disabled }
    /// Opaque fills for empty artwork, avatars and badges.
    pub fn SURFACE() -> Color32 { palette().surface }
    pub fn SURFACE_STRONG() -> Color32 { palette().surface_strong }
    /// Hairline that separates regions and outlines cards.
    pub fn STROKE() -> Color32 { palette().stroke }
    pub fn STROKE_STRONG() -> Color32 { palette().stroke_strong }
    /// Outline of interactive controls (inputs, switches, secondary buttons): ≥ 3:1.
    pub fn CONTROL() -> Color32 { palette().control }
    pub fn SKELETON() -> Color32 { palette().skeleton }
    pub fn PRIMARY() -> Color32 { palette().primary }
    pub fn ON_PRIMARY() -> Color32 { palette().on_primary }
    pub fn DANGER() -> Color32 { palette().danger }
    pub fn SUCCESS() -> Color32 { palette().success }
    /// Keyboard focus ring: fixed, independent of the artwork accent.
    pub fn FOCUS() -> Color32 { palette().focus }
}

/// Opaque state fills for rows and buttons, from resting to selected.
#[allow(non_snake_case)]
pub mod state {
    use super::palette;
    use eframe::egui::Color32;
    pub fn HOVER() -> Color32 { palette().hover }
    pub fn PRESSED() -> Color32 { palette().pressed }
    pub fn SELECTED() -> Color32 { palette().selected }
    pub fn DISABLED() -> Color32 { palette().disabled }
}

/// Width of the keyboard focus ring, and the gap between it and the control.
pub const FOCUS_WIDTH: f32 = 2.;
pub const FOCUS_GAP: f32 = 2.;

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
    /// Small semibold status labels ("Now playing"). Sentence case.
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
        Type::Overline => FontId::new(12., strong()),
    }
}

/// Hero step for the available width: full size when wide, compact otherwise.
pub fn hero_for(width: f32, wide_from: f32) -> Type {
    if width > wide_from { Type::Hero } else { Type::HeroCompact }
}

pub fn default_color(t: Type) -> Color32 {
    match t {
        Type::Label => color::TEXT_2(),
        Type::Caption | Type::Overline => color::TEXT_3(),
        _ => color::TEXT(),
    }
}

/// Styled text for a step of the type scale.
pub fn text(s: impl Into<String>, t: Type) -> RichText {
    let s: String = s.into();
    let f = font(t);
    let rich = RichText::new(s).font(f).color(default_color(t));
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
    let ambient = egui::Shadow { offset: [0, (depth * 0.45) as i8], blur: depth as u8, spread: 0, color: Color32::from_black_alpha(if is_light() { 40 } else { 96 }) };
    painter.add(ambient.as_shape(rect.shrink(depth * 0.2), rounding));
    let contact = egui::Shadow { offset: [0, 3], blur: 10, spread: 0, color: Color32::from_black_alpha(if is_light() { 28 } else { 56 }) };
    painter.add(contact.as_shape(rect.shrink(2.), rounding));
}

const ACCENT_ID: &str = "nigtube-ui-accent";

/// Derives a legible UI accent from the artwork palette: same hue, controlled saturation and brightness.
pub fn accent_from(rgb: [f32; 3]) -> Color32 {
    accent_for(rgb, is_light())
}

/// The accent for one theme. Dark: full brightness. Light: the same hue, darkened until it keeps
/// 4.5:1 on the light canvas and on the light full-screen stage.
pub fn accent_for(rgb: [f32; 3], light: bool) -> Color32 {
    let bright = bright_accent(rgb);
    if !light { return bright; }
    let backdrops = [LIGHT_PALETTE.canvas, LIGHT_PALETTE.field, stage_for(rgb, &LIGHT_PALETTE)];
    let mut t = 0.;
    loop {
        let c = mix(bright, Color32::BLACK, t);
        if t >= 0.95 || backdrops.iter().all(|&b| contrast_ratio(c, b) >= 4.6) { return c; }
        t += 0.05;
    }
}

fn luminance(c: Color32) -> f32 {
    let f = |v: u8| { let v = v as f32 / 255.; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}
/// WCAG 2.1 contrast ratio between two opaque colours.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn bright_accent(rgb: [f32; 3]) -> Color32 {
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
    let selection = mix(color::CANVAS(), c, 0.38);
    if ctx.style().visuals.selection.bg_fill != selection {
        ctx.style_mut(|s| {
            s.visuals.selection.bg_fill = selection;
        });
    }
}

/// Opaque blend between two opaque colours (`t` = 0 gives `a`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0., 1.);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// The flat backdrop of the full-screen player: a deep, solid shade of the artwork colour.
/// Dark enough that `color::TEXT()` keeps ≥ 10:1 and `color::TEXT_2()` ≥ 6:1 for any hue.
pub fn stage_from(rgb: [f32; 3]) -> Color32 {
    stage_for(rgb, &palette())
}
fn stage_for(rgb: [f32; 3], p: &Palette) -> Color32 {
    let c = Color32::from_rgb((rgb[0].clamp(0., 1.) * 255.) as u8, (rgb[1].clamp(0., 1.) * 255.) as u8, (rgb[2].clamp(0., 1.) * 255.) as u8);
    mix(p.field, c, 0.16)
}

/// The artwork-derived accent for indicators (active state, progress, now-playing marks).
pub fn accent(ctx: &egui::Context) -> Color32 {
    ctx.data(|d| d.get_temp(egui::Id::new(ACCENT_ID))).unwrap_or(if is_light() { Color32::from_rgb(98, 64, 190) } else { Color32::from_rgb(190, 160, 255) })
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
    let light = is_light();
    // egui keeps one style per theme; pin its theme to ours so the style set below is the one used.
    ctx.set_theme(if light { egui::Theme::Light } else { egui::Theme::Dark });
    let mut style = (*ctx.style()).clone();
    let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    let shade = |dark: u8| if light { dark / 3 } else { dark };
    v.override_text_color = Some(color::TEXT());
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = color::RAISED();
    v.window_stroke = egui::Stroke::new(1_f32, color::STROKE_STRONG());
    v.window_corner_radius = egui::CornerRadius::same(radius::XL as u8);
    v.window_shadow = egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(shade(110)) };
    v.popup_shadow = egui::Shadow { offset: [0, 8], blur: 20, spread: 0, color: Color32::from_black_alpha(shade(100)) };
    v.menu_corner_radius = egui::CornerRadius::same(radius::L as u8);
    v.extreme_bg_color = color::FIELD();
    v.faint_bg_color = color::SURFACE();
    v.code_bg_color = color::SURFACE();
    v.hyperlink_color = color::FOCUS();
    v.selection.bg_fill = if light { Color32::from_rgb(196, 214, 245) } else { Color32::from_rgb(52, 74, 112) };
    v.selection.stroke = egui::Stroke::new(FOCUS_WIDTH, color::FOCUS());
    v.text_cursor.stroke = egui::Stroke::new(2_f32, color::TEXT());
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.striped = false;
    v.indent_has_left_vline = false;
    v.widgets.noninteractive.bg_fill = color::RAISED();
    v.widgets.noninteractive.weak_bg_fill = color::RAISED();
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1_f32, color::STROKE());
    v.widgets.noninteractive.fg_stroke.color = color::TEXT();
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(radius::M as u8);
    for (w, fill, fg, stroke) in [
        (&mut v.widgets.inactive, color::SURFACE_STRONG(), color::TEXT(), color::CONTROL()),
        (&mut v.widgets.hovered, state::HOVER(), color::TEXT(), color::TEXT_2()),
        (&mut v.widgets.active, state::PRESSED(), color::TEXT(), color::TEXT()),
        (&mut v.widgets.open, state::SELECTED(), color::TEXT(), color::TEXT_2()),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = egui::Stroke::new(1_f32, stroke);
        w.corner_radius = egui::CornerRadius::same(radius::S as u8);
        w.expansion = 0.;
        w.fg_stroke = egui::Stroke::new(1.5_f32, fg);
    }
    style.visuals = v;
    set_motion(&mut style, live);
    let sp = &mut style.spacing;
    sp.item_spacing = egui::vec2(space::S, space::S);
    sp.button_padding = egui::vec2(space::M, 6.);
    sp.interact_size = egui::vec2(40., size::HIT);
    sp.menu_margin = egui::Margin::same(6);
    sp.window_margin = egui::Margin::same(20);
    sp.slider_rail_height = 4.;
    sp.combo_height = 280.;
    sp.icon_width = 16.;
    sp.icon_width_inner = 8.;
    sp.tooltip_width = 320.;
    sp.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 8.,
        floating_width: 4.,
        floating_allocated_width: 0.,
        handle_min_length: 36.,
        bar_inner_margin: 4.,
        bar_outer_margin: 2.,
        foreground_color: true,
        dormant_background_opacity: 0.,
        active_background_opacity: 0.,
        interact_background_opacity: 0.12,
        dormant_handle_opacity: 0.35,
        active_handle_opacity: 0.55,
        interact_handle_opacity: 0.8,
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
        let red = accent_for([0.5, 0.05, 0.05], false);
        assert!(red.r() > 240 && red.g() < 180);
        let grey = accent_for([0.3, 0.3, 0.31], false);
        assert_eq!(grey.r(), grey.g());
        let dark_blue = accent_for([0.02, 0.05, 0.3], false);
        assert!(dark_blue.b() > 240 && dark_blue.r() < 200, "dark artwork still yields a bright accent");
        let light_red = accent_for([0.5, 0.05, 0.05], true);
        assert!(light_red.r() > light_red.g() + 40, "light accent keeps the hue: {light_red:?}");
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        contrast_ratio(a, b)
    }
    #[test]
    fn surfaces_are_opaque() {
        for p in [DARK, LIGHT_PALETTE] {
            for c in [p.canvas, p.chrome, p.raised, p.field, p.surface, p.surface_strong, p.stroke, p.stroke_strong, p.control, p.skeleton, p.focus, p.hover, p.pressed, p.selected, p.disabled] {
                assert_eq!(c.a(), 255, "{c:?} must be opaque");
            }
        }
    }
    #[test]
    fn text_and_controls_meet_wcag_aa_on_every_surface() {
        for (name, p) in [("dark", DARK), ("light", LIGHT_PALETTE)] {
            for bg in [p.canvas, p.chrome, p.raised, p.field, p.hover, p.selected, p.surface] {
                assert!(contrast(p.text, bg) >= 7., "{name}: text on {bg:?}");
                assert!(contrast(p.text_2, bg) >= 4.5, "{name}: secondary text on {bg:?}");
                assert!(contrast(p.text_3, bg) >= 4.5, "{name}: tertiary text on {bg:?}");
                assert!(contrast(p.danger, bg) >= 4.5, "{name}: danger on {bg:?}");
                assert!(contrast(p.success, bg) >= 3., "{name}: success on {bg:?}");
                assert!(contrast(p.focus, bg) >= 3., "{name}: focus ring on {bg:?}");
                assert!(contrast(p.control, bg) >= 3., "{name}: control outline on {bg:?}");
            }
            assert!(contrast(p.on_primary, p.primary) >= 7., "{name}");
        }
    }
    #[test]
    fn accent_is_legible_in_both_themes_for_any_artwork() {
        for rgb in [[1., 1., 1.], [1., 0.9, 0.1], [0.1, 1., 0.3], [0.9, 0.1, 0.1], [0.2, 0.3, 1.], [0.5, 0.5, 0.5], [0.0, 0.8, 0.9]] {
            for bg in [DARK.canvas, DARK.chrome, DARK.raised] {
                assert!(contrast(accent_for(rgb, false), bg) >= 4.5, "dark accent {rgb:?}");
            }
            for bg in [LIGHT_PALETTE.canvas, LIGHT_PALETTE.chrome, LIGHT_PALETTE.field] {
                assert!(contrast(accent_for(rgb, true), bg) >= 4.5, "light accent {rgb:?}");
            }
        }
    }
    #[test]
    fn full_screen_stage_keeps_text_legible_for_any_artwork() {
        for (light, p) in [(false, DARK), (true, LIGHT_PALETTE)] {
            for rgb in [[1., 1., 1.], [1., 0.9, 0.1], [0.1, 1., 0.3], [0.9, 0.1, 0.1], [0.2, 0.3, 1.], [0.5, 0.5, 0.5]] {
                let stage = stage_for(rgb, &p);
                assert_eq!(stage.a(), 255);
                assert!(contrast(p.text, stage) >= 10., "{light} {rgb:?}");
                assert!(contrast(p.text_2, stage) >= 6., "{light} {rgb:?}");
                assert!(contrast(accent_for(rgb, light), stage) >= 4.5, "accent on stage {light} {rgb:?}");
            }
        }
    }
    #[test]
    fn crossfade_ends_exactly_on_each_palette() {
        let a = Palette::between(&DARK, &LIGHT_PALETTE, 0.);
        let b = Palette::between(&DARK, &LIGHT_PALETTE, 1.);
        assert_eq!(a.canvas, DARK.canvas);
        assert_eq!(b.text, LIGHT_PALETTE.text);
        let mid = Palette::between(&DARK, &LIGHT_PALETTE, 0.5);
        assert!(mid.canvas.r() > DARK.canvas.r() && mid.canvas.r() < LIGHT_PALETTE.canvas.r());
    }
}
