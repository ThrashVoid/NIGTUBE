//! Where the window is, and whether it is maximized: kept for the next time SkewPlay opens.
use serde::{Deserialize, Serialize};

/// The window's place while it isn't maximized, in pixels, and whether it is.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32, pub maximized: bool }

/// How far a window may reach past the screen's edge: Windows' own invisible borders do.
const SLACK: i32 = 16;

impl Place {
    /// What was saved, if it is a window at all.
    pub fn load(preferences: &serde_json::Value) -> Option<Self> {
        let place: Self = serde_json::from_value(preferences["window"].clone()).ok()?;
        ([place.left, place.top, place.right, place.bottom].iter().all(|v| v.abs() < 100_000) && place.right - place.left > 100 && place.bottom - place.top > 60).then_some(place)
    }
    /// For a first start: maximized, and clearly smaller than the screen when it is not.
    pub fn first(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        let (x, y) = ((right - left) / 10, (bottom - top) / 10);
        Self { left: left + x, top: top + y, right: right - x, bottom: bottom - y, maximized: true }
    }
    /// The same place, moved and shrunk as far as it takes to be on a screen from `left`, `top`
    /// to `right`, `bottom`: the one it was on may be gone or smaller now.
    pub fn within(self, left: i32, top: i32, right: i32, bottom: i32) -> Self {
        if self.left >= left - SLACK && self.top >= top - SLACK && self.right <= right + SLACK && self.bottom <= bottom + SLACK { return self; }
        let (w, h) = ((self.right - self.left).min(right - left), (self.bottom - self.top).min(bottom - top));
        let (x, y) = (self.left.clamp(left, right - w), self.top.clamp(top, bottom - h));
        Self { left: x, top: y, right: x + w, bottom: y + h, ..self }
    }
}

/// Whether one place on the screen, `[left, top, right, bottom]`, hides all of another.
#[cfg_attr(not(windows), allow(dead_code))]
fn covers(over: [i32; 4], own: [i32; 4]) -> bool {
    own[2] > own[0] && own[3] > own[1] && over[0] <= own[0] && over[1] <= own[1] && over[2] >= own[2] && over[3] >= own[3]
}

#[cfg(all(windows, feature = "desktop"))]
pub use real::*;

