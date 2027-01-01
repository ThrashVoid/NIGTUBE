//! Which words of a line a singer leans on, guessed from the line itself: what a word is, how
//! long it is held, where it stands and how it is written. It says where the stress belongs when
//! the sound can't be heard, as with Spotify, and keeps drums and guitars from being taken for it
//! when it can.
use crate::singing::Singing;

/// Words that only hold a sentence together. They are hardly ever sung with weight.
const SMALL: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "so", "if", "as", "at", "by", "for", "from", "in", "into", "of", "off", "on", "to", "up", "with", "than", "then", "that", "this", "these", "those", "there", "is", "am", "are", "was", "were", "be", "been", "being", "do", "does", "did", "have", "has", "had", "will", "would", "can", "could", "should", "may", "might", "must", "i", "you", "he", "she", "it", "we", "they", "me", "him", "her", "us", "them", "my", "your", "his", "its", "our", "their", "i'm", "i'll", "i've", "i'd", "you're", "you'll", "you've", "it's", "that's", "we're", "we'll", "they're", "he's", "she's", "what", "when", "where", "who", "how", "just", "like", "cause", "'cause", "'til", "til", "gonna", "wanna", "gotta", "some", "any",
];
/// The same in Spanish, Portuguese, French, German, Italian and Hindi.
const SMALL_ELSEWHERE: &[&str] = &[
    "el", "la", "los", "las", "un", "una", "y", "o", "de", "del", "que", "en", "con", "por", "para", "se", "te", "mi", "tu", "su", "lo", "le", "les", "es", "al", "e", "os", "um", "uma", "da", "na", "em", "com", "eu", "não",
    "des", "du", "et", "ou", "je", "il", "elle", "ce", "ne", "pas", "est", "dans", "sur", "pour", "der", "die", "das", "den", "dem", "ein", "eine", "und", "ich", "er", "sie", "wir", "ist", "zu", "im", "mit", "von", "il", "di", "che", "non", "ti",
    "hai", "ka", "ki", "ke", "ko", "se", "mein", "hoon", "bhi", "to", "aur", "ye", "woh", "wo", "jo",
    "है", "का", "की", "के", "को", "से", "में", "मैं", "हूँ", "हूं", "हो", "ही", "भी", "तो", "और", "ये", "वो", "जो", "पर", "ने",
];
fn vowel(c: char) -> bool { "aeiouyàáâãäåæèéêëìíîïòóôõöøùúûüýœаеёиоуыэюяіїєαεηιουωάέήίόύώ".contains(c.to_lowercase().next().unwrap_or(c)) }

/// The vowels of each syllable of a word, as ranges of its letters.
fn nuclei(word: &[char]) -> Vec<(usize, usize)> {
    let end = word.iter().rposition(|c| c.is_alphabetic()).map_or(word.len(), |i| i + 1);
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, c) in word[..end].iter().enumerate() {
        // At its beginning a "y" is a consonant.
        if !vowel(*c) || (i == 0 && matches!(c, 'y' | 'Y')) { continue; }
        match out.last_mut() { Some(n) if n.1 == i => n.1 = i + 1, _ => out.push((i, i + 1)) }
    }
    // The "e" at the end of "love" and the "e" of "loved" are silent.
    if out.len() > 1 {
        let (a, b) = out[out.len() - 1];
        let small: String = word[..end].iter().collect::<String>().to_lowercase();
        let silent = b - a == 1 && word[a].eq_ignore_ascii_case(&'e') && (b == end && !small.ends_with("le") || b + 1 == end && (small.ends_with("ed") && !small.ends_with("ted") && !small.ends_with("ded") || small.ends_with("es") && !["ses", "zes", "ches", "shes", "xes", "ces", "ges"].iter().any(|e| small.ends_with(e))));
        if silent { out.pop(); }
    }
    out
}

