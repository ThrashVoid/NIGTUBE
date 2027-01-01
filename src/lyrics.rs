use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Line {
    pub time: f64,
    pub text: String,
    /// When its last word ends, where that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<f64>,
    /// When each word or syllable is sung, where that is known. Together they spell the text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Word>,
    /// How slowly the song is sung, where the words have no times (see `singing::learn`).
    #[serde(skip)]
    pub pace: f32,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Word {
    pub time: f64,
    pub end: f64,
    pub text: String,
}
/// Raised when lyrics are looked for in a better way, so that those found before are looked up anew.
pub const REVISION: u32 = 2;
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub plain: String,
    pub instrumental: bool,
    pub synced: bool,
    pub title: String,
    pub artist: String,
    /// Where the words came from ("LRCLIB" or "YouTube Music").
    #[serde(default)]
    pub source: String,
    /// Matched by the song's name and length alone, so they may be another song's words.
    #[serde(default)]
    pub unsure: bool,
    /// Timed for a recording of another length, so the words may drift.
    #[serde(default)]
    pub loose: bool,
    #[serde(default)]
    pub revision: u32,
    /// The words in the language they were last wanted in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<crate::translate::Translation>,
    /// The lines in Latin letters, where they are in others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roman: Vec<String>,
}
impl Lyrics {
    /// The lines as they are shown, which a translation follows.
    pub fn shown_lines(&self) -> Vec<&str> {
        if self.synced { self.lines.iter().map(|l| l.text.as_str()).collect() } else { self.plain.lines().collect() }
    }
}
/// A line of words with their times between them, apart. Times that go backwards are left out.
fn word_times(text: &str) -> (String, Vec<Word>) {
    if !text.contains('<') { return (text.into(), Vec::new()); }
    let mut words: Vec<Word> = Vec::new();
    let mut all = String::new();
    let mut at = None;
    for (i, part) in text.split('<').enumerate() {
        let stamp = part.split_once('>').and_then(|(s, rest)| { let (m, s) = s.split_once(':')?; Some((m.parse::<f64>().ok()? * 60. + s.parse::<f64>().ok()?, rest)) });
        let said = match stamp {
            _ if i == 0 => part,
            Some((time, rest)) => { if let Some(w) = words.last_mut() { w.end = time; } at = Some(time); rest }
            None => { all.push('<'); part }
        };
        all.push_str(said);
        if let Some(time) = at.filter(|_| !said.trim().is_empty() && stamp.is_some()) { words.push(Word { time, end: time, text: said.into() }); }
    }
    // The last has no end of its own unless a time follows it.
    if let Some(w) = words.last_mut().filter(|w| w.end <= w.time) { w.end = w.time + 0.1 * w.text.trim().chars().count().max(2) as f64; }
    let whole = words.iter().map(|w| w.text.as_str()).collect::<String>();
    let good = whole.trim() == all.trim() && words.windows(2).all(|w| w[0].time <= w[1].time);
    let text = all.trim().to_owned();
    if let Some(w) = words.last_mut() { w.text.truncate(w.text.trim_end().len()); }
    if let Some(w) = words.first_mut() { w.text = w.text.trim_start().into(); }
    (text, if good { words } else { Vec::new() })
}
pub fn parse_lrc(input: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for raw in input.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else { break };
            let stamp = &rest[1..end];
            if let Some((m, s)) = stamp.split_once(':') {
                if let (Ok(m), Ok(s)) = (m.parse::<f64>(), s.parse::<f64>()) {
                    if m >= 0. && s >= 0. && s < 60. {
                        times.push(m * 60. + s);
                    }
                }
            }
            rest = &rest[end + 1..];
        }
        // Some have the time of every word too, as in "<00:12.30>Hello <00:12.80>there".
        let (text, words) = word_times(rest.trim());
        for (i, &time) in times.iter().enumerate() {
            lines.push(Line { time, text: text.clone(), words: if i == 0 && times.len() == 1 { words.clone() } else { Vec::new() }, ..Default::default() });
        }
    }
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    lines
}
pub fn active_index(lines: &[Line], time: f64) -> Option<usize> {
    lines
        .partition_point(|line| line.time <= time)
        .checked_sub(1)
}
/// Only explicit LRC gaps and the intro before the first timestamp imply a pause.
/// Timestamp spacing alone does not describe how long a sung line lasts.
pub fn instrumental_at(lines:&[Line],time:f64)->bool {if lines.is_empty(){return false;}match active_index(lines,time){None=>true,Some(i)=>lines[i].text.trim().is_empty()}}
#[cfg(test)]mod gap_tests{use super::*;#[test]fn respects_explicit_instrumental_markers_without_guessing(){let lines=parse_lrc("[00:05]A long line\n[00:20]\n[00:30]Next line");assert!(instrumental_at(&lines,2.));assert!(!instrumental_at(&lines,18.));assert!(instrumental_at(&lines,25.));assert!(!instrumental_at(&lines,31.));}}
pub fn clean(track: &crate::model::Track) -> (String, String) {
    // A file's names are its own, and so are Spotify's, not the title of an upload.
    if track.id.starts_with("file:") || track.is_spotify() { return (track.title.clone(), track.artist.clone()); }
    let mut title = track.title.clone();
    let mut artist = track.artist.replace(" - Topic", "").replace("VEVO", "");
    if let Some((a, t)) = title.split_once(" - ") {
        artist = a.trim().to_string();
        title = t.trim().to_string();
    }
    for marker in [
        " (Official",
        " [Official",
        " (Lyrics",
        " [Lyrics",
        " (Audio",
        " (Video",
    ] {
        if let Some(i) = title.to_lowercase().find(&marker.to_lowercase()) {
            title.truncate(i);
        }
    }
    (title.trim().into(), artist.trim().into())
}
#[cfg(target_arch = "wasm32")]
pub fn fetch(
    track: crate::model::Track,
    duration: f64,
    callback: impl FnOnce(Result<Lyrics, String>) + Send + 'static,
) {
    let (title, artist) = clean(&track);
    let mut url = url::Url::parse("https://lrclib.net/api/get").unwrap();
    url.query_pairs_mut()
        .append_pair("track_name", &title)
        .append_pair("artist_name", &artist);
    if duration > 0. {
        url.query_pairs_mut()
            .append_pair("duration", &format!("{:0.0}", duration));
    }
    let mut request = ehttp::Request::get(url.as_str());
    request.headers.insert(
        "User-Agent",
        concat!("SkewPlay/", env!("CARGO_PKG_VERSION"), " (https://skewplay.vercel.app)"),
    );
    ehttp::fetch(request, move |result| {
        if result.as_ref().map(|r| r.status == 404).unwrap_or(false) {
            let mut search = url::Url::parse("https://lrclib.net/api/search").unwrap();
            search
                .query_pairs_mut()
                .append_pair("track_name", &title)
                .append_pair("artist_name", &artist);
            ehttp::fetch(ehttp::Request::get(search.as_str()), move |response| {
                let found = response.map_err(|e| e.to_string()).and_then(|r| {
                    if !r.ok {
                        return Err(format!("Lyrics provider returned HTTP {}", r.status));
                    }
                    let records: Vec<serde_json::Value> =
                        serde_json::from_slice(&r.bytes).map_err(|e| e.to_string())?;
                    let best = records
                        .iter()
                        .filter(|v| {
                            v["trackName"]
                                .as_str()
                                .unwrap_or("")
                                .eq_ignore_ascii_case(&title)
                        })
                        .min_by(|a, b| {
                            let score = |v: &serde_json::Value| {
                                (v["duration"].as_f64().unwrap_or(0.) - duration).abs()
                                    + if v["syncedLyrics"].as_str().unwrap_or("").is_empty() {
                                        1000.
                                    } else {
                                        0.
                                    }
                            };
                            score(a).total_cmp(&score(b))
                        })
                        .ok_or("No lyrics found for this recording.")?;
                    Ok(decode(best))
                });
                callback(found);
            });
            return;
        }
        let parsed = result.map_err(|e| e.to_string()).and_then(|r| {
            if r.status == 404 {
                return Err(
                    "No lyrics found for this recording. Try adjusting the song title or artist."
                        .into(),
                );
            }
            if !r.ok {
                return Err(format!("Lyrics provider returned HTTP {}", r.status));
            }
            let value: serde_json::Value =
                serde_json::from_slice(&r.bytes).map_err(|e| e.to_string())?;
            Ok(decode(&value))
        });
        callback(parsed);
    });
}
fn decode(value: &serde_json::Value) -> Lyrics {
    let synced = value["syncedLyrics"].as_str().unwrap_or("");
    let spelled = value["lyricsfile"].as_str().map(crate::timing::lyricsfile).unwrap_or_default();
    let lines = if spelled.iter().any(|l| !l.words.is_empty()) { spelled } else { parse_lrc(synced) };
    Lyrics {
        synced: !lines.is_empty(),
        lines,
        plain: value["plainLyrics"].as_str().unwrap_or("").into(),
        instrumental: value["instrumental"].as_bool().unwrap_or(false),
        title: value["trackName"].as_str().unwrap_or("").into(),
        artist: value["artistName"].as_str().unwrap_or("").into(),
        source: "LRCLIB".into(),
        ..Default::default()
    }
}

