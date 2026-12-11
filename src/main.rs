#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod audio;
mod brand;
mod buttons;
mod glass;
mod icons;
mod lyrics;
mod model;
mod music;
#[cfg(feature = "desktop")]
mod native;
#[cfg(feature="desktop")]
mod stream_audio;
#[cfg(feature="desktop")]
mod player_api;
mod trace;
mod palette;
mod presentation;
mod queue;
mod suggestions;
#[cfg(all(windows,feature="desktop"))]
mod desktop;
#[cfg(all(windows,feature="desktop"))]
mod embedded;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, RichText, Vec2};
use model::*;
use std::sync::{mpsc, Arc, Mutex};
const GREEN: Color32 = Color32::from_rgb(255, 78, 122);
const MUTED: Color32 = Color32::from_rgb(164, 166, 174);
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
            .with_min_inner_size([1040., 700.]),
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
    Suggestions(u64,Result<Vec<String>,String>),
    #[cfg(all(windows,feature="desktop"))]
    Media(desktop::Action),
}
struct Nigtube {
    queue: queue::Queue,
    queue_open: bool,
    queue_drag: Option<usize>,
    ended_seen: u64,
    lyrics_manual_until: f64,
    #[cfg(all(windows,feature="desktop"))]
    desktop: Option<desktop::Integration>,
    suggestions: suggestions::Suggestions,
    #[cfg(all(windows,feature="desktop"))]
    online: Option<embedded::Player>,
    search_focus: bool,
    collection_title: String,
    preview_path: Option<std::path::PathBuf>,
    preview_requested: bool,
    preview_fixture: Option<serde_json::Value>,
    online_bounds: Option<Rect>,
    full_player: bool,
    full_lyrics: bool,
    logo: egui::TextureHandle,
    intro_started: Option<std::time::Instant>,
    intro_finished: bool,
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
    shader: Option<Arc<Mutex<glass::Glass>>>,
    shader_error: String,
    live: bool,
    strength: f32,
    motion: f32,
    accent: [f32; 3],
    target_accent: [f32; 3],
    secondary: [f32; 3],
    target_secondary: [f32; 3],
    art_key: String,
    palette_cache: std::collections::HashMap<String, palette::Palette>,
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
    settings: bool,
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
}
fn player_layout(bounds: Rect) -> [Rect; 3] {
    let side=(bounds.width()*0.25).clamp(238.,310.);
    let right_width=292.;
    let center_width=(bounds.width()-2.*side.max(right_width)-32.).min(620.);
    let middle=Rect::from_center_size(bounds.center(),Vec2::new(center_width,bounds.height()));
    [Rect::from_min_max(bounds.min,Pos2::new(bounds.left()+side,bounds.bottom())),middle,
     Rect::from_min_max(Pos2::new(bounds.right()-right_width,bounds.top()),bounds.max)]
}
#[cfg(test)]
mod player_layout_tests {
    use super::*;
    #[test]
    fn transport_stays_centered_without_overlapping_song_or_actions() {
        for width in [980., 1081., 1400., 1860., 2500.] {
            let bounds=Rect::from_min_size(Pos2::new(30.,800.),Vec2::new(width,80.));
            let [song,transport,actions]=player_layout(bounds);
            assert!((transport.center().x-bounds.center().x).abs()<0.1);
            assert!(song.right()+15.<=transport.left());
            assert!(transport.right()+15.<=actions.left());
            assert!(actions.width()>=238.);
            assert!(transport.width()>=320.);
            assert!(bounds.contains_rect(song)&&bounds.contains_rect(actions));
        }
    }
}
impl Nigtube {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        #[cfg(feature = "desktop")]
        let preferences = native::preferences();
        #[cfg(not(feature = "desktop"))]
        let preferences = serde_json::Value::Null;
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("bold".into()),
            fonts.families[&egui::FontFamily::Proportional].clone(),
        );
        #[cfg(feature = "desktop")]
        {
            for (name, file) in [
                ("Segoe UI", "C:/Windows/Fonts/segoeui.ttf"),
                ("Bold", "C:/Windows/Fonts/seguisb.ttf"),
                ("Symbols", "C:/Windows/Fonts/seguisym.ttf"),
                ("Emoji", "C:/Windows/Fonts/seguiemj.ttf"),
                ("Indic", "C:/Windows/Fonts/Nirmala.ttc"),
            ] {
                if let Ok(bytes) = std::fs::read(file) {
                    fonts
                        .font_data
                        .insert(name.into(), egui::FontData::from_owned(bytes).into());
                    if name == "Bold" {
                        continue;
                    }
                    let family = fonts
                        .families
                        .entry(egui::FontFamily::Proportional)
                        .or_default();
                    if name == "Segoe UI" {
                        family.insert(0, name.into());
                    } else {
                        family.push(name.into());
                    }
                }
            }
            // Preserve egui's built-in fallbacks, including emoji, in every family.
            let mut fallback = fonts.families[&egui::FontFamily::Proportional].clone();
            for name in ["Symbols", "Emoji", "Indic"] {
                if fonts.font_data.contains_key(name) && !fallback.iter().any(|n| n == name) {
                    fallback.push(name.into());
                }
            }
            fonts.families.insert(egui::FontFamily::Proportional, fallback.clone());
            if fonts.font_data.contains_key("Bold") {
                fallback.insert(0, "Bold".into());
            }
            fonts.families.insert(egui::FontFamily::Name("bold".into()), fallback);
        }
        cc.egui_ctx.set_fonts(fonts);
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.window_fill = Color32::from_rgb(25, 27, 33);
        style.visuals.override_text_color = Some(Color32::from_gray(245));
        style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(245);
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_white_alpha(14);
        style.visuals.panel_fill = Color32::TRANSPARENT;
        style.visuals.widgets.inactive.bg_fill = Color32::from_white_alpha(8);
        style.visuals.widgets.hovered.bg_fill = Color32::from_white_alpha(22);
        style.visuals.widgets.active.bg_fill = Color32::from_white_alpha(32);
        style.visuals.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1_f32, Color32::from_white_alpha(16));
        style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);
        style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);
        style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);
        style.visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        for (widget, fill) in [(&mut style.visuals.widgets.inactive,Color32::from_white_alpha(12)),(&mut style.visuals.widgets.hovered,Color32::from_white_alpha(25)),(&mut style.visuals.widgets.active,Color32::from_white_alpha(38))] {
            widget.bg_fill=fill;widget.weak_bg_fill=fill;
            widget.bg_stroke=egui::Stroke::NONE;
            widget.corner_radius=egui::CornerRadius::same(10);
            widget.expansion=0.;
            widget.fg_stroke.color=Color32::from_gray(240);
        }
        style.visuals.selection.stroke=egui::Stroke::new(1.5_f32,Color32::from_gray(220));
        style.visuals.interact_cursor=Some(egui::CursorIcon::PointingHand);
        style.animation_time=if preferences["live"].as_bool().unwrap_or(true){0.12}else{0.};
        style.visuals.selection.bg_fill = Color32::from_white_alpha(26);
        style.spacing.button_padding = Vec2::new(12., 7.);
        style.spacing.item_spacing = Vec2::new(10., 8.);
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(15.));
        style.text_styles.insert(egui::TextStyle::Button, egui::FontId::new(14., egui::FontFamily::Name("bold".into())));
        style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(12.));
        style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::new(28., egui::FontFamily::Name("bold".into())));
        cc.egui_ctx.set_style(style);
        let (tx, rx) = mpsc::channel();
        #[cfg(all(windows,feature="desktop"))]
        let desktop = if std::env::args().any(|a|a=="--render-preview") {None} else {
            let tx=tx.clone();let ctx=cc.egui_ctx.clone();
            match desktop::Integration::new(cc,move |event| {let _=tx.send(Message::Media(event));ctx.request_repaint();}){
                Ok(value)=>Some(value),Err(error)=>{let args:Vec<_>=std::env::args().collect();if let Some(path)=args.iter().position(|a|a=="--integration-report").and_then(|i|args.get(i+1)){let _=std::fs::write(path,serde_json::json!({"error":error}).to_string());}None}
            }
        };
        let (shader, shader_error) = match cc.gl.as_ref().map(|gl| glass::Glass::new(gl)) {
            Some(Ok(s)) => (Some(Arc::new(Mutex::new(s))), String::new()),
            Some(Err(e)) => (None, e),
            None => (None, "GPU renderer not available".into()),
        };
        #[cfg(all(windows,feature="desktop"))]
        let online=if std::env::args().any(|a|a=="--render-preview"){None}else{match embedded::Player::new(cc){Ok(player)=>Some(player),Err(e)=>{eprintln!("Online player unavailable: {e}");None}}};
        let launch_args:Vec<String>=if cfg!(target_arch="wasm32"){Vec::new()}else{std::env::args().collect()};
        Self {
            queue: queue::Queue::default(),
            queue_open: launch_args.iter().any(|a|a=="--preview-queue"),
            queue_drag: None,
            ended_seen: 0,
            lyrics_manual_until: 0.,
            #[cfg(all(windows,feature="desktop"))]
            desktop,
            suggestions: suggestions::Suggestions::default(),
            #[cfg(all(windows,feature="desktop"))]
            online,
            search_focus: false,
            collection_title: String::new(),
            preview_path: launch_args.iter().position(|a| a == "--render-preview").and_then(|i|launch_args.get(i+1)).map(Into::into),
            preview_requested: false,
            preview_fixture: if launch_args.iter().any(|a|a=="--render-preview"){launch_args.iter().position(|a|a=="--preview-fixture").and_then(|i|launch_args.get(i+1)).and_then(|p|std::fs::read(p).ok()).and_then(|b|serde_json::from_slice(&b).ok())}else{None},
            online_bounds: None,
            full_player: launch_args.iter().any(|a|a=="--preview-full"||a=="--preview-lyrics"),
            full_lyrics: launch_args.iter().any(|a|a=="--preview-lyrics"),
            logo: brand::texture(&cc.egui_ctx),
            intro_started: None,
            intro_finished: launch_args.iter().any(|a|a=="--render-preview"),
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
            shader,
            shader_error,
            live: preferences["live"].as_bool().unwrap_or(true),
            strength: preferences["strength"]
                .as_f64()
                .unwrap_or(0.45)
                .clamp(0., 2.) as f32,
            motion: preferences["motion"].as_f64().unwrap_or(1.).clamp(0.2, 2.) as f32,
            accent: palette::Palette::default().primary,
            target_accent: palette::Palette::default().primary,
            secondary: palette::Palette::default().secondary,
            target_secondary: palette::Palette::default().secondary,
            art_key: String::new(),
            palette_cache: Default::default(),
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
            settings: false,
            audio_settings: false,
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
        }
    }
    /// Shelves are shown (cached or partial) while a fresh Home is still loading.
    fn home_refreshing(&self) -> bool {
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
    fn audio_panel(&mut self, ctx: &egui::Context) {
        #[cfg(all(windows,feature="desktop"))]
        if embedded::active(){
            let mut open=self.audio_settings;
            let anchor=if self.full_player{egui::Align2::RIGHT_TOP}else{egui::Align2::LEFT_TOP};
            let offset=if self.full_player{[-28.,88.]}else{[(ctx.content_rect().width()*0.165).clamp(200.,250.)+24.,88.]};
            egui::Window::new("Online audio").open(&mut open).anchor(anchor,offset).default_width(340.).resizable(false).collapsible(false).show(ctx,|ui|{
                ui.label("Streaming uses your browser player and its Windows sound output.");ui.add_space(8.);
                ui.label("NIGTUBE's equalizer and device selector remain available for local MP3 playback.");ui.add_space(12.);
                if ui.button("Windows sound settings").clicked(){let _=webbrowser::open("ms-settings:sound");}
            });self.audio_settings=open;return;
        }

        let mut open = self.audio_settings;
        let mut changed = false;
        egui::Window::new("Audio & effects").open(&mut open).fixed_size([640.,690.]).anchor(egui::Align2::CENTER_CENTER,[0.,0.]).resizable(false).collapsible(false).show(ctx,|ui|{
            ui.label(RichText::new("Sound output").size(21.).family(egui::FontFamily::Name("bold".into())));
            ui.add_space(10.);
            let status=self.snapshot.audio.clone();let mut selected=status.selected.clone();
            let default=status.devices.iter().find(|d|d.is_default).map(|d|d.name.as_str()).unwrap_or("No device");
            let selected_name=if selected.is_empty(){format!("System default · {default}")}else{status.devices.iter().find(|d|d.id==selected).map(|d|d.name.clone()).unwrap_or("Disconnected output".into())};
            egui::ComboBox::from_id_salt("audio_output").width(490.).selected_text(selected_name).show_ui(ui,|ui|{
                ui.selectable_value(&mut selected,String::new(),format!("System default · {default}"));
                for device in &status.devices{ui.selectable_value(&mut selected,device.id.clone(),&device.name);}
            });
            if selected!=status.selected{#[cfg(feature="desktop")] native::output(selected);}
            ui.horizontal(|ui|{
                if ui.small_button("Refresh devices").clicked(){#[cfg(feature="desktop")] native::refresh_outputs();}
                if ui.small_button("Windows sound settings ↗").clicked(){#[cfg(feature="desktop")] let _=webbrowser::open("ms-settings:sound");}
            });
            ui.label(RichText::new(if status.active.is_empty(){"No active output".to_string()}else{format!("Active output: {}",status.active)}).size(12.).color(MUTED));
            if !status.format.is_empty(){ui.label(RichText::new(&status.format).size(11.).color(MUTED));}
            if !status.error.is_empty(){ui.label(RichText::new(&status.error).color(Color32::LIGHT_RED));}
            ui.add_space(18.);ui.separator();ui.add_space(14.);
            ui.horizontal(|ui|{
                changed|=ui.checkbox(&mut self.audio_form.enabled,"Enable effects").changed();
                egui::ComboBox::from_id_salt("audio_preset").width(190.).selected_text(&self.audio_form.preset).show_ui(ui,|ui|{
                    for name in audio::PRESETS{if ui.selectable_label(self.audio_form.preset==name,name).clicked(){self.audio_form=audio::Effects::preset(name);changed=true;}}
                });
                if ui.button("Reset").clicked(){self.audio_form=audio::Effects::default();changed=true;}
            });
            ui.add_space(12.);
            ui.add_enabled_ui(self.audio_form.enabled,|ui|{
                changed|=ui.add(egui::Slider::new(&mut self.audio_form.preamp,-18.0..=6.0).text("Preamp").suffix(" dB")).changed();
                ui.add_space(12.);
                ui.horizontal(|ui|{
                    for (i,label) in ["31","62","125","250","500","1k","2k","4k","8k","16k"].iter().enumerate(){
                        ui.allocate_ui_with_layout(Vec2::new(44.,145.),Layout::top_down(Align::Center),|ui|{
                            ui.set_min_width(44.);ui.set_max_width(44.);ui.label(RichText::new(format!("{:+0.0}",self.audio_form.bands[i])).size(11.).color(MUTED));
                            changed|=ui.add_sized([24.,105.],egui::Slider::new(&mut self.audio_form.bands[i],-12.0..=12.0).vertical().show_value(false)).changed();
                            ui.label(RichText::new(*label).size(11.));
                        });
                    }
                });
                ui.add_space(14.);
                egui::Grid::new("effects_knobs").num_columns(2).spacing([16.,8.]).show(ui,|ui|{
                    changed|=ui.add(egui::Slider::new(&mut self.audio_form.bass,0.0..=12.0).text("Bass").suffix(" dB")).changed();
                    changed|=ui.add(egui::Slider::new(&mut self.audio_form.treble,0.0..=12.0).text("Treble").suffix(" dB")).changed();ui.end_row();
                    changed|=ui.add(egui::Slider::new(&mut self.audio_form.voice,0.0..=6.0).text("Voice clarity").suffix(" dB")).changed();
                    changed|=ui.add(egui::Slider::new(&mut self.audio_form.width,0.0..=1.0).text("Stereo width")).changed();ui.end_row();
                    changed|=ui.add(egui::Slider::new(&mut self.audio_form.reverb,0.0..=0.5).text("Reverb")).changed();ui.end_row();
                });
                ui.add_space(12.);
                ui.horizontal(|ui|{
                    changed|=ui.checkbox(&mut self.audio_form.stabilizer,"Stabilize volume").changed();
                    changed|=ui.checkbox(&mut self.audio_form.night,"Night mode").changed();
                    changed|=ui.checkbox(&mut self.audio_form.limiter,"Peak limiter").changed();
                });
            });
            ui.add_space(12.);
            ui.label(RichText::new("Local files use NIGTUBE’s native effects and selected output. Streaming uses your browser player and its Windows sound output.").size(11.).color(MUTED));
        });
        self.audio_settings = open;
        if changed {
            if audio::PRESETS.contains(&self.audio_form.preset.as_str()) {
                let mut preset = audio::Effects::preset(&self.audio_form.preset);
                preset.enabled = self.audio_form.enabled;
                if preset != self.audio_form {
                    self.audio_form.preset = "Custom".into();
                }
            }
            #[cfg(feature = "desktop")]
            native::effects(self.audio_form.clone());
        }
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
        self.busy=true;
        #[cfg(feature="desktop")]{let tx=self.tx.clone();std::thread::spawn(move||{let _=tx.send(Message::Login(native::login()));});}
        #[cfg(not(feature="desktop"))]{self.busy=false;self.error="Use the Windows app to sign in.".into();}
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
            Ok(_) => self.show_notice("Added to MP3 downloads"),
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
        if (self.page == "lyrics" || (self.full_player && self.full_lyrics)) && self.lyrics_key.is_empty() && self.snapshot.current.is_some() {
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
    fn background(&self, ctx: &egui::Context, screen: Rect, panels: [Rect; 5]) {
        if let Some(shader) = &self.shader {
            let shader = shader.clone();
            let size = [screen.width(), screen.height()];
            let pointer = ctx
                .input(|i| i.pointer.hover_pos())
                .unwrap_or(screen.center());
            let pointer = [pointer.x, pointer.y];
            let time = if self.live && self.preview_path.is_none() {
                self.started.elapsed().as_secs_f32() * self.motion
            } else {
                0.
            };
            let accent = self.accent;
            let secondary = self.secondary;
            let strength = self.strength;
            let immersive = if self.full_player && self.full_lyrics { 1. } else { 0. };
            let panels = panels.map(|r| [r.min.x, r.min.y, r.width(), r.height()]);
            ctx.layer_painter(egui::LayerId::background())
                .add(egui::PaintCallback {
                    rect: screen,
                    callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |_, painter| {
                        shader.lock().unwrap().paint(
                            painter.gl(),
                            size,
                            time,
                            pointer,
                            accent,
                            secondary,
                            strength,
                            immersive,
                            panels,
                        );
                    })),
                });
        }
    }
    fn region(ctx: &egui::Context, id: &str, rect: Rect, content: impl FnOnce(&mut egui::Ui)) {
        egui::Area::new(egui::Id::new(id))
            .fixed_pos(rect.min)
            .order(egui::Order::Middle)
            .constrain(false)
            .sense(egui::Sense::hover())
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                ui.set_clip_rect(rect);
                let margin = if id == "player" {
                    10.
                } else if id == "toolbar" || id == "full-toolbar" {
                    8.
                } else if id == "sidebar" {
                    24.
                } else {
                    24.
                };
                egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
                    ui.set_width(rect.width() - 2. * margin);
                    ui.set_height(rect.height() - 2. * margin);
                    content(ui);
                });
            });
    }
    fn account_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(
            if self.snapshot.connected {
                "Your account"
            } else {
                "Sign in"
            },
            |ui| {
                ui.label(if self.snapshot.connected {
                    "Account connected"
                } else {
                    "Bring your music along"
                });
                if ui
                    .button(if self.snapshot.connected {
                        "Switch account ↗"
                    } else {
                        "Sign in with Google ↗"
                    })
                    .clicked()
                {
                    ui.close();
                    self.login();
                }
                if self.snapshot.connected && ui.button("Connect your library…").clicked()
                {
                    ui.close();
                    self.music_consent = true;self.browser_focus=true;
                }
                if self.snapshot.connected && ui.button("Disconnect").clicked() {
                    ui.close();
                    #[cfg(feature = "desktop")]
                    {
                        let tx = self.tx.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(Message::Login(native::disconnect()));
                        });
                    }
                }
            },
        );
    }
    fn suggestion_terms(&self)->Vec<String>{
        let tracks=self.recent.iter().map(|r|&r.track).chain(self.home.iter().flat_map(|s|s.tracks.iter())).chain(self.tracks.iter()).chain(self.snapshot.jobs.iter().map(|j|&j.track));
        tracks.filter(|t|!t.id.starts_with("browse:")).flat_map(|t|{let(title,_)=lyrics::clean(t);[title,presentation::artist(t)]}).collect()
    }
    fn suggestions_popup(&mut self,ctx:&egui::Context,bounds:Rect){
        if !self.suggestions.open{return;}
        let mut chosen=None;let items=self.suggestions.items.clone();
        let popup=egui::Area::new(egui::Id::new("search-suggestions")).order(egui::Order::Foreground).fixed_pos(bounds.left_bottom()+Vec2::new(0.,8.)).show(ctx,|ui|{
            egui::Frame::popup(&ctx.style()).fill(Color32::from_rgba_unmultiplied(22,24,29,250)).corner_radius(14.).inner_margin(8.).show(ui,|ui|{
                ui.set_width(bounds.width()-16.);ui.spacing_mut().item_spacing.y=2.;
                ui.horizontal(|ui|{ui.label(RichText::new(if self.query.trim().is_empty(){"Recent searches"}else{"Suggestions"}).size(11.).color(MUTED));if self.suggestions.loading(){ui.add(egui::Spinner::new().size(12.));}});
                ui.add_space(5.);
                if items.is_empty(){ui.add_space(4.);ui.label(RichText::new("Start typing a song, artist, or album").size(13.).color(MUTED));ui.add_space(8.);}
                for (index,text) in items.iter().enumerate(){
                    let(r,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),38.),egui::Sense::click());
                    buttons::surface(ui,r,&response,self.suggestions.selected==Some(index),8.);
                    icons::paint(ui.painter(),Rect::from_center_size(Pos2::new(r.left()+18.,r.center().y),Vec2::splat(15.)),icons::Icon::Search,MUTED);
                    let mut text_ui=ui.new_child(egui::UiBuilder::new().id_salt(("suggestion-text",index)).max_rect(Rect::from_min_max(r.min+Vec2::new(36.,5.),r.max-Vec2::new(12.,5.))).layout(Layout::left_to_right(Align::Center)));
                    text_ui.set_clip_rect(r.intersect(ui.clip_rect()));
                    text_ui.add(egui::Label::new(RichText::new(text).size(15.)).truncate());
                    response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,text));
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(text).clicked(){chosen=Some(text.clone());}
                }
                if !items.is_empty(){ui.add_space(5.);ui.label(RichText::new("↑ ↓ to choose · Enter to search · Esc to close").size(10.).color(MUTED));}
            });
        });
        if let Some(value)=chosen{self.query=value;self.search(false);ctx.memory_mut(|m|m.surrender_focus(egui::Id::new("music-search")));}
        if ctx.input(|i|i.pointer.any_pressed())&&ctx.pointer_hover_pos().is_some_and(|p|!bounds.contains(p)&&!popup.response.rect.contains(p)){self.suggestions.open=false;}
    }
    fn show_notice(&mut self,message:&str){self.notice=message.into();self.notice_since=std::time::Instant::now();}
    fn notice_toast(&mut self,ctx:&egui::Context){
        if self.notice.is_empty(){return;}
        if self.notice_since.elapsed().as_secs_f32()>4. {self.notice.clear();return;}
        let width=(ctx.content_rect().width()-48.).min(440.);
        let queue=self.notice.contains("queue")||self.notice.contains("play next");
        let mut action=false;let mut dismiss=false;
        let toast=egui::Area::new(egui::Id::new("notification-toast")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_BOTTOM,[0.,-132.]).show(ctx,|ui|{
            egui::Frame::popup(&ctx.style()).fill(Color32::from_rgba_unmultiplied(24,26,31,250)).corner_radius(14.).inner_margin(egui::Margin::symmetric(12,9)).show(ui,|ui|{
                ui.set_width(width-24.);ui.spacing_mut().item_spacing.x=10.;
                ui.horizontal_centered(|ui|{
                    let(r,_)=ui.allocate_exact_size(Vec2::splat(18.),egui::Sense::hover());icons::paint(ui.painter(),r,if queue{icons::Icon::Playlist}else{icons::Icon::Download},GREEN);
                    ui.add_sized([width-220.,30.],egui::Label::new(RichText::new(&self.notice).size(13.)).truncate().halign(Align::Min));
                    action=ui.add_sized([116.,30.],egui::Button::new(RichText::new(if queue{"View queue"}else{"View downloads"}).size(13.).color(Color32::WHITE))).clicked();
                    dismiss=icons::button(ui,icons::Icon::Close,"Dismiss notification").clicked();
                });
            });
        });
        if toast.response.contains_pointer(){self.notice_since=std::time::Instant::now();}
        if action{if queue{self.queue_open=true;}else{self.full_player=false;self.full_lyrics=false;ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));self.page="downloads".into();}self.notice.clear();}
        if dismiss{self.notice.clear();}
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    fn toolbar(&mut self, ctx: &egui::Context, rect: Rect) {
        let search_id=egui::Id::new("music-search");
        let mut submit=false;let mut search_bounds=None;
        if ctx.memory(|m|m.has_focus(search_id)){
            if self.suggestions.open{
                if ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::ArrowDown)){self.suggestions.step(false);}
                if ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::ArrowUp)){self.suggestions.step(true);}
                if ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape)){self.suggestions.open=false;}
            }
            if ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Enter)){
                if self.suggestions.open{if let Some(value)=self.suggestions.chosen(){self.query=value;}}submit=true;
            }
        }
        Self::region(ctx, "toolbar", rect, |ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.horizontal_centered(|ui| {
                if ui.add_enabled_ui(!self.nav_back.is_empty(), |ui| {
                    icons::button(ui, icons::Icon::Back, "Back")
                }).inner.clicked() {
                    if let Some(page) = self.nav_back.pop() {
                        self.nav_forward.push(self.page.clone());
                        self.page = page.clone();
                        self.observed_page = page;
                    }
                }
                if ui.add_enabled_ui(!self.nav_forward.is_empty(), |ui| {
                    icons::button(ui, icons::Icon::Forward, "Forward")
                }).inner.clicked() {
                    if let Some(page) = self.nav_forward.pop() {
                        self.nav_back.push(self.page.clone());
                        self.page = page.clone();
                        self.observed_page = page;
                    }
                }
                // Reserve the actual control widths; search uses all remaining space.
                let search_width = (ui.available_width() - 226.).max(120.);
                ui.allocate_ui_with_layout(Vec2::new(search_width, 38.), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(search_width);
                    egui::Frame::NONE
                        .fill(Color32::from_black_alpha(38))
                        .corner_radius(12.)
                        .inner_margin(egui::Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.horizontal_centered(|ui| {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.), egui::Sense::hover());
                                icons::paint(ui.painter(), r, icons::Icon::Search, MUTED);
                                let input = ui.add_sized(
                                    [(search_width - 46.).max(50.), 24.],
                                    egui::TextEdit::singleline(&mut self.query)
                                        .id(search_id).font(egui::FontId::proportional(15.)).frame(false)
                                        .hint_text("Search songs, artists, albums"),
                                );
                                search_bounds=Some(Rect::from_min_size(Pos2::new(input.rect.left()-34.,rect.top()+8.),Vec2::new(search_width,38.)));
                                let focus_requested=self.search_focus;
                                if focus_requested{input.request_focus();self.search_focus=false;}
                                if input.changed()||input.gained_focus()||focus_requested{let local=self.suggestion_terms();self.suggestions.edit(&self.query,local,std::time::Instant::now());}
                                if input.lost_focus()&&!ui.input(|i|i.pointer.any_pressed())&&!submit{self.suggestions.open=false;}
                                if input.has_focus(){ctx.request_repaint_after(std::time::Duration::from_millis(50));}
                            });
                        });
                });
                ui.add_space(6.);
                if ui.add_enabled_ui(!self.home_loading, |ui| {
                    icons::button(ui, icons::Icon::Refresh, "Refresh your recommendations")
                }).inner.clicked() { self.refresh_home(); }
                if ui.add_sized([108., 34.], egui::Button::new("Appearance")).clicked() {
                    self.settings = !self.settings;
                }
                if ui.add_sized([62., 34.], egui::Button::new("Audio")).clicked() {
                    self.open_audio();
                }
            });
        });
        if submit{self.search(false);ctx.memory_mut(|m|m.surrender_focus(search_id));}
        if let Some(bounds)=search_bounds{self.suggestions_popup(ctx,bounds);}
        #[cfg(feature="desktop")]
        if let Some((generation,query))=self.suggestions.request(std::time::Instant::now(),self.snapshot.connected&&self.preview_path.is_none()){
            let tx=self.tx.clone();let ctx=ctx.clone();std::thread::spawn(move||{let result=music::suggestions(&query);let _=tx.send(Message::Suggestions(generation,result));ctx.request_repaint();});
        }
    }
    fn sidebar(&mut self, ctx: &egui::Context, rect: Rect) {
        Self::region(ctx, "sidebar", rect, |ui| {
            ui.add_space(16.);
            ui.horizontal(|ui| {
                ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(30.)));
                ui.label(RichText::new("NIGTUBE").size(24.).family(egui::FontFamily::Name("bold".into())).color(Color32::WHITE));
            });
            ui.add_space(38.);
            ui.add_space(27.);
            ui.label(RichText::new("MENU").size(10.).color(MUTED));
            ui.add_space(12.);
            for (id, label) in [
                ("home", "Home"),
                ("search", "Search"),
                ("library", "Playlists"),
            ] {
                self.nav_item(ui, id, label, rect);
            }
            ui.add_space(28.);
            ui.label(RichText::new("LIBRARY").size(10.).color(MUTED));
            ui.add_space(12.);
            for (id, label) in [
                ("downloads", "Downloads"),
                ("lyrics", "Live lyrics"),
                ("audio", "Audio & effects"),
            ] {
                self.nav_item(ui, id, label, rect);
            }
            ui.add_space((ui.available_height() - 100.).max(14.));
            ui.separator();
            ui.add_space(16.);
            self.account_menu(ui);
            ui.add_space(6.);
            ui.label(
                RichText::new(if self.snapshot.connected {
                    if self.home_profile.is_empty(){"Connect Music browser"}else{&self.home_profile}
                } else {
                    "Connect your music account"
                })
                .size(11.)
                .color(MUTED),
            );
        });
    }
    fn nav_item(&mut self, ui: &mut egui::Ui, id: &str, label: &str, _rect: Rect) {
        let selected = self.page == id;
        let (r, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.), egui::Sense::click());
        buttons::surface(ui,r,&response,selected,10.);
        if selected { ui.painter().circle_filled(Pos2::new(r.right()-14.,r.center().y),2.5,GREEN); }
        response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,label));
        let response=response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let icon = match id { "home"=>icons::Icon::Home,"search"=>icons::Icon::Search,"library"=>icons::Icon::Playlist,"downloads"=>icons::Icon::Download,"audio"=>icons::Icon::Audio,_=>icons::Icon::Lyrics };
        icons::paint(ui.painter(),Rect::from_center_size(r.left_center()+Vec2::new(20.,0.),Vec2::splat(18.)),icon,if selected{Color32::WHITE}else{MUTED});
        ui.painter().text(
            r.left_center() + Vec2::new(44., 0.),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(15.),
            if selected { Color32::WHITE } else { MUTED },
        );
        if response.clicked() {
            if id=="audio" { self.open_audio(); return; }
            if id=="lyrics" { self.open_lyrics(ui.ctx()); return; }
            self.page = id.into();
            if id == "home" {
                self.playlists = false;
                if self.home.is_empty() {
                    self.refresh_home();
                }
            }
            if id == "search" {
                self.search_focus = true;
                self.tracks.clear();
                self.playlists = false;
            }
            if id == "library" {
                self.search(true);
            }
            if id == "lyrics" && self.lyrics_key.is_empty() {
                self.fetch_lyrics();
            }
        }
    }
    fn cards(&mut self, ui: &mut egui::Ui, tracks: &[Track], row: bool) {
        let columns = if row {
            tracks.len().max(1)
        } else {
            ((ui.available_width() + 18.) / 185.).floor().max(2.) as usize
        };
        let width = if row {
            180.
        } else {
            (ui.available_width() - 18. * (columns - 1) as f32) / columns as f32
        };
        egui::Grid::new(ui.id().with("track_grid"))
            .spacing([18., 25.])
            .num_columns(columns)
            .show(ui, |ui| {
                for (index, track) in tracks.iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        let image = egui::Image::new(&track.image)
                            .maintain_aspect_ratio(false)
                            .uv(if track.image.contains("hqdefault") {
                                Rect::from_min_max(
                                    Pos2::new(0.21875, 0.125),
                                    Pos2::new(0.78125, 0.875),
                                )
                            } else {
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.))
                            })
                            .fit_to_exact_size(Vec2::splat(width))
                            .corner_radius(6.)
                            .sense(egui::Sense::click());
                        if ui.add(image).on_hover_text("Play").clicked() {
                            self.play(track.clone(), None);
                        }
                        let title = ui.add(
                            egui::Label::new(
                                RichText::new(&track.title)
                                    .strong()
                                    .family(egui::FontFamily::Name("bold".into()))
                                    .size(15.),
                            )
                            .truncate()
                            .sense(egui::Sense::click()),
                        );
                        if title.clicked() {
                            self.play(track.clone(), None);
                        }
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [width - 38., 22.],
                                egui::Label::new(
                                    RichText::new(&track.artist).size(13.).color(MUTED),
                                )
                                .truncate()
                                .halign(Align::Min),
                            );
                            if !self.playlists
                                && !track.id.starts_with("browse:")
                                && ui.small_button("↓").on_hover_text("Download MP3").clicked()
                            {
                                self.download(track.clone());
                            }
                        });
                    });
                    if (index + 1) % columns == 0 {
                        ui.end_row();
                    }
                }
            });
    }
    fn downloads(&mut self, ui:&mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui|{ui.heading("Downloads");ui.label(RichText::new(format!("{} songs saved · MP3",self.snapshot.jobs.iter().filter(|j|j.status=="completed").count())).size(13.).color(MUTED));});
            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.button("Open Downloads folder").clicked(){#[cfg(feature="desktop")]native::folder();}});
        });
        ui.add_space(22.);
        ui.horizontal(|ui|{for filter in ["All","In progress","Completed","Failed"]{if ui.selectable_label(self.filter==filter,filter).clicked(){self.filter=filter.into();}}});
        ui.add_space(16.);
        let jobs:Vec<_>=self.snapshot.jobs.iter().filter(|j|match self.filter.as_str(){"In progress"=>["queued","downloading","converting"].contains(&j.status.as_str()),"Completed"=>j.status=="completed","Failed"=>["failed","cancelled"].contains(&j.status.as_str()),_=>true}).cloned().collect();
        if jobs.is_empty(){ui.add_space(40.);ui.label(RichText::new("Your offline collection starts here.").size(24.).family(egui::FontFamily::Name("bold".into())));ui.label(RichText::new("Download a song from its menu to keep an MP3 on this computer.").color(MUTED));}
        for job in jobs {
            let active=["queued","downloading","converting"].contains(&job.status.as_str());
            let failed=["failed","cancelled"].contains(&job.status.as_str());
            let height=if !job.error.is_empty(){126.}else{96.};
            let (r,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),height),egui::Sense::hover());
            buttons::surface(ui,r,&response,false,12.);
            Self::cover(&job.track,Vec2::splat(56.)).corner_radius(8.).paint_at(ui,Rect::from_min_size(r.min+Vec2::new(12.,16.),Vec2::splat(56.)));
            let actions_width=if job.status=="completed"{190.}else{110.};
            let cell_rect=Rect::from_min_max(r.min+Vec2::new(84.,16.),Pos2::new(r.right()-actions_width-16.,r.bottom()-8.));
            let mut cell=ui.new_child(egui::UiBuilder::new().id_salt(("download-info",&job.key)).max_rect(cell_rect).layout(Layout::top_down(Align::Min)));
            cell.spacing_mut().item_spacing.y=4.;
            cell.add(egui::Label::new(RichText::new(lyrics::clean(&job.track).0).size(15.).family(egui::FontFamily::Name("bold".into()))).truncate());
            cell.add(egui::Label::new(RichText::new(presentation::artist(&job.track)).size(12.).color(MUTED)).truncate());
            if active{cell.add(egui::ProgressBar::new((job.progress/100.).clamp(0.,1.)).desired_width(cell_rect.width()).desired_height(4.).fill(GREEN));}
            let status=match job.status.as_str(){"queued"=>"Waiting to download".into(),"downloading"=>format!("Downloading · {:.0}%",job.progress),"converting"=>"Preparing MP3…".into(),"completed"=>"Saved · MP3".into(),"cancelled"=>"Cancelled".into(),_=>"Download failed".into()};
            cell.label(RichText::new(status).size(11.).color(if failed{Color32::from_rgb(255,151,158)}else if job.status=="completed"{GREEN}else{MUTED}));
            if !job.error.is_empty(){cell.add(egui::Label::new(RichText::new(&job.error).size(11.).color(MUTED)).truncate()).on_hover_text(&job.error);}
            let mut actions=ui.new_child(egui::UiBuilder::new().id_salt(("download-actions",&job.key)).max_rect(Rect::from_min_max(Pos2::new(r.right()-actions_width,r.top()),r.max-Vec2::new(12.,0.))).layout(Layout::right_to_left(Align::Center)));
            if job.status=="completed" {
                if actions.button("Show in folder").clicked(){#[cfg(feature="desktop")]native::reveal(job.file.clone());}
                if actions.button("Play").clicked(){self.play(job.track.clone(),Some(job.file.clone()));}
            }else if failed{if actions.button("Retry").clicked(){#[cfg(feature="desktop")]if let Err(error)=native::retry(job.key.clone()){self.error=error;}}}
            else if actions.button("Cancel").clicked(){#[cfg(feature="desktop")]native::cancel(job.key.clone());}
            ui.add_space(8.);
        }
    }
    fn lyrics_view(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("THE WORDS, AS THEY HAPPEN")
                .size(9.)
                .color(GREEN),
        );
        ui.heading(RichText::new("Live lyrics").size(43.));
        ui.add_space(12.);
        ui.horizontal(|ui| {
            if ui.button("Refresh lyrics").clicked() {
                self.fetch_lyrics();
            }
            ui.checkbox(&mut self.follow, "Follow playback");
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Timing offset").size(11.).color(MUTED));
            ui.add(
                egui::Slider::new(&mut self.lyrics_offset, -90.0..=90.0)
                    .suffix(" s")
                    .step_by(0.1),
            );
        });
        ui.label(
            RichText::new("Lyrics provided by LRCLIB · Matching depends on the recording.")
                .size(10.)
                .color(MUTED),
        );
        ui.add_space(25.);
        self.lyrics_content(ui, false);
    }
    fn open_lyrics(&mut self, ctx: &egui::Context) {
        self.full_player = true;
        self.full_lyrics = true;
        if self.lyrics_key.is_empty() { self.fetch_lyrics(); }
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
    }
    fn lyrics_content(&mut self, ui: &mut egui::Ui, immersive: bool) {
        if self.snapshot.current.is_none() {
            ui.label("Play a song to see its lyrics.");
            return;
        }
        if self.lyrics_loading {
            ui.spinner();
            ui.label("Finding the right words…");
            return;
        }
        if !self.lyrics_error.is_empty() {
            ui.label(RichText::new(&self.lyrics_error).color(MUTED));
            return;
        }
        let now=ui.input(|i|i.time);
        if ui.input(|i|i.raw_scroll_delta.y.abs()>0.) && ui.ctx().pointer_hover_pos().is_some_and(|p|ui.clip_rect().contains(p)){self.lyrics_manual_until=now+8.;}
        let can_follow=self.follow && now>=self.lyrics_manual_until;
        if let Some(lyrics) = self.lyrics.clone() {
            if lyrics.instrumental {
                ui.label("Instrumental — let the music speak.");
                return;
            }
            if lyrics.synced {
                let active = lyrics::active_index(
                    &lyrics.lines,
                    self.snapshot.position + self.lyrics_offset,
                );
                let instrumental=lyrics::instrumental_at(&lyrics.lines,self.snapshot.position+self.lyrics_offset);
                if immersive {ui.label(RichText::new(if instrumental{"Instrumental"}else if !can_follow&&self.follow{"Scroll freely · tracking resumes shortly"}else{"Live lyrics"}).size(12.).color(MUTED));ui.add_space(20.);}
                for (index, line) in lyrics.lines.iter().enumerate() {
                    let focused = active == Some(index);
                    let amount=ui.ctx().animate_bool_with_time(egui::Id::new(("lyric-highlight",&self.lyrics_key,index)),focused,if self.live{0.25}else{0.});
                    let intensity=(110.+145.*amount) as u8;
                    let response = ui.add(
                        egui::Label::new(
                            RichText::new(if line.text.trim().is_empty() { "•••" } else { &line.text })
                                .size(if immersive { if ui.available_width() > 650. { 40. } else { 32. } } else { 27. })
                                .strong()
                                .family(egui::FontFamily::Name("bold".into()))
                                .color(Color32::from_gray(intensity)),
                        )
                        .sense(egui::Sense::click()),
                    );
                    if focused && can_follow {
                        response.scroll_to_me(Some(Align::Center));
                    }
                    if response.clicked() {
                        #[cfg(feature = "desktop")]
                        native::seek((line.time - self.lyrics_offset).max(0.));
                    }
                    ui.add_space(if immersive { 28. } else { 18. });
                }
            } else if !lyrics.plain.is_empty() {
                ui.label(
                    RichText::new("Timing is unavailable for this version.")
                        .size(11.)
                        .color(MUTED),
                );
                ui.add_space(16.);
                ui.label(
                    RichText::new(&lyrics.plain)
                        .size(23.)
                        .color(Color32::from_gray(210)),
                );
            } else {
                ui.label("Lyrics are unavailable for this recording.");
            }
        }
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
    fn hero(&mut self, ui: &mut egui::Ui, track: &Track) {
        let height = (ui.available_width() * 0.28).clamp(230., 300.);
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::hover());
        ui.painter().rect_filled(r, 16., Color32::from_rgba_unmultiplied(24, 26, 31, 205));
        ui.painter().rect_stroke(r, 16., egui::Stroke::new(1_f32,Color32::from_white_alpha(10)),egui::StrokeKind::Inside);
        let side = height - 40.;
        let art = Rect::from_min_size(Pos2::new(r.right()-side-20.,r.top()+20.),Vec2::splat(side));
        ui.painter().rect_filled(art.translate(Vec2::new(0.,7.)).expand(3.),12.,Color32::from_black_alpha(60));
        Self::cover(track, art.size()).corner_radius(10.).paint_at(ui, art);
        let text = Rect::from_min_size(r.min+Vec2::new(28.,26.),Vec2::new((r.width()-side-88.).max(120.),height-48.));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("hero-content").max_rect(text).layout(Layout::top_down(Align::Min)));
        child.set_clip_rect(ui.clip_rect().intersect(text));
        let current = self.snapshot.current.as_ref().map(|t|&t.id)==Some(&track.id);
        child.label(RichText::new(if current {"NOW PLAYING"} else {"PICKED FOR YOU"}).size(11.).color(MUTED));
        child.add_space(12.);
        let (title, _) = lyrics::clean(track);
        let mut job = egui::text::LayoutJob::simple(title,egui::FontId::new(if r.width()>1050.{38.}else{30.},egui::FontFamily::Name("bold".into())),Color32::WHITE,text.width());
        job.wrap.max_rows=2;
        child.add(egui::Label::new(job));
        child.add_space(6.);
        child.add(egui::Label::new(RichText::new(presentation::artist(track)).size(14.).color(MUTED)).truncate());
        child.add_space((text.bottom()-child.cursor().top()-46.).max(12.));
        child.horizontal(|ui| {
            if ui.add_enabled_ui(!self.snapshot.preparing || !current,|ui|buttons::primary(ui,if current&&self.snapshot.playing{"Pause"}else{"Play"},Vec2::new(108.,38.))).inner.clicked() {
                if current { #[cfg(feature="desktop")] native::toggle(); } else { self.play_selection(track.clone()); }
            }
            if !track.id.starts_with("browse:") && icons::button(ui,icons::Icon::Download,"Download MP3").clicked(){self.download(track.clone());}
            if current && icons::button(ui,icons::Icon::Expand,"Open full-screen player").clicked(){self.full_lyrics=false;self.full_player=true;ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));}
        });
    }
    fn shelf_preview(&mut self, ui: &mut egui::Ui, title: &str, tracks: &[Track]) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(23.).family(egui::FontFamily::Name("bold".into())));
            ui.with_layout(Layout::right_to_left(Align::Center),|ui| {
                if ui.add(egui::Button::new(RichText::new("View all").size(12.).color(MUTED)).frame(false)).clicked() {
                    self.tracks=tracks.to_vec();self.page="collection".into();self.collection_title=title.into();self.focus=None;self.playlists=false;
                }
            });
        });
        ui.add_space(18.);
        let columns=((ui.available_width()+20.)/170.).floor().clamp(1.,6.) as usize;
        let width=(ui.available_width()-20.*(columns-1) as f32)/columns as f32;
        ui.spacing_mut().item_spacing.x=20.;
        ui.horizontal_top(|ui| {
            for track in tracks.iter().take(columns) {
                ui.allocate_ui_with_layout(Vec2::new(width,width+58.),Layout::top_down(Align::Min),|ui| {
                    ui.set_width(width);ui.set_max_width(width);
                    let (r,response)=ui.allocate_exact_size(Vec2::splat(width),egui::Sense::click());
                    let hover=ui.ctx().animate_bool(response.id,response.hovered());
                    let image_rect=r.translate(Vec2::new(0.,-hover*2.));
                    Self::cover(track,Vec2::splat(width)).corner_radius(10.).paint_at(ui,image_rect);
                    if hover>0.01 {
                        let centre=image_rect.right_bottom()-Vec2::splat(26.);
                        ui.painter().circle_filled(centre,19.,Color32::from_rgba_unmultiplied(255,255,255,(245.*hover) as u8));
                        ui.painter().add(egui::Shape::convex_polygon(vec![centre+Vec2::new(-4.,-6.),centre+Vec2::new(-4.,6.),centre+Vec2::new(7.,0.)],Color32::from_black_alpha((255.*hover) as u8),egui::Stroke::NONE));
                    }
                    response.context_menu(|ui|{if ui.button("Play next").clicked(){self.queue_add(track.clone(),true);ui.close();}if ui.button("Add to queue").clicked(){self.queue_add(track.clone(),false);ui.close();}if !track.id.starts_with("browse:")&&ui.button("Download MP3").clicked(){self.download(track.clone());ui.close();}});
                    if response.on_hover_text(&track.title).clicked(){self.play_selection(track.clone());}
                    ui.add_space(8.);
                    let (title,_)=lyrics::clean(track);
                    if ui.add(egui::Label::new(RichText::new(title).size(15.).family(egui::FontFamily::Name("bold".into()))).truncate().sense(egui::Sense::click())).clicked(){self.play_selection(track.clone());}
                    ui.add(egui::Label::new(RichText::new(presentation::artist(track)).size(12.).color(MUTED)).truncate());
                });
            }
        });
    }
    fn song_table(&mut self, ui: &mut egui::Ui, tracks: &[Track]) {
        let width = ui.available_width();
        let text_x = 108.;
        let text_w = (width - text_x - 132.).max(80.);
        let row_height = 72.;
        let (head, _) = ui.allocate_exact_size(Vec2::new(width, 32.), egui::Sense::hover());
        for (x, label) in [
            (8., "#"),
            (text_x, "SONG / ARTIST"),
            (width - 104., "TIME"),
        ] {
            ui.painter().text(
                Pos2::new(head.left() + x, head.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(11.),
                MUTED,
            );
        }
        ui.separator();
        for (index, track) in tracks.iter().enumerate() {
            let active = self.snapshot.current.as_ref().map(|t| &t.id) == Some(&track.id);
            let (r, response) = ui.allocate_exact_size(Vec2::new(width, row_height), egui::Sense::click());
            if active || response.hovered() {
                ui.painter().rect_filled(
                    r,
                    9.,
                    Color32::from_white_alpha(if active { 29 } else { 12 }),
                );
            }
            ui.painter().text(
                Pos2::new(r.left() + 8., r.center().y),
                egui::Align2::LEFT_CENTER,
                if active {
                    "♫".to_string()
                } else {
                    format!("{:02}", index + 1)
                },
                egui::FontId::proportional(11.),
                if active { Color32::WHITE } else { MUTED },
            );
            let cover_rect = Rect::from_min_size(
                Pos2::new(r.left() + 40., r.center().y - 26.),
                Vec2::splat(52.),
            );
            ui.painter().rect_filled(cover_rect, 7., Color32::from_white_alpha(14));
            Self::cover(track, Vec2::splat(52.)).corner_radius(7.).paint_at(ui, cover_rect);
            let (title, _) = lyrics::clean(track);
            let artist = presentation::artist(track);
            let mut cell = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("song_cell", index, &track.id))
                        .max_rect(Rect::from_min_size(
                            Pos2::new(r.left() + text_x, r.top() + 13.),
                            Vec2::new(text_w, row_height - 20.),
                        ))
                        .layout(Layout::top_down(Align::Min)),
                );
            cell.spacing_mut().item_spacing.y = 5.;
            cell.add(egui::Label::new(RichText::new(title).size(16.)).truncate());
            cell.add(egui::Label::new(RichText::new(artist).size(13.).color(MUTED)).truncate());
            ui.painter().text(
                Pos2::new(r.right() - 104., r.center().y),
                egui::Align2::LEFT_CENTER,
                if active && self.snapshot.duration > 0. {
                    fmt(self.snapshot.duration)
                } else {
                    presentation::duration(track).unwrap_or_else(|| "—".into())
                },
                egui::FontId::proportional(11.),
                MUTED,
            );
            if !track.id.starts_with("browse:") {
                if ui
                    .put(
                        Rect::from_min_size(
                            Pos2::new(r.right() - 47., r.center().y - 18.),
                            Vec2::new(36., 36.),
                        ),
                        egui::Button::new("↓").frame(false),
                    )
                    .on_hover_text("Download MP3")
                    .clicked()
                {
                    self.download(track.clone());
                }
            }
            response.context_menu(|ui|{if ui.button("Play next").clicked(){self.queue_add(track.clone(),true);ui.close();}if ui.button("Add to queue").clicked(){self.queue_add(track.clone(),false);ui.close();}if !track.id.starts_with("browse:")&&ui.button("Download MP3").clicked(){self.download(track.clone());ui.close();}});
            if response.clicked() {
                self.play_selection(track.clone());
            }
        }
    }
    fn main_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        Self::region(ctx, "main", rect, |ui| {
            if !self.error.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&self.error).color(Color32::LIGHT_RED));
                    if ui.small_button("Dismiss").clicked() {
                        self.error.clear();
                    }
                });
            }
            if !self.snapshot.error.is_empty() {
                ui.label(RichText::new(&self.snapshot.error).color(Color32::LIGHT_RED));
            }
            let page=self.page.clone();
            main_scroll(ui,rect,&page,|ui| {
                    if self.page == "downloads" {
                        self.downloads(ui);
                        return;
                    }
                    if self.page == "lyrics" {
                        self.lyrics_view(ui);
                        return;
                    }
                    ui.add_space(8.);
                    ui.label(
                        RichText::new(if self.page == "home" {
                            "Listen now"
                        } else if self.page == "search" {
                            "Discover"
                        } else if self.page == "library" {
                            "Playlists"
                        } else if !self.collection_title.is_empty() && self.page=="collection" {
                            &self.collection_title
                        } else {
                            "Collection"
                        })
                        .size(31.)
                        .family(egui::FontFamily::Name("bold".into())),
                    );
                    ui.add_space(22.);
                    if self.page == "home" {
                        if ui.ctx().content_rect().height() >= 850. && (!self.home.is_empty()||self.snapshot.current.is_some()) {
                            if let Some(track) = self.featured() {
                                self.hero(ui, &track);
                                ui.add_space(24.);
                            }
                        }
                        if self.home_loading && self.home.is_empty() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Checking your Music profile and loading Home…");
                            });
                        } else if self.home_refreshing() {
                            ui.horizontal(|ui| { ui.add(egui::Spinner::new().size(12.)); ui.label(RichText::new("Refreshing…").size(12.).color(MUTED)); });
                        }
                        if !self.home_notice.is_empty() && !self.home_loading {
                            let lead = if self.home.is_empty() { "Home could not be loaded." } else { "Home could not be refreshed; showing the last loaded Home." };
                            ui.label(RichText::new(format!("{lead} {}", self.home_notice)).size(12.).color(MUTED));
                        }
                        if !self.home_error.is_empty() {
                            ui.label(RichText::new("Connect your signed-in Music browser to load your personal Home.").color(MUTED));
                            ui.collapsing("Connection details", |ui| { ui.label(RichText::new(&self.home_error).size(12.).color(MUTED)); });
                            if ui.button("Reconnect your library").clicked() {
                                self.music_consent = true;self.browser_focus=true;
                            }
                        }
                        if !self.snapshot.connected {
                            if ui.button("Connect your library").clicked() {
                                self.music_consent = true;self.browser_focus=true;
                            }
                            ui.add_space(18.);
                        }
                        let shelves = self.home.clone();
                        if let Some(first) = shelves.first() {
                            self.shelf_preview(ui,&first.title,&first.tracks);
                        } else {
                            let tracks: Vec<_> = self
                                .snapshot
                                .jobs
                                .iter()
                                .filter(|j| j.status == "completed")
                                .map(|j| j.track.clone())
                                .collect();
                            if !tracks.is_empty() {
                                ui.label(
                                    RichText::new("On this device")
                                        .size(24.)
                                        .family(egui::FontFamily::Name("bold".into())),
                                );
                                ui.add_space(16.);
                                self.song_table(ui, &tracks);
                            }
                        }
                        for shelf in shelves.iter().skip(1) {
                            ui.add_space(34.);
                            self.shelf_preview(ui,&shelf.title,&shelf.tracks);
                        }
                    } else {
                        if self.busy {
                            ui.spinner();
                        }
                        if self.page == "collection" {
                            if let Some(track) = self.focus.clone() {
                                self.hero(ui, &track);
                                ui.add_space(24.);
                            }
                        }
                        if self.playlists {
                            self.cards(ui, &self.tracks.clone(), false);
                        } else {
                            self.song_table(ui, &self.tracks.clone());
                        }
                        if self.tracks.is_empty() && !self.busy {
                            ui.add_space(16.);
                            ui.label(
                                RichText::new("Use the search field to find songs and artists.")
                                    .color(MUTED),
                            );
                        }
                    }
                });
        });
    }
    fn now_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        Self::region(ctx,"now",rect,|ui| {
            ui.add_space(12.);
            ui.horizontal(|ui| {
                ui.label(RichText::new(if self.snapshot.current.is_some(){"Now playing"}else{"Up next"}).size(17.).family(egui::FontFamily::Name("bold".into())));
                ui.with_layout(Layout::right_to_left(Align::Center),|ui| {
                    if icons::button(ui,icons::Icon::Expand,"Open full-screen player").clicked(){self.full_lyrics=false;self.full_player=true;ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));}
                });
            });
            ui.add_space(18.);
            if let Some(track)=self.snapshot.current.clone().or_else(||self.featured()) {
                let side=(rect.width()-48.).min(rect.height()*0.42);
                if self.featured_art(ui,&track,side,12.).on_hover_text("Open full-screen player").clicked(){self.full_lyrics=false;self.full_player=true;ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));}
                ui.add_space(16.);
                let (title,_)=lyrics::clean(&track);
                let mut job=egui::text::LayoutJob::simple(title,egui::FontId::new(20.,egui::FontFamily::Name("bold".into())),Color32::WHITE,ui.available_width());
                job.wrap.max_rows=2;ui.add(egui::Label::new(job));
                ui.add_space(3.);
                ui.add(egui::Label::new(RichText::new(presentation::artist(&track)).size(13.).color(MUTED)).truncate());
                if self.snapshot.preparing { ui.add_space(10.);ui.horizontal(|ui|{ui.spinner();ui.label(RichText::new("Preparing next song…").size(12.).color(MUTED));}); }
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    if icons::button(ui,icons::Icon::Download,"Download MP3").clicked(){self.download(track.clone());}
                    if icons::button(ui,icons::Icon::Lyrics,"Live lyrics").clicked(){self.open_lyrics(ctx);}
                    if icons::button(ui,icons::Icon::Audio,"Audio output and effects").clicked(){self.open_audio();}
                });
            }
            ui.add_space(24.);ui.separator();ui.add_space(22.);
            ui.label(RichText::new("Recently played").size(15.).family(egui::FontFamily::Name("bold".into())));
            ui.add_space(15.);
            let recent=self.recent.clone();
            for item in recent.iter().take(if rect.height()<700.{2}else{3}) {
                ui.horizontal(|ui| {
                    if ui.add(Self::cover(&item.track,Vec2::splat(40.)).corner_radius(6.).sense(egui::Sense::click())).clicked(){self.play_selection(item.track.clone());}
                    ui.allocate_ui_with_layout(Vec2::new((rect.width()-102.).max(80.),44.),Layout::top_down(Align::Min),|ui| {
                        ui.spacing_mut().item_spacing.y=3.;
                        let (title,_)=lyrics::clean(&item.track);
                        if ui.add(egui::Label::new(RichText::new(title).size(13.)).truncate().sense(egui::Sense::click())).clicked(){self.play_selection(item.track.clone());}
                        ui.add(egui::Label::new(RichText::new(presentation::artist(&item.track)).size(11.).color(MUTED)).truncate());
                    });
                });ui.add_space(12.);
            }
            if recent.is_empty(){ui.label(RichText::new("Songs you play will appear here.").size(12.).color(MUTED));}
        });
    }
    fn player(&mut self, ctx: &egui::Context, rect: Rect) {
        Self::region(ctx, "player", rect, |ui| {
            let bounds = ui.available_rect_before_wrap();
            let [left, middle, right] = player_layout(bounds);
            let mut info = ui.new_child(egui::UiBuilder::new().id_salt("track-info").max_rect(left).layout(Layout::left_to_right(Align::Center)));
            if let Some(track) = self.snapshot.current.clone().or_else(||self.snapshot.pending.clone()) {
                if info.add(Self::cover(&track, Vec2::splat(52.)).corner_radius(8.).sense(egui::Sense::click())).on_hover_text("Open full-screen player").clicked() {
                    self.full_lyrics=false;self.full_player=true;ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                }
                info.allocate_ui_with_layout(Vec2::new((left.width()-64.).max(80.),52.), Layout::top_down(Align::Min), |ui| {
                    ui.set_max_width((left.width()-64.).max(80.));
                    ui.add_space(6.);ui.spacing_mut().item_spacing.y=5.;
                    let (title, _) = lyrics::clean(&track);
                    ui.add(egui::Label::new(RichText::new(title).size(14.).family(egui::FontFamily::Name("bold".into()))).truncate());
                    ui.add(egui::Label::new(RichText::new(if self.snapshot.preparing {if self.snapshot.current.is_some(){"Preparing next song…".into()}else{"Preparing audio…".into()}} else { presentation::artist(&track) }).size(12.).color(MUTED)).truncate());
                });
            } else {
                icons::paint(info.painter(), Rect::from_center_size(Pos2::new(left.left()+23.,left.center().y),Vec2::splat(22.)), icons::Icon::Audio, MUTED);
                let text_left=left.left()+52.;
                info.put(Rect::from_min_size(Pos2::new(text_left,left.center().y-21.),Vec2::new(left.width()-52.,20.)),egui::Label::new(RichText::new("Nothing playing yet").size(14.).family(egui::FontFamily::Name("bold".into()))).truncate());
                info.put(Rect::from_min_size(Pos2::new(text_left,left.center().y+3.),Vec2::new(left.width()-52.,18.)),egui::Label::new(RichText::new("Pick a song to get started").size(12.).color(MUTED)).truncate());
            }
            let mut controls = ui.new_child(egui::UiBuilder::new().id_salt("transport").max_rect(middle).layout(Layout::top_down(Align::Min)));
            controls.spacing_mut().item_spacing = Vec2::new(8., 4.);
            controls.add_space(2.);
            controls.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x=10.;ui.add_space((middle.width()-212.)*0.5);
                if icons::toggle(ui,icons::Icon::Shuffle,"Shuffle",self.queue.shuffle).clicked(){self.queue.toggle_shuffle();#[cfg(feature="desktop")]native::warm(self.queue.upcoming());}
                if transport(ui,-1,self.snapshot.current.is_some(),self.snapshot.playing).clicked(){self.skip(-1);}
                if transport(ui,0,self.featured().is_some(),self.snapshot.playing).clicked(){
                    if self.snapshot.current.is_some(){#[cfg(feature="desktop")] native::toggle();}else if let Some(t)=self.featured(){self.play_selection(t);}
                }
                if transport(ui,1,self.snapshot.current.is_some(),self.snapshot.playing).clicked(){self.skip(1);}
                if icons::toggle(ui,if self.queue.repeat==queue::Repeat::One{icons::Icon::RepeatOne}else{icons::Icon::Repeat},self.queue.repeat.label(),self.queue.repeat!=queue::Repeat::Off).clicked(){self.queue.repeat=self.queue.repeat.next();#[cfg(feature="desktop")]native::warm(self.queue.upcoming());}
            });
            controls.add_space(4.);
            controls.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x=8.;
                ui.add_sized([32.,18.],egui::Label::new(RichText::new(fmt(self.snapshot.position)).size(11.).color(MUTED)));
                let mut pos=self.snapshot.position;
                ui.spacing_mut().slider_width=middle.width()-80.;
                if ui.add_enabled(self.snapshot.duration>0.,egui::Slider::new(&mut pos,0.0..=self.snapshot.duration.max(1.)).show_value(false)).changed(){#[cfg(feature="desktop")] native::seek(pos);}
                ui.add_sized([32.,18.],egui::Label::new(RichText::new(fmt(self.snapshot.duration)).size(11.).color(MUTED)));
            });
            let mut actions = ui.new_child(egui::UiBuilder::new().id_salt("player-actions").max_rect(right).layout(Layout::right_to_left(Align::Center)));
            actions.spacing_mut().item_spacing.x=6.;
            if icons::button(&mut actions,if self.full_player{icons::Icon::Close}else{icons::Icon::Expand},if self.full_player{"Return to library"}else{"Full-screen player"}).clicked(){self.full_player=!self.full_player;self.full_lyrics=false;ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full_player));}
            let mut percent=audio::volume_percent(self.snapshot.volume);
            let number=actions.add_sized([43.,28.],egui::DragValue::new(&mut percent).range(0.0..=100.0).speed(1.).fixed_decimals(0).suffix("%"));
            let number_changed=number.on_hover_text("Player volume · click to enter 0–100%").changed();
            actions.spacing_mut().slider_width=84.;
            let slider=actions.add(egui::Slider::new(&mut percent,0.0..=100.0).step_by(1.).integer().smart_aim(false).show_value(false)).on_hover_text(format!("Player volume: {:.0}%",percent));
            if number_changed||slider.changed(){let volume=audio::volume_from_percent(percent.round());self.snapshot.volume=volume;#[cfg(feature="desktop")]native::volume(volume);}
            if icons::button(&mut actions,icons::Icon::Audio,"Audio output and effects").clicked(){self.open_audio();}
            if icons::toggle(&mut actions,icons::Icon::Lyrics,if self.full_lyrics&&self.full_player{"Show album artwork"}else{"Full-screen lyrics"},self.full_player&&self.full_lyrics).clicked(){
                if self.full_player && self.full_lyrics {self.full_lyrics=false;} else {self.open_lyrics(ctx);}
            }
            if icons::toggle(&mut actions,icons::Icon::Playlist,"Queue",self.queue_open).clicked(){self.queue_open=!self.queue_open;}
        });
    }
    fn featured_art(&mut self,ui:&mut egui::Ui,track:&Track,side:f32,radius:f32)->egui::Response{
        #[cfg(all(windows,feature="desktop"))]let online=embedded::active();
        #[cfg(not(all(windows,feature="desktop")))]let online=false;
        let size=if online{side.max(200.)}else{side};
        let response=ui.add(Self::cover(track,Vec2::splat(size)).corner_radius(radius).sense(egui::Sense::click()));
        if online&&ui.clip_rect().contains_rect(response.rect){self.online_bounds=Some(response.rect);}response
    }
    fn full_lyrics_view(&mut self, ctx: &egui::Context, screen: Rect, player: Rect) {
        let top=Rect::from_min_size(screen.min+Vec2::new(28.,20.),Vec2::new(screen.width()-56.,54.));
        let empty=Rect::from_min_size(screen.min,Vec2::ZERO);
        self.background(ctx,screen,[empty,screen,empty,player,top]);
        Self::region(ctx,"full-toolbar",top,|ui| {
            ui.horizontal_centered(|ui| {
                if ui.button("‹  Back to library").clicked(){self.full_player=false;self.full_lyrics=false;ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));}
                ui.with_layout(Layout::right_to_left(Align::Center),|ui| {
                    if self.follow && ui.input(|i|i.time)<self.lyrics_manual_until && ui.button("Resume follow").clicked(){self.lyrics_manual_until=0.;}
                    ui.menu_button("Lyrics settings",|ui| {
                        ui.checkbox(&mut self.follow,"Follow playback");
                        ui.add(egui::Slider::new(&mut self.lyrics_offset,-90.0..=90.0).text("Timing offset").suffix(" s").step_by(0.1));
                        if ui.button("Refresh lyrics").clicked(){self.fetch_lyrics();ui.close();}
                    });
                    if ui.button("Album artwork").clicked(){self.full_lyrics=false;}
                    ui.label(RichText::new("LIVE LYRICS").size(12.).color(MUTED));
                });
            });
        });
        let area=Rect::from_min_max(screen.min+Vec2::new(48.,112.),Pos2::new(screen.right()-48.,player.top()-24.));
        let left_width=(area.width()*0.32).clamp(240.,420.);
        let left=Rect::from_min_size(area.min,Vec2::new(left_width,area.height()));
        Self::region(ctx,"lyrics-artwork",left,|ui| {
            let compact=area.height()<580.;
            let side=(left_width-48.).min((area.height()-320.).clamp(120.,320.));
            ui.add_space(if compact {8.} else {32.});
            if let Some(track)=self.snapshot.current.clone().or_else(||self.featured()) {
                self.featured_art(ui,&track,side,16.);
                ui.add_space(24.);
                let (title,_)=lyrics::clean(&track);
                ui.label(RichText::new(title).size(if compact {22.} else {26.}).family(egui::FontFamily::Name("bold".into())));
                ui.add_space(8.);
                ui.label(RichText::new(presentation::artist(&track)).size(15.).color(MUTED));
            }
            ui.add_space(28.);
            ui.label(RichText::new("Lyrics · LRCLIB").size(12.).color(MUTED));
            ui.label(RichText::new("Click a line to jump to it").size(12.).color(MUTED));
        });
        let words=Rect::from_min_max(Pos2::new(left.right()+32.,area.top()),area.max);
        Self::region(ctx,"immersive-lyrics",words,|ui| {
            egui::ScrollArea::vertical().id_salt(("immersive-lyrics",&self.lyrics_key)).auto_shrink([false,false]).show(ui,|ui| {
                ui.add_space(56.);
                self.lyrics_content(ui,true);
                ui.add_space(words.height()*0.4);
            });
        });
        self.player(ctx,player);
    }
    fn full_player_view(&mut self, ctx: &egui::Context, screen: Rect, player: Rect) {
        let top = Rect::from_min_size(screen.min + Vec2::new(20., 16.), Vec2::new(screen.width() - 40., 54.));
        let empty = Rect::from_min_size(screen.min, Vec2::ZERO);
        let content = Rect::from_min_max(screen.min, Pos2::new(screen.right(), player.top() - 20.));
        self.background(ctx, screen, [empty, content, empty, player, top]);
        Self::region(ctx, "full-toolbar", top, |ui| {
            ui.horizontal_centered(|ui| {
                if ui.button("‹  Back to library").clicked() {
                    self.full_player = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Audio & effects").clicked() { self.open_audio(); }
                    ui.label(RichText::new(if self.snapshot.current.is_some(){"NOW PLAYING"}else{"READY TO PLAY"}).size(12.).color(MUTED));
                });
            });
        });
        let area = Rect::from_min_max(screen.min + Vec2::new(48., 96.), Pos2::new(screen.right() - 48., player.top() - 32.));
        if let Some(track) = self.snapshot.current.clone().or_else(|| self.featured()) {
            let side = (area.height() - 42.).min(area.width() * 0.43).min(560.).max(160.);
            let cover = Rect::from_center_size(Pos2::new(area.left() + area.width() * 0.28, area.center().y), Vec2::splat(side));
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("full-art")));
            painter.rect_filled(cover.expand(2.), 24., Color32::from_white_alpha(12));
            Self::region(ctx, "full-artwork", cover.expand(24.), |ui| {
                self.featured_art(ui,&track,side,22.);
            });
            let info = Rect::from_min_max(Pos2::new(area.left() + area.width() * 0.57, area.center().y - 145.), Pos2::new(area.right(), area.bottom()));
            Self::region(ctx, "full-song-info", info, |ui| {
                ui.label(RichText::new(if self.snapshot.preparing && !self.snapshot.playing { "CONNECTING TO AUDIO" } else if self.snapshot.current.is_some() { "NOW PLAYING" } else { "READY TO PLAY" }).size(12.).color(MUTED));
                ui.add_space(20.);
                let (title, _) = lyrics::clean(&track);
                let artist = presentation::artist(&track);
                ui.label(RichText::new(title).size(if screen.width() > 1400. { 42. } else { 32. }).family(egui::FontFamily::Name("bold".into())));
                ui.add_space(12.);
                ui.label(RichText::new(artist).size(18.).color(MUTED));
                ui.add_space(28.);
                ui.horizontal(|ui| {
                    if ui.add_enabled_ui(!self.snapshot.preparing,|ui|buttons::primary(ui,if self.snapshot.playing{"Pause"}else{"Play"},Vec2::new(110.,44.))).inner.clicked() {
                        if self.snapshot.current.is_some() {
                            #[cfg(feature="desktop")] native::toggle();
                        } else { self.play_selection(track.clone()); }
                    }
                    if ui.button("Download MP3").clicked() { self.download(track.clone()); }
                });
                if !self.snapshot.error.is_empty() { ui.colored_label(Color32::LIGHT_RED, &self.snapshot.error); }
                if !self.snapshot.audio.error.is_empty() { ui.colored_label(Color32::LIGHT_RED, &self.snapshot.audio.error); }
                ui.add_space(24.);
                ui.label(RichText::new("Esc to return · Space to play or pause").size(12.).color(MUTED));
            });
        }
        self.player(ctx, player);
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
    fn queue_panel(&mut self,ctx:&egui::Context){
        if !self.queue_open{return;}
        let width=ctx.content_rect().width();
        let mut anchor=egui::Align2::RIGHT_TOP;let mut offset=[-28.,88.];
        #[cfg(all(windows,feature="desktop"))]if embedded::active()&&!self.full_player{anchor=egui::Align2::LEFT_TOP;offset=[(width*0.165).clamp(200.,250.)+24.,88.];}
        egui::Window::new("Queue").id(egui::Id::new("queue-window")).title_bar(false).frame(egui::Frame::window(&ctx.style()).fill(Color32::from_rgba_unmultiplied(22,24,29,248)).corner_radius(16.).inner_margin(14.)).default_width(400.).max_width((width-64.).min(520.)).max_height((ctx.content_rect().height()-220.).max(250.)).anchor(anchor,offset).collapsible(false).resizable(true).show(ctx,|ui|{
            ui.horizontal(|ui|{ui.label(RichText::new("Queue").size(20.).family(egui::FontFamily::Name("bold".into())));ui.label(RichText::new(format!("{} songs",self.queue.tracks.len())).size(12.).color(MUTED));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if icons::button(ui,icons::Icon::Close,"Close queue").clicked(){self.queue_open=false;}});});
            ui.add_space(8.);
            ui.horizontal(|ui|{
                if ui.selectable_label(self.queue.shuffle,"Shuffle").clicked(){self.queue.toggle_shuffle();#[cfg(feature="desktop")]native::warm(self.queue.upcoming());}
                if ui.selectable_label(self.queue.repeat!=queue::Repeat::Off,self.queue.repeat.label()).clicked(){self.queue.repeat=self.queue.repeat.next();#[cfg(feature="desktop")]native::warm(self.queue.upcoming());}
            });
            ui.add_space(10.);
            if let Some(pending)=&self.snapshot.pending{ui.horizontal(|ui|{ui.spinner();ui.label(format!("Getting {} ready…",lyrics::clean(pending).0));});}
            if self.queue.tracks.is_empty(){ui.label("Play a song, or add one from its menu.");}
            let tracks=self.queue.tracks.clone();let mut drop_at=None;let mut remove=None;let mut play=None;
            egui::ScrollArea::vertical().id_salt("queue-scroll").show(ui,|ui|{
                for (index,track) in tracks.iter().enumerate(){
                    let current=self.snapshot.current.as_ref().is_some_and(|t|t.id==track.id);
                    let (r,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),66.),egui::Sense::click_and_drag());
                    buttons::surface(ui,r,&response,current,8.);
                    if response.drag_started(){self.queue_drag=Some(index);}
                    if self.queue_drag.is_some() && ctx.input(|i|i.pointer.any_released()) && ctx.pointer_hover_pos().is_some_and(|p|r.contains(p)){drop_at=Some(index);}
                    if self.queue_drag.is_some()&&response.contains_pointer(){ui.painter().hline(r.x_range(),r.top(),egui::Stroke::new(2_f32,GREEN));}
                    Self::cover(track,Vec2::splat(44.)).corner_radius(6.).paint_at(ui,Rect::from_min_size(r.min+Vec2::new(8.,11.),Vec2::splat(44.)));
                    let mut cell=ui.new_child(egui::UiBuilder::new().id_salt(("queue-track",index)).max_rect(Rect::from_min_max(r.min+Vec2::new(64.,12.),r.max-Vec2::new(72.,8.))).layout(Layout::top_down(Align::Min)));
                    cell.add(egui::Label::new(RichText::new(lyrics::clean(track).0).size(14.).color(if current{GREEN}else{Color32::WHITE})).truncate());
                    cell.add(egui::Label::new(RichText::new(presentation::artist(track)).size(12.).color(MUTED)).truncate());
                    if ui.put(Rect::from_min_size(Pos2::new(r.right()-36.,r.center().y-16.),Vec2::splat(32.)),egui::Button::new("×").frame(false)).on_hover_text("Remove from queue").clicked(){remove=Some(index);}
                    response.context_menu(|ui|{if ui.button("Play now").clicked(){play=Some(index);ui.close();}if ui.button("Move up").clicked(){drop_at=Some(index.saturating_sub(1));self.queue_drag=Some(index);ui.close();}if ui.button("Remove").clicked(){remove=Some(index);ui.close();}});
                    if response.double_clicked(){play=Some(index);}
                }
            });
            if let Some(to)=drop_at{if let Some(from)=self.queue_drag.take(){self.queue.reorder(from,to);}}
            if ctx.input(|i|i.pointer.any_released()){self.queue_drag=None;}
            if let Some(i)=remove{self.queue.remove(i);}
            if let Some(i)=play{if let Some(t)=self.queue.select(i){self.play(t,None);}}
            if drop_at.is_some()||remove.is_some(){#[cfg(feature="desktop")]native::warm(self.queue.upcoming());}
            ui.label(RichText::new("Drag to reorder · Double-click to play · Right-click for actions").size(11.).color(MUTED));
        });
    }
}
impl eframe::App for Nigtube {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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
            if let Some(home)=fixture.get("home"){self.home=serde_json::from_value(home.clone()).unwrap_or_default();self.home_profile=fixture["home_profile"].as_str().unwrap_or("").into();self.home_loading=false;self.home_connected=fixture["snapshot"]["connected"].as_bool().unwrap_or(false);}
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
        let animation_time=if self.live{0.12}else{0.};
        if ctx.style().animation_time!=animation_time{ctx.style_mut(|s|s.animation_time=animation_time);}
        if ctx.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::K)) {
            self.search_focus=true;
            if self.full_player{self.full_player=false;ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));}
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.full_player {
            self.full_player = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.full_player = !self.full_player;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full_player));
        }
        let screen = ctx.content_rect();
        self.online_bounds=None;
        let w = screen.width();
        let body = screen;
        let content_height = body.height() - 140.;
        let side_width = (w * 0.165).clamp(200., 250.);
        let now_width = if w > 1140. || cfg!(windows)&&{#[cfg(all(windows,feature="desktop"))]{embedded::active()}#[cfg(not(all(windows,feature="desktop")))]{false}} {
            (w * 0.225).clamp(255., 330.)
        } else {
            0.
        };
        let centre = body.width() - side_width - now_width;
        let sidebar = Rect::from_min_size(body.min, Vec2::new(side_width, content_height));
        let main = Rect::from_min_size(
            Pos2::new(sidebar.right(), body.top() + 78.),
            Vec2::new(centre, content_height - 78.),
        );
        let now = Rect::from_min_size(
            Pos2::new(body.right() - now_width, body.top()),
            Vec2::new(now_width, content_height),
        );
        let top = Rect::from_min_size(
            Pos2::new(sidebar.right() + 16., body.top() + 10.),
            Vec2::new(centre - 32., 54.),
        );
        let player = Rect::from_min_size(
            Pos2::new(body.left() + 20., body.bottom() - 120.),
            Vec2::new(body.width() - 40., 100.),
        );
        if self.full_player && self.full_lyrics {
            self.full_lyrics_view(ctx, screen, player);
        } else if self.full_player {
            self.full_player_view(ctx, screen, player);
        } else {
            self.background(ctx, screen, [sidebar, main, now, player, top]);
            self.toolbar(ctx, top);
            self.sidebar(ctx, sidebar);
            self.main_panel(ctx, main);
            if now_width > 1. { self.now_panel(ctx, now); }
            self.player(ctx, player);
        }
        #[cfg(all(windows,feature="desktop"))]
        if let Some(player)=&mut self.online {
            player.frame(self.online_bounds,ctx.pixels_per_point());
        }
        self.queue_panel(ctx);
        self.notice_toast(ctx);
        if self.music_consent {
            egui::Window::new("Connect your music library")
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER,[0.,0.]).default_width(540.).resizable(false).collapsible(false)
                .show(ctx,|ui|{
                    ui.label(RichText::new("Your account").size(22.));
                    ui.add_space(8.);
                    ui.label("Sign in securely in your browser. NIGTUBE remembers your Google connection for search and your YouTube playlists.");
                    ui.add_space(12.);
                    if ui.add_enabled(!self.busy,egui::Button::new("Continue with Google ↗")).clicked(){self.music_consent=false;self.login();}
                    #[cfg(feature="desktop")]if music::has_browser_session(){
                        ui.add_space(12.);
                        ui.label("A Music connection is already saved on this PC.");
                        if ui.add_enabled(!self.busy,egui::Button::new("Use saved Music connection")).clicked(){
                            self.busy=true;self.music_consent=false;let tx=self.tx.clone();
                            std::thread::spawn(move||{let _=tx.send(Message::Login(native::restore_music_connection()));});
                        }
                    }
                    ui.add_space(16.);
                    ui.label(RichText::new("Personal Music recommendations").size(16.));
                    ui.label("Google sign-in alone does not connect Music Home. Your saved Music connection is reused automatically while it is valid. The advanced setup below is only needed to add or reconnect it.");
                    ui.add_space(8.);
                    ui.collapsing("Advanced Music connection",|ui|{
                    if ui.button("Open YouTube Music ↗").clicked(){let _=webbrowser::open("https://music.youtube.com/");}


                    ui.label("1. Sign in to the right account at music.youtube.com.\n2. Press F12, open Network, filter for browse, then reload Home.\n3. Select a browse request: right-click → Copy → Copy as cURL (bash).\n4. Paste the headers below. Don't send them in chat.");
                    ui.add_space(10.);
                    ui.label(RichText::new("These headers are login credentials. They are validated against YouTube Music and saved only in Windows Credential Manager. NIGTUBE sends them only to music.youtube.com; it does not read your browser's cookie database.").size(12.).color(MUTED));
                    ui.add_space(10.);
                    egui::ScrollArea::vertical().id_salt("session_input").max_height(90.).show(ui,|ui|{music_session_input(ui,&mut self.browser_headers,&mut self.browser_focus);});
                    ui.add_space(12.);
                    ui.horizontal(|ui|{
                        let can_connect=!self.busy&&!self.browser_headers.trim().is_empty();
                        let submit=ui.add_enabled(can_connect,egui::Button::new("Validate and connect")).clicked()||ui.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::Enter));
                        if can_connect&&submit{self.music_consent=false;self.connect_music_browser();}
                        if ui.button("Cancel").clicked(){self.music_consent=false;self.browser_headers.clear();}
                        ui.label(RichText::new("Ctrl+Enter to connect").size(11.).color(MUTED));
                    });
                    });
                    if ui.button("Done").clicked(){self.music_consent=false;}

                });
        }
        if self.audio_settings {
            self.audio_panel(ctx);
        }
        if self.settings {
            egui::Window::new("Liquid appearance")
                .open(&mut self.settings)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.checkbox(&mut self.live, "Animate background shaders");
                    if ui.button("Replay logo intro").clicked() {
                        self.intro_started = None;
                        self.intro_finished = false;
                    }
                    ui.add(egui::Slider::new(&mut self.strength, 0.0..=2.0).text("Refraction"));
                    ui.add(egui::Slider::new(&mut self.motion, 0.2..=2.0).text("Motion speed"));
                    ui.label(
                        RichText::new("Animation targets 30 fps. Turn it off for reduced motion.")
                            .size(11.)
                            .color(MUTED),
                    );
                    if !self.shader_error.is_empty() {
                        ui.colored_label(Color32::LIGHT_RED, &self.shader_error);
                    }
                });
        }
        if self.intro_finished && ctx.input(|i| i.key_pressed(egui::Key::Space)) && !ctx.wants_keyboard_input() {
            #[cfg(feature = "desktop")]
            native::toggle();
        }
        if !self.intro_finished {
            let start = *self.intro_started.get_or_insert_with(std::time::Instant::now);
            self.intro_finished = !brand::intro(ctx, &self.logo, start.elapsed().as_secs_f32(), self.live);
        }
    }
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        #[cfg(feature = "desktop")]
        if self.preview_path.is_none(){native::save_preferences(
            serde_json::json!({"live":self.live,"strength":self.strength,"motion":self.motion}),
        );}
        if let (Some(shader), Some(gl)) = (&self.shader, gl) {
            shader.lock().unwrap().destroy(gl);
        }
    }
}
fn transport(ui: &mut egui::Ui, kind: i32, enabled: bool, playing: bool) -> egui::Response {
    let (r,response)=ui.add_enabled_ui(enabled,|ui|ui.allocate_exact_size(Vec2::splat(36.),egui::Sense::click())).inner;
    let enabled=enabled&&ui.is_enabled();
    let hover=ui.ctx().animate_bool_with_time(response.id.with("hover"),enabled&&response.hovered(),ui.style().animation_time);
    let down=ui.ctx().animate_bool_with_time(response.id.with("press"),enabled&&response.is_pointer_button_down_on(),ui.style().animation_time*0.6);
    let c = r.center();
    let color = if kind == 0 {
        Color32::from_rgb(22, 23, 28)
    } else {
        Color32::from_white_alpha(if enabled { 235 } else { 80 })
    };
    if kind == 0 {
        ui.painter().circle_filled(
            c,
            16.5+hover*0.5-down,
            Color32::from_gray(if enabled { (240.+hover*15.-down*35.) as u8 } else { 75 }),
        );
    } else {
        buttons::surface(ui,r,&response,false,18.);
    }
    if kind==0&&enabled&&response.has_focus(){ui.painter().circle_stroke(c,17.5,egui::Stroke::new(1.5_f32,Color32::from_white_alpha(180)));}
    if kind == 0 && playing {
        for x in [-4., 3.] {
            ui.painter().rect_filled(
                Rect::from_min_size(c + Vec2::new(x - 1., -6.), Vec2::new(3., 12.)),
                1.,
                color,
            );
        }
    } else {
        let sign = if kind < 0 { -1. } else { 1. };
        let points = vec![
            c + Vec2::new(-4. * sign, -6.),
            c + Vec2::new(6. * sign, 0.),
            c + Vec2::new(-4. * sign, 6.),
        ];
        ui.painter().add(egui::Shape::convex_polygon(
            points,
            color,
            egui::Stroke::NONE,
        ));
        if kind != 0 {
            ui.painter().line_segment(
                [c + Vec2::new(7. * sign, -6.), c + Vec2::new(7. * sign, 6.)],
                egui::Stroke::new(2_f32, color),
            );
        }
    }
    let label=if kind < 0 {
        "Previous"
    } else if kind > 0 {
        "Next"
    } else if playing {
        "Pause"
    } else {
        "Play"
    };
    response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,enabled,label));
    let response=if enabled{response.on_hover_cursor(egui::CursorIcon::PointingHand)}else{response};
    response.on_hover_text(label)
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
                Nigtube::region(ctx,"main",Rect::from_min_size(Pos2::new(250.,78.),Vec2::new(700.,620.)),|ui|{ui.button("Home content").clicked();});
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
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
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
                Nigtube::region(ctx,"main",main,|ui|{
                    let out=main_scroll(ui,main,"home",|ui|{
                        let y=ui.cursor().top();
                        for _ in 0..12{ui.allocate_exact_size(Vec2::new(600.,180.),egui::Sense::hover());}
                        y
                    });
                    assert!(main.shrink(23.).contains_rect(out.inner_rect));
                    assert!(out.content_size.y>out.inner_rect.height());
                    if frame==2{first=out.inner;}if frame==7{last=out.inner;offset=out.state.offset.y;}
                });
                Nigtube::region(ctx,"toolbar",Rect::from_min_size(Pos2::new(266.,10.),Vec2::new(668.,54.)),|ui|{ui.label("Search");});
                Nigtube::region(ctx,"player",Rect::from_min_size(Pos2::new(20.,720.),Vec2::new(1240.,100.)),|ui|{ui.label("Player");});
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
