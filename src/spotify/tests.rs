use super::*;

fn song(id: &str) -> Track { Track { id: format!("spotify:track:{id}"), title: format!("Song {id}"), artist: "The Stand-ins".into(), seconds: 200, ..Default::default() } }
fn plan_of(ids: &[&str]) -> Plan { Plan { songs: ids.iter().map(|i| song(i)).collect(), ..Default::default() } }
fn item(id: &str) -> Value { json!({"uri": format!("spotify:track:{id}"), "decorations": {"identity": {"name": format!("Song {id}")}, "playback": {"duration_ms": 200_000}, "creators": [{"entity": {"decorations": {"identity": {"name": "The Stand-ins"}}}}]}}) }
fn state(id: &str, status: &str, at: u64) -> Value { json!({"type": "playback_state", "status": status, "item": item(id), "position": {"position_ms": at, "timestamp_ms": 0, "speed": 1.}, "audio_quality": {"tier": "lossless", "source_bit_depth": 24}}) }
fn playing(id: &str, at: u64) -> Live {
    let mut l = Live::default();
    l.begin(song(id).id, song(id), 200., 0.);
    l.hear(&state(id, "playing", at), 0, &plan_of(&[id]));
    l
}
fn on(l: &Live) -> &str { l.track.as_ref().map_or("", |t| t.id.trim_start_matches("spotify:track:")) }

#[test]
fn the_song_left_behind_doesnt_come_back_while_the_next_is_on_its_way() {
    let mut l = playing("a", 50_000);
    l.wanted = Some(Wanted { track: song("x"), before: song("a").id, from: 0., sent: false });
    let plan = plan_of(&["x", "y"]);
    assert_eq!(l.hear(&state("a", "playing", 51_000), 0, &plan), Then::Nothing);
    assert_eq!(l.hear(&json!({"type": "position_sync", "position": {"position_ms": 52_000}}), 0, &plan), Then::Nothing);
    assert_eq!(on(&l), "a");
    assert_eq!(l.hear(&json!({"type": "track_changed", "item": item("x")}), 0, &plan), Then::Show);
    assert_eq!((on(&l), l.playing, l.buffering), ("x", true, true));
    l.hear(&state("x", "playing", 400), 0, &plan);
    assert!(l.wanted.is_none() && !l.buffering && l.place() < 1.);
}
#[test]
fn a_song_restored_from_before_isnt_taken_for_the_one_asked_for() {
    let mut l = Live { wanted: Some(Wanted { track: song("x"), before: String::new(), from: 0., sent: false }), ..Default::default() };
    assert_eq!(l.hear(&state("old", "paused", 9_000), 0, &plan_of(&["x"])), Then::Nothing);
    assert!(l.wanted.is_some());
}
#[test]
fn another_release_of_the_song_keeps_its_place_in_the_queue() {
    let mut l = playing("a", 10_000);
    l.wanted = Some(Wanted { track: song("x"), before: song("a").id, from: 0., sent: true });
    let mut other = state("other", "playing", 0);
    other["item"]["decorations"]["identity"]["name"] = "Song x".into();
    l.hear(&other, 0, &plan_of(&["x"]));
    assert_eq!((on(&l), l.uri.as_str()), ("x", "spotify:track:other"));
}
#[test]
fn songs_follow_the_queue_even_where_the_player_would_go_elsewhere() {
    let mut l = playing("a", 199_500);
    assert_eq!(l.hear(&state("b", "playing", 0), 0, &plan_of(&["a", "b"])), Then::Show);
    assert_eq!(on(&l), "b");
    let mut l = playing("a", 199_500);
    assert_eq!(l.hear(&state("c", "playing", 0), 0, &plan_of(&["a", "b"])), Then::Begin(song("b")));
    // Picked on a phone in the middle of a song, it is what the person wants.
    let mut l = playing("a", 60_000);
    assert_eq!(l.hear(&state("c", "playing", 0), 0, &plan_of(&["a", "b"])), Then::Show);
    assert_eq!(on(&l), "c");
}
#[test]
fn the_end_of_the_queue_is_the_end_unless_similar_songs_are_wanted() {
    let mut l = playing("a", 199_500);
    assert_eq!(l.hear(&state("z", "playing", 0), 0, &plan_of(&["a"])), Then::End);
    let mut l = playing("a", 199_500);
    assert_eq!(l.hear(&state("z", "playing", 0), 0, &Plan { similar: true, ..plan_of(&["a"]) }), Then::Show);
    assert_eq!(on(&l), "z");
    // Back at the start of its list, which isn't a similar song.
    let mut l = playing("a", 199_500);
    l.list = vec![song("z").id];
    assert_eq!(l.hear(&state("z", "paused", 0), 0, &Plan { similar: true, ..plan_of(&["a"]) }), Then::End);
    let mut l = playing("a", 199_500);
    assert_eq!(l.hear(&json!({"type": "playback_changed", "status": "idle"}), 0, &plan_of(&["a"])), Then::End);
    let mut l = playing("a", 90_000);
    assert_eq!(l.hear(&json!({"type": "playback_changed", "status": "paused"}), 0, &plan_of(&["a"])), Then::Show);
}
#[test]
fn a_changed_queue_is_passed_on_once() {
    let mut l = playing("a", 10_000);
    let queue = |id: &str| json!({"type": "queue_changed", "upcoming": [{"item": item(id)}]});
    assert_eq!(l.hear(&queue("b"), 0, &plan_of(&["a", "b"])), Then::Nothing);
    assert_eq!(l.keep_to(&plan_of(&["a", "n", "b"])), Then::Tell(json!({"command": "add_to_queue", "uri": "spotify:track:n"})));
    assert_eq!(l.keep_to(&plan_of(&["a", "n", "b"])), Then::Nothing);
    assert_eq!(l.keep_to(&Plan { again: true, ..plan_of(&["a", "q"]) }), Then::Nothing);
}
#[test]
fn time_since_the_report_counts_but_not_a_clock_that_is_off() {
    let mut l = playing("a", 10_000);
    l.hear(&json!({"type": "position_sync", "position": {"position_ms": 20_000, "timestamp_ms": 1_000, "speed": 1.}}), 1_600, &Plan::default());
    assert!((l.place() - 20.6).abs() < 0.05);
    l.hear(&json!({"type": "position_sync", "position": {"position_ms": 20_000, "timestamp_ms": 1_000, "speed": 1.}}), 9_000_000, &Plan::default());
    assert!((l.place() - 20.).abs() < 0.05);
}

