//! What one of the person's own songs says about itself, and changing it: title, artist, album,
//! year, genre, place on the album and cover.
//!
//! The change is made in a copy beside the song. Only once that copy reads back with the same
//! sound does it take the song's place, so a file is never left half written.
use lofty::{config::{ParseOptions, WriteOptions}, file::{AudioFile, FileType, TaggedFile, TaggedFileExt}, picture::{MimeType, Picture, PictureType}, probe::Probe, tag::{ItemKey, Tag, TagType}};
use std::{io::Write, path::{Path, PathBuf}, time::Duration};

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Info { pub title: String, pub artist: String, pub album: String, pub year: String, pub genre: String, pub number: String }
impl Info {
    const KEYS: [ItemKey; 6] = [ItemKey::TrackTitle, ItemKey::TrackArtist, ItemKey::AlbumTitle, ItemKey::RecordingDate, ItemKey::Genre, ItemKey::TrackNumber];
    fn all(&self) -> [&String; 6] { [&self.title, &self.artist, &self.album, &self.year, &self.genre, &self.number] }
}
/// The cover to put in.
#[derive(Clone, Default, PartialEq)]
pub enum Cover { #[default] Same, None, Jpeg(Vec<u8>) }

fn open(path: &Path) -> Result<TaggedFile, String> {
    let say = |_| "SkewPlay can't read what this file says about itself, so it was left as it is.".to_owned();
    Probe::open(path).map_err(say)?.guess_file_type().map_err(|e| e.to_string())?.options(ParseOptions::new()).read().map_err(say)
}
pub fn read(path: &Path) -> Result<Info, String> {
    let file = open(path)?;
    let say = |key: ItemKey| file.primary_tag().into_iter().chain(file.tags()).find_map(|t| t.get_string(key).map(|s| s.trim_matches(['\0', ' ']).to_owned()).filter(|s| !s.is_empty())).unwrap_or_default();
    let [title, artist, album, mut year, genre, number] = Info::KEYS.map(say);
    if year.is_empty() { year = say(ItemKey::Year); }
    Ok(Info { title, artist, album, year, genre, number })
}
/// The gain in dB that a song's tags give it to be as loud as others.
pub fn gain(path: &Path) -> Option<f32> {
    let file = open(path).ok()?;
    let found = file.tags().iter().find_map(|t| t.get_string(ItemKey::ReplayGainTrackGain).map(str::to_owned))?;
    found.trim().trim_end_matches(['d', 'D', 'b', 'B', ' ']).parse().ok()
}
/// The cover inside a song, for the kinds of file whose own reader doesn't find it.
pub fn cover(path: &Path) -> Option<Vec<u8>> {
    let file = open(path).ok()?;
    let found = file.tags().iter().flat_map(|t| t.pictures()).max_by_key(|p| p.data().len()).map(|p| p.data().to_vec());
    found
}
fn change(tag: &mut Tag, old: &Info, new: &Info, cover: &Cover) {
    for ((key, old), new) in Info::KEYS.into_iter().zip(old.all()).zip(new.all()) {
        if old == new { continue; }
        tag.remove_key(key);
        if key == ItemKey::RecordingDate { tag.remove_key(ItemKey::Year); }
        if !new.trim().is_empty() { tag.insert_text(key, new.trim().to_owned()); }
    }
    if *cover != Cover::Same { for i in (0..tag.pictures().len()).rev() { tag.remove_picture(i); } }
    if let Cover::Jpeg(bytes) = cover { tag.push_picture(Picture::unchecked(bytes.clone()).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build()); }
}
/// A copy's name is hidden, so that it never shows up among the songs.
fn beside(path: &Path) -> Option<PathBuf> { Some(path.with_file_name(format!(".skewplay-{}-{}", std::process::id(), path.file_name()?.to_str()?))) }

/// Takes away copies that were left beside a song when the computer went off in the middle of a
/// change. The songs they were made from are whole.
fn tidy(path: &Path) {
    let ours = format!(".skewplay-{}-", std::process::id());
    for file in path.parent().and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let old = || file.metadata().ok().and_then(|m| m.created().or_else(|_| m.modified()).ok()).and_then(|t| t.elapsed().ok()).is_some_and(|t| t > Duration::from_secs(3600));
        let made = name.strip_prefix(".skewplay-").and_then(|n| n.split_once('-')).is_some_and(|(pid, _)| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()));
        if made && !name.starts_with(&ours) && old() { let _ = std::fs::remove_file(file.path()); }
    }
}

