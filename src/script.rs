//! Text in any language. The interface's own fonts cover Latin, Greek and Cyrillic letters; the
//! rest is shaped here, with the fonts that Windows has for it: letters that join, marks above
//! and below them, and lines that run from right to left.
//!
//! `Laid` is a text that has been laid out in either way, letter by letter, so that lyrics can
//! light up, stretch and move the same in every language.
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Shape, TextureHandle, TextureId, Vec2};
use std::{borrow::Cow, sync::Arc};

/// One letter's picture, or that of a few that are drawn as one.
#[derive(Clone)]
pub struct Quad {
    pub rect: Rect,
    uv: Rect,
    texture: TextureId,
    /// A picture with its own colours, such as an emoji.
    painted: bool,
    /// How many letters of the text come before its left and before its right edge.
    pub left: f32,
    pub right: f32,
}
#[cfg(test)]
impl Quad { pub fn blank() -> Self { Self { rect: Rect::ZERO, uv: Rect::ZERO, texture: TextureId::default(), painted: false, left: 0., right: 1. } } }
/// The room a letter takes in its row, with spaces, from left to right.
#[derive(Clone, Copy)]
pub struct Cell { pub letter: usize, pub from: f32, pub to: f32 }
#[derive(Clone)]
pub struct Row { pub rect: Rect, pub quads: Vec<Quad>, pub cells: Vec<Cell>, pub rtl: bool }

impl Row {
    /// Lets each picture reach half a pixel into the empty margin around it, so that its edges fade out
    /// when it is enlarged instead of being cut off. Parts of a word that meet stay as they are.
    pub fn soften(&mut self, ctx: &egui::Context, joined: bool) {
        let [w, h] = ctx.fonts(|f| f.font_image_size());
        let (first, last) = self.quads.iter().fold((f32::MAX, f32::MIN), |(l, r), q| (l.min(q.rect.left()), r.max(q.rect.right())));
        for q in &mut self.quads {
            let page = if q.texture == TextureId::default() { Vec2::new(w as f32, h as f32) } else { Vec2::splat(PAGE as f32) };
            if q.uv.width() <= 0. || q.uv.height() <= 0. { continue; }
            let more = Vec2::splat(0.5) / page;
            let real = more * q.rect.size() / q.uv.size();
            let (left, right) = (!joined || q.rect.left() <= first, !joined || q.rect.right() >= last);
            if left { q.rect.min.x -= real.x; q.uv.min.x -= more.x; }
            if right { q.rect.max.x += real.x; q.uv.max.x += more.x; }
            q.rect.min.y -= real.y; q.uv.min.y -= more.y;
            q.rect.max.y += real.y; q.uv.max.y += more.y;
        }
    }
}
/// Side of a texture page for shaped text, in pixels.
const PAGE: usize = 1024;

/// A text shaped here, with the textures its letters are in.
pub struct Shaped { rows: Vec<Row>, size: Vec2, joined: bool, wide: bool, baseline: f32, _pages: Vec<TextureHandle> }

#[derive(Clone)]
enum Kind { Ui(Arc<egui::Galley>), Shaped(Arc<Shaped>) }
#[derive(Clone)]
pub struct Laid(Kind);

/// Whether text has letters that need shaping, or that the interface's fonts lack.
pub fn needs(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x0590..=0x1DBF | 0x2C80..=0x2CFF | 0x2D00..=0x2DFF | 0x2E80..=0xDFFF | 0xF900..=0xFDFF | 0xFE70..=0xFEFE | 0xFF00..=0xFFEF | 0x16A00..=0x18FFF | 0x1B000..=0x1B2FF | 0x1E900..=0x1EEFF | 0x20000..=0x3FFFF))
}
/// Writing whose letters each stand in a square of their own.
fn square(c: char) -> bool { matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0xD7FF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x1B000..=0x1B2FF | 0x20000..=0x3FFFF) }
/// Writing whose letters change with their neighbours, so that a word only moves as a whole.
fn joined(c: char) -> bool { matches!(c as u32, 0x0600..=0x07FF | 0x0840..=0x0DFF | 0x0F00..=0x109F | 0x1780..=0x18AF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE) }

