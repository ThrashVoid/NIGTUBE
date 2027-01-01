//! Lyrics on the lock screen. Windows draws the playing song there itself, with its cover and
//! buttons, and lets no program draw beside it. But the words it shows are ours to choose: while
//! the PC is locked the title is the line being sung, and the song's name moves to the row below.
use crate::hold::Hold;
use crate::lyrics::Line;
use std::sync::{Arc, Condvar, Mutex};

/// A playing song's words, with the names it goes back to.
#[derive(Clone, Default)]
pub struct Words {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub lines: Vec<Line>,
    /// Seconds the words are ahead of the song (see `lyrics_time`).
    pub offset: f64,
}

/// Letters that fit the title there; longer lines are shown in parts.
const ROOM: usize = 34;

/// Splits a line into parts that fit, without cutting words, of about the same length.
fn parts(line: &str) -> Vec<String> {
    let all = line.chars().count();
    let count = all.div_ceil(ROOM).max(1);
    let goal = all.div_ceil(count);
    let mut out: Vec<String> = Vec::new();
    for word in line.split_whitespace() {
        match out.last_mut() {
            Some(part) if part.chars().count() + word.chars().count() < goal.max(ROOM * 2 / 3) + 4 => { part.push(' '); part.push_str(word); }
            _ => out.push(word.to_owned()),
        }
    }
    out
}

impl Words {
    /// The title and the row below it, at a moment of the song.
    fn at(&self, song: f64) -> (String, String) {
        let time = song + self.offset;
        let names = || (self.title.clone(), self.artist.clone());
        let Some(i) = crate::lyrics::active_index(&self.lines, time) else { return names() };
        let line = &self.lines[i];
        let next = self.lines.get(i + 1).map(|n| n.time);
        let pace = crate::singing::Singing::of(line, next);
        let sung = pace.length as f64;
        // In a break, and long after a line, the song's own name comes back.
        if line.text.trim().is_empty() || time > line.time + sung + 6. { return names(); }
        let parts = parts(&line.text);
        let share = (pace.reached((time - line.time) as f32) as f64 / (line.text.chars().count() + 1) as f64).clamp(0., 0.999);
        let total: usize = parts.iter().map(|p| p.chars().count()).sum();
        let mut past = 0;
        let part = parts.iter().find(|p| { past += p.chars().count(); share < past as f64 / total.max(1) as f64 }).or(parts.last());
        let below = if self.artist.is_empty() { self.title.clone() } else { format!("{} · {}", self.title, self.artist) };
        (part.cloned().unwrap_or_default(), below)
    }
}

type Shared = Arc<(Mutex<Option<Words>>, Condvar)>;
/// Keeps the lock screen's words up to date from a thread of its own, since a window that can't
/// be seen may hardly be redrawn.
pub struct LockScreen { shared: Shared }
impl LockScreen {
    /// `hwnd`: the window the media controls belong to.
    #[cfg(windows)]
    pub fn new(hwnd: isize) -> Self {
        let shared = Shared::default();
        let ours = shared.clone();
        let _ = std::thread::Builder::new().name("lock screen".into()).spawn(move || if let Err(e) = system::run(hwnd, &ours) { crate::trace::log("lockscreen", e) });
        Self { shared }
    }
    /// The words of the song that plays, or none to leave the lock screen alone.
    pub fn sing(&self, words: Option<Words>) {
        *self.shared.0.hold() = words;
        self.shared.1.notify_all();
    }
}

