//! What is known about songs before they are heard: how loud they are, and where their beats,
//! beginnings and endings lie. Each song is listened to once, out of the way of the music, and
//! what was found is kept.
use crate::beats::{Ear, Edge};
use crate::feed::Decode;
use crate::hold::Hold;
use crate::levels::{self, Loudness, Scale};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path, sync::{Mutex, OnceLock}, time::Duration};

/// Seconds listened to at a song's beginning and end.
const HEAD: f64 = 32.;
const TAIL: f64 = 45.;
const MOST: usize = 4000;

/// The two ends of a song. `None`: not listened to yet; `Some(None)`: nothing there.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ends {
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "told", default)]
    pub head: Option<Option<Edge>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "told", default)]
    pub tail: Option<Option<Edge>>,
}
/// An end that is written down was listened to, also when nothing was found.
fn told<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<Edge>>, D::Error> { Option::deserialize(d).map(Some) }

fn songs() -> &'static Mutex<Vec<(String, Ends)>> {
    static SONGS: OnceLock<Mutex<Vec<(String, Ends)>>> = OnceLock::new();
    SONGS.get_or_init(|| Mutex::new(std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
}
fn file() -> std::path::PathBuf { crate::native::data_dir().join("song-ends.json") }
pub fn ends(id: &str) -> Ends { songs().hold().iter().rev().find(|(song, _)| song == id).map(|(_, e)| *e).unwrap_or_default() }
fn learn(id: &str, change: impl FnOnce(&mut Ends)) {
    let mut songs = songs().hold();
    let mut ends = songs.iter().position(|(song, _)| song == id).map(|i| songs.remove(i).1).unwrap_or_default();
    change(&mut ends);
    songs.push((id.to_owned(), ends));
    let extra = songs.len().saturating_sub(MOST);
    songs.drain(..extra);
    if let Ok(bytes) = serde_json::to_vec(&*songs) { let _ = crate::store::write(&file(), &bytes); }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum What { Head, Tail, Loudness }
/// What is being listened to, or was without success: nothing is tried twice.
static TRIED: Mutex<Option<HashSet<(String, What)>>> = Mutex::new(None);
/// Runs `listen` on a thread of its own, once for each song and question, one after the other.
pub fn ask(id: &str, what: What, listen: impl FnOnce() -> Result<(), String> + Send + 'static) {
    if !TRIED.hold().get_or_insert_default().insert((id.to_owned(), what)) { return; }
    let id = id.to_owned();
    let _ = std::thread::Builder::new().name("study".into()).spawn(move || {
        static TURN: Mutex<()> = Mutex::new(());
        let _turn = TURN.hold();
        let _t = crate::trace::span("study", &id);
        if let Err(e) = listen() { crate::trace::log("study", format_args!("{id}, {what:?}: {e}")); }
    });
}

/// Listens to one end of a song that can go to any place at once.
pub fn end(id: &str, what: What, mut song: Box<dyn Decode>, length: f64) -> Result<(), String> {
    let from = if what == What::Head { 0. } else { (length - TAIL).max(0.) };
    if what == What::Tail && length <= 0. { return Err("of unknown length".into()); }
    if from > 0. { song.seek(from)?; }
    let mut ear = Ear::new(song.channels(), song.rate(), from);
    let most = if what == What::Head { HEAD } else { TAIL + 10. };
    hear(&mut *song, most, |sound| ear.push(sound))?;
    let edge = ear.done();
    learn(id, |ends| if what == What::Head { ends.head = Some(edge) } else { ends.tail = Some(edge) });
    Ok(())
}
/// Listens to a song at a few places, to know about how loud it is.
pub fn sample(id: &str, song: &mut dyn Decode, length: f64, secs: f64) -> Result<(), String> {
    if length < 30. { return Err("too short to sample".into()); }
    let mut scale = Scale::new(song.channels(), song.rate());
    for part in [0.2, 0.45, 0.7] { song.seek(length * part)?; hear(song, secs, |sound| scale.push(sound))?; }
    if let Some(loudness) = scale.loudness() { levels::learn(id, loudness); }
    Ok(())
}
/// Listens to all of a song on this computer: one pass tells everything about it.
pub fn whole(id: &str, mut song: Box<dyn Decode>, length: f64) -> Result<(), String> {
    let (channels, rate) = (song.channels(), song.rate());
    let (mut scale, mut head, mut tail) = (Scale::new(channels, rate), Ear::new(channels, rate, 0.), None::<(Ear, usize)>);
    let (upto, from) = ((HEAD * rate as f64) as usize, ((length - TAIL).max(0.) * rate as f64) as usize);
    let mut at = 0;
    hear(&mut *song, f64::INFINITY, |sound| {
        scale.push(sound);
        if at < upto { head.push(sound); }
        if at >= from && length > 0. { tail.get_or_insert_with(|| (Ear::new(channels, rate, at as f64 / rate as f64), at)).0.push(sound); }
        at += sound.len() / channels;
    })?;
    let secs = at as f64 / rate as f64;
    if let Some(loudness) = scale.loudness() { levels::learn(id, Loudness { secs: secs as f32, ..loudness }); }
    let (head, tail) = (head.done(), tail.and_then(|(ear, _)| ear.done()));
    learn(id, |ends| *ends = Ends { head: Some(head), tail: (length > 0.).then_some(tail) });
    Ok(())
}
/// How loud the tags of a file say it is.
pub fn stated(id: &str, path: &Path) -> bool {
    let Some(loudness) = crate::songinfo::gain(path).and_then(Loudness::from_gain) else { return false };
    levels::learn(id, loudness);
    true
}
/// Takes in up to `secs` seconds of a song, leaving the computer time for other things.
fn hear(song: &mut dyn Decode, secs: f64, mut take: impl FnMut(&[f32])) -> Result<(), String> {
    let (most, step) = (secs * song.rate() as f64, song.rate() as usize * 5);
    let (mut piece, mut frames, mut rest) = (Vec::new(), 0usize, 0usize);
    while (frames as f64) < most {
        piece.clear();
        if !song.read(&mut piece)? { break; }
        take(&piece);
        frames += piece.len() / song.channels();
        if frames / step > rest { rest = frames / step; std::thread::sleep(Duration::from_millis(3)); }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beats::tests::{Band, RATE};
    struct Sound { samples: Vec<f32>, at: usize }
    impl Decode for Sound {
        fn channels(&self) -> usize { 2 }
        fn rate(&self) -> u32 { RATE }
        fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
            let end = (self.at + 4096).min(self.samples.len());
            out.extend_from_slice(&self.samples[self.at..end]);
            let more = end > self.at;
            self.at = end;
            Ok(more)
        }
        fn seek(&mut self, to: f64) -> Result<(), String> { self.at = (to * RATE as f64) as usize * 2; Ok(()) }
    }
    #[test]
    fn one_pass_finds_the_same_as_looking_at_each_end() {
        let samples = Band { bpm: 126., start: 0.5, bars: 36, drums: true, tune: true, key: 110. }.play();
        let length = samples.len() as f64 / 2. / RATE as f64;
        let song = || Box::new(Sound { samples: samples.clone(), at: 0 });
        let id = format!("study-{}", std::process::id());
        whole(&id, song(), length).unwrap();
        let (one, loud) = (ends(&id), levels::known(&id).unwrap());
        assert!((loud.secs - length as f32).abs() < 0.1);
        learn(&id, |e| *e = Ends::default());
        for what in [What::Head, What::Tail] { end(&id, what, song(), length).unwrap(); }
        let two = ends(&id);
        let (a, b) = (one.tail.flatten().unwrap(), two.tail.flatten().unwrap());
        assert!((a.to - b.to).abs() < 0.1 && (a.beat.unwrap().every - b.beat.unwrap().every).abs() < 1e-4, "{a:?} {b:?}");
        assert!((a.to - length).abs() < 0.1 && one.head.flatten().unwrap().beat.is_some());
        let roughly = format!("{id}-rough");
        sample(&roughly, &mut *song(), length, 4.).unwrap();
        assert!((levels::known(&roughly).unwrap().lufs - loud.lufs).abs() < 1.5);
        // Written down and read back, an end with nothing in it isn't listened to again.
        let empty = Ends { head: Some(None), tail: None };
        let back: Ends = serde_json::from_slice(&serde_json::to_vec(&empty).unwrap()).unwrap();
        assert_eq!(back, empty);
        let back: Ends = serde_json::from_slice(&serde_json::to_vec(&one).unwrap()).unwrap();
        assert!((back.tail.flatten().unwrap().beat.unwrap().bar - a.beat.unwrap().bar).abs() < 1e-9);
    }
}
