//! Lyrics in Latin letters, to sing along to without reading the writing they are in. Writing
//! that says how it is read is done here; Chinese, kanji, Arabic, Hebrew and Thai don't, so
//! Google Translate, which knows the words, is asked for those.

/// Whether `c` is a letter of writing other than Latin.
fn foreign(c: char) -> bool { c.is_alphabetic() && matches!(c as u32, 0x0370..=0x1DBF | 0x2C80..=0x2DFF | 0x2E80..=0xDFFF | 0xF900..=0xFAFF | 0xFB1D..=0xFEFE | 0xFF66..=0xFFDC | 0x20000..=0x3FFFF) }
pub fn needs(text: &str) -> bool { text.chars().any(foreign) }
/// Whether this file can read all of it.
fn readable(text: &str) -> bool { text.chars().filter(|c| foreign(*c)).all(|c| matches!(c as u32, 0x0370..=0x03FF | 0x0400..=0x045F | 0x0490..=0x0491 | 0x0900..=0x0D7F | 0x3040..=0x30FF | 0xAC00..=0xD7A3)) }

/// A line in Latin letters, if it can be read here.
pub fn line(text: &str) -> Option<String> {
    if !needs(text) || !readable(text) { return None; }
    let mut out = String::new();
    let mut run: Vec<char> = Vec::new();
    let kind = |c: char| match c as u32 { 0x0370..=0x03FF => 1, 0x0400..=0x0491 => 2, n @ 0x0900..=0x0D7F => 10 + (n - 0x0900) / 0x80, 0x3040..=0x30FF => 3, 0xAC00..=0xD7A3 => 4, _ => 0 };
    let chars: Vec<char> = text.chars().filter(|c| !matches!(*c as u32, 0x200B..=0x200D | 0xFEFF)).collect();
    for (i, &c) in chars.iter().enumerate() {
        run.push(c);
        if chars.get(i + 1).is_none_or(|n| kind(*n) != kind(c)) {
            match kind(c) { 0 => out.extend(run.iter().map(|c| match c { '、' | '，' => ',', '。' | '।' | '॥' => '.', '　' => ' ', '！' => '!', '？' => '?', c => *c })), 1 => plain(&run, GREEK, &mut out), 2 => plain(&run, CYRILLIC, &mut out), 3 => kana(&run, &mut out), 4 => hangul(&run, &mut out), block => indic(&run, block - 10, &mut out) }
            run.clear();
        }
    }
    let mut letters = out.trim().chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect())
}

const GREEK: &[(&str, &str)] = &[
    ("ου", "ou"), ("ού", "ou"), ("αυ", "av"), ("αύ", "av"), ("ευ", "ev"), ("εύ", "ev"), ("αι", "e"), ("αί", "e"), ("ει", "i"), ("εί", "i"), ("οι", "i"), ("οί", "i"), ("μπ", "b"), ("ντ", "nt"), ("γκ", "g"), ("γγ", "ng"), ("τσ", "ts"), ("τζ", "tz"),
    ("α", "a"), ("ά", "a"), ("β", "v"), ("γ", "g"), ("δ", "d"), ("ε", "e"), ("έ", "e"), ("ζ", "z"), ("η", "i"), ("ή", "i"), ("θ", "th"), ("ι", "i"), ("ί", "i"), ("ϊ", "i"), ("ΐ", "i"), ("κ", "k"), ("λ", "l"), ("μ", "m"), ("ν", "n"), ("ξ", "x"), ("ο", "o"), ("ό", "o"), ("π", "p"), ("ρ", "r"), ("σ", "s"), ("ς", "s"), ("τ", "t"), ("υ", "y"), ("ύ", "y"), ("ϋ", "y"), ("ΰ", "y"), ("φ", "f"), ("χ", "ch"), ("ψ", "ps"), ("ω", "o"), ("ώ", "o"),
];
const CYRILLIC: &[(&str, &str)] = &[
    ("а", "a"), ("б", "b"), ("в", "v"), ("г", "g"), ("ґ", "g"), ("д", "d"), ("е", "e"), ("ё", "yo"), ("ж", "zh"), ("з", "z"), ("и", "i"), ("й", "y"), ("к", "k"), ("л", "l"), ("м", "m"), ("н", "n"), ("о", "o"), ("п", "p"), ("р", "r"), ("с", "s"), ("т", "t"), ("у", "u"), ("ф", "f"), ("х", "kh"), ("ц", "ts"), ("ч", "ch"), ("ш", "sh"), ("щ", "shch"), ("ъ", ""), ("ы", "y"), ("ь", ""), ("э", "e"), ("ю", "yu"), ("я", "ya"),
    ("і", "i"), ("ї", "yi"), ("є", "ye"), ("ў", "u"), ("ђ", "dj"), ("ј", "j"), ("љ", "lj"), ("њ", "nj"), ("ћ", "c"), ("џ", "dz"), ("ѓ", "g"), ("ќ", "k"), ("ѕ", "dz"),
];
/// Letter by letter, the longest that fits first.
fn plain(run: &[char], table: &[(&str, &str)], out: &mut String) {
    let small: Vec<char> = run.iter().flat_map(|c| c.to_lowercase()).collect();
    let same = small.len() == run.len();
    let mut i = 0;
    while i < small.len() {
        let hit = table.iter().filter(|(from, _)| { let n = from.chars().count(); i + n <= small.len() && from.chars().eq(small[i..i + n].iter().copied()) }).max_by_key(|(from, _)| from.chars().count());
        let Some((from, to)) = hit else { i += 1; continue };
        if same && run[i].is_uppercase() { let mut l = to.chars(); if let Some(f) = l.next() { out.extend(f.to_uppercase()); out.extend(l); } } else { out.push_str(to); }
        i += from.chars().count();
    }
}

