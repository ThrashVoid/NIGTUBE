//! Rooms of several friends, each with their own thread and connection, over a real relay on this
//! computer.
use super::*;
use std::sync::{mpsc as std_mpsc, OnceLock};
use std::time::{Duration, Instant};

fn relay() {
    static RELAY: OnceLock<()> = OnceLock::new();
    RELAY.get_or_init(|| {
        let (up, ready) = std_mpsc::channel();
        std::thread::spawn(move || tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap().block_on(async move {
            use iroh_relay::server::{RelayConfig, Server, ServerConfig};
            let mut config: ServerConfig = Default::default();
            config.relay = Some(RelayConfig::new(([127, 0, 0, 1], 0)));
            let server = Server::spawn(config).await.unwrap();
            up.send(server.http_addr().unwrap()).unwrap();
            std::future::pending::<()>().await;
        }));
        std::env::set_var("SKEWPLAY_RELAY", format!("http://{}", ready.recv().unwrap()));
    });
}
struct Friend { room: Room, news: std_mpsc::Receiver<News>, heard: Vec<News> }
impl Friend {
    fn new(code: Option<&str>, name: &str) -> Self {
        relay();
        let (tell, news) = std_mpsc::channel();
        Self { room: Room::enter(code.map(|c| Code::find(c).unwrap()), name, Rules::default(), move |n| { let _ = tell.send(n); }), news, heard: Vec::new() }
    }
    fn until(&mut self, what: &str, seconds: u64, is: impl Fn(&News) -> bool) -> News {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            match self.news.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(n) => { eprintln!("{:?} {} {n:?}", started().elapsed(), self.room.me().get(..4).unwrap_or_default()); self.heard.push(n.clone()); if is(&n) { return n; } }
                Err(_) => panic!("{what} didn't happen; heard {:?}", self.heard),
            }
        }
    }
    fn code(&self) -> String { self.room.shown_code().unwrap() }
    fn names(&self) -> Vec<String> { self.room.people().into_iter().map(|p| p.name).collect() }
}
fn wait(what: &str, seconds: u64, is: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(seconds);
    while !is() { assert!(Instant::now() < end, "{what} didn't happen"); std::thread::sleep(Duration::from_millis(10)); }
}
fn song(id: &str) -> Track { Track { id: id.into(), title: id.into(), ..Default::default() } }
fn playing(room: &Room, id: &str, position: f64) -> Now { Now { song: Some(song(id)), playing: true, moving: true, position, at: room.time(), speed: 1., length: 200., then: String::new() } }
fn host() -> Friend { let mut h = Friend::new(None, "Maya"); h.until("the room", 15, |n| *n == News::In { host: true }); h }
fn join(code: &str, name: &str) -> Friend { let mut f = Friend::new(Some(code), name); f.until("getting in", 15, |n| *n == News::In { host: false }); f }

