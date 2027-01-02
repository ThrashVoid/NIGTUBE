#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod audio;
mod brand;
mod buttons;
#[cfg(not(target_arch = "wasm32"))]
mod cover_loader;
mod glass;
mod gpu;
mod living;
#[cfg(feature = "desktop")]
mod alarm;
#[cfg(feature = "desktop")]
mod fourier;
#[cfg(feature = "desktop")]
mod karaoke;
#[cfg(feature = "desktop")]
mod hotkeys;
#[cfg(feature = "desktop")]
#[cfg_attr(not(windows), allow(dead_code))]
mod hud;
mod hold;
mod icons;
mod lyrics;
mod timing;
mod stress;
mod censor;
mod singing;
mod pace;
mod script;
mod model;
mod nav;
#[cfg(feature = "desktop")]
mod store;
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
mod translate;
mod wheel;
mod window;
mod emphasis;
#[cfg(feature = "desktop")]
mod overlay;
mod palette;
mod romanize;
mod presentation;
mod queue;
mod suggestions;
#[cfg(feature = "desktop")]
mod tags;
#[cfg(feature = "desktop")]
mod tapsync;
#[cfg(feature = "desktop")]
mod songinfo;
#[cfg(feature = "desktop")]
#[cfg_attr(not(windows), allow(dead_code))]
mod lockscreen;
#[cfg(feature = "desktop")]
mod saver;
#[cfg(feature = "desktop")]
mod files;
#[cfg(feature = "desktop")]
mod feel;
#[cfg(feature = "desktop")]
mod smart;
#[cfg(feature = "desktop")]
mod feed;
#[cfg(feature = "desktop")]
mod levels;
#[cfg(feature = "desktop")]
mod quality;
#[cfg(feature = "desktop")]
mod exact;
#[cfg(feature = "desktop")]
mod tempo;
#[cfg(feature = "desktop")]
mod beats;
#[cfg(feature = "desktop")]
mod study;
#[cfg(feature = "desktop")]
mod mix;
mod signs;
mod vibe;
mod theme;
mod ui;
#[cfg(all(windows,feature="desktop"))]
mod desktop;
#[cfg(all(windows,feature="desktop"))]
mod tray;
#[cfg(all(windows,feature="desktop"))]
mod embedded;
#[cfg(feature="desktop")]
mod signin;
#[cfg(feature="desktop")]
mod crash;
#[cfg(feature="desktop")]
mod ytdlp;
#[cfg(feature="desktop")]
mod discord;
#[cfg(feature="desktop")]
mod lastfm;
#[cfg(feature="desktop")]
mod remote;
#[cfg(feature="desktop")]
mod together;
#[cfg(feature="desktop")]
mod spotify;
#[cfg(feature="desktop")]
mod stats;
#[cfg(feature="desktop")]
mod matching;
#[cfg(feature="desktop")]
mod taste;
#[cfg(feature="desktop")]
mod similar;
#[cfg(feature="desktop")]
mod foryou;
#[cfg(feature="desktop")]
mod find;
#[cfg(feature="desktop")]
mod recap;
#[cfg(feature="desktop")]
mod tune;
#[cfg(feature="desktop")]
mod transfer;
#[cfg(feature="desktop")]
mod releases;
#[cfg(feature="desktop")]
mod spectrum;
#[cfg(feature="desktop")]
mod stage;
#[cfg(feature="desktop")]
mod studio;
#[cfg(feature="desktop")]
mod video;
#[cfg(feature="desktop")]
mod visual;
#[cfg(feature = "desktop")]
mod cards;
#[cfg(feature="desktop")]
mod presets;
#[cfg(feature="desktop")]
mod lights;
use hold::Hold;
use eframe::egui::{self, Pos2, Rect, Vec2};
use model::*;
use std::sync::{mpsc, Arc, Mutex};
/// Home warms only this many first-shelf tracks, once the final feed arrives.
const HOME_WARM_TRACKS: usize = 4;
const MIN_WINDOW: [f32; 2] = [900., 520.];
/// Songs remembered in the listening history.
const HISTORY: usize = 200;
#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    crash::install();
    let preview=std::env::args().any(|a|a=="--render-preview");
    // As a screen saver: the small picture of it in Windows' settings is left empty.
    #[cfg(feature = "desktop")]
    if saver::asked()==Some(saver::Ask::Peek) { return Ok(()); }
    #[cfg(feature = "desktop")]
    let resting=saver::on();
    #[cfg(feature = "desktop")]
    let desk=saver::asked()==Some(saver::Ask::Desk);
    #[cfg(feature = "desktop")]
    if desk { let Some(_parent)=saver::desk() else { return Ok(()); }; #[cfg(windows)] saver::end_with(_parent); }
    #[cfg(not(feature = "desktop"))]
    let (resting,desk)=(false,false);
    // Windows starts SkewPlay this way when someone signs in: playing is a click away, but no window.
    let hidden=cfg!(windows)&&trace::flag("--hidden");
    #[cfg(all(windows,feature="desktop"))]
    if !["--render-preview","--online-check","--bridge-check","--integration-report"].iter().any(|a|trace::flag(a)) && !resting && !tray::only_copy(hidden) { return Ok(()); }
    native::init();
    let size=std::env::args().position(|a|a=="--preview-size").and_then(|i|std::env::args().nth(i+1)).and_then(|v|v.split_once('x').and_then(|(w,h)|Some([w.parse::<f32>().ok()?,h.parse::<f32>().ok()?]))).unwrap_or([1460.,960.]);
    // The window opens as it was left: maximized, or at its own size and place (see `window`).
    let maximized = window::Place::load(&native::preferences()).is_none_or(|p| p.maximized);
    let mut viewport = egui::ViewportBuilder::default()
            .with_title("SkewPlay")
            .with_icon(brand::icon())
            .with_maximized(maximized && !preview && !hidden && !resting)
            .with_visible(!preview)
            .with_inner_size(size)
            // Fits a 1366×768 laptop at 125% and a 1080p one at 150%, taskbar and title bar included.
            .with_min_inner_size(if std::env::args().any(|a| a == "--preview-mini") { ui::mini::MINI } else { MIN_WINDOW })
            // Opaque: the glass frosts the app's own backdrop, never the desktop behind it.
            .with_transparent(false);
    if desk { viewport = viewport.with_position([-20000., -20000.]).with_active(false).with_decorations(false).with_taskbar(false); }
    else if resting { viewport = viewport.with_fullscreen(true).with_decorations(false).with_always_on_top().with_taskbar(false); }
    // eframe always shows the window for its first frame, so that happens off the screen.
    if hidden { viewport = viewport.with_position([-20000., -20000.]).with_active(false); }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "SkewPlay",
        options,
        Box::new(|cc| Ok(Box::new(SkewPlay::new(cc)))),
    )
}
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window().unwrap().document().unwrap();
        let canvas = document
            .get_element_by_id("skewplay-canvas")
            .unwrap()
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .unwrap();
        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(SkewPlay::new(cc)))),
            )
            .await
            .expect("SkewPlay web renderer");
    });
}
enum Message {
    /// A shortcut pressed in any app.
    #[cfg(all(windows,feature="desktop"))]
    Anywhere(hotkeys::Act),
    /// What to show in the view with this id (see `nav`), then further parts of its list.
    Page(u64, Result<Page, String>),
    More(u64, Result<Page, String>),
    /// Home load generation, result, and whether this is the load's final message.
    Home(u64, Result<HomeFeed, music::MusicError>, bool),
    Login(Result<(), String>),
    #[cfg(feature = "desktop")]
    SpotifySignedIn(Result<(), String>),
    Lyrics(String, Result<lyrics::Lyrics, String>),
    /// A song's words in another language, by track id and language.
    #[cfg(feature = "desktop")]
    Romanized(String, Result<Vec<String>, String>),
    #[cfg(feature = "desktop")]
    Translated(String, String, Result<translate::Translation, String>),
    /// A cover's colours and backdrop, by track id; `None` if the picture can't be read.
    Art(String, Option<cover_loader::Art>),
    /// The large cover of a song, for behind its lyrics.
    Picture(String, Option<Arc<living::Picture>>),
    /// What the service offers for the words being typed.
    Suggestions(u64, Result<suggestions::Answer, String>),
    /// The taste, picks, radio and search results.
    Ours(ui::foryou::News),
    /// Whether the account likes a song.
    Liked(String, bool),
    /// The account's playlists, to add songs to.
    OwnPlaylists(Result<Vec<Track>, String>),
    /// Songs were added to a playlist: what to say, or what went wrong.
    AddedToPlaylist(Result<String, String>),
    /// A change to the playlist shown by the view with this id.
    Edited(u64, Result<ui::library::Edited, String>),
    /// Following or saving failed: how it still is, in the view with this id, and why.
    Kept(u64, Keep, String),
    #[cfg(all(windows,feature="desktop"))]
    Media(desktop::Action),
    /// From the icon by the clock.
    #[cfg(all(windows,feature="desktop"))]
    Tray(tray::Event),
    /// The download folder chosen in the system picker (`None`: cancelled).
    Folder(Option<std::path::PathBuf>),
    /// A folder with the person's own music, chosen in the system picker.
    #[cfg(feature = "desktop")]
    MusicFolder(Option<std::path::PathBuf>),
    /// A paired phone asks for something.
    #[cfg(feature = "desktop")]
    Remote(remote::Ask),
    /// The update installer is running: close so it can replace SkewPlay.
    UpdateInstalling,
    /// The update could not be installed, and why.
    #[cfg(feature = "desktop")]
    UpdateStopped(String),
}
/// Sends a message to the window and wakes it to read it.
#[derive(Clone)]
struct Tx(mpsc::Sender<Message>, egui::Context);
impl Tx {
    fn send(&self, message: Message) -> Result<(), mpsc::SendError<Message>> {
        self.0.send(message)?;
        self.1.request_repaint();
        Ok(())
    }
}
/// What a notification's button opens.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum NoticeAction { Queue, Downloads, Releases, Transfer, Suggest }
/// When playback stops by itself.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Sleep { At(std::time::Instant), EndOfSong }
/// The "Add to playlist" window.
#[derive(Default)]
pub(crate) struct PlaylistPicker {
    pub songs: Vec<Track>,
    pub lists: Option<Result<Vec<Track>, String>>,
    pub name: String,
    pub busy: bool,
    pub error: String,
}
struct SkewPlay {
    /// The window that moves a playlist, and whether a move was under way a frame ago.
    #[cfg(feature = "desktop")]
    transfer: Option<ui::transfer::Window>,
    #[cfg(feature = "desktop")]
    transfer_busy: bool,
    #[cfg(feature = "desktop")]
    smart: ui::smart::State,
    /// The window that changes what a song's file says about it.
    #[cfg(feature = "desktop")]
    songedit: Option<ui::songedit::Window>,
    #[cfg(feature = "desktop")]
    headphones: presets::Headphones,
    #[cfg(feature = "desktop")]
    lights: lights::Lights,
    #[cfg(feature = "desktop")]
    services: ui::services::Services,
    /// What was listened to, and the yearly recap.
    #[cfg(feature = "desktop")]
    stats: ui::stats::State,
    #[cfg(feature = "desktop")]
    cards: ui::cards::State,
    #[cfg(feature = "desktop")]
    visual: ui::visual::State,
    /// What paired phones were last told.
    #[cfg(feature = "desktop")]
    remote: ui::remote::Told,
    /// What Spotify's player was last told of the queue.
    #[cfg(feature = "desktop")]
    spotify_plan: u64,
    sleep: Option<Sleep>,
    /// Goes off at a time of day; the clock when it was last looked at; since when the music
    /// gets louder and how loud it gets; and the volume it was last turned to.
    #[cfg(feature = "desktop")]
    alarm: alarm::Alarm,
    /// What it plays, and since when that is being looked for.
    #[cfg(feature = "desktop")]
    alarm_with: alarm::With,
    #[cfg(feature = "desktop")]
    waking: Option<(std::time::Instant, f32)>,
    /// The volume before the sleep timer let it sink, and what it was last turned to.
    #[cfg(feature = "desktop")]
    sinking: Option<(f32, f32)>,
    #[cfg(feature = "desktop")]
    alarm_seen: u32,
    #[cfg(feature = "desktop")]
    rising: Option<(std::time::Instant, f32)>,
    #[cfg(feature = "desktop")]
    risen: f32,
    /// The part of the song that is repeated, and where the song was when it was last looked at.
    #[cfg(feature = "desktop")]
    looped: ui::practice::Loop,
    #[cfg(feature = "desktop")]
    looped_at: f64,
    /// Which small windows are open.
    practice: bool,
    /// The words being timed by hand.
    #[cfg(feature = "desktop")]
    tap: Option<tapsync::Tap>,
    timers: bool,
    /// The volume, in percent, to go back to after muting.
    unmuted: f32,
    /// The window as it was before it became the mini player.
    mini: Option<ui::mini::Before>,
    /// What was last written of the queue and of the place in the song, and when.
    saved_queue: u64,
    saved_place: (String, i64),
    saved_at: std::time::Instant,
    /// An account's likes and playlists can be read and changed.
    library: bool,
    liked: std::collections::HashMap<String, bool>,
    picker: Option<PlaylistPicker>,
    ask: Option<ui::library::Ask>,
    /// Goes on with similar songs when the queue runs out.
    autoplay: bool,
    /// The person's taste, and what is suggested by it.
    ours: ui::foryou::State,
    queue: queue::Queue,
    queue_open: bool,
    queue_drag: Option<usize>,
    ended_seen: u64,
    /// Songs that could not be played: the count last seen, how many failed in a row, and
    /// whether the current one came up by itself (then a failure moves on to the next).
    failed_seen: u64,
    failures: u32,
    auto_started: bool,
    lyrics_manual_until: f64,
    /// Floating lyrics: per-line springs, the scroll they head for, and the lyrics they belong to.
    lyric_springs: Vec<ui::float_lyrics::Spring>,
    lyric_scroll: f32,
    lyric_motion_key: String,
    /// How lyrics are shown: a text thread unless chosen otherwise.
    lyrics_style: ui::kinetic::Style,
    /// The type the moving styles are set in.
    lyrics_face: ui::kinetic::Face,
    /// What the playing song looks like, by its id.
    song_look: Option<(String, Arc<vibe::Look>)>,
    /// The translation is shown under the lyrics, in this language.
    translate: bool,
    /// Lyrics in other writing are shown in Latin letters too.
    /// Lyrics in the letters they are written in, not as they sound.
    native_lyrics: bool,
    /// The song whose lines are being read, or couldn't be.
    romanizing: String,
    translate_to: String,
    /// The song and language being translated or last tried, and what went wrong.
    translating: Option<(String, String)>,
    translate_error: String,
    /// Text-thread lyrics: per-line springs, the reader's scroll back through history, and the
    /// lyrics they belong to.
    thread_springs: Vec<Option<ui::float_lyrics::Spring>>,
    thread_scroll: f32,
    thread_key: String,
    /// The full-screen Up next card's rect from the last frame, drawn as a glass pane.
    #[cfg(all(windows,feature="desktop"))]
    desktop: Option<desktop::Integration>,
    #[cfg(all(windows,feature="desktop"))]
    lock_screen: Option<lockscreen::LockScreen>,
    /// Shows the words on the lock screen, and what it was last told to show.
    lock_lyrics: bool,
    #[cfg_attr(not(all(windows,feature="desktop")),allow(dead_code))]
    lock_told: String,
    /// Lyrics on the desktop: whether they show, where, whether they are being moved, and what
    /// they were last told.
    #[cfg(all(windows,feature="desktop"))]
    overlay: Option<overlay::Overlay>,
    #[cfg(all(windows,feature="desktop"))]
    overlay_told: String,
    desktop_lyrics: bool,
    desktop_moving: bool,
    #[cfg(feature="desktop")]
    desktop_place: overlay::Place,
    /// Shortcuts that work in any app, and the one whose keys are being picked.
    #[cfg(all(windows,feature="desktop"))]
    hotkeys: Option<hotkeys::Hotkeys>,
    /// The song over a game, and what it was last told.
    #[cfg(all(windows,feature="desktop"))]
    hud: Option<hud::Hud>,
    #[cfg(all(windows,feature="desktop"))]
    hud_told: Option<hud::Song>,
    /// It also comes up for a moment when a shortcut changes something.
    hud_glance: bool,
    hotkeys_on: bool,
    #[cfg(feature="desktop")]
    hotkey_table: hotkeys::Table,
    #[cfg(feature="desktop")]
    picking: Option<hotkeys::Act>,
    #[cfg(all(windows,feature="desktop"))]
    tray: Option<tray::Tray>,
    /// Started without a window, which goes away once eframe has shown it (see `main`).
    #[cfg_attr(not(all(windows,feature="desktop")),allow(dead_code))]
    hide_first: bool,
    /// Where the window was last, for the next start.
    place: Option<window::Place>,
    /// The window goes back there, now that it isn't the mini player any more.
    place_again: bool,
    was_minimized: bool,
    #[cfg(all(windows,feature="desktop"))]
    hwnd: Option<windows::Win32::Foundation::HWND>,
    /// Closing the window keeps SkewPlay by the clock, playing.
    background: bool,
    /// Where the window goes was explained once.
    background_told: bool,
    /// SkewPlay starts when the person signs in to Windows.
    with_windows: bool,
    /// Really close this time.
    quitting: bool,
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
    /// This copy is the screen saver.
    #[cfg(feature = "desktop")]
    saver: Option<saver::Saver>,
    /// This copy's own window, to be put into another one (see `saver::fill`).
    #[cfg(all(windows,feature="desktop"))]
    desk_window: Option<isize>,
    #[cfg(feature = "desktop")]
    saver_shift: f64,
    #[cfg(feature = "desktop")]
    together: together::player::Together,
    /// Full-screen lyrics when the PC rests, and what Windows did before.
    #[cfg(feature = "desktop")]
    saver_before: serde_json::Value,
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
    query: String,
    busy: bool,
    error: String,
    /// An audio-device problem the person dismissed; shown again only if it changes.
    hidden_audio_error: String,
    notice: String,
    notice_action: Option<NoticeAction>,
    notice_since: std::time::Instant,
    tx: Tx,
    rx: mpsc::Receiver<Message>,
    live: bool,
    /// Frosted-glass backdrop shader; `None` when the GPU can't run it (the solid look is used).
    shader: Option<Arc<Mutex<glass::Glass>>>,
    /// The cover that opens behind moving lyrics, and what it is drawn with.
    living: living::State,
    living_shader: Option<Arc<Mutex<living::Living>>>,
    /// Whether the cover opens and moves behind lyrics, and light runs around the edge.
    living_cover: bool,
    edge_light: bool,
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
    /// Which design the window has.
    look: ui::look::Look,
    /// How much of the window's foot the player covers, for what opens over it.
    foot: f32,
    /// Where the dock's cover was drawn: Now Playing's cover grows out of it.
    dock_cover: Option<Rect>,
    /// Mosaic: the playing song's large tile can be seen, so the player isn't needed.
    large_in_sight: bool,
    /// Mosaic's Now Playing shows the next songs instead of the lyrics.
    next_beside: bool,
    /// The lyrics stand on a light card, which fills the view.
    light_sheet: bool,
    accent: [f32; 3],
    target_accent: [f32; 3],
    secondary: [f32; 3],
    target_secondary: [f32; 3],
    /// A third colour of the cover, for the part of a song that is unlike the rest.
    third: Option<[f32; 3]>,
    art_key: String,
    art_image: String,
    /// Colours and backdrops of recent covers, by track id; `None` while one is being made.
    art: std::collections::HashMap<String, Option<cover_loader::Art>>,
    /// Seconds the backdrop has drifted; it stands still while nothing plays.
    drift: f32,
    art_now: Option<Arc<glass::Smudge>>,
    art_before: Option<Arc<glass::Smudge>>,
    art_mix: f32,
    art_amount: f32,
    recent: Vec<Recent>,
    last_recorded: String,
    nav: nav::Nav,
    lyrics: Option<lyrics::Lyrics>,
    lyrics_error: String,
    lyrics_loading: bool,
    last_prefetch: String,
    lyrics_key: String,
    lyrics_offset: f64,
    /// Swear words in lyrics are shown as stars.
    /// Moving lyrics are drawn as solid letters.
    deep_lyrics: bool,
    /// Words that are sung give off light.
    glow_lyrics: bool,
    censor: bool,
    /// Songs marked as explicit are left out, and not played.
    clean: bool,
    /// When a click on the lyrics last paused or played the song, and which it did.
    tapped: Option<(f64, bool)>,
    /// A menu or a dialog was open over the lyrics a frame ago.
    over: bool,
    /// The pointer went down while a click would pause the song.
    tap_began: bool,
    pub(crate) wheel: wheel::Wheel,
    /// How hard the words on the screen are sung.
    stressed: stress::Stressed,
    /// What `now.json` last said, the position in it and when that was.
    told_others: (String, f64, f64),
    /// Offsets set by hand, by song: they are the lyrics' fault, so they stay with the song.
    lyrics_offsets: std::collections::BTreeMap<String, f64>,
    /// How late each sound output is, in milliseconds. Wireless headphones can be, and don't say so.
    sound_delays: std::collections::BTreeMap<String, f32>,
    follow: bool,
    filter: String,
    /// Words typed to narrow the downloads, and their order.
    find: String,
    sort: ui::lists::Sort,
    #[cfg(feature = "desktop")]
    files: ui::files::Shown,
    started: std::time::Instant,
    last_poll: std::time::Instant,
    /// When `snapshot.position` was last read, so the position can advance smoothly between reads.
    /// Where the seek bar's handle is while it is being dragged.
    seeking: Option<f64>,
    /// Since when the song's sound is on its way.
    loading_since: Option<std::time::Instant>,
    audio_settings: bool,
    audio_form: audio::Effects,
    last_current: String,
    home: Vec<HomeShelf>,
    home_profile:String,
    /// Home shows what everyone sees, not an account's own.
    home_guest: bool,
    home_loading: bool,
    home_error: String,
    /// Non-destructive notice when a refresh failed transiently; shelves stay.
    home_notice: String,
    home_epoch: u64,
    home_connected: bool,
    music_consent: bool,
    browser_headers: String,
    browser_focus:bool,
    /// The page each card row is turned to, by view and row.
    shelf_offsets: std::collections::HashMap<(u64, usize), usize>,
}
impl SkewPlay {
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
        let look = if std::env::args().any(|a| a == "--preview-mosaic") { ui::look::Look::Mosaic } else { ui::look::Look::from_key(preferences["look"].as_str().unwrap_or_default()) };
        theme::install_fonts(&cc.egui_ctx, look);
        theme::apply_style(&cc.egui_ctx, preferences["live"].as_bool().unwrap_or(true));
        let (tx, rx) = mpsc::channel();
        let tx = Tx(tx, cc.egui_ctx.clone());
        #[cfg(feature = "desktop")]
        native::wake_with(cc.egui_ctx.clone());
        let shader = match cc.gl.as_ref().map(|gl| glass::Glass::new(gl)) {
            Some(Ok(s)) => Some(Arc::new(Mutex::new(s))),
            Some(Err(e)) => { eprintln!("Glass backdrop unavailable, using the solid look: {e}"); None }
            None => None,
        };
        let living_shader = match cc.gl.as_ref().map(|gl| living::Living::new(gl)) {
            Some(Ok(s)) => Some(Arc::new(Mutex::new(s))),
            Some(Err(e)) => { eprintln!("Living cover unavailable: {e}"); None }
            None => None,
        };
        #[cfg(all(windows,feature="desktop"))]
        let desktop = if std::env::args().any(|a|a=="--render-preview")||saver::on() {None} else {
            let tx=tx.clone();let ctx=cc.egui_ctx.clone();
            match desktop::Integration::new(cc,move |event| {let _=tx.send(Message::Media(event));ctx.request_repaint();}){
                Ok(value)=>Some(value),Err(error)=>{let args:Vec<_>=std::env::args().collect();if let Some(path)=args.iter().position(|a|a=="--integration-report").and_then(|i|args.get(i+1)){let _=std::fs::write(path,serde_json::json!({"error":error}).to_string());}None}
            }
        };
        #[cfg(all(windows,feature="desktop"))]
        let lock_screen = desktop.as_ref().map(|d| lockscreen::LockScreen::new(d.window()));
        #[cfg(all(windows,feature="desktop"))]
        let overlay = desktop.as_ref().map(|d| overlay::Overlay::new(d.window()));
        #[cfg(all(windows,feature="desktop"))]
        let hud = desktop.as_ref().map(|d| { let (tx, ctx) = (tx.clone(), cc.egui_ctx.clone()); hud::Hud::new(d.window(), move |act| { let _ = tx.send(Message::Anywhere(act)); ctx.request_repaint(); }) });
        #[cfg(feature="desktop")]
        let (hotkeys_on, hotkey_table) = (preferences["hotkeys"].as_bool().unwrap_or(false), hotkeys::Table::load(&preferences["hotkeyKeys"]));
        #[cfg(all(windows,feature="desktop"))]
        let hotkeys = desktop.as_ref().and_then(|_| {
            let tx=tx.clone();let ctx=cc.egui_ctx.clone();
            let h = hotkeys::Hotkeys::new(move |act| {let _=tx.send(Message::Anywhere(act));ctx.request_repaint();})?;
            if hotkeys_on { h.set(Some(hotkey_table.clone())); }
            Some(h)
        });
        #[cfg(feature="desktop")]
        if let Some(alarm) = serde_json::from_value::<alarm::Alarm>(preferences["alarm"].clone()).ok().filter(|a| a.on && !saver::on()) { alarm::wake_pc(Some(alarm.left(alarm::clock()))); }
        let hide_first=cfg!(windows)&&trace::flag("--hidden");
        let place=window::Place::load(&preferences);
        #[cfg(all(windows,feature="desktop"))]
        let desk_window=window::handle(cc);
        #[cfg(all(windows,feature="desktop"))]
        let hwnd=desk_window.filter(|_|!trace::flag("--render-preview")&&!saver::on());
        // Nothing of it is on screen before the first frame is drawn.
        #[cfg(all(windows,feature="desktop"))]
        if let Some(hwnd)=hwnd.filter(|_|!hide_first){window::put(hwnd,place,false);}
        #[cfg(all(windows,feature="desktop"))]
        let tray = if std::env::args().any(|a|a=="--render-preview")||saver::on() {None} else {
            let tx=tx.clone();
            tray::refresh_start();
            tray::Tray::new(cc,hide_first.then_some(place),move |event|{let _=tx.send(Message::Tray(event));}).map_err(|e|eprintln!("No icon by the clock: {e}")).ok()
        };
        #[cfg(all(windows,feature="desktop"))]
        // The online player (a WebView2 page) costs well over 100 MB, so it is only opened when a
        // song needs it; `--online-check` opens it at once to test it.
        let online=if !std::env::args().any(|a|a=="--online-check"){None}else{match embedded::Player::new(cc,&cc.egui_ctx){Ok(player)=>Some(player),Err(e)=>{embedded::unavailable(&e);None}}};
        let launch_args:Vec<String>=if cfg!(target_arch="wasm32"){Vec::new()}else{std::env::args().collect()};
        #[cfg(feature = "desktop")]
        if !saver::on() && !launch_args.iter().any(|a| a.starts_with("--render-preview") || a == "--online-check") {
            update::AUTO.store(preferences["autoUpdate"].as_bool().unwrap_or(true), std::sync::atomic::Ordering::Relaxed);
            update::start_checks(cc.egui_ctx.clone());
        }
        #[cfg(feature = "desktop")]
        let restored = {
            // Previews and checks start empty.
            if saver::on() || launch_args.iter().any(|a| ["--render-preview", "--online-check", "--bridge-check"].contains(&a.as_str())) { Default::default() } else {
                let (queue, last) = native::last_session();
                if let Some(track) = queue.current().filter(|t| t.id == last.id).cloned() {
                    native::restore(track.clone(), last.position, last.duration);
                    native::warm(vec![track]);
                }
                queue
            }
        };
        #[cfg(not(feature = "desktop"))]
        let restored = queue::Queue::default();
        #[cfg(feature = "desktop")]
        let plain = saver::on() || launch_args.iter().any(|a| a == "--render-preview" || a == "--online-check" || a == "--bridge-check");
        #[cfg(feature = "desktop")]
        if !plain {
            let ctx = cc.egui_ctx.clone();
            releases::start(move || ctx.request_repaint());
            let tx = tx.clone();
            remote::start(move |ask| { let _ = tx.send(Message::Remote(ask)); });
        }
        if !plain { lastfm::start(); }
        Self {
            #[cfg(feature = "desktop")]
            saver: saver::on().then(Default::default),
            #[cfg(all(windows,feature="desktop"))]
            desk_window: desk_window.map(|h| h.0 as isize),
            #[cfg(feature = "desktop")]
            saver_shift: 0.,
            #[cfg(feature = "desktop")]
            together: Default::default(),
            #[cfg(feature = "desktop")]
            saver_before: preferences["saverBefore"].clone(),
            #[cfg(feature = "desktop")]
            transfer: None,
            #[cfg(feature = "desktop")]
            transfer_busy: false,
            #[cfg(feature = "desktop")]
            smart: Default::default(),
            #[cfg(feature = "desktop")]
            songedit: None,
            #[cfg(feature = "desktop")]
            headphones: presets::Headphones::load(!plain),
            #[cfg(feature = "desktop")]
            lights: lights::Lights::load(!plain),
            #[cfg(feature = "desktop")]
            services: ui::services::Services::load(&preferences),
            #[cfg(feature = "desktop")]
            stats: Default::default(),
            #[cfg(feature = "desktop")]
            cards: ui::cards::State::load(&preferences),
            #[cfg(feature = "desktop")]
            visual: ui::visual::State::load(&preferences),
            #[cfg(feature = "desktop")]
            remote: Default::default(),
            #[cfg(feature = "desktop")]
            spotify_plan: 0,
            sleep: None,
            #[cfg(feature = "desktop")]
            alarm: serde_json::from_value(preferences["alarm"].clone()).unwrap_or_default(),
            #[cfg(feature = "desktop")]
            alarm_with: serde_json::from_value(preferences["alarmWith"].clone()).unwrap_or_default(),
            #[cfg(feature = "desktop")]
            waking: None,
            #[cfg(feature = "desktop")]
            sinking: None,
            #[cfg(feature = "desktop")]
            alarm_seen: alarm::clock(),
            #[cfg(feature = "desktop")]
            rising: None,
            #[cfg(feature = "desktop")]
            risen: 0.,
            #[cfg(feature = "desktop")]
            looped: Default::default(),
            #[cfg(feature = "desktop")]
            looped_at: 0.,
            practice: false,
            #[cfg(feature = "desktop")]
            tap: None,
            timers: false,
            unmuted: 50.,
            mini: launch_args.iter().any(|a| a == "--preview-mini").then(Default::default),
            saved_queue: restored.fingerprint(),
            saved_place: Default::default(),
            saved_at: std::time::Instant::now(),
            library: false,
            liked: Default::default(),
            picker: None,
            ask: None,
            autoplay: preferences["autoplay"].as_bool().unwrap_or(true),
            ours: ui::foryou::State::new(preferences["radioMood"].as_str().unwrap_or("")),
            queue: restored,
            queue_open: launch_args.iter().any(|a|a=="--preview-queue"),
            queue_drag: None,
            ended_seen: 0,
            failed_seen: 0,
            failures: 0,
            auto_started: false,
            lyrics_manual_until: 0.,
            lyric_springs: Vec::new(),
            lyric_scroll: 0.,
            lyrics_face: launch_args.iter().position(|a| a == "--preview-lyrics-face").and_then(|i| launch_args.get(i + 1)).map(String::as_str)
                // Builds before songs had looks of their own always saved these, chosen or not.
                .or(preferences["lyricsFace"].as_str().filter(|f| preferences["songLooks"] == true || *f != "heavy")).and_then(ui::kinetic::Face::from_key).unwrap_or(ui::kinetic::Face::Match),
            song_look: None,
            lyrics_style: {
                use ui::kinetic::Style;
                let asked = launch_args.iter().position(|a| a == "--preview-lyrics-style").and_then(|i| launch_args.get(i + 1));
                if launch_args.iter().any(|a| a == "--preview-floating-lyrics") { Style::Floating }
                else { asked.map(String::as_str).or(preferences["lyricsStyle"].as_str().filter(|s| preferences["songLooks"] == true || *s != "mix")).and_then(Style::from_key).unwrap_or(Style::Match) }
            },
            translate: preferences["translate"].as_bool().unwrap_or(false),
            translate_to: preferences["translateTo"].as_str().filter(|c| translate::name(c).is_some()).unwrap_or("en").into(),
            translating: None,
            native_lyrics: preferences["nativeLyrics"].as_bool().unwrap_or(false),
            romanizing: String::new(),
            translate_error: String::new(),
            thread_springs: Vec::new(),
            thread_scroll: 0.,
            thread_key: String::new(),
            lyric_motion_key: String::new(),
            #[cfg(all(windows,feature="desktop"))]
            desktop,
            #[cfg(all(windows,feature="desktop"))]
            tray,
            #[cfg(all(windows,feature="desktop"))]
            lock_screen,
            lock_lyrics: preferences["lockLyrics"].as_bool().unwrap_or(true),
            lock_told: String::new(),
            #[cfg(all(windows,feature="desktop"))]
            overlay,
            #[cfg(all(windows,feature="desktop"))]
            overlay_told: String::new(),
            desktop_lyrics: preferences["desktopLyrics"].as_bool().unwrap_or(false),
            desktop_moving: false,
            #[cfg(feature="desktop")]
            desktop_place: serde_json::from_value(preferences["desktopPlace"].clone()).unwrap_or_default(),
            #[cfg(all(windows,feature="desktop"))]
            hotkeys,
            #[cfg(all(windows,feature="desktop"))]
            hud,
            #[cfg(all(windows,feature="desktop"))]
            hud_told: None,
            hud_glance: preferences["songOverGames"].as_bool().unwrap_or(true),
            #[cfg(feature="desktop")]
            hotkeys_on,
            #[cfg(not(feature="desktop"))]
            hotkeys_on: false,
            #[cfg(feature="desktop")]
            hotkey_table,
            #[cfg(feature="desktop")]
            picking: None,
            hide_first,
            place,
            place_again: false,
            was_minimized: false,
            #[cfg(all(windows,feature="desktop"))]
            hwnd,
            background: preferences["background"].as_bool().unwrap_or(true),
            background_told: preferences["backgroundTold"].as_bool().unwrap_or(false),
            #[cfg(all(windows,feature="desktop"))]
            with_windows: tray::starts_with_windows(),
            #[cfg(not(all(windows,feature="desktop")))]
            with_windows: false,
            quitting: false,
            suggestions: suggestions::Suggestions::with_recent(ui::find::searches()),
            #[cfg(all(windows,feature="desktop"))]
            online,
            #[cfg(all(windows,feature="desktop"))]
            online_idle: None,
            #[cfg(all(windows,feature="desktop"))]
            signin: None,
            signin_request: None,
            search_focus: false,
            preview_path: launch_args.iter().position(|a| a == "--render-preview").and_then(|i|launch_args.get(i+1)).map(Into::into),
            preview_requested: false,
            preview_click_step: 0,
            preview_fixture: if launch_args.iter().any(|a|a=="--render-preview"){launch_args.iter().position(|a|a=="--preview-fixture").and_then(|i|launch_args.get(i+1)).and_then(|p|std::fs::read(p).ok()).and_then(|b|serde_json::from_slice(&b).ok())}else{None},
            online_bounds: None,
            #[cfg(all(windows,feature="desktop"))]
            online_parked: false,
            full_player: launch_args.iter().any(|a|a=="--preview-full"||a=="--preview-lyrics"||a.eq_ignore_ascii_case("/s")),
            full_lyrics: launch_args.iter().any(|a|a=="--preview-lyrics"),
            logo: brand::texture(&cc.egui_ctx),
            intro_started: None,
            intro_finished: launch_args.iter().any(|a|a=="--render-preview"||a=="/s"||a=="/S") && !launch_args.iter().any(|a|a=="--preview-intro"),
            intro_freeze: launch_args.iter().position(|a|a=="--preview-intro").and_then(|i|launch_args.get(i+1)).and_then(|v|v.parse().ok()),
            snapshot: Snapshot::default(),
            query: String::new(),
            busy: false,
            error: String::new(),
            hidden_audio_error: String::new(),
            notice: if launch_args.iter().all(|a| a != "--render-preview" && !a.eq_ignore_ascii_case("/s")) && crash::take_crashed() { "SkewPlay closed unexpectedly last time. Settings has the crash log.".into() } else { String::new() },
            notice_action: None,
            notice_since: std::time::Instant::now(),
            tx,
            rx,
            live: preferences["live"].as_bool().unwrap_or(true),
            shader,
            living: Default::default(),
            living_shader,
            living_cover: preferences["livingCover"].as_bool().unwrap_or(true),
            edge_light: preferences["edgeLight"].as_bool().unwrap_or(true),
            // Always glass; `--preview-solid` only renders the fallback used without OpenGL 3.3.
            glass: !std::env::args().any(|a| a == "--preview-solid"),
            liquid: preferences["glassStyle"].as_str() == Some("liquid") || std::env::args().any(|a| a == "--preview-liquid"),
            fullscreen_now_playing: preferences["fullscreenNowPlaying"].as_bool().unwrap_or(false),
            auto_update: preferences["autoUpdate"].as_bool().unwrap_or(true),
            look,
            foot: 0.,
            dock_cover: None,
            large_in_sight: false,
            light_sheet: false,
            next_beside: std::env::args().any(|a| a == "--preview-next"),
            accent: palette::Palette::default().primary,
            target_accent: palette::Palette::default().primary,
            secondary: palette::Palette::default().secondary,
            target_secondary: palette::Palette::default().secondary,
            third: None,
            art_key: String::new(),
            art_image: String::new(),
            art: Default::default(),
            drift: 0.,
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
            nav: nav::Nav::default(),
            lyrics: None,
            lyrics_error: String::new(),
            lyrics_loading: false,
            last_prefetch: String::new(),
            lyrics_key: String::new(),
            lyrics_offset: 0.,
            deep_lyrics: preferences["deepLyrics"].as_bool().unwrap_or(true),
            glow_lyrics: preferences["glowLyrics"].as_bool().unwrap_or(true),
            censor: preferences["censorLyrics"].as_bool().unwrap_or(false),
            clean: preferences["hideExplicit"].as_bool().unwrap_or(false),
            tapped: None,
            over: false,
            tap_began: false,
            wheel: Default::default(),
            stressed: Default::default(),
            told_others: Default::default(),
            lyrics_offsets: serde_json::from_value(preferences["lyricsOffsets"].clone()).unwrap_or_default(),
            sound_delays: serde_json::from_value(preferences["soundDelays"].clone()).unwrap_or_default(),
            follow: true,
            filter: "All".into(),
            find: String::new(),
            sort: Default::default(),
            #[cfg(feature = "desktop")]
            files: Default::default(),
            started: std::time::Instant::now(),
            last_poll: std::time::Instant::now() - std::time::Duration::from_secs(1),
            seeking: None,
            loading_since: None,
            audio_settings: launch_args.iter().any(|a|a=="--preview-audio"),
            audio_form: audio::Effects::default(),
            last_current: String::new(),
            home: Vec::new(),
            home_profile:String::new(),
            home_guest: false,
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
        self.set_service_home(Vec::new());
        self.home_profile.clear();
        self.home_error.clear();
        self.home_notice.clear();
        #[cfg(feature = "desktop")]
        { self.library = music::has_browser_session(); }
        self.home_loading = true;
        let epoch = self.home_epoch;
        let tx = self.tx.clone();
        #[cfg(feature = "desktop")]
        std::thread::spawn(move || {
            // Show the last verified Home at once, then the first fresh page,
            // then the complete feed (each replaces the previous one).
            // `home_loading` stays set until the final message.
            if let Some(feed) = music::cached_home() { let _ = tx.send(Message::Home(epoch, Ok(feed), false)); }
            let send = |first: &HomeFeed| { let _ = tx.send(Message::Home(epoch, Ok(first.clone()), false)); };
            let mut result = music::home_with(send);
            // A session that has ended still leaves the Home everyone sees, under its notice.
            if matches!(&result, Err(e) if e.failure == music::Failure::SignedOut) {
                let _ = tx.send(Message::Home(epoch, result, false));
                result = music::guest_home(send);
            }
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
    /// Shows `view` and fills it from `load`, which runs off the UI thread. `replace` puts it in
    /// place of the current page instead of adding a Back step.
    fn load_view(&mut self, mut view: nav::View, replace: bool, load: impl FnOnce() -> Result<Page, String> + Send + 'static) {
        self.error.clear();
        view.loading = true;
        // A search goes on for as long as anyone scrolls; an album or playlist is fetched whole.
        let whole = view.page != "search";
        let id = if replace { self.nav.replace(view) } else { self.nav.open(view) };
        self.page_changed();
        let tx = self.tx.clone();
        #[cfg(feature = "desktop")]
        std::thread::spawn(move || {
            let page = load();
            let mut next = page.as_ref().ok().and_then(|p| p.more.clone()).filter(|_| whole);
            let _ = tx.send(Message::Page(id, page));
            while let Some(token) = next.take() {
                let page = music::more(&token, false);
                next = page.as_ref().ok().and_then(|p| p.more.clone()).filter(|t| *t != token);
                if tx.send(Message::More(id, page)).is_err() { break; }
            }
        });
        #[cfg(not(feature = "desktop"))]
        let _ = whole;
        #[cfg(not(feature = "desktop"))]
        {
            let _ = (load, tx);
            if let Some(view) = self.nav.find(id) { view.loading = false; }
            self.error = "The Rust website UI is ready. Account and download services require the Windows app until the web backend is deployed.".into();
        }
    }
    /// Shows a page that needs no loading; opening the page already shown does nothing.
    pub(crate) fn show_page(&mut self, page: &str) {
        if self.nav.view.page == page { return; }
        self.nav.open(nav::View::page(page));
        self.page_changed();
    }
    pub(crate) fn go_back(&mut self) { if self.nav.back() { self.page_changed(); } }
    pub(crate) fn go_forward(&mut self) { if self.nav.forward() { self.page_changed(); } }
    /// Keeps the search field and artwork colours in step with the page shown.
    pub(crate) fn page_changed(&mut self) {
        if self.nav.view.page == "search" { self.query = self.nav.view.query.clone(); }
        if let Some(track) = self.featured() { self.select_art(&track); }
    }
    /// The next part of the search shown, once its end is near.
    pub(crate) fn search_more(&mut self) {
        if self.nav.view.page != "search" || self.nav.view.loading_more || self.alone() { return; }
        #[cfg(feature = "desktop")]
        if let Some(token) = self.nav.view.more.clone() {
            self.nav.view.loading_more = true;
            let (tx, id) = (self.tx.clone(), self.nav.view.id);
            std::thread::spawn(move || { let _ = tx.send(Message::More(id, music::more(&token, true))); });
        }
    }
    /// Shows the account's playlists, saved albums or followed artists.
    pub(crate) fn open_library(&mut self, kind: Kind) {
        let again = self.nav.view.page == "library";
        // The page itself says what signing in brings.
        if !self.snapshot.connected && !self.library { self.show_page("library"); return; }
        self.load_view(nav::View { kind, ..nav::View::page("library") }, again, move || {
            #[cfg(feature = "desktop")] { if kind == Kind::Playlists { native::playlists() } else { music::library(kind) } }
            #[cfg(not(feature = "desktop"))] { let _ = kind; Err(String::new()) }
        });
    }
    /// Opens an album, playlist or artist (a track whose id starts "browse:").
    pub(crate) fn open_collection(&mut self, track: Track) {
        let id = track.id.trim_start_matches("browse:").to_owned();
        let view = nav::View { title: track.title.clone(), focus: Some(track), ..nav::View::page("collection") };
        self.load_view(view, false, move || {
            #[cfg(feature = "desktop")] { native::collection(&id) }
            #[cfg(not(feature = "desktop"))] { let _ = id; Err(String::new()) }
        });
    }
    fn login(&mut self) {
        if !google_sign_in_available() { self.error=GOOGLE_UNAVAILABLE.into(); return; }
        self.busy=true;
        #[cfg(feature="desktop")]{let tx=self.tx.clone();std::thread::spawn(move||{let _=tx.send(Message::Login(native::login()));});}
        #[cfg(not(feature="desktop"))]{self.busy=false;self.error="Use the Windows app to sign in.".into();}
    }
    /// Opens Google's sign-in page inside SkewPlay. Elsewhere (or if WebView2 is missing)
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
    /// The songs around the one picked, which become the queue: the page's own list, or the
    /// row of cards it is in.
    fn context(&self, picked: &Track) -> Vec<Track> {
        let mut list = self.listed(picked);
        // A history can hold both; Spotify's songs only play among themselves.
        list.retain(|t| t.is_spotify() == picked.is_spotify());
        list
    }
    fn listed(&self, picked: &Track) -> Vec<Track> {
        match self.nav.view.page.as_str() {
            // The row that the song is in; on the wall there are no rows.
            "home" if !self.has_wall() && self.home.iter().any(|s| s.tracks.iter().any(|t| t.id == picked.id)) => self.home.iter().find(|s| s.tracks.iter().any(|t| t.id == picked.id)).map(|s| s.tracks.iter().filter(|t| !t.is_collection()).cloned().collect()).unwrap_or_default(),
            "home" => self.home.iter().flat_map(|s| s.tracks.iter()).filter(|t| !t.is_collection()).cloned().collect(),
            "downloads" => self.snapshot.jobs.iter().filter(|j| j.playable()).map(|j| j.track.clone()).collect(),
            _ => {
                let has = |list: &[Track]| list.iter().any(|t| t.id == picked.id);
                let row = self.nav.view.shelves.iter().map(|s| s.tracks.as_slice()).find(|l| has(l)).filter(|_| !has(self.nav.view.songs()));
                row.unwrap_or(self.nav.view.songs()).iter().filter(|t| !t.is_collection()).cloned().collect()
            }
        }
    }
    /// Plays a song the person picked, with the list it was picked from as the queue. Picking
    /// the song that is already playing pauses or resumes it.
    pub(crate) fn play_selection(&mut self, track: Track) {
        if track.is_collection() { self.open_collection(track); return; }
        if !self.allowed(&track) { return self.refuse(&track); }
        #[cfg(feature = "desktop")] if self.asks_song(&track) { return; }
        let mut context = self.context(&track);
        context.retain(|t| self.allowed(t));
        let same = self.queue.play_from(context, &track);
        self.auto_started = false;
        self.failures = 0;
        #[cfg(feature = "desktop")]
        {
            let current = self.snapshot.current.as_ref().is_some_and(|t| t.id == track.id) && self.snapshot.pending.is_none();
            if current && !self.snapshot.finished {
                if same { native::toggle(); } else { native::set_playing(true); }
                native::warm(self.queue.upcoming());
                return;
            }
        }
        #[cfg(not(feature = "desktop"))]
        let _ = same;
        self.start(track);
    }
    /// Plays the queue's song at `index`, picked by the person.
    pub(crate) fn play_queued(&mut self, index: usize) {
        #[cfg(feature = "desktop")] if let Some(id) = self.queue.tracks.get(index).map(|t| t.id.clone()) { if self.asks(together::Ask::Queued(id)) { return; } }
        let Some(track) = self.queue.select(index) else { return };
        self.auto_started = false;
        self.failures = 0;
        self.start(track);
    }
    pub(crate) fn refuse(&mut self, track: &Track) { self.show_notice(&format!("“{}” is marked explicit, and Settings leaves those out", lyrics::clean(track).0), None); }
    /// Starts a song the queue already points at.
    pub(crate) fn start(&mut self, track: Track) {
        #[cfg(feature = "desktop")] let Some(track) = self.song_to_start(track) else { return };
        self.ours.owed = None;
        if !self.allowed(&track) { return self.refuse(&track); }
        if self.snapshot.current.is_none() { self.select_art(&track); }
        #[cfg(feature = "desktop")]
        {
            let spotify = track.is_spotify();
            if spotify { self.plan_spotify(); }
            native::play(track, None);
            // Its player tells what plays: from here on, that is this song.
            if spotify && self.preview_fixture.is_none() { self.snapshot = native::snapshot(); }
            native::warm(self.queue.upcoming());
        }
    }
    /// Tells Spotify's player what comes next, when that has changed.
    #[cfg(feature = "desktop")]
    fn plan_spotify(&mut self) {
        // Pausing after this song is the end of the queue, as far as the player knows.
        let last = self.sleep == Some(Sleep::EndOfSong);
        let again = self.queue.repeat == queue::Repeat::One && !last;
        // Spotify doesn't say whether the songs it goes on with are explicit.
        let similar = self.autoplay && !self.clean && self.queue.repeat == queue::Repeat::Off && !last;
        let songs = if last { self.queue.current().cloned().into_iter().collect() } else { self.queue.ahead() };
        let ids: Vec<_> = songs.iter().map(|t| t.id.as_str()).collect();
        let key = { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); (ids, again, similar).hash(&mut h); h.finish() };
        if key == self.spotify_plan { return; }
        self.spotify_plan = key;
        spotify::plan(songs, again, similar);
    }
    /// The queue goes along with Spotify's player, which moves from song to song by itself.
    #[cfg(feature = "desktop")]
    fn follow_spotify(&mut self) {
        if self.following() { return; }
        let s = &self.snapshot;
        if let Some(track) = s.current.clone().filter(|t| s.spotify && !s.preparing && s.pending.is_none() && t.id == s.audio.loaded_track) {
            if self.queue.current().is_some_and(|t| t.id != track.id) { self.auto_started = true; }
            if !self.queue.tracks.iter().all(Track::is_spotify) { self.queue.seed(vec![track.clone()], &track); }
            self.queue.follow(&track);
        }
        if self.queue.current().is_some_and(Track::is_spotify) { self.plan_spotify(); }
    }
    pub(crate) fn toggle_like(&mut self, track: Track) {
        let on = !self.liked.get(&track.id).copied().unwrap_or(false);
        self.liked.insert(track.id.clone(), on);
        self.show_notice(if on { "Added to your likes" } else { "Removed from your likes" }, None);
        #[cfg(feature = "desktop")]
        {
            let tx = self.tx.clone();
            std::thread::spawn(move || if let Err(e) = music::like(&track.id, on) {
                let _ = tx.send(Message::Liked(track.id, !on));
                let _ = tx.send(Message::AddedToPlaylist(Err(e)));
            });
        }
    }
    /// Looks up whether the account likes the song that has just started.
    fn check_liked(&mut self, track: &Track) {
        #[cfg(feature = "desktop")] let known = if track.is_spotify() { spotify::auth::signed_in() } else { self.library && downloadable(track) };
        #[cfg(not(feature = "desktop"))] let known = false;
        if !known || self.alone() || self.liked.contains_key(&track.id) { return; }
        #[cfg(feature = "desktop")]
        {
            let (tx, id) = (self.tx.clone(), track.id.clone());
            std::thread::spawn(move || if let Ok(on) = music::liked(&id) { let _ = tx.send(Message::Liked(id, on)); });
        }
    }
    /// Opens the window that adds songs to a playlist, or makes a new one.
    pub(crate) fn add_to_playlist(&mut self, songs: Vec<Track>) {
        #[cfg(feature = "desktop")] let spotify = songs.first().is_some_and(Track::is_spotify);
        self.picker = Some(PlaylistPicker { songs, ..Default::default() });
        #[cfg(feature = "desktop")]
        {
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                // Liked Music and the like fill themselves.
                let lists = if spotify { spotify::web::own_playlists() } else { native::playlists().map(|p| p.tracks.into_iter().filter(|t| t.id.starts_with("browse:VLPL")).collect()) };
                let _ = tx.send(Message::OwnPlaylists(lists));
            });
        }
    }
    /// Adds the picker's songs to `list`, or to a new playlist with the typed name.
    pub(crate) fn save_to_playlist(&mut self, list: Option<Track>) {
        let Some(picker) = &mut self.picker else { return };
        picker.busy = true;
        picker.error.clear();
        #[cfg(feature = "desktop")]
        {
            let songs: Vec<_> = picker.songs.iter().map(|t| t.id.clone()).collect();
            let name = picker.name.trim().to_owned();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let done = match list {
                    Some(list) => music::add_to_playlist(&list.id, &songs).map(|()| format!("Added to {}", list.title)),
                    None => music::create_playlist(&name, &songs).map(|_| format!("Created {name}")),
                };
                let _ = tx.send(Message::AddedToPlaylist(done));
            });
        }
        #[cfg(not(feature = "desktop"))]
        let _ = list;
    }
    /// Whether a song is saved on this computer, or on its way.
    pub(crate) fn saved(&self, id: &str) -> bool {
        self.snapshot.jobs.iter().any(|j| j.track.id == id && (j.playable() || ["queued", "downloading", "converting"].contains(&j.status.as_str())))
    }
    /// Downloads every song of the list shown that isn't saved yet.
    pub(crate) fn download_all(&mut self) {
        let songs: Vec<_> = self.nav.view.songs().iter().filter(|t| downloadable(t) && !self.saved(&t.id)).cloned().collect();
        #[cfg(feature = "desktop")]
        {
            let count = songs.into_iter().filter(|t| native::enqueue(t.clone()).is_ok()).count();
            self.snapshot = native::snapshot();
            self.show_notice(&if count == 1 { "1 song added to downloads".into() } else { format!("{count} songs added to downloads") }, Some(NoticeAction::Downloads));
        }
        #[cfg(not(feature = "desktop"))]
        let _ = songs;
    }
    fn download(&mut self, track: Track) {
        if self.saved(&track.id) { self.show_notice("Already in your downloads", Some(NoticeAction::Downloads)); return; }
        #[cfg(feature = "desktop")]
        match native::enqueue(track) {
            Ok(_) => self.show_notice("Added to downloads", Some(NoticeAction::Downloads)),
            Err(e) => self.error = e,
        }
        #[cfg(not(feature = "desktop"))]
        {
            let _ = track;
            self.error = "Downloads are available in the Windows app.".into();
        }
    }
    /// Lyrics as the person wants to see them.
    fn shown(&self, mut lyrics: lyrics::Lyrics) -> lyrics::Lyrics {
        if !self.native_lyrics { romanize::lyrics(&mut lyrics); }
        if self.censor { censor::lyrics(&mut lyrics); }
        singing::learn(&mut lyrics.lines);
        lyrics
    }
    pub(crate) fn set_censor(&mut self, on: bool) {
        self.censor = on;
        self.save_preferences();
        if let Some(lyrics) = lyrics::kept(&self.lyrics_key).filter(|_| self.lyrics.is_some()) { self.lyrics = Some(self.shown(lyrics)); } else if on { if let Some(l) = &mut self.lyrics { censor::lyrics(l); } }
    }
    /// Leaves out songs marked as explicit, or lets them back in.
    pub(crate) fn set_clean(&mut self, on: bool) {
        self.clean = on;
        self.save_preferences();
        if on {
            self.nav.retain(|t| !t.explicit);
            for shelf in &mut self.home { shelf.tracks.retain(|t| !t.explicit); }
            #[cfg(feature = "desktop")] if self.following() { return; }
            self.queue.retain(|t| !t.explicit);
            if self.snapshot.current.as_ref().is_some_and(|t| t.explicit) && self.snapshot.playing {
                #[cfg(feature = "desktop")] native::set_playing(false);
                if let Some(next) = self.queue.advance(false, false) { self.start(next); }
            }
        } else {
            // What was left out has to be asked for again.
            self.refresh_home();
            self.show_notice("Explicit songs are back. Open a list again to see them.", None);
        }
    }
    /// Whether a song may be shown and played.
    pub(crate) fn allowed(&self, track: &Track) -> bool { !(self.clean && track.explicit) }
    /// Shows the current song's lyrics: the saved copy, unless `again` asks to look them up anew.
    fn fetch_lyrics(&mut self, again: bool) {
        let Some(track) = self.snapshot.current.clone() else { return };
        self.lyrics_error.clear();
        self.lyrics_key = track.id.clone();
        self.lyrics = if again { None } else { lyrics::saved(&track.id).map(|l| self.shown(l)) };
        if self.lyrics.is_some() { self.lyrics_loading = false; self.prefetch_lyrics(); return; }
        // Lyrics found long ago do until there are newer ones.
        if !again { self.lyrics = lyrics::kept(&track.id).map(|l| self.shown(l)); }
        self.lyrics_loading = self.lyrics.is_none();
        let tx = self.tx.clone();
        let id = track.id.clone();
        let duration = if self.snapshot.duration > 0. { self.snapshot.duration } else { presentation::seconds(&track) };
        lyrics::fetch(track, duration, move |result| { let _ = tx.send(Message::Lyrics(id, result)); });
    }
    /// Has the current lyrics translated, once, when that is wanted and Now Playing shows them.
    fn translate_lyrics(&mut self) {
        #[cfg(feature = "desktop")]
        {
            if !self.translate || !self.full_player || self.alone() { return; }
            let Some(lyrics) = self.lyrics.as_ref().filter(|l| !l.instrumental && (l.synced || !l.plain.is_empty())) else { return };
            if lyrics.translation.as_ref().is_some_and(|t| t.to == self.translate_to) { return; }
            let wanted = (self.lyrics_key.clone(), self.translate_to.clone());
            if self.translating.as_ref() == Some(&wanted) { return; }
            self.translating = Some(wanted.clone());
            self.translate_error.clear();
            let (tx, (id, to)) = (self.tx.clone(), wanted);
            // The words as they are, not as they are shown: stars can't be translated.
            let whole = lyrics::kept(&id).filter(|l| l.shown_lines().len() == lyrics.shown_lines().len());
            let lines: Vec<String> = whole.as_ref().unwrap_or(lyrics).shown_lines().into_iter().map(str::to_owned).collect();
            std::thread::spawn(move || {
                let result = translate::translate(&lines.iter().map(String::as_str).collect::<Vec<_>>(), &to);
                let _ = tx.send(Message::Translated(id, to, result));
            });
        }
    }
    /// Has the current lyrics written in Latin letters, once, when that is wanted.
    fn romanize_lyrics(&mut self) {
        #[cfg(feature = "desktop")]
        {
            if self.native_lyrics || self.alone() { return; }
            let Some(lyrics) = self.lyrics.as_ref().filter(|l| !l.instrumental && l.roman.is_empty() && !self.lyrics_loading) else { return };
            let lines: Vec<String> = lyrics.shown_lines().into_iter().map(str::to_owned).collect();
            if self.romanizing == self.lyrics_key || !lines.iter().any(|l| romanize::needs(l)) { return; }
            self.romanizing = self.lyrics_key.clone();
            let (tx, id) = (self.tx.clone(), self.lyrics_key.clone());
            std::thread::spawn(move || { let _ = tx.send(Message::Romanized(id, romanize::lines(&lines))); });
        }
    }
    /// What stands under a line: what it means.
    pub(crate) fn under(&self, line: usize) -> Option<String> {
        self.translation().and_then(|t| t.line(line)).map(str::to_owned)
    }
    /// The translation to show under the lyrics.
    pub(crate) fn translation(&self) -> Option<&translate::Translation> {
        self.lyrics.as_ref()?.translation.as_ref().filter(|t| self.translate && t.to == self.translate_to)
    }
    /// What there is to say about the translation while it isn't on screen.
    pub(crate) fn translation_note(&self) -> Option<String> {
        if !self.translate || self.lyrics_loading || self.lyrics.as_ref().is_none_or(|l| l.instrumental || (!l.synced && l.plain.is_empty())) { return None; }
        let language = translate::name(&self.translate_to).unwrap_or_default();
        if let Some(t) = self.translation() { return t.nothing_new().then(|| format!("Already in {language}")); }
        if !self.translate_error.is_empty() { return Some(self.translate_error.clone()); }
        self.translating.is_some().then(|| "Translating…".to_owned())
    }
    /// Looks up the next song's lyrics once this song's are here.
    fn prefetch_lyrics(&mut self) {
        if self.alone() { return; }
        let Some(next) = self.queue.upcoming().into_iter().next() else { return };
        if self.last_prefetch == next.id || lyrics::saved(&next.id).is_some() { return; }
        self.last_prefetch = next.id.clone();
        let duration = presentation::seconds(&next);
        lyrics::fetch(next, duration, |_| ());
    }
    fn update_state(&mut self, ctx: &egui::Context) {
        if self.last_poll.elapsed() > std::time::Duration::from_millis(200) {
            #[cfg(feature = "desktop")]
            {
                if let Some(saver)=&mut self.saver {
                    let (shown,shift)=saver.snapshot(&native::data_dir().join("now.json"));
                    self.snapshot=shown;
                    self.saver_shift=shift;
                    if saver::desk().is_none() { saver::awake(self.snapshot.playing); }
                } else if self.preview_fixture.is_none(){
                    self.snapshot = native::snapshot();
                    self.follow_spotify();
                }
            }
            self.last_poll = std::time::Instant::now();
        }
        if self.snapshot.preparing || self.snapshot.waiting { self.loading_since.get_or_insert_with(std::time::Instant::now); } else { self.loading_since = None; }
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Message::Suggestions(generation, result) => self.suggestions.receive(generation, result),
                Message::Ours(news) => self.ours(news),
                #[cfg(feature = "desktop")]
                Message::Remote(ask) => self.remote_asks(ask),
                #[cfg(all(windows,feature="desktop"))]
                // Opened while it was still starting out of sight: then it stays.
                Message::Tray(tray::Event::Opened) => self.hide_first = false,
                #[cfg(all(windows,feature="desktop"))]
                Message::Tray(tray::Event::Quit) => self.quit(ctx),
                #[cfg(all(windows,feature="desktop"))]
                Message::Tray(tray::Event::News) => self.open_releases(),
                #[cfg(all(windows,feature="desktop"))]
                Message::Media(event) | Message::Tray(tray::Event::Media(event)) => match event {
                    desktop::Action::Next=>self.skip(1),desktop::Action::Previous=>self.skip(-1),
                    desktop::Action::Toggle=>{let on=!self.room_plays();if !self.asks(together::Ask::Play(on)){native::toggle()}},desktop::Action::Play=>self.set_playing(true),
                    desktop::Action::Pause=>self.set_playing(false),desktop::Action::Stop=>if !self.asks(together::Ask::Play(false)){native::stop()},
                    desktop::Action::Seek(position)=>self.seek(position),
                    desktop::Action::SeekBy(delta)=>self.seek(self.position()+delta),
                },
                #[cfg(all(windows,feature="desktop"))]
                Message::Anywhere(act) => self.anywhere(ctx, act),
                Message::Home(epoch, result, done) => {
                    // Messages from a superseded load (older epoch) are ignored.
                    if epoch == self.home_epoch {
                        if done { self.home_loading = false; }
                        match result {
                            Ok(feed) => {
                                self.home_guest = feed.guest;
                                self.home_profile=feed.profile;
                                self.set_service_home(feed.shelves);
                                if done {
                                    self.home_notice.clear();
                                    // Warm once, from the final feed only, and only a few
                                    // first-shelf tracks so Home requests are not crowded out.
                                    #[cfg(feature="desktop")]
                                    if !self.alone() && self.snapshot.current.is_none() {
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
                                music::Failure::SignedOut => { self.set_service_home(Vec::new()); self.home_profile.clear(); self.home_notice.clear(); self.home_error = e.message; }
                                music::Failure::Transient => self.home_notice = e.message,
                                music::Failure::Superseded => {}
                            },
                        }
                    }
                }
                Message::Page(id, result) => {
                    // Results go to the view that asked for them, even if it is only in the
                    // history now; a view that is gone ignores them.
                    let (shown, clean) = (self.nav.view.id == id, self.clean);
                    let Some(view) = self.nav.find(id) else { continue };
                    view.loading = false;
                    match result {
                        Ok(mut page) => {
                            if clean { page.tracks.retain(|t| !t.explicit); for s in &mut page.shelves { s.tracks.retain(|t| !t.explicit); } }
                            view.fill(page);
                            #[cfg(feature="desktop")]
                            if shown && !self.alone() && !self.snapshot.playing { native::warm(self.nav.view.songs().iter().take(6).cloned().collect()); }
                        }
                        Err(e) => if shown { self.error = e },
                    }
                }
                Message::More(id, result) => {
                    let (shown, clean) = (self.nav.view.id == id, self.clean);
                    let Some(view) = self.nav.find(id) else { continue };
                    view.loading_more = false;
                    match result {
                        Ok(mut page) => {
                            if clean { page.tracks.retain(|t| !t.explicit); }
                            let before = view.songs().to_vec();
                            view.append(page);
                            let added = view.songs()[before.len()..].to_vec();
                            self.queue.grow(&before, &added);
                        }
                        Err(e) => {
                            view.more = None;
                            if shown { self.error = format!("The rest of this list could not be loaded. {e}"); }
                        }
                    }
                }
                Message::Liked(id, on) => { self.liked.insert(id, on); }
                Message::OwnPlaylists(lists) => if let Some(picker) = &mut self.picker { picker.lists = Some(lists); },
                Message::AddedToPlaylist(Ok(done)) => {
                    self.picker = None;
                    self.show_notice(&done, None);
                    if self.nav.view.page == "library" { self.open_library(Kind::Playlists); }
                }
                Message::Edited(view, done) => self.edited(view, done),
                Message::Kept(view, keep, error) => {
                    self.notice.clear();
                    self.error = error;
                    if let Some(page) = self.nav.find(view) { page.keep = Some(keep); }
                }
                Message::AddedToPlaylist(Err(e)) => match &mut self.picker {
                    Some(picker) => { picker.busy = false; picker.error = e; }
                    None => self.error = e,
                },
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
                        self.nav.reset();
                        self.refresh_home();
                    }
                }
                #[cfg(feature = "desktop")]
                Message::SpotifySignedIn(result) => self.spotify_signed_in(result),
                Message::Lyrics(id, result) => {
                    if id == self.lyrics_key {
                        self.lyrics_loading = false;
                        match result {
                            Ok(lyrics) => {
                                // A shift set by hand made up for the old timing, not for a new one.
                                let moved = self.lyrics.as_ref().is_some_and(|old| old.revision < lyrics.revision && timing::compare(&lyrics.lines, &old.lines).is_none_or(|m| m.offset.abs() + m.spread > 0.2));
                                if moved && self.lyrics_offset != 0. { self.set_lyrics_offset(0.); }
                                self.lyrics = Some(self.shown(lyrics));
                            }
                            Err(e) => self.lyrics_error = e,
                        }
                        self.prefetch_lyrics();
                    }
                }
                #[cfg(feature = "desktop")]
                Message::Translated(id, to, result) => match result {
                    Ok(translation) => if id == self.lyrics_key {
                        // Lyrics looked up anew in the meantime can have other lines. The saved ones
                        // keep every word, also when some are starred out here.
                        if let Some(shown) = self.lyrics.clone().filter(|l| l.shown_lines().len() == translation.lines.len()) {
                            let whole = lyrics::kept(&id).filter(|l| l.shown_lines().len() == translation.lines.len()).unwrap_or(shown);
                            let whole = lyrics::Lyrics { translation: Some(translation), ..whole };
                            lyrics::store::save(&id, &whole);
                            self.lyrics = Some(self.shown(whole));
                        }
                        self.translating = None;
                    },
                    Err(e) => if self.translating.as_ref().is_some_and(|t| *t == (id, to)) { self.translate_error = e; },
                },
                #[cfg(feature = "desktop")]
                Message::Romanized(id, result) => if id == self.lyrics_key {
                    match result {
                        Ok(roman) => if let Some(shown) = self.lyrics.as_mut().filter(|l| l.shown_lines().len() == roman.len()) {
                            let whole = lyrics::kept(&id).filter(|l| l.shown_lines().len() == roman.len());
                            let kept = whole.is_some();
                            let whole = lyrics::Lyrics { roman, ..whole.unwrap_or_else(|| shown.clone()) };
                            if kept { lyrics::store::save(&id, &whole); }
                            self.lyrics = Some(self.shown(whole));
                            self.romanizing.clear();
                        },
                        // The words stay in their own letters.
                        Err(e) => trace::log("latin letters", e),
                    }
                },
                #[cfg(feature = "desktop")]
                Message::UpdateStopped(why) => self.error = why,
                Message::UpdateInstalling => {
                    self.quit(ctx);
                }
                #[cfg(feature = "desktop")]
                Message::MusicFolder(folder) => if let Some(folder) = folder { self.add_music_folder(&folder); }
                Message::Folder(folder) => {
                    #[cfg(feature = "desktop")]
                    if let Some(folder) = folder {
                        native::set_download_folder(Some(folder));
                        self.snapshot = native::snapshot();
                        let message = format!("Downloads will be saved to {}", self.snapshot.folder);
                        self.show_notice(&message, Some(NoticeAction::Downloads));
                    }
                    #[cfg(not(feature = "desktop"))]
                    let _ = folder;
                }
                Message::Picture(id, picture) => if id == self.living.wanted { self.living.show(picture); },
                Message::Art(id, art) => {
                    if let Some(art) = art.as_ref().filter(|_| id == self.art_key) {
                        self.target_accent = art.palette.primary;
                        self.target_secondary = art.palette.secondary;
            self.third = art.palette.third;
                    }
                    self.art.insert(id, art);
                }
            }
        }
        #[cfg(feature = "desktop")]
        if self.saver.is_some() { self.resting_state(ctx); return; }
        #[cfg(feature = "desktop")] self.listen_together(ctx);
        #[cfg(feature = "desktop")]
        if self.following() { self.ended_seen=self.snapshot.ended; self.failed_seen=self.snapshot.failed; }
        if self.snapshot.ended!=self.ended_seen {
            self.ended_seen=self.snapshot.ended;
            if self.sleep == Some(Sleep::EndOfSong) {
                // A crossfade asks for the next song early; this one still plays to its end.
                if self.snapshot.finished { self.sleep = None; }
            }
            else if let Some(track)=self.queue.advance(false,true){self.auto_started=true;self.start(track);}
            else { self.ours.owed = Some(std::time::Instant::now()); }
        }
        #[cfg(feature = "desktop")]
        self.keep_time(ctx);
        if let Some(Sleep::At(at)) = self.sleep {
            if std::time::Instant::now() >= at {
                self.sleep = None;
                #[cfg(feature = "desktop")] if self.following() { self.together_leave(false); }
                #[cfg(feature = "desktop")] if self.snapshot.playing { native::set_playing(false); self.snapshot.playing = false; }
                self.show_notice("Sleep timer: playback paused", None);
            }
        }
        self.save_session(false);
        if self.snapshot.failed!=self.failed_seen {
            self.failed_seen=self.snapshot.failed;
            self.song_failed();
        }
        #[cfg(all(windows,feature="desktop"))]
        if let Some(desktop)=&mut self.desktop {desktop.update(&self.snapshot);}
        #[cfg(all(windows,feature="desktop"))]
        { self.tell_lock_screen(); self.tell_overlay(); self.tell_hud(); }
        #[cfg(feature = "desktop")]
        self.tell_others();
        #[cfg(feature = "desktop")]
        self.count_listening();
        if self.snapshot.connected != self.home_connected {
            self.suggestions.clear_account();
            self.liked.clear();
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
            self.seeking = None;
            self.lyrics = None;
            self.lyrics_error.clear();
            self.lyrics_offset = self.lyrics_offsets.get(&id).copied().filter(|o| o.is_finite()).unwrap_or(0.);
            self.lyrics_manual_until=0.;
            self.lyrics_key.clear();
            self.translating = None;
            self.translate_error.clear();
            if let Some(track) = self.snapshot.current.clone() {
                self.select_art(&track);
                self.check_liked(&track);
            }
        }
        if self.snapshot.playing
            && !self.snapshot.preparing
            && self.snapshot.audio.loaded_track == id
            && !id.is_empty()
            && id != self.last_recorded
        {
            self.last_recorded = id.clone();
            self.failures = 0;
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
                self.recent.truncate(HISTORY);
                #[cfg(feature = "desktop")]
                if !trace::flag("--online-check")&&!trace::flag("--bridge-check"){native::save_history(&self.recent);}
            }
        }
        self.autoplay_ahead();
        self.follow_taste();
        if self.art_key.is_empty() {
            if let Some(track) = self.featured() {
                self.select_art(&track);
            }
        }
        // Fetched as each song starts, so they are there when Now Playing opens.
        if self.lyrics_key.is_empty() && self.snapshot.current.is_some() && (self.full_player || self.snapshot.audio.loaded_track == id) {
            self.fetch_lyrics(false);
        }
        self.translate_lyrics();
        self.romanize_lyrics();
        #[cfg(feature = "desktop")]
        {
            self.tell_services();
            self.tell_phones();
            self.tell_releases(ctx);
            self.transfer_news();
        }
        let easing = self.ease_colours(ctx);
        #[cfg(feature = "desktop")]
        self.follow_sound(ctx);
        // Nothing below shows, and the icon by the clock keeps the time (see `tray`).
        if self.hidden() { return; }
        self.update_backdrop(ctx);
        let pace = pace::Pace {
            animations: self.live,
            playing: self.snapshot.playing,
            focused: ctx.input(|i| i.focused),
            minimized: minimized(ctx),
            busy: easing || self.busy || self.nav.view.loading || self.home_loading || self.loading_since.is_some() || self.preview_path.is_some(),
        };
        if pace.drifts() { self.drift += ctx.input(|i| i.stable_dt).min(0.1); }
        ctx.request_repaint_after(pace.interval());
    }
    /// What a screen saver has to know: the song, its words and its colours.
    #[cfg(feature = "desktop")]
    fn resting_state(&mut self, ctx: &egui::Context) {
        let id = self.snapshot.current.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        if id != self.last_current {
            self.last_current = id;
            (self.lyrics, self.lyrics_loading) = (None, false);
            self.lyrics_key.clear();
            if let Some(track) = self.snapshot.current.clone() { self.select_art(&track); self.fetch_lyrics(false); }
        }
        // The player found better words, or how they sound, since.
        let when = lyrics::store::file(&self.lyrics_key).and_then(|f| std::fs::metadata(f).ok()?.modified().ok());
        if when.is_some() && self.saver.as_mut().is_some_and(|s| s.newer(when)) {
            if let Some(l) = lyrics::kept(&self.lyrics_key) { self.lyrics = Some(self.shown(l)); self.lyrics_loading = false; self.lyrics_error.clear(); }
        }
        self.lyrics_offset = self.saver_shift + self.sound_delay() as f64 / 1000. * self.snapshot.speed() as f64;
        let easing = self.ease_colours(ctx);
        self.update_backdrop(ctx);
        if self.live && self.snapshot.playing { self.drift += ctx.input(|i| i.stable_dt).min(0.1); }
        ctx.request_repaint_after(std::time::Duration::from_millis(if easing { 33 } else if self.snapshot.playing { 100 } else { 500 }));
    }
    /// Takes the window's colours a step towards the cover's. Returns whether they still change.
    fn ease_colours(&mut self, ctx: &egui::Context) -> bool {
        let blend = if self.live {
            1. - (-ctx.input(|i| i.stable_dt).min(0.1) / 0.75).exp()
        } else {
            1.
        };
        let far = |a: &[f32; 3], b: &[f32; 3]| (0..3).any(|i| (a[i] - b[i]).abs() > 0.004);
        let easing = self.live && (far(&self.accent, &self.target_accent) || far(&self.secondary, &self.target_secondary));
        for i in 0..3 {
            self.accent[i] += (self.target_accent[i] - self.accent[i]) * blend;
            self.secondary[i] += (self.target_secondary[i] - self.secondary[i]) * blend;
        }
        easing
    }
    /// What the glass shader needs to know of this moment.
    fn glass_frame(&self, ctx: &egui::Context, pass: glass::Pass) -> glass::Frame {
        let screen = ctx.content_rect();
        let pointer = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(screen.center());
        glass::Frame {
            size: [screen.width(), screen.height()],
            time: self.drift,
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
            pass,
            alpha: 1.,
            dim: ctx.animate_bool_with_time(egui::Id::new("mosaic-dim"), self.look == ui::look::Look::Mosaic, ctx.style().animation_time * 4.),
        }
    }
    fn glass_pass(&self, painter: &egui::Painter, screen: Rect, frame: glass::Frame) {
        painter.add(self.glass_shape(screen, frame));
    }
    fn glass_shape(&self, screen: Rect, frame: glass::Frame) -> egui::Shape {
        let Some(shader) = self.shader.clone() else { return egui::Shape::Noop };
        egui::Shape::Callback(egui::PaintCallback {
            rect: screen,
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
                shader.hold().paint(painter.gl(), &frame, info.pixels_per_point, info.screen_size_px.map(|v| v as i32));
            })),
        })
    }
    /// Paints the window's backdrop, and panes that are part of it (the rail).
    /// Glass: one shader pass draws a dark field of the cover's light with frosted, rim-lit
    /// panes; egui draws text and controls on top.
    /// Solid: a flat canvas with opaque, outlined panels (also the fallback without a GPU).
    fn background(&self, ctx: &egui::Context, screen: Rect, panes: &[(Rect, f32)]) {
        let painter = ctx.layer_painter(egui::LayerId::background());
        if self.glass && self.shader.is_some() {
            let mut frame = self.glass_frame(ctx, glass::Pass::Window);
            for (i, (rect, radius)) in panes.iter().filter(|(r, _)| r.width() > 1.).take(glass::PANES).enumerate() {
                frame.panes[i] = [rect.min.x - screen.min.x, rect.min.y - screen.min.y, rect.width(), rect.height()];
                frame.radii[i] = *radius;
            }
            self.glass_pass(&painter, screen, frame);
            // A faint outline keeps each pane's edge clear for low vision, over any backdrop.
            for (rect, radius) in panes.iter().filter(|(r, _)| r.width() > 1.) {
                painter.rect_stroke(*rect, *radius, egui::Stroke::new(1_f32, theme::color::GLASS_EDGE), egui::StrokeKind::Inside);
            }
            return;
        }
        painter.rect_filled(screen, 0., self.flat());
        for (rect, radius) in panes.iter().filter(|(r, _)| r.width() > 1.) {
            painter.rect_filled(*rect, *radius, theme::color::CHROME);
            painter.rect_stroke(*rect, *radius, egui::Stroke::new(1_f32, theme::color::STROKE_STRONG), egui::StrokeKind::Inside);
        }
    }
    /// The backdrop without glass.
    fn flat(&self) -> egui::Color32 { if self.full_player { theme::stage_from(self.accent) } else { theme::color::CANVAS } }
    /// A pane that floats over the page: what is under it shows through it, blurred.
    pub(crate) fn pane(&self, ui: &egui::Ui, rect: Rect, radius: f32) {
        let screen = ui.ctx().content_rect();
        // Its shadow falls outside of what its own area shows.
        let mut painter = ui.painter().clone();
        painter.set_clip_rect(rect.expand(40.));
        if self.glass && self.shader.is_some() {
            let mut frame = self.glass_frame(ui.ctx(), glass::Pass::Over);
            frame.panes[0] = [rect.min.x - screen.min.x, rect.min.y - screen.min.y, rect.width(), rect.height()];
            frame.radii[0] = radius;
            frame.alpha = ui.opacity();
            return self.glass_pass(&painter, screen, frame);
        }
        painter.add(egui::Shadow { offset: [0, 10], blur: 28, spread: 0, color: egui::Color32::from_black_alpha(120) }.as_shape(rect, radius));
        painter.rect_filled(rect, radius, theme::color::CHROME);
        painter.rect_stroke(rect, radius, egui::Stroke::new(1_f32, theme::color::STROKE_STRONG), egui::StrokeKind::Inside);
    }
    /// Turns what opened over the page this frame (menus, lists, dialogs, the queue) into panes of
    /// the same glass as the bars. Whatever drew itself as a raised surface is meant, so a new one
    /// needs nothing of its own. Runs last, when everything has its place.
    fn glaze(&self, ctx: &egui::Context) {
        if !self.glass || self.shader.is_none() { return; }
        const LEAST: f32 = 48.;
        let fill = theme::raised();
        let meant = |shape: &egui::Shape| -> Option<(Rect, f32, f32)> {
            let rect = match shape { egui::Shape::Vec(all) => match all.last()? { egui::Shape::Rect(r) => r, _ => return None }, egui::Shape::Rect(r) => r, _ => return None };
            if rect.rect.width() < LEAST || rect.rect.height() < LEAST || rect.stroke.is_empty() || rect.fill.a() == 0 { return None; }
            // While it fades in, its colour is a part of the whole one.
            let part = rect.fill.a() as f32 / 255.;
            let near = |a: u8, b: u8| (a as f32 - b as f32 * part).abs() <= 1.5;
            (near(rect.fill.r(), fill.r()) && near(rect.fill.g(), fill.g()) && near(rect.fill.b(), fill.b())).then(|| (rect.rect, rect.corner_radius.nw as f32, part))
        };
        let layers: Vec<egui::LayerId> = ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| matches!(l.order, egui::Order::Middle | egui::Order::Foreground)).collect());
        for layer in layers {
            let found: Vec<(usize, Rect, f32, f32)> = ctx.graphics(|g| g.get(layer).map(|l| l.all_entries().enumerate().filter_map(|(i, s)| meant(&s.shape).map(|(r, round, part)| (i, r, round, part))).collect())).unwrap_or_default();
            for (i, rect, round, part) in found {
                let screen = ctx.content_rect();
                let mut frame = self.glass_frame(ctx, glass::Pass::Over);
                frame.panes[0] = [rect.min.x - screen.min.x, rect.min.y - screen.min.y, rect.width(), rect.height()];
                frame.radii[0] = round;
                frame.alpha = part;
                let pane = self.glass_shape(screen, frame);
                // Smoked, as there is more to read on it than on a bar.
                let smoke = egui::Shape::rect_filled(rect.shrink(1.), round - 1., theme::color::SMOKE.gamma_multiply(part));
                ctx.graphics_mut(|g| if let Some(l) = g.get_mut(layer) { l.mutate_shape(egui::layers::ShapeIdx(i), |s| { s.clip_rect = rect.expand(40.); s.shape = egui::Shape::Vec(vec![pane, smoke]); }); });
            }
        }
    }
    /// Lets what scrolls to the window's edges melt into the backdrop: solid until `top.0` and
    /// gone at `top.1`, and gone at `bottom.0` and solid from `bottom.1`.
    pub(crate) fn melt(&self, painter: &egui::Painter, page: Rect, top: (f32, f32), bottom: (f32, f32)) {
        let screen = painter.ctx().content_rect();
        let strips = [Rect::from_min_max(page.min, Pos2::new(page.right(), top.1)), Rect::from_min_max(Pos2::new(page.left(), bottom.0), page.max)];
        if self.glass && self.shader.is_some() {
            let y = screen.top();
            let frame = self.glass_frame(painter.ctx(), glass::Pass::Melt([top.0 - y, top.1 - y, bottom.0 - y, bottom.1 - y]));
            for strip in strips.into_iter().filter(|s| s.height() > 1.) { self.glass_pass(&painter.with_clip_rect(strip), screen, frame.clone()); }
            return;
        }
        let (solid, clear) = (self.flat(), egui::Color32::TRANSPARENT);
        for (strip, from, to, a, b) in [(strips[0], top.0, top.1, solid, clear), (strips[1], bottom.0, bottom.1, clear, solid)] {
            if strip.height() <= 1. { continue; }
            if a == solid { painter.rect_filled(Rect::from_min_max(strip.min, Pos2::new(strip.right(), from)), 0., solid); } else { painter.rect_filled(Rect::from_min_max(Pos2::new(strip.left(), to), strip.max), 0., solid); }
            let mut mesh = egui::Mesh::default();
            for (y, c) in [(from, a), (to, b)] { mesh.colored_vertex(Pos2::new(strip.left(), y), c); mesh.colored_vertex(Pos2::new(strip.right(), y), c); }
            mesh.add_triangle(0, 1, 2); mesh.add_triangle(1, 2, 3);
            painter.add(egui::Shape::mesh(mesh));
        }
    }
    /// What floats over the page. `away` runs from 0 to 1 as it leaves in full screen.
    pub(crate) fn chrome(&mut self, ctx: &egui::Context, shell: &ui::shell::Shell, player: f32, away: f32) {
        use ui::look::Look;
        let step = ctx.style().animation_time;
        let screen = ctx.content_rect();
        // A change of design brings its own in from the edges.
        let arrived = { let id = egui::Id::new("look-arrived"); let time = ctx.input(|i| i.time);
            let at = match ctx.data(|d| d.get_temp::<(Look, f64)>(id)) { Some((l, at)) if l == self.look => at, old => { let at = if old.is_some() { time } else { time - 9. }; ctx.data_mut(|d| d.insert_temp(id, (self.look, at))); at } };
            let t = if step <= 0. { 1. } else { ((time - at) as f32 / (step * 6.)).clamp(0., 1.) };
            if t < 1. { ctx.request_repaint(); }
            1. - (1. - t).powi(4) };
        let out = (1. - arrived).max(away * away * (3. - 2. * away));
        let head = shell.head.translate(egui::Vec2::new(0., -90. * out));
        let dock = shell.dock.translate(egui::Vec2::new(0., 130. * out));
        let page = shell.page;
        // A dialog has the window to itself: the dock would show through its glass.
        let clear = 1. - ctx.animate_bool_with_time(egui::Id::new("dock-under-dialog"), ctx.memory(|m| m.top_modal_layer().is_some()), step * 0.7);
        buttons::bars(ctx, [if self.look == Look::Mosaic { head } else { egui::Rect::NOTHING }, dock]);
        match self.look {
            Look::Afterglow => {
                if !self.full_player {
                    // What scrolls melts into the backdrop before it meets the top row and the window's foot.
                    let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::new("melt"));
                    egui::Area::new(layer.id).order(layer.order).fixed_pos(page.min).interactable(false).constrain(false).show(ctx, |ui| {
                        ui.set_clip_rect(page);
                        self.melt(ui.painter(), page, (shell.head.bottom() - 4., shell.head.bottom() + 22.), (shell.dock.top() - 8., shell.dock.center().y));
                    });
                    ctx.move_to_top(layer);
                    self.afterglow_head(ctx, head);
                }
                self.afterglow_dock(ctx, dock, page, player, clear);
                self.foot = screen.bottom() - shell.dock.top();
            }
            Look::Mosaic => {
                self.mosaic_head(ctx, head, page);
                // Nothing in Now Playing may lie over the pill and take its clicks.
                if self.full_player { ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, egui::Id::new("head"))); }
                let needed = self.has_player() && if self.full_player { self.on_stage(ctx) } else { !(self.has_wall() && self.large_in_sight) };
                let shown = ctx.animate_bool_with_time(egui::Id::new("mosaic-player"), needed, step * 4.);
                let shown = 1. - (1. - shown).powi(3);
                // Its place in the large tile is given up as it comes here, so that there is never a second one.
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("dock-shown"), shown));
                if !self.full_player && !self.has_wall() && shown > 0.01 {
                    let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::new("melt"));
                    egui::Area::new(layer.id).order(layer.order).fixed_pos(page.min).interactable(false).constrain(false).show(ctx, |ui| {
                        ui.set_clip_rect(page);
                        let low = (1. - shown) * 90.;
                        self.melt(ui.painter(), page, (page.top(), page.top()), (shell.dock.top() - 8. + low, shell.dock.center().y + low));
                    });
                    ctx.move_to_top(layer);
                }
                self.mosaic_dock(ctx, dock, page, shown.min(clear));
                self.foot = if needed { screen.bottom() - shell.dock.top() } else { ui::shell::FLOAT_GAP };
            }
        }
        // They stay above the page, whichever was clicked last.
        for name in ["pill-back", "head", "full-tools", "dock"] { ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, egui::Id::new(name))); }
    }
    /// The playback position now.
    pub(crate) fn position(&self) -> f64 {
        if self.preview_fixture.is_some() { self.snapshot.position } else { self.snapshot.now() }
    }
    /// Keeps `now.json` in the data folder up to date, for other programs of the person's own (such
    /// as Skew) that show what plays and its lyrics. Written when something changes, not as the
    /// song goes on: the position is that of the moment `at`.
    #[cfg(feature = "desktop")]
    fn tell_others(&mut self) {
        if self.alone() { return; }
        let s = &self.snapshot;
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |t| t.as_secs_f64());
        let words = self.lyrics.as_ref().filter(|l| l.synced && !l.lines.is_empty()).and_then(|_| lyrics::store::file(&self.lyrics_key));
        let shift = self.lyrics_offset - self.sound_delay() as f64 / 1000. * s.speed() as f64;
        let key = format!("{:?} {} {} {:?} {shift} {}", s.current.as_ref().map(|t| &t.id), s.playing, s.speed(), words, s.duration);
        // Where the song would be if it had simply gone on.
        let (told, position, when) = &self.told_others;
        let expected = position + if s.playing { (at - when) * s.speed() as f64 } else { 0. };
        if *told == key && (self.position() - expected).abs() < 0.5 { return; }
        let now = serde_json::json!({
            "version": 1, "at": at, "playing": s.playing, "position": self.position(), "duration": s.duration, "speed": s.speed(),
            "id": s.current.as_ref().map(|t| &t.id), "image": s.current.as_ref().map(|t| &t.image), "title": s.current.as_ref().map(|t| lyrics::clean(t).0), "artist": s.current.as_ref().map(presentation::artist),
            // Seconds to add to the position to look a line up, and where the lines are.
            "lyricsOffset": shift, "lyrics": words,
        });
        self.told_others = (key, self.position(), at);
        let path = native::data_dir().join("now.json");
        let fresh = path.with_extension("json.new");
        if std::fs::write(&fresh, now.to_string()).is_ok() { let _ = std::fs::rename(&fresh, &path); }
    }
    /// Hands the lock screen the words of the song that plays, when they are new.
    #[cfg(all(windows, feature = "desktop"))]
    fn tell_lock_screen(&mut self) {
        let Some(screen) = &self.lock_screen else { return };
        let song = self.snapshot.current.as_ref().filter(|_| self.lock_lyrics && !self.lyrics_loading)
            .zip(self.lyrics.as_ref().filter(|l| l.synced && !l.instrumental && !l.lines.is_empty()));
        let offset = self.lyrics_offset - self.sound_delay() as f64 / 1000.;
        let told = song.map(|(t, l)| format!("{} {} {:?} {offset}", t.id, l.lines.len(), l.lines.first().map(|l| (l.time, &l.text)))).unwrap_or_default();
        if told == self.lock_told { return; }
        screen.sing(song.map(|(t, l)| lockscreen::Words { id: t.id.clone(), title: lyrics::clean(t).0, artist: presentation::artist(t), lines: l.lines.clone(), offset }));
        self.lock_told = told;
    }
    /// The colours of this song's lyrics.
    pub(crate) fn lyric_paints(&self) -> theme::Paints {
        // The other colour has to be another one, so covers of one colour get its neighbour.
        let second = if self.second_accent() == theme::accent_from(self.secondary) { self.secondary } else { let [r, g, b, _] = self.second_accent().to_array(); [r, g, b].map(|c| c as f32 / 255.) };
        theme::paints(self.accent, second)
    }
    /// The same for lines that are read one under the other.
    pub(crate) fn line_paints(&self) -> theme::Paints { self.lyric_paints().for_lines() }
    /// The colours for one part of a song: as strong as its feeling asks for, and its chorus leads
    /// with the cover's other colour.
    pub(crate) fn part_paints(&self, look: &vibe::Look, line: usize) -> theme::Paints {
        let second = if self.second_accent() == theme::accent_from(self.secondary) { self.secondary } else { let [r, g, b, _] = self.second_accent().to_array(); [r, g, b].map(|c| c as f32 / 255.) };
        let (a, b) = match look.part(line) { vibe::Part::Verse => (self.accent, second), vibe::Part::Chorus => (second, self.accent), vibe::Part::Bridge => (self.third.unwrap_or(second), self.accent) };
        theme::paints_for(a, b, look.vibe.colours())
    }
    /// The cover's other colour, as bright as the accent, and never the same.
    pub(crate) fn second_accent(&self) -> egui::Color32 {
        let first = theme::accent_from(self.accent);
        let second = theme::accent_from(self.secondary);
        let far = |a: egui::Color32, b: egui::Color32| (a.r().abs_diff(b.r()) as u32 + a.g().abs_diff(b.g()) as u32 + a.b().abs_diff(b.b()) as u32) > 110;
        if far(first, second) { return second; }
        // A cover of one colour gets its neighbour on the colour wheel.
        let mut next = egui::ecolor::Hsva::from(first);
        next.h = (next.h - 0.09).rem_euclid(1.);
        next.s = next.s.clamp(0.5, 0.75);
        next.into()
    }
    /// The place in the song that is heard now, by the lyrics' clock.
    pub(crate) fn lyrics_time(&self) -> f64 { self.position() + self.lyrics_offset - self.sound_delay() as f64 / 1000. * self.snapshot.speed() as f64 }
    /// Whether a click anywhere pauses the song: when the lyrics have the whole screen.
    pub(crate) fn tap_pauses(&self, ctx: &egui::Context) -> bool { self.full_player && Self::os_fullscreen(ctx) }
    /// Finds how hard the word that is being sung is stressed, once a frame.
    pub(crate) fn feel(&mut self, lines: &[lyrics::Line], active: Option<usize>, time: f64, dt: f32) {
        let now = active.filter(|_| self.live && self.snapshot.playing).and_then(|i| {
            let line = &lines[i];
            let singing = singing::Singing::of(line, lines.get(i + 1).map(|n| n.time));
            let since = (time - line.time) as f32;
            if since > singing.length + 0.15 { return None; }
            let reached = singing.reached(since) as usize;
            let words = ui::kinetic::words(&line.text);
            let which = words.iter().rposition(|w| w.0 <= reached)?;
            let guess = emphasis::line(&words, &singing)[which];
            let (from, word) = words[which].clone();
            // Its player shares no sound, so what plays there can't be heard.
            let heard = if self.snapshot.spotify { 0. } else { stress::heard(self.sound_delay() / 1000.) };
            // A held note is never quite still.
            let written = stress::written(&word, &line.text, singing.holding(from, since)) * (0.82 + 0.18 * (since * 33.).sin());
            // It stays on the vowel that is drawn out.
            let to = from + word.chars().count();
            let widths = singing.widths(&line.text, since, 1.);
            let wide = (from..to.min(widths.len())).max_by(|&a, &b| widths[a].total_cmp(&widths[b])).filter(|&n| widths[n] > 1.05);
            Some(stress::Voice { line: i, from, to, at: wide.map_or(singing.reached(since), |n| n as f32 + 0.5), force: {
                // What is heard counts most where a stress belongs, and a drum on a small word little.
                let sung = if self.snapshot.spotify { guess * 0.85 } else { (heard * (0.45 + 0.75 * guess)).max(guess * 0.55) };
                let share = if wide.is_some() { 1. } else { emphasis::share(&word, singing.reached(since) - from as f32) };
                (sung * share).max(written).min(1.)
            } })
        });
        self.stressed.step(now, dt);
    }
    /// Pauses or goes on with the song, for a click on its lyrics.
    pub(crate) fn tap(&mut self, now: f64) {
        self.tapped = Some((now, !self.snapshot.playing));
        self.snapshot.position = self.position();
        self.snapshot.position_at = Some(std::time::Instant::now());
        self.snapshot.playing = !self.snapshot.playing;
        #[cfg(feature = "desktop")] if !self.alone() && !{ let on = !self.room_plays(); self.asks(together::Ask::Play(on)) } { native::toggle(); }
    }
    /// A click on the screen at none of `taken`, which have uses of their own.
    pub(crate) fn tap_on(&mut self, ctx: &egui::Context, screen: egui::Rect, taken: &[egui::Rect]) {
        // Something open over the view is what the click was for, if only to close it.
        let over = self.over;
        // A click that began on something else, such as the button to full screen, isn't one on this.
        let (down, up) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released()));
        let began = self.tap_began || down;
        self.tap_began = began && !up;
        if up && !began { return; }
        self.over = egui::Popup::is_any_open(ctx) || ctx.memory(|m| m.top_modal_layer().is_some());
        if over || self.over || self.snapshot.current.is_none() { return; }
        let at = ctx.input(|i| i.pointer.primary_clicked().then(|| i.pointer.interact_pos()).flatten());
        let Some(at) = at.filter(|p| screen.contains(*p) && !taken.iter().any(|r| r.contains(*p))) else { return };
        // A notice or another layer over the lyrics keeps its own clicks.
        if ctx.layer_id_at(at).is_some_and(|l| l.order > egui::Order::Middle) { return; }
        self.tap(ctx.input(|i| i.time));
    }
    /// The sign that shows for a moment where the song was paused or went on.
    pub(crate) fn tap_sign(&self, ctx: &egui::Context, middle: egui::Pos2) {
        let Some((at, playing)) = self.tapped else { return };
        let t = ((ctx.input(|i| i.time) - at) / 0.65) as f32;
        if !(0. ..1.).contains(&t) { return; }
        let fade = 1. - t * t;
        let r = if self.live { 34. + 12. * (1. - (1. - t).powi(3)) } else { 40. };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("tap-sign")));
        painter.circle_filled(middle, r, egui::Color32::from_black_alpha((150. * fade) as u8));
        // The sign it was turns into the one it is.
        let change = icons::Change { playing, along: if self.live { (t * 1.7).min(1.) } else { 1. } };
        change.ring(&painter, middle, r, egui::Color32::WHITE.gamma_multiply(fade));
        change.paint(&painter, middle, r * 0.95, egui::Color32::from_white_alpha((235. * fade) as u8));
        ctx.request_repaint();
    }
    /// Goes to where the words timed at `time` are sung.
    pub(crate) fn seek_to_words(&mut self, time: f64) { self.seek(time - self.lyrics_offset); }
    /// How late the output in use sounds, in milliseconds.
    pub(crate) fn sound_delay(&self) -> f32 { self.sound_delays.get(&self.snapshot.audio.active).copied().filter(|d| d.is_finite()).unwrap_or(0.) }
    pub(crate) fn set_sound_delay(&mut self, delay: f32) {
        let output = self.snapshot.audio.active.clone();
        if delay > 0. { self.sound_delays.insert(output, delay); } else { self.sound_delays.remove(&output); }
        self.save_preferences();
    }
    /// Moves these lyrics against the song, and remembers that for the song.
    pub(crate) fn set_lyrics_offset(&mut self, offset: f64) {
        self.lyrics_offset = offset;
        if offset == 0. { self.lyrics_offsets.remove(&self.last_current); } else { self.lyrics_offsets.insert(self.last_current.clone(), offset); }
        self.save_preferences();
    }
    /// Moves the song. The player shows the new place at once; the sound follows.
    pub(crate) fn seek(&mut self, to: f64) {
        let to = if self.snapshot.duration > 0. { to.min(self.snapshot.duration) } else { to }.max(0.);
        #[cfg(feature = "desktop")] if self.asks(together::Ask::Seek(to)) { return; }
        (self.snapshot.position, self.snapshot.position_at) = (to, Some(std::time::Instant::now()));
        #[cfg(feature = "desktop")] native::seek(to);
    }
    /// Changes the speed songs play at, or whether they are brought to the same volume.
    pub(crate) fn reshape(&mut self, change: impl FnOnce(&mut audio::Shape)) {
        let speed = self.snapshot.audio.shape.speed;
        change(&mut self.snapshot.audio.shape);
        #[cfg(feature = "desktop")]
        if self.snapshot.audio.shape.speed != speed {
            if self.hosts_own("speed") { self.snapshot.audio.shape.speed = speed; }
            else if self.borrowed() { self.together.speed(Some((self.snapshot.audio.shape.speed, 1.))); }
        }
        #[cfg(feature = "desktop")] native::shape(self.snapshot.audio.shape);
    }
    /// The song's sound has been on its way for a noticeable time.
    pub(crate) fn loading(&self) -> bool {
        self.loading_since.is_some_and(|t| t.elapsed().as_millis() > 350 || self.preview_fixture.is_some())
    }
    pub(crate) fn save_preferences(&self) {
        #[cfg(feature = "desktop")]
        if !self.alone(){native::save_preferences(
            serde_json::json!({"window":self.place,"live":self.live,"look":self.look.key(),"lyricsStyle":self.lyrics_style.key(),"songLooks":true,"lyricsFace":self.lyrics_face.key(),"lockLyrics":self.lock_lyrics,"saverBefore":self.saver_before,"alarm":self.alarm,"alarmWith":self.alarm_with,"desktopLyrics":self.desktop_lyrics,"desktopPlace":self.desktop_place,"hotkeys":self.hotkeys_on,"songOverGames":self.hud_glance,"hotkeyKeys":self.hotkey_table.save(),"lyricsThread":self.lyrics_style==ui::kinetic::Style::Thread,"lyricsOffsets":self.lyrics_offsets,"deepLyrics":self.deep_lyrics,"glowLyrics":self.glow_lyrics,"livingCover":self.living_cover,"edgeLight":self.edge_light,"card":self.cards.save(),"visual":self.visual.save().0,"visualAuto":self.visual.save().1,"censorLyrics":self.censor,"hideExplicit":self.clean,"soundDelays":self.sound_delays,"translate":self.translate,"nativeLyrics":self.native_lyrics,"translateTo":self.translate_to,"glassStyle":if self.liquid {"liquid"} else {"frosted"},"fullscreenNowPlaying":self.fullscreen_now_playing,"autoUpdate":self.auto_update,"autoplay":self.autoplay,"radioMood":self.ours.mood.name(),"background":self.background,"backgroundTold":self.background_told,"discord":self.services.discord,"discordId":self.services.discord_id.trim()}),
        );}
    }
    /// Changes the window's design, and remembers it.
    pub(crate) fn set_look(&mut self, ctx: &egui::Context, look: ui::look::Look) {
        if look == self.look { return; }
        self.look = look;
        theme::install_fonts(ctx, look);
        self.save_preferences();
    }
    /// Closes for good, whatever closing the window does.
    pub(crate) fn quit(&mut self, ctx: &egui::Context) {
        self.quitting = true;
        self.save_preferences();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    /// The window is closed, and SkewPlay goes on by the clock.
    /// Whether this copy only shows something, as a picture of the app or the screen saver, and
    /// leaves the player's files and accounts alone.
    pub(crate) fn alone(&self) -> bool {
        #[cfg(feature = "desktop")] { self.preview_path.is_some() || self.saver.is_some() }
        #[cfg(not(feature = "desktop"))] { self.preview_path.is_some() }
    }
    pub(crate) fn hidden(&self) -> bool {
        #[cfg(all(windows, feature = "desktop"))] { self.tray.as_ref().is_some_and(|t| t.hidden()) }
        #[cfg(not(all(windows, feature = "desktop")))] { false }
    }
    /// Turns closing the window into hiding it, if that is wanted and there is a way back.
    #[cfg(all(windows, feature = "desktop"))]
    fn window_closing(&mut self, ctx: &egui::Context) {
        let Some(tray) = &self.tray else { return };
        tray.show_icon(self.background || self.hide_first);
        tray.update(&self.snapshot);
        // The window eframe insists on showing first is gone again before anyone sees it.
        if self.hide_first && ctx.cumulative_pass_nr() > 0 { self.hide_first = false; tray.hide(); }
        if !ctx.input(|i| i.viewport().close_requested()) || self.quitting || !self.background || !tray.there() { return; }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        tray.hide();
        if !std::mem::replace(&mut self.background_told, true) { tray.explain(); self.save_preferences(); }
        self.save_session(true);
    }
    /// A queued song could not be played: say so and go on to the next one. A song the person
    /// picked themselves stays put with its error, and three failures in a row stop the queue
    /// (then it is the connection, not the song).
    fn song_failed(&mut self) {
        self.failures += 1;
        if !self.auto_started || self.failures >= 3 { return; }
        let Some(failed) = self.queue.current().cloned() else { return };
        let Some(next) = self.queue.advance(false, false).filter(|t| t.id != failed.id) else { return };
        self.show_notice(&format!("Skipped “{}”: it couldn't be played", lyrics::clean(&failed).0), Some(NoticeAction::Queue));
        self.start(next);
    }
    /// Whether the window has another place now than the one that is remembered, and remembers it.
    fn window_moved(&mut self) -> bool {
        #[cfg(all(windows, feature = "desktop"))]
        if let Some(now) = self.hwnd.filter(|_| self.mini.is_none() && !self.place_again).and_then(window::now) {
            return self.place.replace(now) != Some(now);
        }
        false
    }
    /// Keeps the queue and the place in the song on disk, for the next time SkewPlay opens.
    fn save_session(&mut self, now: bool) {
        if self.alone() || (!now && self.saved_at.elapsed() < std::time::Duration::from_secs(5)) { return; }
        self.saved_at = std::time::Instant::now();
        if self.window_moved() { self.save_preferences(); }
        #[cfg(feature = "desktop")]
        {
            if trace::flag("--online-check") || trace::flag("--bridge-check") || self.borrowed() { return; }
            if self.snapshot.playing { native::coming(self.queue.upcoming().into_iter().next()); }
            let queue = self.queue.fingerprint();
            if queue != self.saved_queue {
                self.saved_queue = queue;
                native::save_queue(&self.queue);
            }
            let s = &self.snapshot;
            // A song that played to its end starts over next time.
            let position = if s.finished { 0. } else { s.position };
            let place = (s.current.as_ref().map(|t| t.id.clone()).unwrap_or_default(), position as i64);
            if place != self.saved_place {
                native::save_last_played(&native::LastPlayed { id: place.0.clone(), position, duration: s.duration });
                self.saved_place = place;
            }
        }
    }
    fn show_notice(&mut self,message:&str,action:Option<NoticeAction>){self.notice_action=action;self.notice=message.into();self.notice_since=std::time::Instant::now();}
    /// Now Playing shows the lyrics beside the song, so opening the lyrics opens it.
    fn open_lyrics(&mut self, ctx: &egui::Context) {
        self.open_full_player(ctx);
        if self.lyrics_key.is_empty() { self.fetch_lyrics(false); }
    }
    fn featured(&self) -> Option<Track> {
        if self.nav.view.page == "collection" {
            if let Some(track) = &self.nav.view.focus {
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
        let (key, image) = (self.art_key.clone(), self.art_image.clone());
        self.load_art(ctx, &key, &image);
        if let Some(track) = &track { self.load_art(ctx, &track.id, &track.image); }
        let ready = track.as_ref().and_then(|t| self.art.get(&t.id)?.as_ref().map(|a| a.smudge.clone()));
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
    /// Opens, places and closes the online player. Called after every overlay is laid out: the
    /// native player window would paint over any menu, dialog or panel that overlaps it, so it is
    /// parked while one does.
    #[cfg(all(windows,feature="desktop"))]
    fn online_player(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let hidden=self.hidden();
        if embedded::active() {
            self.online_idle=None;
            if self.online.is_none() && embedded::available() && !self.alone() {
                match embedded::Player::new(&*frame,ctx){Ok(player)=>self.online=Some(player),Err(e)=>embedded::unavailable(&e)}
            }
        } else if self.online.is_some() {
            // Close the page (and its WebView2 processes) once it has been unused for a while.
            let since=*self.online_idle.get_or_insert_with(std::time::Instant::now);
            if since.elapsed()>std::time::Duration::from_secs(30) { self.online=None; self.online_idle=None; }
            else { ctx.request_repaint_after(std::time::Duration::from_secs(5)); }
        }
        if let Some(player)=&mut self.online {
            // With the window hidden it goes on wherever it was, or out of view if it never was anywhere.
            let bounds=self.online_bounds.or(hidden.then(||Rect::from_min_size(Pos2::ZERO,Vec2::new(320.,180.))));
            let parked=hidden||bounds.is_some_and(|bounds|ui::overlays::overlay_covers(ctx,bounds));
            player.frame(bounds,parked,ctx.pixels_per_point());
            if parked!=self.online_parked { self.online_parked=parked; ctx.request_repaint(); }
        }
    }
    #[cfg(not(all(windows,feature="desktop")))]
    fn online_player(&mut self, _: &egui::Context, _: &mut eframe::Frame) {}
    /// Whether a web page (the online player or the sign-in page) is open; its place is updated
    /// while drawing.
    fn needs_native_views(&self) -> bool {
        #[cfg(all(windows, feature = "desktop"))] { self.online.is_some() || self.signin.is_some() || embedded::active() }
        #[cfg(not(all(windows, feature = "desktop")))] { false }
    }
    fn select_art(&mut self, track: &Track) {
        if self.art_key == track.id {
            return;
        }
        self.art_key = track.id.clone();
        self.art_image = track.image.clone();
        if let Some(Some(art)) = self.art.get(&track.id) {
            self.target_accent = art.palette.primary;
            self.target_secondary = art.palette.secondary;
            self.third = art.palette.third;
        }
    }
    /// Asks for a cover's colours and backdrop, once. The covers of the last few songs are kept.
    fn load_art(&mut self, ctx: &egui::Context, id: &str, image: &str) {
        if image.is_empty() || self.art.contains_key(id) { return; }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let tx = self.tx.clone();
            let key = id.to_owned();
            if cover_loader::art(ctx, id, image, move |art| { let _ = tx.send(Message::Art(key, art)); }) {
                if self.art.len() >= 24 {
                    let current = self.snapshot.current.as_ref().map(|t| t.id.clone());
                    let shown = self.art_key.clone();
                    self.art.retain(|k, _| *k == shown || Some(k) == current.as_ref());
                }
                self.art.insert(id.to_owned(), None);
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
    }
    /// Fetches a song's large cover for what is drawn behind its lyrics, once.
    pub(crate) fn want_picture(&mut self, ctx: &egui::Context, track: &Track) {
        #[cfg(not(target_arch = "wasm32"))]
        if !track.image.is_empty() && self.living.wanted != track.id {
            let (tx, id) = (self.tx.clone(), track.id.clone());
            if cover_loader::picture(ctx, &track.id, &Self::cover_url(track, 768.), move |picture| { let _ = tx.send(Message::Picture(id, picture)); }) { self.living.wanted = track.id.clone(); }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (ctx, track);
    }
    /// The cover opens to the whole window behind the lyrics and moves with the song, and light
    /// runs around the window's edge. `soft` leaves only its colours of it.
    pub(crate) fn living_cover(&mut self, ctx: &egui::Context, screen: Rect, blur: living::Blur) {
        let Some(shader) = self.living_shader.clone().filter(|_| self.living_cover || self.edge_light) else { return };
        if let Some(track) = self.snapshot.current.clone().filter(|_| self.living_cover) { self.want_picture(ctx, &track); }
        let playing = self.snapshot.playing;
        let beat = if self.snapshot.spotify { 0. } else { stress::beat(self.sound_delay() / 1000.) };
        self.living.step(ctx.input(|i| i.stable_dt).min(0.1), ctx.cumulative_pass_nr(), playing, beat, self.edge_light, blur, self.live);
        let frame = self.living.frame([screen.width(), screen.height()], self.accent, self.secondary, self.living_cover, 1.);
        ctx.layer_painter(egui::LayerId::background()).add(egui::PaintCallback {
            rect: screen,
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| shader.hold().paint(painter.gl(), &frame, info.screen_size_px.map(|v| v as i32)))),
        });
        if self.live && self.living.moves(playing) { ctx.request_repaint(); }
    }
    /// Where a song's cover is, large enough to be shown `edge` points wide.
    fn cover_url(track: &Track, edge: f32) -> String {
        let mut url = track.image.clone();
        if edge > 120.
            && url::Url::parse(&url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.ends_with(".googleusercontent.com")))
                .unwrap_or(false)
        {
            if let Some((base, suffix)) = url.rsplit_once('=') {
                if suffix.starts_with('w') || suffix.starts_with('s') {
                    let edge=if edge>320.{768}else if edge>200.{512}else{384};
                    url = format!("{base}=w{edge}-h{edge}-l90-rj");
                }
            }
        }
        url
    }
    fn cover(track: &Track, size: Vec2) -> egui::Image<'static> {
        let url = Self::cover_url(track, size.max_elem());
        #[cfg(not(target_arch = "wasm32"))]
        if !url.is_empty() { cover_loader::mark_used(&url); }
        #[cfg(not(target_arch = "wasm32"))]
        let image = if url.is_empty() { egui::Image::new(cover_loader::no_cover()) } else { egui::Image::new(url) };
        #[cfg(target_arch = "wasm32")]
        let image = egui::Image::new(url);
        image
            .show_loading_spinner(false)
            .maintain_aspect_ratio(false)
            .fit_to_exact_size(size)
    }
    fn skip(&mut self, delta: i32) {
        #[cfg(feature = "desktop")]
        if self.following() {
            let now = self.queue.current().map(|t| t.id.clone()).unwrap_or_default();
            self.asks(if delta < 0 { together::Ask::Previous } else { together::Ask::Next(now) });
            return;
        }
        if delta<0 && self.snapshot.position>3. {self.seek(0.);return;}
        if let Some(track)=self.queue.advance(delta<0,false){self.auto_started=true;self.failures=0;self.start(track);}
    }
    fn queue_add(&mut self,track:Track,next:bool){
        if track.id.starts_with("browse:"){self.error="Open the collection to queue individual songs.".into();return;}
        #[cfg(feature="desktop")]
        if self.asks(together::Ask::Add(vec![track.clone()],next)){return;}
        #[cfg(feature="desktop")]
        if self.queue_refuses(&track){self.show_notice("Spotify's songs and other music can't share a queue. Play this one to start a new queue.",None);return;}
        if self.queue.tracks.is_empty(){if let Some(current)=self.snapshot.current.clone(){self.queue.seed(vec![current.clone()],&current);}}
        self.queue.add(track,next);self.show_notice(if next{"Added to play next"}else{"Added to queue"},Some(NoticeAction::Queue));
        #[cfg(feature="desktop")] if !self.alone(){native::warm(self.queue.upcoming());}
    }
}
impl eframe::App for SkewPlay {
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
            if let Some(home)=fixture.get("home"){self.home=serde_json::from_value(home.clone()).unwrap_or_default();self.home_profile=fixture["home_profile"].as_str().unwrap_or("").into();self.home_loading=fixture["home_loading"].as_bool().unwrap_or(false);self.home_guest=fixture["home_guest"].as_bool().unwrap_or(false);self.home_connected=fixture["snapshot"]["connected"].as_bool().unwrap_or(false);}
            if let Some(tracks)=fixture.get("tracks"){self.nav.view.set_tracks(serde_json::from_value(tracks.clone()).unwrap_or_default());}
            if let Some(query)=fixture["query"].as_str(){self.query=query.into();self.nav.view.query=query.into();}
            if let Some(title)=fixture["collection_title"].as_str(){self.nav.view.title=title.into();}
            if let Some(shelves)=fixture.get("shelves"){self.nav.view.shelves=serde_json::from_value(shelves.clone()).unwrap_or_default();}
            if let Some(focus)=fixture.get("focus"){self.nav.view.focus=serde_json::from_value(focus.clone()).ok();}
            if let Some(subtitle)=fixture["subtitle"].as_str(){self.nav.view.subtitle=subtitle.into();}
            if fixture["all_songs"].is_string(){self.nav.view.all_songs=Some(String::new());}
            if let Some(kind)=fixture["kind"].as_u64(){self.nav.view.kind=Kind::ALL[kind as usize%4];}
            if let Some(recent)=fixture.get("recent"){self.recent=serde_json::from_value(recent.clone()).unwrap_or_default();}
            if let Ok(snapshot)=serde_json::from_value::<Snapshot>(fixture["snapshot"].clone()){self.snapshot=snapshot;}
            if let Some(page)=fixture["page"].as_str(){self.nav.view.page=page.into();}
            if let Some(track)=self.snapshot.current.clone(){
                self.last_current=track.id.clone();self.lyrics_key=track.id.clone();self.select_art(&track);
                if self.queue.tracks.is_empty(){let tracks=serde_json::from_value(fixture["queue"].clone()).unwrap_or_else(|_|vec![track.clone()]);self.queue.seed(tracks,&track);}
            }
            self.lyrics=serde_json::from_value(fixture["lyrics"].clone()).ok();
            if fixture["native"].as_bool()==Some(true){self.native_lyrics=true;}
            if let Some(to)=self.lyrics.as_ref().and_then(|l|l.translation.as_ref()).map(|t|t.to.clone()){self.translate=true;self.translate_to=to;}
            if !self.native_lyrics{if let Some(l)=&mut self.lyrics{romanize::lyrics(l);}}
            self.library=fixture["library"].as_bool().unwrap_or(false);
            if fixture["own"].as_bool()==Some(true){self.nav.view.own=true;for (i,t) in self.nav.view.tracks.iter_mut().enumerate(){t.entry=i.to_string();}}
            if let Some(on)=fixture["keep"].as_bool(){self.nav.view.keep=Some(Keep{id:self.nav.view.focus.as_ref().map(|f|f.id.trim_start_matches("browse:").to_owned()).unwrap_or_default(),on});}
            if fixture["ask"].as_str()==Some("rename")&&self.ask.is_none(){self.ask=Some(ui::library::Ask::Rename{id:String::new(),name:self.nav.view.title.clone()});}
            #[cfg(feature="desktop")]
            if let Some(wish)=fixture["headphones"].as_str().filter(|_|!self.preview_requested){
                self.headphones.follow(&self.snapshot.audio.active);
                if let Some(q)=wish.strip_prefix("ask:"){if self.headphones.picker.is_none(){self.headphones.ask();if let Some(p)=&mut self.headphones.picker{p.question=q.into();}}}
                else if self.headphones.choice().is_none(){self.headphones.choose(presets::find(wish,1).0.first().copied());}
            }
            #[cfg(feature="desktop")]
            if fixture["lights"].as_bool()==Some(true){self.lights.settings.on=true;self.lights.settings.wled=vec!["192.168.1.30".into()];}
            if let Some(words)=fixture["find_setting"].as_str(){ctx.data_mut(|d|d.insert_temp(egui::Id::new("settings-asked"),words.to_owned()));}
            if let Some(on)=fixture["practice"].as_bool(){self.practice=on;}
            #[cfg(feature="desktop")]
            if let Ok(r)=serde_json::from_value::<update::Release>(fixture["update"].clone()){update::set(match fixture["update_at"].as_f64(){Some(p) if p<0.=>update::State::Stopped(r,"Download failed".into()),Some(p)=>update::State::Downloading(r,p as f32),None=>update::State::Available(r)});}
            #[cfg(feature="desktop")]
            if fixture["tap"].as_bool()==Some(true)&&self.tap.is_none(){self.start_tapping();}
            #[cfg(feature="desktop")]
            if let Some(key)=fixture["visual"].as_str(){self.preview_visual(key);}
            if let Some(style)=fixture["style"].as_str().and_then(ui::kinetic::Style::from_key){self.lyrics_style=style;}
            // Halfway from one lyrics style to another: the one before, and the seconds since.
            if let Some((from,ago))=fixture["style_from"].as_str().and_then(ui::kinetic::Style::from_key).zip(fixture["style_ago"].as_f64()){let now=(self.lyrics_style,from,ctx.input(|i|i.time)-ago);ctx.data_mut(|d|d.insert_temp(egui::Id::new("lyrics-style-shown"),now));}
            if let Some(on)=fixture["timers"].as_bool(){self.timers=on;}
            #[cfg(feature="desktop")]
            self.together_fixture(&fixture["together"],ctx);
            if let Some(liked)=fixture["liked"].as_str(){self.liked.insert(liked.into(),true);}
            if self.picker.is_none()&&fixture["picker"].is_array(){self.picker=Some(PlaylistPicker{songs:self.snapshot.current.iter().cloned().collect(),lists:serde_json::from_value(fixture["picker"].clone()).ok().map(Ok),..Default::default()});}
            if let Some(notice)=fixture["notice"].as_str(){self.show_notice(notice,Some(NoticeAction::Queue));}
            self.preview_ours(&fixture);
        }
        self.update_state(ctx);
        #[cfg(all(windows, feature = "desktop"))]
        self.window_closing(ctx);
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
        #[cfg(feature = "desktop")]
        if self.saver.is_some() { self.resting_view(ctx); return; }
        if self.hidden() {
            self.online_player(ctx, frame);
            return;
        }
        // A window that nobody can see needn't keep the graphics card busy.
        #[cfg(all(windows, feature = "desktop"))]
        if let Some(hwnd) = self.hwnd.filter(|_| !self.alone() && !self.stats.saves() && !minimized(ctx)) { window::rest_unseen(hwnd); }
        // Back from the taskbar by another way than its own button, winit would go on taking the
        // window for minimized, and full screen would keep the title bar.
        let small = minimized(ctx);
        if std::mem::replace(&mut self.was_minimized, small) && !small { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false)); }
        #[cfg(all(windows, feature = "desktop"))]
        if self.mini.is_none() && std::mem::take(&mut self.place_again) { if let Some(hwnd) = self.hwnd { window::put(hwnd, self.place, true); } }
        // Minimized, only the state above is kept up to date; there is nothing to draw.
        if minimized(ctx) && !self.needs_native_views() { return; }
        if ctx.style().animation_time!=if self.live{theme::MOTION}else{0.}{ctx.style_mut(|s|theme::set_motion(s,self.live));}
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            self.search_focus=true;
            if self.full_player{self.close_full_player(ctx);}
        }
        // Esc leaves full screen first, then Now Playing. Full screen is only ever entered on
        // request: F11, the Full screen button, or the setting that opens Now Playing in it.
        #[cfg(feature = "desktop")]
        let asked = self.practice || self.timers || self.together.open || self.tap.is_some() || self.cards.covers_window() || self.smart.editing() || self.songedit.is_some();
        #[cfg(not(feature = "desktop"))]
        let asked = false;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !asked {
            if self.mini.is_some() { self.toggle_mini(ctx); }
            else if Self::os_fullscreen(ctx) { ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false)); }
            else if self.full_player { self.close_full_player(ctx); }
        }
        if self.mini.is_none() && ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            let fullscreen = !Self::os_fullscreen(ctx);
            if fullscreen && !self.full_player { self.full_player = true; }
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(fullscreen));
        }
        #[cfg(feature = "desktop")]
        let busy = self.stats.covers_window() || self.cards.covers_window();
        #[cfg(not(feature = "desktop"))]
        let busy = false;
        if !busy { self.shortcuts(ctx); }
        let screen = ctx.content_rect();
        self.online_bounds=None;
        theme::set_accent(ctx, self.accent);
        theme::set_glass(ctx, self.glass && self.shader.is_some());
        #[cfg(all(windows,feature="desktop"))]
        let embedded_active=embedded::active();
        #[cfg(not(all(windows,feature="desktop")))]
        let embedded_active=false;
        let step = ctx.style().animation_time;
        // The player joins the dock when there is something to play.
        let player = { let t = ctx.animate_bool_with_time(egui::Id::new("dock-player"), self.has_player(), step * 5.); 1. - (1. - t).powi(3) };
        // The rail holds the online player's video, which has to stay in sight while it plays.
        let shell = ui::shell::shell_layout(screen, self.look, embedded_active && !self.full_player, player);
        if self.mini.is_some() {
            self.mini_view(ctx, screen);
        } else if self.full_player {
            self.full_player_view(ctx, screen, shell);
        } else {
            self.background(ctx, screen, &[(shell.rail, theme::radius::XXL)]);
            self.main_panel(ctx, &shell);
            self.chrome(ctx, &shell, player, 0.);
            if shell.rail.width() > 1. { self.now_panel(ctx, shell.rail); }
        }
        ctx.animate_bool_with_time(egui::Id::new("now-open"), self.full_player, if self.full_player { step * 5. } else { 0. });
        if self.mini.is_none() {
            self.queue_panel(ctx, &shell);
            self.notice_toast(ctx);
            self.connect_dialog(ctx);
            self.playlist_dialog(ctx);
            self.ask_dialog(ctx);
            #[cfg(feature = "desktop")]
            { self.transfer_dialog(ctx); self.smart_dialog(ctx); self.song_dialog(ctx); }
        }
        #[cfg(feature = "desktop")]
        { self.stats_frame(ctx, frame); self.cards_frame(ctx, frame); }
        #[cfg(feature = "desktop")]
        { if !self.full_player { self.visual_rest(); } self.visual_free(frame); }
        if self.audio_settings && self.mini.is_none() {
            self.audio_panel(ctx);
        }
        #[cfg(feature = "desktop")]
        { self.practice_dialog(ctx); self.timer_dialog(ctx); self.together_dialog(ctx); self.tap_dialog(ctx); }
        #[cfg(feature = "desktop")]
        self.headphone_dialog(ctx);
        #[cfg(all(windows,feature="desktop"))]
        self.sign_in_frame(ctx, frame);
        #[cfg(not(all(windows,feature="desktop")))]
        { let _ = frame; self.signin_request = None; }
        if !self.intro_finished {
            let start = *self.intro_started.get_or_insert_with(std::time::Instant::now);
            // Previews can freeze the reveal at a moment: --preview-intro <seconds>.
            let at = self.intro_freeze.unwrap_or_else(|| start.elapsed().as_secs_f32());
            self.intro_finished = !brand::intro(ctx, &self.logo, at, self.live);
        }
        self.glaze(ctx);
        self.online_player(ctx, frame);
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.wheel.glide(raw, self.live) { ctx.request_repaint(); }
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
        self.window_moved();
        #[cfg(feature = "desktop")]
        self.save_preferences();
        self.save_session(true);
        #[cfg(feature = "desktop")]
        {
            self.together_close(); self.keep_listening(); spotify::quit(); self.lights.end();
            // Nothing plays any more, for the screen saver and others that look.
            if !self.alone() { self.snapshot.current = None; self.snapshot.playing = false; self.tell_others(); }
        }
        #[cfg(all(windows,feature="desktop"))]
        if let Some(tray)=&self.tray{tray.remove();}
        if let (Some(shader), Some(gl)) = (&self.shader, gl) {
            shader.hold().destroy(gl);
        }
        if let (Some(shader), Some(gl)) = (&self.living_shader, gl) { shader.hold().destroy(gl); }
        #[cfg(feature = "desktop")]
        if let Some(gl) = gl { self.visual.destroy(gl); self.cards.destroy(gl); }
    }
}
fn music_session_input(ui:&mut egui::Ui,text:&mut String,focus:&mut bool)->egui::Response{
    let response=ui.add(egui::TextEdit::multiline(text).id(egui::Id::new("music-session-input")).password(true).desired_rows(4).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(12,10)).hint_text("Paste the copied Music request here (hidden)"));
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
                SkewPlay::region(ctx,"main",Rect::from_min_size(Pos2::new(250.,78.),Vec2::new(700.,620.)),egui::Margin::same(24),|ui|{ui.button("Home content").clicked();});
                egui::Window::new("Connect your music library").order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{music_session_input(ui,&mut text,&mut focus);});
            });
        }
        assert_eq!(text,"connection-probe");
    }
}
fn main_scroll<R>(ui:&mut egui::Ui,rect:Rect,page:&str,content:impl FnOnce(&mut egui::Ui)->R)->egui::scroll_area::ScrollAreaOutput<R>{
    egui::ScrollArea::vertical()
        .id_salt(("main_content",page))
        .max_height((rect.bottom()-ui.cursor().top()).max(1.))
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
                SkewPlay::region(ctx,"main",main,egui::Margin::same(24),|ui|{
                    let out=main_scroll(ui,main,"home",|ui|{
                        let y=ui.cursor().top();
                        for _ in 0..12{ui.allocate_exact_size(Vec2::new(600.,180.),egui::Sense::hover());}
                        y
                    });
                    assert!(main.shrink(23.).contains_rect(out.inner_rect));
                    assert!(out.content_size.y>out.inner_rect.height());
                    if frame==2{first=out.inner;}if frame==7{last=out.inner;offset=out.state.offset.y;}
                });
                SkewPlay::region(ctx,"toolbar",Rect::from_min_size(Pos2::new(266.,10.),Vec2::new(668.,54.)),egui::Margin::same(8),|ui|{ui.label("Search");});
            });
        }
        assert!(offset>100.,"wheel did not move Home: {offset}");
        assert!(last<first-100.,"Home content stayed stationary");
    }
}
/// Whether a song can be saved: one from YouTube, not a file found on this computer.
pub(crate) fn downloadable(track: &Track) -> bool {
    #[cfg(feature = "desktop")] { native::valid_id(&track.id) }
    #[cfg(not(feature = "desktop"))] { let _ = track; false }
}
fn minimized(ctx: &egui::Context) -> bool { ctx.input(|i| i.viewport().minimized == Some(true)) }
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
