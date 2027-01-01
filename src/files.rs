//! Music the person already has: finds the songs in the folders they picked, reads what the files
//! say about themselves, and keeps that so the list is there at once the next time.
//!
//! A file's track id is `file:` and its path, and its cover's address is `COVER` and its path.
use crate::hold::Hold;
use crate::model::Track;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{atomic::{AtomicUsize, Ordering}, Arc, Mutex};
use symphonia::core::{formats::FormatOptions, io::MediaSourceStream, meta::{MetadataOptions, MetadataRevision, StandardTagKey as Key}, probe::{Hint, ProbeResult}};

pub const COVER: &str = "file-cover:";
const KINDS: [&str; 8] = ["mp3", "m4a", "mp4", "aac", "flac", "ogg", "oga", "wav"];
/// More songs than anyone has, and more folders inside each other than anyone makes.
const MOST: usize = 50_000;
const DEEPEST: usize = 16;

/// A song found, with what tells whether its file has changed since.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Song {
    pub track: Track,
    pub modified: u64,
    size: u64,
    /// Its place on the album.
    number: u32,
    /// False for files SkewPlay can't play, kept so they aren't read again.
    plays: bool,
}
#[derive(Clone, Default)]
pub struct Files {
    pub folders: Vec<String>,
    /// By artist, album and place on the album.
    pub songs: Arc<Vec<Song>>,
    pub looking: bool,
    /// Goes up whenever the list or the folders change.
    pub version: u64,
}
static FILES: Mutex<Option<Files>> = Mutex::new(None);
/// Songs read so far in the search that is going on.
static READ: AtomicUsize = AtomicUsize::new(0);
/// A search was asked for while one was going on.
static AGAIN: Mutex<bool> = Mutex::new(false);

pub fn path_of(id: &str) -> Option<PathBuf> { id.strip_prefix("file:").map(PathBuf::from) }
pub fn read_so_far() -> usize { READ.load(Ordering::Relaxed) }
/// The folders and songs, as they were last time until `look` has been through them.
pub fn get() -> Files {
    FILES.hold().get_or_insert_with(|| {
        let folders: Vec<String> = load("music-folders.json");
        let songs: Vec<Song> = if folders.is_empty() { Vec::new() } else { load("music-files.json") };
        Files { folders, songs: Arc::new(songs.into_iter().filter(|s| s.plays).collect()), ..Default::default() }
    }).clone()
}
fn load<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    std::fs::read(crate::native::data_dir().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn save<T: Serialize>(name: &str, value: &T) {
    if let Ok(bytes) = serde_json::to_vec(value) { let _ = crate::store::write(&crate::native::data_dir().join(name), &bytes); }
}
/// Adds or takes out a folder, and brings the list up to date.
pub fn set_folder(folder: &str, wanted: bool, done: impl Fn() + Send + 'static) {
    let mut folders = get().folders;
    folders.retain(|f| f != folder);
    if wanted { folders.push(folder.to_owned()); }
    save("music-folders.json", &folders);
    if let Some(files) = FILES.hold().as_mut() { files.folders = folders; files.version += 1; }
    look(done);
}
/// Goes through the folders on another thread, then calls `done`.
pub fn look(done: impl Fn() + Send + 'static) {
    get();
    {
        let mut again = AGAIN.hold();
        let mut files = FILES.hold();
        let Some(files) = files.as_mut() else { return };
        if files.looking { *again = true; return; }
        if files.folders.is_empty() && files.songs.is_empty() { return; }
        files.looking = true;
    }
    std::thread::spawn(move || loop {
        READ.store(0, Ordering::Relaxed);
        let folders = get().folders;
        let known: Vec<Song> = load("music-files.json");
        let songs = search(&folders, known);
        save("music-files.json", &songs);
        let playable: Vec<Song> = songs.into_iter().filter(|s| s.plays).collect();
        let mut again = AGAIN.hold();
        if let Some(files) = FILES.hold().as_mut() {
            files.songs = Arc::new(playable);
            files.looking = *again;
            files.version += 1;
        }
        let more = std::mem::take(&mut *again);
        drop(again);
        done();
        if !more { return; }
    });
}

fn seconds(time: std::io::Result<std::time::SystemTime>) -> u64 { time.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()) }

