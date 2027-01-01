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
    pub const PLAY: f32 = 44.;
    pub const CARD_MIN: f32 = 164.;
}

/// Colours. With the glass look on, the window's backdrop and its floating panes (sidebar,
/// rail, full-screen bar) come from the glass shader, which caps their brightness so the
/// text colours below keep the contrast listed here; everything drawn above them (menus,
/// dialogs, cards, fields) stays a flat, opaque fill. With glass off, the canvas and panes
/// are the flat fills below, and hierarchy comes from three steps of grey plus a 1 px border.
/// The greys are near-neutral so opaque menus read as the same material as the warm glass.
/// Contrast (WCAG 2.1): TEXT ≥ 14:1, TEXT_2 ≥ 8:1, TEXT_3 ≥ 5.9:1 on every surface;
/// CONTROL and FOCUS ≥ 3:1 against every surface they sit on.
pub mod color {
    use eframe::egui::Color32;
    /// Main content area.
    pub const CANVAS: Color32 = Color32::from_rgb(19, 19, 21);
    /// Fixed chrome: now-playing rail and the player bar.
    pub const CHROME: Color32 = Color32::from_rgb(25, 25, 28);
    /// Popovers, dialogs, menus, toasts and cards that sit above the canvas.
    pub const RAISED: Color32 = Color32::from_rgb(35, 35, 38);
    /// Near-black that the full-screen stage and other deep tones are mixed from.
    pub const FIELD: Color32 = Color32::from_rgb(14, 14, 16);
    /// Text fields, dropdowns and switches that are off: a faint light film, so they show the
    /// surface they sit on instead of cutting a dark hole in it.
    pub const WELL: Color32 = Color32::from_rgba_premultiplied(14, 14, 15, 14);
    pub const TEXT: Color32 = Color32::from_rgb(241, 243, 246);
    pub const TEXT_2: Color32 = Color32::from_rgb(189, 189, 196);
    pub const TEXT_3: Color32 = Color32::from_rgb(160, 160, 168);
    /// Text whose colour is given when it is painted.
    pub const PLACEHOLDER: Color32 = Color32::PLACEHOLDER;
    pub const TEXT_DISABLED: Color32 = Color32::from_rgb(122, 122, 130);
    /// Opaque fills for empty artwork, avatars and badges.
    pub const SURFACE: Color32 = Color32::from_rgb(35, 35, 38);
    /// A round place behind a sign, on any backdrop.
    pub const SPOT: Color32 = Color32::from_rgba_premultiplied(30, 30, 30, 30);
    pub const SURFACE_STRONG: Color32 = Color32::from_rgb(44, 44, 48);
    /// Hairline that separates regions and outlines cards.
    pub const STROKE: Color32 = Color32::from_rgb(48, 48, 53);
    pub const STROKE_STRONG: Color32 = Color32::from_rgb(68, 68, 74);
    /// Outline of interactive controls (inputs, switches, secondary buttons): ≥ 3:1.
    pub const CONTROL: Color32 = Color32::from_rgb(122, 122, 130);
    pub const SKELETON: Color32 = Color32::from_rgb(37, 37, 41);
    pub const PRIMARY: Color32 = Color32::from_rgb(241, 243, 246);
    pub const ON_PRIMARY: Color32 = Color32::from_rgb(14, 14, 16);
    pub const DANGER: Color32 = Color32::from_rgb(255, 138, 138);
    pub const SUCCESS: Color32 = Color32::from_rgb(126, 220, 166);
    /// Keyboard focus ring: a fixed light blue, independent of the artwork accent.
    pub const FOCUS: Color32 = Color32::from_rgb(141, 185, 255);
    /// Hairline around a glass pane, on top of the shader's rim light.
    pub const GLASS_EDGE: Color32 = Color32::from_rgba_premultiplied(22, 23, 26, 22);
    /// Cards on a glass pane: smoked glass, a 16 % dark film with a light rim instead of an
    /// opaque fill. It only darkens the pane, so text contrast rises.
    pub const GLASS_CARD: Color32 = Color32::from_rgba_premultiplied(2, 2, 3, 40);
    /// Darkens the glass of menus and dialogs, so that words on it stay clear over any page.
    pub const SMOKE: Color32 = Color32::from_rgba_premultiplied(11, 11, 13, 130);
    /// Light rim on glass cards, menus and dialogs.
    pub const GLASS_RIM: Color32 = Color32::from_rgba_premultiplied(36, 36, 38, 36);
}