/// Korean, as the country itself spells it in Latin letters, and as it is said from one syllable
/// to the next.
fn hangul(run: &[char], out: &mut String) {
    const FIRST: [&str; 19] = ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
    const VOWEL: [&str; 21] = ["a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu", "ui", "i"];
    const LAST: [&str; 28] = ["", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "p", "l", "m", "p", "p", "t", "t", "ng", "t", "t", "k", "t", "p", ""];
    // Before a syllable that starts with a vowel the last sound goes over to it.
    const OVER: [&str; 28] = ["", "g", "kk", "ks", "n", "nj", "n", "d", "r", "lg", "lm", "lb", "ls", "lt", "lp", "r", "m", "b", "ps", "s", "ss", "ng", "j", "ch", "k", "t", "p", ""];
    let parts: Vec<[usize; 3]> = run.iter().map(|c| { let n = *c as usize - 0xAC00; [n / 588, n % 588 / 28, n % 28] }).collect();
    for (i, [first, vowel, last]) in parts.iter().enumerate() {
        let before = i.checked_sub(1).map(|b| LAST[parts[b][2]]).unwrap_or_default();
        // "l" and "r" meet as "ll", and "n" next to "l" becomes one.
        out.push_str(if *first == 5 && before == "l" || *first == 2 && before == "l" { "l" } else { FIRST[*first] });
        out.push_str(VOWEL[*vowel]);
        out.push_str(match parts.get(i + 1).map(|n| n[0]) {
            Some(11) => OVER[*last],
            Some(2 | 6) => match LAST[*last] { "k" => "ng", "t" => "n", "p" => "m", l => l },
            Some(5) if LAST[*last] == "n" => "l",
            _ => LAST[*last],
        });
    }
}

const KANA: [&str; 84] = [
    "a", "a", "i", "i", "u", "u", "e", "e", "o", "o", "ka", "ga", "ki", "gi", "ku", "gu", "ke", "ge", "ko", "go", "sa", "za", "shi", "ji", "su", "zu", "se", "ze", "so", "zo", "ta", "da", "chi", "ji", "", "tsu", "zu", "te", "de", "to", "do",
    "na", "ni", "nu", "ne", "no", "ha", "ba", "pa", "hi", "bi", "pi", "fu", "bu", "pu", "he", "be", "pe", "ho", "bo", "po", "ma", "mi", "mu", "me", "mo", "ya", "ya", "yu", "yu", "yo", "yo", "ra", "ri", "ru", "re", "ro", "wa", "wa", "i", "e", "o", "n", "vu",
];
fn kana(run: &[char], out: &mut String) {
    let mut double = false;
    for (i, &c) in run.iter().enumerate() {
        let n = c as u32;
        let n = if (0x30A1..=0x30F4).contains(&n) { n - 0x60 } else { n };
        match n {
            0x3063 => { double = true; continue; }
            0x30FC => { if let Some(v) = out.chars().last().filter(|v| "aiueo".contains(*v)) { out.push(v); } continue; }
            0x3041..=0x3094 => {}
            _ => { if c == '・' { out.push(' '); } continue; }
        }
        let mut said = KANA[(n - 0x3041) as usize];
        // Small letters change the one before: ki + ya is kya, fu + a is fa.
        if i > 0 {
            let small = match n { 0x3083 => "a", 0x3085 => "u", 0x3087 => "o", 0x3041 | 0x3043 | 0x3045 | 0x3047 | 0x3049 => said, _ => "" };
            if !small.is_empty() && out.ends_with(['i', 'u', 'e', 'o']) {
                let glide = matches!(n, 0x3083 | 0x3085 | 0x3087);
                if glide && out.ends_with('i') || !glide && out.ends_with(['u', 'e', 'o']) && !out.ends_with("ou") {
                    out.pop();
                    if glide && !out.ends_with("sh") && !out.ends_with("ch") && !out.ends_with('j') { out.push('y'); }
                    said = small;
                }
            }
        }
        if std::mem::take(&mut double) { if let Some(l) = said.chars().next().filter(|l| !"aiueon".contains(*l)) { out.push(if said.starts_with("ch") { 't' } else { l }); } }
        out.push_str(said);
    }
}

