//! Read-only YouTube Music browse integration. This is an unofficial endpoint,
//! separate from the YouTube Data API; see ytmusicapi's get_home implementation.
use crate::hold::Hold;
use crate::model::{HomeFeed, HomeShelf, Keep, Kind, Page, Track};
use serde_json::{json, Value};
use std::collections::HashSet;

fn text(v: &Value) -> String {
    v["simpleText"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| {
            v["runs"]
                .as_array()
                .map(|r| r.iter().filter_map(|v| v["text"].as_str()).collect())
                .unwrap_or_default()
        })
}
fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key).or_else(|| m.values().find_map(|v| find(v, key))),
        Value::Array(a) => a.iter().find_map(|v| find(v, key)),
        _ => None,
    }
}
fn renderers<'a>(v: &'a Value, keys: &[&str], out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(m) => {
            for key in keys {
                if let Some(r) = m.get(*key) {
                    out.push(r);
                    return;
                }
            }
            for child in m.values() {
                renderers(child, keys, out);
            }
        }
        Value::Array(a) => {
            for child in a {
                renderers(child, keys, out);
            }
        }
        _ => (),
    }
}
fn track(v: &Value) -> Option<Track> {
    let title = if !v["title"].is_null() {
        text(&v["title"])
    } else {
        text(&v["flexColumns"][0]["musicResponsiveListItemFlexColumnRenderer"]["text"])
    };
    if title.is_empty() {
        return None;
    }
    // Do not pick navigation endpoints from overflow menus (e.g. artist links).
    let navigation = &v["navigationEndpoint"];
    let video = navigation["watchEndpoint"]["videoId"]
        .as_str()
        .or(v["playlistItemData"]["videoId"].as_str());
    let browse = navigation["browseEndpoint"]["browseId"].as_str();
    let id = if let Some(id) = video {
        id.to_owned()
    } else if let Some(id) =
        browse.filter(|id| id.starts_with("VL") || id.starts_with("MPRE") || id.starts_with("MPLY") || id.starts_with("UC"))
    {
        format!("browse:{id}")
    } else if let Some(id) = find(&v["overlay"], "videoId").and_then(Value::as_str) {
        id.to_owned()
    } else if let Some(id) = navigation["watchPlaylistEndpoint"]["playlistId"].as_str() {
        format!("browse:VL{id}")
    } else {
        return None;
    };
    let column = |i: usize| &v["flexColumns"][i]["musicResponsiveListItemFlexColumnRenderer"]["text"];
    let details = if v["subtitle"].is_null() { vec![column(1), column(2), column(3)] } else { vec![&v["subtitle"]] };
    // Songs keep their artist, album and length apart; a collection keeps its whole line.
    let mut info = if id.starts_with("browse:") { Details { artist: text(details[0]), ..Default::default() } } else { details_of(&details) };
    if let Some(seconds) = seconds_of(&text(&v["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"])) { info.seconds = seconds; }
    let image = find(&v["thumbnailRenderer"], "thumbnails")
        .or_else(|| find(&v["thumbnail"], "thumbnails"))
        .and_then(Value::as_array)
        .and_then(|a| a.last())
        .and_then(|v| v["url"].as_str())
        .unwrap_or("")
        .to_owned();
    Some(Track {
        id,
        title,
        artist: info.artist,
        image,
        album: info.album,
        seconds: info.seconds,
        explicit: explicit(v),
        entry: v["playlistItemData"]["playlistSetVideoId"].as_str().unwrap_or("").to_owned(),
    })
}
/// Whether a song, album or video has the "E" badge.
fn explicit(v: &Value) -> bool {
    ["badges", "subtitleBadges"].iter().flat_map(|k| v[*k].as_array().into_iter().flatten()).any(|b| b["musicInlineBadgeRenderer"]["icon"]["iconType"] == "MUSIC_EXPLICIT_BADGE")
}
#[derive(Default, Debug, PartialEq)]
struct Details { artist: String, album: String, seconds: u32 }
/// "3:47" or "1:02:10" in seconds.
fn seconds_of(text: &str) -> Option<u32> {
    let fields: Vec<_> = text.trim().split(':').collect();
    if !(2..=3).contains(&fields.len()) { return None; }
    fields.iter().try_fold(0u32, |total, f| Some(total.checked_mul(60)? + f.parse::<u32>().ok()?))
}
/// Sorts a song's description ("Daft Punk • Discovery • 3:47", "404M plays") into its parts:
/// links say which part is the album, and play counts and kinds are dropped.
fn details_of(texts: &[&Value]) -> Details {
    let mut found = Details::default();
    for value in texts {
        let mut parts: Vec<(String, bool)> = vec![Default::default()];
        for run in value["runs"].as_array().into_iter().flatten() {
            let words = run["text"].as_str().unwrap_or("");
            if matches!(words.trim(), "•" | "·") { parts.push(Default::default()); continue; }
            let part = parts.last_mut().unwrap();
            part.0.push_str(words);
            part.1 |= find(&run["navigationEndpoint"], "pageType").and_then(Value::as_str) == Some("MUSIC_PAGE_TYPE_ALBUM");
        }
        for (words, album) in parts {
            // A line without links can still hold several parts in one run.
            for words in words.split(" • ").map(str::trim).filter(|w| !w.is_empty()) {
                if album { found.album = words.to_owned(); }
                else if let Some(seconds) = seconds_of(words) { found.seconds = seconds; }
                else if ["song", "video", "single", "album", "ep", "episode"].contains(&words.to_lowercase().as_str())
                    || ["plays", "views", "likes", "play", "view", "audience"].iter().any(|end| words.to_lowercase().ends_with(&format!(" {end}"))) {}
                else if found.artist.is_empty() { found.artist = words.to_owned(); }
            }
        }
    }
    found
}
/// A list's songs or cards, in order.
pub fn parse_tracks(v: &Value) -> Vec<Track> {
    let mut nodes = Vec::new();
    renderers(
        v,
        &["musicTwoRowItemRenderer", "musicResponsiveListItemRenderer"],
        &mut nodes,
    );
    let mut seen = HashSet::new();
    nodes
        .into_iter()
        .filter_map(track)
        .filter(|t| seen.insert(t.id.clone()))
        .collect()
}
/// Where the rest of a long list is: the marker row at its end, or the older field beside it.
fn more_of(list: &Value) -> Option<String> {
    let rows = list["contents"].as_array().or(list["continuationItems"].as_array()).or(list["items"].as_array());
    rows.and_then(|r| r.last()).and_then(|r| r.get("continuationItemRenderer")).and_then(|r| find(r, "token")).and_then(Value::as_str)
        .or_else(|| list["continuations"].as_array()?.iter().find_map(|c| c.pointer("/nextContinuationData/continuation").and_then(Value::as_str)))
        .map(str::to_owned)
}
/// What a page's header offers to keep, and whether the account does.
fn keep_of(id: &str, header: &Value) -> Option<Keep> {
    if let Some(button) = find(header, "subscribeButtonRenderer") {
        return Some(Keep { id: button["channelId"].as_str()?.to_owned(), on: button["subscribed"].as_bool() == Some(true) });
    }
    // An album is saved as the playlist of its songs, which its Play button names.
    let list = id.strip_prefix("VL").or_else(|| header["buttons"].as_array()?.iter().find_map(|b| find(b, "watchPlaylistEndpoint")?["playlistId"].as_str()).filter(|_| id.starts_with("MPRE")))?;
    let toggle = header["buttons"].as_array()?.iter().find_map(|b| b.get("toggleButtonRenderer"))?;
    Some(Keep { id: list.to_owned(), on: toggle["isToggled"].as_bool() == Some(true) })
}
/// The pages of a song's first artist and of its album, from what plays next after it.
pub fn parse_credits(next: &Value) -> (Option<String>, Option<String>) {
    let mut rows = Vec::new();
    renderers(next, &["playlistPanelVideoRenderer"], &mut rows);
    let runs = rows.first().and_then(|r| r["longBylineText"]["runs"].as_array()).map(Vec::as_slice).unwrap_or(&[]);
    let link = |kinds: &[&str]| runs.iter().find_map(|run| {
        let kind = find(&run["navigationEndpoint"], "pageType").and_then(Value::as_str)?;
        kinds.contains(&kind).then(|| run["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str().map(str::to_owned))?
    });
    (link(&["MUSIC_PAGE_TYPE_ARTIST", "MUSIC_PAGE_TYPE_USER_CHANNEL"]), link(&["MUSIC_PAGE_TYPE_ALBUM"]))
}
/// The album of the song called `title` by `artist` (their page), in what a song search found.
fn album_in_search(found: &Value, title: &str, artist: Option<&str>) -> Option<String> {
    let mut rows = Vec::new();
    renderers(found, &["musicResponsiveListItemRenderer"], &mut rows);
    let title = title.to_lowercase();
    rows.iter().find_map(|row| {
        let name = track(row)?.title.to_lowercase();
        if !(name.starts_with(&title) || title.starts_with(&name)) { return None; }
        let mut links = Vec::new();
        renderers(row, &["browseEndpoint"], &mut links);
        let ids: Vec<_> = links.iter().filter_map(|l| l["browseId"].as_str()).collect();
        if artist.is_some_and(|a| !ids.contains(&a)) { return None; }
        ids.iter().find(|id| id.starts_with("MPRE")).map(|id| id.to_string())
    })
}
/// An album, playlist or artist page.
pub fn parse_page(id: &str, v: &Value) -> Page {
    let header = ["musicResponsiveHeaderRenderer", "musicImmersiveHeaderRenderer", "musicVisualHeaderRenderer", "musicDetailHeaderRenderer"].iter().find_map(|k| find(v, k)).unwrap_or(&Value::Null);
    let image = find(&header["thumbnail"], "thumbnails").and_then(Value::as_array).and_then(|a| a.last()).and_then(|t| t["url"].as_str()).unwrap_or("").to_owned();
    let by = text(&header["straplineTextOne"]);
    let album = id.starts_with("MPRE");
    // An album says "Album • 2013" and who made it; other pages lead with what is in them.
    let line: Vec<String> = if album { vec![by.clone(), text(&header["subtitle"]), text(&header["secondSubtitle"])] } else { vec![by.clone(), text(&header["secondSubtitle"])] };
    let line = if id.starts_with("UC") { vec![text(&header["monthlyListenerCount"])] } else { line };
    let mut page = Page {
        title: text(&header["title"]),
        subtitle: line.iter().flat_map(|l| l.split(" • ")).map(str::trim).filter(|p| !p.is_empty() && *p != "Album").collect::<Vec<_>>().join(" · "),
        image,
        own: find(v, "musicEditablePlaylistDetailHeaderRenderer").is_some(),
        ..Default::default()
    };
    page.keep = if page.own { None } else { keep_of(id, header) };
    if let Some(list) = find(v, "musicPlaylistShelfRenderer") {
        page.tracks = parse_tracks(&list["contents"]);
        page.more = more_of(list);
    } else if let Some(list) = find(v, "musicShelfRenderer") {
        page.tracks = parse_tracks(&list["contents"]);
        page.more = more_of(list);
        page.all_songs = find(&list["bottomEndpoint"], "browseId").and_then(Value::as_str).filter(|id| id.starts_with("VL")).map(str::to_owned);
    } else if let Some(grid) = find(v, "gridRenderer") {
        page.tracks = parse_tracks(&grid["items"]);
        page.more = more_of(grid);
    }
    let mut carousels = Vec::new();
    renderers(v, &["musicCarouselShelfRenderer"], &mut carousels);
    page.shelves = carousels.into_iter().flat_map(parse_home_shelf).collect();
    if album {
        // An album's own songs leave out what the page already says.
        for t in &mut page.tracks {
            if t.image.is_empty() { t.image = page.image.clone(); }
            if t.album.is_empty() { t.album = page.title.clone(); }
            if t.artist.is_empty() { t.artist = by.clone(); }
        }
    }
    page
}
/// The next part of a list, from the answer to its `more` request.
pub fn parse_more(v: &Value) -> Page {
    let list = ["appendContinuationItemsAction", "musicShelfContinuation", "musicPlaylistShelfContinuation", "gridContinuation"].iter().find_map(|k| find(v, k)).unwrap_or(&Value::Null);
    Page { tracks: parse_tracks(list), more: more_of(list), ..Default::default() }
}
/// The songs of a radio: an endless mix that starts from one song.
pub fn parse_radio(v: &Value) -> Vec<Track> {
    let mut rows = Vec::new();
    renderers(v, &["playlistPanelVideoRenderer"], &mut rows);
    let mut seen = HashSet::new();
    rows.into_iter().filter_map(|r| {
        let info = details_of(&[&r["longBylineText"]]);
        Some(Track {
            id: r["videoId"].as_str()?.to_owned(),
            title: text(&r["title"]),
            image: find(&r["thumbnail"], "thumbnails").and_then(Value::as_array).and_then(|a| a.last()).and_then(|t| t["url"].as_str()).unwrap_or("").to_owned(),
            seconds: seconds_of(&text(&r["lengthText"])).unwrap_or(0),
            artist: info.artist,
            album: info.album,
            explicit: explicit(r),
            ..Default::default()
        })
    }).filter(|t| !t.title.is_empty() && seen.insert(t.id.clone())).collect()
}
fn home_continuation(value:&Value)->Option<String>{
    let section=value.pointer("/continuationContents/sectionListContinuation").or_else(||find(value,"sectionListRenderer"))?;
    section["continuations"].as_array()?.iter().find_map(|v|v.pointer("/nextContinuationData/continuation").and_then(Value::as_str).map(str::to_owned))
}
pub fn parse_home(v: &Value) -> Vec<HomeShelf> {
    let mut nodes = Vec::new();
    renderers(
        v,
        &[
            "musicCarouselShelfRenderer",
            "musicShelfRenderer",
            "musicImmersiveCarouselShelfRenderer",
        ],
        &mut nodes,
    );
    nodes
        .into_iter()
        .filter_map(parse_home_shelf)
        .collect()
}
fn parse_home_shelf(s: &Value) -> Option<HomeShelf> {
            let title = if !s["title"].is_null() {
                text(&s["title"])
            } else {
                text(&s["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"])
            };
            let tracks = parse_tracks(&s["contents"]);
            if tracks.is_empty() {
                None
            } else {
                Some(HomeShelf { title, tracks })
            }
}
/// Why a Music request or Home load produced no result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The session is missing, signed out or rejected (401/403, logged-out
    /// response, account check not confirmed). Data shown for it must go.
    SignedOut,
    /// Network, timeout, server or parsing trouble. What is shown stays.
    Transient,
    /// The saved Music session changed while this load ran; drop the result.
    Superseded,
}
#[derive(Debug, Clone, PartialEq)]
pub struct MusicError {
    pub failure: Failure,
    pub message: String,
}
impl MusicError {
    pub fn signed_out(message: impl Into<String>) -> Self {
        Self { failure: Failure::SignedOut, message: message.into() }
    }
    pub fn transient(message: impl Into<String>) -> Self {
        Self { failure: Failure::Transient, message: message.into() }
    }
    fn superseded() -> Self {
        Self { failure: Failure::Superseded, message: "The Music account changed while Home was loading.".into() }
    }
}
impl std::fmt::Display for MusicError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl From<String> for MusicError {
    fn from(message: String) -> Self {
        Self::transient(message)
    }
}
impl From<&str> for MusicError {
    fn from(message: &str) -> Self {
        Self::transient(message)
    }
}
#[derive(Clone, Copy, Debug)]
enum HomePage<'a> {
    Account,
    First,
    Continuation(&'a str),
}
/// Home loading logic, independent of the network and the saved session so it
/// can be tested. `fetch` must use one session snapshot for every page;
/// `still_current` reports whether that snapshot is still the saved session.
fn load_home(
    fetch: &(dyn Fn(HomePage) -> Result<Value, MusicError> + Sync),
    still_current: &dyn Fn() -> bool,
    partial: &mut dyn FnMut(&HomeFeed),
) -> Result<HomeFeed, MusicError> {
    let (account, first) = std::thread::scope(|scope| {
        let account = scope.spawn(|| {
            let _t = crate::trace::span("home.account_menu", "");
            fetch(HomePage::Account)
        });
        let first = {
            let _t = crate::trace::span("home.page1", "");
            fetch(HomePage::First)
        };
        (account.join().unwrap_or_else(|_| Err(MusicError::transient("The Music account check failed."))), first)
    });
    let profile = account.and_then(|v| parse_profile(&v).map_err(MusicError::signed_out));
    let (profile, mut value) = match (profile, first) {
        (Ok(profile), Ok(value)) => (profile, value),
        // A definite sign-out outranks a concurrent network error.
        (Err(e), _) | (_, Err(e)) if e.failure == Failure::SignedOut => return Err(e),
        (Err(e), _) | (_, Err(e)) => return Err(e),
    };
    if !still_current() {
        return Err(MusicError::superseded());
    }
    let mut shelves = parse_home(&value);
    if !shelves.is_empty() && shelves.len() < 18 && home_continuation(&value).is_some() {
        crate::trace::log("home.first_shelves", shelves.len());
        partial(&HomeFeed { profile: profile.clone(), shelves: shelves.clone(), guest: false });
    }
    let mut seen = HashSet::new();
    let mut failed = None;
    // Home arrives in small batches. Only follow section-level continuations,
    // never the independent continuation belonging to a single carousel.
    for page in 2..7 {
        let Some(token) = home_continuation(&value) else { break };
        if !seen.insert(token.clone()) {
            break;
        }
        let _t = crate::trace::span("home.continuation", format_args!("page {page}"));
        match fetch(HomePage::Continuation(&token)) {
            Ok(next) => value = next,
            Err(e) if e.failure == Failure::SignedOut => return Err(e),
            // Keep the pages that already loaded instead of failing Home.
            Err(e) => {
                crate::trace::log("home.continuation", format_args!("page {page} failed; keeping {} shelves", shelves.len()));
                failed = Some(e);
                break;
            }
        }
        shelves.extend(parse_home(&value));
        if shelves.len() >= 18 {
            break;
        }
    }
    if !still_current() {
        return Err(MusicError::superseded());
    }
    if shelves.is_empty() {
        Err(failed.unwrap_or_else(|| MusicError::transient("YouTube Music returned no playable home shelves for this account. Try refreshing or switching accounts.")))
    } else {
        Ok(HomeFeed { profile, shelves, guest: false })
    }
}
#[cfg(feature = "desktop")]
mod session {
    use super::*;
    #[derive(Clone, serde::Serialize, serde::Deserialize)]
    pub(super) struct Browser {
        pub cookie: String,
        pub auth_user: String,
        pub page_id: String,
    }
    fn entry(name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new("NIGTUBE-Rust", name).map_err(|e| e.to_string())
    }
    pub(super) fn parse(raw: &str) -> Result<Browser, String> {
        let mut headers = std::collections::HashMap::new();
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) {
            for (key, v) in map {
                if let Some(v) = v.as_str() {
                    headers.insert(key.to_ascii_lowercase(), v.to_owned());
                }
            }
        } else if raw.trim_start().starts_with("curl ") {
            // Parse the browser's copied command as data. Never run a shell.
            let args = shlex::split(raw)
                .ok_or("Could not read the copied request. Use Copy as cURL (bash).")?;
            let source = args
                .iter()
                .skip(1)
                .filter_map(|s| url::Url::parse(s).ok())
                .find(|u| u.scheme() == "https" || u.scheme() == "http")
                .ok_or("The copied request has no Music URL.")?;
            if source.scheme() != "https" || source.host_str() != Some("music.youtube.com") {
                return Err("Copy a request from music.youtube.com only.".into());
            }
            for pair in args.windows(2) {
                if pair[0] == "-b" || pair[0] == "--cookie" {
                    headers.insert("cookie".into(), pair[1].clone());
                } else if pair[0] == "-H" || pair[0] == "--header" {
                    if let Some((k, v)) = pair[1].split_once(':') {
                        headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
                    }
                }
            }
        } else {
            for line in raw.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
                }
            }
        }
        let cookie = headers.remove("cookie").ok_or(
            "Paste request headers copied from music.youtube.com, including the Cookie header.",
        )?;
        if !cookie.is_ascii() || cookie.len() > 30000 || cookie.contains(['\r', '\n']) {
            return Err("The browser Cookie header is invalid or too long.".into());
        }
        let has_id = cookie
            .split(';')
            .filter_map(|p| p.trim().split_once('='))
            .any(|(name, v)| (name == "SAPISID" || name == "__Secure-3PAPISID") && !v.is_empty());
        if !has_id {
            return Err("These headers do not contain a signed-in YouTube Music session. Sign in to music.youtube.com first.".into());
        }
        let auth_user = headers
            .remove("x-goog-authuser")
            .unwrap_or_else(|| "0".into());
        if auth_user.len() > 3 || !auth_user.bytes().all(|c| c.is_ascii_digit()) {
            return Err("Invalid account index.".into());
        }
        let page_id = headers.remove("x-goog-pageid").unwrap_or_default();
        if page_id.len() > 64 || !page_id.bytes().all(|c| c.is_ascii_digit()) {
            return Err("Invalid channel profile ID.".into());
        }
        Ok(Browser {
            cookie,
            auth_user,
            page_id,
        })
    }
    fn metadata() -> Option<Value> {
        serde_json::from_str(&entry("music-browser-session").ok()?.get_password().ok()?).ok()
    }
    fn erase(meta: &Value) {
        if let (Some(id), Some(count)) = (meta["id"].as_str(), meta["chunks"].as_u64()) {
            for i in 0..count.min(100) {
                if let Ok(e) = entry(&format!("music-browser-{id}-{i}")) {
                    let _ = e.delete_credential();
                }
            }
        }
    }
    /// Credential Manager reads are cached in memory (never on disk) so each
    /// Music request does not re-read every credential chunk.
    pub(super) type Loaded = Option<(Browser, String)>;
    fn cache() -> &'static std::sync::Mutex<Option<Loaded>> {
        static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<Loaded>>> = std::sync::OnceLock::new();
        CACHE.get_or_init(Default::default)
    }
    fn loaded() -> Loaded {
        let mut cache = cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(value) = cache.as_ref() {
            return value.clone();
        }
        let _t = crate::trace::span("music.session_load", "credential manager");
        match load_uncached() {
            Ok(value) => {
                *cache = Some(value.clone());
                value
            }
            // A Credential Manager error is not "no session": do not memoize it.
            Err(()) => None,
        }
    }
    pub(super) fn load() -> Option<Browser> {
        loaded().map(|(browser, _)| browser)
    }
    /// The saved session and its non-secret identifier (its save timestamp),
    /// read together so a
    /// Home load uses one consistent account from start to finish.
    pub(super) fn snapshot() -> Loaded {
        loaded()
    }
    /// `Ok` is a definite answer (including "not found"); `Err` is a read error.
    fn read_password(name: &str) -> Result<Option<String>, ()> {
        match entry(name).map_err(|_| ())?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(()),
        }
    }
    fn load_uncached() -> Result<Loaded, ()> {
        let Some(meta) = read_password("music-browser-session")?.and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return Ok(None) };
        let (Some(id), Some(count)) = (meta["id"].as_str(), meta["chunks"].as_u64()) else { return Ok(None) };
        let mut data = String::new();
        for i in 0..count.min(100) {
            match read_password(&format!("music-browser-{id}-{i}"))? {
                Some(part) => data.push_str(&part),
                None => return Ok(None),
            }
        }
        Ok(serde_json::from_str(&data).ok().map(|b| (b, id.to_owned())))
    }
    pub(super) fn save(value: &Browser) -> Result<(), String> {
        let data = serde_json::to_string(value).map_err(|_| "Could not encode the session.")?;
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .to_string();
        let parts: Vec<_> = data.as_bytes().chunks(900).collect();
        let new = json!({"id":id,"chunks":parts.len()});
        for (i, part) in parts.iter().enumerate() {
            if entry(&format!("music-browser-{id}-{i}"))?
                .set_password(std::str::from_utf8(part).map_err(|_| "Invalid session text")?)
                .is_err()
            {
                erase(&new);
                return Err("Windows Credential Manager could not save this session.".into());
            }
        }
        let old = metadata();
        if entry("music-browser-session")?
            .set_password(&new.to_string())
            .is_err()
        {
            erase(&new);
            return Err("Could not save the browser connection.".into());
        }
        if let Some(old) = old {
            erase(&old);
        }
        *cache().lock().unwrap_or_else(|e| e.into_inner()) = Some(Some((value.clone(), id)));
        Ok(())
    }
    pub(super) fn clear() {
        *cache().lock().unwrap_or_else(|e| e.into_inner()) = Some(None);
        if let Some(old) = metadata() {
            erase(&old);
        }
        if let Ok(e) = entry("music-browser-session") {
            let _ = e.delete_credential();
        }
    }
    pub(super) fn authorization(s: &Browser) -> Result<String, String> {
        use sha1::{Digest, Sha1};
        let id = s
            .cookie
            .split(';')
            .filter_map(|p| p.trim().split_once('='))
            .find(|(name, _)| *name == "SAPISID")
            .or_else(|| {
                s.cookie
                    .split(';')
                    .filter_map(|p| p.trim().split_once('='))
                    .find(|(name, _)| *name == "__Secure-3PAPISID")
            })
            .map(|(_, v)| v)
            .ok_or("Missing Music session identity")?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let digest = Sha1::digest(format!("{now} {id} https://music.youtube.com").as_bytes());
        Ok(format!("SAPISIDHASH {now}_{digest:x}"))
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn accepts_copied_curl_as_data_and_rejects_other_hosts() {
            let value=parse("curl -X POST 'https://music.youtube.com/youtubei/v1/next' -b 'SAPISID=fake$(no-execution); other=value' -H 'x-goog-authuser: 1' --data-raw '{}'").unwrap();
            assert_eq!(value.auth_user, "1");
            assert!(value.cookie.contains("$(no-execution)"));
            assert!(parse("curl 'https://example.com/' -b 'SAPISID=fake'").is_err());
        }
        #[test]
        fn validates_only_expected_session_fields() {
            let s = parse(
                "cookie: SAPISID=fake; other=value\nx-goog-authuser: 1\nauthorization: ignored",
            )
            .unwrap();
            assert_eq!(s.auth_user, "1");
            assert_eq!(s.cookie, "SAPISID=fake; other=value");
            assert!(parse("cookie: other=value").is_err());
            assert!(parse("cookie: SAPISID=fake\nx-goog-authuser: invalid").is_err());
        }
    }
}
#[cfg(feature = "desktop")]
pub fn has_browser_session() -> bool {
    session::load().is_some()
}
/// The saved session's Cookie header, for the stream resolver when YouTube
/// refuses an anonymous lookup. Never logged or written anywhere by this call.
#[cfg(feature = "desktop")]
pub fn session_cookie_header() -> Option<String> {
    session::load().map(|browser| browser.cookie)
}
#[cfg(feature = "desktop")]
pub fn clear_browser_session() {
    session::clear();
    home_cache::clear();
}
#[cfg(feature = "desktop")]
pub fn connect_browser(raw: &str) -> Result<(), String> {
    let session = session::parse(raw)?;
    profile_with(Some(&session))?;
    let response = request_with("browse", json!({"browseId":"FEmusic_home"}), Some(&session))?;
    if parse_home(&response).is_empty() {
        return Err("This session returned no Music Home shelves. Keep your current connection and try headers from a fresh Music Home request.".into());
    }
    session::save(&session)
}
/// The page configuration (client version, API key, context) rarely changes;
/// a 400 response still invalidates it immediately.
#[cfg(feature = "desktop")]
const CONFIG_TTL: std::time::Duration = std::time::Duration::from_secs(6 * 3600);
/// One keep-alive client for every music.youtube.com request: connection and
/// TLS session reuse instead of a new handshake (and runtime thread) per call.
/// Redirects stay disabled so session headers never leave music.youtube.com.
#[cfg(feature = "desktop")]
fn music_http() -> Result<&'static reqwest::blocking::Client, String> {
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .timeout(std::time::Duration::from_secs(25))
        .connect_timeout(std::time::Duration::from_secs(8))
        .pool_idle_timeout(std::time::Duration::from_secs(120))
        .tcp_keepalive(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(CLIENT.get_or_init(|| client))
}
#[cfg(feature = "desktop")]
fn request(browse_id: &str) -> Result<Value, String> {
    request_with("browse", json!({"browseId":browse_id}), None)
}
#[cfg(feature = "desktop")]
fn request_with(
    route: &str,
    body: Value,
    override_session: Option<&session::Browser>,
) -> Result<Value, String> {
    request_checked(route, body, override_session).map_err(|e| e.message)
}
/// Like `request_with`, but tells a signed-out/rejected session apart from
/// transient trouble so callers keep good data on a network hiccup. Without a
/// saved session the request is made as a guest: search, albums, public
/// playlists and radio need no account.
#[cfg(feature = "desktop")]
fn request_checked(
    route: &str,
    mut body: Value,
    override_session: Option<&session::Browser>,
) -> Result<Value, MusicError> {
    let saved = if override_session.is_some() { None } else { session::load() };
    let Some(browser) = override_session.or(saved.as_ref()) else { return guest(route, body) };
    let browser = Some(browser);
    let _t = crate::trace::span("music.request", route);
    let http = music_http()?;
    let timeout = std::time::Duration::from_secs(if route == "music/get_search_suggestions" { 5 } else { 25 });
    static CLIENT_CONFIG:std::sync::OnceLock<std::sync::Mutex<Option<(std::time::Instant,String,Value)>>>=std::sync::OnceLock::new();
    // Only one thread downloads the Music page configuration at a time; parallel
    // Home requests wait for it instead of each fetching the page.
    static CONFIG_FETCH: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let config_cache=CLIENT_CONFIG.get_or_init(||std::sync::Mutex::new(None));
    let identity=if let Some(s)=browser {use sha2::Digest;format!("{:x}",sha2::Sha256::digest(format!("{}|{}|{}",s.auth_user,s.page_id,s.cookie)))}else{"oauth".into()};
    let lookup=||config_cache.hold().as_ref().filter(|(t,k,_)|k==&identity&&t.elapsed()<CONFIG_TTL).map(|(_,_,v)|v.clone());
    let cached=lookup();
    let _fetching=if cached.is_none(){Some(CONFIG_FETCH.lock().unwrap_or_else(|e|e.into_inner()))}else{None};
    let config=if let Some(value)=cached.or_else(lookup){value}else{
    let _t = crate::trace::span("music.config_page", "music.youtube.com ytcfg");
    let mut page_request=http.get("https://music.youtube.com/").timeout(timeout);
    if let Some(s)=browser {page_request=page_request.header("Cookie",&s.cookie).header("X-Goog-AuthUser",&s.auth_user);}
    let page = page_request
        .send()
        .map_err(|e| e.to_string())?
        .text()
        .map_err(|e| e.to_string())?;
    let value = page
        .split("ytcfg.set(")
        .skip(1)
        .find_map(|tail| {
            serde_json::Deserializer::from_str(tail)
                .into_iter::<Value>()
                .next()
                .and_then(Result::ok)
                .filter(|v| {
                    v.get("INNERTUBE_CLIENT_VERSION").is_some()
                        || v.pointer("/INNERTUBE_CONTEXT/client/clientVersion")
                            .is_some()
                })
        })
        .ok_or("YouTube Music client configuration is unavailable. Try refreshing Home.")?;
        *config_cache.hold()=Some((std::time::Instant::now(),identity,value.clone()));value
    };
    drop(_fetching);
    let version = config["INNERTUBE_CLIENT_VERSION"]
        .as_str()
        .or(config["INNERTUBE_CONTEXT"]["client"]["clientVersion"].as_str())
        .ok_or("YouTube Music did not return a client version.")?;
    body["context"] = config.get("INNERTUBE_CONTEXT").filter(|v|v.is_object()).cloned().unwrap_or_else(||json!({"client":{"clientName":"WEB_REMIX","clientVersion":version},"user":{}}));
    body["context"]["client"]["clientName"]=json!("WEB_REMIX");
    body["context"]["client"]["clientVersion"]=json!(version);
    if body["context"]["user"].is_null(){body["context"]["user"]=json!({});}
    let endpoint = format!("https://music.youtube.com/youtubei/v1/{route}");
    let mut req = http
        .post(&endpoint)
        .timeout(timeout)
        .query(&[("alt", "json")])
        .header("Origin", "https://music.youtube.com");
    if let Some(s) = browser {
        req = req
            .header("Cookie", &s.cookie)
            .header("Authorization", session::authorization(s).map_err(MusicError::signed_out)?)
            .header("X-Goog-AuthUser", &s.auth_user);
        if !s.page_id.is_empty() {
            body["context"]["user"]["onBehalfOfUser"] = json!(&s.page_id);
            req=req.header("X-Goog-PageId",&s.page_id);
        }
        if let Some(key) = config["INNERTUBE_API_KEY"].as_str() {
            req = req.query(&[("key", key)]);
        }
    }
    if let Some(visitor) = config["VISITOR_DATA"].as_str().or(config["INNERTUBE_CONTEXT"]["client"]["visitorData"].as_str()) {
        req = req.header("X-Goog-Visitor-Id", visitor);
    }
    let response = req.json(&body).send().map_err(|_| {
        "Could not reach YouTube Music. Check your connection and retry.".to_string()
    })?;
    let status = response.status();
    if !status.is_success() {
        if matches!(status.as_u16(),400|401|403){*config_cache.lock().unwrap_or_else(|e|e.into_inner())=None;}
        let code = status.as_u16();
        return Err(if matches!(code, 401 | 403) {
            MusicError::signed_out(format!("YouTube Music rejected the browser session (HTTP {code}). Reconnect with a fresh signed-in session."))
        } else {
            MusicError::transient(format!("YouTube Music did not answer this request (HTTP {code}). Try again shortly."))
        });
    }
    let value: Value = response
        .json()
        .map_err(|_| "YouTube Music returned an unreadable response.")?;
    if value
        .pointer("/responseContext/mainAppWebResponseContext/loggedOut")
        .and_then(Value::as_bool)
        == Some(true)
    {
        return Err(MusicError::signed_out("YouTube Music did not recognise this account session. Reconnect your Music browser session; public recommendations have not been substituted."));
    }
    Ok(value)
}
/// A request without any account, for what YouTube Music shows everyone.
#[cfg(feature = "desktop")]
fn guest(route: &str, mut body: Value) -> Result<Value, MusicError> {
    let _t = crate::trace::span("music.guest", route);
    // The web client's version is its release date; it is accepted for months either side.
    body["context"] = json!({"client":{"clientName":"WEB_REMIX","clientVersion":"1.20261201.01.00","hl":"en"},"user":{}});
    let response = music_http()?.post(format!("https://music.youtube.com/youtubei/v1/{route}")).query(&[("alt", "json")])
        .header("Origin", "https://music.youtube.com").json(&body).send()
        .map_err(|_| "Could not reach YouTube Music. Check your connection and retry.".to_string())?;
    let status = response.status();
    if !status.is_success() { return Err(MusicError::transient(format!("YouTube Music did not answer this request (HTTP {}). Try again shortly.", status.as_u16()))); }
    response.json().map_err(|_| "YouTube Music returned an unreadable response.".into())
}
/// A request that needs no account, made with it when there is one (for its own language and
/// private playlists) and as a guest when the saved session has stopped working.
#[cfg(feature = "desktop")]
fn open_request(route: &str, body: Value) -> Result<Value, String> {
    match request_checked(route, body.clone(), None) {
        Err(e) if e.failure == Failure::SignedOut => guest(route, body),
        result => result,
    }.map_err(|e| e.message)
}
/// The lyrics YouTube Music shows for a song (plain text, no timing), when it has any.
/// Returns `Ok(None)` when the song has no lyrics tab.
#[cfg(feature = "desktop")]
#[cfg(test)]
pub fn lyrics(video_id: &str) -> Result<Option<String>, String> {
    let next = open_request("next", json!({"videoId": video_id, "isAudioOnly": true}))?;
    let Some(browse) = lyrics_browse_id(&next) else { return Ok(None) };
    Ok(lyrics_text(&open_request("browse", json!({"browseId": browse}))?))
}
/// The lines YouTube Music shows along with this very video, timed, and else its words alone.
/// Only its phone app gets the timings, so the page is asked for the way that app does.
#[cfg(feature = "desktop")]
pub fn timed_lyrics(video_id: &str) -> (Vec<crate::lyrics::Line>, Option<String>) {
    let Ok(next) = open_request("next", json!({"videoId": video_id, "isAudioOnly": true})) else { return Default::default() };
    let Some(browse) = lyrics_browse_id(&next) else { return Default::default() };
    let phone = || -> Option<Value> {
        let body = json!({"browseId": browse, "context": {"client": {"clientName": "ANDROID_MUSIC", "clientVersion": "7.21.50", "hl": "en"}, "user": {}}});
        let answer = music_http().ok()?.post("https://music.youtube.com/youtubei/v1/browse").query(&[("alt", "json")]).header("Origin", "https://music.youtube.com").json(&body).send().ok()?;
        answer.status().is_success().then(|| answer.json().ok())?
    };
    let lines = phone().map(|page| crate::timing::cues(&page)).unwrap_or_default();
    if lines.iter().filter(|l| !l.text.is_empty()).count() > 1 { return (lines, None); }
    (Vec::new(), open_request("browse", json!({"browseId": browse})).ok().and_then(|page| lyrics_text(&page)))
}

