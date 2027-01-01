//! Lyrics timed word by word, or for the very recording that plays: reading what the lyrics
//! sites answer, checking timings against each other, and choosing between them.
use crate::lyrics::{Line, Lyrics, Word};

/// A clock time in seconds: "1:02:03.4", "02:03.45", "123.4" or "123.4s".
fn clock(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches('s');
    s.split(':').try_fold(0., |all, part| part.parse::<f64>().ok().filter(|p| *p >= 0. && p.is_finite()).map(|p| all * 60. + p))
}

/// Lines in order, each with a sensible end and words inside it, and an empty line where the
/// singing stops for a while.
fn tidy(mut lines: Vec<Line>) -> Vec<Line> {
    lines.retain(|l| l.time.is_finite());
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    let next: Vec<Option<f64>> = (0..lines.len()).map(|i| lines.get(i + 1).map(|n| n.time)).collect();
    let mut out = Vec::with_capacity(lines.len());
    for (mut line, next) in lines.into_iter().zip(next) {
        line.words.retain(|w| !w.text.trim().is_empty() && w.time.is_finite() && w.end.is_finite());
        line.words.sort_by(|a, b| a.time.total_cmp(&b.time));
        for w in &mut line.words { w.end = w.end.max(w.time); }
        line.end = line.end.or(line.words.last().map(|w| w.end)).filter(|e| *e > line.time);
        let stop = line.end.filter(|_| !line.text.trim().is_empty());
        out.push(line);
        if let (Some(end), Some(next)) = (stop, next) {
            if next - end > 6. { out.push(Line { time: end + 0.8, ..Default::default() }); }
        }
    }
    out
}

/// The lines of a Lyricsfile, the YAML that LRCLIB keeps word timings in.
pub fn lyricsfile(yaml: &str) -> Vec<Line> {
    let Ok(file) = serde_yaml_ng::from_str::<serde_json::Value>(yaml) else { return Vec::new() };
    let seconds = |v: &serde_json::Value| v.as_f64().map(|ms| ms / 1000.);
    let lines = file["lines"].as_array().into_iter().flatten().filter_map(|l| {
        let words: Vec<_> = l["words"].as_array().into_iter().flatten().collect();
        let time = seconds(&l["start_ms"]).or_else(|| seconds(&words.first()?["start_ms"]))?;
        let end = seconds(&l["end_ms"]);
        let begins: Vec<_> = words.iter().map(|w| seconds(&w["start_ms"])).collect();
        let words = words.iter().enumerate().filter_map(|(i, w)| {
            let time = begins[i]?;
            // A word without an end lasts until the next one.
            let end = seconds(&w["end_ms"]).or_else(|| begins.get(i + 1).copied().flatten()).or(end).unwrap_or(time + 0.4);
            Some(Word { time, end, text: w["text"].as_str()?.to_owned() })
        }).collect();
        Some(Line { time, end, text: l["text"].as_str().unwrap_or("").trim().to_owned(), words, pace: 0. })
    }).collect();
    tidy(lines)
}