/// Finds lyrics off the UI thread and hands the result to `callback`.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch(track: crate::model::Track, duration: f64, callback: impl FnOnce(Result<Lyrics, String>) + Send + 'static) {
    std::thread::spawn(move || {
        let found = find(&track, duration).map(|l| Lyrics { revision: REVISION, ..l });
        #[cfg(feature = "desktop")]
        if let Ok(l) = &found { crate::script::warm(&l.shown_lines().join("\n")); }
        // A lookup that finds less than the last one did, or nothing at all, changes nothing.
        #[cfg(feature = "desktop")]
        let found = match (found, store::kept(&track.id)) {
            (Ok(new), Some(old)) if !new.synced && !new.instrumental && old.synced && old.source != crate::tapsync::SOURCE => { let old = Lyrics { revision: REVISION, ..old }; store::save(&track.id, &old); Ok(old) }
            (Ok(new), _) => { store::save(&track.id, &new); Ok(new) }
            (Err(_), Some(old)) => Ok(old),
            (error, None) => error,
        };
        callback(found);
    });
}

/// Lyrics found for this song before, from memory or disk.
pub fn saved(id: &str) -> Option<Lyrics> {
    #[cfg(feature = "desktop")] { store::load(id) }
    #[cfg(not(feature = "desktop"))] { let _ = id; None }
}

/// Lyrics found for this song before, even if it is time to look for better ones.
pub fn kept(id: &str) -> Option<Lyrics> {
    #[cfg(feature = "desktop")] { store::kept(id) }
    #[cfg(not(feature = "desktop"))] { let _ = id; None }
}

/// Lyrics already found, so a song shows its words at once and works offline. Words without
/// timings, or matched by title only, are looked up again after two weeks in case better ones
/// exist, and those timed line by line after two months.
#[cfg(feature = "desktop")]
pub mod store {
    use super::Lyrics;
    use std::{collections::HashMap, path::{Path, PathBuf}, sync::Mutex, time::{Duration, SystemTime}};
    const KEEP: usize = 2000;
    static MEMORY: Mutex<Option<HashMap<String, Lyrics>>> = Mutex::new(None);

