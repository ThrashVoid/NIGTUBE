use super::*;
use std::sync::mpsc::Receiver;

struct Home { shared: Arc<Shared>, running: Option<Running>, asked: Mutex<Receiver<Ask>>, at: String }
impl Drop for Home { fn drop(&mut self) { if let Some(r) = self.running.take() { r.end(Some(&self.shared)); } } }
fn track(id: &str, explicit: bool) -> Track { Track { id: id.into(), title: format!("Song {id}"), artist: "Band".into(), image: "https://example.com/a.jpg".into(), seconds: 200, explicit, ..Default::default() } }
fn home(file: Option<PathBuf>) -> Home {
    let (tx, asked) = mpsc::channel();
    let tx = Mutex::new(tx);
    let shared = Arc::new(Shared::new(file, Box::new(move |a| { let _ = tx.hold().send(a); }), |words, _| if words == "broken" { Err("No connection".into()) } else { Ok(vec![track("one", false), track("two", true), track("browse:x", false)]) }));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let running = run(shared.clone(), listener).unwrap();
    Home { at: format!("http://127.0.0.1:{}", running.port), shared, running: Some(running), asked: Mutex::new(asked) }
}
fn client() -> reqwest::blocking::Client { reqwest::blocking::Client::builder().no_proxy().build().unwrap() }
impl Home {
    fn get(&self, path: &str, key: &str) -> (u16, Value) {
        let r = client().get(format!("{}{path}", self.at)).header("Cookie", format!("{COOKIE}={key}")).send().unwrap();
        (r.status().as_u16(), r.json().unwrap_or_default())
    }
    fn post(&self, path: &str, key: &str, body: Value) -> (u16, Value) {
        let r = client().post(format!("{}{path}", self.at)).header("Cookie", format!("{COOKIE}={key}")).json(&body).send().unwrap();
        (r.status().as_u16(), r.json().unwrap_or_default())
    }
    fn paired(&self) -> String {
        let code = self.shared.code();
        let r = client().post(format!("{}/pair", self.at)).header("User-Agent", "Mozilla/5.0 (iPhone; CPU iPhone OS 20_0)").json(&json!({"code": code})).send().unwrap();
        assert_eq!(r.status(), 200);
        let set = r.headers()["Set-Cookie"].to_str().unwrap().to_owned();
        assert!(set.contains("HttpOnly") && set.contains("SameSite=Strict"));
        assert_eq!(self.asked.hold().recv().unwrap().0, Command::Paired("iPhone".into()));
        cookie(set.split(';').next().unwrap()).unwrap().into()
    }
}

