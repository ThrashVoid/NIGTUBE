//! Little pictures that stand before the words they speak of, for the lyrics style that shows
//! them. They are letters of a small font of their own (assets/fonts/PhosphorSigns.ttf, from the
//! filled Phosphor icons), so they move, glow and get sides just as the words do.

/// The font family they are drawn from.
pub const FAMILY: &str = "signs";
/// "You" is sung so often that it only gets its picture where no other word has one.
const YOU: char = '\u{e4c2}';
const SIGNS: &[(char, &[&str])] = &[
    // x-circle
    ('\u{e4f8}', &["can't", "cannot", "never", "don't", "won't", "couldn't", "nunca", "nahin", "कभी", "नहीं"]),
    // user
    ('\u{e4c2}', &["you", "u", "tu", "tú", "tum", "तुम", "तू", "you're", "you'll", "너", "君", "あなた", "انت", "أنت"]),
    // users
    ('\u{e4d6}', &["everybody", "everyone", "people", "together", "we", "friend", "yaar", "यार"]),
    // heart
    ('\u{e2a8}', &["love", "heart", "lover", "lovin'", "amor", "corazón", "corazon", "amour", "coeur", "cœur", "aime", "dil", "pyaar", "pyar", "ishq", "mohabbat", "दिल", "प्यार", "इश्क़", "इश्क", "मोहब्बत", "사랑", "愛", "恋", "心", "حب", "قلب", "حبيبي"]),
    // heart-break
    ('\u{ebe8}', &["broken", "heartbreak", "heartbroken", "heartbreaker", "broke"]),
    // moon
    ('\u{e330}', &["night", "tonight", "moon", "midnight", "moonlight", "luna", "noche", "nuit", "lune", "raat", "chaand", "रात", "चाँद", "चांद", "밤", "달", "夜", "月", "قمر", "الليل", "ليل"]),
    // sun
    ('\u{e472}', &["sun", "sunshine", "sunlight", "summer", "morning", "sunrise", "sunset", "sol", "verano", "soleil", "suraj", "सूरज", "सुबह", "太陽", "夏", "شمس", "여름"]),
    // star
    ('\u{e46a}', &["star", "starlight", "superstar", "estrella", "étoile", "sitara", "सितारे", "तारे", "별", "星", "نجوم"]),
    // sparkle
    ('\u{e6a2}', &["magic", "shine", "shining", "glow", "sparkle", "diamond", "gold", "golden", "wish", "miracle"]),
    // fire
    ('\u{e242}', &["fire", "burn", "flame", "hot", "heat", "burning", "fuego", "feu", "aag", "आग", "불", "火", "炎", "نار"]),
    // drop
    ('\u{e210}', &["tear", "lágrimas", "ansu", "आँसू", "आंसू", "눈물", "涙", "blood", "bleed", "sweat"]),
    // smiley-sad
    ('\u{e43e}', &["sad", "cry", "cried", "sorry", "hurt", "pain", "lonely", "alone", "llorar", "dard", "दर्द"]),
    // smiley
    ('\u{e436}', &["smile", "happy", "laugh", "joy", "smilin'", "sonrisa", "muskaan", "मुस्कान", "笑"]),
    // cloud
    ('\u{e1aa}', &["cloud", "sky", "heaven", "cielo", "ciel", "aasman", "आसमान", "하늘", "空", "سماء"]),
    // cloud-rain
    ('\u{e1b4}', &["rain", "storm", "raindrop", "lluvia", "pluie", "baarish", "barish", "बारिश", "비", "雨", "مطر"]),
    // cloud-moon
    ('\u{e53e}', &["dream", "dreamin'", "daydream", "sueño", "sueños", "rêve", "khwab", "sapna", "ख्वाब", "ख़्वाब", "सपना", "सपने", "꿈", "夢", "حلم"]),
    // lightning
    ('\u{e2de}', &["lightning", "electric", "thunder", "power", "energy", "shock"]),
    // waves
    ('\u{e6de}', &["ocean", "sea", "water", "wave", "river", "swim", "drown", "tide", "mar", "mer", "samundar", "समंदर", "바다", "海", "بحر"]),
    // snowflake
    ('\u{e5aa}', &["cold", "snow", "ice", "freeze", "frozen", "winter", "invierno", "neige", "雪", "冬", "눈꽃"]),
    // flower
    ('\u{e75e}', &["flower", "rose", "bloom", "blossom", "garden", "flor", "fleur", "phool", "फूल", "गुलाब", "꽃", "花", "ورد"]),
    // house
    ('\u{e2c2}', &["home", "house", "casa", "maison", "ghar", "घर", "집", "家"]),
    // car
    ('\u{e112}', &["car", "drive", "drivin'", "ride", "whip", "drove"]),
    // road-horizon
    ('\u{e838}', &["road", "highway", "street", "miles", "way", "path", "rasta", "रास्ता", "道", "길"]),
    // airplane-tilt
    ('\u{e5d6}', &["fly", "plane", "flight", "airplane", "flying", "volar", "flew", "wing"]),
    // phone
    ('\u{e3b8}', &["call", "phone", "telephone", "callin'", "ring"]),
    // chat-circle-dots
    ('\u{e16c}', &["talk", "speak", "word", "tell", "told", "say", "said", "talkin'", "whisper", "baat", "बात", "बातें"]),
    // money
    ('\u{e588}', &["money", "cash", "dollar", "dinero", "argent", "paisa", "पैसा", "paid", "rich", "돈", "金", "band", "rack"]),
    // crown
    ('\u{e614}', &["king", "queen", "crown", "reina", "rey", "raja", "rani", "राजा", "रानी"]),
    // music-notes
    ('\u{e340}', &["music", "song", "melody", "tune", "singing", "sing", "sang", "música", "canción", "gaana", "गाना", "गीत", "노래", "歌", "أغنية"]),
    // disco-ball
    ('\u{ed98}', &["dance", "dancing", "dancin'", "disco", "party", "floor", "club", "bailar", "baila", "danse", "naach", "nach", "नाच", "춤", "踊"]),
    // clock
    ('\u{e19a}', &["time", "late", "hour", "clock", "minute", "second", "tiempo", "temps", "waqt", "वक़्त", "वक्त", "시간", "時"]),
    // hourglass
    ('\u{e2b2}', &["wait", "waiting", "waitin'", "slow", "slowly", "patience"]),
    // calendar-dots
    ('\u{e7b4}', &["tomorrow", "today", "yesterday", "weekend", "monday", "sunday", "saturday", "friday", "day"]),
    // eye
    ('\u{e220}', &["see", "eye", "look", "watch", "lookin'", "ojos", "yeux", "aankhen", "aankh", "आँखें", "आंखें", "नज़र", "눈", "目", "瞳", "عين"]),
    // ear
    ('\u{e70c}', &["hear", "listen", "heard", "sound"]),
    // hand
    ('\u{e298}', &["hand", "hold", "touch", "holdin'", "mano", "main", "haath", "हाथ", "手", "손"]),
    // hand-waving
    ('\u{e580}', &["goodbye", "hello", "bye", "hey", "adiós", "adios", "hola", "alvida", "अलविदा", "안녕", "さよなら"]),
    // brain
    ('\u{e74e}', &["mind", "think", "remember", "memory", "thought", "thinkin'", "forget", "yaad", "याद", "यादें", "記憶", "기억"]),
    // bed
    ('\u{e0cc}', &["sleep", "bed", "asleep", "wake", "sleeping", "dormir", "neend", "नींद", "잠", "眠"]),
    // door-open
    ('\u{e7e6}', &["door", "leave", "leaving", "leavin'", "left", "gone"]),
    // key
    ('\u{e2d6}', &["key", "unlock"]),
    // lock-simple
    ('\u{e308}', &["lock", "secret", "trust", "locked"]),
    // bird
    ('\u{e72c}', &["bird", "free", "freedom", "libre", "azaad", "आज़ाद", "鳥", "새", "自由"]),
    // butterfly
    ('\u{ea6e}', &["butterfly", "butterflies"]),
    // skull
    ('\u{e916}', &["dead", "die", "death", "kill", "dying", "muerte", "mort", "maut", "मौत", "死", "죽음", "موت"]),
    // ghost
    ('\u{e62a}', &["ghost", "haunt", "haunted", "phantom", "fantôme"]),
    // sword
    ('\u{e5ba}', &["fight", "war", "battle"]),
    // trophy
    ('\u{e67e}', &["win", "winner", "champion", "victory", "won"]),
    // globe-hemisphere-west
    ('\u{e28c}', &["world", "earth", "mundo", "monde", "duniya", "दुनिया", "세상", "世界", "عالم"]),
    // buildings
    ('\u{e102}', &["city", "town", "downtown", "ciudad", "ville", "sheher", "शहर", "街", "도시"]),
    // wine
    ('\u{e6b2}', &["drink", "drunk", "wine", "champagne", "liquor", "bottle"]),
    // coffee
    ('\u{e1c2}', &["coffee"]),
    // cigarette
    ('\u{ed90}', &["smoke", "cigarette"]),
    // person-simple-run
    ('\u{e730}', &["run", "running", "runnin'", "chase", "chasing", "ran", "escape"]),
    // person-simple-walk
    ('\u{e73a}', &["walk", "walkin'", "step"]),
    // arrow-fat-up
    ('\u{e52e}', &["up", "higher", "high", "rise", "above"]),
    // arrow-fat-down
    ('\u{e518}', &["down", "fall", "falling", "fallin'", "low", "fell"]),
    // gift
    ('\u{e276}', &["give", "gift", "gave"]),
    // question
    ('\u{e3e8}', &["why", "por-qué", "kyun", "kyon", "क्यों", "pourquoi"]),
    // infinity
    ('\u{e634}', &["forever", "always", "eternity", "siempre", "toujours", "hamesha", "हमेशा", "永遠", "영원"]),
    // check-circle
    ('\u{e184}', &["yes", "yeah", "right", "sí", "oui", "haan", "हाँ"]),
    // camera
    ('\u{e10e}', &["picture", "photo", "photograph", "camera"]),
    // planet
    ('\u{e652}', &["space", "universe", "galaxy", "planet"]),
    // rocket-launch
    ('\u{e3fe}', &["rocket"]),
    // umbrella-simple
    ('\u{e686}', &["umbrella"]),
    // rainbow
    ('\u{e598}', &["rainbow"]),
    // game-controller
    ('\u{e26e}', &["game", "play", "player"]),
    // dice-five
    ('\u{e1ee}', &["luck", "lucky", "gamble"]),
    // hands-praying
    ('\u{ecc8}', &["pray", "prayer", "god", "lord", "angel", "dios", "dieu", "khuda", "rab", "खुदा", "रब", "दुआ", "祈", "신"]),
    // magnifying-glass
    ('\u{e30c}', &["find", "search", "found"]),
    // mountains
    ('\u{e7ae}', &["mountain", "hill"]),
    // tree
    ('\u{e6da}', &["tree", "forest"]),
    // anchor-simple
    ('\u{e5d8}', &["anchor"]),
    // sailboat
    ('\u{e78a}', &["boat", "ship", "sail"]),
    // bomb
    ('\u{ee0a}', &["bomb", "explode", "boom"]),
    // shield
    ('\u{e40a}', &["safe", "protect"]),
    // radio
    ('\u{e77e}', &["radio"]),
    // sunglasses
    ('\u{e816}', &["cool"]),
];