impl Laid {
    /// Lays out `text` in rows of at most `width`.
    pub fn new(painter: &egui::Painter, text: &str, font: &egui::FontId, width: f32) -> Self {
        #[cfg(feature = "desktop")]
        if needs(text) {
            let bold = font.family != egui::FontFamily::Proportional;
            if let Some(shaped) = shaper::lay(painter.ctx(), text, font.size, bold, width, false) { return Self(Kind::Shaped(shaped)); }
        }
        Self(Kind::Ui(painter.layout(text.to_owned(), font.clone(), Color32::WHITE, width)))
    }
    /// The light around a text: its letters where `new` puts them, each as a blurred picture that
    /// reaches past its edges.
    pub fn light(painter: &egui::Painter, text: &str, font: &egui::FontId, width: f32) -> Vec<Row> {
        #[cfg(feature = "desktop")]
        {
            if needs(text) {
                let bold = font.family != egui::FontFamily::Proportional;
                if let Some(shaped) = shaper::lay(painter.ctx(), text, font.size, bold, width, true) { return shaped.rows.clone(); }
            }
            let galley = painter.layout(text.to_owned(), font.clone(), Color32::WHITE, width);
            let mut rows = Self(Kind::Ui(galley.clone())).rows(painter.ctx()).into_owned();
            shaper::special(painter.ctx(), &galley, font, &mut rows, false);
            rows
        }
        #[cfg(not(feature = "desktop"))]
        Self::new(painter, text, font, width).rows(painter.ctx()).into_owned()
    }
    /// Only the outline of a text's letters, for writing the interface's own fonts have.
    pub fn rim(painter: &egui::Painter, text: &str, font: &egui::FontId) -> Vec<Row> {
        let galley = painter.layout(text.to_owned(), font.clone(), Color32::WHITE, f32::INFINITY);
        #[cfg_attr(not(feature = "desktop"), allow(unused_mut))]
        let mut rows = Self(Kind::Ui(galley.clone())).rows(painter.ctx()).into_owned();
        #[cfg(feature = "desktop")]
        shaper::special(painter.ctx(), &galley, font, &mut rows, true);
        rows
    }
    pub fn size(&self) -> Vec2 { match &self.0 { Kind::Ui(g) => g.size(), Kind::Shaped(s) => s.size } }
    pub fn joined(&self) -> bool { matches!(&self.0, Kind::Shaped(s) if s.joined) }
    /// Reads from right to left.
    pub fn rtl(&self) -> bool { matches!(&self.0, Kind::Shaped(s) if s.rows.first().is_some_and(|r| r.rtl)) }
    /// The height a word stands out with: from the top of a capital, or of what comes closest to
    /// one, to the line it stands on. `None` for the interface's own fonts, which can tell.
    pub fn stands(&self, size: f32) -> Option<(f32, f32)> {
        match &self.0 { Kind::Ui(_) => None, Kind::Shaped(s) => Some(if s.wide { (s.baseline - size * 0.80, s.baseline + size * 0.06) } else if s.joined { (s.baseline - size * 0.84, s.baseline + size * 0.14) } else { (s.baseline - size * 0.68, s.baseline) }) }
    }
    /// The letters, row by row.
    pub fn rows(&self, ctx: &egui::Context) -> Cow<'_, [Row]> {
        let galley = match &self.0 { Kind::Shaped(s) => return Cow::Borrowed(&s.rows), Kind::Ui(galley) => galley };
        let [w, h] = ctx.fonts(|f| f.font_image_size());
        let uv = |at: [u16; 2]| Pos2::new(at[0] as f32 / w as f32, at[1] as f32 / h as f32);
        let mut letter = 0;
        Cow::Owned(galley.rows.iter().map(|row| {
            let by = row.pos.to_vec2();
            let mut out = Row { rect: row.rect(), quads: Vec::with_capacity(row.glyphs.len()), cells: Vec::with_capacity(row.glyphs.len()), rtl: false };
            for g in &row.glyphs {
                out.cells.push(Cell { letter, from: g.pos.x + by.x, to: g.pos.x + g.advance_width + by.x });
                if !g.uv_rect.is_nothing() {
                    out.quads.push(Quad {
                        rect: Rect::from_min_size(g.pos + g.uv_rect.offset + by, g.uv_rect.size), uv: Rect::from_min_max(uv(g.uv_rect.min), uv(g.uv_rect.max)),
                        texture: TextureId::default(), painted: false, left: letter as f32, right: letter as f32 + 1.,
                    });
                }
                letter += 1;
            }
            if row.ends_with_newline { letter += 1; }
            out
        }).collect())
    }
}

/// How much wider some letters are drawn than they are: 1 for a letter that isn't stretched.
/// Letters past the end aren't.
pub type Widths = [f32];
/// Where stretched letters put what was at `x`, in a row that may grow by `room` at most.
pub fn stretched(row: &Row, widths: &Widths, room: f32) -> impl Fn(f32) -> f32 + use<> {
    let extra = |c: &Cell| (widths.get(c.letter).copied().unwrap_or(1.) - 1.).max(0.) * (c.to - c.from);
    let all: f32 = row.cells.iter().map(&extra).sum();
    let share = if all > 0. && all > room { room.max(0.) / all } else { 1. };
    let parts: Vec<(f32, f32, f32)> = if all > 0. { row.cells.iter().filter(|c| extra(c) > 0.).map(|c| (c.from, c.to, extra(c) * share)).collect() } else { Vec::new() };
    // A row that reads from the right grows to the left.
    let back = if row.rtl { all * share } else { 0. };
    move |x| x - back + parts.iter().map(|&(from, to, more)| more * ((x - from) / (to - from).max(0.01)).clamp(0., 1.)).sum::<f32>()
}

/// Pictures of letters on their way to the screen, one mesh for each texture they are in.
#[derive(Default)]
pub struct Ink(Vec<Mesh>);
impl Ink {
    /// Adds a letter with its corners at `at` (left top, right top, left bottom, right bottom) and
    /// one colour for each side.
    pub fn letter(&mut self, quad: &Quad, at: [Pos2; 4], left: Color32, right: Color32) {
        if left == Color32::TRANSPARENT && right == Color32::TRANSPARENT { return; }
        self.corners(quad, at, [left, right, left, right]);
    }
    /// `letter`, with a colour for each corner.
    pub fn corners(&mut self, quad: &Quad, at: [Pos2; 4], tints: [Color32; 4]) {
        let mesh = match self.0.iter().position(|m| m.texture_id == quad.texture) { Some(i) => &mut self.0[i], None => { self.0.push(Mesh::with_texture(quad.texture)); self.0.last_mut().unwrap() } };
        let from = mesh.vertices.len() as u32;
        mesh.indices.extend([0, 1, 2, 2, 1, 3].map(|i| from + i));
        let tone = |c: Color32| if quad.painted { Color32::from_white_alpha(c.a()) } else { c };
        let uv = [quad.uv.left_top(), quad.uv.right_top(), quad.uv.left_bottom(), quad.uv.right_bottom()];
        for (i, (pos, uv)) in at.into_iter().zip(uv).enumerate() { mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: tone(tints[i]) }); }
    }
    pub fn paint(self, painter: &egui::Painter) { for mesh in self.0 { painter.add(Shape::mesh(mesh)); } }
}

/// Letters that are sung hard: the force on each, and how much taller it makes them.
#[derive(Clone, Copy)]
pub struct Swell<'a> { pub forces: &'a [f32], pub most: f32 }
/// `widths`, with room for letters that are sung hard.
pub fn opened(widths: &Widths, forces: &[f32], most: f32) -> Vec<f32> {
    if forces.is_empty() { return widths.to_vec(); }
    (0..widths.len().max(forces.len())).map(|i| widths.get(i).copied().unwrap_or(1.) + forces.get(i).map_or(0., |f| f.max(0.) * most)).collect()
}
/// Paints a text at `at`. `tint` gives the colour at a place in the text, as the number of
/// letters before it; `widths` stretches letters, as far as `room` allows.
pub fn paint(painter: &egui::Painter, laid: &Laid, at: Pos2, widths: &Widths, room: f32, tint: impl Fn(f32) -> Color32) { paint_swollen(painter, laid, at, widths, room, Swell { forces: &[], most: 0. }, tint) }
/// `paint`, with some letters larger. They stand on their line and push their neighbours aside.
pub fn paint_swollen(painter: &egui::Painter, laid: &Laid, at: Pos2, widths: &Widths, room: f32, swell: Swell, tint: impl Fn(f32) -> Color32) {
    paint_rows(painter, &laid.rows(painter.ctx()), at, widths, room, swell, tint)
}
pub fn paint_rows(painter: &egui::Painter, rows: &[Row], at: Pos2, widths: &Widths, room: f32, swell: Swell, tint: impl Fn(f32) -> Color32) {
    let mut ink = Ink::default();
    let widths = opened(widths, swell.forces, swell.most * 0.7);
    for row in rows {
        let to = stretched(row, &widths, room - row.rect.width());
        let foot = row.rect.top() + row.rect.height() * 0.74;
        for q in &row.quads {
            let put = |x: f32, y: f32, letter: f32| at + Vec2::new(to(x), foot + (y - foot) * (1. + swell.most * crate::stress::at(swell.forces, letter)));
            let r = q.rect;
            ink.letter(q, [put(r.left(), r.top(), q.left), put(r.right(), r.top(), q.right), put(r.left(), r.bottom(), q.left), put(r.right(), r.bottom(), q.right)], tint(q.left), tint(q.right));
        }
    }
    ink.paint(painter);
}

