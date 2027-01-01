//! What SkewPlay suggests by itself: Home's own rows, the radio behind the queue, and the songs on
//! this computer that a search looks through. All of it works off the UI thread; `Message::Ours`
//! brings it back.
use crate::foryou::{self, Mixes, FRESH, PICKED};
use crate::matching::{key, Index};
use crate::model::{HomeShelf, Track};
use crate::similar::{self, Mood};
use crate::taste::{self, Part, Taste};
use crate::{find, queue, stats, store, Message, NoticeAction, SkewPlay};
use std::{collections::HashSet, sync::Arc, time::{Duration, Instant}};

/// Something that was worked out on another thread.
pub(crate) enum News {
    Learned(Arc<Taste>, Option<Mixes>),
    Mixes(Mixes),
    Index(Arc<Index>),
    /// The songs a radio goes on with, for the queue that ended with this song.
    Radio { end: String, songs: Result<Vec<Track>, String> },
    /// A place answered the search that the view with this id shows.
    Found(u64, find::Place, Result<find::Part, String>),
}

#[derive(Default)]
pub(crate) struct State {
    pub taste: Arc<Taste>,
    /// What the taste was last learned from, and when.
    learned: Option<(u64, Instant)>,
    learning: bool,
    /// Everything that can be searched without the network.
    pub index: Arc<Index>,
    indexed: Option<u64>,
    indexing: bool,
    mixes: Mixes,
    /// New picks are on their way; when they last were asked for; how often someone wanted others.
    gathering: bool,
    gathered: Option<Instant>,
    turn: u64,
    /// Home as the service has it.
    service: Vec<HomeShelf>,
    /// Home is no longer what it would be now.
    stale: bool,
    pub mood: Mood,
    /// A radio is being asked; the song after which it last failed, and when.
    tuning: bool,
    silent: Option<(String, Instant)>,
    /// The queue has ended, and since when the radio's next song is waited for.
    pub owed: Option<Instant>,
    /// The song that was last turned down, to take that back.
    refused: Option<Track>,
    previewed: bool,
}

impl State { pub fn new(mood: &str) -> Self { Self { mood: Mood::from_name(mood), ..Default::default() } } }
fn mixes_file() -> std::path::PathBuf { crate::native::data_dir().join("for-you.json") }
/// Learning anew while music plays doesn't have to happen after every song.
const PATIENCE: Duration = Duration::from_secs(300);
/// Music that starts by itself long after it stopped would only startle.
const OWED: Duration = Duration::from_secs(150);

impl SkewPlay {
    pub(crate) fn ours(&mut self, news: News) {
        match news {
            News::Learned(taste, mixes) => {
                self.ours.learning = false;
                self.ours.taste = taste;
                if let Some(mixes) = mixes { self.ours.mixes = mixes; }
                self.ours.stale = true;
            }
            News::Mixes(mixes) => {
                self.ours.gathering = false;
                if !mixes.all.is_empty() { self.ours.mixes = mixes; self.ours.stale = true; }
            }
            News::Index(index) => {
                self.ours.index = index;
                self.ours.indexing = false;
                // What is being typed can now be answered better.
                if self.suggestions.open && !self.query.trim().is_empty() && self.suggestions.selected.is_none() { self.suggest(); }
            }
            News::Radio { end, songs } => self.tuned(end, songs),
            News::Found(id, place, part) => self.found(id, place, part),
        }
    }

