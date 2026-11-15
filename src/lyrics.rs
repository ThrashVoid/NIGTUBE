use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Line {
    pub time: f64,
    pub text: String,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub plain: String,
    pub instrumental: bool,
    pub synced: bool,
    pub title: String,
    pub artist: String,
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
        for time in times {
            lines.push(Line {
                time,
                text: rest.trim().into(),
            });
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
        "NIGTUBE/4.0 (Rust desktop; https://nigtube-music.pellampaglu.chatgpt.site)",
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
    let lines = parse_lrc(synced);
    Lyrics {
        synced: !lines.is_empty(),
        lines,
        plain: value["plainLyrics"].as_str().unwrap_or("").into(),
        instrumental: value["instrumental"].as_bool().unwrap_or(false),
        title: value["trackName"].as_str().unwrap_or("").into(),
        artist: value["artistName"].as_str().unwrap_or("").into(),
    }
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
    fn strips_video_decoration() {
        let t = crate::model::Track {
            title: "Artist - Song (Official Music Video)".into(),
            artist: "ArtistVEVO".into(),
            ..Default::default()
        };
        assert_eq!(clean(&t), ("Song".into(), "Artist".into()));
    }
    #[test]
    #[ignore = "calls the public LRCLIB service"]
    fn live_provider_returns_timed_lines() {
        let (tx, rx) = std::sync::mpsc::channel();
        let track = crate::model::Track {
            id: "JGwWNGJdvx8".into(),
            title: "Shape of You".into(),
            artist: "Ed Sheeran".into(),
            image: String::new(),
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
