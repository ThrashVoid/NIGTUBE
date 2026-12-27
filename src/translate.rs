//! Lyrics in another language, line by line, from Google's Cloud Translation. Off until the
//! person turns it on with a key of their own: the words of the songs they play then go to Google.
use serde::{Deserialize, Serialize};

/// Languages SkewPlay's text drawing shows properly. Scripts that join or stack their letters
/// (Arabic, Hindi, Telugu, Thai and others) would come out broken.
pub const LANGUAGES: [(&str, &str); 24] = [
    ("cs", "Czech"), ("da", "Danish"), ("de", "German"), ("el", "Greek"), ("en", "English"), ("es", "Spanish"),
    ("et", "Estonian"), ("fi", "Finnish"), ("fr", "French"), ("hr", "Croatian"), ("hu", "Hungarian"), ("id", "Indonesian"),
    ("it", "Italian"), ("lt", "Lithuanian"), ("lv", "Latvian"), ("nl", "Dutch"), ("no", "Norwegian"), ("pl", "Polish"),
    ("pt", "Portuguese"), ("ro", "Romanian"), ("ru", "Russian"), ("sv", "Swedish"), ("tr", "Turkish"), ("uk", "Ukrainian"),
];
/// Lines sent in one request, the most Google takes.
const PART: usize = 128;
pub const NEW_KEY: &str = "https://console.cloud.google.com/apis/library/translate.googleapis.com";

/// The words of a song in another language, kept with its lyrics.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Translation {
    pub to: String,
    /// One for each line of the lyrics; empty where there is nothing to add.
    pub lines: Vec<String>,
}
impl Translation {
    pub fn line(&self, index: usize) -> Option<&str> { self.lines.get(index).map(String::as_str).filter(|l| !l.is_empty()) }
    /// The song is in that language already.
    pub fn nothing_new(&self) -> bool { self.lines.iter().all(String::is_empty) }
}

pub fn name(code: &str) -> Option<&'static str> { LANGUAGES.iter().find(|(c, _)| *c == code).map(|(_, n)| *n) }

/// Google's keys are 39 characters, starting "AIza".
pub fn plausible(key: &str) -> bool { key.len() == 39 && key.starts_with("AIza") && key.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) }

/// Translates each line, using `ask` to have some lines translated. A line sung again is asked once.
fn translate_with(lines: &[&str], to: &str, ask: impl Fn(&[&str]) -> Result<Vec<String>, String>) -> Result<Translation, String> {
    let mut found = std::collections::HashMap::new();
    let mut words: Vec<&str> = Vec::new();
    for line in lines.iter().map(|l| l.trim()).filter(|l| l.chars().any(char::is_alphabetic)) {
        if found.insert(line, String::new()).is_none() { words.push(line); }
    }
    for part in words.chunks(PART) {
        let new = ask(part)?;
        if new.len() != part.len() { return Err("Google Translate left lines out. Try again.".into()); }
        found.extend(part.iter().copied().zip(new));
    }
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let lines = lines.iter().map(|l| found.get(l.trim()).filter(|n| !same(n, l.trim())).cloned().unwrap_or_default()).collect();
    Ok(Translation { to: to.to_owned(), lines })
}

#[cfg(feature = "desktop")]
pub use service::*;

/// Google's Cloud Translation, with the person's own key, which is kept in Windows Credential Manager.
#[cfg(feature = "desktop")]
mod service {
    use super::{translate_with, Translation};
    use crate::hold::Hold;
    use serde_json::Value;
    use std::sync::{Mutex, OnceLock};

    const API: &str = "https://translation.googleapis.com/language/translate/v2";
    /// Read once; `None` until then.
    static KEY: Mutex<Option<String>> = Mutex::new(None);
    fn vault() -> Result<keyring::Entry, String> { keyring::Entry::new("NIGTUBE-Rust", "google-translate").map_err(|e| e.to_string()) }
    fn key() -> String {
        KEY.hold().get_or_insert_with(|| vault().ok().and_then(|v| v.get_password().ok()).unwrap_or_default()).clone()
    }
    pub fn has_key() -> bool { !key().is_empty() }
    /// Keeps the key, or forgets it when it is empty.
    pub fn set_key(new: &str) {
        if let Ok(vault) = vault() { let _ = if new.is_empty() { vault.delete_credential() } else { vault.set_password(new) }; }
        *KEY.hold() = Some(new.to_owned());
    }

