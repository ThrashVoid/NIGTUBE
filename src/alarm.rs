//! Wakes its person with music at a time they set. Windows is asked to wake the PC from sleep for
//! it; whether it does is up to the PC's own power settings, and a PC that is off stays off.
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alarm { pub on: bool, pub hour: u32, pub minute: u32, /** Every day, or only the next time. */ pub daily: bool }
impl Default for Alarm { fn default() -> Self { Self { on: false, hour: 7, minute: 0, daily: true } } }
/// What it plays: where the music stopped, a smart playlist as it is that day, or songs that were
/// put aside for it, under a name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum With { #[default] Queue, Smart(u64), Songs(String, Vec<crate::model::Track>) }
/// How long the music goes out before the sleep timer pauses it.
pub const SINK: Duration = Duration::from_secs(40);
/// The volume on the way down, as a share of what it was.
pub fn sunk(left: Duration) -> f32 { let t = (left.as_secs_f32() / SINK.as_secs_f32()).clamp(0., 1.); t * (2. - t) }
/// How long the music takes to reach its volume.
pub const RISE: Duration = Duration::from_secs(60);

impl Alarm {
    pub fn label(&self) -> String { format!("{:02}:{:02}", self.hour, self.minute) }
    /// Moved by some minutes, round the clock.
    pub fn moved(self, minutes: i32) -> Self {
        let at = (self.hour as i32 * 60 + self.minute as i32 + minutes).rem_euclid(24 * 60) as u32;
        Self { hour: at / 60, minute: at % 60, ..self }
    }
    /// From a time of day in seconds to when it goes off.
    pub fn left(&self, now: u32) -> Duration {
        let (at, day) = ((self.hour * 3600 + self.minute * 60) as i32, 24 * 3600);
        let left = (at - now as i32).rem_euclid(day);
        Duration::from_secs(if left == 0 { day } else { left } as u64)
    }
    /// Whether it goes off between two looks at the clock. A PC that slept through it for hours
    /// keeps quiet.
    pub fn due(&self, before: u32, now: u32) -> bool {
        let (at, day) = (self.hour * 3600 + self.minute * 60, 24 * 3600);
        let (since, passed) = ((now + day - at) % day, (now + day - before) % day);
        self.on && since < passed && since < 10 * 60
    }
}
/// The volume on the way up, as a share of what it gets to.
pub fn risen(since: Instant) -> f32 { let t = (since.elapsed().as_secs_f32() / RISE.as_secs_f32()).clamp(0., 1.); 0.08 + 0.92 * t * t }

/// Seconds since midnight, by this PC's clock.
#[cfg(windows)]
pub fn clock() -> u32 { let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }; t.wHour as u32 * 3600 + t.wMinute as u32 * 60 + t.wSecond as u32 }
#[cfg(not(windows))]
pub fn clock() -> u32 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| (t.as_secs() % 86400) as u32) }

/// Asks Windows to be awake shortly before then. Only the last call counts; `None` takes it back.
#[cfg(windows)]
pub fn wake_pc(left: Option<Duration>) {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Threading::{CancelWaitableTimer, CreateWaitableTimerW, SetWaitableTimer};
    static TIMER: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    let Some(timer) = TIMER.get_or_init(|| unsafe { CreateWaitableTimerW(None, false, None) }.ok().map(|h| h.0 as usize)) else { return };
    let timer = HANDLE(*timer as *mut _);
    unsafe {
        let _ = match left {
            // Half a minute for the PC to come to itself. Less than nothing means: from now.
            Some(left) => SetWaitableTimer(timer, &-((left.as_secs().saturating_sub(30).max(1) * 10_000_000) as i64), 0, None, None, true),
            None => CancelWaitableTimer(timer),
        };
    }
}
#[cfg(not(windows))]
pub fn wake_pc(_: Option<Duration>) {}
/// Keeps the PC from falling asleep again at once: after waking by itself it would within two minutes.
#[cfg(windows)]
pub fn stay_awake() { unsafe { windows::Win32::System::Power::SetThreadExecutionState(windows::Win32::System::Power::ES_SYSTEM_REQUIRED | windows::Win32::System::Power::ES_DISPLAY_REQUIRED); } }
#[cfg(not(windows))]
pub fn stay_awake() {}

#[cfg(test)]
mod tests {
    use super::*;
    const H: u32 = 3600;
    #[test]
    fn it_sinks_gently_to_nothing() {
        let at = |s: f32| sunk(Duration::from_secs_f32(s));
        assert!(at(60.) == 1. && at(40.) == 1. && at(0.) == 0. && at(20.) > 0.6 && at(39.) > at(30.) && at(30.) > at(3.));
    }
    #[test]
    fn it_goes_off_once() {
        let a = Alarm { on: true, hour: 7, minute: 30, daily: true };
        let at = 7 * H + 1800;
        assert!(a.due(at - 1, at) && a.due(at - 5, at + 3) && !a.due(at, at + 1) && !a.due(at - 9, at - 1));
        assert!(!Alarm { on: false, ..a }.due(at - 1, at));
        // Woken a little late it still goes off, hours late it doesn't.
        assert!(a.due(1 * H, at + 90) && !a.due(1 * H, 12 * H));
        // Over midnight.
        let a = Alarm { hour: 0, minute: 0, ..a };
        assert!(a.due(24 * H - 2, 1) && !a.due(1, 2));
    }
    #[test]
    fn times_go_round_the_clock() {
        let a = Alarm { on: true, hour: 23, minute: 55, daily: false };
        assert_eq!(a.moved(10).label(), "00:05");
        assert_eq!(a.moved(10).moved(-10), a);
        assert_eq!(a.left(23 * H), Duration::from_secs(55 * 60));
        assert_eq!(a.left(23 * H + 56 * 60), Duration::from_secs(24 * 3600 - 60));
    }
}