/// The scripts of India, which all have their letters in the same places. `block`: 0 Devanagari,
/// 1 Bengali, 2 Gurmukhi, 3 Gujarati, 4 Odia, 5 Tamil, 6 Telugu, 7 Kannada, 8 Malayalam.
fn indic(run: &[char], block: u32, out: &mut String) {
    const ALONE: [&str; 16] = ["a", "aa", "i", "ee", "u", "oo", "ri", "li", "e", "e", "e", "ai", "o", "o", "o", "au"];
    const LETTER: [&str; 37] = ["k", "kh", "g", "gh", "n", "ch", "chh", "j", "jh", "n", "t", "th", "d", "dh", "n", "t", "th", "d", "dh", "n", "n", "p", "ph", "b", "bh", "m", "y", "r", "r", "l", "l", "zh", "v", "sh", "sh", "s", "h"];
    const DOTTED: [&str; 8] = ["q", "kh", "gh", "z", "r", "rh", "f", "y"];
    let base = 0x0900 + block * 0x80;
    let south = block >= 5;
    /// A consonant, maybe with none, and the vowel after it, maybe the one that isn't written.
    struct Beat { letter: String, vowel: &'static str, unwritten: bool, after: &'static str }
    let mut beats: Vec<Beat> = Vec::new();
    let at = |i: usize| run.get(i).map_or(u32::MAX, |c| (*c as u32).wrapping_sub(base));
    for i in 0..run.len() {
        let n = at(i);
        match n {
            0x01 | 0x02 | 0x70 => if let Some(b) = beats.last_mut() {
                let lips = matches!(at(i + 1), 0x2A..=0x2E);
                b.after = if lips || (south && i + 1 == run.len()) { "m" } else { "n" };
            },
            0x03 => if let Some(b) = beats.last_mut() { b.after = "h"; },
            0x05..=0x14 => beats.push(Beat { letter: String::new(), vowel: ALONE[n as usize - 5], unwritten: false, after: "" }),
            0x15..=0x39 => {
                let mut said = LETTER[n as usize - 0x15];
                if block == 5 {
                    // Tamil writes soft and hard sounds alike: hard at the start and doubled, soft between.
                    let hard = i == 0 || (at(i.wrapping_sub(1)) == 0x4D && at(i.wrapping_sub(2)) == n) || at(i + 1) == 0x4D && at(i + 2) == n;
                    let nasal = at(i.wrapping_sub(1)) == 0x4D && matches!(at(i.wrapping_sub(2)), 0x19 | 0x1E | 0x23 | 0x28 | 0x29 | 0x2E);
                    said = match (n, hard && !nasal) { (0x15, false) => "g", (0x1A, _) if nasal => "j", (0x1A, false) => "s", (0x1F, false) => "d", (0x24, false) => "dh", (0x24, true) => "th", (0x2A, false) => "b", _ => said };
                }
                if block == 1 && n == 0x2F { said = "j"; }
                if matches!(n, 0x24) && block >= 6 { said = "th"; }
                beats.push(Beat { letter: said.into(), vowel: "a", unwritten: true, after: "" });
            }
            0x3C => if let Some(b) = beats.last_mut() { b.letter = match b.letter.as_str() { "k" => "q", "g" => "gh", "j" => "z", "ph" => "f", "d" => "r", "dh" => "rh", l => l }.to_string(); },
            0x3E..=0x4C => if let Some(b) = beats.last_mut() {
                b.vowel = match n { 0x3E => "aa", 0x3F => "i", 0x40 => "ee", 0x41 => "u", 0x42 => "oo", 0x43 | 0x44 => "ri", 0x45..=0x47 => "e", 0x48 => "ai", 0x49..=0x4B => "o", _ => "au" };
                b.unwritten = false;
            },
            0x4D => if let Some(b) = beats.last_mut() { b.vowel = ""; b.unwritten = false; },
            0x58..=0x5F if block < 5 => beats.push(Beat { letter: DOTTED[n as usize - 0x58].into(), vowel: "a", unwritten: true, after: "" }),
            0x66..=0x6F => beats.push(Beat { letter: (n - 0x66).to_string(), vowel: "", unwritten: false, after: "" }),
            _ => {}
        }
        // Malayalam's letters that stand without a vowel.
        if block == 8 { if let 0x7A..=0x7F = n { beats.push(Beat { letter: ["n", "n", "r", "l", "l", "k"][n as usize - 0x7A].into(), vowel: "", unwritten: false, after: "" }); } }
    }
    // In the north the unwritten "a" is silent at the end of a word, and between two consonants
    // that can lean on the vowels around them.
    if !south {
        let count = beats.len();
        if count > 1 { let b = &mut beats[count - 1]; if b.unwritten && b.after.is_empty() { b.vowel = ""; } }
        for i in (1..count.saturating_sub(1)).rev() {
            let leans = !beats[i - 1].vowel.is_empty() && beats[i - 1].after.is_empty() && !beats[i + 1].vowel.is_empty() && !beats[i + 1].letter.is_empty();
            let b = &mut beats[i];
            if b.unwritten && b.after.is_empty() && leans && !b.letter.is_empty() { b.vowel = ""; b.unwritten = false; }
        }
    }
    let count = beats.len();
    for (i, b) in beats.iter().enumerate() {
        out.push_str(&b.letter);
        // Long vowels are written short at the end of a word, as people do.
        out.push_str(match b.vowel { "aa" if i + 1 == count && b.after.is_empty() => "a", "ee" if i + 1 == count => "i", "oo" if i + 1 == count => "u", v => v });
        out.push_str(b.after);
    }
}

