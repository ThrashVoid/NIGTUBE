use crate::model::Track;

pub fn artist(track: &Track) -> String {
    let (_, raw) = crate::lyrics::clean(track);
    raw.split(['•', '·']).map(str::trim)
        .find(|part| !part.is_empty() && !["song", "single", "album", "video", "playlist", "artist", "ep"].contains(&part.to_lowercase().as_str()))
        .unwrap_or(&raw).trim().to_owned()
}
pub fn duration(track: &Track) -> Option<String> {
    if track.seconds > 0 { return Some(crate::fmt(track.seconds as f64)); }
    track.artist.split(['•', '·']).map(str::trim).rev().find(|s| {
        let fields: Vec<_> = s.split(':').collect();
        (2..=3).contains(&fields.len()) && fields.iter().all(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
            && fields.iter().skip(1).all(|s| s.parse::<u32>().is_ok_and(|n| n < 60))
    }).map(str::to_owned)
}

/// The length in the track's description, in seconds, or 0 when it gives none.
pub fn seconds(track: &Track) -> f64 {
    duration(track).map_or(0., |d| d.split(':').filter_map(|p| p.parse::<f64>().ok()).fold(0., |t, p| t * 60. + p))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_music_metadata_without_losing_artist_credits() {
        let t = Track { artist: "Song • Aneesh, Sarkar & Hruday • Udi Udi • 2:42".into(), ..Default::default() };
        assert_eq!(artist(&t), "Aneesh, Sarkar & Hruday");
        assert_eq!(duration(&t).as_deref(), Some("2:42"));
        assert_eq!(seconds(&t), 162.);
        let t = Track { artist: "Djo • 176M views".into(), ..Default::default() };
        assert_eq!(artist(&t), "Djo");
        assert_eq!(duration(&t), None);
    }
}
