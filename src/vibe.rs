//! What a song feels like, as far as its words, its title and their pace tell, which of its lines
//! are the chorus, and the type and movement its lyrics get for that. The same song always looks
//! the same, and songs that feel alike still differ from each other.
use crate::{lyrics::Line, ui::kinetic::{words, Face, Style}};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vibe { Tender, Dreamy, Party, Hype, Dark, Anthem, Easy }
const ALL: [Vibe; 7] = [Vibe::Tender, Vibe::Dreamy, Vibe::Party, Vibe::Hype, Vibe::Dark, Vibe::Anthem, Vibe::Easy];

/// What a line is in the song.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part { Verse, Chorus, Bridge }

/// What is known of a song besides its words.
#[derive(Clone, Copy, Default)]
pub struct Song<'a> { pub id: &'a str, pub title: &'a str, pub explicit: bool }

#[derive(Clone, PartialEq, Debug)]
pub struct Look { pub vibe: Vibe, pub face: Face, /** The movement of every line. */ pub plan: Vec<Style>, pub parts: Vec<Part>, /** Whose lines it was made for. */ pub text: u64, /** Where in the lists of movements it starts. */ turn: (usize, usize) }
impl Look {
    pub fn part(&self, line: usize) -> Part { self.parts.get(line).copied().unwrap_or(Part::Verse) }
}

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
    /// Movements that suit its verses, its choruses and its bridge. None is in two of them, so a
    /// chorus always looks like one.
    fn styles(self) -> (&'static [Style], &'static [Style], Style) {
        match self {
            Self::Tender => (&[Style::Haze, Style::Signs, Style::Wave], &[Style::Clusters, Style::Burst], Style::Stars),
            Self::Dreamy => (&[Style::Haze, Style::Stars, Style::Signs], &[Style::Tunnel, Style::Layers, Style::Wave], Style::Flight),
            Self::Party => (&[Style::Wave, Style::Signs, Style::Clusters], &[Style::Cards, Style::Flight, Style::Grid, Style::Stretch], Style::Tunnel),
            Self::Hype => (&[Style::Scatter, Style::Clusters, Style::Ticker], &[Style::Stretch, Style::Flight, Style::Cards, Style::Burst], Style::Grid),
            Self::Dark => (&[Style::Stars, Style::Haze, Style::Layers], &[Style::Scatter, Style::Tunnel, Style::Burst], Style::Wall),
            Self::Anthem => (&[Style::Clusters, Style::Signs, Style::Ticker], &[Style::Wall, Style::Stretch, Style::Burst, Style::Layers], Style::Stars),
            Self::Easy => (&[Style::Signs, Style::Wave, Style::Clusters], &[Style::Cards, Style::Wall, Style::Burst], Style::Haze),
        }
    }
    /// How strong the cover's colours are for it, and how light they are at least.
    pub fn colours(self) -> (f32, f32) {
        match self {
            Self::Tender => (0.62, 0.38), Self::Dreamy => (0.70, 0.34), Self::Party => (0.96, 0.27), Self::Hype => (0.96, 0.25),
            Self::Dark => (0.92, 0.22), Self::Anthem => (0.88, 0.27), Self::Easy => (0.78, 0.36),
        }
    }
    /// The beginnings of words that speak for it, in several languages: those that leave no
    /// doubt, and those that are in many songs of other kinds too.
    fn speaks(self) -> [&'static [&'static str]; 2] {
        match self {
            Self::Tender => [
                &["heart", "kiss", "tear", "goodbye", "sorry", "lonel", "hurt", "darling", "beloved", "embrace", "heartbr", "corazón", "corazon", "llor", "beso", "extrañ", "coeur", "larme", "baiser", "herz", "träne", "vermiss", "cuore", "lacrim", "saudade", "coração", "beij", "pyaar", "pyar", "ishq", "mohabbat", "judaa", "aansu", "prema", "kadhal", "nenjam", "प्यार", "दिल", "इश्क", "मोहब्बत", "आँस", "आंस", "दर्द", "జాబిలి", "ప్రేమ", "గుండె", "హృదయ", "காதல்", "இதய", "நெஞ்ச", "حب", "قلب", "사랑", "눈물", "그리", "이별", "愛", "涙", "恋", "心", "เธอ", "รัก"],
                &["love", "miss", "cry", "alone", "forever", "stay", "hold", "arms", "amor", "aime", "amour", "liebe", "amore", "dil", "tum", "manasu", "तुम", "మనసు", "మనస", "மனச"]],
            Self::Dreamy => [
                &["dream", "float", "ocean", "cloud", "drift", "horizon", "galax", "cosmic", "stardust", "moonl", "sueñ", "luna", "estrell", "rêve", "étoile", "traum", "sterne", "sogn", "stell", "sonho", "chaand", "khwab", "khwaab", "aasman", "kanavu", "nila", "vennela", "ख्वाब", "ख़्वाब", "सपन", "चाँद", "चांद", "आसमा", "కల", "వెన్నెల", "ఆకాశ", "నింగి", "கனவ", "நிலா", "வான", "قمر", "نجوم", "حلم", "꿈", "별", "하늘", "달빛", "夢", "星", "月", "宇宙"],
                &["star", "sky", "moon", "wave", "space", "light", "fade", "slow", "breath", "sleep", "blue", "cielo", "空"]],
            Self::Party => [
                &["dance", "danc", "party", "dj", "club", "disco", "weekend", "groove", "shake", "bail", "fiesta", "danse", "tanz", "festa", "ball", "nach", "naach", "aatam", "नाच", "డాన్స్", "ఆడదాం", "ஆட்ட", "ارقص", "춤", "파티", "踊", "ダンス"],
                &["tonight", "night", "floor", "beat", "move", "body", "noche", "cuerpo", "nuit", "nacht", "रात", "రాత్రి"]],
            Self::Hype => [
                &["cash", "bitch", "nigga", "fuck", "shit", "gang", "drip", "whip", "flex", "bands", "racks", "opps", "homie", "rap", "hustle", "trap", "glock", "dinero", "perr", "paisa", "पैसा", "돈"],
                &["money", "ass", "block", "boss", "real", "ride", "金"]],
            Self::Dark => [
                &["blood", "death", "dying", "devil", "demon", "grave", "ghost", "bury", "monster", "poison", "murder", "coffin", "haunt", "muert", "sangre", "diablo", "mort", "blut", "teufel", "maut", "मौत", "ख़ून", "రక్త", "చావు", "ரத்த", "موت", "دم", "죽", "악마", "死", "闇", "血"],
                &["dead", "die", "kill", "hell", "shadow", "dark", "burn", "pain", "sin", "cold", "scar"]],
            Self::Anthem => [
                &["fight", "thunder", "hero", "champion", "victor", "glory", "warrior", "unstoppable", "legend", "anthem", "revolution", "fuego", "luch", "kämpf", "junoon", "जुनून", "यलगार", "వీర", "யுத்த", "불꽃", "戦", "叫"],
                &["fire", "rise", "run", "stand", "strong", "power", "world", "war", "scream", "loud", "rock", "king", "queen", "break", "wild", "free", "세상", "世界"]],
            Self::Easy => [
                &["summer", "smile", "morning", "honey", "coffee", "beach", "sunshine", "breeze", "picnic", "verano", "soleil", "sommer", "sonne", "estate", "verão", "yaar", "यार", "నవ్వు", "సూర్య", "சிரி", "شمس", "여름", "친구", "笑", "夏", "朝"],
                &["sun", "home", "sweet", "road", "friend", "happy", "sing", "rain", "mama", "sol", "casa", "घर"]],
        }
    }
    /// How much a word speaks for it. Writing without spaces has its words anywhere in a run of
    /// letters, and short words have to be the whole word.
    fn says(self, word: &str) -> f32 {
        let hit = |s: &&str| if crate::script::needs(s) { word.contains(*s) } else if s.chars().count() <= 4 { word == *s || word.strip_prefix(*s).is_some_and(|rest| matches!(rest, "s" | "es" | "ed" | "ing" | "in" | "y")) } else { word.starts_with(*s) };
        let [sure, maybe] = self.speaks();
        if sure.iter().any(hit) { 1.35 } else if maybe.iter().any(hit) { 0.75 } else { 0. }
    }
}
/// Whether a word carries a feeling, whichever.
pub fn feels(word: &str) -> bool { ALL.iter().any(|v| v.says(word) > 0.) }

