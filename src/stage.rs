//! A small stage in three dimensions for the yearly recap and the stats page: covers as sheets, a
//! record with the days of a period pressed into it, those days as beams of light around it,
//! letters as large as the page, and what stands behind them. It is drawn as part of an egui
//! painting, in the window as in a `studio`.
//!
//! Everything is measured on a page, which is 360 wide and 640 tall unless said otherwise: y runs
//! down, z away from the eye.
use eframe::egui::{self, ColorImage, Painter, Rect};
use eframe::{egui_glow, glow::{self, HasContext}};
use std::sync::{Arc, Mutex};

pub type V3 = [f32; 3];
pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn times(a: V3, k: f32) -> V3 { a.map(|v| v * k) }
pub fn blend(a: V3, b: V3, t: f32) -> V3 { [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t) }

/// How something stands in the room: turned about its own upright, then tipped back, then rolled
/// in the page. All in radians; at rest it faces the eye.
#[derive(Clone, Copy, Default)]
pub struct Turn { pub yaw: f32, pub pitch: f32, pub roll: f32 }
impl Turn {
    /// Where a beam stands that is this part of the way around a circle.
    pub fn around(self, middle: V3, radius: f32, part: f32) -> V3 {
        let ((x, y), (s, c)) = (self.axes(), (part * std::f32::consts::TAU).sin_cos());
        add(middle, add(times(x, s * radius), times(y, -c * radius)))
    }
    /// Its directions to the right and down.
    fn axes(self) -> (V3, V3) {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let (sr, cr) = self.roll.sin_cos();
        let to = |[x, y, z]: V3| {
            let (x, y) = (x * cr - y * sr, x * sr + y * cr);
            let (x, z) = (x * cy + z * sy, -x * sy + z * cy);
            [x, y * cp + z * sp, -y * sp + z * cp]
        };
        (to([1., 0., 0.]), to([0., 1., 0.]))
    }
}

/// How large the page is, and how round its corners.
#[derive(Clone, Copy)]
pub struct Page { pub size: [f32; 2], pub round: f32 }
impl Default for Page { fn default() -> Self { Self { size: [360., 640.], round: 0. } } }
impl Page {
    /// Where something in the room is seen on the page, by an eye at its usual place.
    pub fn seen(self, at: V3) -> [f32; 2] { let (half, k) = (self.size.map(|s| s * 0.5), FAR / (at[2] + FAR)); [half[0] + (at[0] - half[0]) * k, half[1] + (at[1] - half[1]) * k] }
}

/// Where the eye is, from its usual place in front of the page's middle.
#[derive(Clone, Copy, Default)]
pub struct Eye { pub by: V3, pub roll: f32 }
/// How far the eye is from the page. Less makes depth stronger.
const FAR: f32 = 820.;

#[derive(Clone, Copy, PartialEq)]
pub enum Fill {
    /// The cover with this number.
    Cover(usize),
    /// Words in the sheet's colour: the number of a `Print`.
    Words(usize),
    /// Only their outline.
    Rim(usize),
    /// A cover seen through words.
    Window(usize, usize),
    Plain,
}
/// Something flat.
#[derive(Clone, Copy)]
pub struct Sheet {
    pub fill: Fill, pub at: V3,
    /// Its whole width and height.
    pub size: [f32; 2],
    pub turn: Turn, pub round: f32,
    /// How far out of focus.
    pub blur: f32,
    /// Colour and opacity at its head and at its foot.
    pub tint: [f32; 4], pub foot: [f32; 4],
    /// Which part of a cover: left, top, width and height.
    pub part: [f32; 4],
    pub lit: f32,
    /// Where a band of light crosses it, from -2 to 2, and how strong.
    pub sheen: [f32; 2],
}
impl Default for Sheet {
    fn default() -> Self { Self { fill: Fill::Plain, at: [180., 320., 0.], size: [100., 100.], turn: Turn::default(), round: 0., blur: 0., tint: [1.; 4], foot: [1.; 4], part: [0., 0., 1., 1.], lit: 1., sheen: [0., 0.] } }
}
impl Sheet {
    pub fn tint(mut self, colour: V3, alpha: f32) -> Self { self.tint = [colour[0], colour[1], colour[2], alpha]; self.foot = self.tint; self }
}
/// A record, with a cover as its label.
#[derive(Clone, Copy)]
pub struct Record { pub at: V3, pub radius: f32, pub turn: Turn, pub spin: f32, pub label: usize, pub inks: [V3; 3], /** Where its lights are; they move as this grows. */ pub light: f32, pub lit: f32, pub alpha: f32, pub blur: f32 }
/// The days, or hours, as beams around a circle.
#[derive(Clone, Copy)]
pub struct Beams {
    pub at: V3, pub radius: f32, pub turn: Turn, pub spin: f32, pub high: f32, pub thick: f32, pub inks: [V3; 3],
    /// How many of them have come, 0 to 1.
    pub shown: f32,
    /// One that stands out, and how much.
    pub mark: Option<(usize, f32)>,
    /// How bright the others are.
    pub dim: f32, pub alpha: f32,
    /// How much higher they jump, as on a beat.
    pub jump: f32,
    /// Whether the record below shows them too.
    pub mirror: bool,
}
#[derive(Clone, Copy)]
pub enum Scene { Room, Folds, Sky(f32), Cover(usize) }
#[derive(Clone, Copy)]
pub enum Item { Back { scene: Scene, inks: [V3; 5], time: f32, lit: f32 }, Sheet(Sheet), Record(Record), Beams(Beams), Grain { time: f32, much: f32 } }

