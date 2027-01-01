//! The song and its controls over a game: a small card in the corner of the screen, which comes
//! with a shortcut and goes by itself. It never takes the keyboard from the game, and has a window
//! and a thread of its own like the lyrics on the desktop.
#[cfg(windows)]
use crate::hold::Hold;
use crate::hotkeys::Act;
#[cfg(windows)]
use std::{sync::{Arc, Condvar, Mutex}, time::{Duration, Instant}};

/// What it shows.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub image: String,
    pub playing: bool,
    pub liked: bool,
    pub duration: f64,
    pub volume: f32,
    pub accent: [u8; 3],
}
/// What of it changes while it is there.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Now { /** How far the song is, from 0 to 1. */ pub part: f32, /** The volume takes the place of that for a moment. */ pub loud: bool, pub over: Option<Act> }

/// The card itself, in points, and the room around it for its shadow.
const SIZE: [f32; 2] = [396., 112.];
const ROOM: f32 = 22.;
const ROUND: f32 = 28.;
const COVER: f32 = 80.;
/// Where the words and the line under them start and end.
const LEFT: f32 = 112.;
const RIGHT: f32 = 376.;
const ROW: f32 = 84.;
const BUTTONS: [(Act, f32, f32); 6] = [(Act::Previous, 126., 17.), (Act::Play, 166., 18.), (Act::Next, 206., 17.), (Act::Like, 264., 17.), (Act::Quieter, 316., 17.), (Act::Louder, 358., 17.)];

/// The button at a place on the card, in points.
pub fn hit(x: f32, y: f32) -> Option<Act> { BUTTONS.iter().find(|(_, at, r)| (x - ROOM - at).hypot(y - ROOM - ROW) <= r + 3.).map(|b| b.0) }

/// A picture as Windows wants it, blue first and premultiplied.
pub struct Canvas { pub size: [usize; 2], pub pixels: Vec<u8>, scale: f32 }
impl Canvas {
    fn blend(&mut self, x: usize, y: usize, c: [u8; 3], a: f32) {
        if a <= 0. { return; }
        let p = &mut self.pixels[(y * self.size[0] + x) * 4..][..4];
        for (i, v) in [c[2], c[1], c[0], 255].into_iter().enumerate() { p[i] = (v as f32 * a + p[i] as f32 * (1. - a)).round().min(255.) as u8; }
    }
    /// Fills a shape given by how far a point is inside of it (less than nothing: outside), in
    /// points of the card.
    fn fill(&mut self, [x0, y0, x1, y1]: [f32; 4], c: [u8; 3], a: f32, inside: impl Fn(f32, f32) -> f32) {
        let s = self.scale;
        let to = |v: f32, most: usize| ((v + ROOM) * s).clamp(0., most as f32);
        for y in to(y0, self.size[1]) as usize..to(y1, self.size[1]).ceil() as usize { for x in to(x0, self.size[0]) as usize..to(x1, self.size[0]).ceil() as usize {
            let d = inside((x as f32 + 0.5) / s - ROOM, (y as f32 + 0.5) / s - ROOM) * s;
            self.blend(x, y, c, a * (d + 0.5).clamp(0., 1.));
        } }
    }
    fn round(&mut self, r: [f32; 4], round: f32, c: [u8; 3], a: f32) { self.fill([r[0] - 1., r[1] - 1., r[2] + 1., r[3] + 1.], c, a, |x, y| rounded(r, round, x, y)); }
    fn polygon(&mut self, points: &[[f32; 2]], soft: f32, c: [u8; 3], a: f32) {
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in points { for i in 0..2 { lo[i] = lo[i].min(p[i]); hi[i] = hi[i].max(p[i]); } }
        // For shapes without a dent: the nearest edge tells. `soft` rounds the corners.
        self.fill([lo[0] - 1. - soft, lo[1] - 1. - soft, hi[0] + 1. + soft, hi[1] + 1. + soft], c, a, |x, y| {
            let mut least = f32::MAX;
            let mut away = f32::MAX;
            for (i, p) in points.iter().enumerate() {
                let q = points[(i + 1) % points.len()];
                let (ex, ey) = (q[0] - p[0], q[1] - p[1]);
                let long = ex.hypot(ey).max(1e-4);
                least = least.min((ex * (y - p[1]) - ey * (x - p[0])) / long);
                let t = (((x - p[0]) * ex + (y - p[1]) * ey) / (long * long)).clamp(0., 1.);
                away = away.min((x - p[0] - t * ex).hypot(y - p[1] - t * ey));
            }
            if least >= 0. { least + soft } else { soft - away }
        });
    }
    /// One line of text whose end fades where it has no room.
    fn text(&mut self, text: &str, size: f32, x: f32, y: f32, end: f32, c: [u8; 3], a: f32) {
        let s = self.scale;
        let (stamps, _) = crate::script::stamps(text, size * s, 1e5);
        let (ox, oy, last) = (((x + ROOM) * s).round() as i32, ((y + ROOM) * s).round() as i32, (end + ROOM) * s);
        let wide = stamps.iter().map(|t| ox + t.at[0] + t.size[0] as i32).max().unwrap_or(0) as f32;
        let fade = if wide > last { 26. * s } else { 0. };
        for t in &stamps { for row in 0..t.size[1] { for col in 0..t.size[0] {
            let (px, py) = (ox + t.at[0] + col as i32, oy + t.at[1] + row as i32);
            if px < 0 || py < 0 || px as f32 >= last || py as usize >= self.size[1] { continue; }
            let n = row * t.size[0] + col;
            let (cover, own) = if t.painted { let p = &t.cover[n * 4..n * 4 + 4]; (p[3], [p[0], p[1], p[2]]) } else { (t.cover[n], c) };
            let clear = if fade > 0. { ((last - px as f32) / fade).min(1.) } else { 1. };
            self.blend(px as usize, py as usize, own, a * clear * cover as f32 / 255.);
        } } }
    }
}
fn rounded([x0, y0, x1, y1]: [f32; 4], round: f32, x: f32, y: f32) -> f32 {
    let round = round.min((x1 - x0) * 0.5).min((y1 - y0) * 0.5);
    let (qx, qy) = ((x - (x0 + x1) * 0.5).abs() - (x1 - x0) * 0.5 + round, (y - (y0 + y1) * 0.5).abs() - (y1 - y0) * 0.5 + round);
    round - qx.max(qy).min(0.) - qx.max(0.).hypot(qy.max(0.))
}