/// A label that can show every script.
pub fn label(ui: &mut egui::Ui, text: &str, font: &egui::FontId, color: Color32, sense: egui::Sense) -> egui::Response {
    let laid = Laid::new(ui.painter(), text, font, ui.available_width());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), laid.size().y), sense);
    let x = if laid.rtl() { rect.right() - laid.size().x } else { rect.left() };
    paint(ui.painter(), &laid, Pos2::new(x, rect.top()), &[], 0., |_| color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    response
}
/// One line, cut short with "…" past `max` and anchored at `pos`. `None` when the interface's
/// own fonts can show it.
#[cfg(feature = "desktop")]
pub fn line(painter: &egui::Painter, pos: Pos2, align: egui::Align2, text: &str, font: &egui::FontId, color: Color32, max: f32) -> Option<Rect> {
    if !needs(text) { return None; }
    let whole = Laid::new(painter, text, font, f32::INFINITY);
    let mut laid = whole.clone();
    if whole.size().x > max {
        // As many letters as fit beside the dots; their widths are known from the whole line.
        let letters: Vec<char> = text.chars().collect();
        let mut wide = vec![0f32; letters.len() + 1];
        for row in whole.rows(painter.ctx()).iter() { for c in &row.cells { wide[c.letter.min(letters.len())] += c.to - c.from; } }
        let (mut run, mut fits) = (font.size, 0);
        for w in &wide { run += w; if run > max { break; } fits += 1; }
        let cut: String = letters[..fits.min(letters.len())].iter().collect::<String>().trim_end().to_owned() + "…";
        laid = Laid::new(painter, &cut, font, f32::INFINITY);
    }
    let rect = align.anchor_size(pos, laid.size());
    paint(painter, &laid, rect.min, &[], 0., |_| color);
    Some(rect)
}
#[cfg(not(feature = "desktop"))]
pub fn line(_: &egui::Painter, _: Pos2, _: egui::Align2, _: &str, _: &egui::FontId, _: Color32, _: f32) -> Option<Rect> { None }

/// Fonts for the letters the interface's own lack, for its fallback list. They are read from
/// where they are as needed, not loaded.
#[cfg(feature = "desktop")]
pub fn fallbacks() -> Vec<(String, &'static [u8])> {
    static FONTS: std::sync::OnceLock<Vec<(String, &'static [u8])>> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        let first = |names: &[&str]| names.iter().map(|n| shaper::dir().join(n)).find_map(|path| {
            let file = std::fs::File::open(&path).ok()?;
            // Fonts of the system, which nothing cuts short while they are in use.
            let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
            Some((path.file_name()?.to_string_lossy().into_owned(), &**Box::leak(Box::new(map))))
        });
        [&["YuGothM.ttc", "msgothic.ttc", "opentype/ipafont-gothic/ipag.ttf"][..], &["msyh.ttc", "simsun.ttc", "truetype/droid/DroidSansFallbackFull.ttf"], &["malgun.ttf"], &["Nirmala.ttc", "Nirmala.ttf"], &["LeelawUI.ttf", "truetype/tlwg/Loma.ttf"], &["ebrima.ttf"], &["mmrtext.ttf"]]
            .into_iter().filter_map(first).collect()
    }).clone()
}

#[cfg(feature = "desktop")]
pub use shaper::{print, stamps, warm, Letters};

#[cfg(feature = "desktop")]
mod shaper {
    use super::{joined, square, PAGE, Cell, Quad, Row, Shaped};
    use cosmic_text::{Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight, Wrap};
    use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
    use std::{collections::HashMap, path::PathBuf, sync::{Arc, Mutex}};

    /// What Windows has for the world's scripts.
    const FILES: [&str; 27] = [
        "segoeui.ttf", "segoeuib.ttf", "seguisb.ttf", "Nirmala.ttc", "Nirmala.ttf", "NirmalaB.ttf", "msyh.ttc", "msyhbd.ttc", "simsun.ttc", "simsunb.ttf", "msjh.ttc", "msjhbd.ttc",
        "YuGothM.ttc", "YuGothB.ttc", "msgothic.ttc", "malgun.ttf", "malgunbd.ttf", "LeelawUI.ttf", "LeelaUIb.ttf", "ebrima.ttf", "ebrimabd.ttf", "mmrtext.ttf", "mmrtextb.ttf",
        "himalaya.ttf", "seguisym.ttf", "gadugi.ttf", "seguiemj.ttf",
    ];
    pub fn dir() -> PathBuf {
        if cfg!(windows) { std::env::var_os("WINDIR").map_or_else(|| "C:/Windows".into(), PathBuf::from).join("Fonts") } else { "/usr/share/fonts".into() }
    }
    /// Pages in use before starting afresh: 16 MB of graphics memory.
    const PAGES: usize = 4;

    /// Light is made from letters of this size, in pixels, however large it is shown: it has no
    /// edges to lose. Other pictures are never of this size, see `build`.
    const SOFT: f32 = 32.;
    /// How far light reaches past a letter, in the same pixels.
    const REACH: usize = 12;