/// The picture of a word, if it has one.
pub fn of(word: &str) -> Option<char> {
    let word: String = word.to_lowercase().replace('’', "'");
    let word = word.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c as u32, 0x0900..=0x0DFF));
    let known = |w: &str| SIGNS.iter().find(|s| s.1.contains(&w)).map(|s| s.0);
    if word.is_empty() { return None; }
    if let Some(sign) = known(word) { return Some(sign); }
    // A few letters at a time, in writing without spaces.
    if crate::script::needs(word) { return SIGNS.iter().find(|s| s.1.iter().any(|w| crate::script::needs(w) && w.chars().all(|c| matches!(c as u32, 0x3400..=0x9FFF | 0xAC00..=0xD7AF)) && word.starts_with(w))).map(|s| s.0); }
    ["'s", "s", "es", "ing", "in'", "in", "ed", "d", "'ll"].iter().filter_map(|end| word.strip_suffix(end)).filter(|stem| stem.chars().count() > 2)
        .find_map(|stem| known(stem).or_else(|| known(&format!("{stem}e"))))
}

/// The pictures of words that are seen one by one, where "you" would have one all the time.
pub fn each(words: &[&str]) -> Vec<Option<char>> { words.iter().map(|w| of(w).filter(|s| *s != YOU)).collect() }

