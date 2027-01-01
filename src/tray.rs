//! The icon by the clock: keeps SkewPlay playing with its window closed, one copy at a time,
//! and starting with Windows.
use crate::desktop::Action;
use crate::model::Snapshot;
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ExcludeClipRect, FillRect, GetStockObject, GetWindowDC, ReleaseDC, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_BINARY, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event { Opened, Quit, News, Media(Action) }

const SUBCLASS: usize = 0x4e4948;
const ICON: u32 = 1;
const TICK: usize = 0x4e49;
const CALLBACK: u32 = WM_APP + 0x4e;
const HIDE: u32 = WM_APP + 0x4f;
/// While the window is hidden: how often to look for something to do, and how often to keep the
/// song, the queue and the lock screen up to date regardless.
const LOOK: u32 = 50;
const REFRESH: Duration = Duration::from_millis(250);
/// Another copy asks the running one to show itself with this message.
fn show_message() -> u32 { unsafe { RegisterWindowMessageW(w!("NIGTUBE-SHOW")) } }

#[derive(Default)]
struct Look { wanted: bool, added: bool, tip: String, song: String, playing: bool }
struct Hook {
    hwnd: HWND,
    ctx: egui::Context,
    send: Box<dyn Fn(Event)>,
    icon: HICON,
    show: u32,
    taskbar_created: u32,
    look: RefCell<Look>,
    hidden: Cell<bool>,
    /// Started out of sight, so the window has no proper place yet.
    unplaced: Cell<Option<Option<crate::window::Place>>>,
    /// What Windows last showed for the icon was about new releases, which a click opens.
    news: Cell<bool>,
    /// The title bar is gone or going, for full screen.
    frameless: Cell<bool>,
    painted: Cell<Instant>,
    tried: Cell<Instant>,
    /// How often in a row the app did nothing when it should have.
    silent: Cell<u32>,
}
pub struct Tray(Rc<Hook>);

fn wide(to: &mut [u16], text: &str) {
    let mut n = 0;
    for c in text.chars() {
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        if n + units.len() >= to.len() { break; }
        to[n..n + units.len()].copy_from_slice(units);
        n += units.len();
    }
    to[n..].fill(0);
}
fn zero_ended(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }
/// `&` marks a shortcut letter in a menu, so a real one is doubled.
fn menu_text(text: &str) -> String {
    let mut short: String = text.chars().take(60).collect();
    if short.len() < text.len() { short.push('…'); }
    short.replace('&', "&&").replace('\t', " ")
}

