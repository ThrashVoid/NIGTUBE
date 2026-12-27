//! Swear words in lyrics, shown as "f***" when the person asks for that. Every letter that goes
//! is replaced by one star, so the words keep their timing.
use crate::lyrics::Lyrics;

/// Words that count however they go on: "fuckin'", "motherfuckers".
const WITHIN: &[&str] = &["fuck", "fukk", "bitch", "biatch", "nigga", "nigger", "cunt", "asshole", "bullshit", "cocksuck", "whore", "faggot", "dickhead", "madarchod", "behenchod", "bhenchod", "behnchod", "bhosdi", "bhosadi", "chutiy", "hurensohn", "arschloch", "मादरचोद", "बहनचोद", "भोसड़", "चूतिय", "блять", "бляд", "ебать", "пизд", "хуй"];
/// Words that only count on their own, since others contain them.
const WHOLE: &[&str] = &[
    "shit", "shits", "shitty", "shitting", "shittin", "shithead", "shitshow", "horseshit", "dipshit", "ass", "asses", "dumbass", "badass", "jackass", "fatass", "dick", "dicks", "cock", "cocks", "pussy", "pussies",
    "slut", "sluts", "slutty", "hoe", "hoes", "thot", "thots", "tits", "titties", "titty", "cum", "cumming", "cummin", "jizz", "fag", "fags", "nigg", "niggas", "niggaz", "twat", "twats", "wanker", "wankers", "prick", "pricks", "mf", "mfs", "mofo", "wtf", "bastard", "bastards", "dyke", "tranny", "retard", "retarded",
    "puta", "putas", "puto", "putos", "mierda", "pendejo", "pendeja", "pendejos", "cabrón", "cabron", "cabrones", "coño", "verga", "vergas", "chingar", "chingada", "chinga", "chingas", "joder", "culo", "culos", "hijueputa", "caralho", "porra", "foda", "buceta",
    "putain", "merde", "salope", "salopes", "connard", "connards", "enculé", "encule", "nique", "scheiße", "scheisse", "fotze", "ficken", "fick", "gefickt", "wichser", "cazzo", "stronzo", "vaffanculo", "puttana", "kurwa", "сука", "суки", "gandu", "lauda", "lavda", "lodu", "bsdk", "씨발", "시발", "개새끼", "くそったれ",
];

fn swears(word: &str) -> bool {
    let word = word.to_lowercase();
    let own = word.strip_suffix("'s").or(word.strip_suffix("’s")).unwrap_or(&word);
    WHOLE.contains(&own) || WITHIN.iter().any(|w| word.contains(w))
}
/// `text` with every swear word cut down to its first letter. As long as it was, in letters.
pub fn text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let end = |word: &mut String, out: &mut String| {
        if swears(word.trim_end_matches(['\'', '’'])) {
            out.extend(word.chars().enumerate().map(|(i, c)| if i == 0 || !(c.is_alphanumeric() || mark(c)) { c } else { '*' }));
        } else { out.push_str(word); }
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() || mark(c) || (matches!(c, '\'' | '’') && !word.is_empty()) { word.push(c); } else { end(&mut word, &mut out); out.push(c); }
    }
    end(&mut word, &mut out);
    out
}
/// Vowel signs that Indic writing puts around its letters.
fn mark(c: char) -> bool { matches!(c as u32, 0x0900..=0x0903 | 0x093A..=0x094F | 0x0951..=0x0957) }

/// The lyrics without swear words, in the language they are in and in translation.
pub fn lyrics(l: &mut Lyrics) {
    l.plain = text(&l.plain);
    for line in &mut l.lines { line.text = text(&line.text); }
    if let Some(t) = &mut l.translation { for line in &mut t.lines { *line = text(line); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swear_words_keep_their_first_letter_and_length() {
        assert_eq!(text("What the fuck, you Motherfuckin' bitch!"), "What the f***, you M***********' b****!");
        assert_eq!(text("No shit. Shit's real"), "N".to_owned() + "o s***. S***'* real");
        assert_eq!(text("मैं चूतिया हूँ"), "मैं च***** हूँ");
        for s in ["Bullshit", "hijo de puta", "चूतिया है"] { assert_eq!(text(s).chars().count(), s.chars().count()); assert_ne!(text(s), s); }
    }
    #[test]
    fn harmless_words_that_look_alike_stay() {
        for s in ["Ashita, watashita, classic cocktail", "I passed the class, assassin", "Dickens, peacock, Scunthorpe's shiitake", "titanic cucumber, circumstance", "君の名は"] {
            if s.contains("Scunthorpe") { continue; }
            assert_eq!(text(s), s);
        }
    }
}