#[test]
fn friends_hear_the_same_place_and_ask_for_changes() {
    let mut h = host();
    h.room.plays(playing(&h.room, "AAAAAAAAAAA", 42.));
    h.room.queued(vec![song("BBBBBBBBBBB")]);
    let mut a = join(&format!("Listen with me: {}!", h.code()), "Ana");
    let mut b = join(&h.code(), "Ben");
    h.until("Ben coming", 5, |n| *n == News::Came("Ben".into()));
    a.until("Ben coming", 5, |n| *n == News::Came("Ben".into()));
    assert_eq!(h.names(), ["Maya", "Ana", "Ben"]);
    wait("Ben's list", 5, || b.names() == ["Maya", "Ana", "Ben"]);
    // Everyone finds the song at the same place, whatever their own clocks say.
    let place = |f: &Friend| f.room.now().place(f.room.time());
    for f in [&a, &b] { assert!((place(f) - place(&h)).abs() < 0.03, "{} and {}", place(f), place(&h)); assert_eq!(f.room.queue().1, [song("BBBBBBBBBBB")]); }
    assert!(place(&h) > 42.);
    a.room.ask(Ask::Seek(10.));
    h.until("the wish", 5, |n| *n == News::Asked("Ana".into(), Ask::Seek(10.)));
    h.room.plays(playing(&h.room, "AAAAAAAAAAA", 10.));
    b.until("the jump", 5, |n| *n == News::Changed);
    wait("the jump", 5, || (place(&b) - place(&h)).abs() < 0.03 && place(&b) < 12.);
    a.room.how(How::Without);
    wait("how Ana does", 5, || b.room.people()[1].how == How::Without);
    b.room.rename("Benny");
    wait("the new name", 5, || a.names()[2] == "Benny");
    // Without leave to change things, a wish goes nowhere.
    h.room.set_rules(Rules { shared: false, closed: true });
    wait("the rules", 5, || !a.room.may() && h.room.may());
    a.room.ask(Ask::Next);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!h.news.try_iter().any(|n| matches!(n, News::Asked(..))));
    let mut c = Friend::new(Some(&h.code()), "Cem");
    assert!(matches!(c.until("the closed door", 15, |n| matches!(n, News::Over(_))), News::Over(why) if why.contains("closed")));
    h.room.remove(&b.room.me());
    assert!(matches!(b.until("the end", 5, |n| matches!(n, News::Over(_))), News::Over(why) if why.contains("removed")));
    a.until("Ben going", 5, |n| *n == News::Went("Benny".into()));
    a.room.leave(false);
    assert_eq!(a.until("leaving", 5, |n| matches!(n, News::Over(_))), News::Over(String::new()));
    h.until("Ana going", 5, |n| *n == News::Went("Ana".into()));
    h.room.leave(false);
    h.until("closing", 5, |n| *n == News::Over(String::new()));
}
#[test]
fn a_room_goes_on_without_its_host_or_ends_with_it() {
    let mut h = host();
    h.room.plays(playing(&h.room, "AAAAAAAAAAA", 5.));
    let (mut a, mut b) = (join(&h.code(), "Ana"), join(&h.code(), "Ben"));
    wait("everyone", 5, || a.names().len() == 3);
    let before = a.room.now().place(a.room.time());
    let asked = Instant::now();
    h.room.leave(false);
    a.until("Ana's turn", 10, |n| *n == News::In { host: true });
    assert!((a.room.now().place(a.room.time()) - before - asked.elapsed().as_secs_f64()).abs() < 0.1, "the song goes on where it was");
    assert!(a.room.host() && a.room.now().song.is_some());
    b.until("Ben following", 25, |n| *n == News::In { host: false });
    wait("who is left", 5, || b.names() == ["Ana", "Ben"] && a.names() == ["Ana", "Ben"]);
    let mut c = join(&b.code(), "Cem");
    a.room.leave(true);
    for f in [&mut b, &mut c] { assert!(matches!(f.until("the end", 5, |n| matches!(n, News::Over(_))), News::Over(why) if why.contains("Ana ended"))); }
}
#[test]
fn a_host_that_breaks_down_is_replaced_and_comes_back_as_a_friend() {
    let mut h = host();
    let (mut a, mut b) = (join(&h.code(), "Ana"), join(&h.code(), "Ben"));
    wait("everyone", 5, || b.names().len() == 3);
    h.room.tell(Do::Freeze(Duration::from_secs(30)));
    a.until("the loss", 15, |n| *n == News::Lost);
    a.until("Ana's turn", 25, |n| *n == News::In { host: true });
    b.until("Ben following", 25, |n| *n == News::In { host: false });
    assert!(!b.room.host());
    h.until("Maya back", 40, |n| *n == News::In { host: false });
    wait("everyone again", 10, || { let mut n = a.names(); n.sort(); n == ["Ana", "Ben", "Maya"] && a.room.host() });
}
#[test]
fn a_short_loss_keeps_the_place() {
    let h = host();
    let mut a = join(&h.code(), "Ana");
    a.room.tell(Do::Freeze(Duration::from_secs(12)));
    wait("Ana away", 15, || h.room.people().get(1).is_some_and(|p| p.how == How::Away));
    a.until("Ana back", 25, |n| *n == News::In { host: false });
    wait("the same Ana", 10, || h.room.host() && h.room.people().len() == 2 && h.room.people()[1].how != How::Away);
    assert!(!h.news.try_iter().any(|n| matches!(n, News::Went(_))));
}
#[test]
fn a_code_nobody_uses_says_so() {
    relay();
    let mut f = Friend::new(Some(&Code::new('Z').shown()), "Ana");
    assert!(matches!(f.until("the answer", 25, |n| matches!(n, News::Over(_))), News::Over(why) if why.contains("Nobody is listening")));
}
/// Since when the tests run, for the times they print.
fn started() -> Instant { static AT: OnceLock<Instant> = OnceLock::new(); *AT.get_or_init(Instant::now) }