/// A cover as square rows of red, green and blue.
pub type Cover = (usize, Vec<[u8; 3]>);

pub fn paint(song: &Song, now: Now, cover: Option<&Cover>, scale: f32) -> Canvas {
    let size = [((SIZE[0] + 2. * ROOM) * scale).round() as usize, ((SIZE[1] + 2. * ROOM) * scale).round() as usize];
    let mut c = Canvas { size, pixels: vec![0; size[0] * size[1] * 4], scale };
    const WHITE: [u8; 3] = [241, 243, 246];
    let card = [0., 0., SIZE[0], SIZE[1]];
    c.fill([-ROOM, -ROOM, SIZE[0] + ROOM, SIZE[1] + ROOM], [0, 0, 0], 1., |x, y| {
        let away = (-rounded(card, ROUND, x, y - 4.)).max(0.);
        (0.45 * (-away / 6.).exp() * (1. - away / 17.).max(0.) - 0.5) / scale
    });
    // Near black with a little of the song's colour in it, and a light edge.
    let tone = std::array::from_fn(|i| (16. + song.accent[i] as f32 * 0.07) as u8);
    c.round(card, ROUND, tone, 0.93);
    c.fill(card, WHITE, 0.16, |x, y| { let d = rounded(card, ROUND, x, y); d.min(1. - d) });
    let at = [16., 16., 16. + COVER, 16. + COVER];
    c.round(at, 14., [52, 52, 58], 1.);
    if let Some((side, pixels)) = cover.filter(|c| c.0 > 0) {
        let s = scale;
        for y in ((at[1] + ROOM) * s) as usize..((at[3] + ROOM) * s).ceil() as usize { for x in ((at[0] + ROOM) * s) as usize..((at[2] + ROOM) * s).ceil() as usize {
            let (px, py) = ((x as f32 + 0.5) / s - ROOM, (y as f32 + 0.5) / s - ROOM);
            let a = (rounded(at, 14., px, py) * s + 0.5).clamp(0., 1.);
            let pick = |v: f32, from: f32| (((v - from) / COVER * *side as f32) as usize).min(side - 1);
            c.blend(x, y, pixels[pick(py, at[1]) * side + pick(px, at[0])], a);
        } }
    } else {
        // A pair of notes.
        let (x, y) = ((at[0] + at[2]) * 0.5, (at[1] + at[3]) * 0.5);
        for (dx, dy) in [(-6., 9.), (8., 6.)] {
            c.round([x + dx - 4., y + dy - 3.6, x + dx + 3.6, y + dy + 3.6], 3.6, [203, 205, 208], 1.);
            c.round([x + dx + 1.4, y + dy - 18., x + dx + 3.6, y + dy], 0.8, [203, 205, 208], 1.);
        }
        c.polygon(&[[x - 4.6, y - 9.], [x + 11.6, y - 12.4], [x + 11.6, y - 8.4], [x - 4.6, y - 5.]], 0.4, [203, 205, 208], 1.);
    }
    c.text(&song.title, 16., LEFT, 12., RIGHT, WHITE, 1.);
    let under = if now.loud { format!("Volume {:.0} %", song.volume) } else { song.artist.clone() };
    c.text(&under, 12.5, LEFT, 33., RIGHT, WHITE, 0.72);
    let line = [LEFT, 56., RIGHT, 59.];
    c.round(line, 1.5, WHITE, 0.2);
    let part = if now.loud { song.volume / 100. } else { now.part }.clamp(0., 1.);
    if part > 0.005 { c.round([LEFT, 56., LEFT + ((RIGHT - LEFT) * part).max(3.), 59.], 1.5, if now.loud { song.accent } else { WHITE }, 1.); }
    for (act, x, r) in BUTTONS {
        let over = now.over == Some(act);
        let disc = [x - r, ROW - r, x + r, ROW + r];
        if act == Act::Play { c.round(disc, r, if over { [255; 3] } else { WHITE }, 1.); } else if over { c.round(disc, r, WHITE, 0.16); }
        let a = if over { 1. } else { 0.86 };
        match act {
            Act::Play if song.playing => for side in [-1., 1.] { c.round([x + side * 3.7 - 1.7, ROW - 6., x + side * 3.7 + 1.7, ROW + 6.], 1.2, tone, 1.); },
            Act::Play => c.polygon(&[[x - 3.6, ROW - 5.6], [x + 5.8, ROW], [x - 3.6, ROW + 5.6]], 1., tone, 1.),
            Act::Next | Act::Previous => {
                let d = if act == Act::Next { 1. } else { -1. };
                let mut points = [[x - 5. * d, ROW - 4.6], [x + 2.6 * d, ROW], [x - 5. * d, ROW + 4.6]];
                if d < 0. { points.reverse(); }
                c.polygon(&points, 0.9, WHITE, a);
                let bar = x + 5.4 * d;
                c.round([bar - 0.9, ROW - 5.4, bar + 0.9, ROW + 5.4], 0.9, WHITE, a);
            }
            Act::Like => {
                let heart = move |px: f32, py: f32| {
                    // Two arcs over a point, by the distance to each.
                    let (u, v) = ((px - x).abs(), py - ROW + 0.6);
                    let arc = 3.9 - (u - 3.3).hypot(v + 1.9);
                    let tip = ((6.9 - v) - u * 1.02) / 1.43;
                    if v < -0.2 { arc } else { arc.max(tip.min(v + 3.)).min(tip + 0.0) }
                };
                let room = [x - 9., ROW - 9., x + 9., ROW + 9.];
                if song.liked { c.fill(room, song.accent, 1., heart); } else { c.fill(room, WHITE, a, |px, py| { let d = heart(px, py); d.min(1.5 - d) }); }
            }
            _ => {
                let x = if act == Act::Louder { x - 1.5 } else { x };
                c.round([x - 7.4, ROW - 2.5, x - 4.5, ROW + 2.5], 0.8, WHITE, a);
                c.polygon(&[[x - 4., ROW - 2.3], [x + 0.2, ROW - 5.4], [x + 0.2, ROW + 5.4], [x - 4., ROW + 2.3]], 0.5, WHITE, a);
                let waves: &[f32] = if act == Act::Louder { &[4.6, 8.] } else { &[4.6] };
                for r in waves { c.fill([x, ROW - 9., x + 10., ROW + 9.], WHITE, a, |px, py| { let (u, v) = (px - x + 0.6, py - ROW); (0.8 - (u.hypot(v) - r).abs()).min(u - v.abs() * 0.75) }); }
            }
        }
    }
    c
}

