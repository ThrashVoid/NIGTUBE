//! What is said in a room: the song and its place, never the sound. Everything that arrives is
//! from someone else's computer, so it is checked and trimmed before anything is done with it.
use crate::model::Track;
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;
/// Songs of the queue that are sent along.
pub const QUEUE: usize = 100;
/// A message may not be longer than this.
const LONGEST: usize = 256 * 1024;
const NAME: usize = 32;

/// What plays in the room, as of `at` by the room's clock.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Now {
    pub song: Option<Track>,
    pub playing: bool,
    /// Its sound is on, so its time goes on. Not while it is paused, or still on its way.
    pub moving: bool,
    pub position: f64,
    pub at: f64,
    pub speed: f64,
    pub length: f64,
}
impl Now {
    /// Where the song is at `time` by the room's clock.
    pub fn place(&self, time: f64) -> f64 {
        let on = if self.moving { (time - self.at).max(0.) * self.speed } else { 0. };
        let place = self.position + on;
        if self.length > 0. { place.min(self.length) } else { place }
    }
}
/// Something to do with the music, for everyone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Ask {
    Play(bool),
    /// On from the song with this id, so that two who press at once skip one song, not two.
    Next(String),
    Previous,
    Seek(f64),
    /// A song now, and then the queue as it was.
    Song(Track),
    /// A whole list instead of the queue, from its first song.
    List(Vec<Track>),
    /// A song and others like it instead of the queue.
    Radio(Track),
    Add(Vec<Track>, bool),
    /// The song of the queue with this id: to play it, to drop it, to put it before another one.
    Queued(String),
    Remove(String),
    Move(String, String),
}
/// How a friend's own player does.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub enum How { #[default] Hearing, Loading, Without, Away }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Person { pub id: String, pub name: String, pub host: bool, pub how: How }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Friends can change what plays.
    pub shared: bool,
    /// Nobody else gets in.
    pub closed: bool,
}
impl Default for Rules { fn default() -> Self { Self { shared: true, closed: false } } }

/// From a friend to the host.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Tell { Hello { version: u32, pass: [u8; 32], name: String }, Ping(f64), Ask(Ask), How(How), Bye }
/// From the host to a friend.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Hear {
    Welcome { rules: Rules, people: Vec<Person>, now: Now, queue: Vec<Track> },
    Pong(f64, f64),
    Now(Now),
    Queue(Vec<Track>),
    People(Vec<Person>),
    Rules(Rules),
    /// What the person with this id did with the music: "skipped a song".
    Did(String, String),
    /// The host goes, and the music goes on with this person.
    Next(String),
    /// It is over for this friend, and why.
    Over(String),
}

fn cut(text: &str, longest: usize) -> String { text.chars().filter(|c| !c.is_control()).take(longest).collect::<String>().trim().to_owned() }
pub fn name(text: &str) -> String { let name = cut(text, NAME); if name.is_empty() { "A friend".into() } else { name } }
/// Where covers come from. Another address would tell its owner who is listening.
fn cover(image: &str) -> String {
    let known = url::Url::parse(image).ok().filter(|u| u.scheme() == "https" && u.port().is_none()).and_then(|u| u.host_str().map(str::to_owned))
        .is_some_and(|h| ["googleusercontent.com", "ytimg.com", "ggpht.com", "scdn.co", "spotifycdn.com"].iter().any(|k| h == *k || h.ends_with(&format!(".{k}"))));
    if known && image.len() < 1000 { image.to_owned() } else { String::new() }
}
/// An id that means the same song on every computer.
fn known(id: &str) -> bool { crate::native::valid_id(id) || id.strip_prefix("spotify:track:").is_some_and(|s| s.len() == 22 && s.bytes().all(|b| b.is_ascii_alphanumeric())) }
/// Whether a song is only a file of someone's own, to be found elsewhere by its name.
pub fn is_file(id: &str) -> bool { id.starts_with("own:") }
/// A song as it may leave this computer, or come from another one: without the path of a file, and
/// with nothing in it that could name one here.
pub fn song(t: &Track) -> Track {
    let id = if known(&t.id) || is_file(&t.id) && t.id.len() == 20 && t.id[4..].bytes().all(|b| b.is_ascii_hexdigit()) { t.id.clone() } else {
        use sha2::Digest;
        format!("own:{}", sha2::Sha256::digest(&t.id).iter().take(8).map(|b| format!("{b:02x}")).collect::<String>())
    };
    Track { id, title: cut(&t.title, 300), artist: cut(&t.artist, 300), album: cut(&t.album, 300), image: cover(&t.image), seconds: t.seconds.min(86400), explicit: t.explicit, entry: String::new() }
}
fn number(n: f64) -> f64 { if n.is_finite() { n.clamp(0., 1e7) } else { 0. } }
pub fn now(n: Now) -> Now {
    Now { song: n.song.as_ref().map(song), position: number(n.position), at: if n.at.is_finite() { n.at } else { 0. }, speed: if n.speed.is_finite() { n.speed.clamp(0.5, 2.) } else { 1. }, length: number(n.length), ..n }
}
pub fn queue(songs: Vec<Track>) -> Vec<Track> { songs.iter().take(QUEUE).map(song).collect() }
pub fn ask(a: Ask) -> Ask {
    match a {
        Ask::Seek(to) => Ask::Seek(number(to)),
        Ask::Song(t) => Ask::Song(song(&t)),
        Ask::Radio(t) => Ask::Radio(song(&t)),
        Ask::List(t) => Ask::List(queue(t)),
        Ask::Add(t, next) => Ask::Add(queue(t), next),
        other => other,
    }
}
pub fn deed(text: &str) -> String { cut(text, 160) }
pub fn people(all: Vec<Person>) -> Vec<Person> { all.into_iter().take(64).map(|p| Person { id: cut(&p.id, 64), name: name(&p.name), ..p }).collect() }

