//! What a song feels like, as far as its words and their pace tell, and the type and movement
//! its lyrics get for it. The same song always looks the same, and songs that feel alike still
//! differ from each other.
use crate::{lyrics::Line, ui::kinetic::{words, Face, Style}};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vibe { Tender, Dreamy, Party, Hype, Dark, Anthem, Easy }
const ALL: [Vibe; 7] = [Vibe::Tender, Vibe::Dreamy, Vibe::Party, Vibe::Hype, Vibe::Dark, Vibe::Anthem, Vibe::Easy];

#[derive(Clone, PartialEq, Debug)]
pub struct Look { pub vibe: Vibe, pub face: Face, pub turns: Vec<Style> }

impl Vibe {
    fn faces(self) -> &'static [Face] {
        match self {
            Self::Tender => &[Face::Serif, Face::Brush],
            Self::Dreamy => &[Face::Future, Face::Serif, Face::Clean],
            Self::Party => &[Face::Bubble, Face::Groovy, Face::Future],
            Self::Hype => &[Face::Poster, Face::Heavy, Face::Slab],
            Self::Dark => &[Face::Gothic, Face::Poster],
            Self::Anthem => &[Face::Slab, Face::Heavy, Face::Poster],
            Self::Easy => &[Face::Brush, Face::Groovy, Face::Bubble],
        }
    }
    /// Movements that suit it, ordered so that neighbours differ.
    fn styles(self) -> &'static [Style] {
        match self {
            Self::Tender => &[Style::Haze, Style::Signs, Style::Clusters, Style::Wave, Style::Burst],
            Self::Dreamy => &[Style::Haze, Style::Stars, Style::Tunnel, Style::Wave, Style::Layers],
            Self::Party => &[Style::Cards, Style::Flight, Style::Wave, Style::Grid, Style::Stretch, Style::Tunnel],
            Self::Hype => &[Style::Scatter, Style::Flight, Style::Stretch, Style::Ticker, Style::Cards, Style::Burst],
            Self::Dark => &[Style::Layers, Style::Stars, Style::Tunnel, Style::Scatter, Style::Haze],
            Self::Anthem => &[Style::Wall, Style::Burst, Style::Layers, Style::Stretch, Style::Grid, Style::Ticker],
            Self::Easy => &[Style::Wave, Style::Signs, Style::Wall, Style::Cards, Style::Clusters, Style::Burst],
        }
    }
    /// The beginnings of words that speak for it, in a few languages.
    fn speaks(self) -> &'static [&'static str] {
        match self {
            Self::Tender => &["love", "heart", "kiss", "miss", "tear", "cry", "goodbye", "sorry", "alone", "lonel", "hurt", "forever", "stay", "hold", "arms", "amor", "corazón", "corazon", "llor", "beso", "coeur", "aime", "dil", "pyaar", "pyar", "ishq", "tum", "judaa", "प्यार", "दिल", "इश्क", "आँस", "दर्द", "तुम", "حب", "قلب", "사랑", "눈물", "보고", "愛", "恋", "涙", "会いた", "さよなら"],
            Self::Dreamy => &["dream", "star", "sky", "moon", "float", "ocean", "wave", "cloud", "space", "light", "fade", "slow", "breath", "sleep", "blue", "sueñ", "luna", "cielo", "rêve", "chaand", "khwab", "ख्वाब", "ख़्वाब", "चाँद", "आसमा", "قمر", "نجوم", "꿈", "별", "하늘", "夢", "星", "空", "月", "夜空"],
            Self::Party => &["dance", "danc", "party", "tonight", "night", "floor", "dj", "club", "beat", "move", "body", "disco", "weekend", "groove", "shake", "bail", "fiesta", "noche", "cuerpo", "danse", "nach", "naach", "नाच", "रात", "ارقص", "춤", "파티", "踊", "ダンス"],
            Self::Hype => &["money", "cash", "bitch", "nigga", "fuck", "shit", "ass", "gang", "drip", "whip", "flex", "bands", "racks", "opps", "homie", "rap", "hustle", "dinero", "perr", "paisa", "पैसा", "돈", "金"],
            Self::Dark => &["blood", "dead", "death", "die", "dying", "kill", "devil", "demon", "hell", "grave", "ghost", "shadow", "dark", "burn", "bury", "monster", "pain", "sin", "poison", "muert", "sangre", "diablo", "mort", "maut", "मौत", "موت", "죽", "악마", "死", "闇", "血"],
            Self::Anthem => &["fight", "fire", "rise", "run", "stand", "strong", "power", "world", "war", "scream", "loud", "rock", "thunder", "hero", "champion", "king", "break", "wild", "free", "fuego", "luch", "junoon", "जुनून", "불", "세상", "戦", "叫", "世界"],
            Self::Easy => &["sun", "summer", "home", "smile", "morning", "sweet", "honey", "road", "friend", "happy", "sing", "coffee", "rain", "mama", "beach", "sol", "verano", "casa", "soleil", "yaar", "यार", "घर", "شمس", "여름", "친구", "夏", "朝", "笑"],
        }
    }
}