/// Why it comes up, and for how long.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq)]
pub enum Call { /** Asked for: it stays a while, or goes when it is there already. */ Turn, /** Something was done with a shortcut. */ Glance, Loud }

#[cfg(windows)]
#[derive(Default)]
struct State { song: Option<Arc<Song>>, call: Option<Call>, cover: Option<(String, Arc<Cover>)> }
#[cfg(windows)]
pub struct Hud(Arc<(Mutex<State>, Condvar)>);
#[cfg(windows)]
impl Hud {
    /// `own`: SkewPlay's window. While that is in front nothing needs to come up.
    pub fn new(own: isize, pressed: impl Fn(Act) + Send + 'static) -> Self {
        let shared: Arc<(Mutex<State>, Condvar)> = Default::default();
        let ours = shared.clone();
        let _ = std::thread::Builder::new().name("game overlay".into()).spawn(move || if let Err(e) = system::run(own, &ours, &pressed) { crate::trace::log("hud", e) });
        Self(shared)
    }
    pub fn tell(&self, song: Option<Song>) { self.0.0.hold().song = song.map(Arc::new); self.0.1.notify_all(); }
    pub fn call(&self, call: Call) { self.0.0.hold().call = Some(call); self.0.1.notify_all(); }
}

#[cfg(windows)]
mod system {
    use super::*;
    use crate::overlay::system::{screen, Sheet};
    use std::cell::Cell;
    use windows::core::{w, Result};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE as Extent, WPARAM};
    use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
    use windows::Win32::UI::WindowsAndMessaging::*;

    thread_local! { static PRESSED: Cell<Option<(i32, i32)>> = const { Cell::new(None) }; }
    unsafe extern "system" fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            // The game keeps the keyboard.
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN => { PRESSED.set(Some((lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32))); LRESULT(0) }
            _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
    }
    fn fetch(uri: String, shared: Arc<(Mutex<State>, Condvar)>) {
        std::thread::spawn(move || {
            const SIDE: u32 = 200;
            let found = crate::cover_loader::load(&uri).and_then(|i| image::RgbImage::from_raw(i.size[0] as u32, i.size[1] as u32, i.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect())).map(|i| {
                let side = i.width().min(i.height());
                let square = image::imageops::crop_imm(&i, (i.width() - side) / 2, (i.height() - side) / 2, side, side).to_image();
                let small = image::imageops::resize(&square, SIDE, SIDE, image::imageops::FilterType::Triangle);
                (SIDE as usize, small.pixels().map(|p| p.0).collect::<Vec<_>>())
            });
            shared.0.hold().cover = Some((uri, Arc::new(found.unwrap_or_default())));
        });
    }

    pub fn run(own: isize, shared: &Arc<(Mutex<State>, Condvar)>, pressed: &dyn Fn(Act)) -> Result<()> {
        let own = HWND(own as *mut _);
        let class = WNDCLASSW { lpfnWndProc: Some(handle), lpszClassName: w!("SkewPlayCard"), hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? }, ..Default::default() };
        unsafe { RegisterClassW(&class); }
        let mut window: Option<HWND> = None;
        let mut sheet: Option<Sheet> = None;
        let mut painted: Option<(Arc<Song>, Now, bool, [usize; 2])> = None;
        let mut asked = String::new();
        let (mut until, mut loud, mut shown) = (Instant::now(), Instant::now(), 0f32);
        loop {
            let (song, call, cover) = {
                let mut s = shared.0.hold();
                // Nothing runs while it isn't there.
                while shown <= 0. && s.call.is_none() { s = shared.1.wait(s).unwrap_or_else(|e| e.into_inner()); }
                (s.song.clone(), s.call.take(), s.cover.clone())
            };
            let front = unsafe { GetForegroundWindow() };
            if let Some(call) = call {
                let here = until > Instant::now();
                match call {
                    Call::Turn if here && shown > 0.5 => until = Instant::now(),
                    Call::Turn => until = Instant::now() + Duration::from_secs(8),
                    _ if front == own && !here => {}
                    _ => { until = until.max(Instant::now() + Duration::from_millis(2600)); if call == Call::Loud { loud = Instant::now() + Duration::from_millis(1600); } }
                }
            }
            let Some(song) = song else { shown = 0.; if let Some(h) = window { unsafe { let _ = ShowWindow(h, SW_HIDE); } } continue };
            if shown <= 0. && until <= Instant::now() { continue; }
            let hwnd = match window { Some(h) => h, None => {
                let h = unsafe { CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("SkewPlayCard"), w!("SkewPlay song"), WS_POPUP, 0, 0, 1, 1, None, None, None, None)? };
                window = Some(h);
                h
            } };
            unsafe {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&message); DispatchMessageW(&message); }
            }
            if asked != song.image { asked = song.image.clone(); if !asked.is_empty() { fetch(asked.clone(), shared.clone()); } }
            let cover = cover.filter(|c| c.0 == song.image).map(|c| c.1);
            // On the screen the game is on.
            let all = screen(if front.is_invalid() { hwnd } else { front });
            let scale = ((all.bottom - all.top) as f32 / 1080.).clamp(0.85, 3.);
            let (mut cursor, mut place) = (POINT::default(), RECT::default());
            unsafe { let _ = GetCursorPos(&mut cursor); let _ = GetWindowRect(hwnd, &mut place); }
            let over = (shown > 0. && cursor.x >= place.left && cursor.x < place.right && cursor.y >= place.top && cursor.y < place.bottom).then(|| hit((cursor.x - place.left) as f32 / scale, (cursor.y - place.top) as f32 / scale));
            if over.is_some() && until > Instant::now() { until = until.max(Instant::now() + Duration::from_millis(1500)); }
            if let Some((x, y)) = PRESSED.take() { if let Some(act) = hit(x as f32 / scale, y as f32 / scale) { pressed(act); } }
            let (id, at) = crate::native::place();
            let part = if id == song.id && song.duration > 0. { (at / song.duration) as f32 } else { 0. };
            let now = Now { part: (part * 400.).round() / 400., loud: loud > Instant::now(), over: over.flatten() };
            let state = (song.clone(), now, cover.is_some(), [scale.to_bits() as usize, 0]);
            if painted.as_ref() != Some(&state) {
                let card = paint(&song, now, cover.as_deref(), scale);
                if sheet.as_ref().is_none_or(|s| s.size != card.size) { sheet = Some(Sheet::new(card.size)?); }
                if let Some(s) = &sheet { unsafe { std::ptr::copy_nonoverlapping(card.pixels.as_ptr(), s.bits, card.pixels.len()); } }
                painted = Some(state);
            }
            let wanted = until > Instant::now();
            shown = (shown + if wanted { 0.09 } else { -0.07 }).clamp(0., 1.);
            let Some(sheet) = &sheet else { continue };
            let ease = 1. - (1. - shown).powi(3);
            let extent = Extent { cx: sheet.size[0] as i32, cy: sheet.size[1] as i32 };
            let at = POINT { x: all.right - extent.cx - (6. * scale) as i32, y: all.top + ((6. - 18. * (1. - ease)) * scale) as i32 };
            unsafe {
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (ease * 255.) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                let _ = UpdateLayeredWindow(hwnd, None, Some(&at), Some(&extent), Some(sheet.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                if shown <= 0. { let _ = ShowWindow(hwnd, SW_HIDE); } else if !IsWindowVisible(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
            std::thread::sleep(Duration::from_millis(if shown < 1. || over.is_some() { 14 } else { 40 }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn its_buttons_are_where_they_are_drawn() {
        for (act, x, _) in BUTTONS { assert_eq!(hit(ROOM + x, ROOM + ROW), Some(act)); }
        assert!(hit(ROOM + 50., ROOM + 50.).is_none() && hit(0., 0.).is_none());
        let song = Song { title: "Golden Hours and everything that comes after them".into(), artist: "Lumen Park".into(), playing: true, duration: 200., volume: 45., accent: [255, 150, 160], liked: true, ..Default::default() };
        let cover: Cover = (2, vec![[250, 80, 90], [30, 60, 110], [30, 60, 110], [240, 230, 210]]);
        for (name, scale, song, now) in [("a", 2., song.clone(), Now { part: 0.3, ..Default::default() }), ("b", 2., Song { playing: false, liked: false, title: "तुम ही हो".into(), ..song.clone() }, Now { loud: true, over: Some(Act::Next), part: 0.3 })] {
            let c = paint(&song, now, (name != "b").then_some(&cover), scale);
            // Clear at its corners, solid in the middle, and nowhere brighter than it is solid.
            assert!(c.pixels[3] < 12 && c.pixels[(c.size[1] / 2 * c.size[0] + c.size[0] / 2) * 4 + 3] > 230);
            assert!(c.pixels.chunks_exact(4).all(|p| p[0].max(p[1]).max(p[2]) <= p[3].saturating_add(1)));
            if std::env::var_os("OVERLAY_PICTURE").is_some() {
                let pixels = c.pixels.chunks_exact(4).flat_map(|p| { let a = 1. - p[3] as f32 / 255.; [p[2], p[1], p[0]].map(|v| (v as f32 + 120. * a) as u8) }).collect();
                image::RgbImage::from_raw(c.size[0] as u32, c.size[1] as u32, pixels).unwrap().save(format!("/tmp/hud-{name}.png")).unwrap();
            }
        }
    }
}