    fn dir() -> PathBuf {
        if cfg!(test) { std::env::temp_dir().join(format!("skewplay-lyrics-{}", std::process::id())) } else { crate::native::data_dir().join("lyrics") }
    }
    pub fn file(id: &str) -> Option<PathBuf> {
        // A song of one's own goes by where it lies, which is no name for a file.
        if let Some(path) = id.strip_prefix("file:") { return Some(dir().join(format!("file-{:016x}.json", path.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))))); }
        let name = id.strip_prefix("spotify:track:").filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric())).map(|n| format!("spotify-{n}"));
        name.or_else(|| crate::native::valid_id(id).then(|| id.to_owned())).map(|name| dir().join(format!("{name}.json")))
    }
    fn remember(id: &str, lyrics: &Lyrics) {
        let mut memory = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
        let memory = memory.get_or_insert_with(HashMap::new);
        if memory.len() >= 40 { memory.clear(); }
        memory.insert(id.to_owned(), lyrics.clone());
    }
    pub fn load(id: &str) -> Option<Lyrics> {
        if let Some(lyrics) = MEMORY.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(id)) { return Some(lyrics.clone()); }
        // Words timed by hand are the person's own, and stay.
        if let Some(lyrics) = mine(id) { remember(id, &lyrics); return Some(lyrics); }
        if let Some(lyrics) = beside(id) { remember(id, &lyrics); return Some(lyrics); }
        let path = file(id)?;
        let lyrics = kept(id).filter(|l| l.revision >= super::REVISION)?;
        let settled = (lyrics.synced || lyrics.instrumental) && !lyrics.unsure && !lyrics.loose;
        let good_for = if !settled { 14 } else if lyrics.instrumental || crate::timing::by_word(&lyrics) { u64::MAX / 86400 } else { 60 };
        if age(&path) > Duration::from_secs(good_for * 86400) { return None; }
        remember(id, &lyrics);
        Some(lyrics)
    }
    fn read(path: &Path) -> Option<Lyrics> { serde_json::from_slice(&std::fs::read(path).ok()?).ok() }
    fn mine(id: &str) -> Option<Lyrics> { read(&file(id)?).filter(|l| l.source == crate::tapsync::SOURCE) }
    /// What is on disk, however old.
    pub fn kept(id: &str) -> Option<Lyrics> { serde_json::from_slice(&std::fs::read(file(id)?).ok()?).ok().or_else(|| beside(id)) }
    /// The words in a file next to a song of one's own, as other players keep them: "Song.lrc" for
    /// "Song.flac".
    fn beside(id: &str) -> Option<Lyrics> {
        let path = PathBuf::from(id.strip_prefix("file:")?).with_extension("lrc");
        if std::fs::metadata(&path).ok()?.len() > 1 << 20 { return None; }
        let bytes = std::fs::read(path).ok()?;
        // Written in something else it can't be told what it says, so it is looked up instead.
        let text = match bytes.as_slice() {
            [0xFF, 0xFE, rest @ ..] => String::from_utf16(&rest.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()).ok()?,
            [0xFE, 0xFF, rest @ ..] => String::from_utf16(&rest.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect::<Vec<_>>()).ok()?,
            [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok()?,
            all => String::from_utf8(all.to_vec()).ok()?,
        };
        if text.contains('\0') { return None; }
        let lines = super::parse_lrc(&text);
        let named = |l: &&str| !(l.trim().starts_with('[') && l.trim().ends_with(']') && l.contains(':'));
        let plain = if lines.is_empty() { text.lines().filter(named).collect::<Vec<_>>().join("\n").trim().to_owned() } else { lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n") };
        (!plain.trim().is_empty()).then(|| Lyrics { synced: !lines.is_empty(), lines, plain, source: "Your own file".into(), revision: super::REVISION, ..Default::default() })
    }
    pub fn save(id: &str, lyrics: &Lyrics) {
        remember(id, lyrics);
        let (Some(path), Ok(bytes)) = (file(id), serde_json::to_vec(lyrics)) else { return };
        let _ = std::fs::create_dir_all(dir());
        let _ = crate::store::write(&path, &bytes);
    }
    fn age(path: &Path) -> Duration {
        std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).unwrap_or_default()
    }
    /// Drops the oldest files past `KEEP`.
    pub fn trim() {
        let Ok(entries) = std::fs::read_dir(dir()) else { return };
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).map(|p| (age(&p), p)).collect();
        if files.len() <= KEEP { return; }
        files.sort();
        for (_, path) in files.drain(KEEP * 3 / 4..) { if read(&path).is_some_and(|l| l.source == crate::tapsync::SOURCE) { continue; } let _ = std::fs::remove_file(path); }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn a_song_of_ones_own_has_its_words_beside_it() {
            let at = std::env::temp_dir().join(format!("skewplay-beside-{}", std::process::id()));
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join("Song.lrc"), "[ar:Someone]\n[00:01.00]Hello there\n[00:03.00]<00:03.00>Once <00:03.50>again<00:04.25>\n[00:05.00]a <3 b").unwrap();
            let l = load(&format!("file:{}", at.join("Song.flac").display())).unwrap();
            assert!(l.synced && l.lines.len() == 3 && l.lines[0].text == "Hello there" && l.lines[0].words.is_empty());
            assert_eq!((l.lines[1].text.as_str(), l.lines[1].words.len(), l.lines[1].words[1].end), ("Once again", 2, 4.25));
            assert_eq!(l.lines[2].text, "a <3 b");
            assert!(load(&format!("file:{}", at.join("Other.flac").display())).is_none());
            let put = |name: &str, bytes: Vec<u8>| { std::fs::write(at.join(name).with_extension("lrc"), bytes).unwrap(); load(&format!("file:{}", at.join(name).display())) };
            let wide = [0xFF, 0xFE].into_iter().chain("[00:01.00]Wide".encode_utf16().flat_map(u16::to_le_bytes)).collect();
            assert_eq!(put("Wide.mp3", wide).unwrap().lines[0].text, "Wide");
            assert!(put("Tags.mp3", b"[ar:Someone]\n[ti:Song]".to_vec()).is_none() && put("Old.mp3", b"[00:01.00]caf\xE9".to_vec()).is_none());
            std::fs::remove_dir_all(at).unwrap();
        }
        #[test]
        fn found_lyrics_come_back_from_disk() {
            let id = "abcdefghijk";
            let lyrics = Lyrics { plain: "words".into(), synced: true, revision: super::super::REVISION, ..Default::default() };
            save(id, &lyrics);
            *MEMORY.lock().unwrap() = None;
            assert_eq!(load(id).unwrap().plain, "words");
            assert!(load("../../etc/x").is_none());
            // Lyrics from before a better way to look for them are only a stand-in.
            save(id, &Lyrics { revision: 0, ..lyrics });
            *MEMORY.lock().unwrap() = None;
            assert!(load(id).is_none() && kept(id).is_some());
            // Those timed by hand are good for ever.
            save(id, &Lyrics { revision: 0, source: crate::tapsync::SOURCE.into(), ..load_kept(id) });
            *MEMORY.lock().unwrap() = None;
            assert!(load(id).is_some());
            std::fs::remove_dir_all(dir()).unwrap();
        }
        fn load_kept(id: &str) -> Lyrics { kept(id).unwrap() }
    }
}

