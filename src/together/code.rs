//! The code friends meet by. Its first letter says which meeting point the room is at, and the
//! rest is the secret that the room's keys are made from: who knows the code can find the room and
//! prove it belongs there, and nobody else can, the meeting point included.
use std::num::NonZeroU32;

/// Letters that aren't taken for one another when read out or typed.
const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const LENGTH: usize = 12;
/// The meeting points, in the order of their letters. Run for everyone by the makers of iroh. An
/// app that is a version behind must find the same place, so these are only ever added to.
const RELAYS: [&str; 4] = ["https://aps1-1.relay.n0.iroh.link./", "https://euc1-1.relay.n0.iroh.link./", "https://use1-1.relay.n0.iroh.link./", "https://usw1-1.relay.n0.iroh.link./"];
/// The letter of the meeting point that `SKEWPLAY_RELAY` names.
const OWN: u8 = b'Z';

#[derive(Clone, PartialEq, Debug)]
pub struct Code(String);
/// What a code is good for.
pub struct Keys { pub room: [u8; 32], pub pass: [u8; 32] }

/// Someone's own meeting point, in place of the public ones.
fn own_relay() -> Option<String> { std::env::var("SKEWPLAY_RELAY").ok().filter(|r| !r.is_empty()) }
/// Where a room can be: the letter and the address of each place.
pub fn places() -> Vec<(char, String)> {
    if let Some(own) = own_relay() { return vec![(OWN as char, own)]; }
    RELAYS.iter().enumerate().map(|(i, r)| (LETTERS[i] as char, (*r).to_owned())).collect()
}

impl Code {
    pub fn new(place: char) -> Self {
        use rand::Rng;
        let mut code = String::from(place);
        for _ in 1..LENGTH { code.push(LETTERS[rand::rngs::OsRng.gen_range(0..LETTERS.len())] as char); }
        Self(code)
    }
    /// Finds the code in what was typed or pasted, which may be the whole invitation.
    pub fn find(words: &str) -> Option<Self> {
        let words = words.to_uppercase();
        let good = |s: &str| s.len() == LENGTH && s.bytes().all(|b| LETTERS.contains(&b));
        // As it is written in an invitation: three groups of four.
        let parts: Vec<_> = words.split(|c: char| !c.is_alphanumeric() && !"-–—".contains(c)).collect();
        for part in &parts {
            let groups: Vec<_> = part.split(['-', '–', '—']).collect();
            if groups.len() == 3 && groups.iter().all(|g| g.len() == 4) && good(&groups.concat()) { return Some(Self(groups.concat())); }
        }
        // On its own, however it was typed.
        let bare: String = words.chars().filter(|c| !c.is_whitespace() && !"-–—".contains(*c)).collect();
        good(&bare).then_some(Self(bare))
    }
    /// In groups, as it is shown and sent.
    pub fn shown(&self) -> String { format!("{}-{}-{}", &self.0[..4], &self.0[4..8], &self.0[8..]) }
    /// The address of its meeting point, if this version knows it.
    pub fn place(&self) -> Option<String> {
        let letter = self.0.as_bytes()[0];
        if letter == OWN { return own_relay(); }
        RELAYS.get(LETTERS.iter().position(|l| *l == letter)?).map(|r| (*r).to_owned())
    }
    /// Takes a noticeable moment on purpose: guessing codes has to be slow.
    pub fn keys(&self) -> Keys {
        let mut out = [0; 64];
        ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, NonZeroU32::new(150_000).unwrap(), b"SkewPlay, listen together, 1", self.0.as_bytes(), &mut out);
        Keys { room: out[..32].try_into().unwrap(), pass: out[32..].try_into().unwrap() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_code_is_found_however_it_is_sent() {
        let code = Code::new('3');
        let shown = code.shown();
        for words in [shown.clone(), shown.to_lowercase(), format!("  {}\n", shown.replace('-', " ")), shown.replace('-', ""), format!("Listen with me on SkewPlay! Open Listen together and paste this: {shown}. Get it at https://skewplay.vercel.app"), format!("code:{shown}")] {
            assert_eq!(Code::find(&words), Some(code.clone()), "{words}");
        }
        for words in ["", "hello", "1234-5678-9012", &shown[1..], "Listen with me on SkewPlay"] { assert_eq!(Code::find(words), None, "{words}"); }
    }
    #[test]
    fn keys_come_from_the_whole_code() {
        let (a, b) = (Code::new('2'), Code::new('2'));
        assert!(a.keys().room == a.clone().keys().room && a.keys().room != b.keys().room && a.keys().room != a.keys().pass);
        assert!(a.place().is_some_and(|p| p.contains("aps1")));
        assert!(Code("Y23456789ABC".into()).place().is_none());
    }
}
