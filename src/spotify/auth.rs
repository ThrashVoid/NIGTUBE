//! Signing in to Spotify's Web API with the person's own app: SkewPlay has no Client ID of its
//! own, since Spotify lets one registration serve five people. Only the refresh token is kept,
//! in Credential Manager; the short-lived one stays in memory.
use super::{settings, Result};
use crate::hold::Hold;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::{atomic::{AtomicU64, Ordering}, Mutex}, time::{Duration, Instant}};

/// Has to be entered on Spotify's page exactly like this.
pub const REDIRECT: &str = "http://127.0.0.1:8989/login";
pub const DASHBOARD: &str = "https://developer.spotify.com/dashboard";
const SCOPES: &str = "playlist-modify-private playlist-modify-public playlist-read-collaborative playlist-read-private user-follow-modify user-follow-read user-library-modify user-library-read user-modify-playback-state user-read-playback-state user-read-private user-read-recently-played user-top-read";

struct Access { token: String, until: Instant }
static ACCESS: Mutex<Option<Access>> = Mutex::new(None);
/// Whether there is a sign-in, so drawing a page doesn't ask Credential Manager each time.
static KNOWN: Mutex<Option<bool>> = Mutex::new(None);
/// The sign-in under way; a newer one, or cancelling, ends the older.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

fn accounts(path: &str) -> String { format!("{}{path}", super::server("accounts", "https://accounts.spotify.com")) }

/// Client IDs are 32 hexadecimal digits.
pub fn plausible(id: &str) -> bool { id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) }

pub fn signed_in() -> bool {
    *KNOWN.hold().get_or_insert_with(|| super::secret("spotify").is_some())
}

pub fn sign_out() {
    ATTEMPT.fetch_add(1, Ordering::SeqCst);
    *ACCESS.hold() = None;
    super::set_secret("spotify", "").ok();
    *KNOWN.hold() = Some(false);
}
pub fn cancel() { ATTEMPT.fetch_add(1, Ordering::SeqCst); }

