//! Spotify's Web API: the account's library, playlists, search, and starting songs on the player.
use super::{auth, Result};
use crate::model::{HomeShelf, Keep, Kind, Page, Track};
use reqwest::{Method, StatusCode};
use serde_json::{json, Value};
use std::time::Duration;

/// The most of each kind Spotify gives an app like this in one search.
const SEARCH: usize = 10;

fn base() -> String { super::server("api", "https://api.spotify.com/v1") }

#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    pub status: u16,
    pub message: String,
    /// Seconds to leave Spotify alone for, when it asks for that.
    pub wait: u64,
}
impl From<String> for Refused { fn from(message: String) -> Self { Self { status: 0, message, wait: 0 } } }
impl From<Refused> for String { fn from(e: Refused) -> Self { e.message } }

/// One request, with a new token if the old one has run out, and one more try when Spotify asks
/// to wait a moment. Changes answer with nothing, which comes back as null.
pub fn ask(method: Method, path: &str, body: Option<&Value>) -> std::result::Result<Value, Refused> {
    let mut token = auth::token(None)?;
    let (mut renewed, mut waited) = (false, false);
    loop {
        let mut request = super::http()?.request(method.clone(), format!("{}{path}", base())).bearer_auth(&token);
        request = match body { Some(body) => request.json(body), None if method != Method::GET => request.header("Content-Length", "0"), None => request };
        let response = request.send().map_err(|_| "Spotify couldn't be reached. Check your connection.".to_string())?;
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED && !renewed {
            renewed = true;
            token = auth::token(Some(&token))?;
            continue;
        }
        let wait = response.headers().get("Retry-After").and_then(|v| v.to_str().ok()?.parse::<u64>().ok()).unwrap_or(1);
        if status == StatusCode::TOO_MANY_REQUESTS && !waited && wait <= 5 {
            waited = true;
            std::thread::sleep(Duration::from_secs(wait));
            continue;
        }
        let value: Value = response.bytes().ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        if status.is_success() { return Ok(value); }
        let said = value["error"]["message"].as_str().unwrap_or("").trim_end_matches('.').to_owned();
        let message = match status.as_u16() {
            401 => "Your Spotify sign-in has ended. Sign in again in Settings.".into(),
            403 if value["error"]["reason"] == "PREMIUM_REQUIRED" || said.contains("remium") => "Spotify plays music in other apps only with Premium.".into(),
            403 if said.contains("not registered") => "Spotify didn't let this account use the Client ID. Sign in with the account that made it, or add this one under User Management on its page.".into(),
            403 => format!("Spotify doesn't let your app do this{}.", if said.is_empty() || said == "Forbidden" { String::new() } else { format!(": {said}") }),
            404 => "Spotify couldn't find this.".into(),
            429 => format!("Spotify asks to wait {} before the next request.", if wait < 90 { format!("{wait} seconds") } else { format!("{} minutes", wait.div_ceil(60)) }),
            code => format!("Spotify had a problem ({code}). Try again in a moment."),
        };
        return Err(Refused { status: status.as_u16(), message, wait: if status == StatusCode::TOO_MANY_REQUESTS { wait.max(1) } else { 0 } });
    }
}
fn get(path: &str) -> std::result::Result<Value, Refused> { ask(Method::GET, path, None) }
fn text(v: &Value) -> String { v.as_str().unwrap_or("").to_owned() }
fn encode(words: &str) -> String { url::form_urlencoded::byte_serialize(words.as_bytes()).collect() }

/// The picture nearest to 300 pixels, sharp enough for a card, or the largest.
fn picture(v: &Value) -> String {
    let list = v["images"].as_array().map(Vec::as_slice).unwrap_or_default();
    let fits = list.iter().filter(|i| i["width"].as_u64().unwrap_or(0) >= 300).min_by_key(|i| i["width"].as_u64());
    text(&fits.or(list.first()).unwrap_or(&Value::Null)["url"])
}
fn names(v: &Value) -> String {
    v.as_array().map(|a| a.iter().filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}
/// "2013" from "2013-05-17".
fn year(v: &Value) -> &str { v["release_date"].as_str().unwrap_or("").split('-').next().unwrap_or("") }
fn joined(parts: &[&str]) -> String { parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" · ") }

