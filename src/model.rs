use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub image: String,
    pub album: String,
    /// Length in seconds, or 0 when the source doesn't say.
    pub seconds: u32,
    /// Marked as explicit by the service it is from.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub explicit: bool,
    /// Its place in one of the account's playlists, to take it out again.
    #[serde(skip)]
    pub entry: String,
}
impl Track {
    /// An album, playlist or artist to open, rather than a song to play.
    pub fn is_collection(&self) -> bool { self.id.starts_with("browse:") }
    /// From Spotify, whose songs stay apart from other music.
    pub fn is_spotify(&self) -> bool { on_spotify(&self.id) }
}
/// Whether an id, of a song or of a page, is Spotify's.
pub fn on_spotify(id: &str) -> bool { id.trim_start_matches("browse:").starts_with("spotify:") }
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct HomeShelf {
    pub title: String,
    pub tracks: Vec<Track>,
}
/// What an album, playlist, artist or search shows.
#[derive(Clone, Default, Debug)]
pub struct Page {
    pub title: String,
    /// "Daft Punk · 2013", "126 songs · 8 hours".
    pub subtitle: String,
    pub image: String,
    pub tracks: Vec<Track>,
    /// Further rows of albums, videos and so on, on artist and album pages.
    pub shelves: Vec<HomeShelf>,
    /// Asks for the next part of a long list.
    pub more: Option<String>,
    /// An artist's complete song list, when the page only shows the top few.
    pub all_songs: Option<String>,
    /// The browse id the page came from, when it was found by looking a song up.
    pub id: String,
    /// One of the account's own playlists, which it can change.
    pub own: bool,
    pub keep: Option<Keep>,
}
/// An artist to follow, or an album or playlist to save to the library.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Keep {
    /// A channel ("UC…") or a playlist.
    pub id: String,
    pub on: bool,
}
impl Keep {
    pub fn artist(&self) -> bool { self.id.starts_with("UC") || self.id.starts_with("spotify:artist:") }
}
/// What a search looks for.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Kind { #[default] Songs, Albums, Artists, Playlists }
impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Songs, Kind::Albums, Kind::Artists, Kind::Playlists];
    pub fn label(self) -> &'static str { match self { Kind::Songs => "Songs", Kind::Albums => "Albums", Kind::Artists => "Artists", Kind::Playlists => "Playlists" } }
}
#[derive(Clone,Default,Debug,Serialize,Deserialize)]
pub struct HomeFeed {
    pub profile: String,
    pub shelves: Vec<HomeShelf>,
    /// What everyone sees without an account, rather than someone's own Home.
    #[serde(default)]
    pub guest: bool,
}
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
    /// When the song was at `position`.
    #[serde(skip)]
    pub position_at: Option<std::time::Instant>,
    pub duration: f64,
    pub volume: f32,
    pub error: String,
    pub preparing: bool,
    /// The song plays, but its sound isn't there yet, as after a jump.
    pub waiting: bool,
    pub pending: Option<Track>,
    pub ended: u64,
    /// Counts songs that could not be played.
    pub failed: u64,
    pub finished: bool,
    pub audio: crate::audio::Status,
    /// Spotify's own player has the sound.
    pub spotify: bool,
}
impl Snapshot {
    /// The speed the song plays at: Spotify's only play at their own.
    pub fn speed(&self) -> f32 { if self.spotify { 1. } else { self.audio.shape.speed } }
    /// Where the song is now, going on from the last time the player was heard from. A song that
    /// got stuck can't run ahead for long.
    pub fn now(&self) -> f64 {
        let Some(at) = self.position_at.filter(|_| self.playing && !self.waiting) else { return self.position };
        let now = self.position + at.elapsed().as_secs_f64().min(0.6) * self.speed() as f64;
        if self.duration > 0. { now.min(self.duration) } else { now }
    }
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
        ..Default::default()
    })
    .collect()
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Recent {
    pub track: Track,
    pub played_at: u64,
}