/// Lowercase letters and digits only, without bracketed parts, featured artists or a
/// " - Remastered" style suffix: "Blinding Lights (Remastered 2020) [feat. X]" and
/// "blinding lights" compare equal.
pub fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c { '(' | '[' | '{' => depth += 1, ')' | ']' | '}' => depth = (depth - 1).max(0), _ if depth == 0 => out.push(c), _ => {} }
    }
    let mut out = out.to_lowercase();
    for cut in [" - ", " feat. ", " feat ", " ft. ", " ft ", " featuring ", " with "] {
        if let Some(i) = out.find(cut) { if i > 0 { out.truncate(i); } }
    }
    let words: String = out.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The song's title and artists as a lyrics site lists them: the artist without the
/// "Song • … • 3:20" decoration, split into each credited artist.
pub fn query(track: &crate::model::Track) -> (String, Vec<String>) {
    let (title, raw) = clean(track);
    let artist = raw.split(['•', '·']).map(str::trim)
        .find(|part| !part.is_empty() && !["song", "single", "album", "video", "playlist", "ep"].contains(&part.to_lowercase().as_str()))
        .unwrap_or(&raw).to_string();
    let mut artists: Vec<String> = Vec::new();
    let lowered = artist.replace(" feat. ", ",").replace(" ft. ", ",").replace(" & ", ",").replace(" x ", ",").replace(" X ", ",").replace(" and ", ",").replace(" with ", ",");
    for part in lowered.split(',') { let part = part.trim(); if !part.is_empty() && !artists.iter().any(|a| a.eq_ignore_ascii_case(part)) { artists.push(part.to_string()); } }
    if artists.is_empty() { artists.push(artist.trim().to_string()); }
    (title, artists)
}

/// Song length in seconds from the track's "3:20" style label, when it has one.
fn listed_duration(track: &crate::model::Track) -> f64 {
    track.artist.split(['•', '·']).map(str::trim).rev().find_map(|s| {
        let parts: Vec<f64> = s.split(':').map(|p| p.parse::<f64>()).collect::<Result<_, _>>().ok()?;
        (2..=3).contains(&parts.len()).then(|| parts.iter().fold(0., |acc, p| acc * 60. + p))
    }).unwrap_or(0.)
}

fn titles_match(a: &str, b: &str) -> bool {
    let (a, b) = (normalize(a), normalize(b));
    !a.is_empty() && !b.is_empty() && (a == b || (a.len().min(b.len()) >= 4 && (a.contains(&b) || b.contains(&a))))
}

pub fn artists_match(wanted: &[String], found: &str) -> bool {
    let found = normalize(found);
    wanted.iter().map(|a| normalize(a)).any(|a| !a.is_empty() && (found.contains(&a) || (found.len() >= 3 && a.contains(&found))))
}

/// The best LRCLIB record for this song: same title and artist, close in length, synced
/// lyrics before plain ones.
/// For uploads from labels and channels ("Kesariya - Brahmastra | Ranbir Kapoor | Pritam |
/// Arijit Singh" by "Sony Music India"): the likely song names, and the people credited in
/// the other "|" parts.
pub fn upload_parts(title: &str) -> (Vec<String>, Vec<String>) {
    let mut rest = title.trim().to_string();
    for prefix in ["full video:", "full song:", "full audio:", "lyrical video:", "lyric video:", "lyrical:", "official video:", "video:", "audio:"] {
        if rest.to_lowercase().starts_with(prefix) { rest = rest[prefix.len()..].trim().to_string(); }
    }
    let segments: Vec<&str> = rest.split('|').map(str::trim).filter(|s| !s.is_empty()).collect();
    let Some(first) = segments.first() else { return (Vec::new(), Vec::new()) };
    let mut names: Vec<String> = vec![first.to_string()];
    for cut in [" - ", ": ", " – "] {
        if let Some((a, b)) = first.split_once(cut) { names.push(a.into()); names.push(b.into()); }
    }
    let mut titles: Vec<String> = Vec::new();
    for name in names {
        let mut t = name.clone();
        for marker in [" (", " ["] { if let Some(i) = t.find(marker) { if i > 0 { t.truncate(i); } } }
        loop {
            let lower = t.to_lowercase();
            let Some(tail) = ["full song with lyrics", "full video song", "full song", "full video", "with lyrics", "video song", "lyrical video", "lyrics", "lyrical", "title track", "official video", "official audio", "song"]
                .iter().find(|w| lower.ends_with(*w) && lower.len() > w.len() + 2) else { break };
            t.truncate(t.len() - tail.len());
            t = t.trim().to_string();
        }
        let words: Vec<&str> = t.split_whitespace().collect();
        if !t.is_empty() && !titles.iter().any(|x| x.eq_ignore_ascii_case(&t)) { titles.push(t.clone()); }
        // "Tum Hi Ho Aashiqui 2": the film's name is often run on after the song's.
        if words.len() > 3 {
            for n in (2..words.len()).rev().take(2) {
                let p = words[..n].join(" ");
                if !titles.iter().any(|x| x.eq_ignore_ascii_case(&p)) { titles.push(p); }
            }
        }
    }
    let mut credits = Vec::new();
    for segment in segments.iter().skip(1) {
        let split = segment.replace(" x ", ",").replace(" X ", ",").replace(" & ", ",").replace(" and ", ",").replace(" feat. ", ",");
        for name in split.split(',').map(str::trim) {
            if name.len() > 2 && !credits.iter().any(|c: &String| c.eq_ignore_ascii_case(name)) { credits.push(name.to_string()); }
        }
    }
    (titles, credits)
}

/// A record with exactly this title, preferring one whose artist is named anywhere in the
/// upload's title, then timed lyrics, then the nearest length.
fn by_title<'a>(records: impl IntoIterator<Item = &'a serde_json::Value>, title: &str, upload: &str, duration: f64) -> Option<&'a serde_json::Value> {
    let wanted = normalize(title);
    records.into_iter()
        .filter(|v| !wanted.is_empty() && normalize(v["trackName"].as_str().unwrap_or("")) == wanted)
        .filter(|v| !v["syncedLyrics"].as_str().unwrap_or("").trim().is_empty() || !v["plainLyrics"].as_str().unwrap_or("").trim().is_empty())
        .min_by(|a, b| {
            let score = |v: &serde_json::Value| {
                let named = names(v, upload);
                let unsynced = v["syncedLyrics"].as_str().unwrap_or("").trim().is_empty();
                let length = v["duration"].as_f64().unwrap_or(0.);
                let gap = if duration > 0. && length > 0. { (length - duration).abs().min(60.) } else { 0. };
                (if named { 0. } else { 1000. }) + if unsynced { 500. } else { 0. } + gap
            };
            score(a).total_cmp(&score(b))
        })
}