/// Anything in a list: a song, or an album, artist or playlist to open. Lists wrap theirs in
/// different ways. Files of the person's own have no page and can't be asked for.
fn entry(v: &Value) -> Option<Track> {
    let v = ["track", "item", "album"].iter().map(|k| &v[*k]).find(|inner| inner["uri"].is_string()).filter(|_| !v["uri"].is_string()).unwrap_or(v);
    let uri = v["uri"].as_str()?;
    let title = text(&v["name"]);
    if title.is_empty() || v["is_local"] == true { return None; }
    let track = Track { id: uri.into(), title, explicit: v["explicit"] == true, ..Default::default() };
    Some(match uri.split(':').nth(1)? {
        "track" => Track { artist: names(&v["artists"]), album: text(&v["album"]["name"]), image: picture(&v["album"]), seconds: (v["duration_ms"].as_u64()? / 1000) as u32, ..track },
        "episode" => Track { artist: text(&v["show"]["name"]), image: picture(if v["images"].is_array() { v } else { &v["show"] }), seconds: (v["duration_ms"].as_u64()? / 1000) as u32, ..track },
        "album" => Track { id: format!("browse:{uri}"), artist: joined(&[&names(&v["artists"]), year(v)]), image: picture(v), ..track },
        "artist" => Track { id: format!("browse:{uri}"), artist: "Artist".into(), image: picture(v), ..track },
        "playlist" => Track { id: format!("browse:{uri}"), artist: text(&v["owner"]["display_name"]), image: picture(v), ..track },
        _ => return None,
    })
}
/// A list and the address of its next part, which is kept as "spotify:/…".
fn list(v: &Value) -> Page {
    let v = ["tracks", "albums", "artists", "playlists"].iter().map(|k| &v[*k]).find(|inner| inner["items"].is_array()).unwrap_or(v);
    let tracks = v["items"].as_array().map(|a| a.iter().filter_map(entry).collect()).unwrap_or_default();
    let more = v["next"].as_str().and_then(|n| n.strip_prefix(base().as_str())).filter(|n| n.starts_with('/')).map(|n| format!("spotify:{n}"));
    Page { tracks, more, ..Default::default() }
}

/// The next part of a list.
pub fn more(token: &str) -> Result<Page> {
    let path = token.strip_prefix("spotify:").filter(|p| p.starts_with('/')).ok_or("This list can't go on.")?;
    Ok(list(&get(path)?))
}
pub fn search(words: &str, kind: Kind) -> Result<Page> {
    let kind = match kind { Kind::Songs => "track", Kind::Albums => "album", Kind::Artists => "artist", Kind::Playlists => "playlist" };
    Ok(list(&get(&format!("/search?type={kind}&limit={SEARCH}&q={}", encode(words)))?))
}
/// Songs, albums, artists and playlists in one request.
pub fn search_all(words: &str) -> Result<[Vec<Track>; 4]> {
    let v = get(&format!("/search?type=track,album,artist,playlist&limit={SEARCH}&q={}", encode(words)))?;
    Ok(["tracks", "albums", "artists", "playlists"].map(|k| v[k]["items"].as_array().map(|a| a.iter().filter_map(entry).collect()).unwrap_or_default()))
}
/// The account's liked songs, saved albums, followed artists or playlists.
pub fn library(kind: Kind) -> Result<Page> {
    Ok(list(&get(match kind {
        Kind::Songs => "/me/tracks?limit=50",
        Kind::Albums => "/me/albums?limit=50",
        Kind::Artists => "/me/following?type=artist&limit=50",
        Kind::Playlists => "/me/playlists?limit=50",
    })?))
}
/// What to put on the Spotify page: what was played lately, and what the account plays most.
pub fn home() -> Result<Page> {
    let rows = [
        ("Jump back in", "/me/player/recently-played?limit=30"),
        ("Your top songs", "/me/top/tracks?limit=30&time_range=short_term"),
        ("Your playlists", "/me/playlists?limit=20"),
        ("Your top artists", "/me/top/artists?limit=20&time_range=medium_term"),
    ];
    // The first asks alone: it may have to renew the sign-in, or find it gone.
    forget();
    let (_, name) = account()?;
    let found: Vec<_> = std::thread::scope(|s| {
        let asked: Vec<_> = rows.iter().map(|(_, path)| s.spawn(move || get(path).map(|v| list(&v).tracks))).collect();
        asked.into_iter().map(|t| t.join().unwrap_or_else(|_| Err(String::new().into()))).collect()
    });
    if let Some(Err(e)) = found.iter().find(|r| r.is_err()).filter(|_| found.iter().all(|r| r.is_err())) { return Err(e.clone().into()); }
    let shelves = rows.iter().zip(found).filter_map(|((title, _), tracks)| {
        let mut tracks = tracks.ok()?;
        // A song played twice lately is one card.
        let mut seen = std::collections::HashSet::new();
        tracks.retain(|t| seen.insert(t.id.clone()));
        (!tracks.is_empty()).then(|| HomeShelf { title: (*title).into(), tracks })
    }).collect();
    Ok(Page { subtitle: name, shelves, ..Default::default() })
}