#[cfg(windows)]
pub mod system {
    use super::*;
    use std::time::Duration;
    use windows::core::{factory, Result, HSTRING, PWSTR};
    use windows::Media::SystemMediaTransportControls;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNLOCK};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS};
    use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

    /// What Windows says of this sign-in, if it does.
    fn told_locked() -> Option<bool> {
        let (mut info, mut size) = (PWSTR::null(), 0u32);
        unsafe {
            WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut info, &mut size).ok()?;
            let all = info.0 as *const WTSINFOEXW;
            let flags = (!all.is_null() && size as usize >= size_of::<WTSINFOEXW>()).then(|| all.read_unaligned()).filter(|i| i.Level == 1).map(|i| i.Data.WTSInfoExLevel1.SessionFlags as u32);
            WTSFreeMemory(info.0 as *mut _);
            flags.filter(|f| *f == WTS_SESSIONSTATE_LOCK || *f == WTS_SESSIONSTATE_UNLOCK).map(|f| f == WTS_SESSIONSTATE_LOCK)
        }
    }
    /// The lock screen's first page lies on the desktop programs run on, and only the one that
    /// asks for the password has one of its own, which programs can't open. So Windows is asked
    /// first. A question of an administrator has a desktop of its own too.
    pub fn locked() -> bool {
        told_locked().unwrap_or_else(|| unsafe {
            match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
                Ok(desktop) => { let _ = CloseDesktop(desktop); false }
                Err(_) => true,
            }
        })
    }
    pub fn run(hwnd: isize, shared: &Shared) -> Result<()> {
        let controls: SystemMediaTransportControls = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?.GetForWindow(HWND(hwnd as *mut _))?
        };
        let updater = controls.DisplayUpdater()?;
        let show = |(title, artist): &(String, String)| -> Result<()> {
            let music = updater.MusicProperties()?;
            music.SetTitle(&HSTRING::from(title))?;
            music.SetArtist(&HSTRING::from(artist))?;
            updater.Update()
        };
        let mut shown: Option<(String, (String, String))> = None;
        let mut turn = 0u32;
        loop {
            let words = {
                let mut s = shared.0.hold();
                while s.is_none() && shown.is_none() { s = shared.1.wait(s).unwrap_or_else(|e| e.into_inner()); }
                s.clone()
            };
            let here = locked();
            match words.filter(|_| here) {
                Some(words) => {
                    let (id, song) = crate::native::place();
                    // Between two songs the names are the new one's already, but not the words.
                    if id == words.id {
                        let now = (words.id.clone(), words.at(song));
                        // The window sets the song's name when it learns more about it, and that
                        // would stay until the next line.
                        let over = turn % 6 == 0 && updater.MusicProperties().and_then(|m| m.Title()).is_ok_and(|t| t != now.1.0.as_str());
                        if over || shown.as_ref() != Some(&now) { let _ = show(&now.1); shown = Some(now); }
                    }
                }
                None => if let Some((id, _)) = shown.take() {
                    // Unlocked: the song's own names again, unless another has set its own.
                    let names = shared.0.hold().as_ref().filter(|w| w.id == id).map(|w| (w.title.clone(), w.artist.clone())).or_else(|| crate::native::names(&id));
                    if let Some(names) = names { let _ = show(&names); }
                }
            }
            // Nobody sees the window now, so nothing else asks it to go on to the next song's words.
            turn = turn.wrapping_add(1);
            if here && turn % 12 == 0 { crate::native::redraw(); }
            std::thread::sleep(Duration::from_millis(if here { 80 } else { 500 }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words() -> Words {
        let line = |time, text: &str| Line { time, text: text.into(), ..Default::default() };
        Words {
            id: "a".into(), title: "Song".into(), artist: "Someone".into(), offset: 0.,
            lines: vec![line(10., "Short words"), line(14., "A line that goes on for much longer than the lock screen has room for"), line(24., "")],
        }
    }
    #[test]
    fn the_line_being_sung_is_the_title() {
        let w = words();
        assert_eq!(w.at(3.), ("Song".into(), "Someone".into()), "before the words start");
        assert_eq!(w.at(10.2), ("Short words".into(), "Song · Someone".into()));
        assert_eq!(w.at(25.), ("Song".into(), "Someone".into()), "in a break");
        assert_eq!(Words { offset: 1., ..w }.at(9.2).0, "Short words");
    }
    #[test]
    fn long_lines_come_in_parts_that_follow_the_singing() {
        let w = words();
        let mut seen: Vec<String> = Vec::new();
        for i in 0..100 { let part = w.at(14. + i as f64 * 0.09).0; if seen.last() != Some(&part) { seen.push(part); } }
        assert!(seen.len() >= 2 && seen.iter().all(|p| p.chars().count() <= ROOM + 4), "{seen:?}");
        assert_eq!(seen.join(" "), w.lines[1].text);
    }
    #[test]
    fn every_word_is_in_one_part() {
        for text in ["", "one", "extraordinarilylongwordwithoutanyspacesinitatallreally yes", "a b c d e f g h i j k l m n o p q r s t u v w x y z a b c d"] {
            assert_eq!(parts(text).join(" "), text);
        }
    }
}