/// The words of a text, small and without what stands around them.
pub fn bare(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '*' | '\'' | '’') && !matches!(c as u32, 0x0900..=0x0DFF | 0x0600..=0x06FF | 0x0E00..=0x0E7F)).map(|w| w.trim_matches(['\'', '’']).replace('’', "'").to_lowercase()).filter(|w| !w.is_empty()).collect()
}
/// The same with a "," wherever a sentence pauses.
fn spoken(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split([',', ';', '.', '!', '?', '(', ')', ':', '…']) { if !out.is_empty() { out.push(",".into()); } out.extend(bare(part)); }
    out
}
/// Words that turn what follows them around: "no more tears" isn't sad, and "don't dance" no party.
fn denies(word: &str) -> bool { matches!(word, "no" | "not" | "never" | "without" | "nor" | "ain't" | "nunca" | "jamais" | "pas" | "nicht" | "kein" | "keine" | "non" | "senza" | "não" | "nem" | "nahi" | "nahin" | "नहीं" | "ना") || word.ends_with("n't") }

/// Words sung in a second, typically, by the times between lines.
fn pace(lines: &[Line]) -> f32 {
    let mut all: Vec<f32> = lines.windows(2).filter_map(|w| {
        let (long, count) = ((w[1].time - w[0].time) as f32, words(&w[0].text).len());
        (count > 0 && (0.4..12.).contains(&long)).then(|| count as f32 / long)
    }).collect();
    all.sort_by(f32::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(2.)
}

/// Which lines are sung again and again with the same words, and what stands apart between the
/// last two times.
pub fn parts(lines: &[Line]) -> Vec<Part> {
    let keys: Vec<String> = lines.iter().map(|l| bare(&l.text).concat()).collect();
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, k) in keys.iter().enumerate().filter(|(_, k)| !k.is_empty()) { places.entry(k).or_default().push(i); }
    // Said again right away is only an echo. A chorus comes back later.
    let back = |i: usize, far: usize| places.get(keys[i].as_str()).map_or(0, |p| { let (mut count, mut last) = (1, p[0]); for &at in &p[1..] { if at - last >= far { count += 1; } last = at; } count });
    let sung = keys.iter().filter(|k| !k.is_empty()).count().max(1);
    let mut need = 2;
    let mut again: Vec<bool> = (0..keys.len()).map(|i| back(i, 3) >= need).collect();
    // Where nearly everything comes back, the chorus is what does so most.
    while again.iter().filter(|a| **a).count() * 10 > sung * 7 && need < 6 { need += 1; again = (0..keys.len()).map(|i| back(i, 3) >= need).collect(); }
    let mut parts = vec![Part::Verse; keys.len()];
    let mut i = 0;
    let mut runs: Vec<std::ops::Range<usize>> = Vec::new();
    while i < keys.len() {
        if !again[i] { i += 1; continue; }
        let mut end = i + 1;
        // One line that is sung differently, or a breath, doesn't end it.
        while end < keys.len() && (again[end] || (end + 1 < keys.len() && again[end + 1])) { end += 1; }
        if (i..end).filter(|&n| again[n]).count() >= 2 || need > 2 { runs.push(i..end); }
        i = end;
    }
    for r in &runs { for p in &mut parts[r.clone()] { *p = Part::Chorus; } }
    if let [.., a, b] = runs.as_slice() {
        let between = a.end..b.start;
        let said = between.clone().filter(|&n| !keys[n].is_empty()).count();
        if runs.len() >= 3 && between.start * 2 > keys.len() && (2..=10).contains(&said) { for p in &mut parts[between] { *p = Part::Bridge; } }
    }
    parts
}

