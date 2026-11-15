use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub image: String,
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
