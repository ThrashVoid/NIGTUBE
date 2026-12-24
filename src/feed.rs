//! A song's sound, decoded on a thread of its own, a little ahead of what is heard. The sound
//! card takes what is ready and never waits: not for the network, not for a disk, and not while
//! the song moves to another place. Waiting there would silence everything and hold up every
//! button until it was over.
use crate::hold::Hold;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Breaks off whatever a decoder is waiting for, from another thread.
pub type Breaker = Arc<dyn Fn() + Send + Sync>;
/// Turns a song into sound.
pub trait Decode: Send {
    fn channels(&self) -> usize;
    fn rate(&self) -> u32;
    /// Adds the next piece of sound to `out`; false once the song has ended.
    fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, String>;
    /// Goes on from this many seconds into the song.
    fn seek(&mut self, to: f64) -> Result<(), String>;
    fn breaker(&self) -> Option<Breaker> { None }
}
/// Opens a song again after its connection broke.
pub type Reopen = Box<dyn Fn() -> Result<Box<dyn Decode>, String> + Send>;

/// Seconds of sound kept ready.
const AHEAD: f64 = 2.;
/// How long to wait before each new try to reach a song whose connection broke.
#[cfg(not(test))]
const PAUSES: [u64; 5] = [100, 500, 1500, 3000, 5000];
#[cfg(test)]
const PAUSES: [u64; 3] = [1, 5, 10];

#[derive(Default)]
struct State {
    ready: VecDeque<Vec<f32>>,
    /// Samples in `ready`, and whether it is being filled up.
    samples: usize,
    filling: bool,
    /// Where decoding must go next, if not simply on.
    go: Option<f64>,
    /// How often another place was asked for, and the last one. Sound from before it is dropped.
    jumps: u32,
    place: f64,
    ended: bool,
    error: Option<String>,
    /// Only the newest listener gets sound.
    listener: u32,
    closed: bool,
    breaker: Option<Breaker>,
}
struct Shared { state: Mutex<State>, changed: Condvar, channels: usize, rate: u32 }
/// Ends the decoding once nobody can hear or steer it any more.
struct Life(Arc<Shared>);
impl Drop for Life {
    fn drop(&mut self) {
        let mut s = self.0.state.hold();
        s.closed = true;
        let breaker = s.breaker.take();
        drop(s);
        if let Some(stop) = breaker { stop(); }
        self.0.changed.notify_all();
    }
}

/// The player's end of a song: it says where to go.
pub struct Feed { life: Arc<Life> }
impl Feed {
    pub fn new(decoder: Box<dyn Decode>, reopen: Option<Reopen>) -> Self {
        let state = State { filling: true, breaker: decoder.breaker(), ..Default::default() };
        let shared = Arc::new(Shared { state: Mutex::new(state), changed: Condvar::new(), channels: decoder.channels().max(1), rate: decoder.rate().max(1) });
        let ours = shared.clone();
        let _ = std::thread::Builder::new().name("song".into()).spawn(move || decode(decoder, reopen, &ours));
        Self { life: Arc::new(Life(shared)) }
    }
    /// Moves the song to another place. Never waits; until the sound from there is ready it is
    /// quiet, and asking for yet another place simply takes over.
    pub fn jump(&self, to: f64) {
        let mut s = self.life.0.state.hold();
        s.jumps = s.jumps.wrapping_add(1);
        (s.place, s.go) = (to, Some(to));
        s.ready.clear();
        (s.samples, s.filling, s.ended, s.error) = (0, true, false, None);
        drop(s);
        self.life.0.changed.notify_all();
    }
    /// How often the song was moved, and where to last.
    pub fn moved(&self) -> (u32, f64) { let s = self.life.0.state.hold(); (s.jumps, s.place) }
    /// Why the song stopped before its end, if it did.
    pub fn error(&self) -> Option<String> { self.life.0.state.hold().error.clone() }
    /// The sound card's end. Earlier listeners get nothing more.
    pub fn listen(&self) -> Listener {
        let mut s = self.life.0.state.hold();
        s.listener += 1;
        Listener { life: self.life.clone(), number: s.listener, jumps: 0 }
    }
}