/// "spotify:album:…" as its kind and id.
fn parts(uri: &str) -> Option<(&str, &str)> {
    let (kind, id) = uri.trim_start_matches("browse:").strip_prefix("spotify:")?.split_once(':')?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric())).then_some((kind, id))
}
/// Whether the library holds this; not knowing counts as no.
pub fn kept(uri: &str) -> Result<bool> { Ok(get(&format!("/me/library/contains?uris={}", encode(uri)))?[0] == true) }
/// Likes a song, saves an album or playlist, or follows an artist; or stops doing so.
pub fn keep(uri: &str, on: bool) -> Result<()> {
    Ok(ask(if on { Method::PUT } else { Method::DELETE }, &format!("/me/library?uris={}", encode(uri)), None).map(drop)?)
}
/// An album, playlist or artist.
pub fn browse(uri: &str) -> Result<Page> {
    let (kind, id) = parts(uri).ok_or("Spotify has no page for this.")?;
    let keep = || kept(uri).ok().map(|on| Keep { id: uri.to_owned(), on });
    match kind {
        "album" => {
            let v = get(&format!("/albums/{id}"))?;
            let (title, image) = (text(&v["name"]), picture(&v));
            let mut page = list(&v);
            while let Some(token) = page.more.take() {
                let next = more(&token)?;
                page.more = next.more.filter(|n| *n != token);
                page.tracks.extend(next.tracks);
            }
            for t in &mut page.tracks { t.album.clone_from(&title); t.image.clone_from(&image); }
            let count = page.tracks.len();
            Ok(Page { subtitle: joined(&[&names(&v["artists"]), year(&v), &songs(count as u64)]), title, image, keep: keep(), ..page })
        }
        "playlist" => {
            let v = get(&format!("/playlists/{id}"))?;
            let count = ["items", "tracks"].iter().find_map(|k| v[*k]["total"].as_u64());
            // The account's own are in its library in any case, and leaving them would delete them.
            let own = account().is_ok_and(|(me, _)| v["owner"]["id"] == me.as_str());
            let about = Page { title: text(&v["name"]), image: picture(&v), subtitle: joined(&[v["owner"]["display_name"].as_str().unwrap_or(""), &count.map(songs).unwrap_or_default()]), keep: if own { None } else { keep() }, ..Default::default() };
            match get(&format!("/playlists/{id}/items?limit=50")) {
                Ok(items) => { let l = list(&items); Ok(Page { tracks: l.tracks, more: l.more, ..about }) }
                // Spotify shows apps the songs only of playlists the account made or shares. Any can still be played.
                Err(e) if matches!(e.status, 403 | 404) => Ok(about),
                Err(e) => Err(e.into()),
            }
        }
        "artist" => {
            let albums = format!("/artists/{id}/albums?include_groups=album,single&limit=10");
            let (about, top, records, keep) = std::thread::scope(|s| {
                let about = s.spawn(|| get(&format!("/artists/{id}")));
                // Not every app may ask for these.
                let top = s.spawn(|| get(&format!("/artists/{id}/top-tracks")));
                let records = s.spawn(|| get(&albums));
                let keep = keep();
                (about.join(), top.join(), records.join(), keep)
            });
            let v = about.unwrap_or_else(|_| Err(String::new().into()))?;
            let title = text(&v["name"]);
            let mut tracks: Vec<_> = top.ok().and_then(|r| r.ok()).and_then(|v| Some(v["tracks"].as_array()?.iter().filter_map(entry).collect())).unwrap_or_default();
            if tracks.is_empty() {
                tracks = search(&format!("artist:\"{title}\""), Kind::Songs).map(|p| p.tracks).unwrap_or_default();
                tracks.retain(|t| t.artist.split(", ").any(|a| a == title));
            }
            let records = records.ok().and_then(|r| r.ok()).map(|v| list(&v).tracks).unwrap_or_default();
            let shelves = if records.is_empty() { Vec::new() } else { vec![HomeShelf { title: "Albums and singles".into(), tracks: records }] };
            Ok(Page { title, image: picture(&v), tracks, shelves, keep, ..Default::default() })
        }
        _ => Err("SkewPlay can't show this from Spotify.".into()),
    }
}
fn songs(count: u64) -> String { if count == 1 { "1 song".into() } else { format!("{count} songs") } }