/// Words as a picture, cut close around them: how much ink there is at each pixel.
#[derive(Clone)]
pub struct Print { pub size: [usize; 2], pub ink: Vec<u8> }
impl Print {
    #[cfg(feature = "desktop")]
    pub fn new(text: &str, size: f32) -> Self {
        let (size, ink) = crate::script::print(text, size);
        Self { size, ink }
    }
    /// How high it is where it is one wide.
    pub fn tall(&self) -> f32 { self.size[1] as f32 / self.size[0].max(1) as f32 }
}

/// What a stage has to show: covers, words, and how much was heard on each day, 0 to 1.
#[derive(Clone, Default)]
pub struct Props { pub covers: Vec<Option<Arc<ColorImage>>>, pub words: Vec<Print>, pub days: Vec<f32> }

struct Machine { gl: Arc<glow::Context>, back: glow::Program, sheet: glow::Program, record: glow::Program, bars: glow::Program, vao: glow::VertexArray, covers: Vec<glow::Texture>, words: Vec<glow::Texture>, days: glow::Texture, count: i32 }
enum Made { Not, Failed, Ready(Box<Machine>) }
/// A stage for one place that is painted to. It makes what it needs when it is first painted.
#[derive(Clone)]
pub struct Stage { props: Arc<Props>, made: Arc<Mutex<Made>> }

impl Stage {
    pub fn new(props: Arc<Props>) -> Self { Self { props, made: Arc::new(Mutex::new(Made::Not)) } }
    /// Paints `items`, one over the other, on all of `r`.
    pub fn paint(&self, painter: &Painter, r: Rect, eye: Eye, items: Vec<Item>) { self.paint_on(painter, r, Page::default(), eye, items); }
    pub fn paint_on(&self, painter: &Painter, r: Rect, page: Page, eye: Eye, items: Vec<Item>) {
        let stage = self.clone();
        painter.add(egui::PaintCallback { rect: r, callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
            let size = info.viewport_in_pixels();
            let mut made = stage.made.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(*made, Made::Not) {
                *made = match Machine::new(painter.gl(), &stage.props) { Ok(m) => Made::Ready(Box::new(m)), Err(e) => { eprintln!("The stage can't be drawn: {e}"); Made::Failed } };
            }
            if let Made::Ready(machine) = &*made { machine.paint([size.left_px, size.from_bottom_px, size.width_px, size.height_px].map(|v| v as f32), page, eye, &items); }
        })) });
    }
}

/// Around every shader: what lies past the page's round corners is left as it was.
const EDGE: &str = "uniform vec4 u_place;\nuniform float u_corner;\nfloat edge() {\n  if (u_corner <= 0.0) return 1.0;\n  vec2 h = u_place.zw * 0.5, q = abs(gl_FragCoord.xy - u_place.xy - h) - h + u_corner;\n  return clamp(0.5 - (length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - u_corner), 0.0, 1.0);\n}\n#define main inner\n";

unsafe fn program(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
    let head = if cfg!(target_arch = "wasm32") { "#version 300 es\nprecision highp float;\nprecision highp int;\n" } else { "#version 330 core\n" };
    let program = gl.create_program()?;
    let mut made = Vec::new();
    for (kind, source) in [(glow::VERTEX_SHADER, format!("{head}{}{vertex}", include_str!("stage/common.vert"))), (glow::FRAGMENT_SHADER, format!("{head}{EDGE}{fragment}\n#undef main\nvoid main() {{ inner(); color *= edge(); }}"))] {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, &source);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) { return Err(gl.get_shader_info_log(shader)); }
        gl.attach_shader(program, shader);
        made.push(shader);
    }
    gl.link_program(program);
    if !gl.get_program_link_status(program) { return Err(gl.get_program_info_log(program)); }
    for shader in made { gl.detach_shader(program, shader); gl.delete_shader(shader); }
    Ok(program)
}
unsafe fn texture(gl: &glow::Context, [w, h]: [usize; 2], rgba: bool, bytes: &[u8], mips: bool) -> Result<glow::Texture, String> {
    let t = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(t));
    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
    let (kept, given) = if rgba { (glow::RGBA8, glow::RGBA) } else { (glow::R8, glow::RED) };
    gl.tex_image_2d(glow::TEXTURE_2D, 0, kept as i32, w as i32, h as i32, 0, given, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(bytes)));
    if mips { gl.generate_mipmap(glow::TEXTURE_2D); }
    for (key, value) in [(glow::TEXTURE_MIN_FILTER, if mips { glow::LINEAR_MIPMAP_LINEAR } else { glow::LINEAR }), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, if rgba { glow::MIRRORED_REPEAT } else { glow::CLAMP_TO_EDGE }), (glow::TEXTURE_WRAP_T, if rgba { glow::MIRRORED_REPEAT } else { glow::CLAMP_TO_EDGE })] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
    }
    gl.bind_texture(glow::TEXTURE_2D, None);
    Ok(t)
}