/// What a listener gets.
pub enum Got {
    Sound,
    /// The song was moved, for the so-manieth time, to this place; its sound follows.
    Moved(u32, f64),
    /// Nothing is ready yet.
    Waiting,
    End,
}
/// Where a song's sound comes from.
pub trait Supply: Send {
    fn channels(&self) -> usize;
    fn rate(&self) -> u32;
    /// Adds some sound to `out`, if there is any. Never waits.
    fn read(&mut self, out: &mut Vec<f32>) -> Got;
}
pub struct Listener { life: Arc<Life>, number: u32, jumps: u32 }
impl Supply for Listener {
    fn channels(&self) -> usize { self.life.0.channels }
    fn rate(&self) -> u32 { self.life.0.rate }
    fn read(&mut self, out: &mut Vec<f32>) -> Got {
        let shared = &self.life.0;
        let mut s = shared.state.hold();
        if s.listener != self.number { return Got::End; }
        if s.jumps != self.jumps { self.jumps = s.jumps; return Got::Moved(s.jumps, s.place); }
        let Some(piece) = s.ready.pop_front() else { return if s.ended { Got::End } else { Got::Waiting } };
        s.samples -= piece.len();
        // Woken once a second rather than for every piece.
        let low = !s.filling && !s.ended && s.samples < ahead(shared) / 2;
        s.filling |= low;
        drop(s);
        if low { shared.changed.notify_all(); }
        out.extend_from_slice(&piece);
        Got::Sound
    }
}
fn ahead(shared: &Shared) -> usize { (AHEAD * shared.rate as f64) as usize * shared.channels }

