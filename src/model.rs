use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub image: String,
}
impl Track {
    /// An album, playlist or artist to open, rather than a song to play.
    pub fn is_collection(&self) -> bool { self.id.starts_with("browse:") }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct HomeShelf {
    pub title: String,
    pub tracks: Vec<Track>,
}
#[derive(Clone,Default,Debug,Serialize,Deserialize)]
pub struct HomeFeed {pub profile:String,pub shelves:Vec<HomeShelf>}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Job {
    pub key: String,
    pub track: Track,
    pub status: String,
    pub progress: f32,
    pub file: String,
    pub error: String,
    /// The saved file is no longer where it was put; the song streams instead.
    #[serde(default)]
    pub missing: bool,
}
impl Job {
    /// Saved, with its file in place.
    pub fn playable(&self) -> bool { self.status == "completed" && !self.missing }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub connected: bool,
    pub jobs: Vec<Job>,
    pub folder: String,
    pub current: Option<Track>,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub volume: f32,
    pub error: String,
    pub preparing: bool,
    pub pending: Option<Track>,
    pub ended: u64,
    /// Counts songs that could not be played.
    pub failed: u64,
    pub finished: bool,
    pub audio: crate::audio::Status,
}
#[cfg(test)]
pub fn favourites() -> Vec<Track> {
    [
        ("JGwWNGJdvx8", "Shape of You", "Ed Sheeran"),
        ("4NRXx6U8ABQ", "Blinding Lights", "The Weeknd"),
        ("fLexgOxsZu0", "Uptown Funk", "Mark Ronson · Bruno Mars"),
        ("kJQP7kiw5Fk", "Despacito", "Luis Fonsi"),
    ]
    .iter()
    .map(|(id, title, artist)| Track {
        id: id.to_string(),
        title: title.to_string(),
        artist: artist.to_string(),
        image: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
    })
    .collect()
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Recent {
    pub track: Track,
    pub played_at: u64,
}