/// Whether an upload's title names the record's artist, or the album or film it is from
/// (film songs are uploaded with the film's name and its actors, not the singer).
fn names(record: &serde_json::Value, upload: &str) -> bool {
    let upload = format!(" {} ", spaced(upload));
    let within = |words: &str| { let words = spaced(words); words.len() > 2 && upload.contains(&format!(" {words} ")) };
    let artist = record["artistName"].as_str().unwrap_or("");
    let album = record["albumName"].as_str().unwrap_or("");
    // "Aashiqui 2 (Original Motion Picture Soundtrack)" is "Aashiqui 2"; a single's album is
    // only the song's title again.
    let album = album.split(['(', '[']).next().unwrap_or("").split(" - ").next().unwrap_or("").trim();
    within(artist) || (normalize(album) != normalize(record["trackName"].as_str().unwrap_or("")) && within(album))
}
/// Lower case words, single spaces between them.
fn spaced(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Whether a record found by its title alone can be shown: `Some(true)` when the upload names
/// its artist or film, `Some(false)` (shown with a note) when only its length agrees, to within three
/// seconds, and `None` otherwise: many songs share a name.
fn trusted(record: &serde_json::Value, upload: &str, duration: f64) -> Option<bool> {
    if names(record, upload) { return Some(true); }
    let length = record["duration"].as_f64().unwrap_or(0.);
    (duration > 0. && length > 0. && (length - duration).abs() <= 3.).then_some(false)
}

/// The same song in another cut (radio edit, extended mix, film version): same title and
/// artist and the nearest length, whatever the gap. Its timings would not fit, so callers
/// show only its words.
pub fn closest<'a>(records: &'a [serde_json::Value], title: &str, artists: &[String], duration: f64) -> Option<&'a serde_json::Value> {
    records.iter()
        .filter(|v| titles_match(v["trackName"].as_str().unwrap_or(""), title))
        .filter(|v| artists_match(artists, v["artistName"].as_str().unwrap_or("")))
        .filter(|v| !v["plainLyrics"].as_str().unwrap_or("").trim().is_empty() || !v["syncedLyrics"].as_str().unwrap_or("").trim().is_empty())
        .min_by(|a, b| {
            let gap = |v: &serde_json::Value| if duration > 0. { (v["duration"].as_f64().unwrap_or(0.) - duration).abs() } else { 0. };
            gap(a).total_cmp(&gap(b))
        })
}

/// A record's lyrics, noted as loosely timed when it is a recording of another length.
fn fitted(record: &serde_json::Value, duration: f64) -> Lyrics {
    let length = record["duration"].as_f64().unwrap_or(0.);
    let lyrics = decode(record);
    Lyrics { loose: lyrics.synced && duration > 0. && length > 0. && (length - duration).abs() > OTHER, ..lyrics }
}

/// Lyrics as words only, without timings.
fn words_only(mut lyrics: Lyrics) -> Lyrics {
    if lyrics.plain.trim().is_empty() {
        lyrics.plain = lyrics.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
    }
    lyrics.lines.clear();
    lyrics.synced = false;
    lyrics
}

pub fn pick<'a>(records: &'a [serde_json::Value], title: &str, artists: &[String], duration: f64) -> Option<&'a serde_json::Value> {
    records.iter()
        .filter(|v| titles_match(v["trackName"].as_str().unwrap_or(""), title))
        .filter(|v| artists_match(artists, v["artistName"].as_str().unwrap_or("")))
        .filter(|v| v["instrumental"].as_bool() == Some(true) || !v["syncedLyrics"].as_str().unwrap_or("").trim().is_empty() || !v["plainLyrics"].as_str().unwrap_or("").trim().is_empty())
        .filter_map(|v| {
            let length = v["duration"].as_f64().unwrap_or(0.);
            let gap = if duration > 0. && length > 0. { (length - duration).abs() } else { 5. };
            if gap > 20. { return None; }
            let unsynced = v["syncedLyrics"].as_str().unwrap_or("").trim().is_empty();
            Some((gap + if unsynced { 500. } else { 0. }, v))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, v)| v)
}

#[cfg(not(target_arch = "wasm32"))]
fn lrclib(path: &str, params: &[(&str, &str)]) -> Option<serde_json::Value> {
    let mut url = url::Url::parse(&format!("https://lrclib.net/api/{path}")).ok()?;
    url.query_pairs_mut().extend_pairs(params);
    for attempt in 0..2 {
        match get(url.as_str()) {
            Ok((200..=299, body)) => return serde_json::from_slice(&body).ok(),
            Ok((404, _)) => return None,
            _ if attempt == 0 => std::thread::sleep(std::time::Duration::from_millis(600)),
            _ => {}
        }
    }
    None
}

const AGENT: &str = "SkewPlay/4.0 (Rust desktop; https://skewplay.vercel.app)";

/// One shared client that also trusts the system's certificates (for antivirus or company
/// proxies that inspect HTTPS).
#[cfg(feature = "desktop")]
pub fn get(url: &str) -> Result<(u16, Vec<u8>), String> {
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    let client = CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder().user_agent(AGENT).timeout(std::time::Duration::from_secs(12)).build().unwrap_or_default()
    });
    let response = client.get(url).send().map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    Ok((status, response.bytes().map_err(|e| e.to_string())?.to_vec()))
}

#[cfg(not(feature = "desktop"))]
fn get(url: &str) -> Result<(u16, Vec<u8>), String> {
    let mut request = ehttp::Request::get(url);
    request.headers.insert("User-Agent", AGENT);
    ehttp::fetch_blocking(&request).map(|r| (r.status, r.bytes))
}

/// A recording this many seconds longer or shorter still has the same timings.
const SAME: f64 = 2.5;
/// Past this many it is another version, whose timings can drift.
const OTHER: f64 = 5.;