pub fn pack(message: &impl Serialize) -> Vec<u8> {
    let body = serde_json::to_vec(message).unwrap_or_default();
    let mut out = (body.len() as u32).to_le_bytes().to_vec();
    out.extend(body);
    out
}
pub async fn read<T: serde::de::DeserializeOwned>(from: &mut iroh::endpoint::RecvStream) -> Option<T> {
    let mut size = [0; 4];
    from.read_exact(&mut size).await.ok()?;
    let size = u32::from_le_bytes(size) as usize;
    if size > LONGEST { return None; }
    let mut body = vec![0; size];
    from.read_exact(&mut body).await.ok()?;
    serde_json::from_slice(&body).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_of_the_computer_goes_along() {
        let own = Track { id: r"file:C:\Users\me\Music\secret.flac".into(), title: " Song\n".into(), image: "file-cover:C:/Users/me/x.jpg".into(), entry: "e".into(), ..Default::default() };
        let sent = song(&own);
        assert!(is_file(&sent.id) && !serde_json::to_string(&sent).unwrap().contains("Users") && sent.image.is_empty() && sent.title == "Song" && sent.entry.is_empty());
        assert_eq!(song(&sent), sent, "and the other side leaves it as it is");
    }
    #[test]
    fn what_arrives_cannot_reach_files_or_strange_places() {
        for id in [r"file:C:\x.mp3", "browse:VLPL1", "../../x", "own:../../../../x", "own:..\\..\\..\\..\\x..", "spotify:track:../x"] { assert!(is_file(&song(&Track { id: id.into(), ..Default::default() }).id) && !song(&Track { id: id.into(), ..Default::default() }).id.contains('.'), "{id}"); }
        for id in ["dQw4w9WgXcQ", "spotify:track:4uLU6hMCjMI75M1A2tKUQC"] { assert_eq!(song(&Track { id: id.into(), ..Default::default() }).id, id); }
        for image in ["http://i.ytimg.com/a.jpg", "https://ytimg.com.evil.net/a", "https://evil.net/ytimg.com", "https://i.ytimg.com:8080/a", "file:///c:/a"] { assert_eq!(cover(image), "", "{image}"); }
        for image in ["https://lh3.googleusercontent.com/a=w60", "https://i.ytimg.com/vi/a/hq.jpg", "https://i.scdn.co/image/ab"] { assert_eq!(cover(image), image); }
        let n = now(Now { position: f64::NAN, speed: 1e9, at: f64::INFINITY, length: -4., ..Default::default() });
        assert_eq!((n.position, n.speed, n.at, n.length), (0., 2., 0., 0.));
        assert_eq!(name("\n\t "), "A friend");
        assert_eq!(name(&"x".repeat(500)).len(), NAME);
    }
    #[test]
    fn a_song_goes_on_by_the_rooms_clock() {
        let mut n = Now { position: 10., at: 100., speed: 1.5, moving: true, length: 60., ..Default::default() };
        assert_eq!((n.place(102.), n.place(99.), n.place(900.)), (13., 10., 60.));
        n.moving = false;
        assert_eq!(n.place(102.), 10.);
    }
}