pub fn of(song: Song, lines: &[Line]) -> Look {
    // The same on every computer and in every version, so not the standard library's hasher.
    let seed = song.id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let pick = |salt: u64, of: usize| ((seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 33) as usize % of.max(1);

    // Each line once, however often it is sung: one chorus isn't the whole song, but it counts.
    let sung: Vec<&str> = lines.iter().map(|l| l.text.trim()).filter(|t| !t.is_empty()).collect();
    let mut once: HashMap<Vec<String>, f32> = HashMap::new();
    for t in &sung { *once.entry(spoken(t)).or_default() += 1.; }
    let mut said: Vec<(Vec<String>, f32)> = once.iter().map(|(words, count)| (words.clone(), count.sqrt())).collect();
    said.sort_by(|a, b| a.0.cmp(&b.0));
    said.push((bare(song.title), 3.));
    let all: f32 = said.iter().map(|(w, k)| w.len() as f32 * k).sum();
    // "die" is a word of its own in German, and "sin" and "sol" are in Spanish.
    let other = said.iter().flat_map(|s| &s.0).any(|w| matches!(w.as_str(), "und" | "nicht" | "ich" | "que" | "pero" | "una"));
    let says = |v: Vibe| {
        let sum: f32 = said.iter().map(|(words, k)| words.iter().enumerate().map(|(i, w)| {
            if other && matches!(w.as_str(), "die" | "sin") { return 0.; }
            let own = if v == Vibe::Hype && w.contains("**") { 1.35 } else { v.says(w) };
            // "Can't stop dancing" dances, and so does "no, dance".
            let denied = words[..i].iter().rev().take(2).take_while(|w| !matches!(w.as_str(), "," | "stop" | "stopped" | "but" | "until" | "wait" | "enough")).any(|w| denies(w));
            own * if denied { 0.06 } else { 1. }
        }).sum::<f32>() * k).sum();
        (sum * 100. / all.max(30.)).min(9.)
    };
    let pace = pace(lines);
    let (slow, fast) = (((2.1 - pace) / 1.1).clamp(0., 1.), ((pace - 2.5) / 1.3).clamp(0., 1.));
    let again = 1. - once.len() as f32 / sung.len().max(1) as f32;
    let loud = sung.iter().filter(|t| t.contains('!') || (t.chars().filter(|c| c.is_alphabetic()).count() > 6 && !t.chars().any(char::is_lowercase) && t.chars().any(char::is_uppercase))).count() as f32 / sung.len().max(1) as f32;
    let score = |v: Vibe| {
        let said = says(v);
        // Songs that say nothing in particular still don't all look the same.
        let own = pick(v as u64 + 11, 100) as f32 * 0.012;
        own + match v {
            Vibe::Tender => said * 0.42 * (0.55 + 0.75 * slow) * (1. - 0.6 * fast) + slow * 1.2,
            Vibe::Dreamy => said * 0.72 * (0.8 + 0.4 * slow) + slow * 0.7,
            Vibe::Party => said * 0.72 + again * 1.6,
            Vibe::Hype => said * 0.85 + fast * 3.0 + if song.explicit { 0.9 } else { 0. },
            Vibe::Dark => said * 0.88,
            Vibe::Anthem => said * 0.80 + loud * 2.,
            Vibe::Easy => said * 0.80 + 0.4,
        }
    };
    let vibe = ALL.into_iter().max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap_or(Vibe::Easy);
    // Long lines are set in type that isn't wide, where there is some.
    let long = sung.iter().map(|t| t.chars().count()).sum::<usize>() / sung.len().max(1) > 42;
    let fitting: Vec<Face> = vibe.faces().iter().copied().filter(|f| !long || !matches!(f, Face::Groovy | Face::Bubble | Face::Future | Face::Heavy)).collect();
    let faces = if fitting.is_empty() { vibe.faces() } else { &fitting };
    let parts = parts(lines);
    let turn = (pick(2, 1000), pick(3, 1000));
    Look { vibe, face: faces[pick(1, faces.len())], plan: plan(vibe, &parts, turn), parts, text: print(lines), turn }
}
/// The look of a song whose lines changed while it plays: it keeps its feeling and its type.
pub fn again(look: &Look, song: Song, lines: &[Line]) -> Look { let new = of(song, lines); Look { vibe: look.vibe, face: look.face, plan: plan(look.vibe, &new.parts, new.turn), ..new } }
/// Tells one set of lines from another.
pub fn print(lines: &[Line]) -> u64 {
    lines.iter().fold(lines.len() as u64, |h, l| l.text.bytes().fold(h ^ 0xff, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)))
}

