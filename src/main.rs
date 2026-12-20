#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod audio;
mod brand;
mod buttons;
#[cfg(not(target_arch = "wasm32"))]
mod cover_loader;
mod glass;
mod icons;
mod lyrics;
mod model;
mod music;
mod oauth_config;
#[cfg(feature = "desktop")]
mod native;
#[cfg(feature = "desktop")]
mod update;
#[cfg(feature="desktop")]
mod stream_audio;
#[cfg(feature="desktop")]
mod player_api;
mod trace;
mod palette;
mod presentation;
mod queue;
mod suggestions;
mod theme;
mod ui;
#[cfg(all(windows,feature="desktop"))]
mod desktop;
#[cfg(all(windows,feature="desktop"))]
mod embedded;
#[cfg(feature="desktop")]
mod signin;
use eframe::egui::{self, Pos2, Rect, Vec2};
use model::*;
use std::sync::{mpsc, Arc, Mutex};
/// Home warms only this many first-shelf tracks, once the final feed arrives.
const HOME_WARM_TRACKS: usize = 4;
#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    native::init();
    let preview=std::env::args().any(|a|a=="--render-preview");
    let size=std::env::args().position(|a|a=="--preview-size").and_then(|i|std::env::args().nth(i+1)).and_then(|v|v.split_once('x').and_then(|(w,h)|Some([w.parse::<f32>().ok()?,h.parse::<f32>().ok()?]))).unwrap_or([1460.,960.]);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("NIGTUBE")
            .with_icon(brand::icon())
            .with_maximized(!preview)
            .with_visible(!preview)
            .with_inner_size(size)
            .with_min_inner_size([1040., 700.])
            // Opaque: the glass frosts the app's own backdrop, never the desktop behind it.
            .with_transparent(false),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "NIGTUBE",
        options,
        Box::new(|cc| Ok(Box::new(Nigtube::new(cc)))),
    )
}
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window().unwrap().document().unwrap();
        let canvas = document
            .get_element_by_id("nigtube-canvas")
            .unwrap()
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .unwrap();
        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(Nigtube::new(cc)))),
            )
            .await
            .expect("NIGTUBE web renderer");
    });
}
enum Message {
    Tracks(Result<Vec<Track>, String>, bool),
    /// Home load generation, result, and whether this is the load's final message.
    Home(u64, Result<HomeFeed, music::MusicError>, bool),
    Login(Result<(), String>),
    Lyrics(String, Result<lyrics::Lyrics, String>),
    Accent(String, palette::Palette),
    /// The smudged cover of a song, for the backdrop while it plays.
    Smudge(String, Option<Arc<glass::Smudge>>),
    Suggestions(u64,Result<Vec<String>,String>),
    #[cfg(all(windows,feature="desktop"))]
    Media(desktop::Action),
    /// The download folder chosen in the system picker (`None`: cancelled).
    Folder(Option<std::path::PathBuf>),
    /// The update installer is running: close so it can replace NIGTUBE.
    UpdateInstalling,
}
struct Nigtube {
    queue: queue::Queue,
    queue_open: bool,
    queue_drag: Option<usize>,
    ended_seen: u64,
    lyrics_manual_until: f64,
    /// Floating lyrics: per-line springs, the scroll they head for, and the lyrics they belong to.
    lyric_springs: Vec<ui::float_lyrics::Spring>,
    lyric_scroll: f32,
    lyric_motion_key: String,
    /// Lyrics shown as a text thread (default) or as the floating, Apple Music-style column.
    lyrics_thread: bool,
    /// Text-thread lyrics: per-line springs, the reader's scroll back through history, and the
    /// lyrics they belong to.
    thread_springs: Vec<Option<ui::float_lyrics::Spring>>,
    thread_scroll: f32,
    thread_key: String,
    /// The full-screen Up next card's rect from the last frame, drawn as a glass pane.
    full_card: Option<Rect>,
    #[cfg(all(windows,feature="desktop"))]
    desktop: Option<desktop::Integration>,
    suggestions: suggestions::Suggestions,
    #[cfg(all(windows,feature="desktop"))]
    online: Option<embedded::Player>,
    #[cfg(all(windows,feature="desktop"))]
    online_idle: Option<std::time::Instant>,
    /// In-app Google sign-in page while it is open.
    #[cfg(all(windows,feature="desktop"))]
    signin: Option<signin::SignIn>,
    /// Sign-in requested this frame (true: start from a clean Google session).
    signin_request: Option<bool>,
    search_focus: bool,
    collection_title: String,
    preview_path: Option<std::path::PathBuf>,
    preview_requested: bool,
    /// Preview fixtures may click once (`"click": [x, y]`, optional `"secondary": true`) to open menus.
    preview_click_step: u8,
    preview_fixture: Option<serde_json::Value>,
    online_bounds: Option<Rect>,
    #[cfg(all(windows,feature="desktop"))]
    online_parked: bool,
    full_player: bool,
    full_lyrics: bool,
    logo: egui::TextureHandle,
    intro_started: Option<std::time::Instant>,
    intro_finished: bool,
    intro_freeze: Option<f32>,
    snapshot: Snapshot,
    page: String,
    query: String,
    tracks: Vec<Track>,
    playlists: bool,
    busy: bool,
    error: String,
    notice: String,
    notice_since: std::time::Instant,
    tx: mpsc::Sender<Message>,
    rx: mpsc::Receiver<Message>,
    live: bool,
    /// Frosted-glass backdrop shader; `None` when the GPU can't run it (the solid look is used).
    shader: Option<Arc<Mutex<glass::Glass>>>,
    /// Glass panels. Always on; false only when rendering the no-GPU fallback preview.
    glass: bool,
    /// Appearance: how much of the desktop shows through the window (0–1). The window is
    /// always glass and see-through; there is no solid setting.
    /// Glass style: liquid (clear, lens-like) instead of frosted.
    liquid: bool,
    /// Open Now Playing in operating-system full screen.
    fullscreen_now_playing: bool,
    /// Look for a newer build at start and every six hours.
    auto_update: bool,
    /// The library sidebar is open (labels) or folded to an icon strip.
    sidebar_open: bool,
    accent: [f32; 3],
    target_accent: [f32; 3],
    secondary: [f32; 3],
    target_secondary: [f32; 3],
    art_key: String,
    palette_cache: std::collections::HashMap<String, palette::Palette>,
    /// Smudged covers by track id (`None` once a cover failed to load), and the backdrop
    /// they make: the cover shown, the one it fades in over, the fade, and how much shows.
    smudges: std::collections::HashMap<String, Option<Arc<glass::Smudge>>>,
    art_now: Option<Arc<glass::Smudge>>,
    art_before: Option<Arc<glass::Smudge>>,
    art_mix: f32,
    art_amount: f32,
    recent: Vec<Recent>,
    last_recorded: String,
    focus: Option<Track>,
    nav_back: Vec<String>,
    nav_forward: Vec<String>,
    observed_page: String,
    lyrics: Option<lyrics::Lyrics>,
    lyrics_error: String,
    lyrics_loading: bool,
    lyrics_key: String,
    lyrics_offset: f64,
    follow: bool,
    filter: String,
    started: std::time::Instant,
    last_poll: std::time::Instant,
    /// When `snapshot.position` was last read, so the position can advance smoothly between reads.
    position_at: std::time::Instant,
    audio_settings: bool,
    audio_form: audio::Effects,
    last_current: String,
    home: Vec<HomeShelf>,
    home_profile:String,
    home_loading: bool,
    home_error: String,
    /// Non-destructive notice when a refresh failed transiently; shelves stay.
    home_notice: String,
    home_epoch: u64,
    home_connected: bool,
    music_consent: bool,
    browser_headers: String,
    browser_focus:bool,
    shelf_offsets: std::collections::HashMap<usize, usize>,
}
impl Nigtube {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        // Tried before egui's HTTP loader: bounded, retrying cover downloads.
        #[cfg(not(target_arch = "wasm32"))]
        cc.egui_ctx.add_bytes_loader(Arc::new(cover_loader::CoverLoader::new()));
        #[cfg(not(target_arch = "wasm32"))]
        cc.egui_ctx.add_image_loader(Arc::new(cover_loader::CoverImages::new()));
        // Drop decoded pixels once they are on the GPU: the texture is what gets drawn.
        cc.egui_ctx.options_mut(|o| o.reduce_texture_memory = true);
        #[cfg(feature = "desktop")]
        let preferences = native::preferences();
        #[cfg(not(feature = "desktop"))]
        let preferences = serde_json::Value::Null;
        theme::install_fonts(&cc.egui_ctx);
        theme::apply_style(&cc.egui_ctx, preferences["live"].as_bool().unwrap_or(true));
        let (tx, rx) = mpsc::channel();
        let shader = match cc.gl.as_ref().map(|gl| glass::Glass::new(gl)) {
            Some(Ok(s)) => Some(Arc::new(Mutex::new(s))),
            Some(Err(e)) => { eprintln!("Glass backdrop unavailable, using the solid look: {e}"); None }
            None => None,
        };
        #[cfg(all(windows,feature="desktop"))]
        let desktop = if std::env::args().any(|a|a=="--render-preview") {None} else {
            let tx=tx.clone();let ctx=cc.egui_ctx.clone();
            match desktop::Integration::new(cc,move |event| {let _=tx.send(Message::Media(event));ctx.request_repaint();}){
                Ok(value)=>Some(value),Err(error)=>{let args:Vec<_>=std::env::args().collect();if let Some(path)=args.iter().position(|a|a=="--integration-report").and_then(|i|args.get(i+1)){let _=std::fs::write(path,serde_json::json!({"error":error}).to_string());}None}
            }
        };
        #[cfg(all(windows,feature="desktop"))]
        // The online player (a WebView2 page) costs well over 100 MB, so it is only opened when a
        // song needs it; `--online-check` opens it at once to test it.
        let online=if !std::env::args().any(|a|a=="--online-check"){None}else{match embedded::Player::new(cc,&cc.egui_ctx){Ok(player)=>Some(player),Err(e)=>{embedded::unavailable(&e);None}}};
        let launch_args:Vec<String>=if cfg!(target_arch="wasm32"){Vec::new()}else{std::env::args().collect()};
        #[cfg(feature = "desktop")]
        if !launch_args.iter().any(|a| a.starts_with("--render-preview") || a == "--online-check") {
            update::AUTO.store(preferences["autoUpdate"].as_bool().unwrap_or(true), std::sync::atomic::Ordering::Relaxed);
            update::start_checks(cc.egui_ctx.clone());
        }
        Self {
            queue: queue::Queue::default(),
            queue_open: launch_args.iter().any(|a|a=="--preview-queue"),
            queue_drag: None,
            ended_seen: 0,
            lyrics_manual_until: 0.,
            lyric_springs: Vec::new(),
            lyric_scroll: 0.,
            lyrics_thread: preferences["lyricsThread"].as_bool().unwrap_or(true) && !std::env::args().any(|a| a == "--preview-floating-lyrics"),
            thread_springs: Vec::new(),
            thread_scroll: 0.,
            thread_key: String::new(),
            lyric_motion_key: String::new(),
            full_card: None,
            #[cfg(all(windows,feature="desktop"))]
            desktop,
            suggestions: suggestions::Suggestions::default(),
            #[cfg(all(windows,feature="desktop"))]
            online,
            #[cfg(all(windows,feature="desktop"))]
            online_idle: None,
            #[cfg(all(windows,feature="desktop"))]
            signin: None,
            signin_request: None,
            search_focus: false,
            collection_title: String::new(),
            preview_path: launch_args.iter().position(|a| a == "--render-preview").and_then(|i|launch_args.get(i+1)).map(Into::into),
            preview_requested: false,
            preview_click_step: 0,
            preview_fixture: if launch_args.iter().any(|a|a=="--render-preview"){launch_args.iter().position(|a|a=="--preview-fixture").and_then(|i|launch_args.get(i+1)).and_then(|p|std::fs::read(p).ok()).and_then(|b|serde_json::from_slice(&b).ok())}else{None},
            online_bounds: None,
            #[cfg(all(windows,feature="desktop"))]
            online_parked: false,
            full_player: launch_args.iter().any(|a|a=="--preview-full"||a=="--preview-lyrics"),
            full_lyrics: launch_args.iter().any(|a|a=="--preview-lyrics"),
            logo: brand::texture(&cc.egui_ctx),
            intro_started: None,
            intro_finished: launch_args.iter().any(|a|a=="--render-preview") && !launch_args.iter().any(|a|a=="--preview-intro"),
            intro_freeze: launch_args.iter().position(|a|a=="--preview-intro").and_then(|i|launch_args.get(i+1)).and_then(|v|v.parse().ok()),
            snapshot: Snapshot::default(),
            page: "home".into(),
            query: String::new(),
            tracks: Vec::new(),
            playlists: false,
            busy: false,
            error: String::new(),
            notice: String::new(),
            notice_since: std::time::Instant::now(),
            tx,
            rx,
            live: preferences["live"].as_bool().unwrap_or(true),
            shader,
            // Always glass; `--preview-solid` only renders the fallback used without OpenGL 3.3.
            glass: !std::env::args().any(|a| a == "--preview-solid"),
            liquid: preferences["glassStyle"].as_str() == Some("liquid") || std::env::args().any(|a| a == "--preview-liquid"),
            fullscreen_now_playing: preferences["fullscreenNowPlaying"].as_bool().unwrap_or(false),
            auto_update: preferences["autoUpdate"].as_bool().unwrap_or(true),
            sidebar_open: preferences["sidebar"].as_bool().unwrap_or(true) && !std::env::args().any(|a| a == "--preview-folded"),
            accent: palette::Palette::default().primary,
            target_accent: palette::Palette::default().primary,
            secondary: palette::Palette::default().secondary,
            target_secondary: palette::Palette::default().secondary,
            art_key: String::new(),
            palette_cache: Default::default(),
            smudges: Default::default(),
            art_now: None,
            art_before: None,
            art_mix: 1.,
            art_amount: 0.,
            recent: {
                #[cfg(feature = "desktop")]
                {
                    native::history()
                }
                #[cfg(not(feature = "desktop"))]
                {
                    Vec::new()
                }
            },
            last_recorded: String::new(),
            focus: None,
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            observed_page: "home".into(),
            lyrics: None,
            lyrics_error: String::new(),
            lyrics_loading: false,
            lyrics_key: String::new(),
            lyrics_offset: 0.,
            follow: true,
            filter: "All".into(),
            started: std::time::Instant::now(),
            last_poll: std::time::Instant::now() - std::time::Duration::from_secs(1),
            position_at: std::time::Instant::now(),
            audio_settings: launch_args.iter().any(|a|a=="--preview-audio"),
            audio_form: audio::Effects::default(),
            last_current: String::new(),
            home: Vec::new(),
            home_profile:String::new(),
            home_loading: false,
            home_error: String::new(),
            home_notice: String::new(),
            home_epoch: 0,
            home_connected: false,
            music_consent: launch_args.iter().any(|a|a=="--connect-music"),
            browser_headers: String::new(),
            browser_focus:launch_args.iter().any(|a|a=="--connect-music"),
            shelf_offsets: Default::default(),
        }
    }
    /// Shelves are shown (cached or partial) while a fresh Home is still loading.
    pub(crate) fn home_refreshing(&self) -> bool {
        self.home_loading && !self.home.is_empty()
    }
    fn refresh_home(&mut self) {
        self.home_epoch += 1;
        self.home.clear();
        self.home_profile.clear();
        self.home_error.clear();
        self.home_notice.clear();
        self.playlists = false;
        if !self.snapshot.connected {
            self.home_loading = false;
            return;
        }
        self.home_loading = true;
        let epoch = self.home_epoch;
        let tx = self.tx.clone();
        #[cfg(feature = "desktop")]
        std::thread::spawn(move || {
            // Show the last verified Home at once, then the first fresh page,
            // then the complete feed (each replaces the previous one).
            // `home_loading` stays set until the final message.
            if let Some(feed) = music::cached_home() { let _ = tx.send(Message::Home(epoch, Ok(feed), false)); }
            let result = music::home_with(|first| { let _ = tx.send(Message::Home(epoch, Ok(first.clone()), false)); });
            let _ = tx.send(Message::Home(epoch, result, true));
        });
        #[cfg(not(feature = "desktop"))]
        {
            let _ = (epoch, tx);
            self.home_loading = false;
            self.home_error = "Account recommendations require the Windows app.".into();
        }
    }
    fn open_audio(&mut self) {
        self.audio_form = self.snapshot.audio.effects.clone();
        self.audio_settings = true;
    }
    fn search(&mut self, playlist: bool) {
        self.query=self.query.trim().to_owned();
        if !playlist && self.query.is_empty(){return;}
        if !playlist{self.suggestions.remember(&self.query);}
        self.busy = true;
        self.error.clear();
        self.page = if playlist { "library" } else { "search" }.into();
        let q = self.query.clone();
        let tx = self.tx.clone();
        #[cfg(feature = "desktop")]
        std::thread::spawn(move || {
            let _ = tx.send(Message::Tracks(native::search(q, playlist), playlist));
        });
        #[cfg(not(feature = "desktop"))]
        {
            let _ = (q, tx);
            self.busy = false;
            self.error="The Rust website UI is ready. Account and download services require the Windows app until the web backend is deployed.".into();
        }
    }
    fn login(&mut self) {
        if !google_sign_in_available() { self.error=GOOGLE_UNAVAILABLE.into(); return; }
        self.busy=true;
        #[cfg(feature="desktop")]{let tx=self.tx.clone();std::thread::spawn(move||{let _=tx.send(Message::Login(native::login()));});}
        #[cfg(not(feature="desktop"))]{self.busy=false;self.error="Use the Windows app to sign in.".into();}
    }
    /// Opens Google's sign-in page inside NIGTUBE. Elsewhere (or if WebView2 is missing)
    /// the manual connection dialog is shown instead.
    pub(crate) fn sign_in(&mut self, fresh: bool) {
        self.music_consent = false;
        if cfg!(all(windows, feature = "desktop")) { self.signin_request = Some(fresh); } else { self.music_consent = true; self.browser_focus = true; }
    }
    #[cfg(all(windows,feature="desktop"))]
    fn sign_in_frame(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(fresh) = self.signin_request.take() {
            if self.signin.is_none() {
                match signin::SignIn::new(frame, fresh) {
                    Ok(view) => self.signin = Some(view),
                    Err(e) => { self.error = e; self.music_consent = true; self.browser_focus = true; }
                }
            }
        }
        let Some(view) = &mut self.signin else { return };
        let screen = ctx.content_rect();
        let header = 64.;
        let mut cancel = false;
        let mut other = false;
        let finishing = view.finishing();
        egui::Area::new(egui::Id::new("google-sign-in")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
            ui.painter().rect_filled(r, 0., theme::color::CANVAS);
            let bar = Rect::from_min_size(r.min, Vec2::new(r.width(), header));
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(Vec2::new(20., 10.))).layout(egui::Layout::left_to_right(egui::Align::Center)));
            bar_ui.vertical(|ui| {
                ui.label(theme::text("Sign in with Google", theme::Type::BodyStrong));
                ui.label(theme::text("You're on Google's own sign-in page. Your password goes only to Google.", theme::Type::Caption));
            });
            bar_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if buttons::pill(ui, None, "Cancel", buttons::Kind::Secondary, Vec2::new(0., theme::size::HIT)).clicked() { cancel = true; }
                if buttons::link(ui, "Trouble signing in?").clicked() { other = true; }
            });
            if finishing {
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(r.center(), Vec2::new(320., 80.))).layout(egui::Layout::top_down(egui::Align::Center)));
                ui.add(egui::Spinner::new().size(28.));
                ui.add_space(12.);
                ui.label(theme::text("Connecting your YouTube Music library…", theme::Type::Body));
            }
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !finishing { cancel = true; }
        if cancel || other {
            self.signin = None;
            if other { self.music_consent = true; self.browser_focus = true; }
            return;
        }
        let page = Rect::from_min_max(Pos2::new(screen.left(), screen.top() + header), screen.max);
        if let Some(raw) = view.frame(page, ctx.pixels_per_point()) {
            self.busy = true;
            let tx = self.tx.clone();
            let repaint = ctx.clone();
            std::thread::spawn(move || { let _ = tx.send(Message::Login(native::connect_music_browser(raw))); repaint.request_repaint(); });
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
    }
    fn connect_music_browser(&mut self) {
        let raw = std::mem::take(&mut self.browser_headers);
        self.busy = true;
        let tx = self.tx.clone();
        #[cfg(feature = "desktop")]
        std::thread::spawn(move || {
            let _ = tx.send(Message::Login(native::connect_music_browser(raw)));
        });
        #[cfg(not(feature = "desktop"))]
        {
            let _ = (raw, tx);
            self.busy = false;
            self.error = "Use the Windows app to connect a Music session.".into();
        }
    }
    fn play(&mut self, track: Track, file: Option<String>) {
        self.focus = Some(track.clone());
        if self.snapshot.current.is_none(){self.select_art(&track);}
        if let Some(id) = track.id.strip_prefix("browse:") {
            self.collection_title = track.title.clone();
            let id = id.to_owned();
            let tx = self.tx.clone();
            self.busy = true;
            self.page = "collection".into();
            self.playlists = false;
            self.tracks.clear();
            #[cfg(feature = "desktop")]
            std::thread::spawn(move || {
                let _ = tx.send(Message::Tracks(music::browse(&id), false));
            });
            return;
        }
        if self.playlists && self.page != "home" && file.is_none() {
            let id = track.id;
            let tx = self.tx.clone();
            self.busy = true;
            #[cfg(feature = "desktop")]
            std::thread::spawn(move || {
                let _ = tx.send(Message::Tracks(native::playlist(id), false));
            });
            return;
        }
        #[cfg(feature = "desktop")]
        {
            let context:Vec<_>=if self.page=="home" {self.home.iter().flat_map(|s|s.tracks.iter()).filter(|t|!t.id.starts_with("browse:")).cloned().collect()}else if self.page=="downloads" {self.snapshot.jobs.iter().filter(|j|j.status=="completed").map(|j|j.track.clone()).collect()}else{self.tracks.clone()};
            if !self.queue.tracks.iter().any(|t|t.id==track.id) {self.queue.seed(context,&track);}
            if let Some(index)=self.queue.tracks.iter().position(|t|t.id==track.id){self.queue.select(index);}
            native::play(track, file);
            native::warm(self.queue.upcoming());
        }
    }
    fn download(&mut self, track: Track) {
        #[cfg(feature = "desktop")]
        match native::enqueue(track) {
            Ok(_) => self.show_notice("Added to downloads"),
            Err(e) => self.error = e,
        }
        #[cfg(not(feature = "desktop"))]
        {
            let _ = track;
            self.error = "Downloads are available in the Windows app.".into();
        }
    }
    fn fetch_lyrics(&mut self) {
        let Some(track) = self.snapshot.current.clone() else {
            return;
        };
        self.lyrics_loading = true;
        self.lyrics_error.clear();
        self.lyrics = None;
        self.lyrics_key = track.id.clone();
        let tx = self.tx.clone();
        let id = track.id.clone();
        lyrics::fetch(track, self.snapshot.duration, move |result| {
            let _ = tx.send(Message::Lyrics(id, result));
        });
    }
    fn update_state(&mut self, ctx: &egui::Context) {
        if self.last_poll.elapsed() > std::time::Duration::from_millis(200) {
            #[cfg(feature = "desktop")]
            {
                if self.preview_fixture.is_none(){
                    self.snapshot = native::snapshot();
                    self.position_at = std::time::Instant::now();
                }
            }
            self.last_poll = std::time::Instant::now();
        }
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Message::Suggestions(generation,result)=>self.suggestions.receive(generation,result),
                #[cfg(all(windows,feature="desktop"))]
                Message::Media(event) => match event {
                    desktop::Action::Next=>self.skip(1),desktop::Action::Previous=>self.skip(-1),
                    desktop::Action::Toggle=>native::toggle(),desktop::Action::Play=>native::set_playing(true),
                    desktop::Action::Pause=>native::set_playing(false),desktop::Action::Stop=>native::stop(),
                    desktop::Action::Seek(position)=>native::seek(position),
                    desktop::Action::SeekBy(delta)=>native::seek((self.snapshot.position+delta).max(0.)),
                },
                Message::Home(epoch, result, done) => {
                    // Messages from a superseded load (older epoch) are ignored.
                    if epoch == self.home_epoch && self.snapshot.connected {
                        if done { self.home_loading = false; }
                        match result {
                            Ok(feed) => {
                                self.home_profile=feed.profile;
                                self.home = feed.shelves;
                                if done {
                                    self.home_notice.clear();
                                    // Warm once, from the final feed only, and only a few
                                    // first-shelf tracks so Home requests are not crowded out.
                                    #[cfg(feature="desktop")]
                                    if self.preview_path.is_none() && self.snapshot.current.is_none() {
                                        let first = self.home.iter().map(|s| s.tracks.iter().filter(|t| !t.id.starts_with("browse:")).take(HOME_WARM_TRACKS).cloned().collect::<Vec<_>>()).find(|t| !t.is_empty());
                                        if let Some(tracks) = first { native::warm(tracks); }
                                    }
                                }
                                if self.snapshot.current.is_none() {
                                    if let Some(track) = self.featured() {
                                        self.select_art(&track);
                                    }
                                }
                            }
                            Err(e) => match e.failure {
                                // Only a signed-out/rejected session removes what is shown.
                                music::Failure::SignedOut => { self.home.clear(); self.home_profile.clear(); self.home_notice.clear(); self.home_error = e.message; }
                                music::Failure::Transient => self.home_notice = e.message,
                                music::Failure::Superseded => {}
                            },
                        }
                    }
                }
                Message::Tracks(result, is_playlist) => {
                    self.busy = false;
                    match result {
                        Ok(tracks) => {
                            self.tracks = tracks;
                            self.playlists = is_playlist;
                            #[cfg(feature="desktop")]
                            if !is_playlist && self.preview_path.is_none() { native::warm(self.tracks.iter().take(6).cloned().collect()); }
                        }
                        Err(e) => self.error = e,
                    }
                }
                Message::Login(result) => {
                    self.busy = false;
                    #[cfg(all(windows,feature="desktop"))]
                    { self.signin = None; }
                    if let Err(e) = result {
                        self.error = e
                    } else {
                        #[cfg(feature = "desktop")]
                        {
                            if self.preview_fixture.is_none(){self.snapshot = native::snapshot();}
                        }
                        self.suggestions.clear_account();
                        self.home_connected = self.snapshot.connected;
                        self.page = "home".into();
                        self.refresh_home();
                    }
                }
                Message::Lyrics(id, result) => {
                    if id == self.lyrics_key {
                        self.lyrics_loading = false;
                        match result {
                            Ok(lyrics) => self.lyrics = Some(lyrics),
                            Err(e) => self.lyrics_error = e,
                        }
                    }
                }
                Message::Smudge(id, smudge) => {
                    self.smudges.insert(id, smudge);
                }
                Message::UpdateInstalling => {
                    self.save_preferences();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Message::Folder(folder) => {
                    #[cfg(feature = "desktop")]
                    if let Some(folder) = folder {
                        native::set_download_folder(Some(folder));
                        self.snapshot = native::snapshot();
                        let message = format!("Downloads will be saved to {}", self.snapshot.folder);
                        self.show_notice(&message);
                    }
                    #[cfg(not(feature = "desktop"))]
                    let _ = folder;
                }
                Message::Accent(id, accent) => {
                    self.palette_cache.insert(id.clone(), accent);
                    if id == self.art_key {
                        self.target_accent = accent.primary;
                        self.target_secondary = accent.secondary;
                    }
                }
            }
        }
        if self.snapshot.ended!=self.ended_seen {
            self.ended_seen=self.snapshot.ended;
            if let Some(track)=self.queue.advance(false,true){self.play(track,None);}
        }
        #[cfg(all(windows,feature="desktop"))]
        if let Some(desktop)=&mut self.desktop {desktop.update(&self.snapshot);}
        if self.snapshot.connected != self.home_connected {
            self.suggestions.clear_account();
            self.home_connected = self.snapshot.connected;
            self.refresh_home();
        }
        let id = self
            .snapshot
            .current
            .as_ref()
            .map(|t| t.id.clone())
            .unwrap_or_default();
        if id != self.last_current {
            self.last_current = id.clone();
            self.lyrics = None;
            self.lyrics_error.clear();
            self.lyrics_offset = 0.;
            self.lyrics_manual_until=0.;
            self.lyrics_key.clear();
            if let Some(track) = self.snapshot.current.clone() {
                self.select_art(&track);
            }
        }
        if self.page != self.observed_page {
            self.nav_back.push(self.observed_page.clone());
            self.nav_forward.clear();
            self.observed_page = self.page.clone();
            if self.page != "collection" {
                if let Some(track) = self.featured() {
                    self.select_art(&track);
                }
            }
        }
        if self.snapshot.playing
            && !self.snapshot.preparing
            && self.snapshot.audio.loaded_track == id
            && !id.is_empty()
            && id != self.last_recorded
        {
            self.last_recorded = id.clone();
            if let Some(track) = self.snapshot.current.clone() {
                self.recent.retain(|r| r.track.id != track.id);
                self.recent.insert(
                    0,
                    Recent {
                        track,
                        played_at: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs(),
                    },
                );
                self.recent.truncate(25);
                #[cfg(feature = "desktop")]
                if !std::env::args().any(|a|a=="--online-check"||a=="--bridge-check"){native::save_history(&self.recent);}
            }
        }
        if self.art_key.is_empty() {
            if let Some(track) = self.featured() {
                self.select_art(&track);
            }
        }
        if (self.page == "lyrics" || self.full_player) && self.lyrics_key.is_empty() && self.snapshot.current.is_some() {
            self.fetch_lyrics();
        }
        let blend = if self.live {
            1. - (-ctx.input(|i| i.stable_dt).min(0.1) / 0.75).exp()
        } else {
            1.
        };
        for i in 0..3 {
            self.accent[i] += (self.target_accent[i] - self.accent[i]) * blend;
            self.secondary[i] += (self.target_secondary[i] - self.secondary[i]) * blend;
        }
        self.update_backdrop(ctx);
        if self.live {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else if self.snapshot.playing
            || self.busy
            || self.home_loading
            || self.lyrics_loading
            || self.snapshot.preparing
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
    /// Paints the window's backdrop and the floating panes (sidebar, rail, bar).
    /// Glass: one shader pass draws a dark field of artwork-coloured light, and frosted,
    /// rim-lit panes under each floating panel; egui draws text and controls on top.
    /// Solid: a flat canvas with opaque, outlined panels (also the fallback without a GPU).
    /// Full screen: the same, with broad ambient artwork light (glass) or a deep solid shade.
    fn background(&self, ctx: &egui::Context, screen: Rect, panes: &[(Rect, f32)]) {
        let painter = ctx.layer_painter(egui::LayerId::background());
        if let (true, Some(shader)) = (self.glass, &self.shader) {
            let shader = shader.clone();
            let pointer = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(screen.center());
            let mut frame = glass::Frame {
                size: [screen.width(), screen.height()],
                time: if self.live && self.preview_path.is_none() { self.started.elapsed().as_secs_f32() } else { 0. },
                pointer: [pointer.x, pointer.y],
                accent: self.accent,
                secondary: self.secondary,
                immersive: if self.full_player { 1. } else { 0. },
                liquid: if self.liquid { 1. } else { 0. },
                panes: [[0.; 4]; glass::PANES],
                radii: [0.; glass::PANES],
                art: self.art_now.clone(),
                art_before: self.art_before.clone(),
                art_mix: self.art_mix,
                art_amount: self.art_amount,
            };
            for (i, (rect, radius)) in panes.iter().filter(|(r, _)| r.width() > 1.).take(glass::PANES).enumerate() {
                frame.panes[i] = [rect.min.x - screen.min.x, rect.min.y - screen.min.y, rect.width(), rect.height()];
                frame.radii[i] = *radius;
            }
            painter.add(egui::PaintCallback {
                rect: screen,
                callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |_, painter| {
                    shader.lock().unwrap().paint(painter.gl(), &frame);
                })),
            });
            // A faint outline keeps each pane's edge clear for low vision, over any backdrop.
            for (rect, radius) in panes.iter().filter(|(r, _)| r.width() > 1.) {
                painter.rect_stroke(*rect, *radius, egui::Stroke::new(1_f32, theme::color::GLASS_EDGE), egui::StrokeKind::Inside);
            }
            if self.live && self.preview_path.is_none() { ctx.request_repaint_after(std::time::Duration::from_millis(66)); }
            return;
        }
        painter.rect_filled(screen, 0., if self.full_player { theme::stage_from(self.accent) } else { theme::color::CANVAS });
        for (rect, radius) in panes.iter().filter(|(r, _)| r.width() > 1.) {
            painter.rect_filled(*rect, *radius, theme::color::CHROME);
            painter.rect_stroke(*rect, *radius, egui::Stroke::new(1_f32, theme::color::STROKE_STRONG), egui::StrokeKind::Inside);
        }
    }
    fn suggestion_terms(&self)->Vec<String>{
        let tracks=self.recent.iter().map(|r|&r.track).chain(self.home.iter().flat_map(|s|s.tracks.iter())).chain(self.tracks.iter()).chain(self.snapshot.jobs.iter().map(|j|&j.track));
        tracks.filter(|t|!t.id.starts_with("browse:")).flat_map(|t|{let(title,_)=lyrics::clean(t);[title,presentation::artist(t)]}).collect()
    }
    /// The playback position now: the last value read from the player, advanced by the time
    /// since that read while playing (at most one read interval, so a stall can't run ahead).
    pub(crate) fn position(&self) -> f64 {
        let p = self.snapshot.position;
        if !self.snapshot.playing || self.preview_fixture.is_some() { return p; }
        let ahead = p + self.position_at.elapsed().as_secs_f64().min(0.25);
        if self.snapshot.duration > 0. { ahead.min(self.snapshot.duration) } else { ahead }
    }
    pub(crate) fn save_preferences(&self) {
        #[cfg(feature = "desktop")]
        if self.preview_path.is_none(){native::save_preferences(
            serde_json::json!({"live":self.live,"sidebar":self.sidebar_open,"lyricsThread":self.lyrics_thread,"glassStyle":if self.liquid {"liquid"} else {"frosted"},"fullscreenNowPlaying":self.fullscreen_now_playing,"autoUpdate":self.auto_update}),
        );}
    }
    fn show_notice(&mut self,message:&str){self.notice=message.into();self.notice_since=std::time::Instant::now();}
    /// Now Playing shows the lyrics beside the song, so opening the lyrics opens it.
    fn open_lyrics(&mut self, ctx: &egui::Context) {
        self.open_full_player(ctx);
        if self.lyrics_key.is_empty() { self.fetch_lyrics(); }
    }
    fn featured(&self) -> Option<Track> {
        if self.page == "collection" {
            if let Some(track) = &self.focus {
                return Some(track.clone());
            }
        }
        self.snapshot
            .current
            .clone()
            .or_else(|| self.home.iter().flat_map(|s| &s.tracks).next().cloned())
            .or_else(|| self.recent.first().map(|r| r.track.clone()))
            .or_else(|| {
                self.snapshot
                    .jobs
                    .iter()
                    .find(|j| j.status == "completed")
                    .map(|j| j.track.clone())
            })
    }
    /// The cover backdrop: while a song is loaded (playing, or paused mid-song), its cover,
    /// smudged, fills the window behind the glass; it fades between songs and away on stop.
    fn update_backdrop(&mut self, ctx: &egui::Context) {
        let track = self.snapshot.current.clone().filter(|t| !t.image.is_empty());
        if let Some(track) = &track {
            if !self.smudges.contains_key(&track.id) {
                self.smudges.insert(track.id.clone(), None);
                let tx = self.tx.clone();
                let id = track.id.clone();
                let ctx = ctx.clone();
                ehttp::fetch(ehttp::Request::get(&track.image), move |r| {
                    let smudge = r.ok().and_then(|r| image::load_from_memory(&r.bytes).ok())
                        .map(|image| Arc::new(glass::Smudge::from_image(id.clone(), &image)));
                    let _ = tx.send(Message::Smudge(id, smudge));
                    ctx.request_repaint();
                });
            }
        }
        let ready = track.as_ref().and_then(|t| self.smudges.get(&t.id).cloned().flatten());
        if let Some(smudge) = &ready {
            if self.art_now.as_ref().map(|a| a.id != smudge.id).unwrap_or(true) {
                // Fade from the cover on screen, if one still shows; otherwise just appear.
                self.art_before = if self.art_amount > 0.01 { self.art_now.take() } else { None };
                self.art_now = Some(smudge.clone());
                self.art_mix = if self.art_before.is_some() { 0. } else { 1. };
            }
        }
        let (mix, amount) = if self.live && self.preview_path.is_none() {
            let dt = ctx.input(|i| i.stable_dt).min(0.1);
            (1. - (-dt / 0.35).exp(), 1. - (-dt / 0.3).exp())
        } else {
            (1., 1.)
        };
        self.art_mix += (1. - self.art_mix) * mix;
        let target = if ready.is_some() { 1. } else { 0. };
        self.art_amount += (target - self.art_amount) * amount;
        if self.art_mix > 0.995 { self.art_mix = 1.; self.art_before = None; }
        if (self.art_amount - target).abs() < 0.005 { self.art_amount = target; }
        if self.art_amount < 0.005 && ready.is_none() { self.art_now = None; }
        if self.art_mix < 1. || self.art_amount != target {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
    fn select_art(&mut self, track: &Track) {
        if self.art_key == track.id {
            return;
        }
        self.art_key = track.id.clone();
        if let Some(p) = self.palette_cache.get(&track.id) {
            self.target_accent = p.primary;
            self.target_secondary = p.secondary;
            return;
        }
        if track.image.is_empty() {
            return;
        }
        let tx = self.tx.clone();
        let id = track.id.clone();
        ehttp::fetch(ehttp::Request::get(&track.image), move |r| {
            if let Ok(r) = r {
                if let Ok(image) = image::load_from_memory(&r.bytes) {
                    let _ = tx.send(Message::Accent(id, palette::Palette::from_image(&image)));
                }
            }
        });
    }
    fn cover(track: &Track, size: Vec2) -> egui::Image<'static> {
        let mut url = track.image.clone();
        if size.max_elem() > 120.
            && url::Url::parse(&url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.ends_with(".googleusercontent.com")))
                .unwrap_or(false)
        {
            if let Some((base, suffix)) = url.rsplit_once('=') {
                if suffix.starts_with('w') || suffix.starts_with('s') {
                    let edge=if size.max_elem()>320.{768}else if size.max_elem()>200.{512}else{384};
                    url = format!("{base}=w{edge}-h{edge}-l90-rj");
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        cover_loader::mark_used(&url);
        egui::Image::new(url)
            .show_loading_spinner(false)
            .maintain_aspect_ratio(false)
            .fit_to_exact_size(size)
            .uv(if track.image.contains("hqdefault") {
                Rect::from_min_max(Pos2::new(0.21875, 0.125), Pos2::new(0.78125, 0.875))
            } else {
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.))
            })
    }
    fn play_selection(&mut self, track: Track) {
        let file = self
            .snapshot
            .jobs
            .iter()
            .find(|j| j.status == "completed" && j.track.id == track.id)
            .map(|j| j.file.clone());
        self.play(track, file);
    }
    fn skip(&mut self, delta: i32) {
        if delta<0 && self.snapshot.position>3. {#[cfg(feature="desktop")]native::seek(0.);return;}
        if let Some(track)=self.queue.advance(delta<0,false){self.play(track,None);}
    }
    fn queue_add(&mut self,track:Track,next:bool){
        if track.id.starts_with("browse:"){self.error="Open the collection to queue individual songs.".into();return;}
        if self.queue.tracks.is_empty(){if let Some(current)=self.snapshot.current.clone(){self.queue.seed(vec![current.clone()],&current);}}
        self.queue.add(track,next);self.show_notice(if next{"Added to play next"}else{"Added to queue"});
        #[cfg(feature="desktop")] if self.preview_path.is_none(){native::warm(self.queue.upcoming());}
    }
}
impl eframe::App for Nigtube {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.012, 0.012, 0.016, 1.]
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(path)=&self.preview_path {
            if let Some(image)=ctx.input(|i|i.events.iter().find_map(|e|if let egui::Event::Screenshot{image,..}=e{Some(image.clone())}else{None})) {
                let rgba:Vec<u8>=image.pixels.iter().flat_map(|p|p.to_array()).collect();
                if let Some(parent)=path.parent(){let _=std::fs::create_dir_all(parent);}
                let _=image::save_buffer(path,&rgba,image.width() as u32,image.height() as u32,image::ColorType::Rgba8);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if !self.preview_requested && self.started.elapsed().as_secs_f32()>8. {
                self.preview_requested=true;ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
        }
        if let Some(fixture)=self.preview_fixture.clone(){
            if let Some(home)=fixture.get("home"){self.home=serde_json::from_value(home.clone()).unwrap_or_default();self.home_profile=fixture["home_profile"].as_str().unwrap_or("").into();self.home_loading=fixture["home_loading"].as_bool().unwrap_or(false);self.home_connected=fixture["snapshot"]["connected"].as_bool().unwrap_or(false);}
            if let Some(tracks)=fixture.get("tracks"){self.tracks=serde_json::from_value(tracks.clone()).unwrap_or_default();self.playlists=fixture["playlists"].as_bool().unwrap_or(false);}
            if let Some(query)=fixture["query"].as_str(){self.query=query.into();}
            if let Some(title)=fixture["collection_title"].as_str(){self.collection_title=title.into();}
            if let Some(recent)=fixture.get("recent"){self.recent=serde_json::from_value(recent.clone()).unwrap_or_default();}
            if let Ok(snapshot)=serde_json::from_value::<Snapshot>(fixture["snapshot"].clone()){self.snapshot=snapshot;}
            if let Some(page)=fixture["page"].as_str(){self.page=page.into();self.observed_page=self.page.clone();}
            if let Some(track)=self.snapshot.current.clone(){
                self.last_current=track.id.clone();self.lyrics_key=track.id.clone();self.select_art(&track);
                if self.queue.tracks.is_empty(){let tracks=serde_json::from_value(fixture["queue"].clone()).unwrap_or_else(|_|vec![track.clone()]);self.queue.seed(tracks,&track);}
            }
            self.lyrics=serde_json::from_value(fixture["lyrics"].clone()).ok();
            if let Some(notice)=fixture["notice"].as_str(){self.show_notice(notice);}
            if let Some(query)=fixture["suggestion_query"].as_str(){if self.query!=query{self.query=query.into();let local=serde_json::from_value(fixture["suggestion_items"].clone()).unwrap_or_default();self.suggestions.edit(query,local,std::time::Instant::now());self.suggestions.step(false);}}
        }
        self.update_state(ctx);
        // Release cover textures that have not been on screen for a while.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let now = ctx.input(|i| i.time);
            let key = egui::Id::new("covers-released-at");
            let last: f64 = ctx.data(|d| d.get_temp(key)).unwrap_or(0.);
            if now - last > 15. {
                ctx.data_mut(|d| d.insert_temp(key, now));
                cover_loader::release_unused(ctx, std::time::Duration::from_secs(40));
            }
        }
        if ctx.style().animation_time!=if self.live{theme::MOTION}else{0.}{ctx.style_mut(|s|theme::set_motion(s,self.live));}
        if ctx.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::K)) {
            self.search_focus=true;
            if self.full_player{self.close_full_player(ctx);}
        }
        // Esc leaves full screen first, then Now Playing. Full screen is only ever entered on
        // request: F11, the Full screen button, or the setting that opens Now Playing in it.
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if Self::os_fullscreen(ctx) { ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false)); }
            else if self.full_player { self.close_full_player(ctx); }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            let fullscreen = !Self::os_fullscreen(ctx);
            if fullscreen && !self.full_player { self.full_player = true; }
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(fullscreen));
        }
        let screen = ctx.content_rect();
        self.online_bounds=None;
        theme::set_accent(ctx, self.accent);
        theme::set_glass(ctx, self.glass && self.shader.is_some());
        #[cfg(all(windows,feature="desktop"))]
        let embedded_active=embedded::active();
        #[cfg(not(all(windows,feature="desktop")))]
        let embedded_active=false;
        // The rail hosts the embedded player area, so it stays whenever the embedded player is active.
        // With nothing playing and nothing queued it has nothing to show; its width goes to content.
        let has_session = self.snapshot.current.is_some() || self.snapshot.pending.is_some() || !self.queue.tracks.is_empty();
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::B)) { self.sidebar_open = !self.sidebar_open; }
        // The sidebar's width eases between its folded and open widths (instant with Animations off).
        let open = ctx.animate_bool_with_time(egui::Id::new("sidebar-open"), self.sidebar_open, theme::MOTION * 2.5 * if self.live { 1. } else { 0. });
        // Full screen keeps the floating sidebar (navigation and player); only the rail goes.
        let layout = ui::shell::shell_layout(screen, !self.full_player && ((screen.width() > 1140. && has_session) || embedded_active), open);
        if self.full_player {
            self.full_player_view(ctx, screen, layout, open);
        } else {
            self.background(ctx, screen, &[(layout.sidebar, theme::radius::XXL), (layout.top, theme::radius::XXL), (layout.main, theme::radius::XXL), (layout.rail, theme::radius::XXL)]);
            // The sidebar comes first, so Tab moves through it before the toolbar and content.
            self.sidebar(ctx, layout.sidebar, open);
            self.toolbar(ctx, layout.toolbar);
            self.main_panel(ctx, layout.main);
            if layout.rail.width() > 1. { self.now_panel(ctx, layout.rail); }
        }
        self.queue_panel(ctx, layout.sidebar);
        self.notice_toast(ctx);
        self.connect_dialog(ctx);
        if self.audio_settings {
            self.audio_panel(ctx);
        }
        #[cfg(all(windows,feature="desktop"))]
        self.sign_in_frame(ctx, frame);
        #[cfg(not(all(windows,feature="desktop")))]
        { let _ = frame; self.signin_request = None; }
        if self.intro_finished && ctx.input(|i| i.key_pressed(egui::Key::Space)) && !ctx.wants_keyboard_input() {
            #[cfg(feature = "desktop")]
            native::toggle();
        }
        if !self.intro_finished {
            let start = *self.intro_started.get_or_insert_with(std::time::Instant::now);
            // Previews can freeze the reveal at a moment: --preview-intro <seconds>.
            let at = self.intro_freeze.unwrap_or_else(|| start.elapsed().as_secs_f32());
            self.intro_finished = !brand::intro(ctx, &self.logo, at, self.live);
        }
        // Positioned after every overlay is laid out: the native player window would paint over
        // any menu, dialog or panel that overlaps it, so it is parked while one does.
        #[cfg(all(windows,feature="desktop"))]
        if embedded::active() {
            self.online_idle=None;
            if self.online.is_none() && embedded::available() && self.preview_path.is_none() {
                match embedded::Player::new(&*frame,ctx){Ok(player)=>self.online=Some(player),Err(e)=>embedded::unavailable(&e)}
            }
        } else if self.online.is_some() {
            // Close the page (and its WebView2 processes) once it has been unused for a while.
            let since=*self.online_idle.get_or_insert_with(std::time::Instant::now);
            if since.elapsed()>std::time::Duration::from_secs(30) { self.online=None; self.online_idle=None; }
            else { ctx.request_repaint_after(std::time::Duration::from_secs(5)); }
        }
        #[cfg(all(windows,feature="desktop"))]
        if let Some(player)=&mut self.online {
            let parked=self.online_bounds.is_some_and(|bounds|ui::overlays::overlay_covers(ctx,bounds));
            player.frame(self.online_bounds,parked,ctx.pixels_per_point());
            if parked!=self.online_parked { self.online_parked=parked; ctx.request_repaint(); }
        }
    }
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        // Previews render without the real pointer; a fixture may place one to show hover states.
        if self.preview_path.is_some() {
            raw.events.retain(|e|!matches!(e,egui::Event::PointerMoved(_)|egui::Event::PointerButton{..}|egui::Event::MouseWheel{..}|egui::Event::PointerGone));
            let at=self.preview_fixture.as_ref().and_then(|f|f["pointer"].as_array().cloned()).and_then(|a|Some(Pos2::new(a.first()?.as_f64()? as f32,a.get(1)?.as_f64()? as f32)));
            raw.events.push(at.map_or(egui::Event::PointerGone,egui::Event::PointerMoved));
            let click=self.preview_fixture.as_ref().and_then(|f|f["click"].as_array().cloned()).and_then(|a|Some(Pos2::new(a.first()?.as_f64()? as f32,a.get(1)?.as_f64()? as f32)));
            if let Some(pos)=click.filter(|_|self.preview_click_step<2&&self.started.elapsed().as_secs_f32()>4.) {
                let button=if self.preview_fixture.as_ref().is_some_and(|f|f["secondary"].as_bool()==Some(true)){egui::PointerButton::Secondary}else{egui::PointerButton::Primary};
                raw.events.push(egui::Event::PointerMoved(pos));
                raw.events.push(egui::Event::PointerButton{pos,button,pressed:self.preview_click_step==0,modifiers:Default::default()});
                self.preview_click_step+=1;
            }
        }
    }
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        #[cfg(feature = "desktop")]
        self.save_preferences();
        if let (Some(shader), Some(gl)) = (&self.shader, gl) {
            shader.lock().unwrap().destroy(gl);
        }
    }
}
fn music_session_input(ui:&mut egui::Ui,text:&mut String,focus:&mut bool)->egui::Response{
    let response=ui.add(egui::TextEdit::multiline(text).id(egui::Id::new("music-session-input")).password(true).desired_rows(4).desired_width(520.).hint_text("Paste the copied Music request here (hidden)"));
    if *focus{response.request_focus();*focus=false;}
    response
}
#[cfg(test)]mod connection_dialog_tests{
    use super::*;
    #[test]fn connection_field_receives_paste_above_main_content(){
        let ctx=egui::Context::default();let mut text=String::new();let mut focus=true;
        for frame in 0..4{
            let mut input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(1280.,840.))),time:Some(frame as f64/30.),..Default::default()};
            if frame==2{input.events.push(egui::Event::Paste("connection-probe".into()));}
            let _=ctx.run(input,|ctx|{
                Nigtube::region(ctx,"main",Rect::from_min_size(Pos2::new(250.,78.),Vec2::new(700.,620.)),crate::ui::margins::DEFAULT,|ui|{ui.button("Home content").clicked();});
                egui::Window::new("Connect your music library").order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{music_session_input(ui,&mut text,&mut focus);});
            });
        }
        assert_eq!(text,"connection-probe");
    }
}
fn main_scroll<R>(ui:&mut egui::Ui,rect:Rect,page:&str,content:impl FnOnce(&mut egui::Ui)->R)->egui::scroll_area::ScrollAreaOutput<R>{
    egui::ScrollArea::vertical()
        .id_salt(("main_content",page))
        .max_height((rect.bottom()-24.-ui.cursor().top()).max(1.))
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .auto_shrink([false,false])
        .show(ui,content)
}
#[cfg(test)]mod home_scroll_tests{
    use super::*;
    #[test]fn wheel_scrolls_home_inside_fixed_header_and_player(){
        let ctx=egui::Context::default();
        let main=Rect::from_min_size(Pos2::new(250.,78.),Vec2::new(700.,620.));
        let mut first=0.;let mut last=0.;let mut offset=0.;
        for frame in 0..8 {
            let mut input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(1280.,840.))),time:Some(frame as f64/30.),..Default::default()};
            input.events.push(egui::Event::PointerMoved(Pos2::new(500.,300.)));
            if frame==3 {input.events.push(egui::Event::MouseWheel{unit:egui::MouseWheelUnit::Point,delta:Vec2::new(0.,-260.),modifiers:egui::Modifiers::NONE});}
            let _=ctx.run(input,|ctx|{
                Nigtube::region(ctx,"main",main,crate::ui::margins::DEFAULT,|ui|{
                    let out=main_scroll(ui,main,"home",|ui|{
                        let y=ui.cursor().top();
                        for _ in 0..12{ui.allocate_exact_size(Vec2::new(600.,180.),egui::Sense::hover());}
                        y
                    });
                    assert!(main.shrink(23.).contains_rect(out.inner_rect));
                    assert!(out.content_size.y>out.inner_rect.height());
                    if frame==2{first=out.inner;}if frame==7{last=out.inner;offset=out.state.offset.y;}
                });
                Nigtube::region(ctx,"toolbar",Rect::from_min_size(Pos2::new(266.,10.),Vec2::new(668.,54.)),crate::ui::margins::TOOLBAR,|ui|{ui.label("Search");});
            });
        }
        assert!(offset>100.,"wheel did not move Home: {offset}");
        assert!(last<first-100.,"Home content stayed stationary");
    }
}
fn fmt(seconds: f64) -> String {
    format!(
        "{}:{:02}",
        seconds.max(0.) as u64 / 60,
        seconds.max(0.) as u64 % 60
    )
}

pub(crate) const GOOGLE_UNAVAILABLE: &str = "Google sign-in isn't configured in this build. Use Connect your library to sign in with your YouTube Music browser session.";
pub(crate) fn google_sign_in_available() -> bool {
    #[cfg(feature = "desktop")] { native::google_sign_in_available() }
    #[cfg(not(feature = "desktop"))] { false }
}