/// Asks every site that times songs by word, or for the very video, at the same time as LRCLIB,
/// and takes the timing that fits this recording best.
#[cfg(feature = "desktop")]
fn best_timed(track: &crate::model::Track, title: &str, short: &str, artists: &[String], duration: f64) -> (Option<Lyrics>, Option<String>) {
    let primary = artists[0].as_str();
    let length = format!("{duration:.0}");
    std::thread::scope(|s| {
        let amll = s.spawn(|| crate::timing::amll::find(track, short, artists));
        let video = s.spawn(|| crate::native::valid_id(&track.id).then(|| crate::music::timed_lyrics(&track.id)));
        let exact = s.spawn(|| {
            let mut params = vec![("track_name", title), ("artist_name", primary)];
            if duration > 0. { params.push(("duration", length.as_str())); }
            lrclib("get", &params)
        });
        let mut records = match lrclib("search", &[("track_name", short), ("artist_name", primary)]) { Some(serde_json::Value::Array(all)) => all, _ => Vec::new() };
        if let Ok(Some(first)) = exact.join() { records.retain(|r| r["id"] != first["id"]); records.insert(0, first); }
        let (lines, words) = video.join().ok().flatten().unwrap_or_default();
        let song = |lines| Lyrics { lines, synced: true, title: title.to_owned(), artist: primary.to_owned(), source: "YouTube Music".into(), ..Default::default() };
        let fitting = records.iter()
            .filter(|v| titles_match(v["trackName"].as_str().unwrap_or(""), short) && artists_match(artists, v["artistName"].as_str().unwrap_or("")))
            .filter(|v| duration > 0. && (v["duration"].as_f64().unwrap_or(0.) - duration).abs() <= SAME)
            .map(decode).filter(|l| l.synced).take(8).collect();
        let found = crate::timing::choose(crate::timing::Found { exact: (!lines.is_empty()).then(|| song(lines)), spelled: amll.join().ok().flatten(), fitting });
        (found.map(|l| Lyrics { title: title.to_owned(), artist: primary.to_owned(), ..l }), words)
    })
}