/// The pictures of the words of one phrase: no more than two, and never side by side.
pub fn phrase(words: &[&str]) -> Vec<Option<char>> {
    let mut signs: Vec<Option<char>> = words.iter().map(|w| of(w)).collect();
    if signs.iter().flatten().any(|s| *s != YOU) { for s in &mut signs { if *s == Some(YOU) { *s = None; } } }
    let (mut count, mut before) = (0, None);
    for i in 0..signs.len() {
        if signs[i].is_none() { continue; }
        if count == 2 || i > 0 && signs[i - 1].is_some() || signs[i] == before { signs[i] = None; continue; }
        count += 1;
        before = signs[i];
    }
    signs
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_get_the_picture_of_what_they_mean() {
        assert_eq!(of("You"), Some(YOU));
        assert!(of("hearts,").is_some() && of("hearts,") == of("Love") && of("can’t") == of("never"));
        assert!(of("burned") == of("fire") && of("दिल") == of("love") && of("愛して") == of("love"));
        // Words that only begin like one of them.
        assert!([of("start"), of("nothing"), of("the"), of(""), of("care"), of("bring")].iter().all(Option::is_none));
    }
    #[test]
    fn a_phrase_has_two_at_most_and_apart() {
        let shown = |words: &[&str]| phrase(words).iter().map(Option::is_some).collect::<Vec<_>>();
        assert_eq!(shown(&["with", "you"]), [false, true]);
        assert_eq!(shown(&["you", "burn", "tonight"]), [false, true, false]);
        assert_eq!(shown(&["fire", "and", "rain", "and", "snow"]), [true, false, true, false, false]);
    }
    #[test]
    fn every_word_has_one_picture() {
        let mut all: Vec<&str> = SIGNS.iter().flat_map(|s| s.1).copied().collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }
}