pub fn write(path: &Path, old: &Info, new: &Info, cover: &Cover) -> Result<(), String> {
    let copy = beside(path).ok_or("This file's name can't be used.")?;
    tidy(path);
    let done = (|| {
        let about = std::fs::metadata(path).map_err(|_| "This song isn't where it was any more.".to_owned())?;
        if about.permissions().readonly() { return Err("Windows has this file marked as read-only.".to_owned()); }
        std::fs::copy(path, &copy).map_err(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { "SkewPlay may not change files in this folder.".to_owned() } else { format!("The song could not be copied: {e}") })?;
        let mut file = open(&copy)?;
        let kind = file.file_type();
        // Players look in different places in a WAV.
        let wanted: &[TagType] = if kind == FileType::Wav { &[TagType::Id3v2, TagType::RiffInfo] } else { &[kind.primary_tag_type()] };
        for &tag in wanted { if file.tag(tag).is_none() { let mut tag = Tag::new(tag); change(&mut tag, &Info::default(), old, &Cover::Same); file.insert_tag(tag); } }
        let kinds: Vec<TagType> = file.tags().iter().map(|t| t.tag_type()).collect();
        for kind in kinds { if let Some(tag) = file.tag_mut(kind) { change(tag, old, new, cover); } }
        file.save_to_path(&copy, WriteOptions::default()).map_err(|e| format!("The song could not be changed: {e}"))?;
        same_sound(path, &copy)?;
        let out = std::fs::OpenOptions::new().append(true).open(&copy).map_err(|e| e.to_string())?;
        // Newer by a moment: enough to be noticed, and its place among the newest songs stays.
        if let Ok(was) = about.modified() { let _ = out.set_modified(was + Duration::from_secs(1)); }
        { let mut out = &out; let _ = out.flush(); }
        out.sync_all().map_err(|e| e.to_string())?;
        drop(out);
        // A virus scanner can hold the new file for a moment.
        crate::store::replace(&copy, path).map_err(|_| "Another app is using this song. Close it and try again.".to_owned())
    })();
    if done.is_err() { let _ = std::fs::remove_file(&copy); }
    done
}
/// Whether two files hold the same sound, packet by packet.
fn same_sound(a: &Path, b: &Path) -> Result<(), String> {
    use symphonia::core::{errors::Error, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
    use std::hash::Hasher;
    let sum = |path: &Path| -> Option<(u64, u64)> {
        let mut hint = Hint::new();
        if let Some(kind) = path.extension().and_then(|e| e.to_str()) { hint.with_extension(&kind.to_lowercase()); }
        let stream = MediaSourceStream::new(Box::new(std::fs::File::open(path).ok()?), Default::default());
        let mut file = symphonia::default::get_probe().format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default()).ok()?.format;
        let (mut hash, mut count) = (std::collections::hash_map::DefaultHasher::new(), 0);
        loop {
            match file.next_packet() {
                Ok(p) => { hash.write(&p.data); count += 1; }
                Err(Error::DecodeError(_)) => {}
                Err(_) => return Some((count, hash.finish())),
            }
        }
    };
    let whole = std::panic::catch_unwind(|| (sum(a), sum(b))).unwrap_or_default();
    match whole { (Some(a), Some(b)) if a == b && a.0 > 0 => Ok(()), _ => Err("The changed copy didn't come out right, so the song was left as it is.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn jpeg() -> Vec<u8> {
        let mut picture = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30])).write_to(&mut picture, image::ImageFormat::Jpeg).unwrap();
        picture.into_inner()
    }
    #[test]
    fn a_song_is_renamed_and_keeps_its_sound() {
        let dir = std::env::temp_dir().join(format!("skewplay-info-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut wav = b"RIFF\x24\x3f\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\x3f\0\0".to_vec();
        wav.extend([0; 0x3f00]);
        let mut songs = vec![(dir.join("a.m4a"), include_bytes!("../tests/fixtures/startup-tone.m4a").to_vec()), (dir.join("b.wav"), wav)];
        // Other kinds, made by ffmpeg where it is installed.
        if let Ok(more) = std::env::var("SKEWPLAY_KINDS") { for f in std::fs::read_dir(more).unwrap().flatten() { songs.push((dir.join(f.file_name()), std::fs::read(f.path()).unwrap())); } }
        for (path, bytes) in songs {
            std::fs::write(&path, bytes).unwrap();
            let before = read(&path).unwrap();
            let info = Info { title: "Näme".into(), artist: "Somebody, Else".into(), album: "Récord".into(), year: "1999".into(), genre: "Pop".into(), number: "3".into() };
            write(&path, &before, &info, &Cover::Jpeg(jpeg())).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            assert_eq!(read(&path).unwrap(), info, "{path:?}");
            let song = crate::files::read(&path);
            assert_eq!((song.track.title.as_str(), song.track.artist.as_str(), song.track.album.as_str()), ("Näme", "Somebody, Else", "Récord"), "{path:?}");
            assert_eq!(crate::files::cover(&song.track.image).as_deref(), Some(jpeg().as_slice()), "{path:?}");
            // Only what is changed changes, and a cover can go.
            let next = Info { title: "Other".into(), genre: String::new(), ..info.clone() };
            write(&path, &info, &next, &Cover::Same).unwrap();
            assert_eq!((read(&path).unwrap(), cover(&path).is_some()), (next.clone(), true));
            write(&path, &next, &next, &Cover::None).unwrap();
            assert!(cover(&path).is_none(), "{path:?}");
        }
        // What can't be read stays as it is, and nothing is left behind.
        std::fs::write(dir.join("broken.mp3"), b"not music").unwrap();
        assert!(write(&dir.join("broken.mp3"), &Info::default(), &Info { title: "x".into(), ..Default::default() }, &Cover::Same).is_err());
        assert_eq!(std::fs::read(dir.join("broken.mp3")).unwrap(), b"not music");
        assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().starts_with('.')));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// Whatever stops a change, the song is the same to the last byte and no copy stays.
    #[test]
    fn a_change_that_fails_leaves_the_song_untouched() {
        let dir = std::env::temp_dir().join(format!("skewplay-info-fails-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tone = include_bytes!("../tests/fixtures/startup-tone.m4a");
        let (song, new) = (dir.join("song.m4a"), Info { title: "New".into(), ..Default::default() });
        let alone = || std::fs::read_dir(&dir).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().starts_with(".skewplay"));
        // Marked as read-only.
        std::fs::write(&song, tone).unwrap();
        let mut may = std::fs::metadata(&song).unwrap().permissions();
        may.set_readonly(true);
        std::fs::set_permissions(&song, may.clone()).unwrap();
        assert!(write(&song, &Info::default(), &new, &Cover::Same).is_err());
        assert!(std::fs::read(&song).unwrap() == tone && alone());
        #[allow(clippy::permissions_set_readonly_false)]
        may.set_readonly(false);
        std::fs::set_permissions(&song, may).unwrap();
        // Cut off in the middle, as by a download that broke.
        std::fs::write(&song, &tone[..tone.len() / 2]).unwrap();
        let _ = write(&song, &Info::default(), &new, &Cover::Same);
        assert!(alone());
        // No longer there.
        std::fs::remove_file(&song).unwrap();
        assert!(write(&song, &Info::default(), &new, &Cover::Same).is_err() && !song.exists() && alone());
        // A copy whose sound differs is never taken.
        let (a, b) = (dir.join("a.m4a"), dir.join("b.m4a"));
        std::fs::write(&a, tone).unwrap();
        std::fs::write(&b, include_bytes!("../tests/fixtures/pieces.m4a")).unwrap();
        assert!(same_sound(&a, &a).is_ok() && same_sound(&a, &b).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