/// The page of a song's first artist, or of its album.
pub fn credits(song: &str, album: bool) -> Result<Page> {
    let (_, id) = parts(song).filter(|(kind, _)| *kind == "track").ok_or("Spotify has no page for this.")?;
    let v = get(&format!("/tracks/{id}"))?;
    let uri = text(if album { &v["album"]["uri"] } else { &v["artists"][0]["uri"] });
    browse(&uri).map(|page| Page { id: uri, ..page })
}

static ACCOUNT: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);
/// The id and name of who is signed in, asked for once.
fn account() -> Result<(String, String)> {
    if let Some(known) = ACCOUNT.lock().unwrap_or_else(|e| e.into_inner()).clone() { return Ok(known); }
    let me = get("/me")?;
    let found = (text(&me["id"]), text(&me["display_name"]));
    *ACCOUNT.lock().unwrap_or_else(|e| e.into_inner()) = Some(found.clone());
    Ok(found)
}
/// Their name, once it is known.
pub fn account_name() -> Option<String> { ACCOUNT.lock().ok()?.as_ref().map(|(_, name)| name.clone()).filter(|n| !n.is_empty()) }
pub fn forget() { *ACCOUNT.lock().unwrap_or_else(|e| e.into_inner()) = None; }

/// The playlists the account can add songs to.
pub fn own_playlists() -> Result<Vec<Track>> { playlists_of_account(true) }
/// The playlists the account made itself: the ones an app may move elsewhere.
pub fn playlists_by_me() -> Result<Vec<Track>> { playlists_of_account(false) }
fn playlists_of_account(shared: bool) -> Result<Vec<Track>> {
    let (me, _) = account()?;
    let (mut path, mut all) = ("/me/playlists?limit=50".to_owned(), Vec::new());
    loop {
        let v = get(&path)?;
        all.extend(v["items"].as_array().into_iter().flatten().filter(|p| p["owner"]["id"] == me.as_str() || shared && p["collaborative"] == true).filter_map(entry));
        match list(&v).more { Some(next) if next[8..] != path && all.len() < 500 => path = next[8..].to_owned(), _ => return Ok(all) }
    }
}
/// Every song of a playlist, or of the account's likes, and how many entries are something else:
/// files of the person's own, podcasts, and songs that are gone.
pub fn all_songs(playlist: Option<&str>) -> std::result::Result<(Vec<Track>, usize), Refused> {
    let mut path = match playlist {
        Some(uri) => format!("/playlists/{}/items?limit=50", parts(uri).ok_or("This playlist can't be read.".to_string())?.1),
        None => "/me/tracks?limit=50".into(),
    };
    let (mut songs, mut lost) = (Vec::new(), 0);
    loop {
        let v = get(&path)?;
        let entries = v["items"].as_array().map_or(0, Vec::len);
        let page = list(&v);
        let before = songs.len();
        songs.extend(page.tracks.into_iter().filter(|t| t.id.starts_with("spotify:track:")));
        lost += entries - (songs.len() - before);
        match page.more { Some(next) if next[8..] != path => path = next[8..].to_owned(), _ => return Ok((songs, lost)) }
    }
}
/// How many entries a playlist has.
pub fn count(playlist: &str) -> std::result::Result<usize, Refused> {
    let (_, id) = parts(playlist).ok_or("This playlist can't be read.".to_string())?;
    get(&format!("/playlists/{id}/items?limit=1"))?["total"].as_u64().map(|n| n as usize).ok_or_else(|| "Spotify didn't say what is in the playlist.".to_string().into())
}
pub fn find_songs(words: &str) -> std::result::Result<Vec<Track>, Refused> {
    Ok(list(&get(&format!("/search?type=track&limit={SEARCH}&q={}", encode(words)))?).tracks)
}
/// An artist's latest albums and singles, each with its day ("2026-12-18", or only the year).
pub fn records(artist: &str) -> std::result::Result<Vec<(Track, String)>, Refused> {
    let (_, id) = parts(artist).ok_or("Spotify has no page for this.".to_string())?;
    let mut found = Vec::new();
    // Asked for together, an artist's many albums would leave no room for the singles.
    for group in ["album", "single"] {
        let v = get(&format!("/artists/{id}/albums?include_groups={group}&limit=10"))?;
        found.extend(v["items"].as_array().into_iter().flatten().filter_map(|a| Some((entry(a)?, text(&a["release_date"])))));
    }
    Ok(found)
}
/// Adds up to 100 songs.
pub fn add_songs(playlist: &str, songs: &[String]) -> std::result::Result<(), Refused> {
    let (_, id) = parts(playlist).ok_or("This playlist can't be changed.".to_string())?;
    ask(Method::POST, &format!("/playlists/{id}/items"), Some(&json!({"uris": songs}))).map(drop)
}
pub fn add_to_playlist(playlist: &str, songs: &[String]) -> Result<()> {
    for part in songs.chunks(100) { add_songs(playlist, part)?; }
    Ok(())
}
/// Makes a private playlist with these songs and says where it is.
pub fn create_playlist(name: &str, songs: &[String]) -> std::result::Result<String, Refused> {
    let v = ask(Method::POST, "/me/playlists", Some(&json!({"name": name, "public": false})))?;
    let uri = v["uri"].as_str().ok_or("Spotify didn't say where the new playlist is.".to_string())?;
    add_to_playlist(uri, songs)?;
    Ok(uri.to_owned())
}