/// Every song in the folders. Files that haven't changed since `known` aren't opened.
fn search(folders: &[String], known: Vec<Song>) -> Vec<Song> {
    let known: HashMap<String, Song> = known.into_iter().map(|s| (s.track.id.clone(), s)).collect();
    let (mut found, mut seen) = (Vec::new(), HashSet::new());
    let mut waiting: Vec<(PathBuf, usize)> = folders.iter().map(|f| (PathBuf::from(f), 0)).collect();
    while let Some((folder, depth)) = waiting.pop() {
        if !seen.insert(folder.clone()) { continue; }
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            // Links to other folders are left alone: they can lead in circles.
            let (path, Ok(kind)) = (entry.path(), entry.file_type()) else { continue };
            if entry.file_name().to_string_lossy().starts_with('.') { continue; }
            if kind.is_dir() { if depth < DEEPEST { waiting.push((path, depth + 1)); } continue; }
            if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| KINDS.contains(&e.to_lowercase().as_str())) { continue; }
            // A name that isn't proper text can't be kept in a list and found again.
            let (Some(name), Ok(about)) = (path.to_str(), std::fs::metadata(&path)) else { continue };
            if about.is_file() && found.len() < MOST { found.push((name.to_owned(), about.len(), seconds(about.modified()))); }
        }
    }
    let next = AtomicUsize::new(0);
    let songs = Mutex::new(Vec::with_capacity(found.len()));
    std::thread::scope(|scope| for _ in 0..4 {
        scope.spawn(|| while let Some((path, size, modified)) = found.get(next.fetch_add(1, Ordering::Relaxed)) {
            let song = known.get(&format!("file:{path}")).filter(|s| s.size == *size && s.modified == *modified).cloned()
                .unwrap_or_else(|| {
                    // A damaged file must not end the search.
                    let song = std::panic::catch_unwind(|| read(Path::new(path))).unwrap_or_default();
                    Song { size: *size, modified: *modified, track: Track { id: format!("file:{path}"), ..song.track }, ..song }
                });
            songs.hold().push(song);
            READ.fetch_add(1, Ordering::Relaxed);
        });
    });
    let mut songs = songs.into_inner().unwrap_or_else(|e| e.into_inner());
    songs.sort_by_cached_key(|s| (s.track.artist.to_lowercase(), s.track.album.to_lowercase(), s.number, s.track.title.to_lowercase(), s.track.id.clone()));
    songs
}

