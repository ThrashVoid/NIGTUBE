//! What a music file holds: its kind, and for lossless ones how many bits at which rate.
use crate::{audio::Quality, hold::Hold};
use lofty::{file::{AudioFile, FileType, TaggedFileExt}, probe::Probe};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Mutex, time::SystemTime};

fn read(path: &Path) -> Option<Quality> {
    let options = lofty::config::ParseOptions::new().read_cover_art(false).read_tags(false);
    let file = Probe::open(path).ok()?.guess_file_type().ok()?.options(options).read().ok()?;
    let about = file.properties();
    let bits = about.bit_depth().unwrap_or(0);
    let (kind, lossless) = match file.file_type() {
        FileType::Flac => ("FLAC", true),
        FileType::Wav => ("WAV", true),
        FileType::Aiff => ("AIFF", true),
        // Only the lossless kinds of sound in such files say how many bits they have.
        FileType::Mp4 if bits > 0 => ("ALAC", true),
        FileType::Mp4 | FileType::Aac => ("AAC", false),
        FileType::Mpeg => ("MP3", false),
        FileType::Vorbis => ("Vorbis", false),
        FileType::Opus => ("Opus", false),
        _ => return None,
    };
    Some(Quality { kind: kind.into(), lossless: lossless && bits > 0, bits, rate: about.sample_rate()?, kbps: about.audio_bitrate().unwrap_or(0) })
}
/// Remembered until the file changes.
pub fn of(path: &Path) -> Option<Quality> {
    type Known = HashMap<PathBuf, (Option<SystemTime>, Option<Quality>)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    if let Some((_, known)) = KNOWN.hold().get_or_insert_default().get(path).filter(|(at, _)| *at == changed) { return known.clone(); }
    let found = read(path);
    let mut known = KNOWN.hold();
    let known = known.get_or_insert_default();
    if known.len() > 500 { known.clear(); }
    known.insert(path.into(), (changed, found.clone()));
    found
}