/// The whole way, from a click to the end of the queue, with a stand-in for Spotify.
#[test]
#[ignore = "needs python3; run with --ignored"]
fn plays_a_queue_through_a_stand_in() {
    let port = tiny_http::Server::http("127.0.0.1:0").unwrap().server_addr().to_ip().unwrap().port();
    let log = std::env::temp_dir().join(format!("skewplay-stand-in-{port}.log"));
    for (k, v) in [("SKEWPLAY_SOLOIST", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/spotify-stand-in.py").to_owned()), ("SKEWPLAY_SPOTIFY_API", format!("http://127.0.0.1:{port}")), ("SKEWPLAY_SPOTIFY_ACCOUNTS", format!("http://127.0.0.1:{port}")), ("SKEWPLAY_STAND_IN_PORT", port.to_string()), ("SKEWPLAY_STAND_IN_LOG", log.to_string_lossy().into_owned())] { std::env::set_var(k, v); }
    crate::native::init();
    auth::pretend("stale");
    set_secret("spotify", "kept").unwrap();
    set_key("a-key-for-tests").unwrap();
    let until = |what: &str, check: &dyn Fn(&crate::model::Snapshot) -> bool| {
        let began = Instant::now();
        loop {
            let s = crate::native::snapshot();
            if check(&s) { return began.elapsed(); }
            assert!(began.elapsed() < Duration::from_secs(15), "waited for {what}: {:?} at {} (playing {}, preparing {}, error {:?}) {:?}\n{}", s.current.map(|t| t.id), s.position, s.playing, s.preparing, s.error, status(), std::fs::read_to_string(&log).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let plays = |id: &'static str| move |s: &crate::model::Snapshot| s.playing && !s.preparing && s.audio.loaded_track == format!("spotify:track:{id}");
    let list = |ids: &[&str]| ids.iter().map(|i| song(i)).collect::<Vec<_>>();

    plan(list(&["a", "b", "c", "d"]), false, false);
    crate::native::play(song("a"), None);
    until("the first song", &plays("a"));
    until("its position", &|s| s.position > 0.3);
    assert_eq!(quality().as_deref(), Some("Lossless 24-bit"));
    crate::native::toggle();
    until("the pause", &|s| !s.playing);
    let at = crate::native::snapshot().position;
    std::thread::sleep(Duration::from_millis(300));
    assert!((crate::native::snapshot().position - at).abs() < 0.15, "a paused song stands still");
    crate::native::toggle();
    crate::native::seek(3.);
    until("the next song by itself", &plays("b"));
    // Something put into the queue comes next, without the player being started again.
    plan(list(&["b", "n", "c", "d"]), false, false);
    crate::native::seek(3.2);
    until("the song that was put in", &plays("n"));
    // The next button needs no request.
    let took = { crate::native::play(song("c"), None); until("the skip", &plays("c")) };
    assert!(took < Duration::from_millis(250), "skipping took {took:?}");
    plan(list(&["c"]), false, false);
    let ended = crate::native::snapshot().ended;
    crate::native::seek(3.4);
    until("the end", &|s| s.finished && !s.playing && s.ended == ended + 1);
    assert_eq!(crate::native::current().unwrap().id, "spotify:track:c", "the last song stays on show");
    crate::native::toggle();
    until("the last song again", &|s| plays("c")(s) && s.position < 2.);
    crate::native::volume(0.3);
    std::thread::sleep(Duration::from_millis(200));
    crate::native::stop();
    until("silence", &|s| !s.playing && s.current.is_none());
    std::thread::sleep(Duration::from_millis(300));
    let said = std::fs::read_to_string(&log).unwrap();
    assert!(said.contains(r#""command": "set_volume", "volume": 30"#), "{said}");
    assert!(!said.contains("plays spotify:track:d"), "{said}");
    assert_eq!(said.matches("asked /me/player/play").count(), 2, "only the first song and the replay are asked for:\n{said}");

    // Lists.
    assert_eq!(web::home().unwrap().shelves.len(), 4);
    let liked = web::library(crate::model::Kind::Songs).unwrap();
    assert_eq!(web::more(&liked.more.unwrap()).unwrap().tracks.len(), 13);
    assert_eq!(web::search("a & b", crate::model::Kind::Playlists).unwrap().tracks.len(), 1);
    let album = web::browse("spotify:album:al1").unwrap();
    assert_eq!((album.tracks.len(), album.tracks[0].album.as_str(), album.subtitle.as_str()), (9, "Discovery", "The Stand-ins · 2013 · 9 songs"));
    assert_eq!(web::browse("spotify:playlist:pl0").unwrap().tracks.len(), 12);
    let closed = web::browse("spotify:playlist:pl1").unwrap();
    assert!(closed.tracks.is_empty() && !closed.title.is_empty(), "a playlist Spotify won't list still opens");
    assert_eq!(web::browse("spotify:artist:ar1").unwrap().shelves.len(), 1);
    assert!(web::more("https://elsewhere.example/").is_err());
    // What moving playlists and new releases ask for.
    assert_eq!(web::playlists_by_me().unwrap().len(), 5);
    assert_eq!(web::all_songs(None).map(|(songs, lost)| (songs.len(), lost)), Ok((63, 0)), "likes, from two parts");
    assert_eq!(web::all_songs(Some("browse:spotify:playlist:pl0")).unwrap().0.len(), 12);
    assert_eq!(web::count("spotify:playlist:pl0"), Ok(12));
    assert_eq!(web::find_songs("a & b").unwrap().len(), 10);
    assert_eq!(web::create_playlist("Mine", &list(&["a"]).into_iter().map(|t| t.id).collect::<Vec<_>>()), Ok("spotify:playlist:new".into()));
    let records = web::records("spotify:artist:ar1").unwrap();
    assert_eq!((records.len(), records[0].1.as_str(), records[0].0.id.as_str()), (10, "2013-05-17", "browse:spotify:album:al0"));
    quit();
    let _ = std::fs::remove_file(&log);
}