/// The letters a word is stressed on: the vowels of one of its syllables. Nothing for writing
/// whose letters don't tell.
pub fn syllable(word: &str) -> Option<(usize, usize)> {
    let letters: Vec<char> = word.chars().collect();
    if crate::script::needs(word) { return None; }
    let all = nuclei(&letters);
    let small = word.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase();
    // A written accent says it.
    if let Some(n) = all.iter().find(|n| letters[n.0..n.1].iter().any(|c| "áéíóúâêôàèìòù".contains(c.to_lowercase().next().unwrap_or(*c)))) { return Some(*n); }
    let n = all.len();
    let at = match n {
        0 => return None,
        1 => 0,
        // "emotion", "forever" and "electric" are stressed before their endings.
        _ if ["tion", "sion", "cian", "cious", "tious", "ic", "ical", "ever"].iter().any(|e| small.ends_with(e)) && !matches!(small.as_str(), "never" | "fever" | "clever" | "lever") => if small.ends_with("ical") { n.saturating_sub(3) } else { n - 2 },
        _ if ["self", "selves", "ique", "oo"].iter().any(|e| small.ends_with(e)) && small != "voodoo" => n - 1,
        _ if THIRD.contains(&stem(&small, THIRD)) => 2,
        _ => usize::from(LATE.contains(&stem(&small, LATE)) || passed_over(&small)),
    };
    all.get(at.min(n - 1)).copied()
}
/// The word of the list this is a form of, as "believing" is of "believe", or the word itself.
fn stem<'a>(word: &'a str, list: &[&'static str]) -> &'a str {
    if list.contains(&word) { return word; }
    for end in ["'s", "s", "es", "d", "ed", "ing", "in'", "in", "ment", "ly"] {
        let Some(start) = word.strip_suffix(end).filter(|s| s.len() >= 4) else { continue };
        if let Some(whole) = list.iter().find(|l| **l == start || l.strip_suffix('e') == Some(start)) { return whole; }
    }
    word
}
/// Whether a word starts with a part that is said in passing, as "believe", "remember" and
/// "undone" do. What only looks like one is told by what follows it: "being", "belly", "reckless".
fn passed_over(word: &str) -> bool {
    if EARLY.contains(&stem(word, EARLY)) { return false; }
    ["be", "re", "de", "dis", "un", "ex"].iter().any(|p| {
        let Some(rest) = word.strip_prefix(p) else { return false };
        let mut letters = rest.chars();
        let (Some(first), second) = (letters.next(), letters.next()) else { return false };
        rest.chars().count() >= 3 && !vowel(first) && first != 'y' && Some(first) != second && !p.ends_with(first) && !rest.starts_with("ck")
            && !matches!(rest, "ing" | "ings" | "ers" | "ter" | "ted" | "tal" | "ness")
    })
}
/// Stressed on their second syllable.
const LATE: &[&str] = &[
    "alone", "away", "again", "around", "above", "about", "alive", "asleep", "awake", "across", "ahead", "apart", "afraid", "along", "aside", "ashamed", "adore", "amaze", "abandon", "against", "among", "appear", "approach", "arrive", "arise", "accept", "account", "address", "affair", "afford", "agree", "allow", "amount", "annoy", "apologize", "attack", "attempt", "attend", "avoid", "await", "aware", "abuse", "admit", "admire", "advice", "advise", "another", "attention", "okay", "obey",
    "forget", "forgive", "forgot", "forgotten", "forgave", "forbid", "forbidden", "forsake", "forsaken", "tonight", "today", "tomorrow", "together", "toward", "instead", "insane", "inspire", "intend", "invite", "invent", "indeed", "include", "inhale", "infinity", "eternity", "eternal", "enough", "enjoy", "endure", "escape", "especially", "essential", "embrace", "erase", "explain", "explode", "expect", "express", "expose", "extreme",
    "mistake", "misplace", "mistrust", "perhaps", "perform", "permit", "surprise", "surrender", "survive", "surround", "confess", "confuse", "connect", "consume", "contain", "control", "convince", "complete", "compare", "complain", "command", "commit", "combine", "compete", "collapse", "collide", "promote", "produce", "protect", "propose", "proceed", "pronounce", "pretend", "prefer", "prepare", "prevent", "precise", "submit", "suppose", "support", "succeed", "sublime", "immense", "impress", "improve", "imagine", "important", "impossible", "immortal",
    "guitar", "machine", "police", "hotel", "hello", "goodbye", "balloon", "parade", "ballet", "unique", "antique", "romance", "champagne", "cocaine", "japan", "tequila", "vanilla", "banana", "potato", "november", "december", "september", "october", "umbrella", "eleven", "career", "degree", "fiesta", "ourselves", "whoever", "whatever", "cathedral", "chaotic", "dimension", "direct", "electric", "horizon", "melodic", "museum", "nobody's", "hypnotize", "maria", "regret",
];
/// Stressed on their third.
const THIRD: &[&str] = &["hallelujah", "california", "understand", "understood", "guarantee", "disappear", "introduce", "disagree", "mississippi", "alabama", "indiana", "arizona", "unafraid", "overdose", "overcome", "overflow", "barcelona", "amsterdam"];
/// Look as if they started with such a part, and don't.
const EARLY: &[&str] = &["better", "under", "devil", "desert", "demon", "rebel", "record", "rescue", "destiny", "definite", "distance", "distant", "uncle", "decent", "recent", "region", "extra", "exit", "expert", "exile", "bedroom", "beggar", "benefit", "recipe", "reference", "relative", "remedy", "residue", "restaurant", "rhythm", "revolution", "rendezvous", "decade", "delicate", "deputy", "desperate", "deluge", "discipline", "district", "discount", "disco", "dismal", "unicorn", "universe", "ultimate", "understudy", "beverly", "berlin", "redneck", "redwood", "relic", "respite", "resting", "restless", "destined", "dentist", "detail", "debris"];

/// How much every word of a line asks to be stressed, from 0 to 1. `words` are the line's words
/// and the letter each starts at.
pub fn line(words: &[(usize, String)], singing: &Singing) -> Vec<f32> {
    let count = words.len();
    if count == 0 { return Vec::new(); }
    let bare: Vec<String> = words.iter().map(|w| w.1.trim_matches(|c: char| !c.is_alphanumeric() && !crate::script::needs(c.encode_utf8(&mut [0; 4]))).replace('’', "'").to_lowercase()).collect();
    // "die" is small in German and isn't in English, so the line says which words count.
    let (here, there) = (bare.iter().filter(|w| SMALL.contains(&w.as_str())).count(), bare.iter().filter(|w| SMALL_ELSEWHERE.contains(&w.as_str())).count());
    let small_words = if there > here { SMALL_ELSEWHERE } else { SMALL };
    let shouted = words.iter().all(|w| !w.1.chars().any(char::is_lowercase));
    // Seconds to each letter, and what is usual in this line.
    let per: Vec<f32> = words.iter().enumerate().map(|(i, w)| { let end = words.get(i + 1).map_or(singing.length, |n| singing.begin(n.0)); (end - singing.begin(w.0)).max(0.) / w.1.chars().count().max(1) as f32 }).collect();
    let usual = { let mut all = per.clone(); all.sort_by(f32::total_cmp); all[count / 2].max(0.02) };
    let raw: Vec<f32> = words.iter().enumerate().map(|(i, (from, word))| {
        let letters = word.chars().filter(|c| c.is_alphanumeric()).count();
        let plain = !crate::script::needs(word);
        let small = small_words.contains(&bare[i].as_str()) || letters == 0;
        let mut s: f32 = if small { 0.04 } else { 0.42 };
        if !small && plain && nuclei(&word.chars().collect::<Vec<_>>()).len() >= 2 { s += 0.08; }
        // The end of a phrase is where the rhyme and the long notes are.
        if i + 1 == count || word.ends_with([',', '.', '?', ';', '…', '，', '、', '。']) { s += if small { 0.14 } else { 0.20 }; }
        if singing.held(*from, from + word.chars().count()) { s += 0.45; }
        // Each letter takes longer than others in this line. The last word may only seem to.
        if singing.timed { s += ((per[i] / usual - 1.25) * if i + 1 == count { 0.10 } else { 0.22 }).clamp(0., 0.3); }
        if word.chars().filter(|c| c.is_uppercase()).count() > 1 && !word.chars().any(char::is_lowercase) && !shouted { s += 0.35; }
        if word.ends_with('!') { s += 0.25; }
        if !small && crate::vibe::feels(&bare[i]) { s += 0.12; }
        // "never, never, never" builds up.
        if i > 0 && bare[i] == bare[i - 1] && !small { s += 0.10; }
        s
    }).collect();
    // What stands out does so against the rest of its line.
    let top = raw.iter().copied().fold(0., f32::max);
    let mean = raw.iter().sum::<f32>() / count as f32;
    raw.iter().map(|&s| {
        let over = if top - mean < 0.02 { 0.5 } else { ((s - mean * 0.75) / (top - mean * 0.75)).clamp(0., 1.) };
        (over * over * (0.45 + 0.6 * top.min(1.))).clamp(0., 1.)
    }).collect()
}

/// How much of a word's stress is on its letter `at`: all of it on the stressed syllable, which
/// starts with the letter before its vowel, and less towards the others.
pub fn share(word: &str, at: f32) -> f32 {
    let Some((from, to)) = syllable(word) else { return 1. };
    let (from, to) = (from as f32 - 1., to as f32 + 0.7);
    let away = (from - at).max(at - to).max(0.);
    1. - 0.62 * (away / 1.6).min(1.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::{Line, Word};
    fn forces(text: &str) -> Vec<f32> {
        let l = Line { text: text.into(), ..Default::default() };
        line(&crate::ui::kinetic::words(text), &Singing::of(&l, Some(4.)))
    }
    fn strongest(text: &str) -> String {
        let f = forces(text);
        let i = (0..f.len()).max_by(|&a, &b| f[a].total_cmp(&f[b])).unwrap();
        crate::ui::kinetic::words(text)[i].1.clone()
    }
    #[test]
    fn what_matters_is_stressed_and_small_words_are_not() {
        assert_eq!(strongest("And I will always love you"), "love");
        assert_eq!(strongest("Give it to me NOW baby"), "NOW");
        assert_eq!(strongest("This is the end of the road"), "road");
        assert_eq!(strongest("I would die for you"), "die");
        assert!(forces("Die Sterne und der Mond")[0] < 0.1);
        let f = forces("I was dancing in the moonlight");
        assert!(f[2] > 0.25 && f[5] > 0.5 && f[0] < 0.1 && f[1] < 0.1 && f[3] < 0.1 && f[4] < 0.1, "{f:?}");
        assert!(forces("").is_empty() && forces("तुम ही हो दिल में").iter().all(|f| (0. ..=1.).contains(f)));
    }
    #[test]
    fn a_long_note_outweighs_where_a_word_stands() {
        let w = |time: f64, end: f64, text: &str| Word { time, end, text: text.into() };
        let l = Line { text: "take me away from here".into(), words: vec![w(0., 0.25, "take"), w(0.25, 0.4, "me"), w(0.4, 2.4, "away"), w(2.4, 2.6, "from"), w(2.6, 2.9, "here")], ..Default::default() };
        let f = line(&crate::ui::kinetic::words(&l.text), &Singing::of(&l, None));
        assert!(f[2] > 0.6 && f[2] > f[4] + 0.15 && f[1] < 0.1, "{f:?}");
    }
    #[test]
    fn syllables_are_stressed_where_they_are_said() {
        let on = |w: &str| { let (a, b) = syllable(w).unwrap(); w.chars().skip(a).take(b - a).collect::<String>() + &a.to_string() };
        for (word, first) in [("missing", true), ("ending", true), ("resting", true), ("asking", true), ("aching", true), ("tossing", true), ("also", true), ("belly", true), ("pretty", true), ("former", true), ("forward", true), ("inner", true), ("mister", true), ("entry", true), ("avenue", true), ("coffee", true), ("always", true), ("never", true), ("every", true), ("angels", true), ("being", true), ("demons", true), ("reckless", true), ("promises", true), ("again", false), ("tonight", false), ("together", false), ("believing", false), ("surrender", false), ("about", false), ("escaped", false), ("goodbye", false), ("return", false), ("undone", false), ("another", false), ("tattoo", false)] {
            let letters: Vec<char> = word.chars().collect();
            assert_eq!(syllable(word) == nuclei(&letters).first().copied(), first, "{word}");
        }
        for (word, at) in [("hallelujah", "u6"), ("california", "o5"), ("alone", "o2"), ("forever", "e3"), ("dancing", "a1"), ("believe", "ie3"), ("emotion", "o2"), ("love", "o1"), ("remember", "e3"), ("better", "e1"), ("corazón", "ó5"), ("tonight", "i3"), ("yesterday", "e1")] { assert_eq!(on(word), at, "{word}"); }
        assert!(syllable("प्यार").is_none() && syllable("hmm").is_none());
        assert!(share("forever", 3.5) > 0.95 && share("forever", 6.5) < 0.6 && share("दिल", 1.) == 1.);
    }
}