/// Verses go from one quiet movement to the next every two lines. Every chorus looks like the
/// others, and changes once halfway if it is long.
fn plan(vibe: Vibe, parts: &[Part], (quiet, big): (usize, usize)) -> Vec<Style> {
    let (verse, chorus, bridge) = vibe.styles();
    let (mut out, mut line, mut verses) = (Vec::with_capacity(parts.len()), 0, 0);
    for (i, part) in parts.iter().enumerate() {
        line = if i > 0 && parts[i - 1] == *part { line + 1 } else { 0 };
        out.push(match part {
            Part::Verse => { let s = verse[(quiet + verses / 2) % verse.len()]; verses += 1; s }
            Part::Chorus => chorus[(big + line / 4 % 2) % chorus.len()],
            Part::Bridge => bridge,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(each: f64, text: &[&str]) -> Vec<Line> { text.iter().enumerate().map(|(i, t)| Line { time: i as f64 * each, text: t.to_string(), ..Default::default() }).collect() }
    #[test]
    fn songs_look_like_what_they_say_and_how_fast() {
        let vibe = |each, text: &[&str]| (0..12).map(|n| of(Song { id: &format!("song-{n}"), ..Default::default() }, &song(each, text)).vibe).collect::<Vec<_>>();
        let most = |found: Vec<Vibe>, v: Vibe| assert!(found.iter().filter(|f| **f == v).count() >= 10, "{v:?}: {found:?}");
        most(vibe(5., &["I miss you in my arms", "My heart is full of tears", "Stay with me forever", "Don't say goodbye, my love"]), Vibe::Tender);
        most(vibe(1.6, &["Got the money and the cash and I put it on the table", "Now the whole gang moving like we never gonna stop", "What the f*** you want to tell me when I pull up in the whip", "I been counting all these racks up till the morning on the block"]), Vibe::Hype);
        most(vibe(3., &["Everybody dance tonight", "Move your body on the floor", "Everybody dance tonight", "Move your body on the floor"]), Vibe::Party);
        most(vibe(3.5, &["There is blood on the grave", "The devil knows my shadow", "I hear the dead in the dark", "And the demons never die"]), Vibe::Dark);
        most(vibe(4.5, &["चाँद और ख्वाब", "आसमान में चाँद", "ख्वाब मेरे", "चाँद सा"]), Vibe::Dreamy);
    }
    #[test]
    fn a_word_that_is_denied_counts_little_and_the_title_counts_much() {
        let of = |title, text: &[&str]| (0..12).map(|n| super::of(Song { id: &format!("s{n}"), title, explicit: false }, &song(3., text)).vibe).collect::<Vec<_>>();
        let plain = ["There is a way around", "Somewhere beyond the hill", "Nobody knows the name", "Of what we left behind"];
        assert!(of("Devil's blood", &plain).iter().filter(|v| **v == Vibe::Dark).count() >= 10);
        let denied = ["No more blood", "Not a ghost", "Never a grave", "Without the devil"];
        assert!(of("", &denied).iter().filter(|v| **v == Vibe::Dark).count() < 6);
        let gone_on = ["Can't stop dancing", "Never stop dancing", "No, dance with me", "Dance, dance tonight"];
        assert!(of("", &gone_on).iter().filter(|v| **v == Vibe::Party).count() >= 10);
        // The German article is no death.
        assert!(of("", &["Die Blumen und die Bäume", "Ich sehe die Wolken", "Die Zeit ist nicht hier", "Die Straße"]).iter().all(|v| *v != Vibe::Dark));
    }
    #[test]
    fn better_lyrics_change_the_plan_and_not_its_start() {
        let a = song(3., &["One line here", "And another one", "Then a third", "And the last"]);
        let b = song(3., &["One line here", "And another one", "Then a third", "And a fourth", "And the last"]);
        let me = Song { id: "q", ..Default::default() };
        let (first, whole) = (of(me, &a), of(me, &b));
        assert!(print(&a) != print(&b) && again(&first, me, &b).plan == whole.plan && again(&first, me, &b).face == first.face);
    }
    #[test]
    fn a_song_keeps_its_look_and_songs_differ() {
        let lines = song(3., &["La la la", "Something plain", "Nothing much", "And so on"]);
        let looks: Vec<Look> = (0..40).map(|n| of(Song { id: &format!("id{n}"), ..Default::default() }, &lines)).collect();
        assert_eq!(looks[7], of(Song { id: "id7", ..Default::default() }, &lines));
        let mut faces: Vec<_> = looks.iter().map(|l| l.face.key()).collect();
        faces.sort_unstable();
        faces.dedup();
        assert!(faces.len() >= 4, "{faces:?}");
        for v in ALL {
            let (quiet, big, bridge) = v.styles();
            assert!(quiet.iter().chain(big).chain([&bridge]).all(|s| s.moves() && !matches!(s, Style::Mix | Style::Match | Style::Drum)) && !v.faces().contains(&Face::Match));
            assert!(quiet.iter().all(|s| !big.contains(s) && *s != bridge) && !big.contains(&bridge), "{v:?}");
        }
    }
    #[test]
    fn every_chorus_is_found_and_looks_the_same() {
        let verse = |n: usize| [format!("Verse {n} tells a story"), format!("Of the year {n} gone by"), format!("And {n} people who listened"), format!("Until {n} was over")];
        let chorus = ["Sing it with me now".to_string(), "Sing it out loud".into(), "All of the way home".into(), "Sing it again".into()];
        let bridge = ["Quiet here for once".to_string(), "Only a whisper left".into(), "Before we go on".into()];
        let text: Vec<String> = [&verse(1)[..], &chorus, &verse(2), &chorus, &bridge, &chorus].concat();
        let lines = song(3., &text.iter().map(String::as_str).collect::<Vec<_>>());
        let look = of(Song { id: "x", ..Default::default() }, &lines);
        let is = |r: std::ops::Range<usize>, p: Part| r.clone().all(|i| look.parts[i] == p);
        assert!(is(0..4, Part::Verse) && is(4..8, Part::Chorus) && is(8..12, Part::Verse) && is(12..16, Part::Chorus) && is(16..19, Part::Bridge) && is(19..23, Part::Chorus), "{:?}", look.parts);
        assert!(look.plan[4..8] == look.plan[12..16] && look.plan[4..8] == look.plan[19..23] && !look.plan[..4].contains(&look.plan[4]));
        // An echo isn't a chorus.
        assert!(parts(&song(3., &["Hey now", "Hey now", "We go on", "And on"])).iter().all(|p| *p == Part::Verse));
        assert!(parts(&[]).is_empty());
    }
}