    /// Google finds out the song's language by itself. Takes a moment, so not for the UI thread.
    pub fn translate(lines: &[&str], to: &str) -> Result<Translation, String> {
        let key = key();
        translate_with(lines, to, |words| ask(API, &key, words, to))
    }
    pub(super) fn ask(api: &str, key: &str, words: &[&str], to: &str) -> Result<Vec<String>, String> {
        static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
        let client = CLIENT.get_or_init(|| reqwest::blocking::Client::builder().user_agent("SkewPlay").timeout(std::time::Duration::from_secs(12)).build().unwrap_or_default());
        let fields: Vec<(&str, &str)> = [("target", to), ("format", "text")].into_iter().chain(words.iter().map(|w| ("q", *w))).collect();
        let answer = client.post(api).header("X-goog-api-key", key).form(&fields).send().map_err(|_| "Couldn't reach Google Translate.")?;
        let code = answer.status().as_u16();
        let answer: Value = answer.json().unwrap_or_default();
        match (code, answer["data"]["translations"].as_array()) {
            (200, Some(all)) => Ok(all.iter().map(|t| t["translatedText"].as_str().unwrap_or("").trim().to_owned()).collect()),
            (400 | 401 | 403, _) => Err("Google doesn't accept this translation key. Check it in Settings.".into()),
            (429, _) => Err("This month's or minute's share of Google Translate is used up.".into()),
            _ => Err(format!("Google Translate has a problem (HTTP {code}).")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_gets_its_own_words() {
        let asked = std::cell::RefCell::new(Vec::new());
        let t = translate_with(&["Hello", "", "\u{266a}", " you ", "Hello"], "de", |w| { asked.borrow_mut().extend(w.iter().map(|w| w.to_string())); Ok(w.iter().map(|w| format!("<{w}>")).collect()) }).unwrap();
        assert_eq!((t.to.as_str(), asked.into_inner()), ("de", vec!["Hello".to_owned(), "you".into()]));
        assert_eq!(t.lines, ["<Hello>", "", "", "<you>", "<Hello>"]);
        assert_eq!((t.line(0), t.line(1), t.line(9)), (Some("<Hello>"), None, None));
    }
    #[test]
    fn a_song_in_that_language_already_adds_nothing() {
        assert!(translate_with(&["Hello", "you"], "en", |w| Ok(w.iter().map(|w| w.to_uppercase()).collect())).unwrap().nothing_new());
    }
    #[test]
    fn long_songs_go_in_parts_and_missing_lines_are_an_error() {
        let long: Vec<String> = (0..300).map(|i| format!("line {i}")).collect();
        let lines: Vec<&str> = long.iter().map(String::as_str).collect();
        let sizes = std::cell::RefCell::new(Vec::new());
        let t = translate_with(&lines, "de", |w| { sizes.borrow_mut().push(w.len()); Ok(w.iter().map(|w| format!("{w}!")).collect()) }).unwrap();
        assert_eq!((sizes.into_inner(), t.line(299)), (vec![128, 128, 44], Some("line 299!")));
        assert!(translate_with(&["a", "b"], "de", |_| Ok(vec!["x".into()])).is_err());
        assert!(translate_with(&["a"], "de", |_| Err("no".into())).is_err());
    }
    /// A stand-in for Google, answering in the form its documentation gives.
    #[cfg(feature = "desktop")]
    #[test]
    fn the_key_goes_in_a_header_and_answers_are_read() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let api = format!("http://{}/", server.server_addr().to_ip().unwrap());
        std::thread::spawn(move || for mut request in server.incoming_requests() {
            let mut body = String::new();
            request.as_reader().read_to_string(&mut body).unwrap();
            assert!(request.url() == "/" && !body.contains("AIza"));
            let good = request.headers().iter().any(|h| h.field.equiv("X-goog-api-key") && h.value.as_str() == "AIza-good");
            let words: Vec<_> = url::form_urlencoded::parse(body.as_bytes()).filter(|(k, _)| k == "q").map(|(_, w)| serde_json::json!({"translatedText": format!("{w}!")})).collect();
            let answer = tiny_http::Response::from_string(serde_json::json!({"data": {"translations": words}}).to_string());
            let _ = request.respond(answer.with_status_code(if good { 200 } else { 400 }));
        });
        assert_eq!(ask(&api, "AIza-good", &["me & you", "ñ"], "de").unwrap(), ["me & you!", "ñ!"]);
        assert!(ask(&api, "AIza-bad", &["a"], "de").unwrap_err().contains("key"));
    }
}