impl Hook {
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: ICON, ..Default::default() }
    }
    /// Adds, changes or removes the icon so that it matches `look`.
    fn sync(&self) {
        let mut look = self.look.borrow_mut();
        let mut data = self.data();
        unsafe {
            if !look.wanted {
                if std::mem::take(&mut look.added) { let _ = Shell_NotifyIconW(NIM_DELETE, &data); }
                return;
            }
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            data.uCallbackMessage = CALLBACK;
            data.hIcon = self.icon;
            wide(&mut data.szTip, if look.tip.is_empty() { "SkewPlay" } else { &look.tip });
            if look.added && Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() { return; }
            // Right after signing in, the taskbar may not be there yet: `tick` tries again.
            self.tried.set(Instant::now());
            look.added = Shell_NotifyIconW(NIM_ADD, &data).as_bool();
            if look.added {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
        }
    }
    fn hide(&self) {
        if self.hidden.replace(true) { return; }
        // Not right now: the app asks for this while it paints.
        unsafe { let _ = PostMessageW(Some(self.hwnd), HIDE, WPARAM(0), LPARAM(0)); }
    }
    fn hide_now(&self) {
        if !self.hidden.get() { return; }
        self.painted.set(Instant::now());
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            // Windows sends hidden windows nothing to paint, which is what moves the app along.
            SetTimer(Some(self.hwnd), TICK, LOOK, None);
            // Waits for messages here until the window is back, as Windows does while a menu is open.
            // winit's own loop would spin: a paint it asks for never comes, but keeps it awake.
            let mut message = MSG::default();
            while self.hidden.get() && self.silent.get() < 40 {
                match GetMessageW(&mut message, None, 0, 0).0 {
                    0 => { PostQuitMessage(message.wParam.0 as i32); break; }
                    -1 => break,
                    _ => { let _ = TranslateMessage(&message); DispatchMessageW(&message); }
                }
            }
            self.silent.set(0);
        }
    }
    fn open(&self) {
        unsafe {
            let _ = EndMenu();
            if self.hidden.replace(false) { let _ = KillTimer(Some(self.hwnd), TICK); }
            if let Some(place) = self.unplaced.take() { crate::window::put(self.hwnd, place, true); }
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            // As the taskbar does it, so that winit hears of it too. A maximized window is maximized again.
            if IsIconic(self.hwnd).as_bool() { SendMessageW(self.hwnd, WM_SYSCOMMAND, Some(WPARAM(SC_RESTORE as usize)), None); }
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.ctx.request_repaint();
        (self.send)(Event::Opened);
    }
    fn tick(&self) {
        if !self.hidden.get() { return; }
        let retry = { let look = self.look.borrow(); look.wanted && !look.added } && self.tried.get().elapsed() > Duration::from_secs(3);
        if retry { self.sync(); }
        if self.ctx.has_requested_repaint() || self.painted.get().elapsed() >= REFRESH {
            self.painted.set(Instant::now());
            let before = self.ctx.cumulative_pass_nr();
            unsafe { SendMessageW(self.hwnd, WM_PAINT, None, None); }
            // After a crash or on the way out nothing is drawn: then winit's loop has to go on.
            self.silent.set(if self.ctx.cumulative_pass_nr() == before { self.silent.get() + 1 } else { 0 });
        }
    }
    fn menu(&self) {
        let (song, playing) = { let look = self.look.borrow(); (look.song.clone(), look.playing) };
        let some = !song.is_empty();
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else { return };
        let add = |id: usize, text: &str, on: bool| unsafe {
            let text = zero_ended(text);
            let _ = AppendMenuW(menu, if on { MF_STRING } else { MF_STRING | MF_GRAYED }, id, PCWSTR(text.as_ptr()));
        };
        let line = || unsafe { let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()); };
        add(9, &if some { menu_text(&song) } else { "Nothing playing".into() }, false);
        line();
        add(1, if playing { "Pause" } else { "Play" }, some);
        add(2, "Next song", some);
        add(3, "Previous song", some);
        line();
        add(4, "Open SkewPlay", true);
        add(5, "Quit SkewPlay", true);
        let chosen = unsafe {
            let _ = SetMenuDefaultItem(menu, 4, 0);
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // The menu closes on a click elsewhere only if this window is in front.
            let _ = SetForegroundWindow(self.hwnd);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, at.x, at.y, None, self.hwnd, None).0;
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            chosen
        };
        match chosen {
            1 => (self.send)(Event::Media(Action::Toggle)),
            2 => (self.send)(Event::Media(Action::Next)),
            3 => (self.send)(Event::Media(Action::Previous)),
            4 => self.open(),
            5 => (self.send)(Event::Quit),
            _ => {}
        }
    }
}

unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, data: usize) -> LRESULT {
    // Kept for as long as this takes: a paint can end the app, and the tray with it.
    Rc::increment_strong_count(data as *const Hook);
    let hook = Rc::from_raw(data as *const Hook);
    if msg == hook.show && msg != 0 { hook.open(); return LRESULT(0); }
    if msg == hook.taskbar_created && msg != 0 { hook.look.borrow_mut().added = false; hook.sync(); }
    match msg {
        HIDE => { hook.hide_now(); return LRESULT(0); }
        WM_TIMER if wp.0 == TICK => { hook.tick(); return LRESULT(0); }
        CALLBACK => {
            match (lp.0 & 0xffff) as u32 {
                // A click, or Enter with the icon selected; a double click also ends in one.
                NIN_SELECT | NIN_KEYSELECT => hook.open(),
                WM_CONTEXTMENU => hook.menu(),
                NIN_BALLOONUSERCLICK if hook.news.take() => { hook.open(); (hook.send)(Event::News); }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_STYLECHANGING if wp.0 as i32 == GWL_STYLE.0 => {
            let style = &*(lp.0 as *const STYLESTRUCT);
            let frameless = style.styleNew & WS_CAPTION.0 != WS_CAPTION.0;
            if frameless && !hook.frameless.replace(frameless) { cover_frame(hwnd); }
            hook.frameless.set(frameless);
        }
        // On the way into full screen Windows would draw the title bar of its classic look for a
        // moment (the first two messages are undocumented). On the way back nothing may be held
        // up: then the real title bar would stay away.
        WM_NCPAINT | WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME if hook.frameless.get() => return LRESULT(0),
        // -1 leaves the frame as it is and only passes on whether the window is in use.
        WM_NCACTIVATE if hook.frameless.get() => return DefSubclassProc(hwnd, msg, wp, LPARAM(-1)),
        WM_NCDESTROY => { let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS); }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
/// Under the title bar that can be seen, Windows keeps one of its classic look in the window's own
/// picture. It would show for a moment when the real one goes, so it is painted black before.
unsafe fn cover_frame(hwnd: HWND) {
    let (mut outer, mut inner, mut at) = (RECT::default(), RECT::default(), POINT::default());
    if GetWindowRect(hwnd, &mut outer).is_err() || GetClientRect(hwnd, &mut inner).is_err() || !ClientToScreen(hwnd, &mut at).as_bool() { return; }
    let dc = GetWindowDC(Some(hwnd));
    if dc.is_invalid() { return; }
    let (x, y) = (at.x - outer.left, at.y - outer.top);
    ExcludeClipRect(dc, x, y, x + inner.right, y + inner.bottom);
    FillRect(dc, &RECT { left: 0, top: 0, right: outer.right - outer.left, bottom: outer.bottom - outer.top }, HBRUSH(GetStockObject(BLACK_BRUSH).0));
    ReleaseDC(Some(hwnd), dc);
}
const WM_NCUAHDRAWCAPTION: u32 = 0xae;
const WM_NCUAHDRAWFRAME: u32 = 0xaf;
/// `NIN_SELECT` with the keyboard bit.
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;

/// The logo at the size the taskbar shows icons.
fn small_icon() -> Result<HICON, String> {
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSMICON).max(16) as u32, GetSystemMetrics(SM_CYSMICON).max(16) as u32) };
    let logo = crate::brand::icon();
    let logo = image::RgbaImage::from_raw(logo.width, logo.height, logo.rgba).ok_or("no logo")?;
    let mut pixels = image::imageops::resize(&logo, w, h, image::imageops::FilterType::Triangle).into_raw();
    for p in pixels.chunks_exact_mut(4) { p.swap(0, 2); }
    // Rows of the mask are padded to 16 bits; the pictures's own transparency decides, not the mask.
    let mask = vec![0u8; (w.div_ceil(16) * 2 * h) as usize];
    unsafe { CreateIcon(None, w as i32, h as i32, 1, 32, mask.as_ptr(), pixels.as_ptr()).map_err(|e| e.to_string()) }
}