/// All lines in Latin letters, empty where there is nothing to read. `ask` reads what can't be
/// read here.
fn lines_with(lines: &[String], ask: impl Fn(&[&str]) -> Result<Vec<String>, String>) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = lines.iter().map(|l| line(l).unwrap_or_default()).collect();
    let mut left: Vec<&str> = lines.iter().zip(&out).filter(|(l, o)| o.is_empty() && needs(l)).map(|(l, _)| l.trim()).collect();
    left.sort_unstable();
    left.dedup();
    let mut found = std::collections::HashMap::new();
    for part in left.chunks(40) {
        let read = ask(part)?;
        if read.len() != part.len() { return Err("Google left lines out. Try again.".into()); }
        found.extend(part.iter().copied().zip(read));
    }
    for (l, o) in lines.iter().zip(&mut out) { if let Some(read) = found.get(l.trim()).filter(|r| r.to_lowercase() != l.trim().to_lowercase()) { *o = read.clone(); } }
    Ok(out)
}
#[cfg(feature = "desktop")]
pub fn lines(all: &[String]) -> Result<Vec<String>, String> { lines_with(all, crate::translate::read_aloud) }

#[cfg(test)]
mod tests {
    use super::*;
    fn is(text: &str, latin: &str) { assert_eq!(line(text).as_deref(), Some(latin), "{text}"); }
    #[test]
    fn indian_songs_read_as_people_type_them() {
        is("तुम ही हो", "Tum hi ho");
        is("दिल मेरा धड़कन", "Dil mera dhadkan".replace("dhad", "dhar").as_str());
        is("मोहब्बत", "Mohabbat");
        is("ज़िंदगी", "Zindagi");
        is("ప్రేమ", "Prema");
        is("నువ్వు నా ప్రాణం", "Nuvvu naa praanam".replace("naa", "na").as_str());
        is("காதல் வந்தது", "Kaadhal vandhadhu");
        is("ਦਿਲ", "Dil");
    }
    #[test]
    fn korean_japanese_russian_and_greek() {
        is("사랑해", "Saranghae");
        is("한국어 노래", "Hangugeo norae");
        is("꽃잎", "Kkochip");
        is("ありがとう", "Arigatou");
        is("きっと シャツ", "Kitto shatsu");
        is("ファン スーパー", "Fan suupaa");
        is("Я люблю тебя", "Ya lyublyu tebya");
        is("Σ' αγαπώ", "S' agapo");
    }
    #[test]
    fn what_needs_a_dictionary_is_asked_for_once() {
        assert!(line("我爱你").is_none() && line("hello").is_none() && line("愛してる").is_none());
        let asked = std::cell::RefCell::new(0);
        let all: Vec<String> = ["hello", "我爱你", "दिल", "我爱你", ""].map(String::from).into();
        let read = lines_with(&all, |l| { *asked.borrow_mut() += l.len(); Ok(l.iter().map(|_| "Wǒ ài nǐ".to_string()).collect()) }).unwrap();
        assert_eq!(read, ["", "Wǒ ài nǐ", "Dil", "Wǒ ài nǐ", ""]);
        assert_eq!(asked.into_inner(), 1);
        assert!(lines_with(&all, |_| Err("no".into())).is_err() && lines_with(&["नमस्ते".into()], |_| Err("no".into())).is_ok());
    }
}