fn open(path: &Path) -> Option<ProbeResult> {
    let mut hint = Hint::new();
    if let Some(kind) = path.extension().and_then(|e| e.to_str()) { hint.with_extension(&kind.to_lowercase()); }
    let stream = MediaSourceStream::new(Box::new(std::fs::File::open(path).ok()?), Default::default());
    symphonia::default::get_probe().format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default()).ok()
}
/// What a file says about itself, from before its sound and from inside its container.
fn tags(file: &mut ProbeResult) -> Vec<MetadataRevision> {
    let mut all = Vec::new();
    if let Some(found) = file.metadata.get().as_ref().and_then(|m| m.current()) { all.push(found.clone()); }
    if let Some(found) = file.format.metadata().skip_to_latest() { all.push(found.clone()); }
    all
}
/// One song. Without tags, "Artist - Title.mp3" says as much.
pub fn read(path: &Path) -> Song {
    let Some(mut file) = open(path) else { return Song::default() };
    let Some(sound) = file.format.default_track().map(|t| t.codec_params.clone()) else { return Song::default() };
    let plays = symphonia::default::get_codecs().get_codec(sound.codec).is_some();
    let length = match (sound.n_frames, sound.sample_rate, sound.time_base) {
        (Some(n), _, Some(base)) => { let t = base.calc_time(n); t.seconds as f64 + t.frac }
        (Some(n), Some(rate), _) if rate > 0 => n as f64 / rate as f64,
        _ => 0.,
    };
    let length = if length > 0. { length } else { crate::native::m4a_duration(path).unwrap_or(0.) };
    let tags = tags(&mut file);
    let say = |key: Key| tags.iter().flat_map(|t| t.tags()).filter(|t| t.std_key == Some(key)).map(|t| t.value.to_string().trim_matches(['\0', ' ']).to_owned()).find(|v| !v.is_empty());
    // "3" or "3/12".
    let count = |key| say(key).and_then(|v| v.split('/').next()?.trim().parse::<u32>().ok()).unwrap_or(0);
    // A WAV's words can come after its sound, where its reader doesn't look.
    let after = if wav(path) { crate::songinfo::read(path).unwrap_or_default() } else { Default::default() };
    let given = |said: Option<String>, after: &str| said.or_else(|| Some(after.to_owned()).filter(|a| !a.is_empty()));
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let (artist, title) = match (given(say(Key::Artist).or_else(|| say(Key::AlbumArtist)), &after.artist), given(say(Key::TrackTitle), &after.title)) {
        (artist, Some(title)) => (artist, title),
        (Some(artist), None) => (Some(artist), numberless(&stem).to_owned()),
        (None, None) => match numberless(&stem).split_once(" - ") { Some((a, t)) => (Some(a.trim().to_owned()), t.trim().to_owned()), None => (None, numberless(&stem).to_owned()) },
    };
    let cover = tags.iter().any(|t| !t.visuals().is_empty()) || beside(path).is_some() || hidden(path).is_some();
    Song {
        track: Track {
            title,
            artist: artist.unwrap_or_else(|| "Unknown artist".into()),
            album: given(say(Key::Album), &after.album).unwrap_or_default(),
            image: if cover { format!("{COVER}{}|{}", path.display(), std::fs::metadata(path).map_or(0, |m| seconds(m.modified()))) } else { String::new() },
            seconds: length.round() as u32,
            ..Default::default()
        },
        number: count(Key::DiscNumber) * 1000 + count(Key::TrackNumber),
        plays,
        ..Default::default()
    }
}
/// A file's name without the place on the album in front: "03 - Song", "03. Song".
fn numberless(name: &str) -> &str {
    let rest = name.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = name.len() - rest.len();
    let cut = rest.trim_start_matches(['.', '-', ' ', '_']);
    // "1979" and "99 Problems" are names.
    if (1..=3).contains(&digits) && !cut.is_empty() && (rest.starts_with(['.', '-', '_']) || rest.starts_with(" - ") || name.starts_with('0')) { cut } else { name }
}
/// The picture kept in the same folder as the album's songs.
fn beside(path: &Path) -> Option<PathBuf> {
    let folder = path.parent()?;
    ["cover.jpg", "folder.jpg", "front.jpg", "cover.png", "folder.png", "Cover.jpg", "Folder.jpg"].iter().map(|n| folder.join(n)).find(|p| p.is_file())
}
/// A WAV's cover is where its reader doesn't look.
fn hidden(path: &Path) -> Option<Vec<u8>> { wav(path).then(|| crate::songinfo::cover(path))? }
fn wav(path: &Path) -> bool { path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) }
/// The picture inside a song, or else beside it.
pub fn cover(uri: &str) -> Option<Vec<u8>> {
    let path = uri.strip_prefix(COVER)?;
    // After it, when the file was last changed, so that a new cover is not taken for the old one.
    let path = PathBuf::from(path.rsplit_once('|').filter(|(_, at)| at.bytes().all(|b| b.is_ascii_digit())).map_or(path, |(p, _)| p));
    let inside = open(&path).and_then(|mut file| tags(&mut file).iter().flat_map(|t| t.visuals()).max_by_key(|v| v.data.len()).map(|v| v.data.to_vec()));
    inside.or_else(|| hidden(&path)).or_else(|| std::fs::read(beside(&path)?).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn songs_are_found_with_their_names_and_covers() {
        let root = std::env::temp_dir().join(format!("skewplay-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let album = root.join("One/Two");
        std::fs::create_dir_all(&album).unwrap();
        let tone = include_bytes!("../tests/fixtures/startup-tone.m4a");
        std::fs::write(album.join("02 - Someone - A song.m4a"), tone).unwrap();
        std::fs::write(root.join("broken.mp3"), b"not music").unwrap();
        std::fs::write(root.join("notes.txt"), b"nothing").unwrap();
        // One with everything in its tags, written the way downloads are.
        let mut picture = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30])).write_to(&mut picture, image::ImageFormat::Jpeg).unwrap();
        let tagged = root.join("x.m4a");
        std::fs::write(&tagged, crate::tags::tagged(tone, &crate::tags::Tags { title: "Näme - Live", artist: "Band", album: "Record", cover: picture.get_ref() }).unwrap()).unwrap();
        // A wav, as short as they come.
        let mut wav = b"RIFF\x24\x3f\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\x3f\0\0".to_vec();
        wav.extend([0; 0x3f00]);
        std::fs::write(root.join("99 Problems.wav"), wav).unwrap();

        let folders = [root.to_string_lossy().into_owned(), album.to_string_lossy().into_owned()];
        let all = search(&folders, Vec::new());
        let songs: Vec<_> = all.iter().filter(|s| s.plays).collect();
        let names: Vec<_> = songs.iter().map(|s| (s.track.artist.as_str(), s.track.title.as_str(), s.track.album.as_str())).collect();
        assert_eq!(names, [("Band", "Näme - Live", "Record"), ("Someone", "A song", ""), ("Unknown artist", "99 Problems", "")]);
        assert_eq!(all.len(), 4, "the broken file is remembered");
        assert!(songs[0].track.seconds > 0 && songs[2].track.seconds == 1, "{songs:?}");
        assert_eq!(cover(&songs[0].track.image).as_deref(), Some(picture.get_ref().as_slice()));
        assert!(songs[1].track.image.is_empty());
        assert_eq!(path_of(&songs[0].track.id), Some(tagged.clone()));
        // Unchanged files are taken as they were; changed and deleted ones are not.
        let mut known = all.clone();
        for s in &mut known { s.track.title = "kept".into(); }
        std::fs::remove_file(root.join("broken.mp3")).unwrap();
        std::fs::write(&tagged, tone).unwrap();
        let again = search(&folders, known);
        assert_eq!(again.iter().filter(|s| s.track.title == "kept").count(), 2);
        assert_eq!(again.len(), 3);
        std::fs::remove_dir_all(&root).unwrap();
    }
    /// Plays every song in the folder named by SKEWPLAY_MUSIC, from its start and from its middle.
    #[test] #[ignore]
    fn songs_in_a_real_folder_play() {
        let songs = search(&[std::env::var("SKEWPLAY_MUSIC").unwrap()], Vec::new());
        for s in &songs {
            println!("{} {:?}", if s.plays { "plays" } else { "SKIPPED" }, s.track);
            if !s.plays { continue; }
            let length = crate::native::play_through(&path_of(&s.track.id).unwrap()).unwrap();
            assert!((length - s.track.seconds as f64).abs() < 1.5, "{length} but {}", s.track.seconds);
            assert!(s.track.image.is_empty() || image::load_from_memory(&cover(&s.track.image).unwrap()).is_ok());
        }
    }
    #[test]
    fn numbers_in_front_of_a_name_go_but_names_stay() {
        for (name, left) in [("01 Song", "Song"), ("3. Song", "Song"), ("12 - A - B", "A - B"), ("1979", "1979"), ("99 Problems", "99 Problems"), ("7", "7"), ("2020_mix", "2020_mix")] { assert_eq!(numberless(name), left); }
    }
}