/// The browse id of the "Lyrics" tab in a `next` response (it starts with MPLYt).
pub fn lyrics_browse_id(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            if let Some(id) = map.get("browseId").and_then(Value::as_str).filter(|id| id.starts_with("MPLYt")) { return Some(id.to_string()); }
            map.values().find_map(lyrics_browse_id)
        }
        Value::Array(items) => items.iter().find_map(lyrics_browse_id),
        _ => None,
    }
}

/// The words in a lyrics page (its description shelf).
pub fn lyrics_text(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            if let Some(shelf) = map.get("musicDescriptionShelfRenderer") {
                let text: String = shelf["description"]["runs"].as_array()?.iter().filter_map(|r| r["text"].as_str()).collect();
                return Some(text).filter(|t| !t.trim().is_empty());
            }
            map.values().find_map(lyrics_text)
        }
        Value::Array(items) => items.iter().find_map(lyrics_text),
        _ => None,
    }
}

#[cfg(test)]
mod lyrics_tab_tests {
    #[test]
    fn finds_the_lyrics_tab_and_its_words() {
        let next = serde_json::json!({"contents":{"tabs":[{"tabRenderer":{"endpoint":{"browseEndpoint":{"browseId":"MPTRt_x"}}}},{"tabRenderer":{"endpoint":{"browseEndpoint":{"browseId":"MPLYt_abc"}}}}]}});
        assert_eq!(super::lyrics_browse_id(&next).as_deref(), Some("MPLYt_abc"));
        let page = serde_json::json!({"contents":{"sectionListRenderer":{"contents":[{"musicDescriptionShelfRenderer":{"description":{"runs":[{"text":"Line one\nLine two"}]},"footer":{"runs":[{"text":"Source: X"}]}}}]}}});
        assert_eq!(super::lyrics_text(&page).as_deref(), Some("Line one\nLine two"));
    }
}
/// What YouTube Music offers while someone types: words to search for, and songs, albums and
/// artists to go to at once.
pub fn parse_suggestions(value: &Value) -> (Vec<String>, Vec<Track>) {
    let mut found = Vec::new();
    renderers(value, &["searchSuggestionRenderer", "historySuggestionRenderer"], &mut found);
    let mut seen = HashSet::new();
    let words = found.into_iter().filter_map(|v| {
        let query = v.pointer("/navigationEndpoint/searchEndpoint/query").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| text(&v["suggestion"]));
        let query = query.trim().to_owned();
        (!query.is_empty() && seen.insert(query.to_lowercase())).then_some(query)
    }).take(8).collect();
    (words, parse_tracks(value))
}
#[cfg(feature="desktop")]
pub fn suggestions(query: &str) -> Result<(Vec<String>, Vec<Track>), String> {
    if query.trim().chars().count() < 2 { return Ok(Default::default()); }
    open_request("music/get_search_suggestions", json!({"input": query.trim()})).map(|v| parse_suggestions(&v))
}
#[cfg(test)]mod suggestion_tests{use super::*;
 #[test]
 fn suggestions_hold_songs_and_artists_to_go_to() {
  let value=json!({"contents":[{"searchSuggestionsSectionRenderer":{"contents":[{"searchSuggestionRenderer":{"suggestion":{"runs":[{"text":"halo"}]}}}]}},{"searchSuggestionsSectionRenderer":{"contents":[
   {"musicResponsiveListItemRenderer":{"navigationEndpoint":{"browseEndpoint":{"browseId":"UCb"}},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Beyoncé"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Artist"}]}}}]}},
   {"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":"h"},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Halo"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Song"},{"text":" • "},{"text":"Beyoncé"}]}}}]}}]}}]});
  let(words,things)=parse_suggestions(&value);
  assert_eq!((words,things.iter().map(|t|(t.id.as_str(),t.artist.as_str())).collect::<Vec<_>>()),(vec!["halo".to_owned()],vec![("browse:UCb","Artist"),("h","Beyoncé")]));
 }
 #[test]
 fn the_card_says_what_is_meant() {
  let song=json!({"contents":[{"itemSectionRenderer":{"contents":[{"didYouMeanRenderer":{"correctedQuery":{"runs":[{"text":"halo"},{"text":" beyonce"}]}}}]}},{"musicCardShelfRenderer":{"title":{"runs":[{"text":"Halo","navigationEndpoint":{"watchEndpoint":{"videoId":"h"}}}]},"subtitle":{"runs":[{"text":"Song"},{"text":" • "},{"text":"Beyoncé"},{"text":" • "},{"text":"4:22"}]},"thumbnail":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"s"},{"url":"l"}]}}}}}]});
  let(card,meant)=parse_best(&song);let card=card.unwrap();
  assert_eq!((card.id.as_str(),card.artist.as_str(),card.seconds,card.image.as_str(),meant.as_deref()),("h","Beyoncé",262,"l",Some("halo beyonce")));
  let artist=json!({"musicCardShelfRenderer":{"title":{"runs":[{"text":"Beyoncé","navigationEndpoint":{"browseEndpoint":{"browseId":"UCb"}}}]},"subtitle":{"runs":[{"text":"Artist"},{"text":" • "},{"text":"60M monthly audience"}]}}});
  assert_eq!(parse_best(&artist).0.unwrap().id,"browse:UCb");
  assert!(parse_best(&json!({"contents":[]})).0.is_none());
 }
 #[test]fn parses_runs_endpoints_history_and_deduplicates(){let value=json!({"contents":[{"searchSuggestionRenderer":{"suggestion":{"runs":[{"text":"shape"},{"text":" of you"}]}}},{"historySuggestionRenderer":{"navigationEndpoint":{"searchEndpoint":{"query":"Shape of You"}}}},{"searchSuggestionRenderer":{"navigationEndpoint":{"searchEndpoint":{"query":"shape of you remix"}}}},{"searchSuggestionRenderer":{"suggestion":{"runs":[]}}}]});assert_eq!(parse_suggestions(&value).0,vec!["shape of you","shape of you remix"]);}
 #[test]#[ignore="uses the connected music account"]fn live_suggestions(){let result=suggestions("shape of").expect("suggestion request");assert!(!result.0.is_empty());println!("Loaded {} music suggestions",result.0.len());}
}
/// What a search over everything says is meant: the card at its head, and another spelling.
pub fn parse_best(v: &Value) -> (Option<Track>, Option<String>) {
    let meant = ["didYouMeanRenderer", "showingResultsForRenderer"].iter().find_map(|k| find(v, k)).map(|r| text(&r["correctedQuery"])).filter(|t| !t.trim().is_empty());
    let card = find(v, "musicCardShelfRenderer").and_then(|card| {
        // Where the card leads: its title says so, or a touch on it.
        let run = &card["title"]["runs"][0]["navigationEndpoint"];
        let to = if run["watchEndpoint"].is_object() || run["browseEndpoint"].is_object() { run } else { &card["onTap"] };
        let id = match (to["watchEndpoint"]["videoId"].as_str(), to["browseEndpoint"]["browseId"].as_str()) {
            (Some(video), _) => video.to_owned(),
            (_, Some(page)) if ["VL", "MPRE", "UC"].iter().any(|s| page.starts_with(s)) => format!("browse:{page}"),
            _ => return None,
        };
        let title = text(&card["title"]);
        if title.is_empty() { return None; }
        let info = if id.starts_with("browse:") { Details { artist: text(&card["subtitle"]), ..Default::default() } } else { details_of(&[&card["subtitle"]]) };
        let image = find(&card["thumbnail"], "thumbnails").and_then(Value::as_array).and_then(|a| a.last()).and_then(|t| t["url"].as_str()).unwrap_or("").to_owned();
        Some(Track { id, title, image, artist: info.artist, album: info.album, seconds: info.seconds, explicit: ["badges", "subtitleBadges"].iter().any(|k| card[*k].to_string().contains("MUSIC_EXPLICIT_BADGE")), ..Default::default() })
    });
    (card, meant)
}
#[cfg(feature = "desktop")]
pub fn search_all(query: &str) -> Result<(Option<Track>, Option<String>), String> { open_request("search", json!({"query": query})).map(|v| parse_best(&v)) }
#[cfg(feature = "desktop")]
pub fn search(query: &str, kind: Kind) -> Result<Page, String> {
    let find_in = |params: &str| open_request("search", json!({"query": query, "params": params})).map(|v| {
        let list = find(&v, "musicShelfRenderer").unwrap_or(&Value::Null);
        Page { tracks: parse_tracks(list), more: more_of(list), ..Default::default() }
    });
    // The filter for each kind, as YouTube Music's own search tabs send it.
    match kind {
        Kind::Songs => find_in("EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"),
        Kind::Albums => find_in("EgWKAQIYAWoKEAkQBRAKEAMQBA%3D%3D"),
        Kind::Artists => find_in("EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D"),
        Kind::Playlists => {
            // YouTube Music's own playlists first, then other people's.
            let (featured, community) = std::thread::scope(|s| {
                let featured = s.spawn(|| find_in("EgeKAQQoADgBagoQCRAFEAoQAxAE"));
                let community = find_in("EgeKAQQoAEABagoQCRAFEAoQAxAE");
                (featured.join().unwrap_or_else(|_| Err("Search failed".into())), community)
            });
            let mut page = community?;
            if let Ok(featured) = featured {
                let known: HashSet<_> = featured.tracks.iter().map(|t| t.id.clone()).collect();
                page.tracks.retain(|t| !known.contains(&t.id));
                page.tracks.splice(0..0, featured.tracks);
            }
            Ok(page)
        }
    }
}
/// The next part of a search (`searching`) or of an album, playlist or artist page.
#[cfg(feature = "desktop")]
pub fn more(token: &str, searching: bool) -> Result<Page, String> {
    if crate::spotify::is(token) { return crate::spotify::web::more(token); }
    open_request(if searching { "search" } else { "browse" }, json!({"continuation": token})).map(|v| parse_more(&v))
}
#[cfg(feature = "desktop")]
pub fn playlists() -> Result<Page, String> {
    let mut page = request("FEmusic_liked_playlists").map(|v| parse_page("", &v))?;
    page.tracks.retain(Track::is_collection);
    Ok(page)
}
/// Songs like this one, starting with it.
#[cfg(feature = "desktop")]
pub fn radio(video_id: &str) -> Result<Vec<Track>, String> {
    open_request("next", json!({"videoId": video_id, "playlistId": format!("RDAMVM{video_id}"), "isAudioOnly": true, "enablePersistentPlaylistPanel": true})).map(|v| parse_radio(&v))
}
/// Whether the account likes a song.
#[cfg(feature = "desktop")]
pub fn liked(video_id: &str) -> Result<bool, String> {
    if crate::spotify::is(video_id) { return crate::spotify::web::kept(video_id); }
    let next = request_with("next", json!({"videoId": video_id, "isAudioOnly": true}), None)?;
    Ok(find(&next, "likeStatus").and_then(Value::as_str) == Some("LIKE"))
}
#[cfg(feature = "desktop")]
pub fn like(video_id: &str, on: bool) -> Result<(), String> {
    if crate::spotify::is(video_id) { return crate::spotify::web::keep(video_id, on); }
    request_with(if on { "like/like" } else { "like/removelike" }, json!({"target": {"videoId": video_id}}), None).map(|_| ())
}
/// Makes a private playlist with these songs and returns its id.
#[cfg(feature = "desktop")]
pub fn create_playlist(title: &str, songs: &[String]) -> Result<String, String> {
    if songs.first().is_some_and(|s| crate::spotify::is(s)) { return crate::spotify::web::create_playlist(title, songs).map_err(|e| e.message); }
    let made = request_with("playlist/create", json!({"title": title, "privacyStatus": "PRIVATE", "videoIds": songs}), None)?;
    made["playlistId"].as_str().map(str::to_owned).ok_or("YouTube Music did not create the playlist.".into())
}
#[cfg(feature = "desktop")]
pub fn add_to_playlist(playlist: &str, songs: &[String]) -> Result<(), String> {
    if crate::model::on_spotify(playlist) { return crate::spotify::web::add_to_playlist(playlist, songs); }
    let actions: Vec<_> = songs.iter().map(|id| json!({"action": "ACTION_ADD_VIDEO", "addedVideoId": id, "dedupeOption": "DEDUPE_OPTION_SKIP"})).collect();
    let done = request_with("browse/edit_playlist", json!({"playlistId": playlist_id(playlist), "actions": actions}), None)?;
    if done["status"].as_str() == Some("STATUS_SUCCEEDED") { Ok(()) } else { Err("YouTube Music did not add it. You can only add to playlists you made.".into()) }
}
/// The first artist of a song, or the album it is on, as a page.
#[cfg(feature = "desktop")]
pub fn credits_page(song: &Track, album: bool) -> Result<Page, String> {
    if song.is_spotify() { return crate::spotify::web::credits(&song.id, album); }
    let next = open_request("next", json!({"videoId": song.id, "isAudioOnly": true}))?;
    let (artist, mut record) = parse_credits(&next);
    if album && record.is_none() {
        // A music video belongs to no album, but the same song on its own does.
        let (title, _) = crate::lyrics::clean(song);
        let found = open_request("search", json!({"query": format!("{title} {}", crate::presentation::artist(song)), "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"}))?;
        record = album_in_search(&found, &title, artist.as_deref());
    }
    let id = if album { record.ok_or("YouTube Music doesn't list an album for this song.")? } else { artist.ok_or("YouTube Music has no page for this artist.")? };
    browse(&id).map(|page| Page { id, ..page })
}
/// The albums an account saved, or the artists it follows.
#[cfg(feature = "desktop")]
pub fn library(kind: Kind) -> Result<Page, String> {
    if !has_browser_session() { return Err("Sign in to YouTube Music to see this.".into()); }
    let mut page = parse_page("", &request(if kind == Kind::Artists { "FEmusic_library_corpus_artists" } else { "FEmusic_liked_albums" })?);
    page.tracks.retain(Track::is_collection);
    Ok(page)
}
/// Follows an artist or saves an album or playlist, or stops doing so.
#[cfg(feature = "desktop")]
pub fn keep(what: &Keep) -> Result<(), String> {
    if crate::spotify::is(&what.id) { return crate::spotify::web::keep(&what.id, what.on); }
    let (route, body) = if what.artist() {
        (if what.on { "subscription/subscribe" } else { "subscription/unsubscribe" }, json!({"channelIds": [what.id]}))
    } else {
        (if what.on { "like/like" } else { "like/removelike" }, json!({"target": {"playlistId": what.id}}))
    };
    request_with(route, body, None).map(|_| ())
}
/// Changes one of the account's own playlists.
#[cfg(feature = "desktop")]
fn edit_playlist(id: &str, action: Value) -> Result<(), String> {
    let done = request_with("browse/edit_playlist", json!({"playlistId": playlist_id(id), "actions": [action]}), None)?;
    if done["status"].as_str() == Some("STATUS_SUCCEEDED") { Ok(()) } else { Err("YouTube Music did not change the playlist. Try again shortly.".into()) }
}
#[cfg(feature = "desktop")]
pub fn rename_playlist(id: &str, name: &str) -> Result<(), String> { edit_playlist(id, json!({"action": "ACTION_SET_PLAYLIST_NAME", "playlistName": name})) }
#[cfg(feature = "desktop")]
pub fn remove_from_playlist(id: &str, song: &Track) -> Result<(), String> { edit_playlist(id, json!({"action": "ACTION_REMOVE_VIDEO", "removedVideoId": song.id, "setVideoId": song.entry})) }
#[cfg(feature = "desktop")]
pub fn delete_playlist(id: &str) -> Result<(), String> { request_with("playlist/delete", json!({"playlistId": playlist_id(id)}), None).map(|_| ()) }
/// A playlist's own id, from the id of its page.
fn playlist_id(id: &str) -> &str { let id = id.trim_start_matches("browse:"); id.strip_prefix("VL").unwrap_or(id) }
/// Where a song, album, playlist or artist is on the web.
pub fn link(id: &str) -> String {
    #[cfg(feature = "desktop")]
    if let Some(link) = crate::spotify::web::link(id) { return link; }
    match id.strip_prefix("browse:") {
        None => format!("https://music.youtube.com/watch?v={id}"),
        Some(page) if page.starts_with("VL") => format!("https://music.youtube.com/playlist?list={}", &page[2..]),
        Some(page) if page.starts_with("UC") => format!("https://music.youtube.com/channel/{page}"),
        Some(page) => format!("https://music.youtube.com/browse/{page}"),
    }
}
#[cfg(feature="desktop")]
fn profile_with(browser:Option<&session::Browser>)->Result<String,String>{
    if browser.is_none()&&!has_browser_session(){return Err("Connect your signed-in YouTube Music browser session to load personal recommendations. Google OAuth alone does not provide Music Home.".into());}
    let response=request_with("account/account_menu",json!({}),browser)?;
    parse_profile(&response)
}
fn parse_profile(response:&Value)->Result<String,String>{
    let header=find(&response,"activeAccountHeaderRenderer").ok_or("Your saved YouTube Music session is signed out or expired. Reconnect your Music session; public recommendations will not be shown.")?;
    let name=text(&header["accountName"]);let email=text(&header["email"]);
    if name.is_empty()&&email.is_empty(){return Err("YouTube Music did not confirm the connected profile. Reconnect your Music session.".into());}
    Ok(if email.is_empty()||email==name{name}else if name.is_empty(){email}else{format!("{name} · {email}")})
}
#[cfg(feature = "desktop")]
pub fn home() -> Result<HomeFeed, String> {
    home_with(|_| ()).map_err(|e| e.message)
}
/// Load Home. `partial` receives the first verified page while further
/// section pages are still loading, so shelves appear after one round trip.
/// The account check and the first Home page run concurrently; nothing is
/// returned or reported before the account check succeeds.
///
/// The saved session is read once: the account check, the first page and
/// every continuation use that snapshot, and the result is cached under the
/// key captured here, only if that session is still the saved one. Switching
/// accounts mid-load therefore cannot mix or mislabel two accounts' Homes.
#[cfg(feature = "desktop")]
pub fn home_with(mut partial: impl FnMut(&HomeFeed)) -> Result<HomeFeed, MusicError> {
    let _total = crate::trace::span("home.total", "network");
    let Some((browser, saved_id)) = session::snapshot() else { return guest_home(partial) };
    let key = home_cache::key(&saved_id, &browser.auth_user, &browser.page_id);
    let still_current = || home_cache::current_key().as_deref() == Some(key.as_str());
    let fetch = |page: HomePage| match page {
        HomePage::Account => request_checked("account/account_menu", json!({}), Some(&browser)),
        HomePage::First => request_checked("browse", json!({"browseId":"FEmusic_home"}), Some(&browser)),
        HomePage::Continuation(token) => request_checked("browse", json!({"continuation":token}), Some(&browser)),
    };
    let result = load_home(&fetch, &still_current, &mut partial);
    match &result {
        Ok(feed) => home_cache::save(feed, &key),
        // Never show a cached Home for a session that can no longer be verified.
        // Transient trouble keeps the last verified Home.
        Err(e) if e.failure == Failure::SignedOut => home_cache::clear_for(&key),
        Err(e) => crate::trace::log("home.error", format_args!("{:?}; cache kept", e.failure)),
    }
    result
}
/// Last verified Home for the currently saved Music session, shown instantly
/// while a fresh copy loads (stale-while-revalidate).
#[cfg(feature = "desktop")]
pub fn cached_home() -> Option<HomeFeed> {
    let _t = crate::trace::span("home.cache_read", "");
    let feed = home_cache::load();
    crate::trace::log("home.cache", if feed.is_some() { "hit: showing saved Home while refreshing" } else { "miss" });
    feed
}
/// On-disk Home cache. It holds only what Home displays (profile label and
/// shelves of public track metadata) and is keyed by a hash of non-secret
/// session identifiers; cookies, headers and tokens are never written.
#[cfg(feature = "desktop")]
mod home_cache {
    use super::*;
    const VERSION: u32 = 1;
    const MAX_AGE_SECS: u64 = 7 * 24 * 3600;
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Stored {
        version: u32,
        key: String,
        saved_at: u64,
        feed: HomeFeed,
    }
    pub(super) fn key(saved_id: &str, auth_user: &str, page_id: &str) -> String {
        use sha2::Digest;
        format!("{:x}", sha2::Sha256::digest(format!("nigtube-home-cache-v{VERSION}|{saved_id}|{auth_user}|{page_id}")))
    }
    pub(super) fn encode(feed: &HomeFeed, key: &str, now: u64) -> Vec<u8> {
        let mut feed = feed.clone();
        feed.profile = display_name(&feed.profile);
        serde_json::to_vec(&Stored { version: VERSION, key: key.to_owned(), saved_at: now, feed }).unwrap_or_default()
    }
    /// Drops any email address from the profile label so it is not written to disk.
    pub(super) fn display_name(label: &str) -> String {
        if !label.contains('@') {
            return label.to_owned();
        }
        let kept: Vec<&str> = label.split_whitespace().filter(|w| !w.contains('@')).collect();
        kept.join(" ").trim_matches(|c: char| "()<>[]-,".contains(c) || c.is_whitespace()).to_owned()
    }
    pub(super) fn decode(bytes: &[u8], key: &str, now: u64) -> Option<HomeFeed> {
        let stored: Stored = serde_json::from_slice(bytes).ok()?;
        (stored.version == VERSION
            && stored.key == key
            && now.saturating_sub(stored.saved_at) < MAX_AGE_SECS
            && !stored.feed.shelves.is_empty())
        .then_some(stored.feed)
    }
    fn path() -> std::path::PathBuf {
        crate::native::data_dir().join("home-cache.json")
    }
    fn now() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
    }
    pub(super) fn current_key() -> Option<String> {
        let (browser, saved_id) = session::snapshot()?;
        Some(key(&saved_id, &browser.auth_user, &browser.page_id))
    }
    pub(super) fn load() -> Option<HomeFeed> {
        decode(&std::fs::read(path()).ok()?, &current_key()?, now())
    }
    /// Save `feed` under `key`, the key captured when its load started.
    pub(super) fn save(feed: &HomeFeed, key: &str) {
        if !write_if_current(&path(), feed, key, current_key().as_deref(), now()) {
            crate::trace::log("home.cache", "saved session changed during load; not saved");
        }
    }
    /// Writes only while the load's session is still the saved session.
    pub(super) fn write_if_current(target: &std::path::Path, feed: &HomeFeed, key: &str, current: Option<&str>, now: u64) -> bool {
        if current != Some(key) {
            return false;
        }
        let temp = target.with_extension("json.tmp");
        if std::fs::write(&temp, encode(feed, key, now)).is_ok() && std::fs::rename(&temp, target).is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        true
    }
    fn stored_key(bytes: &[u8]) -> Option<String> {
        serde_json::from_slice::<Stored>(bytes).ok().map(|s| s.key)
    }
    /// Delete the cached Home only if it belongs to `key` (the session whose
    /// Home could not be verified), never another account's.
    pub(super) fn clear_for(key: &str) {
        clear_file_for(&path(), key);
    }
    pub(super) fn clear_file_for(target: &std::path::Path, key: &str) {
        if std::fs::read(target).ok().and_then(|b| stored_key(&b)).as_deref() == Some(key) {
            let _ = std::fs::remove_file(target);
        }
    }
    pub(super) fn clear() {
        let _ = std::fs::remove_file(path());
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        fn feed() -> HomeFeed {
            HomeFeed { profile: "Me".into(), shelves: vec![HomeShelf { title: "Quick picks".into(), tracks: vec![Track { id: "abcdefghijk".into(), title: "Song".into(), artist: "Artist".into(), image: "https://example.com/a.jpg".into(), ..Default::default() }] }], ..Default::default() }
        }
        #[test]
        fn round_trips_only_for_the_same_session_and_age() {
            let k = key("1700000000", "0", "");
            let bytes = encode(&feed(), &k, 1000);
            assert_eq!(decode(&bytes, &k, 1000 + 60).unwrap().shelves[0].tracks[0].id, "abcdefghijk");
            assert!(decode(&bytes, &key("1700000001", "0", ""), 1060).is_none(), "another saved session must not see this Home");
            assert!(decode(&bytes, &key("1700000000", "1", ""), 1060).is_none(), "another account index must not see this Home");
            assert!(decode(&bytes, &k, 1000 + MAX_AGE_SECS).is_none(), "expired cache");
            assert!(decode(b"not json", &k, 1000).is_none());
            assert!(decode(&encode(&HomeFeed::default(), &k, 1000), &k, 1000).is_none(), "empty Home is not cached");
        }
        fn temp_file(name: &str) -> std::path::PathBuf {
            let dir = std::env::temp_dir().join(format!("nigtube-home-cache-test-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            dir.join("home-cache.json")
        }
        #[test]
        fn key_change_mid_load_is_not_saved() {
            let a = key("1700000000", "0", "");
            let b = key("1700000500", "1", "");
            let target = temp_file("switch");
            let _ = std::fs::remove_file(&target);
            // Account A's load finishes after account B was connected.
            assert!(!write_if_current(&target, &feed(), &a, Some(&b), 10));
            assert!(!target.exists(), "A's Home must not be written once B is the saved session");
            assert!(!write_if_current(&target, &feed(), &a, None, 10), "nor after disconnect");
            assert!(!target.exists());
            // Same session: saved, and readable only with that session's key.
            assert!(write_if_current(&target, &feed(), &a, Some(&a), 10));
            let bytes = std::fs::read(&target).unwrap();
            assert!(decode(&bytes, &a, 20).is_some());
            assert!(decode(&bytes, &b, 20).is_none());
            // A failed verification of A never deletes B's cache.
            assert!(write_if_current(&target, &feed(), &b, Some(&b), 10));
            clear_file_for(&target, &a);
            assert!(target.exists(), "another account's cache was deleted");
            clear_file_for(&target, &b);
            assert!(!target.exists());
            let _ = std::fs::remove_dir_all(target.parent().unwrap());
        }
        #[test]
        fn profile_label_drops_email() {
            assert_eq!(display_name("Ana (ana@example.com)"), "Ana");
            assert_eq!(display_name("ana@example.com"), "");
            assert_eq!(display_name("Ana"), "Ana");
            let text = String::from_utf8(encode(&HomeFeed { profile: "Ana ana@example.com".into(), ..feed() }, "k", 1)).unwrap();
            assert!(!text.contains('@'));
        }
        #[test]
        fn cache_contains_no_session_material() {
            // The key is derived only from non-secret identifiers and is hashed.
            let k = key("1700000000", "3", "123456789");
            let text = String::from_utf8(encode(&feed(), &k, 1)).unwrap();
            for secret in ["SAPISID", "cookie", "Cookie", "Authorization", "123456789"] {
                assert!(!text.contains(secret), "{secret} leaked into the Home cache");
            }
        }
    }
}
#[cfg(feature = "desktop")]
pub fn browse(id: &str) -> Result<Page, String> {
    let page = parse_page(id, &open_request("browse", json!({"browseId": id}))?);
    if page.tracks.is_empty() && page.shelves.is_empty() {
        Err("There is nothing to play here. It may be private, or not available in your country.".into())
    } else {
        Ok(page)
    }
}
/// The Home YouTube Music shows without an account: seasonal and popular mixes. It belongs to
/// nobody, so it has no profile name and is never cached as an account's Home.
#[cfg(feature = "desktop")]
pub fn guest_home(mut partial: impl FnMut(&HomeFeed)) -> Result<HomeFeed, MusicError> {
    let mut value = guest("browse", json!({"browseId": "FEmusic_home"}))?;
    let mut feed = HomeFeed { profile: String::new(), shelves: parse_home(&value), guest: true };
    partial(&feed);
    for _ in 0..4 {
        let Some(token) = home_continuation(&value) else { break };
        let Ok(next) = guest("browse", json!({"continuation": token})) else { break };
        value = next;
        feed.shelves.extend(parse_home(&value));
    }
    // That Home is short, so what is new and popular follows it.
    let (explore, charts) = std::thread::scope(|s| {
        let explore = s.spawn(|| guest("browse", json!({"browseId": "FEmusic_explore"})));
        let charts = guest("browse", json!({"browseId": "FEmusic_charts"}));
        (explore.join().ok().and_then(Result::ok), charts.ok())
    });
    let more = explore.iter().chain(charts.iter()).flat_map(parse_home);
    // Podcasts can't be opened here.
    feed.shelves.extend(more.filter(|s| !s.tracks.iter().any(|t| t.id.starts_with("browse:MPSP") || t.id.starts_with("browse:MPED"))));
    if feed.shelves.is_empty() { return Err(MusicError::transient("YouTube Music sent nothing to show. Try refreshing.")); }
    Ok(feed)
}
#[cfg(test)]
mod page_tests {
    use super::*;
    fn row(id: &str, title: &str, columns: Value, length: &str) -> Value {
        let mut flex = vec![json!({"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":title}]}}})];
        for c in columns.as_array().unwrap() { flex.push(json!({"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":c}}})); }
        json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":id},"flexColumns":flex,"fixedColumns":[{"musicResponsiveListItemFixedColumnRenderer":{"text":{"runs":[{"text":length}]}}}]}})
    }
    fn album_link(name: &str) -> Value { json!({"text":name,"navigationEndpoint":{"browseEndpoint":{"browseId":"MPREb_1","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ALBUM"}}}}}) }
    #[test]
    fn song_details_are_told_apart() {
        let search = json!({"runs":[{"text":"Song"},{"text":" • "},{"text":"Daft Punk"},{"text":" & "},{"text":"Julian Casablancas"},{"text":" • "},album_link("Random Access Memories"),{"text":" • "},{"text":"5:38"}]});
        let plays = json!({"runs":[{"text":"1.2B plays"}]});
        assert_eq!(details_of(&[&search, &plays]), Details { artist: "Daft Punk & Julian Casablancas".into(), album: "Random Access Memories".into(), seconds: 338 });
        assert_eq!(details_of(&[&json!({"runs":[{"text":"Djo • 176M views"}]})]).artist, "Djo");
        assert_eq!(seconds_of("1:02:10"), Some(3730));
        assert_eq!(seconds_of("2013"), None);
    }
    #[test]
    fn album_songs_take_the_albums_cover_and_name() {
        let page = json!({"header":{"musicResponsiveHeaderRenderer":{"title":{"runs":[{"text":"Discovery"}]},"subtitle":{"runs":[{"text":"Album"},{"text":" • "},{"text":"2001"}]},"straplineTextOne":{"runs":[{"text":"Daft Punk"}]},"thumbnail":{"thumbnails":[{"url":"https://x/a.jpg"}]}}},
            "contents":[{"musicShelfRenderer":{"contents":[row("aaaaaaaaaaa","One More Time",json!([[{"text":"Daft Punk"}],[{"text":"800M plays"}]]),"5:21")]}},
                {"musicCarouselShelfRenderer":{"header":{"musicCarouselShelfBasicHeaderRenderer":{"title":{"runs":[{"text":"Other versions"}]}}},"contents":[{"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"Remixes"}]},"navigationEndpoint":{"browseEndpoint":{"browseId":"MPREb_2"}}}}]}}]});
        let page = parse_page("MPREb_9", &page);
        assert_eq!((page.title.as_str(), page.subtitle.as_str()), ("Discovery", "Daft Punk · 2001"));
        assert_eq!(page.tracks, vec![Track { id: "aaaaaaaaaaa".into(), title: "One More Time".into(), artist: "Daft Punk".into(), image: "https://x/a.jpg".into(), album: "Discovery".into(), seconds: 321, ..Default::default() }]);
        assert_eq!(page.shelves.len(), 1);
        assert_eq!(page.shelves[0].title, "Other versions");
    }
    #[test]
    fn songs_marked_explicit_are_known() {
        let row = |badge: Value| json!({"title": {"runs": [{"text": "A song"}]}, "navigationEndpoint": {"watchEndpoint": {"videoId": "aaaaaaaaaaa"}}, "videoId": "aaaaaaaaaaa", "longBylineText": {"runs": [{"text": "Someone"}]}, "badges": badge});
        let mark = json!([{"musicInlineBadgeRenderer": {"icon": {"iconType": "MUSIC_EXPLICIT_BADGE"}}}]);
        let radio = |badge| parse_radio(&json!({"contents": [{"playlistPanelVideoRenderer": row(badge)}]}))[0].explicit;
        assert!(radio(mark.clone()) && !radio(Value::Null));
        assert!(explicit(&json!({"subtitleBadges": mark})) && !explicit(&json!({"badges": [{"musicInlineBadgeRenderer": {"icon": {"iconType": "OTHER"}}}]})));
    }
    #[test]
    fn long_playlists_say_where_the_rest_is() {
        let marker = json!({"continuationItemRenderer":{"continuationEndpoint":{"continuationCommand":{"token":"NEXT"}}}});
        let first = json!({"contents":{"musicPlaylistShelfRenderer":{"contents":[row("aaaaaaaaaaa","A",json!([[{"text":"X"}],[album_link("Y")]]),"4:03"),marker]}}});
        let page = parse_page("VLPL1", &first);
        assert_eq!((page.tracks.len(), page.more.as_deref()), (1, Some("NEXT")));
        assert_eq!((page.tracks[0].album.as_str(), page.tracks[0].seconds), ("Y", 243));
        let rest = parse_more(&json!({"onResponseReceivedActions":[{"appendContinuationItemsAction":{"continuationItems":[row("bbbbbbbbbbb","B",json!([[{"text":"X"}]]),"1:00")]}}]}));
        assert_eq!((rest.tracks.len(), rest.more), (1, None));
        let search = parse_more(&json!({"continuationContents":{"musicShelfContinuation":{"contents":[row("ccccccccccc","C",json!([]),"1:00")],"continuations":[{"nextContinuationData":{"continuation":"MORE"}}]}}}));
        assert_eq!((search.tracks.len(), search.more.as_deref()), (1, Some("MORE")));
    }
    #[cfg(feature = "desktop")]
    #[test]
    #[ignore = "calls YouTube Music without an account"]
    fn live_guest() {
        for kind in Kind::ALL {
            let page = search("daft punk", kind).unwrap();
            assert!(!page.tracks.is_empty(), "{kind:?}");
            println!("{kind:?}: {} · first {:?} · more {}", page.tracks.len(), page.tracks[0], page.more.is_some());
            if let Some(token) = &page.more { let next = more(token, true).unwrap(); assert!(!next.tracks.is_empty()); println!("  next part: {}", next.tracks.len()); }
        }
        let artist = browse("UCRr1xG_2WIDs18a6cIiCxeA").unwrap();
        println!("artist {} · {} songs · all {:?} · {:?}", artist.title, artist.tracks.len(), artist.all_songs, artist.shelves.iter().map(|s| (&s.title, s.tracks.len())).collect::<Vec<_>>());
        let album = browse("MPREb_K8qWMWVqXGi").unwrap();
        println!("album {} · {} · {:?}", album.title, album.subtitle, album.tracks[0]);
        assert!(album.tracks.iter().all(|t| !t.image.is_empty() && t.seconds > 0 && !t.album.is_empty()));
        let mut list = browse("VLPLrEnWoR732-BHrPp_Pm8_VleD68f9s14-").unwrap();
        while let Some(token) = list.more.take() { let next = more(&token, false).unwrap(); list.tracks.extend(next.tracks); list.more = next.more; }
        println!("playlist {} · {} · {} songs", list.title, list.subtitle, list.tracks.len());
        assert!(list.tracks.len() > 150);
        let radio = radio("4NRXx6U8ABQ").unwrap();
        println!("radio {} · {:?}", radio.len(), radio[1]);
        assert!(radio.len() > 20);
        println!("home {:?}", home().unwrap().shelves.iter().map(|s| (s.title.clone(), s.tracks.len())).collect::<Vec<_>>());
        println!("lyrics {:?}", lyrics("4NRXx6U8ABQ").map(|l| l.map(|l| l.len())));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn song(id: &str, title: &str) -> Value {
        json!({"musicTwoRowItemRenderer":{"title":{"runs":[{"text":title}]},"subtitle":{"runs":[{"text":"Artist"}]},"navigationEndpoint":{"watchEndpoint":{"videoId":id}},"thumbnailRenderer":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"https://example.com/cover.jpg"}]}}}}})
    }
    #[test]
    fn public_feed_is_not_a_verified_music_profile(){
        assert!(parse_profile(&json!({"actions":[{"buttonRenderer":{"text":{"runs":[{"text":"Sign in"}]}}}]})).is_err());
        assert!(parse_profile(&json!({"activeAccountHeaderRenderer":{}})).is_err());
        let signed=json!({"header":{"activeAccountHeaderRenderer":{"accountName":{"runs":[{"text":"My Music"}]},"email":{"simpleText":"me@example.com"}}}});
        assert_eq!(parse_profile(&signed).unwrap(),"My Music · me@example.com");
    }
    fn account() -> Value {
        json!({"header":{"activeAccountHeaderRenderer":{"accountName":{"runs":[{"text":"Me"}]}}}})
    }
    fn page(shelf: &str, next: Option<&str>) -> Value {
        let shelf = json!({"musicCarouselShelfRenderer":{"header":{"musicCarouselShelfBasicHeaderRenderer":{"title":{"runs":[{"text":shelf}]}}},"contents":[song("abcdefghijk",shelf)]}});
        let continuations = next.map(|t| json!([{"nextContinuationData":{"continuation":t}}])).unwrap_or(json!([]));
        json!({"sectionListRenderer":{"contents":[shelf],"continuations":continuations}})
    }
    fn next_page(shelf: &str) -> Value {
        let first = page(shelf, None);
        json!({"continuationContents":{"sectionListContinuation":first["sectionListRenderer"]}})
    }
    type Fetch = dyn Fn(HomePage) -> Result<Value, MusicError> + Sync;
    fn run(fetch: &Fetch, current: &dyn Fn() -> bool) -> (Result<HomeFeed, MusicError>, usize) {
        let mut partials = 0;
        let result = load_home(fetch, current, &mut |_| partials += 1);
        (result, partials)
    }
    #[test]
    fn continuation_failure_keeps_first_page() {
        let fetch = |p: HomePage| match p {
            HomePage::Account => Ok(account()),
            HomePage::First => Ok(page("First", Some("p2"))),
            HomePage::Continuation(_) => Err(MusicError::transient("Could not reach YouTube Music.")),
        };
        let (result, partials) = run(&fetch, &|| true);
        let feed = result.expect("page 1 must be delivered as the final result");
        assert_eq!(partials, 1);
        assert_eq!(feed.shelves.len(), 1);
        assert_eq!(feed.shelves[0].title, "First");
        assert_eq!(feed.profile, "Me");
    }
    #[test]
    fn loads_continuations_with_the_same_snapshot() {
        let fetch = |p: HomePage| match p {
            HomePage::Account => Ok(account()),
            HomePage::First => Ok(page("First", Some("p2"))),
            HomePage::Continuation("p2") => Ok(next_page("Second")),
            HomePage::Continuation(t) => panic!("unexpected token {t}"),
        };
        let feed = run(&fetch, &|| true).0.unwrap();
        assert_eq!(feed.shelves.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["First", "Second"]);
    }
    #[test]
    fn classifies_signed_out_and_transient_failures() {
        // Continuation rejected with 401/403: the session is gone.
        let revoked = |p: HomePage| match p {
            HomePage::Account => Ok(account()),
            HomePage::First => Ok(page("First", Some("p2"))),
            HomePage::Continuation(_) => Err(MusicError::signed_out("HTTP 401")),
        };
        assert_eq!(run(&revoked, &|| true).0.unwrap_err().failure, Failure::SignedOut);
        // Account check does not confirm a profile: signed out, even if page 1 failed transiently.
        let logged_out = |p: HomePage| match p {
            HomePage::Account => Ok(json!({"actions":[]})),
            HomePage::First => Err(MusicError::transient("timeout")),
            HomePage::Continuation(_) => unreachable!(),
        };
        assert_eq!(run(&logged_out, &|| true).0.unwrap_err().failure, Failure::SignedOut);
        // Offline: transient, nothing reported.
        let offline = |_: HomePage| Err(MusicError::transient("Could not reach YouTube Music."));
        let (result, partials) = run(&offline, &|| true);
        assert_eq!(result.unwrap_err().failure, Failure::Transient);
        assert_eq!(partials, 0);
    }
    #[test]
    fn session_switch_mid_load_is_superseded() {
        let fetch = |p: HomePage| match p {
            HomePage::Account => Ok(account()),
            HomePage::First => Ok(page("First", Some("p2"))),
            HomePage::Continuation(_) => Ok(next_page("Second")),
        };
        let (result, partials) = run(&fetch, &|| false);
        assert_eq!(result.unwrap_err().failure, Failure::Superseded);
        assert_eq!(partials, 0, "another account's shelves must not be reported");
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let switches_after_page1 = || calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
        let (result, partials) = run(&fetch, &switches_after_page1);
        assert_eq!(result.unwrap_err().failure, Failure::Superseded);
        assert_eq!(partials, 1);
    }
    #[test]
    fn home_pagination_uses_only_section_tokens(){
        let page=json!({"sectionListRenderer":{"contents":[{"musicCarouselShelfRenderer":{"continuations":[{"nextContinuationData":{"continuation":"carousel"}}]}}],"continuations":[{"nextContinuationData":{"continuation":"home-page-2"}}]}});
        assert_eq!(home_continuation(&page).as_deref(),Some("home-page-2"));
        let next=json!({"continuationContents":{"sectionListContinuation":{"contents":[],"continuations":[{"nextContinuationData":{"continuation":"home-page-3"}}]}}});
        assert_eq!(home_continuation(&next).as_deref(),Some("home-page-3"));
        assert_eq!(home_continuation(&json!({"musicCarouselShelfRenderer":{"continuations":[{"nextContinuationData":{"continuation":"carousel-only"}}]}})),None);
    }
    #[test]
    fn preserves_shelf_order_and_tracks() {
        let v = json!({"contents":[{"musicCarouselShelfRenderer":{"header":{"musicCarouselShelfBasicHeaderRenderer":{"title":{"runs":[{"text":"Your picks"}]}}},"contents":[song("abcdefghijk","First"),song("12345678901","Second"),song("abcdefghijk","Duplicate")]}}]});
        let shelves = parse_home(&v);
        assert_eq!(shelves.len(), 1);
        assert_eq!(shelves[0].title, "Your picks");
        assert_eq!(shelves[0].tracks.len(), 2);
        assert_eq!(shelves[0].tracks[1].title, "Second");
    }
    #[test]
    fn keeps_collection_and_artist_recommendations() {
        let make = |id| json!({"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"Collection"}]},"navigationEndpoint":{"browseEndpoint":{"browseId":id}}}});
        let tracks = parse_tracks(&json!([make("VLPL123"), make("UC123"), make("MPRE123")]));
        assert_eq!(
            tracks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["browse:VLPL123", "browse:UC123", "browse:MPRE123"]
        );
    }
    #[test]
    #[ignore = "requires the user's existing Google sign-in and network"]
    fn authenticated_home() {
        let feed=home().expect("authenticated YouTube Music Home requires a live Music session");
        assert!(!feed.profile.is_empty());assert!(!feed.shelves.is_empty());
        println!("Verified signed-in profile and {} Home shelves",feed.shelves.len());
        if let Ok(path)=std::env::var("SKEWPLAY_HOME_REPORT"){
            std::fs::write(path,json!({"page":"home","snapshot":{"connected":true,"volume":0.37},"home":feed.shelves,"home_profile":feed.profile}).to_string()).unwrap();
        }
    }
}

#[cfg(test)]
mod library_tests {
    use super::*;
    fn link_run(name: &str, id: &str, kind: &str) -> Value {
        json!({"text": name, "navigationEndpoint": {"browseEndpoint": {"browseId": id, "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": kind}}}}})
    }
    #[test]
    fn a_song_leads_to_its_first_artist_and_its_album() {
        let next = |runs: Vec<Value>| json!({"contents": [{"playlistPanelVideoRenderer": {"longBylineText": {"runs": runs}}}]});
        let artist = link_run("Daft Punk", "UC1", "MUSIC_PAGE_TYPE_ARTIST");
        let song = next(vec![artist.clone(), json!({"text": " & "}), link_run("Pharrell", "UC2", "MUSIC_PAGE_TYPE_ARTIST"), json!({"text": " • "}), link_run("RAM", "MPREb_1", "MUSIC_PAGE_TYPE_ALBUM")]);
        assert_eq!(parse_credits(&song), (Some("UC1".into()), Some("MPREb_1".into())));
        let video = next(vec![artist, json!({"text": " • "}), json!({"text": "1B views"})]);
        assert_eq!(parse_credits(&video), (Some("UC1".into()), None));
        assert_eq!(parse_credits(&json!({})), (None, None));
    }
    #[test]
    fn pages_say_what_can_be_kept_and_changed() {
        let artist = json!({"header": {"musicImmersiveHeaderRenderer": {"title": {"runs": [{"text": "A"}]}, "subscriptionButton": {"subscribeButtonRenderer": {"channelId": "UCreal", "subscribed": true}}}}});
        assert_eq!(parse_page("UCtopic", &artist).keep, Some(Keep { id: "UCreal".into(), on: true }));
        let buttons = json!([{"toggleButtonRenderer": {"isToggled": false}}, {"musicPlayButtonRenderer": {"playNavigationEndpoint": {"watchPlaylistEndpoint": {"playlistId": "OLAK5uy_x"}}}}]);
        let header = json!({"musicResponsiveHeaderRenderer": {"title": {"runs": [{"text": "B"}]}, "buttons": buttons}});
        assert_eq!(parse_page("MPREb_1", &header).keep, Some(Keep { id: "OLAK5uy_x".into(), on: false }), "an album is kept as its playlist");
        assert_eq!(parse_page("VLPL1", &header).keep, Some(Keep { id: "PL1".into(), on: false }));
        // One of the account's own: it can be changed, and its songs say where they are in it.
        let row = json!({"musicResponsiveListItemRenderer": {"playlistItemData": {"videoId": "aaaaaaaaaaa", "playlistSetVideoId": "S1"}, "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Song"}]}}}]}});
        let own = parse_page("VLPL1", &json!({"h": {"musicEditablePlaylistDetailHeaderRenderer": {"header": header}}, "musicPlaylistShelfRenderer": {"contents": [row]}}));
        assert!(own.own && own.keep.is_none());
        assert_eq!((own.title.as_str(), own.tracks[0].entry.as_str()), ("B", "S1"));
    }
    #[test]
    fn links_open_the_right_page() {
        assert_eq!(link("4NRXx6U8ABQ"), "https://music.youtube.com/watch?v=4NRXx6U8ABQ");
        assert_eq!(link("browse:VLPL1"), "https://music.youtube.com/playlist?list=PL1");
        assert_eq!(link("browse:UC1"), "https://music.youtube.com/channel/UC1");
        assert_eq!(link("browse:MPREb_1"), "https://music.youtube.com/browse/MPREb_1");
        assert_eq!(playlist_id("browse:VLPL1"), "PL1");
    }
    #[test]
    #[ignore = "contacts YouTube Music"]
    fn live_credits() {
        for (id, title, artist, album) in [("4NRXx6U8ABQ", "The Weeknd - Blinding Lights (Official Video)", "The Weeknd", "Blinding Lights"), ("5NV6Rdv1a3I", "Get Lucky", "Daft Punk", "Get Lucky")] {
            let song = Track { id: id.into(), title: title.into(), artist: artist.into(), ..Default::default() };
            let page = credits_page(&song, false).unwrap();
            assert_eq!(page.title, artist);
            assert!(page.keep.is_some_and(|k| k.artist()) && page.id.starts_with("UC"));
            let page = credits_page(&song, true).unwrap();
            println!("{} -> {} ({} songs), keep {:?}", album, page.title, page.tracks.len(), page.keep);
            assert!(page.id.starts_with("MPRE") && !page.tracks.is_empty() && page.keep.is_some());
        }
    }
}