/// The id Spotify gave the player with this name.
pub fn device(name: &str) -> std::result::Result<Option<String>, Refused> {
    Ok(get("/me/player/devices")?["devices"].as_array().and_then(|d| d.iter().find(|d| d["name"] == name)?["id"].as_str().map(str::to_owned)))
}
/// Starts songs, in this order, on the player.
pub fn play(device: &str, songs: &[String], from: f64) -> std::result::Result<(), Refused> {
    ask(Method::PUT, &format!("/me/player/play?device_id={}", encode(device)), Some(&json!({"uris": songs, "position_ms": (from * 1000.) as u64}))).map(drop)
}

/// The page of a song, album, artist or playlist on Spotify's site.
pub fn link(id: &str) -> Option<String> { parts(id).map(|(kind, id)| format!("https://open.spotify.com/{kind}/{id}")) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lists_are_read_whatever_wraps_their_entries() {
        let song = json!({"uri": "spotify:track:a1", "name": "One", "duration_ms": 185_400, "artists": [{"name": "A"}, {"name": "B"}], "album": {"uri": "spotify:album:z", "name": "Z", "images": [{"url": "big", "width": 640}, {"url": "mid", "width": 300}, {"url": "small", "width": 64}]}});
        for wrapped in [json!({"items": [{"track": song}]}), json!({"items": [{"item": song}]}), json!({"items": [song]}), json!({"tracks": {"items": [song]}})] {
            let page = list(&wrapped);
            assert_eq!(page.tracks.len(), 1, "{wrapped}");
            let t = &page.tracks[0];
            assert_eq!((t.id.as_str(), t.artist.as_str(), t.album.as_str(), t.image.as_str(), t.seconds), ("spotify:track:a1", "A, B", "Z", "mid", 185));
        }
        let album = list(&json!({"items": [{"album": {"uri": "spotify:album:z", "name": "Z", "release_date": "2013-05-17", "artists": [{"name": "A"}]}}]}));
        assert_eq!((album.tracks[0].id.as_str(), album.tracks[0].artist.as_str()), ("browse:spotify:album:z", "A · 2013"));
        assert!(album.tracks[0].is_collection());
    }
    #[test]
    fn missing_songs_and_own_files_are_left_out() {
        let page = list(&json!({"items": [{"track": null}, {"track": {"uri": "spotify:local:x", "name": "Mine", "is_local": true}}, null]}));
        assert!(page.tracks.is_empty());
    }
    #[test]
    fn links_lead_to_spotifys_site_and_ids_are_checked() {
        assert_eq!(link("spotify:track:a1").as_deref(), Some("https://open.spotify.com/track/a1"));
        assert_eq!(link("browse:spotify:artist:b2").as_deref(), Some("https://open.spotify.com/artist/b2"));
        assert_eq!(link("spotify:track:../x"), None);
        assert_eq!(link("JGwWNGJdvx8"), None);
    }
}