/// Words sung in a second, typically, by the times between lines.
fn pace(lines: &[Line]) -> f32 {
    let mut all: Vec<f32> = lines.windows(2).filter_map(|w| {
        let (long, count) = ((w[1].time - w[0].time) as f32, words(&w[0].text).len());
        (count > 0 && (0.4..12.).contains(&long)).then(|| count as f32 / long)
    }).collect();
    all.sort_by(f32::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(2.)
}

pub fn of(song: &str, lines: &[Line]) -> Look {
    // The same on every computer and in every version, so not the standard library's hasher.
    let seed = song.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let pick = |salt: u64, of: usize| ((seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 33) as usize % of.max(1);

    let all: Vec<String> = lines.iter().flat_map(|l| l.text.split(|c: char| !c.is_alphanumeric() && c != '*' && !matches!(c as u32, 0x0900..=0x0DFF | 0x0600..=0x06FF)).map(str::to_lowercase).collect::<Vec<_>>()).filter(|w| !w.is_empty()).collect();
    let per = 100. / all.len().max(30) as f32;
    let says = |v: Vibe| {
        // Writing without spaces has its words anywhere in a run of letters.
        let hit = |w: &String| v.speaks().iter().any(|s| if s.is_ascii() && s.len() <= 3 { w == s } else if s.is_ascii() || !crate::script::needs(s) { w.starts_with(s) } else { w.contains(s) });
        (all.iter().filter(|w| hit(w) || (v == Vibe::Hype && w.contains("**"))).count() as f32 * per).min(9.)
    };
    let pace = pace(lines);
    let (slow, fast) = (((2.1 - pace) / 1.1).clamp(0., 1.), ((pace - 2.5) / 1.3).clamp(0., 1.));
    let sung: Vec<&str> = lines.iter().map(|l| l.text.trim()).filter(|t| !t.is_empty()).collect();
    let mut once: Vec<&&str> = sung.iter().collect();
    once.sort_unstable();
    once.dedup();
    let again = 1. - once.len() as f32 / sung.len().max(1) as f32;
    let loud = sung.iter().filter(|t| t.contains('!')).count() as f32 / sung.len().max(1) as f32;
    let score = |v: Vibe| {
        let said = says(v);
        // Songs that say nothing in particular still don't all look the same.
        let own = pick(v as u64 + 11, 100) as f32 * 0.012;
        own + match v {
            Vibe::Tender => said * 0.40 * (0.55 + 0.75 * slow) * (1. - 0.6 * fast) + slow * 1.2,
            Vibe::Dreamy => said * 0.75 * (0.8 + 0.4 * slow) + slow * 0.7,
            Vibe::Party => said * 0.70 + again * 1.6,
            Vibe::Hype => said * 0.90 + fast * 3.0,
            Vibe::Dark => said * 0.90,
            Vibe::Anthem => said * 0.80 + loud * 2.,
            Vibe::Easy => said * 0.80 + 0.4,
        }
    };
    let vibe = ALL.into_iter().max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap_or(Vibe::Easy);
    let styles = vibe.styles();
    let from = pick(2, styles.len());
    Look { vibe, face: vibe.faces()[pick(1, vibe.faces().len())], turns: (0..3).map(|i| styles[(from + i) % styles.len()]).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(each: f64, text: &[&str]) -> Vec<Line> { text.iter().enumerate().map(|(i, t)| Line { time: i as f64 * each, text: t.to_string(), ..Default::default() }).collect() }
    #[test]
    fn songs_look_like_what_they_say_and_how_fast() {
        let vibe = |each, text: &[&str]| (0..12).map(|n| of(&format!("song-{n}"), &song(each, text)).vibe).collect::<Vec<_>>();
        let most = |found: Vec<Vibe>, v: Vibe| assert!(found.iter().filter(|f| **f == v).count() >= 10, "{v:?}: {found:?}");
        most(vibe(5., &["I miss you in my arms", "My heart is full of tears", "Stay with me forever", "Don't say goodbye, my love"]), Vibe::Tender);
        most(vibe(1.6, &["Got the money and the cash and I put it on the table", "Now the whole gang moving like we never gonna stop", "What the f*** you want to tell me when I pull up in the whip", "I been counting all these racks up till the morning on the block"]), Vibe::Hype);
        most(vibe(3., &["Everybody dance tonight", "Move your body on the floor", "Everybody dance tonight", "Move your body on the floor"]), Vibe::Party);
        most(vibe(3.5, &["There is blood on the grave", "The devil knows my shadow", "I hear the dead in the dark", "And the demons never die"]), Vibe::Dark);
        most(vibe(4.5, &["चाँद और ख्वाब", "आसमान में चाँद", "ख्वाब मेरे", "चाँद सा"]), Vibe::Dreamy);
    }
    #[test]
    fn a_song_keeps_its_look_and_songs_differ() {
        let lines = song(3., &["La la la", "Something plain", "Nothing much", "And so on"]);
        let looks: Vec<Look> = (0..40).map(|n| of(&format!("id{n}"), &lines)).collect();
        assert_eq!(looks[7], of("id7", &lines));
        let mut faces: Vec<_> = looks.iter().map(|l| l.face.key()).collect();
        faces.sort_unstable();
        faces.dedup();
        assert!(faces.len() >= 4, "{faces:?}");
        for v in ALL { assert!(v.styles().iter().all(|s| s.moves() && !matches!(s, Style::Mix | Style::Match | Style::Drum)) && !v.faces().contains(&Face::Match)); }
        assert!(looks.iter().all(|l| l.turns[0] != l.turns[1] && l.turns[1] != l.turns[2]));
    }
}