/// First the best timing for this very recording (`best_timed`), then in turn: LRCLIB's exact lookup, its searches by title and artist, by
/// free text, and by title alone (with forgiving matching), then the lyrics YouTube Music
/// shows for the song. Timed lyrics win over plain ones from any step.
#[cfg(not(target_arch = "wasm32"))]
pub fn find(track: &crate::model::Track, duration: f64) -> Result<Lyrics, String> {
    // "Song - Remastered 2011": lyrics sites list the song by its name alone.
    if let Some((name, _)) = track.title.split_once(" - ").filter(|(_, tail)| track.is_spotify() && ["remaster", "edit", "mono", "stereo", "from ", "version"].iter().any(|w| tail.to_lowercase().contains(w))) {
        return find(&crate::model::Track { title: name.to_owned(), ..track.clone() }, duration);
    }
    let (title, artists) = query(track);
    let duration = if duration > 0. { duration } else { listed_duration(track) };
    let primary = artists[0].clone();
    // Everything the song says about itself: its title may name the film or album, or its album may.
    let upload = format!("{} {}", track.title, track.album);
    let short = {
        let mut t = title.clone();
        for cut in [" (", " [", " - "] { if let Some(i) = t.find(cut) { if i > 0 { t.truncate(i); } } }
        t.trim().to_string()
    };
    #[cfg(feature = "desktop")]
    let shown_words = match best_timed(track, &title, if short.is_empty() { &title } else { &short }, &artists, duration) { (Some(found), _) => return Ok(found), (None, words) => words };
    let mut plain: Option<Lyrics> = None;
    // Timed (or instrumental) lyrics end the search; the first plain ones are kept in case.
    fn take_into(plain: &mut Option<Lyrics>, lyrics: Lyrics) -> Option<Lyrics> {
        if lyrics.synced || lyrics.instrumental { return Some(lyrics); }
        if plain.is_none() && !lyrics.plain.trim().is_empty() { *plain = Some(lyrics); }
        None
    }
    macro_rules! take { ($l:expr) => { take_into(&mut plain, $l) }; }
    let length = format!("{duration:.0}");
    let mut titles = vec![title.clone()];
    if short != title && !short.is_empty() { titles.push(short.clone()); }
    for t in &titles {
        let mut params = vec![("track_name", t.as_str()), ("artist_name", primary.as_str())];
        if duration > 0. { params.push(("duration", length.as_str())); }
        if let Some(found) = lrclib("get", &params) { if let Some(l) = take!(decode(&found)) { return Ok(l); } }
    }
    let searches: Vec<Vec<(&str, String)>> = vec![
        vec![("track_name", short.clone()), ("artist_name", primary.clone())],
        vec![("q", format!("{short} {primary}"))],
        vec![("track_name", short.clone())],
    ];
    let mut seen = Vec::new();
    for search in searches {
        let params: Vec<(&str, &str)> = search.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let Some(serde_json::Value::Array(records)) = lrclib("search", &params) else { continue };
        if let Some(best) = pick(&records, &title, &artists, duration) {
            if let Some(l) = take!(fitted(best, duration)) { return Ok(l); }
        }
        seen.extend(records);
    }
    // Uploads from labels and channels: song names from the "|" title, singers from its credits.
    let (upload_titles, credits) = upload_parts(&track.title);
    let mut everyone = artists.clone();
    everyone.extend(credits.iter().cloned());
    let mut found_named = None;
    for candidate in upload_titles.iter().filter(|t| !t.eq_ignore_ascii_case(&short)).take(5) {
        let Some(serde_json::Value::Array(records)) = lrclib("search", &[("track_name", candidate.as_str())]) else { continue };
        if let Some(best) = pick(&records, candidate, &everyone, duration) {
            if let Some(l) = take!(fitted(best, duration)) { return Ok(l); }
        }
        if found_named.is_none() {
            if let Some(best) = by_title(&records, candidate, &upload, duration) {
                if names(best, &upload) { found_named = Some(best.clone()); }
            }
        }
        seen.extend(records);
    }
    if let Some(best) = found_named { if let Some(l) = take!(fitted(&best, duration)) { return Ok(l); } }
    if plain.is_none() {
        if let Some(other) = closest(&seen, &title, &everyone, duration) { plain = Some(words_only(decode(other))); }
    }
    // Still nothing: the song's own name with whoever sings it most often.
    if plain.is_none() {
        let name = upload_titles.first().cloned().unwrap_or(short.clone());
        for candidate in std::iter::once(name.clone()).chain(upload_titles.iter().skip(1).cloned()).take(3) {
            if let Some((best, unsure)) = by_title(seen.iter().filter(|v| trusted(v, &upload, duration).is_some()), &candidate, &upload, duration).and_then(|v| Some((v, !trusted(v, &upload, duration)?))) {
                let found = Lyrics { unsure, ..fitted(best, duration) };
                if let Some(l) = take!(found) { return Ok(l); }
            }
        }
    }
    #[cfg(feature = "desktop")]
    if plain.is_none() {
        if let Some(words) = shown_words {
            return Ok(Lyrics { plain: words, title, artist: primary, source: "YouTube Music".into(), ..Default::default() });
        }
    }
    plain.ok_or_else(|| "No lyrics found for this song yet. Try Refresh lyrics later; lyrics sites add songs all the time.".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_multiple_timestamps_and_fractions() {
        let lines = parse_lrc("[ar:Example]\n[00:01.50][00:03.20]First\n[00:05.000]Second");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1].time, 3.2);
        assert_eq!(active_index(&lines, 0.), None);
        assert_eq!(active_index(&lines, 3.3), Some(1));
    }
    #[test]
    fn a_shared_title_alone_is_not_enough() {
        let hello = serde_json::json!({"trackName":"Hello","artistName":"Adele","duration":295.0});
        assert_eq!(trusted(&hello, "Hello | Adele | Live", 100.), Some(true));
        assert_eq!(trusted(&hello, "Hello", 296.), Some(false));
        assert_eq!(trusted(&hello, "Hello", 240.), None);
        assert_eq!(trusted(&hello, "Hello", 0.), None);
        let film = serde_json::json!({"trackName":"Tum Hi Ho","artistName":"Arijit Singh","albumName":"Aashiqui 2 (Original Motion Picture Soundtrack)","duration":262.0});
        assert_eq!(trusted(&film, "Tum Hi Ho Aashiqui 2 Full Song With Lyrics", 0.), Some(true));
        assert_eq!(trusted(&film, "Tum Hi Ho cover", 0.), None);
        let single = serde_json::json!({"trackName":"Stay","artistName":"Someone","albumName":"Stay - Single","duration":100.0});
        assert_eq!(trusted(&single, "Stay (Official Video)", 200.), None, "a single's album says nothing");
    }
    #[test]
    fn strips_video_decoration() {
        let t = crate::model::Track {
            title: "Artist - Song (Official Music Video)".into(),
            artist: "ArtistVEVO".into(),
            ..Default::default()
        };
        assert_eq!(clean(&t), ("Song".into(), "Artist".into()));
    }
    #[test]
    fn matching_ignores_decoration_and_credits() {
        assert_eq!(normalize("Blinding Lights (Remastered 2020) [feat. X]"), "blinding lights");
        assert_eq!(normalize("Señorita - Live"), "señorita");
        let t = crate::model::Track { title: "Die With A Smile".into(), artist: "Song • Lady Gaga & Bruno Mars • 4:12".into(), ..Default::default() };
        let (title, artists) = query(&t);
        assert_eq!(title, "Die With A Smile");
        assert_eq!(artists, vec!["Lady Gaga".to_string(), "Bruno Mars".to_string()]);
        assert_eq!(listed_duration(&t), 252.);
        let records: Vec<serde_json::Value> = serde_json::from_str(r#"[
            {"trackName":"Die With A Smile","artistName":"Bruno Mars","duration":400,"syncedLyrics":"[00:01]too long"},
            {"trackName":"Die with a smile (Explicit)","artistName":"Lady Gaga, Bruno Mars","duration":251,"plainLyrics":"plain"},
            {"trackName":"Die With A Smile","artistName":"Lady Gaga & Bruno Mars","duration":253,"syncedLyrics":"[00:01]right"},
            {"trackName":"Die With A Smile","artistName":"Someone Else","duration":252,"syncedLyrics":"[00:01]cover"}
        ]"#).unwrap();
        let best = pick(&records, &title, &artists, 252.).unwrap();
        assert_eq!(best["syncedLyrics"], "[00:01]right");
        assert!(pick(&records, "Other Song", &artists, 252.).is_none());
    }
    #[test]
    #[ignore = "calls the public LRCLIB service"]
    fn live_provider_returns_timed_lines() {
        let (tx, rx) = std::sync::mpsc::channel();
        let track = crate::model::Track {
            id: "JGwWNGJdvx8".into(),
            title: "Shape of You".into(),
            artist: "Ed Sheeran".into(),
            image: String::new(), ..Default::default()
        };
        fetch(track, 263., move |result| {
            let _ = tx.send(result);
        });
        let lyrics = rx
            .recv_timeout(std::time::Duration::from_secs(45))
            .expect("lyrics response")
            .expect("provider lookup");
        assert!(lyrics.synced);
        assert!(lyrics.lines.len() > 10);
        println!(
            "Verified timed lyrics: {} lines; timestamps ordered",
            lyrics.lines.len()
        );
        assert!(lyrics.lines.windows(2).all(|w| w[0].time <= w[1].time));
    }
}
#[cfg(test)]
mod coverage {
    #[test]
    fn reads_label_upload_titles() {
        let (titles, credits) = super::upload_parts("Full Video: Apna Bana Le | Bhediya | Varun Dhawan, Kriti Sanon| Sachin-Jigar,Arijit Singh");
        assert_eq!(titles[0], "Apna Bana Le");
        assert!(credits.contains(&"Arijit Singh".to_string()));
        let (titles, _) = super::upload_parts("Tum Hi Ho Aashiqui 2 Full Song With Lyrics | Aditya Roy Kapur");
        assert!(titles.contains(&"Tum Hi Ho".to_string()));
        let (titles, _) = super::upload_parts("Kesariya - Brahmastra | Pritam");
        assert!(titles.contains(&"Kesariya".to_string()));
    }