#[test]
fn only_phones_that_knew_the_code_get_in() {
    let file = std::env::temp_dir().join(format!("skewplay-remote-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let h = home(Some(file.clone()));
    // The page opens for anyone; what plays doesn't.
    assert_eq!(h.get("/", "").0, 200);
    for path in ["/state", "/queue", "/words", "/search?q=a", "/cover/x"] { assert_eq!(h.get(path, "guess").0, 401, "{path}"); }
    assert_eq!(h.post("/do", "", json!({"what": "next"})).0, 401);
    // No code works until Settings shows one, and each lets one phone in.
    assert_eq!(h.post("/pair", "", json!({"code": ""})).0, 403);
    let code = h.shared.code();
    let key = h.paired();
    assert_eq!(h.post("/pair", "", json!({"code": code})).0, 403);
    assert_eq!(h.get("/queue", &key).0, 200);
    // The key itself isn't written down, and works after a restart.
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(!saved.contains(&key) && saved.contains("iPhone"));
    let later = home(Some(file.clone()));
    assert_eq!(later.get("/queue", &key).0, 200);
    later.shared.forget(&hash(&key));
    assert_eq!(later.get("/queue", &key).0, 401);
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn guessing_codes_is_stopped() {
    let h = home(None);
    let code = h.shared.code();
    let wrong = if code == "000000" { "000001" } else { "000000" };
    for _ in 0..TRIES { assert_eq!(h.post("/pair", "", json!({"code": wrong})).0, 403); }
    assert_eq!(h.post("/pair", "", json!({"code": h.shared.code()})).0, 429);
    assert_ne!(h.shared.code(), code);
}

#[test]
fn other_sites_and_other_networks_are_turned_away() {
    let h = home(None);
    let key = h.paired();
    let send = |host: Option<&str>, origin: &str| {
        let mut r = client().get(format!("{}/queue", h.at)).header("Cookie", format!("{COOKIE}={key}"));
        if let Some(host) = host { r = r.header("Host", host); }
        if !origin.is_empty() { r = r.header("Origin", origin); }
        r.send().unwrap().status().as_u16()
    };
    assert_eq!(send(None, ""), 200);
    assert_eq!(send(None, &h.at), 200);
    assert_eq!(send(None, "https://evil.example"), 403);
    assert_eq!(send(Some("evil.example:47860"), ""), 403);
    for (ip, home) in [("192.168.1.4", true), ("10.0.0.2", true), ("172.20.1.1", true), ("::ffff:192.168.1.4", true), ("8.8.8.8", false), ("172.32.0.1", false), ("2001:db8::1", false)] { assert_eq!(at_home(ip.parse().unwrap()), home, "{ip}"); }
}

#[test]
fn news_arrives_when_there_is_some() {
    let h = home(None);
    let key = h.paired();
    let now = Now { id: "one".into(), playing: true, speed: 1., duration: 200., ..Default::default() };
    h.shared.tell(now.clone(), 10., false, false);
    let v = h.get("/state?v=0", &key).1["v"].as_u64().unwrap();
    // A song that simply goes on is no news.
    h.shared.tell(now.clone(), 10.1, false, false);
    assert_eq!(h.shared.data.hold().version, v);
    std::thread::scope(|s| {
        let waiting = s.spawn(|| { let t = Instant::now(); (h.get(&format!("/state?v={v}"), &key).1, t.elapsed()) });
        std::thread::sleep(Duration::from_millis(300));
        h.shared.tell(now, 90., false, false);
        let (state, took) = waiting.join().unwrap();
        assert!(state["v"].as_u64().unwrap() > v && state["position"].as_f64().unwrap() >= 90.);
        assert!(took >= Duration::from_millis(250) && took < Duration::from_secs(5), "{took:?}");
    });
    // Turned off, nobody is left waiting, and the port is free again.
    let mut h = h;
    let v = h.shared.data.hold().version;
    std::thread::scope(|s| {
        let (at, key) = (h.at.clone(), key.clone());
        let waiting = s.spawn(move || client().get(format!("{at}/state?v={v}")).header("Cookie", format!("{COOKIE}={key}")).send().map(|r| r.status().as_u16()));
        std::thread::sleep(Duration::from_millis(300));
        let running = h.running.take().unwrap();
        let port = running.port;
        let t = Instant::now();
        running.end(Some(&h.shared));
        assert_ne!(waiting.join().unwrap().unwrap_or(503), 200);
        assert!(t.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(100));
        TcpListener::bind(("127.0.0.1", port)).expect("the port is let go");
    });
}

#[test]
fn what_phones_ask_for_reaches_the_window() {
    let h = home(None);
    let key = h.paired();
    let does = |body: Value, answer: Result<(), String>| std::thread::scope(|s| {
        let asked = s.spawn(|| h.post("/do", &key, body));
        let Ask(command, back) = h.asked.hold().recv_timeout(Duration::from_secs(5)).unwrap();
        back.send(answer).unwrap();
        (command, asked.join().unwrap())
    });
    assert_eq!(does(json!({"what": "play", "value": false}), Ok(())), (Command::Play(false), (200, json!({}))));
    assert_eq!(does(json!({"what": "volume", "value": 900}), Ok(())).0, Command::Volume(100.));
    assert_eq!(does(json!({"what": "repeat", "value": "one"}), Ok(())).0, Command::Repeat(crate::queue::Repeat::One));
    assert_eq!(does(json!({"what": "next"}), Err("No".into())).1, (409, json!({"error": "No"})));
    for bad in [json!({"what": "quit"}), json!({"what": "seek", "value": "x"}), json!({"what": "song", "value": "/etc/passwd"}), json!(7)] { assert_eq!(h.post("/do", &key, bad).0, 400); }
    // Only what a search found can be played, and explicit songs stay out when they are turned off.
    assert_eq!(h.get("/search?q=a", &key).1.as_array().unwrap().len(), 2);
    assert_eq!(does(json!({"what": "song", "value": "two", "among": ["one", "two", "gone"]}), Ok(())).0, Command::Song(track("two", true), vec![track("one", false), track("two", true)]));
    h.shared.tell(Now::default(), 0., true, false);
    assert_eq!(h.get("/search?q=a", &key).1.as_array().unwrap().len(), 1);
    assert_eq!(h.get("/search?q=broken", &key), (502, json!({"error": "No connection"})));
}

#[test]
fn only_covers_of_songs_on_show_are_given_out() {
    let dir = std::env::temp_dir().join(format!("skewplay-remote-covers-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("song.mp3"), b"no tags").unwrap();
    std::fs::write(dir.join("cover.jpg"), b"\xff\xd8 a picture").unwrap();
    let h = home(None);
    let key = h.paired();
    let image = format!("{}{}", crate::files::COVER, dir.join("song.mp3").display());
    h.shared.tell_queue(&[Track { image, ..track("file:song", false) }, Track { image: "http://plain.example/a.jpg".into(), ..track("b", false) }], true);
    let queue = h.get("/queue", &key).1;
    let cover = queue["songs"][0]["cover"].as_str().unwrap();
    assert!(!cover.contains("song"), "no paths of this computer");
    assert_eq!(queue["songs"][1]["cover"], "");
    let got = client().get(format!("{}{cover}", h.at)).header("Cookie", format!("{COOKIE}={key}")).send().unwrap();
    assert_eq!(got.headers()["Content-Type"], "image/jpeg");
    assert_eq!(got.bytes().unwrap().as_ref(), b"\xff\xd8 a picture");
    for path in ["/cover/other", "/cover/../../secret", "/remote.json"] { assert_eq!(h.get(path, &key).0, 404); }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_address_on_the_home_network_comes_first() {
    let ip = |s: &str| s.parse::<IpAddr>().unwrap();
    let all = vec![
        ("vEthernet (WSL)".into(), ip("172.28.0.1")), ("NordLynx".into(), ip("10.5.0.2")), ("Loopback".into(), ip("127.0.0.1")),
        ("Ethernet".into(), ip("192.168.56.7")), ("Wi-Fi".into(), ip("192.168.1.20")), ("Wi-Fi".into(), ip("fe80::1")), ("Mobile".into(), ip("100.70.1.1")),
    ];
    let first = |way| ranked(all.clone(), way).first().unwrap().to_string();
    assert_eq!(first(Some(ip("192.168.56.7"))), "192.168.56.7");
    // Also when a VPN has the way to the internet.
    assert_eq!(first(Some(ip("10.5.0.2"))), "192.168.1.20");
    assert_eq!(ranked(all.clone(), None).len(), 4);
}

/// Serves the page with a few songs, to look at it in a browser. Say where the covers are:
/// `REMOTE_COVERS=https://… cargo test remote_page -- --ignored --nocapture`, then press Ctrl C.
#[test]
#[ignore = "runs until it is stopped"]
fn remote_page_to_look_at() {
    let h = home(None);
    let names = [("Blinding Lights", "The Weeknd"), ("Midnight City", "M83"), ("A Song With a Name That Goes On for Longer Than Any Phone Is Wide", "Band · Another Band"), ("Nightcall", "Kavinsky"), ("Instant Crush", "Daft Punk"), ("Resonance", "Home"), ("Tum Hi Ho", "Arijit Singh"), ("Genesis", "Justice"), ("Innerbloom", "RÜFÜS DU SOL")];
    let covers = std::env::var("REMOTE_COVERS").unwrap_or_default();
    let songs: Vec<_> = names.iter().enumerate().map(|(i, (t, a))| Track { title: (*t).into(), artist: (*a).into(), image: format!("{covers}/{}.png", i % 4), ..track(&i.to_string(), false) }).collect();
    h.shared.tell_queue(&songs, true);
    h.shared.change(|d| { d.version += 1; d.words = (d.version, json!({"loading": false, "instrumental": false, "plain": "", "lines": (0..40).map(|i| json!([i * 4, if i % 9 == 8 { String::new() } else { format!("Line {i} of a song that is sung for a little while") }])).collect::<Vec<_>>()})); });
    let mut now = Now { id: "0".into(), title: names[0].0.into(), artist: names[0].1.into(), cover: songs[0].image.clone(), playing: true, duration: 200., speed: 1., volume: 60., repeat: "off", liked: Some(false), accent: "#ff8f8a".into(), stage: "#241013".into(), ..Default::default() };
    h.shared.tell(now.clone(), 20., false, false);
    println!("{}/#{}", h.at, h.shared.code());
    while let Ok(Ask(command, answer)) = h.asked.hold().recv() {
        println!("{command:?}");
        let mut at = h.shared.data.hold().place();
        match command {
            Command::Play(on) => now.playing = on,
            Command::Volume(v) => now.volume = v,
            Command::Shuffle(on) => now.shuffle = on,
            Command::Repeat(r) => now.repeat = repeat(r),
            Command::Like(on) => now.liked = Some(on),
            Command::Seek(to) | Command::Line(to) => at = to,
            Command::Queued(id) => { let i: usize = id.parse().unwrap(); (now.id, now.title, now.artist, now.cover, at) = (id, names[i].0.into(), names[i].1.into(), songs[i].image.clone(), 0.); }
            Command::Previous => { let _ = answer.send(Err("There is no song before this one.".into())); continue; }
            _ => {}
        }
        h.shared.tell(now.clone(), at, false, false);
        let _ = answer.send(Ok(()));
    }
}