    /// Keeps the taste, the picks and Home up to date. Called all the time; does little.
    pub(crate) fn follow_taste(&mut self) {
        if self.alone() { return; }
        let now = stats::version().wrapping_mul(31).wrapping_add(self.recent.len() as u64);
        let late = self.ours.learned.is_none_or(|(of, at)| of != now && at.elapsed() > PATIENCE);
        if late && !self.ours.learning {
            let first = self.ours.learned.is_none();
            self.ours.learned = Some((now, Instant::now()));
            self.ours.learning = true;
            let (tx, recent) = (self.tx.clone(), self.recent.clone());
            std::thread::spawn(move || {
                let mixes = first.then(|| std::fs::read(mixes_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
                let _ = tx.send(Message::Ours(News::Learned(Arc::new(taste::read(&recent)), mixes)));
            });
        }
        if !self.ours.learning && !self.ours.taste.is_empty() && !self.ours.gathering {
            let old = stats::now().0 - self.ours.mixes.at > FRESH;
            // After a failure, a while later again.
            if old && self.ours.gathered.is_none_or(|t| t.elapsed() > Duration::from_secs(900)) { self.gather_picks(); }
        }
        // Rows don't move while someone looks at them, unless there were none of their own yet.
        let looking = self.nav.view.page == "home" && !self.full_player && !self.hidden();
        if self.ours.stale && (!looking || !self.home.iter().any(|s| s.title == PICKED)) { self.lay_home(); }
    }
    fn gather_picks(&mut self) {
        self.ours.gathering = true;
        self.ours.gathered = Some(Instant::now());
        let (tx, taste, turn) = (self.tx.clone(), self.ours.taste.clone(), self.ours.turn);
        std::thread::spawn(move || {
            let (at, _) = stats::now();
            let mixes = Mixes { at, all: foryou::gather(foryou::seeds(&taste, at / 86_400, turn), &similar::online) };
            if !mixes.all.is_empty() { if let Ok(bytes) = serde_json::to_vec(&mixes) { let _ = store::write(&mixes_file(), &bytes); } }
            let _ = tx.send(Message::Ours(News::Mixes(mixes)));
        });
    }
    /// Other picks are wanted.
    pub(crate) fn more_picks(&mut self) {
        if self.alone() || self.ours.gathering || self.ours.taste.is_empty() { return; }
        self.ours.turn += 1;
        self.gather_picks();
    }
    /// The service's Home has come.
    pub(crate) fn set_service_home(&mut self, shelves: Vec<HomeShelf>) {
        self.ours.service = shelves;
        self.lay_home();
    }
    pub(crate) fn lay_home(&mut self) {
        self.ours.stale = false;
        let clean = self.clean;
        let keep = |t: &Track| !(clean && t.explicit);
        let mut service = self.ours.service.clone();
        for s in &mut service { s.tracks.retain(keep); }
        // A song that is no longer known, as the listening was cleared, suggests nothing either.
        let mixes: Vec<_> = self.ours.mixes.all.iter().filter(|m| self.ours.taste.heard(&m.seed).is_some()).cloned().map(|mut m| { m.songs.retain(keep); m }).collect();
        let (at, zone) = stats::now();
        self.home = foryou::lay(&self.ours.taste, &mixes, &service, at, Part::at(at, zone));
        if clean { for s in &mut self.home { s.tracks.retain(keep); } self.home.retain(|s| !s.tracks.is_empty()); }
    }
    /// Never suggests a song again, or takes that back.
    pub(crate) fn not_for_me(&mut self, track: Track) {
        self.change_taste(&track, true);
        for s in &mut self.home { s.tracks.retain(|t| t.id != track.id); }
        self.home.retain(|s| !s.tracks.is_empty());
        if self.queue.is_similar(&track) { if let Some(i) = self.queue.tracks.iter().position(|t| t.id == track.id).filter(|i| self.queue.cursor.is_none_or(|c| *i > c)) { self.queue.remove(i); } }
        self.show_notice(&format!("“{}” won't be suggested again", taste::name(&track)), Some(NoticeAction::Suggest));
        self.ours.refused = Some(track);
    }
    pub(crate) fn suggest_again(&mut self) {
        let Some(track) = self.ours.refused.take() else { return };
        self.change_taste(&track, false);
        self.lay_home();
    }
    fn change_taste(&mut self, track: &Track, off: bool) {
        if !self.alone() { taste::refuse(track, off); }
        let mut taste = (*self.ours.taste).clone();
        taste.set_off(track, off);
        self.ours.taste = Arc::new(taste);
    }

    /// Everything that can be found without asking anyone, made ready to be searched.
    pub(crate) fn index_songs(&mut self) {
        use std::hash::{Hash, Hasher};
        if self.ours.indexing || self.alone() { return; }
        let files = crate::files::get();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (files.version, self.recent.len(), self.recent.first().map(|r| &r.track.id), self.snapshot.jobs.len(), self.ours.service.len(), self.ours.taste.songs.len()).hash(&mut h);
        let stamp = h.finish();
        if self.ours.indexed.replace(stamp) == Some(stamp) { return; }
        self.ours.indexing = true;
        let saved: Vec<Track> = self.snapshot.jobs.iter().filter(|j| j.playable()).map(|j| j.track.clone()).collect();
        let recent: Vec<Track> = self.recent.iter().map(|r| r.track.clone()).collect();
        let (home, taste, tx) = (self.home.clone(), self.ours.taste.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let mut seen = HashSet::new();
            let heard = taste.songs.values().map(|h| h.track.clone());
            let all = files.songs.iter().map(|s| s.track.clone()).chain(saved).chain(recent).chain(heard).chain(home.into_iter().flat_map(|s| s.tracks)).filter(|t| !t.title.is_empty() && seen.insert((t.is_spotify(), if t.is_collection() { t.id.clone() } else { key(t) })));
            let index = Arc::new(Index::new(all));
            let _ = tx.send(Message::Ours(News::Index(index)));
        });
    }

    /// Whether the queue goes on by itself after its last song.
    pub(crate) fn goes_on(&self) -> bool { (self.autoplay || self.queue.radio) && self.queue.repeat == queue::Repeat::Off }
    /// Asks for more songs like those of the queue while a few are still to come.
    pub(crate) fn autoplay_ahead(&mut self) {
        if self.following() || !self.goes_on() || self.snapshot.current.is_none() || self.alone() { return; }
        if self.snapshot.finished {
            // Stopped by the sleep timer, or too long ago.
            if self.ours.owed.is_none_or(|since| since.elapsed() > OWED) { return; }
            if self.queue.left() > 0 {
                if let Some(track) = self.queue.advance(false, true) { self.auto_started = true; self.start(track); }
                return;
            }
        }
        if self.ours.tuning { return; }
        // Spotify's own player goes on by itself.
        if self.queue.left() > similar::LEFT || self.queue.current().is_none_or(Track::is_spotify) { return; }
        let Some(end) = self.queue.tracks.last().map(|t| t.id.clone()) else { return };
        if self.ours.silent.as_ref().is_some_and(|(at, when)| *at == end && when.elapsed() < Duration::from_secs(45)) { return; }
        self.tune(end);
    }
    fn tune(&mut self, end: String) {
        // Those picked by hand say what is wanted; the radio's own only help out.
        let heard = &self.queue.tracks[..self.queue.cursor.map_or(0, |c| c + 1).min(self.queue.tracks.len())];
        let (radio, picked): (Vec<&Track>, Vec<&Track>) = heard.iter().rev().filter(|t| !t.is_spotify()).partition(|t| self.queue.is_similar(t));
        let seeds: Vec<Track> = picked.iter().take(2).chain(radio.iter().take(1)).chain(picked.iter().skip(2).take(2)).chain(radio.iter().skip(1).take(2)).map(|t| (*t).clone()).collect();
        if seeds.is_empty() { return; }
        self.ours.tuning = true;
        let last: Vec<Track> = self.queue.tracks.iter().rev().take(4).rev().cloned().collect();
        let known: HashSet<String> = self.queue.tracks.iter().chain(self.recent.iter().take(40).map(|r| &r.track)).map(key).collect();
        let (tx, taste, mood, clean) = (self.tx.clone(), self.ours.taste.clone(), self.ours.mood, self.clean);
        std::thread::spawn(move || {
            let radio = |t: &Track| similar::online(t).map(|mut songs| { songs.retain(|s| !(clean && s.explicit)); songs });
            let songs = similar::go_on(&seeds, &last, &taste, &known, mood, &radio).or_else(|why| {
                let files: Vec<Track> = crate::files::get().songs.iter().map(|s| s.track.clone()).filter(|t| !(clean && t.explicit)).collect();
                Some(similar::from_files(&seeds[0], &files, &taste, &known)).filter(|s| !s.is_empty()).ok_or(why)
            });
            let _ = tx.send(Message::Ours(News::Radio { end, songs }));
        });
    }
    fn tuned(&mut self, end: String, songs: Result<Vec<Track>, String>) {
        self.ours.tuning = false;
        // Another queue has begun meanwhile, or the radio was turned off.
        if self.following() || !self.goes_on() || self.queue.tracks.last().is_none_or(|t| t.id != end) { return; }
        let songs = match songs { Ok(songs) => songs, Err(why) => { crate::trace::log("radio", why); self.ours.silent = Some((end, Instant::now())); return; } };
        self.queue.go_on(songs);
        crate::native::warm(self.queue.upcoming());
    }
    /// Plays a song and goes on with others like it, for as long as anyone listens.
    pub(crate) fn start_radio(&mut self, track: Track) {
        if self.asks(crate::together::Ask::Radio(track.clone())) { return; }
        let playing = self.snapshot.current.as_ref().is_some_and(|t| t.id == track.id) && !self.snapshot.finished;
        self.queue.seed(vec![track.clone()], &track);
        (self.queue.radio, self.queue.repeat) = (true, queue::Repeat::Off);
        self.auto_started = false;
        self.failures = 0;
        self.ours.silent = None;
        if !self.alone() { self.tune(track.id.clone()); }
        if playing { crate::native::set_playing(true); } else { self.start(track.clone()); }
        self.show_notice(&format!("Radio from “{}”", taste::name(&track)), Some(NoticeAction::Queue));
    }
    /// The radio goes on with more that is known, or more that is new.
    pub(crate) fn set_mood(&mut self, mood: Mood) {
        if self.ours.mood == mood { return; }
        self.ours.mood = mood;
        self.save_preferences();
        self.queue.drop_similar();
        self.ours.silent = None;
    }

    /// Previews show Home as it would be made from made-up listens and answers.
    pub(crate) fn preview_ours(&mut self, fixture: &serde_json::Value) {
        if std::mem::replace(&mut self.ours.previewed, true) {
            if fixture["for_you"].as_bool() == Some(true) { self.lay_home(); }
            return;
        }
        let list = |v: &serde_json::Value| -> Vec<Track> { serde_json::from_value(v.clone()).unwrap_or_default() };
        if fixture["for_you"].as_bool() == Some(true) {
            self.ours.taste = Arc::new(taste::read(&self.recent));
            self.ours.mixes = serde_json::from_value(fixture["mixes"].clone()).unwrap_or_default();
            self.ours.service = serde_json::from_value(fixture["service"].clone()).unwrap_or_default();
            self.lay_home();
        }
        if let Ok(searches) = serde_json::from_value(fixture["searches"].clone()) { self.suggestions = crate::suggestions::Suggestions::with_recent(searches); }
        for t in list(&fixture["radio"]) { self.queue.go_on([t]); }
        if let Some(mood) = fixture["mood"].as_str() { self.ours.mood = Mood::from_name(mood); }
        if let Ok(parts) = serde_json::from_value::<Vec<find::Part>>(fixture["found"].clone()) { self.preview_found(parts, fixture); }
        if let Some(query) = fixture["suggestion_query"].as_str() {
            self.query = query.into();
            self.ours.index = Arc::new(Index::new(list(&fixture["suggestion_local"])));
            self.suggest();
            let words = serde_json::from_value(fixture["suggestion_items"].clone()).unwrap_or_default();
            if let Some((g, ..)) = self.suggestions.request(Instant::now() + Duration::from_secs(1), true) { self.suggestions.receive(g, Ok((words, list(&fixture["suggestion_things"])))); }
            for _ in 0..fixture["suggestion_step"].as_u64().unwrap_or(1) { self.suggestions.step(false); }
        }
    }
}
