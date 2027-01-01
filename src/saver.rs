//! Full-screen lyrics in place of a blank, locked PC. Windows lets no program draw on its lock
//! screen, but it has a place of its own for this: a screen saver, which covers the screen, runs
//! apart from the desktop, and asks for the password when it ends. So SkewPlay can be that screen
//! saver. Windows starts a second, small copy of it with `/s`, which shows what the player writes
//! down about the song (`now.json`) and ends at a key or a move of the mouse.
//! Started with `/w` and the number of a window, it fills that one instead and leaves keys and mouse
//! alone: so Skew shows it behind the icons of the desktop.
use crate::model::{Snapshot, Track};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How Windows starts a screen saver, if it did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask { Show, Peek, Options, /** In another program's window. */ Desk }
fn read(first: &str) -> Option<Ask> {
    // "/p 12345", "/c:12345", and with a dash.
    let rest = first.strip_prefix(['/', '-'])?;
    match rest.split(':').next()?.to_ascii_lowercase().as_str() { "s" => Some(Ask::Show), "p" => Some(Ask::Peek), "c" => Some(Ask::Options), "w" => Some(Ask::Desk), _ => None }
}
pub fn asked() -> Option<Ask> {
    static ASK: std::sync::OnceLock<Option<Ask>> = std::sync::OnceLock::new();
    *ASK.get_or_init(|| if cfg!(target_arch = "wasm32") { None } else { std::env::args().nth(1).and_then(|a| read(&a)) })
}
/// Whether this copy only shows lyrics on a resting PC.
pub fn on() -> bool { matches!(asked(), Some(Ask::Show | Ask::Desk)) }
/// The window it is to fill, as a wallpaper.
pub fn desk() -> Option<isize> { if asked() != Some(Ask::Desk) { return None; } std::env::args().nth(2)?.parse().ok().filter(|h| *h != 0) }

/// What the player last wrote down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told { pub track: Track, pub playing: bool, pub position: f64, pub at: f64, pub duration: f64, pub speed: f64, pub shift: f64 }
impl Told {
    fn read(v: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| v[key].as_str().unwrap_or_default().to_owned();
        let number = |key: &str| v[key].as_f64().filter(|n| n.is_finite()).unwrap_or(0.);
        let id = text("id");
        if id.is_empty() { return None; }
        Some(Self {
            track: Track { id, title: text("title"), artist: text("artist"), image: text("image"), ..Default::default() },
            playing: v["playing"] == true, position: number("position"), at: number("at"), duration: number("duration"), speed: if number("speed") > 0. { number("speed") } else { 1. }, shift: number("lyricsOffset"),
        })
    }
    /// Where the song is at a moment, unless it must have ended long ago or has been paused for
    /// so long that nobody listens any more.
    fn place(&self, now: f64) -> Option<f64> {
        let since = (now - self.at).max(0.);
        if !self.playing { return (since < 600.).then_some(self.position); }
        let place = self.position + since * self.speed;
        if self.duration > 0. && place > self.duration + 20. { return None; }
        Some(if self.duration > 0. { place.min(self.duration) } else { place })
    }
}

pub struct Saver { began: Instant, pointer: Option<(f32, f32)>, told: Option<Told>, changed: Option<SystemTime>, looked: Option<Instant>, words: Option<SystemTime> }
impl Default for Saver { fn default() -> Self { Self { began: Instant::now(), pointer: None, told: None, changed: None, looked: None, words: None } } }
impl Saver {
    /// What to show now, and how far the words are ahead of the song.
    pub fn snapshot(&mut self, file: &std::path::Path) -> (Snapshot, f64) {
        if self.looked.is_none_or(|l| l.elapsed() > Duration::from_millis(150)) {
            self.looked = Some(Instant::now());
            let changed = std::fs::metadata(file).and_then(|m| m.modified()).ok();
            if changed != self.changed || changed.is_none() {
                self.changed = changed;
                self.told = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).and_then(|v| Told::read(&v));
            }
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |t| t.as_secs_f64());
        let Some((told, place)) = self.told.as_ref().and_then(|t| Some((t, t.place(now)?))) else { return Default::default() };
        let mut shown = Snapshot { current: Some(told.track.clone()), playing: told.playing, position: place, position_at: Some(Instant::now()), duration: told.duration, ..Default::default() };
        shown.audio.shape.speed = told.speed as f32;
        (shown, told.shift)
    }
    /// Whether the song's words were saved anew since this was asked last.
    pub fn newer(&mut self, saved: Option<SystemTime>) -> bool { saved != std::mem::replace(&mut self.words, saved) }
    /// Whether someone is back: a key, a button, the wheel, or more than a nudge of the mouse.
    pub fn disturbed(&mut self, ctx: &eframe::egui::Context) -> bool {
        use eframe::egui::Event;
        if asked() == Some(Ask::Desk) { return false; }
        // The keys that started it are still being let go.
        let settling = self.began.elapsed() < Duration::from_millis(700);
        ctx.input(|i| i.events.iter().any(|e| match e {
            Event::Key { pressed: true, .. } | Event::PointerButton { pressed: true, .. } | Event::MouseWheel { .. } | Event::Touch { .. } | Event::Text(_) => !settling,
            Event::PointerMoved(p) => {
                if settling || self.pointer.is_none() { self.pointer = Some((p.x, p.y)); return false; }
                self.pointer.is_some_and(|(x, y)| (p.x - x).hypot(p.y - y) > 14.)
            }
            _ => false,
        }))
    }
}