    #[test]
    fn other_cut_gives_words_without_timings() {
        let records: Vec<serde_json::Value> = serde_json::from_str(r#"[
            {"trackName":"Shiddat","artistName":"Deb","duration":194,"syncedLyrics":"[00:01.00]wrong"},
            {"trackName":"Shiddat Title Track (From \"Shiddat\")","artistName":"Manan Bhardwaj","duration":231,"syncedLyrics":"[00:01.00]one\n[00:02.00]two"}
        ]"#).unwrap();
        let artists = vec!["Manan Bhardwaj".to_string()];
        assert!(super::pick(&records, "Shiddat (Title Track)", &artists, 274.).is_none());
        let other = super::closest(&records, "Shiddat (Title Track)", &artists, 274.).unwrap();
        let words = super::words_only(super::decode(other));
        assert!(!words.synced && words.lines.is_empty());
        assert_eq!(words.plain, "one\ntwo");
    }

    /// Titles and artists as YouTube Music labels them, compared with the old exact lookup.
    #[test]
    #[ignore = "calls the public LRCLIB service"]
    fn finds_lyrics_for_typical_music_labels() {
        let songs = [
            ("Kesariya - Brahmastra | Ranbir Kapoor | Alia Bhatt | Pritam | Arijit Singh | Amitabh", "Sony Music India"),
            ("Full Video: Apna Bana Le | Bhediya | Varun Dhawan, Kriti Sanon| Sachin-Jigar,Arijit Singh", "T-Series"),
            ("Tum Hi Ho Aashiqui 2 Full Song With Lyrics | Aditya Roy Kapur, Shraddha Kapoor", "T-Series"),
            ("Shape of You", "Ed Sheeran • Shape of You (Official Music Video) • 6.4B views"),
            ("Ed Sheeran - Perfect (Official Music Video)", "Ed Sheeran"),
            ("The Weeknd - Blinding Lights (Official Video)", "TheWeekndVEVO"),
            ("Billie Eilish - BIRDS OF A FEATHER (Official Music Video)", "Billie Eilish"),
            ("Imagine Dragons - Believer", "ImagineDragonsVEVO"),
            ("Pasoori | Ali Sethi x Shae Gill | Coke Studio Season 14", "Coke Studio"),
            ("Dua Lipa - Levitating (Official Lyrics Video)", "Dua Lipa"),
            ("Diljit Dosanjh: Lover (Official Music Video) Intense | Raj Ranjodh", "Diljit Dosanjh"),
            ("Stay", "The Kid LAROI & Justin Bieber • Video • 3:30"),
            ("Believer", "Imagine Dragons - Topic"),
            ("Calm Down (with Selena Gomez)", "Song • Rema & Selena Gomez • 3:59"),
            ("Ghungroo Song | War | Hrithik Roshan, Vaani Kapoor | Vishal and Shekhar | Arijit Singh, Shilpa Rao", "YRF"),
            ("Kya Mujhe Pyar Hai | Woh Lamhe | Kay Kay | Pritam", "Sony Music India"),

            ("Blinding Lights", "Song • The Weeknd • 3:20"),
            ("Die With A Smile", "Song • Lady Gaga & Bruno Mars • 4:12"),
            ("Get Lucky (feat. Pharrell Williams & Nile Rodgers)", "Song • Daft Punk • 6:09"),
            ("Money Trees", "Song • Kendrick Lamar, Jay Rock • 6:26"),
            ("Here Comes The Sun (Remastered 2009)", "Song • The Beatles • 3:06"),
            ("Running Up That Hill (A Deal With God)", "Song • Kate Bush • 4:58"),
            ("Dreams (2004 Remaster)", "Song • Fleetwood Mac • 4:18"),
            ("good 4 u", "Song • Olivia Rodrigo • 2:58"),
            ("Kill Bill", "Song • SZA • 2:34"),
            ("NOID", "Song • Tyler, The Creator • 5:00"),
            ("Arctic Monkeys - 505 (Official Audio)", "Arctic Monkeys"),
            ("Apna Bana Le", "Song • Sachin-Jigar & Arijit Singh • 4:21"),
            ("Chaleya (From \"Jawan\")", "Song • Anirudh Ravichander, Arijit Singh & Shilpa Rao • 3:20"),
            ("Despacito", "Song • Luis Fonsi & Daddy Yankee • 3:48"),
            ("Idol", "Song • YOASOBI • 3:33"),
            ("Bohemian Rhapsody (Remastered 2011)", "Song • Queen • 5:55"),
            ("Mockingbird", "Eminem - Topic"),
            ("Brown Munde", "Song • AP Dhillon, Gurinder Gill & Shinda Kahlon • 4:27"),
            ("Kun Faya Kun", "Song • A.R. Rahman, Javed Ali & Mohit Chauhan • 7:53"),
            ("Tití Me Preguntó", "Song • Bad Bunny • 4:03"),
            ("Ainsi bas la vida", "Song • Indila • 3:30"),
            ("Shiddat (Title Track)", "Song • Manan Bhardwaj • 4:34"),
            ("Raataan Lambiyan (From \"Shershaah\")", "Song • Tanishk Bagchi, Jubin Nautiyal & Asees Kaur • 3:50"),
        ];
        let (mut found, mut synced, mut old) = (0, 0, 0);
        for (title, artist) in songs {
            let track = crate::model::Track { id: String::new(), title: title.into(), artist: artist.into(), image: String::new(), ..Default::default() };
            let result = super::find(&track, 0.);
            let (t, a) = super::clean(&track);
            let mut url = url::Url::parse("https://lrclib.net/api/get").unwrap();
            url.query_pairs_mut().append_pair("track_name", &t).append_pair("artist_name", &a);
            if matches!(super::get(url.as_str()), Ok((200, _))) { old += 1; }
            match &result {
                Ok(l) => { found += 1; if l.synced { synced += 1; } println!("OK   {title} — {} ({}, {} lines, {})", l.artist, if l.synced { "timed" } else { "plain" }, l.lines.len(), l.source); }
                Err(e) => println!("MISS {title}: {e}"),
            }
        }
        println!("new: {found}/{} found, {synced} timed; old exact lookup: {old}/{}", songs.len(), songs.len());
        assert!(found >= songs.len() - 1);
    }
}