fn random() -> String {
    let mut bytes = [0u8; 48];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Opens Spotify's sign-in page in the browser and waits for its answer.
pub fn sign_in(client: &str) -> Result<()> {
    if !plausible(client) { return Err("A Client ID has 32 letters and digits. Copy it again from your app's page at Spotify.".into()); }
    let attempt = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
    // A cancelled attempt may still be letting go of the address.
    let mut server = tiny_http::Server::http("127.0.0.1:8989");
    for _ in 0..5 {
        if server.is_ok() { break; }
        std::thread::sleep(Duration::from_millis(200));
        server = tiny_http::Server::http("127.0.0.1:8989");
    }
    let server = server.map_err(|_| "Another program is using port 8989, which Spotify's sign-in needs. Close it (Spotifast uses the same one) and try again.".to_string())?;
    let (verifier, state) = (random(), random());
    webbrowser::open(&page(client, &verifier, &state)).map_err(|e| format!("Your browser couldn't be opened: {e}"))?;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(300) {
        if ATTEMPT.load(Ordering::SeqCst) != attempt { return Err(String::new()); }
        let Some(request) = server.recv_timeout(Duration::from_millis(300)).map_err(|e| e.to_string())? else { continue };
        let answer = answered(request.url(), &state);
        let words = match &answer {
            None => { let _ = request.respond(tiny_http::Response::from_string("This isn't SkewPlay's sign-in.").with_status_code(400)); continue; }
            Some(Ok(_)) => "Signed in. You can close this tab and return to SkewPlay.",
            Some(Err(_)) => "Sign-in cancelled. Return to SkewPlay.",
        };
        let _ = request.respond(tiny_http::Response::from_string(words));
        let code = answer.unwrap_or_else(|| Err(String::new()))?;
        if ATTEMPT.load(Ordering::SeqCst) != attempt { return Err(String::new()); }
        exchange(&[("client_id", client), ("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("code_verifier", &verifier)], None)?;
        return Ok(());
    }
    Err("Spotify's sign-in timed out. Try again.".into())
}

fn page(client: &str, verifier: &str, state: &str) -> String {
    let mut url = reqwest::Url::parse(&accounts("/authorize")).expect("a fixed address");
    url.query_pairs_mut().extend_pairs([
        ("client_id", client), ("response_type", "code"), ("redirect_uri", REDIRECT), ("scope", SCOPES), ("state", state),
        ("code_challenge_method", "S256"), ("code_challenge", &URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))),
    ]);
    url.into()
}

/// What the browser brought back: `None` when it isn't the answer to this sign-in.
fn answered(path: &str, state: &str) -> Option<Result<String>> {
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    let fields: HashMap<_, _> = url.query_pairs().into_owned().collect();
    if url.path() != "/login" || fields.get("state").map(String::as_str) != Some(state) { return None; }
    Some(match (fields.get("code"), fields.get("error").map(String::as_str)) {
        (Some(code), _) => Ok(code.clone()),
        (None, Some("access_denied") | None) => Err("Spotify's sign-in was cancelled.".into()),
        (None, Some(why)) => Err(format!("Spotify refused the sign-in ({why}).")),
    })
}

/// Trades a code or the kept token for a new one. `kept` is the refresh token in use, which
/// Spotify replaces only now and then.
fn exchange(fields: &[(&str, &str)], kept: Option<&str>) -> Result<String> {
    let response = super::http()?.post(accounts("/api/token")).form(fields).send().map_err(|_| "Spotify couldn't be reached. Check your connection.".to_string())?;
    let status = response.status();
    let value: serde_json::Value = response.json().unwrap_or_default();
    if !status.is_success() {
        return Err(match value["error"].as_str() {
            // The sign-in was withdrawn, or is older than Spotify allows.
            Some("invalid_grant") => { sign_out(); "Your Spotify sign-in has ended. Sign in again.".into() }
            Some("invalid_client") => "Spotify doesn't know this Client ID. Copy it again from your app's page at Spotify.".into(),
            _ => format!("Spotify's sign-in failed ({}).", status.as_u16()),
        });
    }
    let token = value["access_token"].as_str().ok_or("Spotify's sign-in answer was incomplete.")?.to_owned();
    if let Some(refresh) = value["refresh_token"].as_str().or(if kept.is_none() { Some("") } else { None }) {
        if refresh.is_empty() { return Err("Spotify's sign-in answer was incomplete.".into()); }
        if kept != Some(refresh) { super::set_secret("spotify", refresh)?; }
    }
    *KNOWN.hold() = Some(true);
    let seconds = value["expires_in"].as_u64().unwrap_or(3600).saturating_sub(90).max(30);
    *ACCESS.hold() = Some(Access { token: token.clone(), until: Instant::now() + Duration::from_secs(seconds) });
    Ok(token)
}

/// The token for the Web API. `refused` is one Spotify has just turned down.
pub fn token(refused: Option<&str>) -> Result<String> {
    // One renewal at a time: the others then find the new token.
    static RENEWING: Mutex<()> = Mutex::new(());
    let _one = RENEWING.hold();
    if let Some(access) = ACCESS.hold().as_ref().filter(|a| a.until > Instant::now() && refused != Some(a.token.as_str())) { return Ok(access.token.clone()); }
    let refresh = super::secret("spotify").ok_or("Sign in to Spotify first.")?;
    exchange(&[("client_id", &settings().client), ("grant_type", "refresh_token"), ("refresh_token", &refresh)], Some(&refresh))
}

#[cfg(test)]
pub(super) fn pretend(token: &str) {
    *ACCESS.hold() = Some(Access { token: token.into(), until: Instant::now() + Duration::from_secs(600) });
    *KNOWN.hold() = Some(true);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_answer_to_this_sign_in_counts() {
        assert_eq!(answered("/login?code=abc&state=s", "s"), Some(Ok("abc".into())));
        assert_eq!(answered("/login?code=abc&state=other", "s"), None);
        assert_eq!(answered("/login?code=abc", "s"), None);
        assert_eq!(answered("/favicon.ico", "s"), None);
        assert!(answered("/login?error=access_denied&state=s", "s").unwrap().unwrap_err().contains("cancelled"));
    }
    #[test]
    fn the_page_asks_with_a_hashed_verifier() {
        let url = reqwest::Url::parse(&page("0123456789abcdef0123456789abcdef", "verifier", "s")).unwrap();
        let fields: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(fields["redirect_uri"], REDIRECT);
        assert_eq!(fields["code_challenge"], URL_SAFE_NO_PAD.encode(Sha256::digest(b"verifier")));
        assert!(!url.as_str().contains("=verifier"));
        assert!(plausible(&fields["client_id"]) && !plausible("short") && !plausible(&"g".repeat(32)));
    }
}
