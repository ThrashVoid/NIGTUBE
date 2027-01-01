//! Shortcuts that work in any app: Windows tells SkewPlay of them wherever the keyboard is.
use eframe::egui::{Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Act { Play, Next, Previous, Louder, Quieter, Like, Lyrics, Window, Lock, Card }
impl Act {
    pub const ALL: [Self; 10] = [Self::Play, Self::Next, Self::Previous, Self::Louder, Self::Quieter, Self::Like, Self::Lyrics, Self::Window, Self::Lock, Self::Card];
    pub fn name(self) -> &'static str {
        match self { Self::Play => "Play or pause", Self::Next => "Next song", Self::Previous => "Previous song", Self::Louder => "Louder", Self::Quieter => "Quieter", Self::Like => "Like this song", Self::Lyrics => "Lyrics on the desktop", Self::Window => "Show or hide SkewPlay", Self::Lock => "Lock this PC with lyrics", Self::Card => "Song and controls over a game" }
    }
    pub fn key(self) -> &'static str {
        match self { Self::Play => "play", Self::Next => "next", Self::Previous => "previous", Self::Louder => "louder", Self::Quieter => "quieter", Self::Like => "like", Self::Lyrics => "lyrics", Self::Window => "window", Self::Lock => "lock", Self::Card => "card" }
    }
    fn usual(self) -> Keys {
        let key = match self { Self::Play => Key::Space, Self::Next => Key::ArrowRight, Self::Previous => Key::ArrowLeft, Self::Louder => Key::ArrowUp, Self::Quieter => Key::ArrowDown, Self::Like => Key::K, Self::Lyrics => Key::L, Self::Window => Key::M, Self::Lock => Key::O, Self::Card => Key::G };
        Keys { ctrl: true, alt: true, shift: false, key }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys { pub ctrl: bool, pub alt: bool, pub shift: bool, pub key: Key }
impl Keys {
    /// What was pressed, if it can be a shortcut: letters alone are for typing.
    pub fn pressed(m: Modifiers, key: Key) -> Option<Self> {
        let keys = Self { ctrl: m.ctrl || m.command, alt: m.alt, shift: m.shift, key };
        let free = matches!(key, Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7 | Key::F8 | Key::F9 | Key::F10 | Key::F11 | Key::F12);
        (code(key).is_some() && (keys.ctrl || keys.alt || free)).then_some(keys)
    }
    /// As it is kept: "Ctrl+Alt+Right".
    pub fn write(&self) -> String { format!("{}{}{}{}", if self.ctrl { "Ctrl+" } else { "" }, if self.alt { "Alt+" } else { "" }, if self.shift { "Shift+" } else { "" }, self.key.name()) }
    pub fn read(text: &str) -> Option<Self> {
        let mut parts: Vec<&str> = text.split('+').collect();
        let key = Key::from_name(parts.pop()?)?;
        let has = |name: &str| parts.contains(&name);
        Self::pressed(Modifiers { ctrl: has("Ctrl"), alt: has("Alt"), shift: has("Shift"), ..Default::default() }, key)
    }
    /// The caps of the keys, as they are drawn.
    pub fn caps(&self) -> Vec<&'static str> {
        let mut all = Vec::new();
        for (on, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")] { if on { all.push(name); } }
        all.push(match self.key { Key::ArrowRight => "→", Key::ArrowLeft => "←", Key::ArrowUp => "↑", Key::ArrowDown => "↓", key => key.name() });
        all
    }
}
/// Windows' number for a key.
fn code(key: Key) -> Option<u32> {
    let name = key.name().as_bytes();
    if let [c @ (b'A'..=b'Z' | b'0'..=b'9')] = name { return Some(*c as u32); }
    if let Some(n) = key.name().strip_prefix('F').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)) { return Some(0x6F + n); }
    Some(match key { Key::Space => 0x20, Key::ArrowLeft => 0x25, Key::ArrowUp => 0x26, Key::ArrowRight => 0x27, Key::ArrowDown => 0x28, Key::PageUp => 0x21, Key::PageDown => 0x22, Key::End => 0x23, Key::Home => 0x24, Key::Insert => 0x2D, Key::Delete => 0x2E, Key::Comma => 0xBC, Key::Period => 0xBE, Key::Minus => 0xBD, _ => return None })
}