/// WCAG relative luminance of an opaque colour, 0 (black) to 1 (white).
pub fn luminance(c: Color32) -> f32 {
    let f = |v: u8| { let v = v as f32 / 255.; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

static GLASS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether surfaces are drawn as glass this frame (the switch is on and the shader runs).
pub fn glass() -> bool {
    GLASS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Turns glass on or off for menu and dialog rims and for cards. Cheap to call every frame.
pub fn set_glass(ctx: &egui::Context, on: bool) {
    if GLASS.swap(on, std::sync::atomic::Ordering::Relaxed) == on && ctx.style().visuals.window_stroke.color == rim() { return; }
    ctx.style_mut(|s| {
        s.visuals.window_fill = raised();
        s.visuals.window_stroke = egui::Stroke::new(1_f32, rim());
    });
}

/// Fill for menus, dialogs, toasts and other floating panels. With glass on, whatever is filled
/// with it is turned into a pane that blurs what is under it once the frame is laid out.
pub fn raised() -> Color32 { color::RAISED }
/// Outline for floating panels.
pub fn rim() -> Color32 { if glass() { color::GLASS_RIM } else { color::STROKE_STRONG } }
/// Fill for rows that belong together: a light film on the backdrop, without an outline.
pub fn group() -> Color32 { Color32::from_white_alpha(14) }
/// Fill and outline for cards that sit on a pane.
pub fn card() -> (Color32, Color32) { if glass() { (color::GLASS_CARD, color::GLASS_RIM) } else { (color::SURFACE, color::STROKE) } }

/// Opaque state fills for rows and buttons, from resting to selected.
pub mod state {
    use eframe::egui::Color32;
    pub const HOVER: Color32 = Color32::from_rgb(40, 40, 44);
    pub const PRESSED: Color32 = Color32::from_rgb(50, 50, 55);
    pub const SELECTED: Color32 = Color32::from_rgb(45, 45, 50);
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
        Type::Label => color::TEXT_2,
        Type::Caption | Type::Overline => color::TEXT_3,
        _ => color::TEXT,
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
    if let Some(rect) = crate::script::line(painter, pos, align, s, &f, color, max_width) { return rect; }
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), f, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(8.));
    let galley = painter.layout_job(job);
    let rect = align.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

/// A title in up to two lines, which gets a little smaller when it needs them. With `align` at
/// the bottom its last line stands on `pos`. Returns where it is.
pub fn paint_title_rows(painter: &egui::Painter, pos: egui::Pos2, align: egui::Align2, s: &str, size: f32, color: Color32, max_width: f32) -> egui::Rect {
    let width = painter.layout_no_wrap(s.to_owned(), FontId::new(size, strong()), color).size().x;
    // What only just misses fits by getting smaller. Other scripts are set in one line.
    if width <= max_width * 1.18 || crate::script::needs(s) { return paint_title(painter, pos, align, s, size, color, max_width); }
    let mut job = egui::text::LayoutJob::simple(s.to_owned(), FontId::new((size * 0.84).floor(), strong()), color, max_width);
    job.wrap.max_rows = 2;
    let galley = painter.layout_job(job);
    let rect = align.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

/// Darkness that rises from the foot of a round-cornered picture, over `part` of its height.
pub fn foot_shade(painter: &egui::Painter, r: egui::Rect, round: f32, part: f32) {
    // One strip of it, drawn like the picture itself, so that both have the very same edge.
    let id = egui::Id::new("foot-shade");
    let strip: egui::TextureHandle = painter.ctx().data(|d| d.get_temp(id)).unwrap_or_else(|| {
        let pixels = (0..256).map(|i| { let t = i as f32 / 255.; Color32::from_black_alpha((215. * t * t * (3. - 2. * t)) as u8) }).collect();
        let strip = painter.ctx().load_texture("foot-shade", egui::ColorImage::new([1, 256], pixels), egui::TextureOptions::LINEAR);
        painter.ctx().data_mut(|d| d.insert_temp(id, strip.clone()));
        strip
    });
    let uv = egui::Rect::from_min_max(egui::pos2(0., 1. - 1. / part), egui::pos2(1., 1.));
    painter.add(egui::epaint::RectShape::filled(r, round, Color32::WHITE).with_texture(strip.id(), uv));
}

/// `paint_line` for a title: rather than losing its end it gets smaller, down to two thirds.
pub fn paint_title(painter: &egui::Painter, pos: egui::Pos2, align: egui::Align2, s: &str, size: f32, color: Color32, max_width: f32) -> egui::Rect {
    let width = painter.layout_no_wrap(s.to_owned(), FontId::new(size, strong()), color).size().x;
    let size = if width > max_width { (size * max_width / width).max(size * 0.66).floor() } else { size };
    paint_line(painter, pos, align, s, FontId::new(size, strong()), color, max_width)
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

const ACCENT_ID: &str = "skewplay-ui-accent";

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

/// White lyrics, whatever the cover.
pub fn plain_paints() -> Paints {
    Paints { text: Color32::from_rgb(252, 252, 254), rest: Color32::from_rgb(196, 199, 208), sung: Color32::WHITE, first: Color32::from_gray(142), second: Color32::from_rgb(92, 97, 112) }
}
/// The colours a song's lyrics are set in, all from its cover.
#[derive(Clone, Copy, Debug)]
pub struct Paints {
    /// Words that were sung or stand on their own: nearly white, with a breath of the song's colour.
    pub text: Color32,
    /// Words that are still to come.
    pub rest: Color32,
    /// What fills a line as it is sung.
    pub sung: Color32,
    /// The cover's main colour and its other one, at full strength.
    pub first: Color32,
    pub second: Color32,
}
impl Paints {
    /// For lines that stand still and are read: clearly the song's colour while they are sung, and
    /// otherwise light films of it, which stay readable over any cover.
    pub fn for_lines(self) -> Self {
        let text = mix(self.text, Color32::WHITE, 0.35);
        Self { text, rest: text.gamma_multiply(0.58), sung: mix(self.sung, Color32::WHITE, 0.30), ..self }
    }
    /// On the way from these colours to others.
    pub fn towards(self, to: Self, t: f32) -> Self {
        let m = |a, b| mix(a, b, t);
        Self { text: m(self.text, to.text), rest: m(self.rest, to.rest), sung: m(self.sung, to.sung), first: m(self.first, to.first), second: m(self.second, to.second) }
    }
}
/// `rgb`'s hue at full brightness and as strong as it can be with at least this luminance.
fn vivid(rgb: [f32; 3], strength: f32, light: f32) -> Color32 {
    let max = rgb.into_iter().fold(0., f32::max).max(1e-4);
    let min = rgb.into_iter().fold(1., f32::min);
    if (max - min) / max < 0.12 { let v = ((luminance(Color32::WHITE) * light.max(0.5)).powf(1. / 2.2) * 255.) as u8; return Color32::from_rgb(v, v, v.saturating_add(4)); }
    let mut out = Color32::WHITE;
    for step in (0..=20).rev() {
        let s = strength * step as f32 / 20.;
        // Every channel is moved towards the brightest one as the colour gets weaker.
        out = { let c = rgb.map(|c| ((1. - s * (1. - (c - min) / (max - min))) * 255.).round() as u8); Color32::from_rgb(c[0], c[1], c[2]) };
        if luminance(out) >= light { break; }
    }
    out
}
/// Lyric colours from a cover's two colours (0 to 1, as on the screen).
pub fn paints(first: [f32; 3], second: [f32; 3]) -> Paints { paints_for(first, second, (0.88, 0.25)) }
/// The same as strong, and at least as light, as `tone` says, which fits them to the song.
pub fn paints_for(first: [f32; 3], second: [f32; 3], (strength, light): (f32, f32)) -> Paints {
    let sung = vivid(first, strength.min(0.86) * 0.92, light + 0.2);
    let rest = mix(mix(color::TEXT_3, vivid(first, 0.75, 0.30), 0.55), Color32::BLACK, 0.16);
    Paints { text: vivid(first, 0.24, 0.62), rest, sung, first: vivid(first, strength, light), second: vivid(second, strength, light) }
}

pub fn set_accent(ctx: &egui::Context, rgb: [f32; 3]) {
    let c = accent_from(rgb);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ACCENT_ID), c));
    let selection = mix(color::CANVAS, c, 0.38);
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
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

/// The flat backdrop of the full-screen player: a deep, solid shade of the artwork colour.
/// Dark enough that `color::TEXT` keeps ≥ 10:1 and `color::TEXT_2` ≥ 6:1 for any hue.
pub fn stage_from(rgb: [f32; 3]) -> Color32 {
    let c = Color32::from_rgb((rgb[0].clamp(0., 1.) * 255.) as u8, (rgb[1].clamp(0., 1.) * 255.) as u8, (rgb[2].clamp(0., 1.) * 255.) as u8);
    mix(color::FIELD, c, 0.16)
}

/// The artwork-derived accent for indicators (active state, progress, now-playing marks).
pub fn accent(ctx: &egui::Context) -> Color32 {
    ctx.data(|d| d.get_temp(egui::Id::new(ACCENT_ID))).unwrap_or(Color32::from_rgb(190, 160, 255))
}

/// Dark ink in the cover's colour, for signs on white.
pub fn ink(ctx: &egui::Context) -> Color32 { mix(Color32::from_rgb(16, 14, 16), accent(ctx), 0.24) }

/// The type of lyrics set in the app's own font. It is the same in both designs.
pub fn lyric() -> FontFamily { FontFamily::Name("clean".into()) }

/// Loads the UI fonts: Figtree in Afterglow, and Gabarito in Mosaic. Windows' own Segoe UI
/// stands behind them for what they don't have.
pub fn install_fonts(ctx: &egui::Context, look: crate::ui::look::Look) {
    let own: [&'static [u8]; 2] = match look {
        crate::ui::look::Look::Afterglow => [include_bytes!("../assets/fonts/Figtree-Regular.ttf"), include_bytes!("../assets/fonts/Figtree-SemiBold.ttf")],
        crate::ui::look::Look::Mosaic => [include_bytes!("../assets/fonts/Gabarito-Regular.ttf"), include_bytes!("../assets/fonts/Gabarito-SemiBold.ttf")],
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts.families.insert(strong(), fonts.families[&FontFamily::Proportional].clone());
    for face in ["clean", "heavy", "poster", "serif", "slab", "bubble", "groovy", "brush", "future", "gothic", crate::signs::FAMILY] { fonts.families.insert(FontFamily::Name(face.into()), fonts.families[&FontFamily::Proportional].clone()); }
    #[cfg(feature = "desktop")]
    {
        let first = |paths: &[&str]| paths.iter().find_map(|p| std::fs::read(p).ok());
        let regular = first(&["C:/Windows/Fonts/segoeui.ttf", "/usr/share/fonts/opentype/inter/Inter-Regular.otf", "/usr/share/fonts/truetype/inter/Inter-Regular.ttf"]);
        let semibold = first(&["C:/Windows/Fonts/seguisb.ttf", "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf", "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf"]);
        if let Some(bytes) = regular {
            fonts.font_data.insert("UI".into(), egui::FontData::from_owned(bytes).into());
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "UI".into());
        }
        for (name, file) in [("Symbols", "C:/Windows/Fonts/seguisym.ttf"), ("Emoji", "C:/Windows/Fonts/seguiemj.ttf")] {
            if let Ok(bytes) = std::fs::read(file) {
                fonts.font_data.insert(name.into(), egui::FontData::from_owned(bytes).into());
                fonts.families.entry(FontFamily::Proportional).or_default().push(name.into());
            }
        }
        for (name, bytes) in crate::script::fallbacks() {
            fonts.font_data.insert(name.clone(), egui::FontData::from_static(bytes).into());
            fonts.families.entry(FontFamily::Proportional).or_default().push(name);
        }
        // Preserve egui's built-in fallbacks, including emoji, in every family.
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        if let Some(bytes) = semibold {
            fonts.font_data.insert("UI Semibold".into(), egui::FontData::from_owned(bytes).into());
            fallback.insert(0, "UI Semibold".into());
        }
        // The faces of the moving lyrics (assets/fonts), with the usual ones for other scripts.
        for (face, bytes) in [("heavy", &include_bytes!("../assets/fonts/ArchivoBlack-Regular.ttf")[..]), ("poster", include_bytes!("../assets/fonts/Anton-Regular.ttf")), ("serif", include_bytes!("../assets/fonts/InstrumentSerif-Italic.ttf")),
            ("slab", include_bytes!("../assets/fonts/AlfaSlabOne-Regular.ttf")), ("bubble", include_bytes!("../assets/fonts/TitanOne-Regular.ttf")), ("groovy", include_bytes!("../assets/fonts/Shrikhand-Regular.ttf")),
            ("brush", include_bytes!("../assets/fonts/CaveatBrush-Regular.ttf")), ("future", include_bytes!("../assets/fonts/Unbounded-ExtraBold.ttf")), ("gothic", include_bytes!("../assets/fonts/PirataOne-Regular.ttf"))] {
            fonts.font_data.insert(face.into(), egui::FontData::from_static(bytes).into());
            fonts.families.insert(FontFamily::Name(face.into()), std::iter::once(face.to_owned()).chain(fallback.iter().cloned()).collect());
        }
        fonts.families.insert(strong(), fallback);
    }
    let clean: &'static [u8] = include_bytes!("../assets/fonts/Figtree-Bold.ttf");
    let behind = fonts.families[&strong()].clone();
    for (name, bytes, family) in [("Look", own[0], FontFamily::Proportional), ("Look Semibold", own[1], strong()), ("Clean", clean, lyric())] {
        fonts.font_data.insert(name.into(), egui::FontData::from_static(bytes).into());
        if family == lyric() { fonts.families.insert(family.clone(), behind.clone()); }
        fonts.families.entry(family).or_default().insert(0, name.into());
    }
    fonts.font_data.insert("Signs".into(), egui::FontData::from_static(include_bytes!("../assets/fonts/PhosphorSigns.ttf")).into());
    fonts.families.entry(FontFamily::Name(crate::signs::FAMILY.into())).or_default().insert(0, "Signs".into());
    ctx.set_fonts(fonts);
}

/// Global egui style: dialogs, menus, inputs and scroll bars share the same tokens as painted controls.
pub fn apply_style(ctx: &egui::Context, live: bool) {
    // egui would otherwise go over to its own light style on a computer set to light mode.
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(color::TEXT);
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = color::RAISED;
    v.window_stroke = egui::Stroke::new(1_f32, color::STROKE_STRONG);
    v.window_corner_radius = egui::CornerRadius::same(radius::XL as u8);
    v.window_shadow = egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(110) };
    v.popup_shadow = egui::Shadow { offset: [0, 8], blur: 20, spread: 0, color: Color32::from_black_alpha(100) };
    v.menu_corner_radius = egui::CornerRadius::same(radius::L as u8);
    // The sign in place of a cover that cannot be loaded.
    v.error_fg_color = Color32::from_rgb(96, 96, 104);
    v.extreme_bg_color = color::FIELD;
    v.text_edit_bg_color = Some(color::WELL);
    v.faint_bg_color = color::SURFACE;
    v.code_bg_color = color::SURFACE;
    v.hyperlink_color = color::FOCUS;
    v.selection.bg_fill = Color32::from_rgb(52, 74, 112);
    v.selection.stroke = egui::Stroke::new(FOCUS_WIDTH, color::FOCUS);
    v.text_cursor.stroke = egui::Stroke::new(2_f32, color::TEXT);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.striped = false;
    // What can't be used has colours of its own; fading it as well would leave it unreadable.
    v.disabled_alpha = 1.;
    v.indent_has_left_vline = false;
    v.widgets.noninteractive.bg_fill = color::RAISED;
    v.widgets.noninteractive.weak_bg_fill = color::RAISED;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1_f32, color::STROKE);
    v.widgets.noninteractive.fg_stroke.color = color::TEXT;
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(radius::M as u8);
    for (w, fill, fg, stroke) in [
        (&mut v.widgets.inactive, color::SURFACE_STRONG, color::TEXT, Color32::from_white_alpha(40)),
        (&mut v.widgets.hovered, state::HOVER, color::TEXT, color::TEXT_2),
        (&mut v.widgets.active, state::PRESSED, color::TEXT, color::TEXT),
        (&mut v.widgets.open, state::SELECTED, color::TEXT, color::TEXT_2),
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
        dormant_handle_opacity: 0.12,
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
        let red = accent_from([0.5, 0.05, 0.05]);
        assert!(red.r() > 240 && red.g() < 180);
        let grey = accent_from([0.3, 0.3, 0.31]);
        assert_eq!(grey.r(), grey.g());
        let dark_blue = accent_from([0.02, 0.05, 0.3]);
        assert!(dark_blue.b() > 240 && dark_blue.r() < 200, "dark artwork still yields a bright accent");
    }
    #[test]
    fn lyrics_take_the_covers_colours_and_stay_readable() {
        // The brightest backdrop behind them has a luminance of 0.03.
        let on = |c: Color32| (luminance(c) + 0.05) / 0.08;
        let covers = [[0.8, 0.05, 0.1], [0.05, 0.1, 0.8], [0.1, 0.7, 0.2], [0.9, 0.6, 0.1], [0.4, 0.1, 0.7], [0.3, 0.31, 0.3]];
        let all: Vec<Paints> = covers.iter().map(|c| paints(*c, *c)).collect();
        for p in &all {
            assert!(on(p.first) >= 3. && on(p.rest) >= 3. && on(p.sung) >= 5.5 && on(p.text) >= 8., "{p:?}");
        }
        let strong = |c: Color32| { let [r, g, b, _] = c.to_array(); r.max(g).max(b) - r.min(g).min(b) };
        assert!(all[..5].iter().all(|p| strong(p.first) > 110 && strong(p.sung) > 70), "{all:?}");
        assert!(strong(all[5].first) < 8);
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }
    /// `top` drawn over `under` with premultiplied alpha.
    fn over(top: Color32, under: Color32) -> Color32 {
        let a = top.a() as f32 / 255.;
        let ch = |t: u8, u: u8| (t as f32 + u as f32 * (1. - a)).round().min(255.) as u8;
        Color32::from_rgb(ch(top.r(), under.r()), ch(top.g(), under.g()), ch(top.b(), under.b()))
    }
    #[test]
    fn glass_cards_keep_text_readable() {
        // The brightest glass pane measured on renders is about sRGB 52; cards smoke it slightly.
        let pane = Color32::from_rgb(52, 52, 56);
        let card = over(color::GLASS_CARD, pane);
        assert!(contrast(color::TEXT_3, card) >= 4.5, "tertiary text on a glass card: {}", contrast(color::TEXT_3, card));
        assert!(contrast(color::TEXT_2, card) >= 4.5);
    }
    #[test]
    fn typed_text_and_hints_are_readable_in_every_field() {
        for (under, hint) in [(Color32::from_rgb(52, 52, 56), color::TEXT_2), (color::RAISED, color::TEXT_3), (color::CANVAS, color::TEXT_2)] {
            let field = over(color::WELL, under);
            assert!(contrast(color::TEXT, field) >= 7. && contrast(hint, field) >= 4.5, "{field:?}: {} and {}", contrast(color::TEXT, field), contrast(hint, field));
        }
    }
    #[test]
    fn surfaces_are_opaque() {
        for c in [color::CANVAS, color::CHROME, color::RAISED, color::FIELD, color::SURFACE, color::SURFACE_STRONG, color::STROKE, color::STROKE_STRONG, color::CONTROL, color::SKELETON, color::FOCUS, state::HOVER, state::PRESSED, state::SELECTED] {
            assert_eq!(c.a(), 255, "{c:?} must be opaque");
        }
    }
    #[test]
    fn text_and_controls_meet_wcag_aa_on_every_surface() {
        for bg in [color::CANVAS, color::CHROME, color::RAISED, color::FIELD, state::HOVER, state::SELECTED] {
            assert!(contrast(color::TEXT, bg) >= 7., "text on {bg:?}");
            assert!(contrast(color::TEXT_2, bg) >= 4.5, "secondary text on {bg:?}");
            assert!(contrast(color::TEXT_3, bg) >= 4.5, "tertiary text on {bg:?}");
            assert!(contrast(color::DANGER, bg) >= 4.5, "danger on {bg:?}");
            assert!(contrast(color::FOCUS, bg) >= 3., "focus ring on {bg:?}");
            assert!(contrast(color::CONTROL, bg) >= 3., "control outline on {bg:?}");
        }
        assert!(contrast(color::ON_PRIMARY, color::PRIMARY) >= 7.);
    }
    #[test]
    fn full_screen_stage_keeps_text_legible_for_any_artwork() {
        for rgb in [[1., 1., 1.], [1., 0.9, 0.1], [0.1, 1., 0.3], [0.9, 0.1, 0.1], [0.2, 0.3, 1.], [0.5, 0.5, 0.5]] {
            let stage = stage_from(rgb);
            assert_eq!(stage.a(), 255);
            assert!(contrast(color::TEXT, stage) >= 10., "{rgb:?}");
            assert!(contrast(color::TEXT_2, stage) >= 6., "{rgb:?}");
            assert!(contrast(accent_from(rgb), stage) >= 4.5, "accent on stage {rgb:?}");
        }
    }
}
