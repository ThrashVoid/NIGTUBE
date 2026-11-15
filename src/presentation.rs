use crate::model::Track;

pub fn artist(track: &Track) -> String {
    let (_, raw) = crate::lyrics::clean(track);
    raw.split(['•', '·']).map(str::trim)
        .find(|part| !part.is_empty() && !["song", "single", "album", "video", "playlist"].contains(&part.to_lowercase().as_str()))
        .unwrap_or(&raw).trim().to_owned()
}
pub fn duration(track: &Track) -> Option<String> {
    track.artist.split(['•', '·']).map(str::trim).rev().find(|s| {
        let fields: Vec<_> = s.split(':').collect();
        (2..=3).contains(&fields.len()) && fields.iter().all(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
            && fields.iter().skip(1).all(|s| s.parse::<u32>().is_ok_and(|n| n < 60))
    }).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_music_metadata_without_losing_artist_credits() {
        let t = Track { artist: "Song • Aneesh, Sarkar & Hruday • Udi Udi • 2:42".into(), ..Default::default() };
        assert_eq!(artist(&t), "Aneesh, Sarkar & Hruday");
        assert_eq!(duration(&t).as_deref(), Some("2:42"));
        let t = Track { artist: "Djo • 176M views".into(), ..Default::default() };
        assert_eq!(artist(&t), "Djo");
        assert_eq!(duration(&t), None);
    }
}