#[cfg(not(windows))]
pub fn awake(_: bool) {}
#[cfg(windows)]
pub use system::{awake, end_with, fill, is_ours, lock_now, set};
#[cfg(windows)]
mod system {
    use std::time::{Duration, Instant};
    use serde_json::{json, Value};
    use windows::core::{w, HSTRING, PCWSTR};
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::InvalidateRect;
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED};
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::UI::WindowsAndMessaging::*;

    const SC_SCREENSAVE: u32 = 0xF140;
    const DESKTOP: PCWSTR = w!("Control Panel\\Desktop");
    /// All that Windows keeps about its screen saver.
    const KEPT: [&str; 4] = ["SCRNSAVE.EXE", "ScreenSaveActive", "ScreenSaverIsSecure", "ScreenSaveTimeOut"];
    fn get(name: &str) -> Option<String> {
        let mut text = [0u16; 1024];
        let mut size = std::mem::size_of_val(&text) as u32;
        unsafe { RegGetValueW(HKEY_CURRENT_USER, DESKTOP, &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as *mut _), Some(&mut size)) }.ok().ok()?;
        Some(String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
    }
    fn put(name: &str, value: Option<&str>) {
        let name = HSTRING::from(name);
        unsafe {
            let _ = match value {
                Some(value) => { let text: Vec<u16> = value.encode_utf16().chain([0]).collect(); RegSetKeyValueW(HKEY_CURRENT_USER, DESKTOP, &name, REG_SZ.0, Some(text.as_ptr() as *const _), (text.len() * 2) as u32) }
                None => RegDeleteKeyValueW(HKEY_CURRENT_USER, DESKTOP, &name),
            };
        }
    }
    /// Tells Windows of what is written there, which it otherwise reads at the next sign-in.
    fn tell() {
        let number = |name| get(name).and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
        // Every open window is told, and a stuck one can take its time.
        std::thread::spawn(move || unsafe {
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVETIMEOUT, number("ScreenSaveTimeOut"), None, SPIF_SENDCHANGE);
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVESECURE, number("ScreenSaverIsSecure"), None, SPIF_SENDCHANGE);
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, number("ScreenSaveActive"), None, SPIF_SENDCHANGE);
        });
    }
    fn ours() -> Option<String> { Some(std::env::current_exe().ok()?.to_string_lossy().into_owned()) }
    /// Whether SkewPlay is this account's screen saver.
    pub fn is_ours() -> bool { get(KEPT[0]).zip(ours()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(&b)) }
    /// Makes SkewPlay the screen saver, or gives back what was there before. Returns what to keep
    /// for that.
    pub fn set(on: bool, before: &Value) -> Value {
        if on {
            let kept = if is_ours() { before.clone() } else { KEPT.iter().map(|k| (k.to_string(), json!(get(k)))).collect::<serde_json::Map<_, _>>().into() };
            let wait = get(KEPT[3]).and_then(|v| v.trim().parse::<u32>().ok()).filter(|v| (60..=3600).contains(v)).unwrap_or(300);
            let Some(exe) = ours() else { return kept };
            put(KEPT[0], Some(&exe)); put(KEPT[1], Some("1")); put(KEPT[2], Some("1")); put(KEPT[3], Some(&wait.to_string()));
            tell();
            return kept;
        }
        // Another one that was chosen since then stays.
        if is_ours() {
            for name in KEPT { put(name, before[name].as_str()); }
            tell();
        }
        Value::Null
    }
    fn running() -> bool {
        let mut on = windows::core::BOOL(0);
        unsafe { SystemParametersInfoW(SPI_GETSCREENSAVERRUNNING, 0, Some(&mut on as *mut _ as *mut _), Default::default()) }.is_ok() && on.as_bool()
    }
    /// Shows the lyrics at once and has the PC locked behind them. If Windows won't, the PC is
    /// locked without them.
    pub fn lock_now() {
        let _ = std::thread::Builder::new().name("lock".into()).spawn(|| unsafe {
            let borrowed = (!is_ours()).then(|| set(true, &Value::Null));
            let _ = SendMessageTimeoutW(GetDesktopWindow(), WM_SYSCOMMAND, WPARAM(SC_SCREENSAVE as usize), LPARAM(0), SMTO_ABORTIFHUNG, 2000, None);
            let asked = Instant::now();
            let mut came = false;
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let here = running();
                if here { came = true; } else if came || asked.elapsed() > Duration::from_secs(4) { break; }
            }
            crate::trace::log("lock", if came { "lyrics shown" } else { "Windows started no screen saver" });
            // In its first seconds a screen saver ends without a password; this always asks.
            let _ = LockWorkStation();
            if let Some(before) = borrowed { set(false, &before); }
        });
    }
    /// Puts this program's window into `parent` and keeps it as large. Gives whether it can be seen,
    /// or nothing when the other window is gone.
    pub fn fill(own: isize, parent: isize) -> Option<bool> {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
        let (own, parent) = (HWND(own as *mut _), HWND(parent as *mut _));
        unsafe {
            if !IsWindow(Some(parent)).as_bool() { return None; }
            // It was started off the screen, so it is placed once whatever its size.
            let new = GetAncestor(own, GA_PARENT) != parent;
            if new {
                SetWindowLongPtrW(own, GWL_STYLE, (WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN).0 as isize);
                SetWindowLongPtrW(own, GWL_EXSTYLE, WS_EX_NOACTIVATE.0 as isize);
                SetParent(own, Some(parent)).ok()?;
                // What is clicked is the desktop.
                let _ = EnableWindow(own, false);
                let _ = SetWindowSubclass(own, Some(resting), 1, 0);
                OWN.store(own.0 as isize, Relaxed);
            }
            let (mut room, mut now) = (RECT::default(), RECT::default());
            GetClientRect(parent, &mut room).ok()?;
            let _ = GetClientRect(own, &mut now);
            if new || (now.right, now.bottom) != (room.right, room.bottom) { let _ = SetWindowPos(own, None, 0, 0, room.right, room.bottom, SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW | SWP_FRAMECHANGED); }
            Some(IsWindowVisible(own).as_bool())
        }
    }
    /// This copy's window once it is in the other one, and the message that has it rest.
    static OWN: AtomicIsize = AtomicIsize::new(0);
    static RESTS: AtomicBool = AtomicBool::new(false);
    const REST: u32 = WM_APP + 71;
    /// Ends this copy with the window it is in. Windows destroys this one's along with it, so
    /// nothing in here would be asked again. And has it rest while it can't be seen.
    pub fn end_with(parent: isize) {
        let _ = std::thread::Builder::new().name("parent".into()).spawn(move || unsafe {
            while IsWindow(Some(HWND(parent as *mut _))).as_bool() {
                std::thread::sleep(Duration::from_millis(250));
                let own = HWND(OWN.load(Relaxed) as *mut _);
                if !own.is_invalid() && !IsWindowVisible(own).as_bool() && !RESTS.swap(true, Relaxed) && PostMessageW(Some(own), REST, WPARAM(0), LPARAM(0)).is_err() { RESTS.store(false, Relaxed); }
            }
            std::process::exit(0);
        });
    }
    /// Waits for messages here until the window can be seen again, as `tray` does for the player's
    /// own: winit's loop would spin, as a hidden window never gets the paint it asks for.
    unsafe extern "system" fn resting(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
        if msg != REST { return DefSubclassProc(hwnd, msg, wp, lp); }
        // Only to look again now and then.
        SetTimer(Some(hwnd), REST as usize, 200, None);
        let mut message = MSG::default();
        while IsWindow(Some(hwnd)).as_bool() && !IsWindowVisible(hwnd).as_bool() {
            match GetMessageW(&mut message, None, 0, 0).0 {
                0 => { PostQuitMessage(message.wParam.0 as i32); break; }
                -1 => break,
                _ => { let _ = TranslateMessage(&message); DispatchMessageW(&message); }
            }
        }
        let _ = KillTimer(Some(hwnd), REST as usize);
        let _ = InvalidateRect(Some(hwnd), None, false);
        RESTS.store(false, Relaxed);
        LRESULT(0)
    }
    /// Keeps the screen on while there is something to read.
    pub fn awake(on: bool) { unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_ways_of_asking() {
        assert_eq!(["/s", "/S", "-s", "/p", "/c:1234", "/w", "--hidden", "s", ""].map(read), [Some(Ask::Show), Some(Ask::Show), Some(Ask::Show), Some(Ask::Peek), Some(Ask::Options), Some(Ask::Desk), None, None, None]);
    }
    #[test]
    fn the_song_goes_on_between_two_notes() {
        let v = serde_json::json!({"id":"a","title":"Song","playing":true,"position":10.,"at":100.,"duration":60.,"speed":2.,"lyricsOffset":-0.1});
        let told = Told::read(&v).unwrap();
        assert_eq!((told.place(105.), told.place(90.), told.shift), (Some(20.), Some(10.), -0.1));
        assert_eq!(told.place(130.), Some(60.));
        assert_eq!(told.place(200.), None, "the player was closed");
        let paused = Told { playing: false, ..told };
        assert_eq!((paused.place(105.), paused.place(900.)), (Some(10.), None));
        assert!(Told::read(&serde_json::json!({"playing":false,"id":null})).is_none());
    }
}