    #[derive(Clone, Copy)]
    struct Glyph { page: usize, uv: Rect, offset: Vec2, size: Vec2, painted: bool }
    struct Fonts { system: FontSystem, swash: SwashCache }
    #[derive(Default)]
    struct Atlas {
        pages: Vec<TextureHandle>,
        /// The next free place on the last page, and the height of the shelf it is on.
        at: [usize; 3],
        glyphs: HashMap<CacheKey, Option<Glyph>>,
        /// Whole words of writing whose letters join, with where each stands from its start.
        words: HashMap<Vec<(CacheKey, i32, i32)>, Option<Glyph>>,
        laid: HashMap<(String, u32, u32, bool, bool), (Arc<Shaped>, u64)>,
        /// The light of letters of the interface's own fonts, and those fonts, to draw them with.
        lights: HashMap<(egui::FontFamily, char, bool), Option<Glyph>>,
        own: Option<egui::epaint::text::Fonts>,
        scale: f32,
        turn: u64,
    }
    static FONTS: Mutex<Option<Fonts>> = Mutex::new(None);
    static ATLAS: Mutex<Option<Atlas>> = Mutex::new(None);
    /// The letters of another egui context: textures belong to the one they were made for, so
    /// its own are put in place while it draws, and taken out again after.
    #[derive(Default)]
    pub struct Letters(Option<Atlas>);
    impl Letters { pub fn swap(&mut self) { std::mem::swap(&mut self.0, &mut ATLAS.lock().unwrap_or_else(|e| e.into_inner())); } }

    fn fonts<R>(use_them: impl FnOnce(&mut Fonts) -> R) -> R {
        let mut fonts = FONTS.lock().unwrap_or_else(|e| e.into_inner());
        use_them(fonts.get_or_insert_with(|| {
            let mut db = cosmic_text::fontdb::Database::new();
            if cfg!(windows) { for file in FILES { let _ = db.load_font_file(dir().join(file)); } } else { db.load_fonts_dir(dir()); }
            let system = FontSystem::new_with_locale_and_db("en-US".into(), db);
            Fonts { system, swash: SwashCache::new() }
        }))
    }
    /// Opens the fonts, off the UI thread, when lyrics are going to need them.
    pub fn warm(text: &str) {
        if !super::needs(text) { return; }
        fonts(|f| { shape(f, text, 48., true, f32::INFINITY); });
    }

    /// A text as pictures of its letters, in the middle of rows of at most `width`, and its size. For what is
    /// drawn without the interface.
    pub fn stamps(text: &str, size: f32, width: f32) -> (Vec<crate::overlay::Stamp>, [f32; 2]) {
        static OWN: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        fonts(|f| {
            OWN.get_or_init(|| f.system.db_mut().load_font_data(include_bytes!("../assets/fonts/Figtree-Bold.ttf").to_vec()));
            let plain = !super::needs(text);
            let mut buffer = if plain {
                let mut b = Buffer::new(&mut f.system, Metrics::new(size, size * 1.3));
                b.set_wrap(Wrap::WordOrGlyph);
                b.set_size(Some(width), None);
                b.set_text(text, &Attrs::new().weight(Weight::BOLD).family(Family::Name("Figtree")), Shaping::Advanced, None);
                b.shape_until_scroll(&mut f.system, false);
                b
            } else { shape(f, text, size, true, width) };
            let wide = buffer.layout_runs().map(|r| r.line_w).fold(0., f32::max);
            for line in &mut buffer.lines { line.set_align(None); }
            let (mut out, mut tall) = (Vec::new(), 0f32);
            let runs: Vec<_> = buffer.layout_runs().map(|r| (r.line_y, r.line_top + r.line_height, (wide - r.line_w) * 0.5, r.glyphs.to_vec())).collect();
            for (y, foot, x, glyphs) in runs {
                tall = tall.max(foot);
                for g in glyphs {
                    let at = g.physical((x, y), 1.);
                    let Some(image) = f.swash.get_image_uncached(&mut f.system, at.cache_key) else { continue };
                    if image.placement.width == 0 { continue; }
                    let painted = image.content != SwashContent::Mask;
                    out.push(crate::overlay::Stamp { letter: text.get(..g.start).map_or(0, |t| t.chars().count()), at: [at.x + image.placement.left, at.y - image.placement.top], size: [image.placement.width as usize, image.placement.height as usize], cover: image.data, painted });
                }
            }
            (out, [wide, tall])
        })
    }

    /// A line of poster type as one picture of its ink, cut close around it. Writing that the
    /// poster's letters don't cover comes in its own bold ones.
    pub fn print(text: &str, size: f32) -> ([usize; 2], Vec<u8>) {
        static OWN: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        fonts(|f| {
            OWN.get_or_init(|| f.system.db_mut().load_font_data(include_bytes!("../assets/fonts/Anton-Regular.ttf").to_vec()));
            // Cyrillic, Greek and the like aren't in Anton either.
            let other = text.chars().any(|c| c.is_alphabetic() && !matches!(c as u32, 0..=0x24f | 0x1e00..=0x1eff));
            let buffer = if other || super::needs(text) { shape(f, text, size, true, f32::INFINITY) } else {
                let mut b = Buffer::new(&mut f.system, Metrics::new(size, size * 1.3));
                b.set_wrap(Wrap::None);
                b.set_text(text, &Attrs::new().family(Family::Name("Anton")), Shaping::Advanced, None);
                b.shape_until_scroll(&mut f.system, false);
                b
            };
            let glyphs: Vec<_> = buffer.layout_runs().flat_map(|r| r.glyphs.iter().map(|g| g.physical((0., r.line_y), 1.)).collect::<Vec<_>>()).collect();
            let images: Vec<_> = glyphs.into_iter().filter_map(|g| {
                let image = f.swash.get_image_uncached(&mut f.system, g.cache_key)?;
                (image.placement.width > 0).then(|| (g.x + image.placement.left, g.y - image.placement.top, image))
            }).collect();
            let (left, top) = (images.iter().map(|i| i.0).min().unwrap_or(0), images.iter().map(|i| i.1).min().unwrap_or(0));
            let wide = images.iter().map(|(x, _, i)| x - left + i.placement.width as i32).max().unwrap_or(0) as usize;
            let tall = images.iter().map(|(_, y, i)| y - top + i.placement.height as i32).max().unwrap_or(0) as usize;
            let mut ink = vec![0u8; wide * tall];
            for (x, y, image) in images {
                let (w, step) = (image.placement.width as usize, if image.content == SwashContent::Mask { 1 } else { 4 });
                for (row, line) in image.data.chunks_exact(w * step).enumerate() {
                    let at = ((y - top) as usize + row) * wide + (x - left) as usize;
                    for (to, from) in ink[at..at + w].iter_mut().zip(line.chunks_exact(step)) { *to = (*to).max(from[step - 1]); }
                }
            }
            ([wide, tall], ink)
        })
    }