impl Tray {
    pub fn new(cc: &eframe::CreationContext<'_>, unplaced: Option<Option<crate::window::Place>>, send: impl Fn(Event) + 'static) -> Result<Self, String> {
        let RawWindowHandle::Win32(handle) = cc.window_handle().map_err(|e| e.to_string())?.as_raw() else { return Err("Not a Windows window".into()) };
        let hwnd = HWND(handle.hwnd.get() as *mut _);
        let hook = Rc::new(Hook {
            hwnd, ctx: cc.egui_ctx.clone(), send: Box::new(send), icon: small_icon()?, show: show_message(),
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            look: Default::default(), hidden: Cell::new(false), unplaced: Cell::new(unplaced), news: Cell::new(false),
            frameless: Cell::new(false), painted: Cell::new(Instant::now()), tried: Cell::new(Instant::now()), silent: Cell::new(0),
        });
        if !unsafe { SetWindowSubclass(hwnd, Some(subclass), SUBCLASS, Rc::as_ptr(&hook) as usize) }.as_bool() { return Err("Could not listen to the window".into()); }
        Ok(Self(hook))
    }
    /// Shows the icon or takes it away. A hidden window always has one.
    pub fn show_icon(&self, on: bool) {
        let on = on || self.hidden();
        if std::mem::replace(&mut self.0.look.borrow_mut().wanted, on) != on { self.0.sync(); }
    }
    pub fn update(&self, s: &Snapshot) {
        let song = s.current.as_ref().map(|t| {
            let (title, _) = crate::lyrics::clean(t);
            let artist = crate::presentation::artist(t);
            if artist.is_empty() { title } else { format!("{title} – {artist}") }
        }).unwrap_or_default();
        let mut look = self.0.look.borrow_mut();
        look.playing = s.playing;
        if look.song == song { return; }
        look.tip = song.clone();
        look.song = song;
        if !look.added { return; }
        drop(look);
        self.0.sync();
    }
    pub fn hidden(&self) -> bool { self.0.hidden.get() }
    /// Whether there is an icon to come back by.
    pub fn there(&self) -> bool { self.0.look.borrow().added }
    pub fn hide(&self) { self.0.hide(); }
    /// Brings the window up, from wherever it is. The app that had the keyboard allows that only
    /// to the one whose shortcut was pressed.
    pub fn open(&self) { unsafe { let _ = PostMessageW(Some(self.0.hwnd), show_message(), WPARAM(0), LPARAM(0)); } }
    /// Says once where the window went.
    pub fn explain(&self) {
        self.say("SkewPlay is still here", "Click this icon to open it again, or right-click it to quit. Settings has a switch for this.");
        self.0.news.set(false);
    }
    /// A notification of Windows' own about new releases.
    pub fn tell(&self, title: &str, words: &str) { if self.there() { self.say(title, words); self.0.news.set(true); } }
    fn say(&self, title: &str, words: &str) {
        let mut data = self.0.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_NONE;
        wide(&mut data.szInfoTitle, title);
        wide(&mut data.szInfo, words);
        unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &data); }
    }
    pub fn remove(&self) {
        self.0.look.borrow_mut().wanted = false;
        self.0.sync();
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
        self.0.hidden.set(false);
        unsafe { let _ = RemoveWindowSubclass(self.0.hwnd, Some(subclass), SUBCLASS); }
    }
}
impl Drop for Hook { fn drop(&mut self) { unsafe { let _ = DestroyIcon(self.icon); } } }

