//! Lyrics on the desktop: the line being sung stands over every other window, also over games
//! that run in a window without a border, and lets clicks through to what is below. It has a
//! window and a thread of its own, so it goes on while SkewPlay's own window is closed.
#[cfg(windows)]
use crate::hold::Hold;
use crate::lyrics::Line;
use crate::singing::Singing;
#[cfg(windows)]
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Place {
    /// Its middle, as a share of the screen's width and height.
    pub x: f32,
    pub y: f32,
    /// Height of the letters for a screen 1080 pixels high.
    pub size: f32,
}
impl Default for Place { fn default() -> Self { Self { x: 0.5, y: 0.86, size: 38. } } }

/// What it shows, and how.
#[derive(Clone, Default)]
pub struct Words {
    pub id: String,
    /// The song's name and artist, for its start.
    pub name: String,
    pub lines: Vec<Line>,
    /// What stands under each line: how it is read, or what it means.
    pub under: Vec<String>,
    /// Seconds the words are ahead of the song.
    pub offset: f64,
    pub sung: [u8; 3],
    pub rest: [u8; 3],
    pub place: Place,
    /// It can be dragged, and shows where it is.
    pub moving: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shown { pub text: String, pub under: String, /** Letters sung so far. */ pub reached: f32, /** From 0 to 1. */ pub clear: f32, line: usize }

/// Seconds a line comes in, and how long it stays after its last word.
const COMES: f64 = 0.22;
const STAYS: f64 = 2.5;

impl Words {
    /// What there is to see at a moment of the song.
    pub fn at(&self, song: f64) -> Option<Shown> {
        let time = song + self.offset;
        let named = || (song < 5. && !self.name.is_empty()).then(|| Shown { text: self.name.clone(), under: String::new(), reached: f32::MAX, clear: ((song / COMES).min((5. - song) / COMES)).clamp(0., 1.) as f32, line: usize::MAX });
        let Some(i) = crate::lyrics::active_index(&self.lines, time) else { return named() };
        let line = &self.lines[i];
        if line.text.trim().is_empty() { return None; }
        let next = self.lines.get(i + 1).map(|n| n.time);
        let pace = Singing::of(line, next);
        let since = time - line.time;
        // It leaves as the next one comes, and after a while when none does.
        let end = (pace.length as f64 + STAYS).min(next.map_or(f64::MAX, |n| n - line.time));
        let clear = (since / COMES).min((end - since) / COMES).clamp(0., 1.) as f32;
        (clear > 0.).then(|| Shown { text: line.text.trim().into(), under: self.under.get(i).cloned().unwrap_or_default(), reached: pace.reached(since as f32), clear, line: i })
    }
}

/// A letter's picture and where it goes.
pub struct Stamp { pub letter: usize, pub at: [i32; 2], pub size: [usize; 2], /** How much of each pixel it covers, or its own colours. */ pub cover: Vec<u8>, pub painted: bool }

/// A line drawn once, to be coloured as it is sung.
pub struct Card { pub size: [usize; 2], shade: Vec<u8>, stamps: Vec<(Stamp, bool)> }
impl Card {
    pub fn new(shown: &Shown, size: f32, most: f32) -> Self {
        let edge = (size * 0.55).ceil();
        let mut rows = Vec::new();
        let (main, [w, h]) = crate::script::stamps(&shown.text, size, most - 2. * edge);
        rows.push((main, w, h, true));
        for part in shown.under.lines().filter(|l| !l.trim().is_empty()) { let (s, [w, h]) = crate::script::stamps(part, size * 0.56, most - 2. * edge); rows.push((s, w, h, false)); }
        let wide = rows.iter().map(|r| r.1).fold(0., f32::max);
        let tall: f32 = rows.iter().map(|r| r.2).sum();
        let whole = [(wide + 2. * edge).ceil() as usize, (tall + 2. * edge).ceil() as usize];
        let mut y = edge;
        let mut stamps = Vec::new();
        for (row, w, h, main) in rows {
            let x = (whole[0] as f32 - w) * 0.5;
            for mut s in row { s.at[0] += x.round() as i32; s.at[1] += y.round() as i32; stamps.push((s, main)); }
            y += h;
        }
        // A soft dark halo, so that it can be read on anything.
        let mut shade = vec![0f32; whole[0] * whole[1]];
        for (s, _) in &stamps { each(s, whole, |at, a, _| shade[at] = shade[at].max(a as f32 / 255.)); }
        let r = (size * 0.10).round().max(1.) as usize;
        for _ in 0..3 { blur(&mut shade, whole, r); }
        let shade = shade.into_iter().map(|a| ((1. - (-3.2 * a).exp()) * 200.) as u8).collect();
        Self { size: whole, shade, stamps }
    }
    /// The picture, blue first and premultiplied, as Windows wants it.
    pub fn paint(&self, reached: f32, sung: [u8; 3], rest: [u8; 3], frame: bool, out: &mut Vec<u8>) {
        out.clear();
        for &a in &self.shade { let a = if frame { a.max(120) } else { a }; out.extend([0, 0, 0, a]); }
        for (s, main) in &self.stamps {
            let t = if *main { ((reached - s.letter as f32) / 1.2 + 0.5).clamp(0., 1.) } else { 0. };
            let tone: [f32; 3] = std::array::from_fn(|i| { let dim = if *main { rest[i] as f32 } else { rest[i] as f32 * 0.86 }; dim + (sung[i] as f32 - dim) * t });
            each(s, self.size, |at, a, own| {
                let a = a as f32 / 255.;
                let p = &mut out[at * 4..at * 4 + 4];
                let colour = own.map_or([tone[2] * a, tone[1] * a, tone[0] * a], |o| [o[2] as f32, o[1] as f32, o[0] as f32]);
                for c in 0..3 { p[c] = (colour[c] + p[c] as f32 * (1. - a)).round().min(255.) as u8; }
                p[3] = (a * 255. + p[3] as f32 * (1. - a)).round().min(255.) as u8;
            });
        }
    }
}
/// Every pixel of a stamp that lies on a card: which one, how covered, and its own colour.
fn each(s: &Stamp, whole: [usize; 2], mut with: impl FnMut(usize, u8, Option<[u8; 3]>)) {
    for y in 0..s.size[1] { for x in 0..s.size[0] {
        let (cx, cy) = (s.at[0] + x as i32, s.at[1] + y as i32);
        if cx < 0 || cy < 0 || cx as usize >= whole[0] || cy as usize >= whole[1] { continue; }
        let n = y * s.size[0] + x;
        let (a, own) = if s.painted { let p = &s.cover[n * 4..n * 4 + 4]; (p[3], Some([p[0], p[1], p[2]])) } else { (s.cover[n], None) };
        if a > 0 { with(cy as usize * whole[0] + cx as usize, a, own); }
    } }
}
/// Spreads light or shade evenly over `r` pixels each way.
fn blur(all: &mut [f32], [w, h]: [usize; 2], r: usize) {
    let mut line = vec![0f32; w.max(h)];
    let mut run = |start: usize, step: usize, n: usize| {
        for (i, v) in line[..n].iter_mut().enumerate() { *v = all[start + i * step]; }
        let mut sum: f32 = line[..r.min(n)].iter().sum();
        for i in 0..n {
            if i + r < n { sum += line[i + r]; }
            if i > r { sum -= line[i - r - 1]; }
            all[start + i * step] = (sum / (2 * r + 1) as f32).max(0.);
        }
    };
    for y in 0..h { run(y * w, 1, w); }
    for x in 0..w { run(x, w, h); }
}

#[cfg(windows)]
type Shared = Arc<(Mutex<Option<Arc<Words>>>, Condvar)>;
#[cfg(windows)]
pub struct Overlay { shared: Shared, moved: Arc<Mutex<Option<(f32, f32)>>> }
#[cfg(windows)]
impl Overlay {
    /// `own`: SkewPlay's window. While that is in front it shows the lyrics itself.
    pub fn new(own: isize) -> Self {
        let (shared, moved) = (Shared::default(), Arc::new(Mutex::new(None)));
        let (ours, told) = (shared.clone(), moved.clone());
        let _ = std::thread::Builder::new().name("desktop lyrics".into()).spawn(move || if let Err(e) = system::run(own, &ours, &told) { crate::trace::log("overlay", e) });
        Self { shared, moved }
    }
    pub fn show(&self, words: Option<Words>) { *self.shared.0.hold() = words.map(Arc::new); self.shared.1.notify_all(); }
    /// Where it was dragged to since the last time this was asked.
    pub fn moved(&self) -> Option<(f32, f32)> { self.moved.hold().take() }
}

#[cfg(windows)]
pub(crate) mod system {
    use super::*;
    use std::{cell::Cell, time::{Duration, Instant}};
    use windows::core::{w, Result};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    thread_local! { static DROPPED: Cell<bool> = const { Cell::new(false) }; }
    unsafe extern "system" fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            // All of it can be taken hold of, when it lets the mouse have it at all.
            WM_NCHITTEST => LRESULT(HTCAPTION as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_EXITSIZEMOVE => { DROPPED.set(true); LRESULT(0) }
            _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
    }
    pub(crate) fn screen(near: HWND) -> RECT {
        unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(near, MONITOR_DEFAULTTOPRIMARY), &mut info);
            info.rcMonitor
        }
    }
    /// A picture Windows can lay over the others.
    pub(crate) struct Sheet { pub dc: HDC, bitmap: HBITMAP, old: HGDIOBJ, pub bits: *mut u8, pub size: [usize; 2] }
    impl Sheet {
        pub fn new(size: [usize; 2]) -> Result<Self> {
            unsafe {
                let dc = CreateCompatibleDC(None);
                let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size[0] as i32, biHeight: -(size[1] as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
                let mut bits = std::ptr::null_mut();
                let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).inspect_err(|_| { let _ = DeleteDC(dc); })?;
                let old = SelectObject(dc, bitmap.into());
                Ok(Self { dc, bitmap, old, bits: bits.cast(), size })
            }
        }
    }
    impl Drop for Sheet { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bitmap.into()); let _ = DeleteDC(self.dc); } } }

    pub fn run(own: isize, shared: &Shared, moved: &Mutex<Option<(f32, f32)>>) -> Result<()> {
        let own = HWND(own as *mut _);
        let class = WNDCLASSW { lpfnWndProc: Some(handle), lpszClassName: w!("SkewPlayLyrics"), hCursor: unsafe { LoadCursorW(None, IDC_SIZEALL)? }, ..Default::default() };
        unsafe { RegisterClassW(&class); }
        let mut window: Option<HWND> = None;
        let mut seen = false;
        let (mut card, mut sheet, mut pixels): (Option<(Shown, f32, [usize; 2], Card)>, Option<Sheet>, Vec<u8>) = (None, None, Vec::new());
        let mut painted: Option<(f32, [u8; 3], bool)> = None;
        let mut above = Instant::now();
        // While paused it stays a moment and then makes room.
        let mut last = (f64::MIN, Instant::now());
        loop {
            let words = {
                let mut s = shared.0.hold();
                while s.is_none() && !seen { s = shared.1.wait(s).unwrap_or_else(|e| e.into_inner()); }
                s.clone()
            };
            let hwnd = match window { Some(h) => h, None => {
                let h = unsafe { CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("SkewPlayLyrics"), w!("SkewPlay lyrics"), WS_POPUP, 0, 0, 1, 1, None, None, None, None)? };
                window = Some(h);
                // Opens the fonts now, and not when the first line is due.
                crate::script::stamps("a", 30., 100.);
                h
            } };
            unsafe {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&message); DispatchMessageW(&message); }
            }
            let moving = words.as_ref().is_some_and(|w| w.moving);
            let now = words.as_ref().and_then(|w| {
                let (id, song) = crate::native::place();
                if (song - last.0).abs() > 0.001 { last = (song, Instant::now()); }
                if moving { return Some(w.at(song).filter(|s| id == w.id && s.clear > 0.9).unwrap_or_else(|| Shown { text: "Drag the lyrics where you want them".into(), under: String::new(), reached: 9., clear: 1., line: usize::MAX - 1 })); }
                if id != w.id || last.1.elapsed() > Duration::from_secs(3) || unsafe { GetForegroundWindow() } == own { return None; }
                w.at(song)
            });
            let (Some(words), Some(now)) = (words, now) else {
                if std::mem::take(&mut seen) { unsafe { let _ = ShowWindow(hwnd, SW_HIDE); } }
                std::thread::sleep(Duration::from_millis(60));
                continue;
            };
            let all = screen(hwnd);
            let (wide, tall) = ((all.right - all.left) as f32, (all.bottom - all.top) as f32);
            let size = (words.place.size * tall / 1080.).clamp(12., 160.);
            if card.as_ref().is_none_or(|(s, z, a, _)| s.line != now.line || s.text != now.text || s.under != now.under || *z != size || *a != [wide as usize, tall as usize]) {
                let made = Card::new(&now, size, wide * 0.92);
                if sheet.as_ref().is_none_or(|s| s.size != made.size) { sheet = Some(Sheet::new(made.size)?); }
                card = Some((now.clone(), size, [wide as usize, tall as usize], made));
                painted = None;
            }
            let (Some((_, _, _, card)), Some(sheet)) = (&card, &sheet) else { continue };
            let reached = (now.reached.min(1e4) * 12.).round() / 12.;
            let changed = painted != Some((reached, words.sung, moving));
            if changed {
                card.paint(reached, words.sung, words.rest, moving, &mut pixels);
                unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), sheet.bits, pixels.len().min(sheet.size[0] * sheet.size[1] * 4)); }
                painted = Some((reached, words.sung, moving));
            }
            let size = SIZE { cx: card.size[0] as i32, cy: card.size[1] as i32 };
            if DROPPED.replace(false) {
                let mut r = RECT::default();
                unsafe { let _ = GetWindowRect(hwnd, &mut r); }
                let at = (((r.left + r.right) as f32 * 0.5 - all.left as f32) / wide, ((r.top + r.bottom) as f32 * 0.5 - all.top as f32) / tall);
                *moved.hold() = Some((at.0.clamp(0.03, 0.97), at.1.clamp(0.03, 0.97)));
                crate::native::redraw();
                std::thread::sleep(Duration::from_millis(120));
                continue;
            }
            let at = POINT { x: all.left + (words.place.x * wide) as i32 - size.cx / 2, y: all.top + ((words.place.y * tall) as i32 - size.cy / 2).clamp(0, (tall as i32 - size.cy).max(0)) };
            unsafe {
                let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
                let wanted = if moving { style & !(WS_EX_TRANSPARENT.0 as i32) } else { style | WS_EX_TRANSPARENT.0 as i32 };
                if style != wanted { SetWindowLongW(hwnd, GWL_EXSTYLE, wanted); }
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (now.clear * now.clear * (3. - 2. * now.clear) * 255.) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                let _ = UpdateLayeredWindow(hwnd, None, Some(&at), Some(&size), Some(sheet.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                if !std::mem::replace(&mut seen, true) { let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE); }
                // A game that comes up puts itself above everything once.
                if above.elapsed() > Duration::from_secs(1) { above = Instant::now(); let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
            }
            std::thread::sleep(Duration::from_millis(if changed || now.clear < 1. { 14 } else { 30 }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words() -> Words {
        let line = |time, text: &str| Line { time, text: text.into(), ..Default::default() };
        Words { id: "a".into(), name: "Song · Someone".into(), lines: vec![line(10., "Hold the golden hour"), line(14., "A little longer"), line(18., "")], under: vec!["Meaning".into()], sung: [250, 180, 60], rest: [240, 240, 244], ..Default::default() }
    }
    #[test]
    fn each_line_comes_and_goes() {
        let w = words();
        assert_eq!(w.at(1.).unwrap().text, "Song · Someone");
        assert!(w.at(7.).is_none(), "nothing before the words");
        let a = w.at(11.).unwrap();
        assert!(a.text == "Hold the golden hour" && a.under == "Meaning" && a.clear == 1. && a.reached > 1.);
        assert!(w.at(13.9).is_none_or(|s| s.clear < 0.6) && w.at(14.05).unwrap().clear < 0.5 && w.at(19.).is_none());
    }
    #[test]
    fn a_line_is_drawn_and_fills_with_colour() {
        for text in ["Hold the golden hour", "तुम ही हो"] {
            let shown = Shown { text: text.into(), under: "Meaning".into(), reached: 0., clear: 1., line: 0 };
            let card = Card::new(&shown, 40., 900.);
            let mut before = Vec::new();
            let mut after = Vec::new();
            card.paint(-9., [250, 20, 20], [240, 240, 240], false, &mut before);
            card.paint(99., [250, 20, 20], [240, 240, 240], false, &mut after);
            assert!(before.len() == card.size[0] * card.size[1] * 4 && card.size[0] > 60 && card.size[0] <= 900 && card.size[1] > 50, "{:?}", card.size);
            let red = |p: &[u8]| p.chunks_exact(4).filter(|p| p[2] > 180 && p[0] < 60).count();
            assert!(red(&before) == 0 && red(&after) > 100);
            // Nothing is brighter than it is solid, and the edges are clear.
            assert!(after.chunks_exact(4).all(|p| p[0].max(p[1]).max(p[2]) <= p[3]) && after[3] < 30);
            if std::env::var_os("OVERLAY_PICTURE").is_some() {
                let pixels: Vec<u8> = { let mut p = Vec::new(); card.paint(9., [250, 180, 60], [244, 244, 248], false, &mut p); p.chunks_exact(4).flat_map(|p| { let a = 1. - p[3] as f32 / 255.; [p[2], p[1], p[0]].map(|c| (c as f32 + 150. * a) as u8) }).collect() };
                image::RgbImage::from_raw(card.size[0] as u32, card.size[1] as u32, pixels).unwrap().save(format!("/tmp/overlay-{}.png", text.len())).unwrap();
            }
        }
    }
}