/// Which keys do what. `None`: nothing does it.
#[derive(Clone, Debug, PartialEq)]
pub struct Table(pub [Option<Keys>; 10]);
impl Default for Table { fn default() -> Self { Self(Act::ALL.map(|a| Some(a.usual()))) } }
impl Table {
    pub fn load(kept: &serde_json::Value) -> Self {
        Self(Act::ALL.map(|a| match kept[a.key()].as_str() { Some("") => None, Some(text) => Keys::read(text).or(Some(a.usual())), None => Some(a.usual()) }))
    }
    pub fn save(&self) -> serde_json::Value { Act::ALL.iter().zip(&self.0).map(|(a, k)| (a.key().to_owned(), k.map(|k| k.write()).unwrap_or_default().into())).collect::<serde_json::Map<_, _>>().into() }
    pub fn get(&self, act: Act) -> Option<Keys> { self.0[act as usize] }
    /// The same keys can't do two things: what did it with them before is left without.
    pub fn set(&mut self, act: Act, keys: Option<Keys>) {
        if keys.is_some() { for other in &mut self.0 { if *other == keys { *other = None; } } }
        self.0[act as usize] = keys;
    }
}

#[cfg(windows)]
pub use system::Hotkeys;
#[cfg(windows)]
mod system {
    use super::*;
    use crate::hold::Hold;
    use std::sync::{mpsc, Arc, Mutex};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT};
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY};

    /// Listens on a thread of its own, so that it works while the window is hidden too.
    pub struct Hotkeys { thread: u32, wanted: Arc<Mutex<Option<Table>>>, taken: Arc<Mutex<Vec<Act>>> }
    impl Hotkeys {
        pub fn new(send: impl Fn(Act) + Send + 'static) -> Option<Self> {
            let (wanted, taken): (Arc<Mutex<Option<Table>>>, Arc<Mutex<Vec<Act>>>) = Default::default();
            let (ours, refused) = (wanted.clone(), taken.clone());
            let (tell, told) = mpsc::channel();
            std::thread::Builder::new().name("hotkeys".into()).spawn(move || unsafe {
                let mut message = MSG::default();
                // Gives the thread its queue, without which nothing can be sent to it.
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                let _ = tell.send(GetCurrentThreadId());
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    match message.message {
                        WM_APP => {
                            for i in 0..Act::ALL.len() as i32 { let _ = UnregisterHotKey(None, i + 1); }
                            let table = ours.hold().clone();
                            let mut failed = Vec::new();
                            for (i, act) in Act::ALL.into_iter().enumerate() {
                                let Some(keys) = table.as_ref().and_then(|t| t.get(act)) else { continue };
                                let Some(code) = code(keys.key) else { continue };
                                let mut with = HOT_KEY_MODIFIERS(0);
                                if keys.ctrl { with |= MOD_CONTROL; }
                                if keys.alt { with |= MOD_ALT; }
                                if keys.shift { with |= MOD_SHIFT; }
                                // Held down, only the volume goes on.
                                if !matches!(act, Act::Louder | Act::Quieter) { with |= MOD_NOREPEAT; }
                                if RegisterHotKey(None, i as i32 + 1, with, code).is_err() { failed.push(act); }
                            }
                            *refused.hold() = failed;
                            crate::native::redraw();
                        }
                        WM_HOTKEY => if let Some(act) = Act::ALL.get((message.wParam.0 as usize).wrapping_sub(1)) { send(*act); },
                        _ => {}
                    }
                }
            }).ok()?;
            Some(Self { thread: told.recv().ok()?, wanted, taken })
        }
        /// The shortcuts from now on, or none.
        pub fn set(&self, table: Option<Table>) {
            *self.wanted.hold() = table;
            unsafe { let _ = PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0)); }
        }
        /// Those another app has already.
        pub fn taken(&self) -> Vec<Act> { self.taken.hold().clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_are_kept_as_text() {
        for act in Act::ALL { let k = act.usual(); assert_eq!(Keys::read(&k.write()), Some(k)); assert!(code(k.key).is_some()); }
        assert_eq!(Keys::read("Ctrl+Alt+Right").unwrap().caps(), ["Ctrl", "Alt", "→"]);
        assert!(Keys::read("K").is_none() && Keys::read("F9").is_some() && Keys::read("nonsense+").is_none());
        assert_eq!((code(Key::F9), code(Key::A), code(Key::Num7)), (Some(0x78), Some(0x41), Some(0x37)));
    }
    #[test]
    fn two_things_cannot_share_keys() {
        let mut t = Table::default();
        t.set(Act::Like, t.get(Act::Next));
        assert!(t.get(Act::Next).is_none() && t.get(Act::Like).is_some());
        assert_eq!(Table::load(&t.save()), t);
        assert_eq!(Table::load(&serde_json::Value::Null), Table::default());
        for (i, a) in Act::ALL.iter().enumerate() { assert_eq!(*a as usize, i); }
    }
}