    /// The font for a text, by the script most telling of its language.
    fn family(text: &str) -> &'static [&'static str] {
        let has = |low: u32, high: u32| text.chars().any(|c| (low..=high).contains(&(c as u32)));
        if has(0x3040, 0x30FF) { &["Yu Gothic", "MS Gothic", "IPAGothic"] }
        else if has(0xAC00, 0xD7AF) || has(0x1100, 0x11FF) { &["Malgun Gothic", "Unifont"] }
        else if has(0x3100, 0x312F) { &["Microsoft JhengHei", "Droid Sans Fallback"] }
        else if has(0x4E00, 0x9FFF) || has(0x3400, 0x4DBF) { &["Microsoft YaHei", "SimSun", "Droid Sans Fallback"] }
        else if has(0x0900, 0x0DFF) { &["Nirmala UI", "FreeSans"] }
        else if has(0x0E00, 0x0EFF) || has(0x1780, 0x17FF) { &["Leelawadee UI", "Loma"] }
        else if has(0x1000, 0x109F) { &["Myanmar Text"] }
        else if has(0x0F00, 0x0FFF) { &["Microsoft Himalaya"] }
        else if has(0x1200, 0x139F) { &["Ebrima"] }
        else { &["Segoe UI", "DejaVu Sans"] }
    }
    fn shape(fonts: &mut Fonts, text: &str, size: f32, bold: bool, width: f32) -> Buffer {
        let family = family(text).iter().copied().find(|name| fonts.system.db().faces().any(|f| f.families.iter().any(|(n, _)| n == name)));
        let attrs = Attrs::new().weight(if bold { Weight::BOLD } else { Weight::NORMAL }).family(family.map_or(Family::SansSerif, Family::Name));
        let mut buffer = Buffer::new(&mut fonts.system, Metrics::new(size, size * 1.36));
        buffer.set_wrap(if width.is_finite() { Wrap::WordOrGlyph } else { Wrap::None });
        buffer.set_size(width.is_finite().then_some(width), None);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut fonts.system, false);
        buffer
    }

    /// Light text on dark looks thin without a little more weight at its edges.
    fn weigh(a: u8) -> Color32 { let a = a as f32 / 255.; Color32::from_white_alpha(((2. * a - a * a) * 255.).round() as u8) }

    /// Blurs a letter. It grows by `REACH` on every side.
    pub(super) fn blur(from: &[u8], [w, h]: [usize; 2]) -> (Vec<u8>, [usize; 2]) {
        let [wide, tall] = [w + 2 * REACH, h + 2 * REACH];
        let mut to = vec![0f32; wide * tall];
        for (y, line) in from.chunks_exact(w.max(1)).enumerate() { for (x, a) in line.iter().enumerate() { to[(y + REACH) * wide + x + REACH] = *a as f32; } }
        // Three even blurs, one after the other, come very close to a round one.
        let r = REACH / 3;
        let mut line = vec![0f32; wide.max(tall)];
        let mut run = |to: &mut [f32], start: usize, step: usize, n: usize| {
            for (i, slot) in line[..n].iter_mut().enumerate() { *slot = to[start + i * step]; }
            for i in 0..n { to[start + i * step] = line[i.saturating_sub(r)..(i + r + 1).min(n)].iter().sum::<f32>() / (2 * r + 1) as f32; }
        };
        for _ in 0..3 {
            for y in 0..tall { run(&mut to, y * wide, 1, wide); }
            for x in 0..wide { run(&mut to, x, wide, tall); }
        }
        // Thin letters give off nearly as much as heavy ones.
        (to.into_iter().map(|a| ((1. - (-2.2 * a / 255.).exp()) * 255.).round() as u8).collect(), [wide, tall])
    }

    /// The size outlines are drawn at.
    const RIM: f32 = 220.;
    /// What is left of a letter when what lies deeper in it than an outline's width is taken out.
    pub(super) fn outline(from: &[u8], [w, h]: [usize; 2]) -> Vec<u8> {
        const WIDE: i32 = 5;
        let around: Vec<(i32, i32)> = (-WIDE..=WIDE).flat_map(|y| (-WIDE..=WIDE).map(move |x| (x, y))).filter(|(x, y)| (WIDE * WIDE - 2 * WIDE..=WIDE * WIDE + 1).contains(&(x * x + y * y))).collect();
        let at = |x: i32, y: i32| if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { 0 } else { from[y as usize * w + x as usize] };
        (0..h as i32).flat_map(|y| (0..w as i32).map(move |x| (x, y))).map(|(x, y)| {
            let own = at(x, y);
            if own == 0 { return 0; }
            own - around.iter().map(|(dx, dy)| at(x + dx, y + dy)).min().unwrap_or(0).min(own)
        }).collect()
    }

    impl Atlas {
        /// `keep`, for the light of a letter.
        fn keep_light(&mut self, ctx: &egui::Context, size: [usize; 2], alpha: &[u8], offset: Vec2) -> Option<Glyph> {
            if size[0] == 0 || size[1] == 0 || alpha.len() != size[0] * size[1] { return None; }
            let (soft, size) = blur(alpha, size);
            self.keep(ctx, size, soft.into_iter().map(Color32::from_white_alpha).collect(), offset - Vec2::splat(REACH as f32), false)
        }
        /// The light, or the outline, of a letter of the interface's own fonts.
        fn special(&mut self, ctx: &egui::Context, family: &egui::FontFamily, letter: char, rim: bool) -> Option<Glyph> {
            let key = (family.clone(), letter, rim);
            if let Some(known) = self.lights.get(&key) { return *known; }
            let fonts = self.own.get_or_insert_with(|| egui::epaint::text::Fonts::new(1024, egui::epaint::AlphaFromCoverage::Linear, ctx.fonts(|f| f.definitions().clone())));
            let galley = fonts.with_pixels_per_point(1.).layout_no_wrap(letter.to_string(), egui::FontId::new(if rim { RIM } else { SOFT }, family.clone()), Color32::WHITE);
            let image = fonts.image();
            let made = galley.rows.first().and_then(|r| r.glyphs.first()).filter(|g| !g.uv_rect.is_nothing()).and_then(|g| {
                let [from, to] = [g.uv_rect.min, g.uv_rect.max].map(|p| p.map(usize::from));
                let alpha: Vec<u8> = (from[1]..to[1]).flat_map(|y| (from[0]..to[0]).map(move |x| (x, y))).map(|at| image[at].a()).collect();
                let size = [to[0] - from[0], to[1] - from[1]];
                if rim { return self.keep(ctx, size, outline(&alpha, size).into_iter().map(Color32::from_white_alpha).collect(), g.uv_rect.offset, false); }
                self.keep_light(ctx, size, &alpha, g.uv_rect.offset)
            });
            self.lights.insert(key, made);
            made
        }
        /// The picture of a glyph, drawn into a page the first time.
        fn glyph(&mut self, ctx: &egui::Context, fonts: &mut Fonts, key: CacheKey) -> Option<Glyph> {
            if let Some(known) = self.glyphs.get(&key) { return *known; }
            let made = self.draw(ctx, fonts, key);
            self.glyphs.insert(key, made);
            made
        }
        fn draw(&mut self, ctx: &egui::Context, fonts: &mut Fonts, key: CacheKey) -> Option<Glyph> {
            let image = fonts.swash.get_image_uncached(&mut fonts.system, key)?;
            let (w, h) = (image.placement.width as usize, image.placement.height as usize);
            let painted = image.content == SwashContent::Color;
            let offset = Vec2::new(image.placement.left as f32, -image.placement.top as f32);
            if key.font_size_bits == SOFT.to_bits() {
                let alpha: Vec<u8> = if image.content == SwashContent::Mask { image.data } else { image.data.chunks_exact(4).map(|p| p[3]).collect() };
                return self.keep_light(ctx, [w, h], &alpha, offset);
            }
            let pixels: Vec<Color32> = match image.content {
                SwashContent::Mask => image.data.iter().map(|&a| weigh(a)).collect(),
                _ => image.data.chunks_exact(4).map(|p| Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3])).collect(),
            };
            self.keep(ctx, [w, h], pixels, offset, painted)
        }
        /// A word whose letters join, drawn as one picture so that no seams show between them.
        fn word(&mut self, ctx: &egui::Context, fonts: &mut Fonts, parts: Vec<(CacheKey, i32, i32)>) -> Option<Glyph> {
            if let Some(known) = self.words.get(&parts) { return *known; }
            let images: Option<Vec<_>> = parts.iter().map(|&(key, x, y)| Some((fonts.swash.get_image_uncached(&mut fonts.system, key).filter(|i| i.content == SwashContent::Mask)?, x, y))).collect();
            let made = images.and_then(|images| {
                let boxes = || images.iter().filter(|(i, ..)| i.placement.width > 0).map(|(i, x, y)| (x + i.placement.left, y - i.placement.top, x + i.placement.left + i.placement.width as i32, y - i.placement.top + i.placement.height as i32));
                let (l, t, r, b) = boxes().reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
                let (w, h) = ((r - l) as usize, (b - t) as usize);
                if w + 2 > PAGE || h + 2 > PAGE { return None; }
                let mut whole = vec![0u8; w * h];
                for (image, x, y) in &images {
                    let (left, top, wide) = ((x + image.placement.left - l) as usize, (y - image.placement.top - t) as usize, image.placement.width as usize);
                    if wide == 0 { continue; }
                    for (row, line) in image.data.chunks_exact(wide).enumerate() {
                        for (to, from) in whole[(top + row) * w + left..][..wide].iter_mut().zip(line) { *to = (*to).max(*from); }
                    }
                }
                if parts.iter().any(|p| p.0.font_size_bits == SOFT.to_bits()) { return self.keep_light(ctx, [w, h], &whole, Vec2::new(l as f32, t as f32)); }
                self.keep(ctx, [w, h], whole.into_iter().map(weigh).collect(), Vec2::new(l as f32, t as f32), false)
            });
            self.words.insert(parts, made);
            made
        }
        fn keep(&mut self, ctx: &egui::Context, [w, h]: [usize; 2], pixels: Vec<Color32>, offset: Vec2, painted: bool) -> Option<Glyph> {
            if w == 0 || h == 0 || w + 2 > PAGE || h + 2 > PAGE || pixels.len() != w * h { return None; }
            let [x, y, shelf] = &mut self.at;
            if *x + w + 1 > PAGE { *x = 1; *y += *shelf + 1; *shelf = 0; }
            if self.pages.is_empty() || *y + h + 1 > PAGE {
                self.pages.push(ctx.load_texture(format!("script-{}", self.pages.len()), ColorImage::filled([PAGE, PAGE], Color32::TRANSPARENT), TextureOptions::LINEAR));
                (*x, *y, *shelf) = (1, 1, 0);
            }
            let at = [*x, *y];
            *x += w + 1;
            *shelf = (*shelf).max(h);
            self.pages.last_mut()?.set_partial(at, ColorImage::new([w, h], pixels), TextureOptions::LINEAR);
            let uv = |x: usize, y: usize| Pos2::new(x as f32 / PAGE as f32, y as f32 / PAGE as f32);
            Some(Glyph { page: self.pages.len() - 1, uv: Rect::from_min_max(uv(at[0], at[1]), uv(at[0] + w, at[1] + h)), offset, size: Vec2::new(w as f32, h as f32), painted })
        }
    }

    /// The pictures of letters, afresh if those there are were drawn for another scale, or there
    /// are too many. What is still shown keeps its own pages until it is laid out again.
    fn atlas<'a>(kept: &'a mut Option<Atlas>, ctx: &egui::Context) -> &'a mut Atlas {
        let scale = ctx.pixels_per_point();
        if kept.as_ref().is_some_and(|a| a.scale != scale || a.pages.len() > PAGES) { *kept = None; }
        kept.get_or_insert_with(|| Atlas { scale, ..Default::default() })
    }
    /// Puts light, or with `rim` outlines, in the place of the letters in `rows`, which are those
    /// of `galley`.
    pub fn special(ctx: &egui::Context, galley: &egui::Galley, font: &egui::FontId, rows: &mut [Row], rim: bool) {
        let mut kept = ATLAS.lock().unwrap_or_else(|e| e.into_inner());
        let atlas = atlas(&mut kept, ctx);
        let back = font.size / if rim { RIM } else { SOFT };
        for (row, from) in rows.iter_mut().zip(&galley.rows) {
            let mut quads = std::mem::take(&mut row.quads).into_iter();
            for g in from.glyphs.iter().filter(|g| !g.uv_rect.is_nothing()) {
                let (Some(quad), Some(light)) = (quads.next(), atlas.special(ctx, &font.family, g.chr, rim)) else { continue };
                row.quads.push(Quad { rect: Rect::from_min_size(g.pos + from.pos.to_vec2() + light.offset * back, light.size * back), uv: light.uv, texture: atlas.pages[light.page].id(), ..quad });
            }
        }
    }
    /// Lays out a text, or with `light` what surrounds it.
    pub fn lay(ctx: &egui::Context, text: &str, size: f32, bold: bool, width: f32, light: bool) -> Option<Arc<Shaped>> {
        let mut kept = ATLAS.lock().unwrap_or_else(|e| e.into_inner());
        let atlas = atlas(&mut kept, ctx);
        atlas.turn += 1;
        // Sizes in between, as while something grows, are drawn from the nearest larger one.
        let key = (text.to_owned(), size.to_bits(), width.to_bits(), bold, light);
        if let Some((laid, used)) = atlas.laid.get_mut(&key) { *used = atlas.turn; return Some(laid.clone()); }
        if atlas.laid.len() > 600 { let old = atlas.turn.saturating_sub(300); atlas.laid.retain(|_, (_, used)| *used > old); }
        let laid = Arc::new(fonts(|fonts| {
            let buffer = shape(fonts, text, size, bold, width);
            build(ctx, atlas, fonts, &buffer, text, size, light)
        }));
        atlas.laid.insert(key, (laid.clone(), atlas.turn));
        Some(laid)
    }

    /// Puts a finished word into its row, cut up where its letters meet.
    fn finish(ctx: &egui::Context, atlas: &mut Atlas, fonts: &mut Fonts, row: &mut Row, word: &mut (Vec<(CacheKey, i32, i32)>, usize), back: f32) {
        let parts = std::mem::take(&mut word.0);
        let Some(&(_, x, y)) = parts.first() else { return };
        // The same word is the same picture wherever it stands.
        let from_start = parts.iter().map(|p| (p.0, p.1 - x, p.2 - y)).collect();
        let start = Vec2::new(x as f32, y as f32);
        let Some(whole) = atlas.word(ctx, fonts, from_start) else {
            for (key, x, y) in parts {
                let Some(g) = atlas.glyph(ctx, fonts, key) else { continue };
                let rect = Rect::from_min_size((Vec2::new(x as f32, y as f32) + g.offset).to_pos2(), g.size);
                let at = row.cells[word.1..].iter().find(|c| c.to / back > rect.center().x).or(row.cells.last()).map_or(0, |c| c.letter) as f32;
                row.quads.push(Quad { rect: Rect::from_min_max((rect.min.to_vec2() * back).to_pos2(), (rect.max.to_vec2() * back).to_pos2()), uv: g.uv, texture: atlas.pages[g.page].id(), painted: g.painted, left: at, right: at + 1. });
            }
            return;
        };
        let rect = Rect::from_min_size(((start + whole.offset) * back).to_pos2(), whole.size * back);
        let cells = &row.cells[word.1..];
        // Letters that share a glyph's place can have no width of their own.
        let mut wide: Vec<Cell> = cells.iter().copied().filter(|c| c.to - c.from > 0.01).collect();
        wide.sort_by(|a, b| a.from.total_cmp(&b.from));
        for (i, c) in wide.iter().enumerate() {
            let (l, r) = (if i == 0 { rect.left() } else { c.from.clamp(rect.left(), rect.right()) }, if i + 1 == wide.len() { rect.right() } else { c.to.clamp(rect.left(), rect.right()) });
            if r <= l { continue; }
            let u = |x: f32| whole.uv.left() + (x - rect.left()) / rect.width() * whole.uv.width();
            let (left, right) = if row.rtl { (c.letter as f32 + 1., c.letter as f32) } else { (c.letter as f32, c.letter as f32 + 1.) };
            row.quads.push(Quad { rect: Rect::from_min_max(Pos2::new(l, rect.top()), Pos2::new(r, rect.bottom())), uv: Rect::from_min_max(Pos2::new(u(l), whole.uv.top()), Pos2::new(u(r), whole.uv.bottom())), texture: atlas.pages[whole.page].id(), painted: false, left, right });
        }
    }

    fn build(ctx: &egui::Context, atlas: &mut Atlas, fonts: &mut Fonts, buffer: &Buffer, text: &str, size: f32, light: bool) -> Shaped {
        let scale = atlas.scale;
        // The pictures are of a few fixed sizes, so that growing text doesn't fill the pages.
        let drawn = if light { SOFT } else { (size * scale / 6.).ceil() * 6. };
        let back = size / drawn;
        // Each line of the text starts this many letters and bytes into it.
        let starts: Vec<(usize, usize)> = std::iter::once((0, 0)).chain(text.char_indices().enumerate().filter(|(_, (_, c))| *c == '\n').map(|(n, (byte, _))| (n + 1, byte + 1))).collect();
        let (mut rows, mut baseline) = (Vec::new(), 0.);
        for run in buffer.layout_runs() {
            let (letters, _) = starts.get(run.line_i).copied().unwrap_or_default();
            let mut number = vec![0; run.text.len() + 1];
            let mut n = 0;
            for (byte, slot) in number.iter_mut().enumerate() { *slot = n; if run.text.is_char_boundary(byte + 1) && byte < run.text.len() { n += 1; } }
            let count = |byte: usize| letters + number[byte.min(run.text.len())];
            if rows.is_empty() { baseline = run.line_y; }
            let mut row = Row { rect: Rect::NOTHING, quads: Vec::new(), cells: Vec::new(), rtl: run.rtl };
            let (mut low, mut high) = (f32::MAX, f32::MIN);
            // The word that is being put together: its glyphs in pixels from the row's start, and
            // which of the row's cells are its own.
            let mut word: (Vec<(CacheKey, i32, i32)>, usize) = (Vec::new(), 0);
            let joins = run.text.chars().any(joined);
            for g in run.glyphs {
                let (from, to) = (count(g.start), count(g.end).max(count(g.start) + 1));
                let blank = run.text.get(g.start..g.end).is_some_and(|s| s.trim().is_empty());
                if !blank { low = low.min(g.x); high = high.max(g.x + g.w); }
                // A picture of several letters gives each an equal part.
                let part = g.w / (to - from) as f32;
                for i in 0..to - from {
                    let letter = if g.level.is_rtl() { to - 1 - i } else { from + i };
                    row.cells.push(Cell { letter, from: g.x + part * i as f32, to: g.x + part * (i + 1) as f32 });
                }
                let (cache, _, _) = CacheKey::new(g.font_id, g.glyph_id, drawn, (0., 0.), g.font_weight, g.cache_key_flags);
                let at = Pos2::new(g.x + g.font_size * g.x_offset, run.line_y + g.y - g.font_size * g.y_offset);
                if joins {
                    if blank { finish(ctx, atlas, fonts, &mut row, &mut word, back); word.1 = row.cells.len(); } else { word.0.push((cache, (at.x / back).round() as i32, (at.y / back).round() as i32)); }
                    continue;
                }
                let Some(glyph) = atlas.glyph(ctx, fonts, cache) else { continue };
                let (left, right) = if g.level.is_rtl() { (to as f32, from as f32) } else { (from as f32, to as f32) };
                row.quads.push(Quad { rect: Rect::from_min_size(at + glyph.offset * back, glyph.size * back), uv: glyph.uv, texture: atlas.pages[glyph.page].id(), painted: glyph.painted, left, right });
            }
            finish(ctx, atlas, fonts, &mut row, &mut word, back);
            if low > high { (low, high) = (0., 0.); }
            row.rect = Rect::from_min_max(Pos2::new(low, run.line_top), Pos2::new(high, run.line_top + run.line_height));
            rows.push(row);
        }
        // Rows start at the left edge, or end at the right one when they read that way.
        let widest = rows.iter().map(|r| r.rect.width()).fold(0., f32::max);
        for row in &mut rows {
            let by = Vec2::new(if row.rtl { widest - row.rect.right() } else { -row.rect.left() }, 0.);
            row.rect = row.rect.translate(by);
            for q in &mut row.quads { q.rect = q.rect.translate(by); }
            for c in &mut row.cells { c.from += by.x; c.to += by.x; }
        }
        let tall = rows.last().map_or(size * 1.36, |r| r.rect.bottom());
        Shaped { rows, size: Vec2::new(widest, tall), joined: text.chars().any(joined), wide: text.chars().any(square), baseline, _pages: atlas.pages.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(rtl: bool) -> Row { Row { rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(30., 10.)), quads: Vec::new(), cells: (0..3).map(|i| Cell { letter: if rtl { 2 - i } else { i }, from: i as f32 * 10., to: i as f32 * 10. + 10. }).collect(), rtl } }
    #[test]
    fn only_a_held_letter_is_stretched() {
        let to = stretched(&row(false), &[1., 2.], 100.);
        assert_eq!([to(0.), to(10.), to(15.), to(20.), to(30.)], [0., 10., 20., 30., 40.]);
        // No further than there is room for, and to the left in rows that read that way.
        assert_eq!(stretched(&row(false), &[1., 2.], 4.)(30.), 34.);
        let to = stretched(&row(true), &[1., 2.], 100.);
        assert_eq!([to(0.), to(30.)], [-10., 30.]);
        assert_eq!(stretched(&row(true), &[], -30.)(12.), 12.);
    }
    #[test]
    fn scripts_are_told_apart() {
        assert!(!needs("Señorita, it's über—naïve… 🎵 Привет Γειά tiếng Việt"));
        for s in ["तुम ही हो", "君の名は", "사랑", "حبيبي", "ฉันรัก", "你好", "நீ", "తెలుగు", "שלום"] { assert!(needs(s), "{s}"); }
    }
    #[cfg(feature = "desktop")]
    #[test]
    fn outlines_are_hollow() {
        let rim = shaper::outline(&[255; 40 * 40], [40, 40]);
        assert_eq!((rim[20 * 40 + 20], rim[20 * 40], rim[20 * 40 + 3], rim[39 * 40 + 20]), (0, 255, 255, 255));
    }
    #[test]
    fn light_is_soft_and_lies_around_its_letters() {
        let (soft, [w, h]) = shaper::blur(&[255; 20 * 20], [20, 20]);
        let middle = &soft[h / 2 * w..][..w];
        assert!(middle[..w / 2].windows(2).all(|p| p[0] <= p[1] && p[1] - p[0] < 40) && middle[0] < 3 && middle[w / 2] > 200, "{middle:?}");
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            for text in ["Hold on", "तुम ही", "君の名", "حبيبي"] {
                let font = egui::FontId::proportional(60.);
                let bounds = |rows: &[Row]| rows.iter().flat_map(|r| &r.quads).fold(Rect::NOTHING, |b, q| b.union(q.rect));
                let (sharp, light) = (bounds(&Laid::new(&painter, text, &font, f32::INFINITY).rows(ctx)), bounds(&Laid::light(&painter, text, &font, f32::INFINITY)));
                let reach = 60. * 12. / 32.;
                assert!(light.contains_rect(sharp.expand(reach - 5.)) && (light.center() - sharp.center()).length() < 4. && light.width() < sharp.width() + reach * 2. + 6., "{text}: {sharp:?} {light:?}");
            }
        });
    }
    #[cfg(feature = "desktop")]
    #[test]
    fn every_letter_of_a_shaped_line_is_counted_once() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            for (text, rtl) in [("तुम ही हो अब", false), ("君の名前 baby", false), ("يا حبيبي قلبي", true)] {
                let laid = Laid::new(&painter, text, &egui::FontId::proportional(30.), f32::INFINITY);
                let rows = laid.rows(ctx);
                assert_eq!((rows.len(), laid.rtl()), (1, rtl), "{text}");
                let mut seen: Vec<usize> = rows[0].cells.iter().map(|c| c.letter).collect();
                seen.sort();
                seen.dedup();
                assert_eq!(seen, (0..text.chars().count()).collect::<Vec<_>>(), "{text}");
                assert!(rows[0].quads.len() > 4 && laid.size().x > 60.);
                let narrow = Laid::new(&painter, text, &egui::FontId::proportional(30.), laid.size().x * 0.6);
                assert!(narrow.rows(ctx).len() > 1 && narrow.size().x <= laid.size().x * 0.6 + 1.);
            }
        });
    }
}