fn decode(mut decoder: Box<dyn Decode>, reopen: Option<Reopen>, shared: &Shared) {
    // The song's place: seconds where decoding last went, and the samples since.
    let (mut from, mut read) = (0f64, 0usize);
    let mut failures = 0;
    loop {
        let (go, jumps) = {
            let mut s = shared.state.hold();
            loop {
                if s.closed { return; }
                if let Some(to) = s.go.take() { break (Some(to), s.jumps); }
                if s.filling && !s.ended { break (None, s.jumps); }
                s = shared.changed.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        };
        let mut piece = Vec::new();
        let result = match go {
            Some(to) => { (from, read) = (to, 0); decoder.seek(to).map(|_| true) }
            None => decoder.read(&mut piece),
        };
        let mut s = shared.state.hold();
        if s.closed { return; }
        if s.jumps != jumps { failures = 0; continue; }
        match result {
            Ok(more) => {
                if !piece.is_empty() {
                    failures = 0;
                    read += piece.len();
                    s.samples += piece.len();
                    s.ready.push_back(piece);
                }
                s.ended = !more;
                if s.samples >= ahead(shared) { s.filling = false; }
            }
            Err(error) => {
                crate::trace::log("song.broken", &error);
                drop(s);
                let place = from + (read / shared.channels) as f64 / shared.rate as f64;
                let error = again(&mut decoder, reopen.as_ref(), shared, jumps, &mut failures, error);
                let mut s = shared.state.hold();
                if s.jumps != jumps { failures = 0; continue; }
                match error {
                    // Go on where it broke; what is ready still plays meanwhile.
                    None => s.go = Some(place),
                    Some(error) => (s.ended, s.error) = (true, Some(error)),
                }
            }
        }
    }
}
/// Opens the song again after `error`, trying a few times. Returns the error if it can't.
fn again(decoder: &mut Box<dyn Decode>, reopen: Option<&Reopen>, shared: &Shared, jumps: u32, failures: &mut usize, mut error: String) -> Option<String> {
    let Some(reopen) = reopen else { return Some(error) };
    while let Some(pause) = PAUSES.get(*failures) {
        *failures += 1;
        // Another place, or the end of it all, doesn't have to wait.
        let s = shared.state.hold();
        let (s, _) = shared.changed.wait_timeout_while(s, Duration::from_millis(*pause), |s| !s.closed && s.jumps == jumps).unwrap_or_else(|e| e.into_inner());
        if s.closed { return None; }
        drop(s);
        match reopen() {
            Ok(new) if new.channels() == shared.channels && new.rate() == shared.rate => {
                let mut s = shared.state.hold();
                s.breaker = new.breaker();
                drop(s);
                *decoder = new;
                return None;
            }
            Ok(_) => error = "The song came back in another format".into(),
            Err(e) => error = e,
        }
    }
    Some(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
    use std::time::Instant;

    /// A mono "song" at 1000 samples a second whose samples are their own numbers, so every one
    /// of them shows where it came from.
    struct Counting { at: usize, length: usize, fails: Arc<dyn Fn(usize) -> bool + Send + Sync>, slow: Arc<AtomicBool>, broken: Arc<AtomicBool> }
    impl Counting {
        fn new(length: usize) -> Self { Self { at: 0, length, fails: Arc::new(|_| false), slow: Default::default(), broken: Default::default() } }
        /// Like a network that doesn't answer.
        fn stall(&self) { while self.slow.load(SeqCst) && !self.broken.load(SeqCst) { std::thread::sleep(Duration::from_millis(1)); } }
    }
    impl Decode for Counting {
        fn channels(&self) -> usize { 1 }
        fn rate(&self) -> u32 { 1000 }
        fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
            self.stall();
            if (self.fails)(self.at) { return Err(format!("cut at {}", self.at)); }
            let end = (self.at + 50).min(self.length);
            out.extend((self.at..end).map(|v| v as f32));
            self.at = end;
            Ok(end < self.length)
        }
        fn seek(&mut self, to: f64) -> Result<(), String> { self.stall(); self.at = (to * 1000.).round() as usize; Ok(()) }
        fn breaker(&self) -> Option<Breaker> { let broken = self.broken.clone(); Some(Arc::new(move || broken.store(true, SeqCst))) }
    }
    /// Listens until the song ends or `most` samples came. Also returns the moves it was told of.
    fn hear(listener: &mut Listener, most: usize) -> (Vec<f32>, Vec<f64>) {
        let (mut sound, mut moves, started) = (Vec::new(), Vec::new(), Instant::now());
        while sound.len() < most {
            assert!(started.elapsed() < Duration::from_secs(5), "nothing more after {} samples", sound.len());
            match listener.read(&mut sound) { Got::End => break, Got::Waiting => std::thread::sleep(Duration::from_micros(200)), Got::Moved(_, to) => moves.push(to), Got::Sound => {} }
        }
        (sound, moves)
    }
    fn numbers(from: usize, to: usize) -> Vec<f32> { (from..to).map(|v| v as f32).collect() }

    #[test]
    fn a_song_comes_out_whole_and_only_a_little_is_kept_ready() {
        let feed = Feed::new(Box::new(Counting::new(30_000)), None);
        std::thread::sleep(Duration::from_millis(60));
        let ready = feed.life.0.state.hold().samples;
        assert!((2000..2100).contains(&ready), "{ready} samples ready");
        let mut listener = feed.listen();
        assert_eq!(hear(&mut listener, usize::MAX), (numbers(0, 30_000), vec![]));
        assert_eq!(feed.error(), None);
    }
    #[test]
    fn jumping_drops_the_old_sound_and_never_waits() {
        let song = Counting::new(60_000);
        let slow = song.slow.clone();
        let feed = Feed::new(Box::new(song), None);
        let mut listener = feed.listen();
        assert_eq!(hear(&mut listener, 500).0[..500], numbers(0, 500));
        // While the network hangs, places can still be asked for at once; the last one counts.
        slow.store(true, SeqCst);
        std::thread::sleep(Duration::from_millis(5));
        let started = Instant::now();
        for place in [10., 20., 40.] { feed.jump(place); }
        let mut sound = Vec::new();
        assert!(matches!(listener.read(&mut sound), Got::Moved(3, 40.)));
        assert!(matches!(listener.read(&mut sound), Got::Waiting));
        assert!(started.elapsed() < Duration::from_millis(50) && sound.is_empty());
        assert_eq!(feed.moved(), (3, 40.));
        slow.store(false, SeqCst);
        assert_eq!(hear(&mut listener, 1000).0[..1000], numbers(40_000, 41_000));
        // Also after the end.
        feed.jump(59.9);
        assert_eq!(hear(&mut listener, usize::MAX), (numbers(59_900, 60_000), vec![59.9]));
        feed.jump(1.);
        assert_eq!(hear(&mut listener, 100).0[..100], numbers(1000, 1100));
    }
    #[test]
    fn a_broken_connection_is_opened_again_where_it_broke() {
        // Breaks at three places, and the first try to open it again fails too.
        let opened = Arc::new(AtomicUsize::new(0));
        let broken_at = Arc::new(Mutex::new(vec![3000, 3000, 9000]));
        let song = |broken_at: Arc<Mutex<Vec<usize>>>| { let mut song = Counting::new(12_000); song.fails = Arc::new(move |at| { let mut b = broken_at.hold(); let hit = b.first().is_some_and(|x| at >= *x); if hit { b.remove(0); } hit }); song };
        let (count, places) = (opened.clone(), broken_at.clone());
        let reopen: Reopen = Box::new(move || if count.fetch_add(1, SeqCst) == 0 { Err("no network".into()) } else { Ok(Box::new(song(places.clone()))) });
        let feed = Feed::new(Box::new(song(broken_at)), Some(reopen));
        assert_eq!(hear(&mut feed.listen(), usize::MAX), (numbers(0, 12_000), vec![]), "nothing missing, nothing twice");
        assert_eq!((opened.load(SeqCst), feed.error()), (4, None));
    }
    #[test]
    fn a_song_that_stays_out_of_reach_ends_with_the_reason() {
        let mut song = Counting::new(12_000);
        song.fails = Arc::new(|at| at >= 1000);
        let feed = Feed::new(Box::new(song), Some(Box::new(|| Err("no network".into()))));
        let mut listener = feed.listen();
        assert_eq!(hear(&mut listener, usize::MAX).0, numbers(0, 1000));
        assert_eq!(feed.error().as_deref(), Some("no network"));
        // Going back to a part that works is still possible.
        feed.jump(0.5);
        assert_eq!(feed.error(), None);
        assert_eq!(hear(&mut listener, 200).0[..200], numbers(500, 700));
    }
    #[test]
    fn a_new_listener_takes_over_and_dropping_both_ends_the_decoding() {
        let song = Counting::new(60_000);
        let (slow, broken) = (song.slow.clone(), song.broken.clone());
        let feed = Feed::new(Box::new(song), None);
        let mut old = feed.listen();
        hear(&mut old, 100);
        let mut new = feed.listen();
        assert!(matches!(old.read(&mut Vec::new()), Got::End));
        assert!(!hear(&mut new, 100).0.is_empty());
        slow.store(true, SeqCst);
        drop(feed);
        assert!(!broken.load(SeqCst), "the listener still wants it");
        let shared = new.life.0.clone();
        drop((old, new));
        assert!(broken.load(SeqCst), "even a hanging wait is broken off");
        let started = Instant::now();
        while Arc::strong_count(&shared) > 1 { assert!(started.elapsed() < Duration::from_secs(2), "the thread is still there"); std::thread::sleep(Duration::from_millis(1)); }
    }
}