/// Whether this copy may run. If another one does, that one shows its window (unless `quiet`).
/// One that is just closing is waited for.
pub fn only_copy(quiet: bool) -> bool {
    unsafe {
        // Held until this process ends, so it is never closed.
        let Ok(mutex) = CreateMutexW(None, false, w!("Local\\NIGTUBE-running")) else { return true };
        let free = |wait: u32| { let got = WaitForSingleObject(mutex, wait); got == WAIT_OBJECT_0 || got == WAIT_ABANDONED };
        if free(0) { return true; }
        if quiet { return false; }
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let _ = PostMessageW(Some(HWND_BROADCAST), show_message(), WPARAM(0), LPARAM(0));
        free(3000)
    }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("SkewPlay");
fn command() -> Option<String> { Some(format!("\"{}\" --hidden", std::env::current_exe().ok()?.display())) }
fn registered() -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = std::mem::size_of_val(&text) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as *mut _), Some(&mut size)) }.ok().ok()?;
    let length = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..length]))
}
pub fn starts_with_windows() -> bool { registered().is_some() }
pub fn start_with_windows(on: bool) -> Result<(), String> {
    if !on {
        let gone = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) };
        return if gone == ERROR_FILE_NOT_FOUND { Ok(()) } else { gone.ok().map_err(|e| e.message()) };
    }
    let text = zero_ended(&command().ok_or("SkewPlay can't tell where it is installed")?);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(text.as_ptr() as *const _), (text.len() * 2) as u32) }.ok().map_err(|e| e.message())
}
/// Carries "start with Windows" over from the app's old name, NIGTUBE, together with whether
/// Task Manager has it switched off.
fn adopt_old_start() {
    const OLD: PCWSTR = w!("NIGTUBE");
    const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, RUN, OLD, RRF_RT_REG_SZ, None, None, None).is_err() { return; }
        if registered().is_none() {
            let mut state = [0u8; 64];
            let mut size = state.len() as u32;
            if RegGetValueW(HKEY_CURRENT_USER, APPROVED, OLD, RRF_RT_REG_BINARY, None, Some(state.as_mut_ptr() as *mut _), Some(&mut size)).is_ok() {
                let _ = RegSetKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME, REG_BINARY.0, Some(state.as_ptr() as *const _), size);
            }
            // Kept under the old name if this fails, to try again next time.
            if start_with_windows(true).is_err() { return; }
        }
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, OLD);
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, OLD);
    }
}
/// After an update went to another folder, Windows has to start that one.
pub fn refresh_start() {
    adopt_old_start();
    if registered().is_some_and(|now| Some(now) != command()) { let _ = start_with_windows(true); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_and_odd_titles_fit() {
        let mut tip = [7u16; 8];
        wide(&mut tip, "abcdef🎵🎵");
        assert_eq!(String::from_utf16_lossy(&tip[..6]), "abcdef");
        assert_eq!(tip[6..], [0, 0], "half an emoji is no text");
        assert_eq!(menu_text("Me & You\tx"), "Me && You x");
        assert_eq!(menu_text(&"é".repeat(70)), "é".repeat(60) + "…");
    }
    #[test]
    fn starting_with_windows_can_be_turned_on_and_off() {
        let before = registered();
        start_with_windows(true).unwrap();
        assert!(starts_with_windows() && registered().unwrap().ends_with(".exe\" --hidden"));
        start_with_windows(false).unwrap();
        start_with_windows(false).unwrap();
        assert!(!starts_with_windows());
        if before.is_some() { start_with_windows(true).unwrap(); }
    }
    #[test]
    #[ignore = "changes what Windows starts at sign-in: for a test machine only"]
    fn starting_with_windows_survives_the_new_name() {
        let approved = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
        let old = w!("NIGTUBE");
        start_with_windows(false).unwrap();
        let text = zero_ended("\"C:\\old\\NIGTUBE.exe\" --hidden");
        let off = [3u8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, old, REG_SZ.0, Some(text.as_ptr() as *const _), (text.len() * 2) as u32).ok().unwrap();
            RegSetKeyValueW(HKEY_CURRENT_USER, approved, old, REG_BINARY.0, Some(off.as_ptr() as *const _), 12).ok().unwrap();
        }
        refresh_start();
        assert_eq!(registered(), command());
        let mut kept = [0u8; 12];
        let mut size = 12;
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, approved, NAME, RRF_RT_REG_BINARY, None, Some(kept.as_mut_ptr() as *mut _), Some(&mut size)).ok().unwrap();
            assert!(RegGetValueW(HKEY_CURRENT_USER, RUN, old, RRF_RT_REG_SZ, None, None, None).is_err());
        }
        assert_eq!(kept, off, "still switched off in Task Manager");
        start_with_windows(false).unwrap();
        refresh_start();
        assert!(!starts_with_windows(), "nothing to carry over, nothing added");
    }
}