#[cfg(all(windows, feature = "desktop"))]
mod real {
    use super::Place;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub fn handle(window: &impl HasWindowHandle) -> Option<HWND> {
        match window.window_handle().ok()?.as_raw() { RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)), _ => None }
    }
    /// How long to wait before the next drawing of a window that nobody can see: one under another
    /// that fills its place, on another virtual desktop, or behind the lock screen. A message to
    /// the window ends the wait at once, so it is there the moment it is brought back.
    pub fn rest_unseen(hwnd: HWND) {
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
        let cloaked = |w: HWND| { let mut on = 0u32; unsafe { DwmGetWindowAttribute(w, DWMWA_CLOAKED, &mut on as *mut _ as *mut _, 4) }.is_ok() && on != 0 };
        let covered = || unsafe {
            let front = GetForegroundWindow();
            if front.is_invalid() || front == hwnd { return false; }
            let (mut own, mut over, mut process) = (RECT::default(), RECT::default(), 0);
            GetWindowThreadProcessId(front, Some(&mut process));
            if process == std::process::id() || !IsWindowVisible(front).as_bool() || IsIconic(front).as_bool() || cloaked(front) { return false; }
            // Some windows let what is under them show through.
            if GetWindowLongW(front, GWL_EXSTYLE) as u32 & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) != 0 { return false; }
            // The size that shows, without the invisible borders.
            let bounds = |w: HWND, r: &mut RECT| DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, r as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_ok();
            bounds(front, &mut over) && bounds(hwnd, &mut own) && super::covers([over.left, over.top, over.right, over.bottom], [own.left, own.top, own.right, own.bottom])
        };
        // Asked twice a second at most, and never while the window is the one in use.
        thread_local!(static LOCKED: std::cell::Cell<(Option<std::time::Instant>, bool)> = const { std::cell::Cell::new((None, false)) });
        if unsafe { GetForegroundWindow() } == hwnd { return; }
        let (at, mut locked) = LOCKED.get();
        if at.is_none_or(|t| t.elapsed().as_millis() > 500) { locked = crate::lockscreen::system::locked(); LOCKED.set((Some(std::time::Instant::now()), locked)); }
        let long = if locked { 1000 } else if cloaked(hwnd) || covered() { 400 } else { return };
        unsafe { MsgWaitForMultipleObjects(None, false, long, QS_INPUT | QS_POSTMESSAGE | QS_SENDMESSAGE | QS_HOTKEY); }
    }
    fn placement() -> WINDOWPLACEMENT { WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() } }
    /// The part of a screen that the taskbar leaves, and the same in the coordinates of a placement,
    /// which start at that part's corner.
    fn area(monitor: HMONITOR) -> Option<(RECT, RECT)> {
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() { return None; }
        let (whole, work) = (info.rcMonitor, info.rcWork);
        Some((work, RECT { left: whole.left, top: whole.top, right: whole.left + work.right - work.left, bottom: whole.top + work.bottom - work.top }))
    }
    /// Where the window is now. `None` while it fills the screen or has no proper place yet.
    pub fn now(hwnd: HWND) -> Option<Place> {
        let mut p = placement();
        unsafe {
            GetWindowPlacement(hwnd, &mut p).ok()?;
            if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0 { return None; }
        }
        let r = p.rcNormalPosition;
        if r.left < -15_000 { return None; }
        let minimized = p.showCmd == SW_SHOWMINIMIZED.0 as u32;
        let maximized = if minimized { p.flags.contains(WPF_RESTORETOMAXIMIZED) } else { unsafe { IsZoomed(hwnd) }.as_bool() };
        Some(Place { left: r.left, top: r.top, right: r.right, bottom: r.bottom, maximized })
    }
    /// Puts the window at `place` or its first one, on a screen that is there. A window that is
    /// not to be shown yet stays hidden.
    pub fn put(hwnd: HWND, place: Option<Place>, show: bool) {
        unsafe {
            let monitor = match place {
                Some(p) => MonitorFromRect(&RECT { left: p.left, top: p.top, right: p.right, bottom: p.bottom }, MONITOR_DEFAULTTONEAREST),
                None => MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
            };
            let Some((work, a)) = area(monitor) else { return };
            let place = place.map_or_else(|| Place::first(a.left, a.top, a.right, a.bottom), |p| p.within(a.left, a.top, a.right, a.bottom));
            let mut p = placement();
            let _ = GetWindowPlacement(hwnd, &mut p);
            p.flags = Default::default();
            p.rcNormalPosition = RECT { left: place.left, top: place.top, right: place.right, bottom: place.bottom };
            p.showCmd = match (show, place.maximized) { (false, _) => SW_HIDE, (true, true) => SW_SHOWMAXIMIZED, (true, false) => SW_SHOWNORMAL }.0 as u32;
            let _ = SetWindowPlacement(hwnd, &p);
            // On a screen of another scale the window is resized on arrival: once there, it isn't.
            if now(hwnd) != Some(place) { let _ = SetWindowPlacement(hwnd, &p); }
            // A window that is maximized already stays on its screen, so it is taken to the other one.
            let here = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if place.maximized && here != monitor && IsZoomed(hwnd).as_bool() {
                let Some((from, _)) = area(here) else { return };
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r).is_err() { return; }
                let (x, y) = (work.left + r.left - from.left, work.top + r.top - from.top);
                let _ = SetWindowPos(hwnd, None, x, y, work.right + r.right - from.right - x, work.bottom + r.bottom - from.bottom - y, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const P: Place = Place { left: 100, top: 80, right: 1300, bottom: 900, maximized: false };
    #[test]
    fn a_window_comes_back_where_it_was() {
        assert_eq!(P.within(0, 0, 1920, 1040), P);
        let snapped = Place { left: -7, right: 960, ..P };
        assert_eq!(snapped.within(0, 0, 1920, 1040), snapped, "Windows' borders reach past the edge");
        assert_eq!(Place::load(&serde_json::json!({ "window": P })), Some(P));
    }
    #[test]
    fn a_window_on_a_screen_that_is_gone_is_brought_back() {
        let gone = Place { left: 2100, right: 3300, maximized: true, ..P };
        assert_eq!(gone.within(0, 0, 1920, 1040), Place { left: 720, right: 1920, maximized: true, ..P });
        assert_eq!(P.within(0, 0, 1000, 600), Place { left: 0, top: 0, right: 1000, bottom: 600, maximized: false });
    }
    #[test]
    fn a_window_is_hidden_only_by_one_that_fills_its_place() {
        let own = [100, 80, 1300, 900];
        assert!(covers([0, 0, 1920, 1040], own) && covers(own, own));
        assert!(!covers([0, 0, 1299, 1040], own) && !covers([0, 0, 1920, 1040], [0; 4]));
    }
    #[test]
    fn nonsense_is_not_a_place() {
        for bad in [serde_json::json!({}), serde_json::json!({"window": {"left": 5}}), serde_json::json!({"window": Place { right: 100, ..P }}), serde_json::json!({"window": Place { left: -200_000, ..P }})] { assert_eq!(Place::load(&bad), None); }
        let first = Place::first(0, 0, 1536, 824);
        assert!(first.maximized && first.right - first.left < 1300 && first.bottom - first.top < 700);
    }
}