impl Machine {
    fn new(gl: &Arc<glow::Context>, props: &Props) -> Result<Self, String> {
        let plain = include_str!("stage/sheet.vert");
        unsafe {
            let covers = props.covers.iter().map(|c| match c {
                Some(c) => texture(gl, c.size, true, c.as_raw(), true),
                // A cover that can't be had is a dark sheet.
                None => texture(gl, [1, 1], true, &[38, 34, 46, 255], true),
            }).collect::<Result<_, _>>()?;
            let words = props.words.iter().map(|p| if p.ink.is_empty() { texture(gl, [1, 1], false, &[0], true) } else { texture(gl, p.size, false, &p.ink, true) }).collect::<Result<_, _>>()?;
            let days: Vec<u8> = if props.days.is_empty() { vec![0] } else { props.days.iter().map(|d| (d.clamp(0., 1.) * 255.).round() as u8).collect() };
            Ok(Self {
                back: program(gl, plain, include_str!("stage/back.frag"))?, sheet: program(gl, plain, include_str!("stage/sheet.frag"))?,
                record: program(gl, plain, include_str!("stage/record.frag"))?, bars: program(gl, include_str!("stage/bars.vert"), include_str!("stage/bars.frag"))?,
                vao: gl.create_vertex_array()?, covers, words, days: texture(gl, [days.len(), 1], false, &days, false)?, count: days.len() as i32, gl: gl.clone(),
            })
        }
    }
    fn paint(&self, place: [f32; 4], page: Page, eye: Eye, items: &[Item]) {
        let gl = &self.gl;
        let (pixels, half) = ([place[2], place[3]], page.size.map(|s| s * 0.5));
        let from = add([half[0], half[1], -FAR], eye.by);
        let round = page.round * pixels[1] / page.size[1];
        unsafe {
            gl.bind_vertex_array(Some(self.vao));
            gl.enable(glow::BLEND);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            let start = |program: glow::Program| {
                gl.use_program(Some(program));
                let set = Set { gl, program };
                set.v3("u_eye", from).f("u_roll", eye.roll).f("u_focal", FAR).v2("u_page", half).v4("u_place", place).f("u_corner", round);
                set
            };
            let bind = |unit: u32, name: &str, set: &Set, t: Option<&glow::Texture>| {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, t.copied());
                set.i(name, unit as i32);
            };
            let quad = |n: i32| gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, n);
            for item in items {
                match *item {
                    Item::Back { .. } | Item::Grain { .. } => {
                        let set = start(self.back);
                        // All of the page, wherever the eye is.
                        set.v3("u_eye", [half[0], half[1], -FAR]).f("u_roll", 0.).v3("u_mid", [half[0], half[1], 0.]).v3("u_x", [half[0], 0., 0.]).v3("u_y", [0., half[1], 0.]).f("u_wide", half[0] / half[1]).v2("u_pad", [1., 1.]).v2("u_pixels", pixels);
                        match *item {
                            Item::Back { scene, inks, time, lit } => {
                                let (kind, hour, cover) = match scene { Scene::Room => (0, 0., 0), Scene::Folds => (1, 0., 0), Scene::Sky(h) => (2, h, 0), Scene::Cover(c) => (3, 0., c) };
                                set.i("u_kind", kind).f("u_hour", hour).f("u_time", time).f("u_lit", lit).many("u_inks", &inks);
                                bind(0, "u_picture", &set, self.covers.get(cover));
                            }
                            Item::Grain { time, much } => { set.i("u_kind", 4).f("u_time", time).f("u_lit", much); }
                            _ => {}
                        }
                        quad(1);
                    }
                    Item::Sheet(s) => {
                        if s.tint[3].max(s.foot[3]) <= 0. || s.size[0] <= 0. || s.size[1] <= 0. { continue; }
                        let set = start(self.sheet);
                        let (x, y) = s.turn.axes();
                        let half = [s.size[0] * 0.5, s.size[1] * 0.5];
                        let (kind, cover, words) = match s.fill { Fill::Cover(c) => (0, Some(c), None), Fill::Words(w) => (1, None, Some(w)), Fill::Plain => (2, None, None), Fill::Window(c, w) => (3, Some(c), Some(w)), Fill::Rim(w) => (4, None, Some(w)) };
                        let more = s.blur * 1.5 + 2.;
                        let ahead = |c: [f32; 4]| [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]];
                        set.i("u_kind", kind).v3("u_mid", s.at).v3("u_x", times(x, half[0])).v3("u_y", times(y, half[1])).v2("u_pad", half.map(|h| 1. + more / h)).v2("u_half", half)
                            .f("u_round", s.round).f("u_blur", s.blur).v4("u_tint", ahead(s.tint)).v4("u_foot", ahead(s.foot)).v4("u_part", s.part).f("u_lit", s.lit).v2("u_sheen", s.sheen);
                        bind(0, "u_picture", &set, cover.and_then(|c| self.covers.get(c)));
                        bind(1, "u_letters", &set, words.and_then(|w| self.words.get(w)));
                        quad(1);
                    }
                    Item::Record(r) => {
                        let set = start(self.record);
                        let (x, y) = r.turn.axes();
                        set.v3("u_mid", r.at).v3("u_x", times(x, r.radius)).v3("u_y", times(y, r.radius)).v2("u_pad", [1.02 + r.blur; 2]).many("u_ink", &r.inks)
                            .f("u_spin", r.spin).f("u_light", r.light).f("u_lit", r.lit).f("u_alpha", r.alpha).f("u_blur", r.blur);
                        bind(0, "u_picture", &set, self.covers.get(r.label));
                        bind(1, "u_days", &set, Some(&self.days));
                        quad(1);
                    }
                    Item::Beams(b) => {
                        let set = start(self.bars);
                        let (x, y) = b.turn.axes();
                        let (mark, marked) = b.mark.map_or((-1, 0.), |(i, m)| (i as i32, m));
                        // Their picture in the record first: it lies below them.
                        set.v3("u_mid", b.at).v3("u_x", times(x, b.radius)).v3("u_y", times(y, b.radius)).many("u_ink", &b.inks).i("u_count", self.count).f("u_shown", b.shown).f("u_base", 1.045)
                            .f("u_high", b.high).f("u_thick", b.thick).f("u_spin", b.spin).i("u_mark", mark).f("u_marked", marked).f("u_dim", b.dim).f("u_alpha", b.alpha).f("u_grow", b.jump);
                        bind(0, "u_days", &set, Some(&self.days));
                        // Towards the eye is up.
                        let up = { let n = [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]]; if n[2] > 0. { -1. } else { 1. } };
                        for way in if b.mirror { &[-1f32, 1.][..] } else { &[1.] } { set.f("u_way", way * up).f("u_side", *way); quad(self.count); }
                    }
                }
            }
            for unit in [1, 0] { gl.active_texture(glow::TEXTURE0 + unit); gl.bind_texture(glow::TEXTURE_2D, None); }
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }
}
impl Drop for Machine {
    fn drop(&mut self) {
        unsafe {
            for t in self.covers.iter().chain(&self.words).chain([&self.days]) { self.gl.delete_texture(*t); }
            for p in [self.back, self.sheet, self.record, self.bars] { self.gl.delete_program(p); }
            self.gl.delete_vertex_array(self.vao);
        }
    }
}