/// The lines of the TTML that the AMLL database keeps.
pub fn ttml(xml: &str) -> Vec<Line> {
    let Ok(page) = roxmltree::Document::parse(xml) else { return Vec::new() };
    let at = |n: &roxmltree::Node, name: &str| n.attribute(name).and_then(clock);
    let lines = page.descendants().filter(|n| n.has_tag_name_local("p")).filter_map(|p| {
        let mut words: Vec<Word> = Vec::new();
        let mut text = String::new();
        for part in p.children() {
            if part.is_text() {
                // The spaces between words stand between their elements; line breaks are layout.
                let s = part.text().unwrap_or("");
                if s.trim().is_empty() { if !s.contains('\n') { text.push(' '); } } else { text.push_str(s); }
                continue;
            }
            // Translations, romanised words and voices in the background are marked by a role.
            if !part.has_tag_name_local("span") || part.attributes().any(|a| a.name() == "role") { continue; }
            let word = part.text().unwrap_or("");
            text.push_str(word);
            if let (Some(time), Some(end)) = (at(&part, "begin"), at(&part, "end")) { words.push(Word { time, end, text: word.to_owned() }); }
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let time = at(&p, "begin").or(words.first().map(|w| w.time))?;
        (!text.is_empty()).then_some(Line { time, end: at(&p, "end"), text, words, pace: 0. })
    }).collect();
    let mut lines = tidy(lines);
    unglue(&mut lines);
    lines
}
/// Some files have no space between any two words: "Allyousayisabunchoflies". Each word has its
/// own time there, so the spaces can be put back between words in Latin letters.
fn unglue(lines: &mut [Line]) {
    let latin = |c: Option<char>| c.is_some_and(|c| c.is_alphabetic() && !crate::romanize::needs(c.encode_utf8(&mut [0; 4])) || matches!(c, '\'' | '’' | ',' | '.' | '!' | '?'));
    // "It" "'" "s" is one word.
    let quote = |c: Option<char>| matches!(c, Some('\'' | '’'));
    let bare = |w: &Word| w.text.trim().trim_matches(['\'', '’']).chars().count();
    let side = |w: &[Word]| !(quote(w[1].text.chars().next()) || quote(w[0].text.chars().last()) && (bare(&w[0]) == 0 || bare(&w[1]) <= 2)) && latin(w[0].text.chars().last()) && latin(w[1].text.chars().next());
    let (mut with, mut without) = (0, 0);
    for l in lines.iter() {
        let pairs = l.words.windows(2).filter(|w| side(w)).count();
        if pairs >= 2 { if l.text.contains(' ') { with += 1; } else { without += 1; } }
    }
    // One line of syllables, as in "ah-ah-ah", doesn't make such a file.
    if without < 4 || without < with * 4 { return; }
    for l in lines.iter_mut().filter(|l| !l.text.contains(' ')) {
        let text = l.words.iter().enumerate().fold(String::new(), |mut all, (i, w)| { if i > 0 && side(&l.words[i - 1..=i]) { all.push(' '); } all.push_str(w.text.trim()); all });
        if text.chars().filter(|c| *c != ' ').eq(l.text.chars()) { l.text = text; }
    }
}
trait Local { fn has_tag_name_local(&self, name: &str) -> bool; }
impl Local for roxmltree::Node<'_, '_> { fn has_tag_name_local(&self, name: &str) -> bool { self.is_element() && self.tag_name().name() == name } }

/// The timed lines in a lyrics page of YouTube Music, as its phone app gets them.
pub fn cues(page: &serde_json::Value) -> Vec<Line> {
    use serde_json::Value;
    fn data(v: &Value) -> Option<&Vec<Value>> {
        match v {
            Value::Object(map) => map.get("timedLyricsData").and_then(Value::as_array).or_else(|| map.values().find_map(data)),
            Value::Array(all) => all.iter().find_map(data),
            _ => None,
        }
    }
    let ms = |v: &Value| v.as_f64().or_else(|| v.as_str()?.parse().ok()).map(|ms| ms / 1000.);
    tidy(data(page).into_iter().flatten().filter_map(|l| {
        let cue = &l["cueRange"];
        let text = l["lyricLine"].as_str()?.trim().trim_matches('♪').trim().to_owned();
        Some(Line { time: ms(&cue["startTimeMilliseconds"])?, end: ms(&cue["endTimeMilliseconds"]).filter(|_| !text.is_empty()), text, words: Vec::new(), pace: 0. })
    }).collect())
}

/// How two timings of the same words differ.
#[derive(Clone, Copy, Debug)]
pub struct Match {
    /// Seconds to add to the second one to meet the first.
    pub offset: f64,
    /// How far lines still are from each other then: nine in ten are closer than this.
    pub spread: f64,
}
/// Pairs up the lines both have, in order, and compares their times. `None` when they share too
/// little to tell.
pub fn compare(first: &[Line], second: &[Line]) -> Option<Match> {
    let plain = |lines: &[Line]| -> Vec<(f64, String)> {
        lines.iter().map(|l| (l.time, l.text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>())).filter(|l| !l.1.is_empty()).collect()
    };
    let (a, b) = (plain(first), plain(second));
    if a.len() > 400 || b.len() > 400 { return None; }
    // The longest run of lines that both have in the same order.
    let mut best = vec![vec![0u16; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            best[i][j] = if a[i].1 == b[j].1 { best[i + 1][j + 1] + 1 } else { best[i + 1][j].max(best[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut apart) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i].1 == b[j].1 { apart.push(a[i].0 - b[j].0); i += 1; j += 1; } else if best[i + 1][j] >= best[i][j + 1] { i += 1; } else { j += 1; }
    }
    if apart.len() < 4 || apart.len() * 5 < a.len().min(b.len()) * 2 { return None; }
    apart.sort_by(f64::total_cmp);
    let offset = apart[apart.len() / 2];
    let mut left: Vec<f64> = apart.iter().map(|d| (d - offset).abs()).collect();
    left.sort_by(f64::total_cmp);
    Some(Match { offset, spread: left[(left.len() - 1) * 9 / 10] })
}
/// Two timings follow each other when nearly every line keeps the same distance.
const STEADY: f64 = 0.45;

pub fn shift(lines: &mut [Line], by: f64) {
    for l in lines {
        l.time = (l.time + by).max(0.);
        if let Some(end) = &mut l.end { *end = (*end + by).max(0.); }
        for w in &mut l.words { w.time = (w.time + by).max(0.); w.end = (w.end + by).max(0.); }
    }
}
pub fn by_word(l: &Lyrics) -> bool { l.lines.iter().filter(|l| !l.words.is_empty()).count() * 2 > l.lines.iter().filter(|l| !l.text.trim().is_empty()).count() }

/// Of several people's timings of one song, the one closest to what most of them say.
pub fn agreed(all: &[Lyrics]) -> Option<usize> {
    let cost = |i: usize| -> f64 {
        all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, other)| compare(&other.lines, &all[i].lines).map_or(1.5, |m| (m.offset.abs() + m.spread).min(1.5))).sum()
    };
    (0..all.len()).map(|i| (i, cost(i))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}

/// What the sites know about a song.
#[derive(Default)]
pub struct Found {
    /// Timed for the video that plays.
    pub exact: Option<Lyrics>,
    /// Timed by word, for a song of the same name; `sure` when it was looked up by the song's id.
    pub spelled: Option<(Lyrics, bool)>,
    /// Timed for a recording as long as this one, by different people.
    pub fitting: Vec<Lyrics>,
}
/// The best timing there is: by word where that fits the recording, else for the exact video,
/// else what most people agree on.
pub fn choose(found: Found) -> Option<Lyrics> {
    let Found { exact, spelled, mut fitting } = found;
    let agreed = agreed(&fitting);
    let measure = exact.as_ref().or(agreed.map(|i| &fitting[i]));
    let mut candidates: Vec<(Lyrics, bool)> = spelled.into_iter().filter(|s| by_word(&s.0)).collect();
    candidates.extend(fitting.iter().filter(|l| by_word(l)).map(|l| (l.clone(), measure.is_none())));
    let mut best: Option<(f64, Lyrics)> = None;
    for (mut words, sure) in candidates {
        let cost = match measure.and_then(|m| compare(&m.lines, &words.lines)) {
            // Another start, such as a video with an intro, is made up for; another cut can't be.
            Some(m) if m.spread <= STEADY && exact.is_some() => { if m.offset.abs() > 0.15 { shift(&mut words.lines, m.offset); } m.spread }
            Some(m) if m.spread <= STEADY && m.offset.abs() <= 0.7 => m.spread + m.offset.abs(),
            Some(_) if !sure || exact.is_some() => continue,
            None if !sure => continue,
            _ => 2.,
        };
        if best.as_ref().is_none_or(|b| cost < b.0) { best = Some((cost, words)); }
    }
    best.map(|b| b.1).or(exact).or_else(|| agreed.map(|i| fitting.swap_remove(i)))
}

/// The AMLL database: songs timed word by word by volunteers.
#[cfg(feature = "desktop")]
pub mod amll {
    use super::{ttml, Lyrics};
    const HOME: &str = "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/refs/heads/main";
    fn index_file() -> std::path::PathBuf { crate::native::data_dir().join("lyrics-index.jsonl") }
    fn read(url: &str) -> Option<String> { crate::lyrics::get(url).ok().filter(|(status, _)| *status == 200).and_then(|(_, body)| String::from_utf8(body).ok()) }
    fn lyrics(xml: &str) -> Option<Lyrics> {
        let lines = ttml(xml);
        (!lines.is_empty()).then(|| Lyrics { lines, synced: true, source: "AMLL".into(), ..Default::default() })
    }
    /// The song's lyrics, and whether they are surely this recording's.
    pub fn find(track: &crate::model::Track, title: &str, artists: &[String]) -> Option<(Lyrics, bool)> {
        if let Some(id) = track.id.strip_prefix("spotify:track:").filter(|id| id.bytes().all(|b| b.is_ascii_alphanumeric())) {
            if let Some(found) = read(&format!("{HOME}/spotify-lyrics/{id}.ttml")).and_then(|x| lyrics(&x)) { return Some((found, true)); }
        }
        let file = index_file();
        let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        // Once an hour at most, so that being offline doesn't hold up every song.
        static ASKED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        if age.is_none_or(|a| a.as_secs() > 7 * 86400) && asked.is_none_or(|t| t.elapsed().as_secs() > 3600) {
            *asked = Some(std::time::Instant::now());
            if let Some(index) = read(&format!("{HOME}/metadata/raw-lyrics-index.jsonl")).filter(|i| i.starts_with('{')) { let _ = crate::store::write(&file, index.as_bytes()); }
        }
        drop(asked);
        let name = search(std::io::BufReader::new(std::fs::File::open(&file).ok()?), title, artists)?;
        read(&format!("{HOME}/raw-lyrics/{name}")).and_then(|x| lyrics(&x)).map(|l| (l, false))
    }
    /// The newest file in the index for a song by this name and artist.
    pub(super) fn search(index: impl std::io::BufRead, title: &str, artists: &[String]) -> Option<String> {
        let mut found = None;
        for line in index.lines().map_while(Result::ok) {
            let Ok(song) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            let about = |key: &str| -> Vec<String> {
                song["metadata"].as_array().into_iter().flatten().filter(|m| m[0] == key).flat_map(|m| m[1].as_array().into_iter().flatten()).filter_map(|v| v.as_str().map(str::to_owned)).collect()
            };
            if !about("musicName").iter().any(|n| crate::lyrics::normalize(n) == crate::lyrics::normalize(title)) { continue; }
            if !about("artists").iter().any(|a| crate::lyrics::artists_match(artists, a)) { continue; }
            found = song["rawLyricFile"].as_str().filter(|f| f.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) && !f.contains("..")).map(str::to_owned).or(found);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(times: &[f64]) -> Lyrics {
        Lyrics { synced: true, lines: times.iter().enumerate().map(|(i, t)| Line { time: *t, text: format!("Line number {i}"), ..Default::default() }).collect(), ..Default::default() }
    }
    fn spelled(times: &[f64]) -> Lyrics {
        let mut l = song(times);
        for line in &mut l.lines { line.words = vec![Word { time: line.time, end: line.time + 1., text: line.text.clone() }]; }
        l
    }
    const TIMES: [f64; 6] = [5., 9., 14., 20., 26., 31.];

    #[test]
    fn a_lyricsfile_gives_words() {
        let lines = lyricsfile("version: '1.0'\nmetadata:\n  title: A\nlines:\n- text: Hold on\n  start_ms: 1000\n  end_ms: 3000\n  words:\n  - text: 'Hold '\n    start_ms: 1000\n    end_ms: 1400\n  - text: on\n    start_ms: 1500\n- text: Again\n  start_ms: 12000\nplain: |\n  Hold on\n");
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!((lines[0].time, lines[0].end), (1., Some(3.)));
        assert_eq!(lines[0].words.iter().map(|w| (w.time, w.end)).collect::<Vec<_>>(), [(1., 1.4), (1.5, 3.)]);
        assert!(lines[1].text.is_empty() && lines[1].time > 3., "a long pause is a break");
        assert!(lyricsfile("lines: 3").is_empty() && lyricsfile(": [").is_empty());
    }
    #[test]
    fn ttml_gives_words_without_translations() {
        let lines = ttml(r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata"><body dur="1:00"><div><p begin="00:01.500" end="00:03.000" ttm:agent="v1"><span begin="00:01.500" end="00:02.000">Be</span><span begin="00:02.000" end="00:02.200">lieve</span> <span begin="2.2" end="3">me</span><span ttm:role="x-translation" xml:lang="hi">x</span><span ttm:role="x-bg" begin="1" end="2"><span begin="1" end="2">(oh)</span></span></p></div></body></tt>"#);
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].text.as_str(), lines[0].words.len(), lines[0].time), ("Believe me", 3, 1.5));
    }
    #[test]
    fn a_file_without_spaces_gets_them_back() {
        let line = |parts: &str| Line { text: parts.replace('|', ""), words: parts.split('|').map(|t| Word { text: t.into(), ..Default::default() }).collect(), ..Default::default() };
        let mut all = vec![line("All|you|say|is|lies"), line("Com|plete|and|perfect"), line("I'm|so|tired"), line("Don|'|t|you|know|it|'s"), line("愛|して|る")];
        unglue(&mut all);
        assert_eq!((all[0].text.as_str(), all[2].text.as_str(), all[4].text.as_str()), ("All you say is lies", "I'm so tired", "愛してる"));
        assert_eq!(all[3].text, "Don't you know it's");
        let mut one = vec![line("Oh| |my| |own"), line("Ah|ah|ah")];
        unglue(&mut one);
        assert_eq!(one[1].text, "Ahahah");
    }
    /// Turns a file of the AMLL database into what SkewPlay keeps, for trying lyrics by hand.
    #[test]
    #[ignore = "reads SKEWPLAY_TTML and writes SKEWPLAY_TTML.json"]
    fn a_real_file_is_converted() {
        let path = std::env::var("SKEWPLAY_TTML").unwrap();
        let lines = ttml(&std::fs::read_to_string(&path).unwrap());
        let roman = crate::romanize::lines(&lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>()).unwrap_or_else(|e| { println!("{e}"); Vec::new() });
        let l = Lyrics { lines, roman, synced: true, source: "AMLL".into(), revision: crate::lyrics::REVISION, ..Default::default() };
        std::fs::write(format!("{path}.json"), serde_json::to_vec(&l).unwrap()).unwrap();
    }
    /// What real files of the AMLL database look like once they are read.
    #[test]
    #[ignore = "reads the .ttml files in the folder SKEWPLAY_TTMLS"]
    fn real_files_are_read_well() {
        let (mut files, mut all, mut empty) = (0, 0, 0);
        let (mut untimed, mut glued, mut late, mut instant, mut backwards) = (Vec::new(), Vec::new(), Vec::new(), 0, 0);
        for f in std::fs::read_dir(std::env::var("SKEWPLAY_TTMLS").unwrap()).unwrap().flatten() {
            let lines = ttml(&std::fs::read_to_string(f.path()).unwrap());
            files += 1;
            if lines.is_empty() { empty += 1; println!("nothing in {:?}", f.file_name()); }
            for (i, l) in lines.iter().enumerate() {
                if l.text.is_empty() { continue; }
                all += 1;
                let next = lines.get(i + 1);
                let s = crate::singing::Singing::of(l, next.map(|n| n.time));
                if !s.timed { untimed.push((f.file_name(), l.text.clone())); }
                let latin = l.text.chars().filter(|c| c.is_ascii_alphabetic()).count();
                if latin > 14 && !l.text.contains(' ') && l.words.len() > 2 { glued.push((f.file_name(), l.text.clone())); }
                if next.is_some_and(|n| !n.text.is_empty() && l.end.unwrap_or(0.) > n.time + 0.4) { late.push((f.file_name(), l.text.clone())); }
                instant += l.words.iter().filter(|w| w.end - w.time < 0.03).count();
                backwards += l.words.windows(2).filter(|w| w[1].time + 1e-6 < w[0].end - 0.05).count();
            }
        }
        println!("{files} files, {empty} empty, {all} lines; {} not timed, {} without spaces, {} still sung when the next begins; {instant} words without length, {backwards} that overlap", untimed.len(), glued.len(), late.len());
        for (name, some) in [("not timed", &untimed), ("without spaces", &glued), ("still sung", &late)] { for l in some.iter().step_by((some.len() / 8).max(1)).take(9) { println!("{name}: {l:?}"); } }
    }
    #[test]
    fn cues_of_the_exact_video_are_read() {
        let page = serde_json::json!({"contents":{"x":[{"model":{"timedLyricsModel":{"lyricsData":{"timedLyricsData":[
            {"lyricLine":"First","cueRange":{"startTimeMilliseconds":"9200","endTimeMilliseconds":"10630","metadata":{"id":"1"}}},
            {"lyricLine":"♪","cueRange":{"startTimeMilliseconds":"10630","endTimeMilliseconds":"14000"}}]}}}}]}});
        let lines = cues(&page);
        assert_eq!((lines[0].time, lines[0].end, lines[1].text.as_str()), (9.2, Some(10.63), ""));
        assert!(cues(&serde_json::json!({})).is_empty());
    }
    #[test]
    fn timings_are_compared_by_their_words() {
        let later: Vec<f64> = TIMES.iter().map(|t| t + 2.5).collect();
        let m = compare(&song(&later).lines, &song(&TIMES).lines).unwrap();
        assert!((m.offset - 2.5).abs() < 1e-9 && m.spread < 1e-9);
        assert!(compare(&song(&TIMES).lines, &song(&TIMES[..2]).lines).is_none());
    }
    #[test]
    fn words_are_moved_onto_the_exact_video_but_another_cut_is_refused() {
        let later: Vec<f64> = TIMES.iter().map(|t| t + 2.5).collect();
        let got = choose(Found { exact: Some(song(&later)), spelled: Some((spelled(&TIMES), false)), fitting: Vec::new() }).unwrap();
        assert_eq!((got.lines[0].time, got.lines[0].words[0].time), (7.5, 7.5));
        // A solo cut short: everything after it is off.
        let cut = [5., 9., 14., 32., 38., 43.];
        let got = choose(Found { exact: Some(song(&cut)), spelled: Some((spelled(&TIMES), true)), fitting: vec![song(&TIMES)] }).unwrap();
        assert!(got.lines[0].words.is_empty() && got.lines[3].time == 32.);
    }
    #[test]
    fn most_people_are_right() {
        let late: Vec<f64> = TIMES.iter().map(|t| t + 1.2).collect();
        let near: Vec<f64> = TIMES.iter().map(|t| t + 0.1).collect();
        let got = choose(Found { fitting: vec![song(&late), song(&TIMES), song(&near)], ..Default::default() }).unwrap();
        assert!(got.lines[0].time < 5.2);
        assert!(choose(Found::default()).is_none());
        // Word timings that no one else backs are only used when they were looked up by the song's id.
        assert!(choose(Found { spelled: Some((spelled(&TIMES), false)), ..Default::default() }).is_none());
        assert!(choose(Found { spelled: Some((spelled(&TIMES), true)), ..Default::default() }).is_some());
        assert!(!choose(Found { fitting: vec![song(&TIMES), spelled(&near)], ..Default::default() }).unwrap().lines[0].words.is_empty());
    }
    #[cfg(feature = "desktop")]
    #[test]
    fn the_index_is_searched_by_name_and_artist() {
        let index = r#"{"metadata":[["musicName",["Halo"]],["artists",["Beyoncé"]]],"rawLyricFile":"1-a.ttml"}
{"metadata":[["musicName",["Halo"]],["artists",["Someone"]]],"rawLyricFile":"2-b.ttml"}
{"metadata":[["musicName",["Halo"]],["artists",["Beyoncé"]]],"rawLyricFile":"../3.ttml"}"#;
        assert_eq!(amll::search(index.as_bytes(), "Halo", &["Beyoncé".into()]).as_deref(), Some("1-a.ttml"));
        assert_eq!(amll::search(index.as_bytes(), "Hello", &["Beyoncé".into()]), None);
    }
}