/// Sets what a program is told. Names it doesn't know are left out.
struct Set<'a> { gl: &'a glow::Context, program: glow::Program }
impl Set<'_> {
    fn at(&self, name: &str) -> Option<glow::UniformLocation> { unsafe { self.gl.get_uniform_location(self.program, name) } }
    fn f(&self, name: &str, v: f32) -> &Self { unsafe { self.gl.uniform_1_f32(self.at(name).as_ref(), v) } self }
    fn i(&self, name: &str, v: i32) -> &Self { unsafe { self.gl.uniform_1_i32(self.at(name).as_ref(), v) } self }
    fn v2(&self, name: &str, v: [f32; 2]) -> &Self { unsafe { self.gl.uniform_2_f32(self.at(name).as_ref(), v[0], v[1]) } self }
    fn v3(&self, name: &str, v: V3) -> &Self { unsafe { self.gl.uniform_3_f32(self.at(name).as_ref(), v[0], v[1], v[2]) } self }
    fn v4(&self, name: &str, v: [f32; 4]) -> &Self { unsafe { self.gl.uniform_4_f32(self.at(name).as_ref(), v[0], v[1], v[2], v[3]) } self }
    fn many(&self, name: &str, v: &[V3]) -> &Self { unsafe { self.gl.uniform_3_f32_slice(self.at(name).as_ref(), v.as_flattened()) } self }
}
